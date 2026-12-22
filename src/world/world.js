// Streams terrain, water, grass and props around the player and draws them.
import { distXZ, hash2, mat, mix3, rng } from '../engine/math.js';
import { Shape, STRIDE, hex } from '../engine/mesh.js';
import { PROPS } from '../content/props.js';
import { CELL, CHUNK, N, SEA, Terrain } from './terrain.js';

const VIEW = 5, NEAR = 1, GRASS = 32, GRASS_RANGE = 78;
const IDENTITY = mat.identity();

export class World {
  constructor(seed, renderer) {
    this.seed = seed; this.r = renderer; this.terrain = new Terrain(seed);
    this.chunks = new Map(); this.grass = new Map(); this.time = 0;
    this.gone = new Map(); // prop id -> world time when it returns (Infinity = felled for good)
    this.falling = [];
    this.meshes = Object.fromEntries(Object.entries(PROPS).map(([k, d]) => [k, renderer.mesh(d.build().build())]));
    this.ringMesh = renderer.mesh(ringShape().build());
  }

  groundAt(x, z) { return this.terrain.groundAt(x, z); }
  isGone(p) { return (this.gone.get(p.id) ?? -1) > this.time; }

  /** Live props within radius r of pos. */
  propsNear(pos, r) {
    const out = [];
    for (let cz = Math.floor((pos[2] - r) / CHUNK); cz <= Math.floor((pos[2] + r) / CHUNK); cz++) {
      for (let cx = Math.floor((pos[0] - r) / CHUNK); cx <= Math.floor((pos[0] + r) / CHUNK); cx++) {
        for (const p of this.terrain.props(cx, cz)) if (distXZ(p.pos, pos) < r && !this.isGone(p)) out.push(p);
      }
    }
    return out;
  }
  remove(p, seconds = Infinity) { this.gone.set(p.id, this.time + seconds); p.hp = PROPS[p.type].hp || 1; }
  /** Topple a tree away from `yaw`; onLand(pos, yaw, length) fires at impact. */
  fell(p, yaw, onLand) { this.remove(p); this.falling.push({ p, yaw, angle: 0.02, speed: 0.15, onLand, rest: 0 }); }

  update(dt, pos, budget = 2) {
    this.time += dt;
    const cx = Math.floor(pos[0] / CHUNK), cz = Math.floor(pos[2] / CHUNK), jobs = [];
    for (let dz = -VIEW; dz <= VIEW; dz++) for (let dx = -VIEW; dx <= VIEW; dx++) {
      const d = Math.max(Math.abs(dx), Math.abs(dz)), near = d <= NEAR, key = `${cx + dx},${cz + dz}`, c = this.chunks.get(key);
      if (!c || (near && !c.near)) jobs.push([d, () => this.#buildChunk(cx + dx, cz + dz, near, key)]);
    }
    for (const [key, c] of this.chunks) if (Math.max(Math.abs(c.cx - cx), Math.abs(c.cz - cz)) > VIEW + 1) { this.#dropChunk(c); this.chunks.delete(key); }
    const gx = Math.floor(pos[0] / GRASS), gz = Math.floor(pos[2] / GRASS);
    for (let dz = -3; dz <= 3; dz++) for (let dx = -3; dx <= 3; dx++) {
      const x = gx + dx, z = gz + dz, key = `${x},${z}`, d = distXZ([(x + 0.5) * GRASS, 0, (z + 0.5) * GRASS], pos);
      if (d < GRASS_RANGE && !this.grass.has(key)) jobs.push([0.5 + d / CHUNK, () => this.grass.set(key, { x, z, mesh: this.#buildGrass(x, z) })]);
    }
    for (const [key, g] of this.grass) if (distXZ([(g.x + 0.5) * GRASS, 0, (g.z + 0.5) * GRASS], pos) > GRASS_RANGE + 30) { if (g.mesh) this.r.free(g.mesh); this.grass.delete(key); }
    jobs.sort((a, b) => a[0] - b[0]).slice(0, budget).forEach((j) => j[1]());

    for (const f of this.falling) {
      if (f.rest) { f.rest -= dt; continue; }
      f.speed += Math.sin(f.angle) * 3.2 * dt; f.angle += f.speed * dt;
      const len = PROPS[f.p.type].tree * f.p.scale, dir = [Math.sin(f.yaw), Math.cos(f.yaw)];
      const tipGround = this.groundAt(f.p.pos[0] + dir[0] * len * 0.8, f.p.pos[2] + dir[1] * len * 0.8) - f.p.pos[1];
      if (f.angle > Math.PI / 2 - Math.atan2(tipGround, len * 0.8) - 0.12) { f.rest = 0.5; f.onLand(f.p, f.yaw, len); }
    }
    this.falling = this.falling.filter((f) => !f.rest || f.rest > 0.02);
    return jobs.length;
  }

  #dropChunk(c) { this.r.free(c.land); if (c.water) this.r.free(c.water); }

  #buildChunk(cx, cz, near, key) {
    const old = this.chunks.get(key);
    if (old) this.#dropChunk(old);
    const t = this.terrain, g = t.heights(cx, cz), step = near ? 1 : 4, s = new Shape(), w = new Shape(), ox = cx * CHUNK, oz = cz * CHUNK;
    let wet = false;
    const P = (i, j) => [ox + i * CELL, g[j * N + i], oz + j * CELL];
    for (let j = 0; j < N - 1; j += step) for (let i = 0; i < N - 1; i += step) {
      const a = P(i, j), b = P(i, j + step), c = P(i + step, j + step), d = P(i + step, j);
      for (const [p, q, r] of [[a, b, c], [a, c, d]]) {
        const mx = (p[0] + q[0] + r[0]) / 3, my = (p[1] + q[1] + r[1]) / 3, mz = (p[2] + q[2] + r[2]) / 3, len = step * CELL;
        const slope = Math.hypot(...(r === c ? [c[1] - b[1], b[1] - a[1]] : [d[1] - a[1], c[1] - d[1]])) / len;
        s.tri(p, q, r, t.color(mx, mz, my, slope), { vary: 0.1 });
      }
    }
    // Skirts hide cracks between levels of detail.
    for (let i = 0; i < N - 1; i += step) for (const [p, q] of [[P(i + step, 0), P(i, 0)], [P(i, N - 1), P(i + step, N - 1)], [P(0, i), P(0, i + step)], [P(N - 1, i + step), P(N - 1, i)]]) {
      const c = t.color(p[0], p[2], p[1], 0);
      s.quad([p[0], p[1] - 6, p[2]], [q[0], q[1] - 6, q[2]], q, p, c, { vary: 0 });
    }
    const ws = near ? 1 : 4;
    for (let j = 0; j < N - 1; j += ws) for (let i = 0; i < N - 1; i += ws) {
      const q = [P(i, j), P(i, j + ws), P(i + ws, j + ws), P(i + ws, j)];
      if (Math.min(...q.map((p) => p[1])) > SEA + 0.3) continue;
      wet = true;
      for (const tri of [[0, 1, 2], [0, 2, 3]]) for (const k of tri) w.data.push(q[k][0], SEA, q[k][2], 0, 1, 0, SEA - q[k][1], 0, 0, 0, 0);
    }
    this.chunks.set(key, { cx, cz, near, land: this.r.mesh(s.build()), water: wet ? this.r.mesh(w.build()) : null });
  }

  #buildGrass(gx, gz) {
    const t = this.terrain, r = rng(Math.floor(hash2(gx, gz, this.seed + 5) * 2 ** 31)), count = 4200, out = [];
    for (let i = 0; i < count; i++) {
      const x = (gx + r()) * GRASS, z = (gz + r()) * GRASS, h = t.groundAt(x, z), roll = r(), tall = r();
      if (h < 1.7 || distXZ([x, 0, z], t.ring) < 13 || t.slopeAt(x, z) > 0.65) continue;
      const base = t.color(x, z, h, 0), biome = t.biome(x, z, h), sparse = biome === 'meadow' ? 1 : biome === 'amberwood' ? 0.55 : 0.4;
      if (roll > sparse) continue;
      const tip = mix3(base, biome === 'meadow' ? hex(0xf0e08a) : biome === 'amberwood' ? hex(0xf5a860) : hex(0xd7a6e0), 0.55);
      const flower = roll < 0.018 ? hex([0xff7a6a, 0xffffff, 0xffc94a][i % 3]) : null, size = (0.2 + tall * tall * 0.42) * (flower ? 1.35 : 1);
      for (let b = 0; b < 3; b++) {
        const a = b * 2.09 + roll * 40, w = 0.04 + tall * 0.025, sx = Math.cos(a) * w, sz = -Math.sin(a) * w, lx = Math.sin(a) * size * 0.4, lz = Math.cos(a) * size * 0.4, dark = 0.8;
        out.push(x - sx, h - 0.03, z - sz, 0, 1, 0, base[0] * dark, base[1] * dark, base[2] * dark, 0, 0);
        out.push(x + sx, h - 0.03, z + sz, 0, 1, 0, base[0] * dark, base[1] * dark, base[2] * dark, 0, 0);
        out.push(x + lx, h + size, z + lz, 0, 1, 0, ...(flower || tip), 0.7, 0);
      }
    }
    return out.length >= STRIDE * 3 ? this.r.mesh(new Float32Array(out), { castShadow: false }) : null;
  }

  draw(eye) {
    const r = this.r;
    for (const c of this.chunks.values()) {
      r.draw(c.land, IDENTITY);
      if (c.water) r.drawWater(c.water, IDENTITY);
      const far = distXZ([(c.cx + 0.5) * CHUNK, 0, (c.cz + 0.5) * CHUNK], eye) > 150;
      for (const p of this.terrain.props(c.cx, c.cz)) {
        const def = PROPS[p.type];
        if ((far && !def.tree && p.type !== 'column') || this.isGone(p)) continue;
        const m = p.matrix ||= mat.trs(p.pos, [0, p.yaw, 0], p.scale);
        if (p.shake > 0) { p.shake -= 0.02; r.draw(this.meshes[p.type], mat.trs(p.pos, [Math.sin(p.shake * 60) * p.shake * 0.12, p.yaw, 0], p.scale)); } else r.draw(this.meshes[p.type], m);
        if (def.light && !far && distXZ(p.pos, eye) < 40) r.light([p.pos[0], p.pos[1] + 1, p.pos[2]], 5.5, def.light);
      }
    }
    for (const g of this.grass.values()) if (g.mesh) r.draw(g.mesh, IDENTITY);
    for (const f of this.falling) {
      // Tilt about the base toward the fall direction while keeping the tree's own yaw.
      const tilt = mat.trs(f.p.pos, [Math.min(f.angle, 2), f.yaw, 0]);
      r.draw(this.meshes[f.p.type], mat.mul(tilt, mat.trs([0, 0, 0], [0, f.p.yaw - f.yaw, 0], f.p.scale)));
    }
    r.draw(this.ringMesh, mat.trs(this.terrain.ring));
    r.light([this.terrain.ring[0], this.terrain.ring[1] + 2, this.terrain.ring[2]], 12, [1.1, 0.5, 0.18]);
  }
}

/** The Tolling Ring: leaning basalt arches around a cracked bell plate. */
function ringShape() {
  const s = new Shape().cyl(3, 2.7, 0.3, 14, 0x77738d, { at: [0, -0.05, 0], cap: 0x9a96b0 }).cyl(1.1, 1.1, 0.06, 10, 0xe3a548, { at: [0, 0.25, 0], glow: 0.5 });
  for (let i = 0; i < 8; i++) {
    const a = i * 0.785, x = Math.sin(a) * 10.5, z = Math.cos(a) * 10.5, h = 4 + (i % 3) * 1.1;
    s.box(1.1, h, 0.9, 0x5f5b74, { at: [x, h / 2 - 0.4, z], rot: [-0.12, a, 0], taper: 0.75, vary: 0.25 });
    s.box(0.12, h * 0.5, 0.06, 0xff8a3a, { at: [x * 0.945, h * 0.45, z * 0.945], rot: [-0.12, a, 0], glow: 1.6 });
    if (i % 2 === 0) s.cyl(0.3, 0.12, 0.45, 8, 0xe3a548, { at: [x * 0.82, h - 1, z * 0.82] }).box(1, 0.2, 2.6, 0x77738d, { at: [x * 0.9, h - 0.4, z * 0.9], rot: [0, a, 0] });
  }
  return s;
}
