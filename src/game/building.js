// Placed building pieces: snapping, structural support, collision.
import { add, dist, distXZ, mat, rotY, sub } from '../engine/math.js';
import { PIECES } from '../content/pieces.js';

const COLLAPSE = 0.25, STEP = 0.5;

export class Building {
  /** @param groundAt (x, z) => terrain height */
  constructor(groundAt, saved = []) {
    this.groundAt = groundAt; this.list = []; this.nextId = 1;
    for (const p of saved) if (PIECES[p.type]) this.#insert({ ...p });
    this.solve();
  }

  #insert(p) { p.id ??= this.nextId; this.nextId = Math.max(this.nextId, p.id + 1); p.hp ??= PIECES[p.type].hp; p.aabb = aabb(p); this.list.push(p); return p; }
  near(pos, r) { return this.list.filter((p) => dist(p.pos, pos) < r); }

  /** Place a piece. Returns {piece} or, when it cannot stand, {fell:true} without keeping it. */
  place(type, pos, yaw) {
    const p = this.#insert({ type, pos: [...pos], yaw });
    this.solve();
    if (p.support < COLLAPSE) { this.list.splice(this.list.indexOf(p), 1); return { fell: true }; }
    return { piece: p };
  }

  /** Remove a piece; returns every piece that collapsed as a result. */
  remove(piece) {
    this.list = this.list.filter((p) => p !== piece);
    const lost = [];
    for (;;) {
      this.solve();
      const weak = this.list.filter((p) => p.support < COLLAPSE);
      if (!weak.length) return lost;
      lost.push(...weak); this.list = this.list.filter((p) => !weak.includes(p));
    }
  }

  onGround(p) {
    const def = PIECES[p.type], pts = [[0, 0, 0], ...(def.snaps || [])];
    return pts.some((s) => { const w = add(p.pos, rotY(s, p.yaw)); return w[1] - this.groundAt(w[0], w[2]) < 0.35; });
  }

  /** Support: 1 on the ground, multiplied by each piece's `span` for every step away from it. */
  solve() {
    const l = this.list, links = l.map(() => []);
    for (let i = 0; i < l.length; i++) for (let j = i + 1; j < l.length; j++) if (touches(l[i].aabb, l[j].aabb)) { links[i].push(j); links[j].push(i); }
    const open = [];
    l.forEach((p, i) => { p.support = this.onGround(p) ? 1 : 0; if (p.support) open.push(i); });
    while (open.length) {
      const i = open.pop();
      if (PIECES[l[i].type].grounded) continue; // furniture carries nothing
      for (const j of links[i]) {
        const s = l[i].support * (PIECES[l[j].type].span ?? 0.8);
        if (s > l[j].support + 1e-4) { l[j].support = s; open.push(j); }
      }
    }
  }

  /** Snap `pos` so that a snap point of `type` meets the nearest existing snap point. */
  snap(type, pos, yaw, reach = 1.1) {
    const mine = PIECES[type].snaps;
    if (!mine) return null;
    let best = null, bestD = reach;
    for (const p of this.near(pos, 5)) for (const s of PIECES[p.type].snaps || []) {
      const world = add(p.pos, rotY(s, p.yaw));
      for (const m of mine) {
        const candidate = sub(world, rotY(m, yaw)), d = dist(candidate, pos);
        if (d < bestD - 1e-3 && !this.list.some((q) => q.type === type && dist(q.pos, candidate) < 0.1 && Math.abs(Math.sin((q.yaw - yaw) / 2)) < 0.1)) { best = candidate; bestD = d; }
      }
    }
    return best;
  }

  #solidBoxes(p) { const d = PIECES[p.type]; return d.doorBox && !p.open ? [...d.boxes, d.doorBox] : d.boxes; }

  /** Is a world point inside any solid? Used by the camera, projectiles and aiming. */
  hitPoint(pt) {
    for (const p of this.list) {
      if (distXZ(p.pos, pt) > 2.2 || Math.abs(p.pos[1] - pt[1]) > 3) continue;
      const q = rotY(sub(pt, p.pos), -p.yaw), ramp = PIECES[p.type].ramp;
      if (ramp) { if (Math.abs(q[0]) < 1 && Math.abs(q[2]) < 1 && Math.abs(q[1] - (1 - q[2]) - 0.05) < 0.16) return p; continue; }
      if (this.#solidBoxes(p).some(([x, y, z, w, h, d]) => Math.abs(q[0] - x) < w / 2 && Math.abs(q[1] - y) < h / 2 && Math.abs(q[2] - z) < d / 2)) return p;
    }
    return null;
  }

  /** Push a standing cylinder out of walls. Mutates pos; returns {floor, ceiling} heights around it. */
  collide(pos, radius, height) {
    let floor = -Infinity, ceiling = Infinity;
    for (const p of this.list) {
      if (distXZ(p.pos, pos) > 2.6 + radius) continue;
      const def = PIECES[p.type];
      let q = rotY(sub(pos, p.pos), -p.yaw);
      if (def.ramp) {
        if (Math.abs(q[0]) < 1 + radius * 0.3 && Math.abs(q[2]) < 1 + radius * 0.3) {
          const y = Math.min(2, Math.max(0, 1 - q[2])) + 0.1;
          if (q[1] > y - 0.7) floor = Math.max(floor, p.pos[1] + y);
        }
        continue;
      }
      for (const [x, y, z, w, h, d] of this.#solidBoxes(p)) {
        const dx = q[0] - x, dz = q[2] - z, top = y + h / 2, bottom = y - h / 2;
        if (Math.abs(dx) >= w / 2 + radius || Math.abs(dz) >= d / 2 + radius) continue;
        if (q[1] >= top - STEP) { if (Math.abs(dx) < w / 2 + radius * 0.4 && Math.abs(dz) < d / 2 + radius * 0.4) floor = Math.max(floor, p.pos[1] + top); continue; }
        if (q[1] + height <= bottom) { ceiling = Math.min(ceiling, p.pos[1] + bottom); continue; }
        if (h < 0.3 && d > 1) { ceiling = Math.min(ceiling, p.pos[1] + bottom); continue; } // slab overhead: bump, do not shove sideways
        const px = w / 2 + radius - Math.abs(dx), pz = d / 2 + radius - Math.abs(dz);
        const push = px < pz ? [Math.sign(dx || 1) * px, 0, 0] : [0, 0, Math.sign(dz || 1) * pz];
        const out = rotY(push, p.yaw);
        pos[0] += out[0]; pos[2] += out[2];
        q = rotY(sub(pos, p.pos), -p.yaw);
      }
    }
    return { floor, ceiling };
  }

  covered(pos) {
    return this.list.some((p) => (p.type === 'roof' || p.type === 'floor') && p.pos[1] > pos[1] + 1 && distXZ(p.pos, pos) < 1.5);
  }

  save() { return this.list.map(({ id, type, pos, yaw, hp, open, items }) => ({ id, type, pos, yaw, hp, open, items })); }
}

export const pieceMatrix = (p) => mat.trs(p.pos, [0, p.yaw, 0]);

function aabb(p) {
  const lo = [1e9, 1e9, 1e9], hi = [-1e9, -1e9, -1e9];
  for (const [x, y, z, w, h, d] of PIECES[p.type].boxes) for (const i of [-1, 1]) for (const k of [-1, 1]) {
    const c = add(p.pos, rotY([x + (i * w) / 2, y, z + (k * d) / 2], p.yaw));
    for (const a of [0, 2]) { lo[a] = Math.min(lo[a], c[a]); hi[a] = Math.max(hi[a], c[a]); }
    lo[1] = Math.min(lo[1], c[1] - h / 2); hi[1] = Math.max(hi[1], c[1] + h / 2);
  }
  return [lo, hi];
}
const touches = (a, b, e = 0.1) => [0, 1, 2].every((k) => a[0][k] - e < b[1][k] && b[0][k] - e < a[1][k]);
