// Procedural flat-shaded geometry. Every model in the game is code, so art can be reviewed in a PR.
// Vertex layout: position(3) normal(3) color(3) sway(1) glow(1)
import { TAU, cross, hash2, mat, norm, sub } from './math.js';

export const STRIDE = 11;
export const hex = (h) => [16, 8, 0].map((s) => (((h >> s) & 255) / 255) ** 2.2);

/**
 * Chainable shape builder. Options shared by every primitive:
 *   at:[x,y,z]  rot:[x,y,z]  size:number|[x,y,z]  glow:0..n  sway:0..1  vary:0..1 (per-face shade)
 */
export class Shape {
  constructor() { this.data = []; this.faces = 0; }

  tri(a, b, c, color, o = {}) {
    if (o.m) { a = mat.point(o.m, a); b = mat.point(o.m, b); c = mat.point(o.m, c); }
    const n = norm(cross(sub(b, a), sub(c, a)));
    const k = 1 + (hash2(this.faces++, 7) - 0.5) * (o.vary ?? 0.14);
    const col = typeof color === 'number' ? hex(color) : color;
    for (const p of [a, b, c]) this.data.push(...p, ...n, col[0] * k, col[1] * k, col[2] * k, o.sway || 0, o.glow || 0);
    return this;
  }

  quad(a, b, c, d, color, o) { return this.tri(a, b, c, color, o).tri(a, c, d, color, o); }

  #opts(o) { return { ...o, m: mat.trs(o.at || [0, 0, 0], o.rot, o.size ?? 1) }; }

  /** Box centred on `at`; `taper` scales the top face. */
  box(w, h, d, color, o = {}) {
    const q = this.#opts(o), t = o.taper ?? 1, x = w / 2, y = h / 2, z = d / 2, X = x * t, Z = z * t;
    const p = [[-x, -y, z], [x, -y, z], [X, y, Z], [-X, y, Z], [-x, -y, -z], [x, -y, -z], [X, y, -Z], [-X, y, -Z]];
    for (const [a, b, c, e] of [[0, 1, 2, 3], [5, 4, 7, 6], [1, 5, 6, 2], [4, 0, 3, 7], [3, 2, 6, 7], [4, 5, 1, 0]]) {
      this.quad(p[a], p[b], p[c], p[e], color, q);
    }
    return this;
  }

  /** Cylinder or cone standing on `at`: bottom radius r0, top radius r1. */
  cyl(r0, r1, h, seg, color, o = {}) {
    const q = this.#opts(o), cap = o.cap ?? color;
    for (let i = 0; i < seg; i++) {
      const a = (i / seg) * TAU, b = ((i + 1) / seg) * TAU;
      const a0 = [Math.sin(a) * r0, 0, Math.cos(a) * r0], b0 = [Math.sin(b) * r0, 0, Math.cos(b) * r0];
      const a1 = [Math.sin(a) * r1, h, Math.cos(a) * r1], b1 = [Math.sin(b) * r1, h, Math.cos(b) * r1];
      if (r0 > 0) this.tri(a0, b0, b1, color, q);
      if (r1 > 0) this.tri(a0, b1, a1, color, q);
      if (r1 > 0 && !o.open) this.tri([0, h, 0], a1, b1, cap, q);
      if (r0 > 0 && !o.open) this.tri([0, 0, 0], b0, a0, cap, q);
    }
    return this;
  }

  /** Lumpy low-poly ball centred on `at`. */
  ball(r, color, o = {}) {
    const q = this.#opts(o), rings = o.rings ?? 4, seg = o.seg ?? 7, j = o.jitter ?? 0.12, seed = o.seed ?? 1;
    const at = (i, k) => {
      const v = (i / rings) * Math.PI, u = ((k + (i % 2) * 0.5) / seg) * TAU;
      const R = r * (1 + (hash2(i * 31 + (i % rings ? k % seg : 0), seed, 5) - 0.5) * 2 * j);
      return [Math.sin(v) * Math.sin(u) * R, Math.cos(v) * R, Math.sin(v) * Math.cos(u) * R];
    };
    for (let i = 0; i < rings; i++) for (let k = 0; k < seg; k++) {
      const a = at(i, k), b = at(i + 1, k), c = at(i + 1, k + 1), d = at(i, k + 1);
      if (i < rings - 1) this.tri(a, b, c, color, q);
      if (i > 0) this.tri(a, c, d, color, q);
    }
    return this;
  }

  build() { return new Float32Array(this.data); }
}
