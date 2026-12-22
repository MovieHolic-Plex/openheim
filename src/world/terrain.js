// Pure world generation: the same seed always gives the same islands. No rendering in here.
import { clamp, distXZ, fbm, hash2, lerp, mix3, noise, rng, smooth } from '../engine/math.js';
import { hex } from '../engine/mesh.js';
import { PROPS, SPAWNS } from '../content/props.js';

export const CHUNK = 64, CELL = 2, N = CHUNK / CELL + 1, SEA = 0;

const PALETTE = {
  deep: hex(0x3f5a5e), sand: hex(0xe3c795), meadow: hex(0x7fa85a), meadowDry: hex(0xc9b45c),
  amber: hex(0xb8743c), amberDark: hex(0x8a5233), heath: hex(0x8d6f96), rock: hex(0x5d5a70), rockLight: hex(0x86829a),
};

export class Terrain {
  constructor(seed) {
    this.seed = seed; this.cache = new Map(); this.propCache = new Map();
    this.ring = null; this.ring = this.#findRing();
  }

  highland(x, z) {
    const s = this.seed, land = this.#continent(x, z);
    return smooth(0.0, 0.26, fbm(x / 250 + 9, z / 250 - 4, 2, s + 50)) * smooth(0.12, 0.4, land) * smooth(70, 150, Math.hypot(x, z));
  }
  #continent(x, z) {
    return fbm(x / 380, z / 380, 3, this.seed) * 1.5 + 0.6 * Math.exp(-((Math.hypot(x, z) / 250) ** 2)) - 0.02;
  }

  /** Exact procedural height. Gameplay should use groundAt(), which matches the rendered mesh. */
  height(x, z) {
    const s = this.seed, land = this.#continent(x, z), d = Math.hypot(x, z);
    let h = land * 22 + fbm(x / 70, z / 70, 3, s + 90) * 6 * smooth(-0.1, 0.3, land);
    const m = this.highland(x, z);
    if (m > 0) {
      h += m * (10 + 26 * Math.abs(noise(x / 110, z / 110, s + 130)));
      const k = h / 5, step = (Math.floor(k) + smooth(0.6, 1, k - Math.floor(k))) * 5; // basalt terraces
      h = lerp(h, step + noise(x / 9, z / 9, s) * 0.3, m);
    }
    h = lerp(3 + noise(x / 20, z / 20, s) * 0.5, h, smooth(12, 50, d));
    if (this.ring) h = lerp(this.ring[1], h, smooth(15, 36, Math.hypot(x - this.ring[0], z - this.ring[2])));
    return h;
  }

  #findRing() {
    const r = rng(this.seed + 99);
    for (let i = 0; i < 600; i++) {
      const a = r() * 6.283, d = 200 + r() * 90 + i * 0.3, x = Math.sin(a) * d, z = Math.cos(a) * d, h = this.height(x, z);
      if (h < 4 || h > 16) continue;
      if ([[24, 0], [-24, 0], [0, 24], [0, -24]].every(([p, q]) => Math.abs(this.height(x + p, z + q) - h) < 5)) return [x, h, z];
    }
    return [160, 5, 0];
  }

  biome(x, z, h = this.height(x, z)) {
    if (h < 1.3) return 'shore';
    if (this.highland(x, z) > 0.35) return 'highland';
    return fbm(x / 170 - 3, z / 170 + 8, 2, this.seed + 200) > -0.02 && Math.hypot(x, z) > 40 ? 'amberwood' : 'meadow';
  }

  /** Heights of one chunk on the CELL grid. */
  heights(cx, cz) {
    const key = cx + ',' + cz;
    let g = this.cache.get(key);
    if (!g) {
      g = new Float32Array(N * N);
      for (let j = 0; j < N; j++) for (let i = 0; i < N; i++) g[j * N + i] = this.height(cx * CHUNK + i * CELL, cz * CHUNK + j * CELL);
      this.cache.set(key, g);
      if (this.cache.size > 400) this.cache.delete(this.cache.keys().next().value);
    }
    return g;
  }

  /** Height of the visible ground surface. */
  groundAt(x, z) {
    const cx = Math.floor(x / CHUNK), cz = Math.floor(z / CHUNK), g = this.heights(cx, cz);
    const u = (x - cx * CHUNK) / CELL, v = (z - cz * CHUNK) / CELL, i = clamp(Math.floor(u), 0, N - 2), j = clamp(Math.floor(v), 0, N - 2), fx = u - i, fz = v - j;
    const a = g[j * N + i], b = g[(j + 1) * N + i], c = g[(j + 1) * N + i + 1], d = g[j * N + i + 1];
    return fz > fx ? a + (b - a) * fz + (c - b) * fx : a + (d - a) * fx + (c - d) * fz;
  }
  /** Rise per metre. */
  slopeAt(x, z) {
    return Math.hypot(this.groundAt(x + 1, z) - this.groundAt(x - 1, z), this.groundAt(x, z + 1) - this.groundAt(x, z - 1)) / 2;
  }

  color(x, z, h, slope) {
    const s = this.seed, n = fbm(x / 14, z / 14, 2, s + 300), amber = smooth(-0.1, 0.06, fbm(x / 170 - 3, z / 170 + 8, 2, s + 200)) * smooth(35, 60, Math.hypot(x, z));
    let c = mix3(PALETTE.meadow, PALETTE.meadowDry, smooth(-0.15, 0.4, n));
    c = mix3(c, mix3(PALETTE.amber, PALETTE.amberDark, smooth(-0.3, 0.3, n)), amber);
    c = mix3(c, PALETTE.heath, smooth(0.2, 0.5, this.highland(x, z)));
    c = mix3(c, mix3(PALETTE.rock, PALETTE.rockLight, smooth(-0.3, 0.4, n)), smooth(0.55, 0.95, slope));
    c = mix3(PALETTE.sand, c, smooth(0.9, 1.9, h + n * 0.6));
    if (this.ring) c = mix3(PALETTE.rockLight, c, smooth(9, 14, Math.hypot(x - this.ring[0], z - this.ring[2]) + n * 3));
    return mix3(PALETTE.deep, c, smooth(-5, -0.2, h));
  }

  /** Deterministic props of a chunk: [{id, type, pos, yaw, scale, hp}] */
  props(cx, cz) {
    const key = cx + ',' + cz;
    let list = this.propCache.get(key);
    if (list) return list;
    list = [];
    const r = rng(Math.floor(hash2(cx, cz, this.seed) * 2 ** 31)), step = 4;
    for (let j = 0; j < CHUNK; j += step) for (let i = 0; i < CHUNK; i += step) {
      const x = cx * CHUNK + i + r() * step, z = cz * CHUNK + j + r() * step, roll = r(), yaw = r() * 6.283, sc = r();
      const h = this.groundAt(x, z);
      if (h < 0.6 || Math.hypot(x, z) < 5 || distXZ([x, 0, z], this.ring) < 17) continue;
      const table = SPAWNS[this.biome(x, z, h)], clump = 0.45 + smooth(-0.35, 0.35, noise(x / 24, z / 24, this.seed + 400)) * 1.1;
      let acc = 0;
      for (const [type, chance] of table) {
        const def = PROPS[type];
        acc += chance * (def.clump ? clump : 1);
        if (roll >= acc) continue;
        if (this.slopeAt(x, z) < (def.maxSlope ?? 0.75)) {
          list.push({ id: `${key},${list.length}`, type, pos: [x, h - 0.05, z], yaw, scale: 0.8 + sc * 0.5, hp: def.hp || 1 });
        }
        break;
      }
    }
    this.propCache.set(key, list);
    return list;
  }
}
