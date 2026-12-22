// Sculpts the four creatures: node tools/art/creatures.mjs [name...]
import { Body, add, sub, mul, dot, cross, unit, len, mix, shade, blend, along } from './lib.mjs';
import fs from 'node:fs';

// ---- chance and noise
let state = 1;
const seed = n => { state = n * 7919 + 13; };
const rnd = (a = 0, b = 1) => { state = (Math.imul(state, 1103515245) + 12345) & 0x7fffffff; return a + (b - a) * ((state >> 8) & 0xffff) / 65536; };
const hash = (x, y, z) => { const s = Math.sin(x * 127.1 + y * 311.7 + z * 74.7) * 43758.5453; return s - Math.floor(s); };
const noise = p => {
  const i = p.map(Math.floor), f = p.map((v, k) => { const t = v - i[k]; return t * t * (3 - 2 * t); }); let s = 0;
  for (let k = 0; k < 8; k++) { const o = [k & 1, k >> 1 & 1, k >> 2]; s += hash(i[0] + o[0], i[1] + o[1], i[2] + o[2]) * o.reduce((w, v, j) => w * (v ? f[j] : 1 - f[j]), 1); }
  return s;
};
const fbm = p => noise(p) * 0.6 + noise(mul(p, 2.3)) * 0.28 + noise(mul(p, 5.1)) * 0.12;
const step = (a, b, v) => { const t = Math.max(0, Math.min(1, (v - a) / (b - a))); return t * t * (3 - 2 * t); };
const lerp = (a, b, t) => a.map((v, i) => mix(v, b[i], t));
const pick = a => a[Math.floor(rnd(0, a.length))];
/** Smooth curve through points, resampled to `n`. */
const curve = (pts, n) => Array.from({ length: n }, (_, k) => {
  const t = k / (n - 1) * (pts.length - 1), i = Math.min(Math.floor(t), pts.length - 2), u = t - i, P = j => pts[Math.max(0, Math.min(pts.length - 1, j))];
  return P(i).map((_, c) => { const [a, b, d, e] = [P(i - 1)[c], P(i)[c], P(i + 1)[c], P(i + 2)[c]]; return 0.5 * (2 * b + (d - a) * u + (2 * a - 5 * b + 4 * d - e) * u * u + (3 * b - a - 3 * d + e) * u ** 3); });
});

// ---- surfaces
const quad = (a, b, c, d, color, o = {}) => ({ op: 'quad', a, b, c, d, color, vary: 0, ...o });
/** Quads over rows of points; `paint(i, j, centre)` gives the colour, or null for a hole. */
const grid = (g, paint, { flip = false, close = false, ...o } = {}) => {
  const out = [];
  for (let i = 0; i + 1 < g.length; i++) for (let j = 0; j + (close ? 0 : 1) < g[i].length; j++) {
    const k = (j + 1) % g[i].length, q = [g[i][j], g[i][k], g[i + 1][k], g[i + 1][j]], c = paint(i, j, mul(q.reduce(add), 0.25));
    if (c !== null) out.push(quad(...(flip ? q.reverse() : q), c, o));
  }
  return out;
};
const cap = (ring, color, flip, o = {}) => { const c = mul(ring.reduce(add), 1 / ring.length); return ring.map((p, i) => { const q = ring[(i + 1) % ring.length]; return { op: 'tri', a: c, b: flip ? q : p, c: flip ? p : q, color, vary: 0.1, ...o }; }); };
/** Rings around a path: `radius(t, angle)` shapes the section, `paint(t, j)` its colour. */
const limb = (path, seg, radius, paint, o = {}) => {
  let side = null; const n = path.length - 1;
  const g = path.map((p, i) => {
    const d = unit(sub(path[Math.min(i + 1, n)], path[Math.max(i - 1, 0)])); side ??= Math.abs(d[1]) > 0.8 ? [1, 0, 0] : [0, 1, 0]; side = unit(sub(side, mul(d, dot(side, d)))); const up = cross(d, side);
    return Array.from({ length: seg }, (_, j) => { const a = j / seg * Math.PI * 2, r = radius(i / n, a, j); return add(p, add(mul(side, Math.cos(a) * r), mul(up, Math.sin(a) * r))); });
  });
  return [...grid(g, (i, j, p) => paint(i / n, j, p), { close: true, ...o }), ...cap(g[0], shade(paint(0, 0, path[0]), 0.7), true, o), ...cap(g[n], shade(paint(1, 0, path[n]), 0.8), false, o)];
};
/** A convex stone cut by planes [normal, distance], its edges worn by `bevel`. `put` maps local points into the model. */
const poly = (planes, bevel, color, put, o = {}) => {
  const facet = (all, k) => {
    const [n, d] = all[k], u = unit(cross(n, Math.abs(n[1]) < 0.8 ? [0, 1, 0] : [1, 0, 0])), v = cross(n, u);
    let f = [[-9, -9], [9, -9], [9, 9], [-9, 9]].map(([x, y]) => add(mul(n, d), add(mul(u, x), mul(v, y))));
    all.forEach(([m, e], j) => {
      if (j === k || !f.length) return; const g = [];
      f.forEach((p, i) => { const q = f[(i + 1) % f.length], a = dot(p, m) - e, b = dot(q, m) - e; if (a <= 1e-7) g.push(p); if ((a < -1e-7 && b > 1e-7) || (a > 1e-7 && b < -1e-7)) g.push(lerp(p, q, a / (a - b))); });
      f = g;
    });
    return f;
  };
  let all = planes.map(([n, d]) => [unit(n), d]); const base = all.length;
  if (bevel) {
    const fs = all.map((_, k) => facet(all, k)), extra = [];
    for (let i = 0; i < base; i++) for (let j = i + 1; j < base; j++) {
      const on = fs[i].filter(p => Math.abs(dot(p, all[j][0]) - all[j][1]) < 1e-5); if (on.length < 2 || dot(all[i][0], all[j][0]) > 0.93) continue;
      const n = unit(add(all[i][0], all[j][0])); extra.push([n, dot(n, on[0]) - bevel * rnd(0.5, 1.4)]);
    }
    all = [...all, ...extra];
  }
  return all.flatMap((_, k) => {
    const f = facet(all, k), c = shade(typeof color === 'function' ? color(all[k][0]) : color, k < base ? rnd(0.82, 1.1) : rnd(1.08, 1.28)), out = [];
    for (let i = 1; i + 1 < f.length; i++) if (len(cross(sub(f[i], f[0]), sub(f[i + 1], f[0]))) > 1e-7) out.push({ op: 'tri', a: put(f[0]), b: put(f[i]), c: put(f[i + 1]), color: c, vary: 0.05, ...o });
    return out;
  });
};
/** Local frame: Y runs along `d`, Z leans toward `front`. */
const frame = (at, d = [0, 1, 0], front = [0, 0, 1]) => { const y = unit(d), z0 = sub(front, mul(y, dot(front, y))), z = unit(len(z0) < 0.05 ? cross(y, [1, 0, 0]) : z0), x = cross(y, z); return p => add(at, add(mul(x, p[0]), add(mul(y, p[1]), mul(z, p[2])))); };
/** Rough block of half sizes `h`. */
const stone = (put, h, color, { cuts = 6, bevel = 0.08, skew = 0.14, ...o } = {}) => {
  const j = () => rnd(-skew, skew), reach = n => Math.abs(n[0]) * h[0] + Math.abs(n[1]) * h[1] + Math.abs(n[2]) * h[2];
  const p = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]].map((n, i) => [unit(add(n, [j(), j(), j()])), h[i >> 1]]);
  for (let i = 0; i < cuts; i++) { const s = () => rnd() < 0.5 ? -1 : 1, n = unit([s() * rnd(0.3, 1) / h[0], s() * rnd(0.1, 1) / h[1], s() * rnd(0.3, 1) / h[2]]); p.push([n, reach(n) * rnd(0.66, 0.86)]); }
  return poly(p, bevel * Math.min(...h), color, put, o);
};
/** Six-sided skyglass snapped off at a slant. */
const crystal = (a, b, r, color, o = {}) => {
  const L = len(sub(b, a)), p = [];
  for (let i = 0; i < 6; i++) { const t = i / 6 * Math.PI * 2 + rnd(-0.15, 0.15); p.push([[Math.cos(t), 0.09, Math.sin(t)], r * rnd(0.72, 1.1)]); }
  p.push([[0, -1, 0], 0], [[rnd(0.7, 1.3), 0.8, rnd(-0.6, 0.6)], L * 0.62], [[rnd(-1.4, -0.7), 0.8, rnd(-0.8, 0.8)], L * 0.64]);
  return poly(p, 0, color, frame(a, sub(b, a), [rnd(-1, 1), 0.2, rnd(-1, 1)]), o);
};
const rope = (path, r, color = 0x7a6748, o = {}) => ({ op: 'tube', path, r: [r], seg: 5, color, smooth: true, vary: 0.5, ...o });
/** Lashing: `n` turns around the axis `d` through `c`. */
const lash = (c, d, r, n, thick, color) => { const f = frame(c, d); return Array.from({ length: n }, (_, k) => rope(Array.from({ length: 11 }, (_, i) => { const a = i / 10 * Math.PI * 2 + k; return f([Math.cos(a) * r * (1 + (k % 2) * 0.03), (k - (n - 1) / 2) * thick * 1.85 + Math.sin(a) * thick * 0.6, Math.sin(a) * r]); }), thick, shade(color, rnd(0.6, 1.1)), { seg: 4 })); };
const chain = (path, size, color) => {
  const out = [], at = [path[0]]; let run = size * 1.45;
  for (let i = 1; i < path.length; i++) { const L = len(sub(path[i], path[i - 1])); for (; run < L; run += size * 1.45) at.push(lerp(path[i - 1], path[i], run / L)); run -= L; }
  for (let i = 1; i + 1 < at.length; i++) { const f = frame(at[i], sub(at[i + 1], at[i - 1]), i % 2 ? [1, 0, 0.3] : [-0.3, 0, 1]); out.push({ op: 'tube', path: [...Array(6)].map((_, j) => { const a = j / 5 * Math.PI * 2 + 0.5; return f([Math.cos(a) * size * 0.52, Math.sin(a) * size, 0]); }), r: [size * 0.2], seg: 4, color: shade(color, rnd(0.7, 1.2)), vary: 0.2 }); }
  return out;
};
const barnacle = (p, n, r) => ({ op: 'lathe', profile: [[r, 0], [r * 0.78, r * 0.55], [r * 0.45, r * 0.95], [0, r * 0.4]], seg: 5, color: pick([0x6b665b, 0x5a5850, 0x767062, 0x50524f]), at: p, rot: along(n), vary: 0.3 });
/** Cushions of moss with short hanging threads. */
const moss = (p, n, r) => {
  const c = pick([0x2f3a20, 0x394224, 0x283320, 0x444828]);
  return [{ op: 'ball', r, color: c, rings: 4, seg: 7, jitter: 0.22, seed: Math.floor(rnd(1, 900)), at: p, rot: along(n), size: [1, 0.5, 1], vary: 0.35 },
    ...Array.from({ length: 4 }, () => { const a = rnd(0, 6.28), q = add(p, [Math.cos(a) * r * 0.8, 0, Math.sin(a) * r * 0.8]), l = r * rnd(0.6, 1.5); return { op: 'cyl', r0: r * 0.1, r1: 0, h: l, seg: 3, color: shade(c, 0.8), at: q, rot: [Math.PI + rnd(-0.15, 0.15), rnd(0, 6), 0] }; })];
};
/** One clump of wool: a bellied, tapering strip that hangs from `p` and ends in a twisted point. */
const lock = (p, n, L, w, color, rows, pull) => {
  let t = pull ?? add([rnd(-0.35, 0.35), -1, rnd(-0.45, 0.1)], mul(n, 0.12)); t = unit(sub(t, mul(n, dot(t, n) * 0.85)));
  const s = unit(cross(t, n)), sway = rnd(-0.35, 0.35), puff = rnd(0.22, 0.5), fall = rnd(0.1, 0.5), tone = rnd(0.86, 1.12);
  const g = Array.from({ length: rows + 1 }, (_, i) => {
    const k = i / rows, W = w * [0.7, 1.05, 1, 0.86, 0.66, 0.42, 0.3][Math.round(k * 6)], c = add(add(p, mul(t, L * k)), add(mul(n, L * puff * Math.sin(k * 2.6) * 0.55), add(mul(s, sway * w * 2.2 * k * k), [0, -L * fall * k * k * 0.5, 0])));
    // The end splits into two uneven strings.
    const last = i === rows, us = last ? [-1, -0.98, 0.1, 0.9, 0.92] : [-1, -0.45, 0.1, 0.55, 1];
    return us.map((u, j) => add(c, add(mul(s, u * W), add(mul(n, W * ((1 - u * u) * 0.62 - (j === 2 ? 0.3 : 0))), mul(t, last ? [0, 0, -L * 0.3, -L * 0.1, -L * 0.1][j] : 0)))));
  });
  const f = cross(sub(g[1][3], g[1][1]), sub(g[2][2], g[1][2]));
  return grid(g, (i, j) => shade(color, tone * (0.6 + 0.6 * Math.sin((i + 1) / rows * 2.4)) * (j === 1 ? 0.93 : 1)), { flip: dot(f, n) < 0 });
};

const count = m => m.reduce((s, p) => s + ({ tri: 1, quad: 2, box: p.bevel ? 44 : 12, tube: 2 * p.seg * (p.path?.length ?? 0), lathe: 2 * p.seg * ((p.profile?.length ?? 1) - 1), ball: 2 * (p.seg ?? 7) * ((p.rings ?? 4) - 1), cyl: 4 * p.seg - (p.r1 ? 0 : 2 * p.seg), rock: 4 * (p.detail ?? 9) * ((p.detail ?? 9) - 1) }[p.op] ?? 0), 0);
const file = name => new URL(`../../content/bodies/${name}.json`, import.meta.url);
const save = (name, b) => { b.cloak = {}; fs.writeFileSync(file(name), b.json().replace(/ +"cloak".*/, '')); console.log(name, b.trims.reduce((s, t) => s + count(t.model), 0), 'triangles of trims,', Math.round(fs.statSync(file(name)).size / 1024), 'kB'); };
const old = name => JSON.parse(fs.readFileSync(file(name))).bones;
const make = {};

// ---- Wooldrop: a heavy drop of matted wool on three wiry legs
make.wooldrop = () => {
  seed(5); const b = new Body({ cell: 0.03, melt: 0.09, bones: old('wooldrop') }), W = [0x857a68, 0x93876f, 0x6f6555, 0xa0947c];
  b.layer('wool', { bone: 'body', color: 0x2b251d, material: 'hair', cell: 0.045, melt: 0.1 });
  b.put('wool', [0, 0.67, -0.17], [0, 0.72, 0.16], 0.36, 0.3).put('wool', [0, 0.85, -0.2], [0, 1.03, -0.27], 0.26, 0.1).put('wool', [0, 0.78, 0.2], [0, 0.88, 0.42], 0.24, 0.135);
  b.layer('head', { bone: 'head', color: 0x3a322d, material: 'skin', cell: 0.014, melt: 0.035 });
  b.put('head', [0, 0.9, 0.45], [0, 0.885, 0.6], 0.1, 0.082).put('head', [0, 0.885, 0.6], [0, 0.765, 0.8], 0.07, 0.046).put('head', [0, 0.765, 0.8], [0, 0.735, 0.835], 0.048, 0.04)
    .put('head', [0, 0.835, 0.57], [0, 0.73, 0.77], 0.055, 0.028, { color: 0x2c2623 })
    .put('head', [0.05, 0.925, 0.61], [0.05, 0.875, 0.69], 0.03, 0.012, { mirror: true, color: 0x463c34 })
    .put('head', [0, 0.95, 0.6], [0, 0.835, 0.765], 0.024, 0.016, { color: 0x5a4c40 })
    .put('head', [0.045, 0.85, 0.62], [0.028, 0.79, 0.74], 0.03, 0.014, { mirror: true });
  for (const s of [1, -1]) {
    b.carve('head', [s * 0.083, 0.893, 0.645], [s * 0.083, 0.891, 0.65], 0.019, 0.019).carve('head', [s * 0.043, 0.76, 0.853], [s * 0.036, 0.774, 0.845], 0.009, 0.007).carve('head', [s * 0.06, 0.757, 0.755], [s * 0.03, 0.728, 0.86], 0.006, 0.006);
    b.paint('head', 0x1d1917, [s * 0.075, 0.888, 0.64], [s * 0.07, 0.86, 0.68], 0.018, 0.006);
  }
  b.paint('head', 0x1c1817, [0, 0.745, 0.84], [0, 0.755, 0.87], 0.035, 0.03);
  for (const s of [1, -1]) b.trim('head', 'eye', [[{ op: 'ball', r: 0.0185, color: 0x17110d, rings: 6, seg: 10, jitter: 0, smooth: true, at: [s * 0.071, 0.892, 0.643] }, { op: 'ball', r: 0.0105, color: 0x9a6a30, rings: 5, seg: 8, jitter: 0, size: [0.4, 0.7, 1], at: [s * 0.0855, 0.893, 0.646] }]]);
  // Long ears, thin at the edge.
  for (const s of [1, -1]) {
    const g = Array.from({ length: 10 }, (_, i) => { const t = i / 9, w = 0.066 * Math.sin(Math.PI * Math.min(1, 0.2 + t * 0.72)) ** 0.8 * (i === 6 ? 0.84 : 1), y = 0.96 - t * 0.43; return Array.from({ length: 6 }, (_, j) => { const u = j / 5 * 2 - 1; return [s * (0.1 + 0.075 * Math.sin(t * 2.2) - 0.02 * u * u + 0.012 * Math.sin(t * 9)), y + 0.02 * u, 0.52 + u * w - t * 0.05]; }); });
    const back = g.map(r => r.map(p => add(p, [-s * 0.007, 0, 0])));
    b.trim(s > 0 ? 'earL' : 'earR', 'skin', [grid(g, (i, j) => shade(j === 0 || j === 4 ? 0x241d19 : 0x352b25, 1 - i * 0.045 + rnd(-0.05, 0.05)), { flip: s < 0 }), grid(back, () => 0x35231e, { flip: s > 0 })]);
  }
  // Wiry legs with split hooves.
  for (const [bone, x, z, k] of [['legA', 0.24, 0.2, 1], ['legB', -0.24, 0.2, 1], ['legC', 0, -0.32, -1]]) {
    const X = x * 1.06, bend = curve([[x, 0.54, z], [x * 1.03, 0.41, z + 0.018 * k], [X, 0.275, z + 0.038 * k], [X * 1.01, 0.18, z + 0.005 * k], [X * 1.02, 0.095, z - 0.016 * k], [X * 1.02, 0.045, z + 0.014]], 14), R = [0.088, 0.06, 0.038, 0.025, 0.0235, 0.034];
    const thick = t => { const v = t * 5, i = Math.min(4, Math.floor(v)); return mix(R[i], R[i + 1], step(0, 1, v - i)); };
    // Tendons stand out down the back of the shin.
    b.trim(bone, 'skin', [limb(bend, 12, (t, a) => thick(t) * (1 + 0.13 * Math.cos(a * 2) * step(0.3, 0.6, t) + 0.05 * Math.sin(a * 5 + t * 12)), (t, j) => shade(0x3b312b, 1 - 0.3 * t + rnd(-0.05, 0.05)))]);
    for (const s of [1, -1]) b.trim(bone, 'leather', [stone(frame([X * 1.02 + s * 0.025, 0.034, z + 0.034], [0, 1, -0.32], [s * 0.18, 0, 1]), [0.021, 0.037, 0.05], 0x211c1a, { cuts: 3, bevel: 0.2 })]);
    b.trim(bone, 'hair', Array.from({ length: 9 }, (_, i) => { const a = i * 0.7, d = [Math.cos(a), 0, Math.sin(a)]; return lock(add([X * 1.02, 0.115, z], mul(d, 0.02)), unit(add(d, [0, 0.2, 0])), 0.075, 0.017, 0x5b5142, 3); }));
  }
  // Locks: overlapping, sagging, clotted with mud toward the belly.
  const out = [], N = 250;
  for (let i = 0; i < N; i++) {
    const y = 1 - 2 * (i + 0.5) / N, a = i * 2.39996 + rnd(-0.12, 0.12), q = Math.sqrt(1 - y * y), d = [Math.cos(a) * q, y, Math.sin(a) * q], c = [0, 0.76, -0.06];
    if (y < -0.72) continue;
    const h = b.hit('wool', add(c, mul(d, 1.2)), mul(d, -1)); if (h.p[2] > 0.3) continue;
    const low = step(0.85, 0.42, h.p[1]), col = blend(pick(W), 0x3a3024, Math.min(0.85, low * rnd(0.35, 0.9)));
    out.push(lock(add(h.p, mul(h.n, -0.012)), h.n, rnd(0.17, 0.3) * (1 + low * 0.3), rnd(0.034, 0.064), col, 4));
  }
  // Neck: rings of shorter locks, each ring lying over the one behind.
  for (const [z, r] of [[0.24, 0.2], [0.33, 0.17], [0.42, 0.13]]) for (let i = 0; i < 13; i++) { const a = i / 13 * 6.283 + z * 9, d = [Math.sin(a), Math.cos(a), 0], c = [0, 0.79 + (z - 0.2) * 0.42, z], h = b.hit('wool', add(c, mul(d, 0.7)), mul(d, -1)); out.push(lock(add(h.p, mul(d, -0.012)), unit(add(d, [0, 0, 0.15])), rnd(0.15, 0.23), rnd(0.035, 0.055), shade(pick(W), d[1] < 0 ? 0.7 : 0.95), 4, [d[0] * 0.3, -0.9 + d[1] * 0.3, d[1] > 0.4 ? -0.9 : -0.25])); }
  // Chest, and the matted peak of the drop.
  for (let i = 0; i < 34; i++) { const x = ((i % 7) - 3 + rnd(-0.3, 0.3)) * 0.095, h = b.hit('wool', [x, 0.52 + Math.floor(i / 7) * 0.075 + rnd(-0.02, 0.02), 1.1], [0, 0, -1]); out.push(lock(add(h.p, [0, 0, -0.012]), h.n, rnd(0.17, 0.27), rnd(0.04, 0.06), shade(pick(W), 0.8), 4, [rnd(-0.3, 0.3), -1, 0.1])); }
  for (let i = 0; i < 12; i++) { const a = i * 2.4, d = unit([Math.sin(a), 0.35 + (i % 3) * 0.5, Math.cos(a) - 0.2]); out.push(lock(add([0, 1.03, -0.27], mul(d, 0.09)), d, rnd(0.17, 0.26), 0.05, pick(W), 5, [d[0] * 0.5, -0.5, -0.9])); }
  b.trim('body', 'cloth', out);
  // Collar and a forelock that half hides the brow.
  b.trim('head', 'cloth', Array.from({ length: 11 }, (_, i) => { const a = (i / 10 - 0.5) * 2.6; return lock([Math.sin(a) * 0.075, 0.915 + Math.cos(a) * 0.065, 0.5 + rnd(0, 0.03)], unit([Math.sin(a), Math.cos(a) * 0.8, 0.5]), rnd(0.11, 0.17), 0.03, shade(pick(W), 0.85), 6, [Math.sin(a) * 0.6, -0.3, 0.75]); }));
  // Burrs carried from the shore.
  b.trim('body', 'leather', [Array.from({ length: 7 }, (_, i) => { const d = unit([i % 2 ? 1 : -1, rnd(-0.3, 0.5), rnd(-1, 0.6)]), h = b.hit('wool', add([0, 0.7, -0.1], mul(d, 1.1)), mul(d, -1)); return { op: 'ball', r: rnd(0.014, 0.024), rings: 3, seg: 5, jitter: 0.4, seed: i, color: 0x4b3522, at: add(h.p, mul(h.n, 0.045)) }; })]);
  save('wooldrop', b);
};

// ---- Bramble: a rolling knot of thorny roots around a dark hollow
make.bramble = () => {
  seed(9); const b = new Body({ cell: 0.03, melt: 0.05, bones: old('bramble') }), O = [0, 0.58, 0], out = [], leaves = [], bark = [0x4a3b2b, 0x3d3023, 0x57452f, 0x352b22];
  b.trim('ball', 'cloth', [[{ op: 'rock', r: 0.25, color: 0x070505, detail: 7, rough: 0.3, cuts: 0.3, seed: 4, at: O }]]);
  const root = (path, r, tone, end = 0.35) => { const ph = rnd(0, 6); return limb(path, r > 0.03 ? 9 : 5, (t, a) => r * (1 + 0.18 * Math.sin(a * 3 + t * 9 + ph) + 0.16 * Math.sin(t * 23 + ph)) * mix(1, end, t ** 3) * mix(0.75, 1, step(0, 0.15, t)), (t, j) => shade(tone, (j % 3 ? 1 : 0.68) * rnd(0.82, 1.12))); };
  const thorn = (p, d, L) => { const s = unit(cross(d, [0.3, 1, 0.2])); return limb([p, add(p, mul(d, L * 0.45)), add(p, mul(d, L))].map((q, i) => add(q, mul(s, i * i * L * 0.07))), 5, t => L * 0.17 * (1 - t) ** 0.8 + 0.0008, t => blend(0x2a1f17, 0x7d6a4c, t * 0.9)); };
  for (let i = 0; i < 27; i++) {
    const n = unit([rnd(-1, 1), rnd(-1, 1), rnd(-1, 1)]), u = unit(cross(n, [0.3, 0.7, 0.2])), v = cross(n, u), turn = rnd(3, 5.6), a0 = rnd(0, 6.28), base = rnd(0.33, 0.45), big = i < 9, r = big ? rnd(0.036, 0.055) : rnd(0.013, 0.027), M = big ? 19 : 17, k = rnd(0, 6), off = rnd(-0.16, 0.16), fray = rnd(0.6, 0.9);
    const path = Array.from({ length: M }, (_, j) => { const t = j / (M - 1), a = a0 + turn * t, R = base + 0.05 * Math.sin(a * 2.7 + k) + 0.02 * Math.sin(a * 6.1 + k * 3) + (!big && t > 0.85 ? (t - 0.85) * fray : 0); return add(O, add(mul(add(mul(u, Math.cos(a)), mul(v, Math.sin(a))), R), mul(n, off + 0.09 * Math.sin(a * 1.9 + k)))); }).map(p => { const d = unit(sub(p, O)), near = step(0.72, 0.96, dot(d, unit([0, 0.1, 0.42]))); return add(O, mul(d, mix(len(sub(p, O)), Math.min(0.31, len(sub(p, O))), near))); });
    out.push(root(path, r, pick(bark), big ? 0.55 : 0.2));
    for (let j = 1; j + 1 < M; j++) if (rnd() < (big ? 0.62 : 0.36)) { const d = unit(add(unit(sub(path[j], O)), [rnd(-0.7, 0.7), rnd(-0.7, 0.7), rnd(-0.7, 0.7)])); out.push(thorn(add(path[j], mul(d, r * 0.5)), d, big ? rnd(0.08, 0.17) : rnd(0.04, 0.08))); }
    // Leaves cling where the roots cross.
    for (let j = 2; j < M; j += 2) if (rnd() < 0.62) {
      const o = unit(sub(path[j], O)), d = unit(add(mul(o, 0.35), [rnd(-1, 1), rnd(-1, 0.6), rnd(-1, 1)])), L = rnd(0.07, 0.13), s = mul(unit(cross(d, o)), L * rnd(0.26, 0.4)), p = add(path[j], mul(o, r)), up = mul(o, L * rnd(0.1, 0.3)), c = pick([0x5c2b18, 0x6b341b, 0x472619, 0x4d3520, 0x352219]), P = (f, h, w) => add(add(p, mul(d, L * f)), add(mul(up, h), mul(s, w)));
      const g = [[P(0, 0, 0), P(0, 0, 0), P(0, 0, 0)], [P(0.4, 1, -1), P(0.42, 0, 0), P(0.34, 1, 1)], [P(0.72, 1, -0.75), P(0.78, 0, 0), P(0.75, 0.4, 0.6)], [P(1.12, 0.9, 0), P(1.12, 0.9, 0), P(1.12, 0.9, 0)]];
      for (const flip of [false, true]) leaves.push(grid(g, () => shade(c, (flip ? 0.7 : 1) * rnd(0.8, 1.15)), { flip }));
    }
  }
  b.trim('ball', 'cloth', out); b.trim('ball', 'cloth', leaves);
  // The eye: resin welling out of a burl whose grain closes round it like lids.
  const E = [0, 0.68, 0.445], burl = [];
  for (let i = 0; i < 6; i++) { const R = 0.068 + i * 0.019, z = 0.052 - i * i * 0.0052; burl.push(limb(Array.from({ length: 19 }, (_, k) => { const a = k / 18 * 6.4 + i * 1.7, lid = 1 - 0.27 * Math.abs(Math.sin(a)) * (i < 3 ? 1.35 : 0.5); return add(E, [Math.cos(a) * R * 1.12 * (1 + 0.06 * Math.sin(a * 3 + i)), Math.sin(a) * R * lid - 0.01 * Math.cos(a * 2), z + 0.008 * Math.sin(a * 4 + i)]); }), 6, (t, a) => (0.0155 + i * 0.0024) * (1 + 0.2 * Math.sin(a * 2 + t * 21)), () => shade(i % 2 ? 0x3f3022 : 0x2b2119, rnd(0.8, 1.15)))); }
  for (let i = 0; i < 7; i++) { const a = i / 7 * 6.28 + 0.3, d = [Math.cos(a), Math.sin(a), 0]; burl.push(root(curve([add(E, mul(d, 0.12)), add(E, add(mul(d, 0.19), [0, 0, -0.03])), add(E, add(mul(d, 0.27), [rnd(-0.05, 0.05), 0, -0.14]))], 7), rnd(0.022, 0.034), pick(bark))); }
  for (const [a, L] of [[0.75, 0.1], [1.35, 0.12], [2.0, 0.11], [2.5, 0.08], [-0.6, 0.06], [-2.3, 0.07]]) burl.push(thorn(add(E, [Math.cos(a) * 0.12, Math.sin(a) * 0.1, 0.035]), unit([Math.cos(a), Math.sin(a), 0.75]), L));
  // A gnarled brow presses down on it.
  burl.push(root(curve([[-0.15, 0.035, 0.03], [-0.07, 0.062, 0.085], [0.02, 0.036, 0.1], [0.1, 0.005, 0.07], [0.15, -0.04, 0.02]].map(v => add(E, v)), 12), 0.034, 0x3a2d20, 0.6), root(curve([[-0.13, -0.05, 0.03], [-0.03, -0.068, 0.075], [0.07, -0.06, 0.06], [0.13, -0.01, 0.02]].map(v => add(E, v)), 9), 0.022, 0x2f251b, 0.7));
  b.trim('eye', 'cloth', burl);
  b.trim('eye', 'eye', [[{ op: 'ball', r: 0.07, color: 0x9c4c10, rings: 8, seg: 12, jitter: 0.02, smooth: true, glow: 1.5, at: add(E, [0, 0, 0.012]), vary: 0.2 }, { op: 'ball', r: 0.027, color: 0x1a0c06, rings: 5, seg: 8, jitter: 0, smooth: true, size: [0.6, 1.15, 0.5], at: add(E, [0, 0, 0.066]) },
    ...[[0.05, -0.07, 0.01], [0.044, -0.098, 0.007]].map(([x, y, r]) => ({ op: 'ball', r: r * 1.4, color: 0x7a3c0e, rings: 5, seg: 7, jitter: 0, smooth: true, glow: 0.35, size: [1, 1.9, 1], at: add(E, [x, y, 0.066]) }))]]);
  save('bramble', b);
};

// ---- Shardling: basalt that learned to walk, with skyglass breaking out of its back
make.shardling = () => {
  seed(21); const b = new Body({ cell: 0.03, melt: 0.05, bones: old('shardling') }), S = [0x292b2f, 0x303236, 0x23262b, 0x373839], G = [0x1f4446, 0x28514f, 0x193a3f, 0x31564f], body = [], glass = [], lit = [];
  const slab = (at, up, front, h, o) => stone(frame(at, up, front), h, pick(S), { cuts: 5, bevel: 0.12, ...o });
  // Hull and belly.
  body.push(slab([0, 0.69, -0.02], [0, 1, 0], [0, 0, 1], [0.35, 0.12, 0.33], { cuts: 9 }), slab([0, 0.54, -0.03], [0, 1, 0], [0, 0, 1], [0.27, 0.12, 0.28]));
  // Carapace: stubs of basalt column, tallest beside the ridge and stepping down to the edge.
  for (const [ring, n, y, h, tilt] of [[0.17, 5, 0.83, 0.115, 0.18], [0.33, 10, 0.765, 0.105, 0.5], [0.455, 13, 0.69, 0.075, 0.85]]) for (let i = 0; i < n; i++) {
    const a = (i + rnd(-0.18, 0.18)) / n * 6.283 + ring * 3, d = [Math.sin(a), 0, Math.cos(a)]; if (ring > 0.4 && Math.abs(d[0]) < 0.55 && d[2] > 0) continue;
    const w = ring * 3.35 / n * rnd(0.9, 1.15), put = frame([d[0] * ring * 1.08, y + rnd(-0.02, 0.035), d[2] * ring * 0.95 - 0.02], add([0, 1, 0], mul(d, tilt + rnd(-0.1, 0.1))), d), p = [], c = pick(S);
    for (let k = 0; k < 6; k++) p.push([[Math.cos(k * 1.0472 + 0.52), rnd(-0.03, 0.1), Math.sin(k * 1.0472 + 0.52)], w * rnd(0.8, 1.02)]);
    p.push([[rnd(-0.22, 0.22), 1, rnd(-0.22, 0.22)], h * rnd(0.75, 1.15)], [[0, -1, 0], h], [[rnd(-1, 1), 0.9, rnd(-1, 1)], h * rnd(0.95, 1.2)]);
    body.push(poly(p, 0.011, n => shade(c, 0.85 + 0.35 * n[1]), put));
  }
  // Brow and lower jaw, a slit of light between them.
  body.push(slab([0, 0.81, 0.4], [0, 1, 0.35], [0, -0.2, 1], [0.2, 0.05, 0.13], { cuts: 7 }), slab([0.16, 0.775, 0.36], [0.35, 1, 0.3], [0.5, 0, 1], [0.13, 0.05, 0.12]), slab([-0.17, 0.77, 0.36], [-0.35, 1, 0.3], [-0.5, 0, 1], [0.12, 0.055, 0.12]), slab([0, 0.655, 0.385], [0, 1, -0.2], [0, 0, 1], [0.2, 0.048, 0.1], { cuts: 7 }), slab([0, 0.725, 0.37], [0, 1, 0], [0, 0, 1], [0.21, 0.04, 0.085]));
  for (const s of [-1, 1]) for (let i = 0; i < 3; i++) body.push(slab([s * (0.035 + i * 0.055), 0.615 - i * 0.004, 0.45 - i * 0.02], [s * 0.1, 1, -0.35], [0, 0, 1], [0.021, 0.05 - i * 0.008, 0.02], { cuts: 3 }));
  lit.push({ op: 'box', w: 0.31, h: 0.02, d: 0.04, color: 0x63d6cf, at: [0, 0.728, 0.468], glow: 1.8, bevel: 0.006 });
  // Broken ridge.
  for (const [x, y, z, dx, dy, dz, r] of [[0, 0.8, 0.14, 0.05, 0.25, 0.06, 0.075], [0.03, 0.8, 0.02, 0.06, 0.42, -0.04, 0.085], [-0.05, 0.8, -0.1, -0.09, 0.62, -0.2, 0.105], [0.06, 0.78, -0.2, 0.13, 0.46, -0.24, 0.088], [-0.03, 0.74, -0.31, -0.03, 0.31, -0.25, 0.085], [-0.14, 0.78, -0.02, -0.2, 0.25, -0.02, 0.07], [0.16, 0.77, -0.08, 0.2, 0.24, -0.08, 0.075], [-0.15, 0.75, -0.24, -0.2, 0.2, -0.17, 0.045], [0.05, 0.7, -0.4, 0.06, 0.15, -0.2, 0.045], [0.1, 0.8, 0.12, 0.13, 0.14, 0.05, 0.035], [-0.09, 0.8, 0.1, -0.1, 0.16, 0.06, 0.038]]) glass.push(crystal([x, y, z], [x + dx, y + dy, z + dz], r, pick(G), {}));
  // Thin light under the plates, seen only through the gaps.
  for (const [ring, y] of [[0.25, 0.86], [0.41, 0.775]]) lit.push(...grid([0, 1].map(k => Array.from({ length: 25 }, (_, i) => { const a = i / 24 * 6.283; return [Math.sin(a) * (ring + k * 0.05) * 1.06, y - k * 0.03, Math.cos(a) * (ring + k * 0.05) * 0.94 - 0.02]; })), (i, j) => hash(j, ring, 3) < 0.6 ? 0x2f9a94 : null, { flip: true, glow: 1.2 }));
  b.trim('body', 'leather', body); b.trim('body', 'eye', glass); b.trim('body', 'cloth', [lit]);
  // Claws: the left one crushes, the right one cuts.
  const claw = (bone, s, k) => {
    const o = [], P = (x, y, z) => [s * x, y, z];
    o.push(slab(P(0.4, 0.73, 0.33), P(0.5, 0.05, 0.8), [0, 1, 0], [0.065, 0.1, 0.07]), slab(P(0.5, 0.71, 0.46), P(0.35, -0.12, 0.9), [0, 1, 0], [0.075 * k, 0.115, 0.08 * k]));
    o.push(slab(P(0.54, 0.69, 0.64), P(-0.05, -0.05, 1), [0, 1, 0], [0.105 * k, 0.15, 0.125 * k], { cuts: 9 }), slab(P(0.6, 0.77, 0.63), P(-0.1, -0.02, 1), [s * 0.5, 1, 0], [0.07 * k, 0.115, 0.045 * k]));
    // The upper finger is glass set in stone, the lower one plain rock with worn teeth.
    const upper = poly([[[1, 0.1, 0], 0.045 * k], [[-1, 0.1, 0], 0.045 * k], [[0, 0.42, 1], 0.1 * k], [[0, -0.05, -1], 0.035 * k], [[0.6, 0.3, 0.6], 0.075 * k], [[-0.6, 0.3, 0.6], 0.075 * k], [[0, -1, 0], 0.03], [[0.1, 1, -0.5], 0.26 * k]], 0, pick(G), frame(P(0.53, 0.745, 0.76), P(-0.18, -0.12, 1), [0, 1, 0]), {});
    o.push(poly([[[1, 0.16, 0], 0.05 * k], [[-1, 0.16, 0], 0.05 * k], [[0, 0.32, -1], 0.07 * k], [[0, 0.02, 1], 0.022 * k], [[0, -1, 0], 0.03], [[0.1, 1, 0.55], 0.23 * k]], 0.012, S[1], frame(P(0.54, 0.62, 0.76), P(-0.16, 0.1, 1), [0, 1, 0])), slab(P(0.53, 0.755, 0.74), P(-0.1, 0, 1), [0, 1, 0], [0.06 * k, 0.05, 0.055 * k]));
    for (let i = 0; i < 3; i++) o.push(slab(P(0.525 - i * 0.012, 0.66 + i * 0.006, 0.82 + i * 0.05 * k), [0, 1, 0], [0, 0, 1], [0.016, 0.026 - i * 0.004, 0.018], { cuts: 2 }));
    b.trim(bone, 'leather', o); b.trim(bone, 'eye', [upper]); b.trim(bone, 'cloth', [[{ op: 'ball', r: 0.05, color: 0x3aa9a6, glow: 0.8, at: P(0.455, 0.72, 0.395), rings: 4, seg: 6 }]]);
  };
  claw('clawL', 1, 1.22); claw('clawR', -1, 0.86);
  // Legs: haunch, knee block, blade that ends in a point.
  [[1, 1], [-1, 1], [1, -1], [-1, -1]].forEach(([s, f], i) => {
    const P = (x, y, z) => [s * x, y, f * z], hip = P(0.36, 0.66, 0.25), knee = P(0.77, 0.75 + rnd(-0.03, 0.03), 0.46), foot = P(1.06, 0.0, 0.7), o = [], d = sub(knee, hip), e = sub(foot, knee), bone = 'leg' + i;
    o.push(slab(lerp(hip, knee, 0.2), d, [0, 1, 0], [0.1, 0.13, 0.095]), slab(lerp(hip, knee, 0.66), d, [0, 1, 0], [0.085, 0.14, 0.1]), slab(knee, add(unit(d), [0, 0.6, 0]), P(1, 0, 0.6), [0.095, 0.11, 0.1], { cuts: 7 }), slab(lerp(knee, foot, 0.27), e, P(1, 0, 0.6), [0.08, 0.19, 0.092]));
    const q = lerp(knee, foot, 0.45), L = len(sub(foot, q)), blade = [[1, 0], [-1, 0], [0, 1], [0, -1], [0.7, 0.7], [-0.7, 0.7]].map(([x, z]) => [[x, 0.062 / L, z], 0.07 * (x && z ? 1.12 : 1)]);
    o.push(poly([...blade, [[0, -1, 0], 0.05], [[0, 1, 0], L]], 0.008, S[2], frame(q, e, P(1, 0, 0.6))), slab(P(0.81, 0.83, 0.49), P(0.4, 1, 0.2), P(1, 0, 0), [0.04, 0.07, 0.04]));
    b.trim(bone, 'leather', o); b.trim(bone, 'cloth', [[{ op: 'ball', r: 0.045, color: 0x3aa9a6, glow: 0.7, at: lerp(hip, knee, 0.43), rings: 4, seg: 6 }]]); b.trim(bone, 'eye', [crystal(P(0.76, 0.78, 0.44), P(0.82, 0.97 + rnd(-0.05, 0.03), 0.43), 0.035, pick(G), {})]);
  });
  save('shardling', b);
};

// ---- The Old Toller: a cracked lighthouse bell on four legs of quay stone and ship's timber
make.toller = () => {
  seed(33); const b = new Body({ cell: 0.05, melt: 0.1, bones: old('toller') }), B = 2.4, SEG = 96, TAU = Math.PI * 2;
  const prof = [[1.99, 0], [2.0, 0.08], [1.93, 0.2], [1.8, 0.36], [1.79, 0.42], [1.72, 0.47], [1.63, 0.62], [1.55, 0.8], [1.48, 1.0], [1.425, 1.2], [1.38, 1.4], [1.35, 1.52], [1.39, 1.56], [1.385, 1.64], [1.33, 1.68], [1.29, 1.82], [1.23, 1.97], [1.13, 2.13], [0.98, 2.29], [0.78, 2.42], [0.55, 2.5], [0.3, 2.54]];
  const outer = y => { let i = 0; while (i < prof.length - 2 && prof[i + 1][1] < y) i++; const [a, c] = [prof[i], prof[i + 1]]; return mix(a[0], c[0], Math.max(0, Math.min(1, (y - a[1]) / (c[1] - a[1])))); };
  // The rim is bitten; at the front a whole piece is gone, which is where the lamp looks out.
  const wrap = a => Math.atan2(Math.sin(a), Math.cos(a));
  const bite = a => { a = wrap(a); const gap = Math.max(0, 1 - Math.abs(a - 0.05) / 0.5); return (gap ? 0.2 + 0.82 * gap ** 0.75 + 0.11 * Math.sin(a * 31) : 0) + (Math.abs(a - 2.2) < 0.18 ? 0.17 + 0.05 * Math.sin(a * 40) : 0) + (Math.abs(a + 1.5) < 0.12 ? 0.11 : 0) + 0.025 * noise([a * 9, 0, 3]); };
  const dent = (a, y) => 0.05 * (fbm([Math.sin(a) * 2, y * 1.6, Math.cos(a) * 2]) - 0.5) - 0.07 * Math.exp(-((wrap(a - 0.95) / 0.22) ** 2) - ((y - 0.95) / 0.28) ** 2);
  const at = (a, y, off = 0) => { const r = outer(y) + dent(a, y) + off; return [Math.sin(a) * r, B + y, Math.cos(a) * r]; };
  // Rows and columns wander, so patches of verdigris never line up in squares.
  const skin = off => prof.map(([, y0], i) => Array.from({ length: SEG }, (_, j) => { const a = j / SEG * TAU, lo = bite(a), free = i > 1 && y0 > lo + 0.05, k = i % 2 * 0.5 + (hash(i, j, 4) - 0.5) * 0.6, y = y0 + (free && i < 20 ? (hash(i, j, 9) - 0.5) * 0.6 * Math.min(y0 - prof[i - 1][1], prof[i + 1][1] - y0) : 0); return at(free ? a + k * TAU / SEG : a, Math.max(y, lo), off); })), g = skin(0), inner = skin(-0.13);
  const green = p => { const a = Math.atan2(p[0], p[2]), y = p[1] - B, run = noise([a * 6 + 40, y * 0.7, 5]); return step(0.36, 0.72, fbm([p[0] * 1.5, p[1] * 1.1, p[2] * 1.5]) * 0.6 + run * 0.36 + 0.14 * step(0.5, 0, Math.abs(y - 1.35)) + 0.12 * step(1.9, 2.5, y)); };
  const tone = p => { const n = fbm(mul(p, 1.6)); return shade(blend(blend(0x2b2018, 0x5e4327, n), blend(0x2b3b36, 0x4c5f54, n), green(p)), rnd(0.97, 1.03) * mix(0.7, 1, step(0, 0.5, p[1] - B))); };
  const metal = [], patina = [], mid = q => mul([q.a, q.b, q.c, q.d].reduce(add), 0.25), flat = (g, i, j) => len(sub(g[i][j], g[i + 1][j])) + len(sub(g[i][(j + 1) % SEG], g[i + 1][(j + 1) % SEG])) < 1e-4;
  for (const q of grid(g, (i, j, p) => flat(g, i, j) ? null : tone(p), { close: true })) (green(mid(q)) > 0.5 ? patina : metal).push(q);
  const low = inner.slice(0, 19);
  b.trim('bell', 'brass', [metal]); b.trim('bell', 'leather', [patina]);
  b.trim('bell', 'leather', [grid([inner[0], g[0]], () => shade(0x4d3a24, rnd(0.7, 1.2)), { close: true }), grid(low, (i, j, p) => flat(low, i, j) ? null : shade(0x1c1611, rnd(0.8, 1.2) + 0.5 * step(0.8, 0, p[1] - B)), { close: true, flip: true })]);
  // Cast ring of lamp roundels, two long lost.
  b.trim('bell', 'brass', [Array.from({ length: 14 }, (_, i) => { const a = (i + 0.5) / 14 * TAU; return { op: 'lathe', profile: [[0.105, 0], [0.105, 0.03], [0.08, 0.045], [0.06, 0.02], [0.035, 0.022], [0, 0.045]], seg: 10, color: i % 3 ? 0x553d23 : 0x35503f, at: at(a, 1.8, 0.005), rot: along([Math.sin(a), 0.33, Math.cos(a)]), vary: 0.2, smooth: true }; }).filter((_, i) => i !== 4 && i !== 9)]);
  // Cracks: jagged, wide where they start and closing to a hair, with lips of torn bronze either side.
  const hot = [], lip = [], outward = q => { const n = add(cross(sub(q.b, q.a), sub(q.c, q.a)), cross(sub(q.c, q.a), sub(q.d, q.a))); return n[0] * q.a[0] + n[2] * q.a[2] < 0 ? { ...q, a: q.d, b: q.c, c: q.b, d: q.a } : q; };
  const crack = (a, y, da, dy, w, n, fork = 0) => {
    const pts = [];
    for (let i = 0; i <= n; i++) { pts.push([a, y, w * (1 - i / n) ** 0.8 * rnd(0.55, 1.25) + 0.002]); a += da / n + (i % 2 ? 1 : -1) * rnd(0.015, 0.06); y += dy / n + rnd(-0.03, 0.03); if (fork && i === Math.floor(n * 0.45)) crack(a, y, da + fork, dy * 0.45, w * 0.55, Math.ceil(n * 0.5)); }
    const row = ([k, off]) => pts.map(([a, y, w]) => at(a + k * w / outer(y), y + k * w * 0.35, off)), band = (p, q, c, o) => grid([row(p), row(q)], c, o).map(outward);
    hot.push(...band([-0.6, 0.012], [0.6, 0.012], (_, j) => blend(0xe8903c, 0xa8380f, j / n), { glow: 1.3 }));
    for (const s of [-1, 1]) lip.push(...band([s * 0.6, 0.012], [s * 1.15, 0.035], () => 0x2a140a), ...band([s * 1.15, 0.035], [s * 2.1, 0.003], () => shade(0x46311f, rnd(0.8, 1.25))));
  };
  crack(0.08, 1.0, 0.3, 1.25, 0.05, 11, -0.5); crack(-0.38, 0.35, -0.55, 0.85, 0.035, 9, 0.45); crack(0.52, 0.3, 0.5, 0.9, 0.032, 8); crack(2.2, 0.2, 0.3, 1.7, 0.05, 13, 0.6); crack(-1.5, 0.12, 0.25, 1.35, 0.042, 11, -0.55); crack(-2.6, 0.05, -0.35, 1.0, 0.035, 9, 0.4); crack(1.45, 0.1, 0.1, 0.6, 0.03, 7);
  b.trim('bell', 'cloth', [hot]); b.trim('bell', 'leather', [lip]);
  // Ember light on the inside wall above the lamp.
  b.trim('bell', 'cloth', [grid([1.3, 1.55, 1.8].map(y => Array.from({ length: 25 }, (_, j) => at(j / 24 * TAU, y, -0.16))), (i, j) => hash(i, j, 1) < 0.5 ? shade(0x7a3210, rnd(0.6, 1.1)) : null, { flip: true, glow: 0.7 })]);
  // Headstock: a ship's timber strapped across the crown.
  const wood = (path, r, tone, sq = 0.12) => { const h = rnd(0, 99); return limb(path, 10, (t, a) => r * (1 + sq * Math.cos(a * 4 + 0.6)) * (1 + 0.1 * (hash(Math.round(a * 9), h, 2) - 0.5) + 0.12 * (noise([t * 5, h, 1]) - 0.5)) * (t < 0.01 || t > 0.99 ? 0.9 : 1), (t, j) => shade(tone, (0.68 + 0.5 * hash(j, h, 1)) * rnd(0.88, 1.1))); };
  const iron = (c, d, r, h) => { const f = frame(c, d), ring = (R, y) => Array.from({ length: 12 }, (_, i) => { const a = i / 12 * TAU; return f([Math.sin(a) * R, y, Math.cos(a) * R]); }); return grid([ring(r * 0.95, -h), ring(r * 1.05, -h), ring(r * 1.05, h), ring(r * 0.95, h)], () => shade(pick([0x33271f, 0x2c2927, 0x472d1c]), rnd(0.8, 1.2)), { close: true }); };
  const T = 5.28;
  b.trim('bell', 'leather', [wood([[-1.12, T + 0.06, 0.03], [-0.6, T, 0], [0, T - 0.03, 0], [0.55, T + 0.02, 0], [1.02, T + 0.13, -0.05]], 0.2, 0x43362b, 0.2), wood([[-0.12, 4.8, -0.02], [-0.13, 5.3, 0], [-0.17, 5.93, 0.05]], 0.13, 0x392e25, 0.2), wood([[0.16, T + 0.17, 0.02], [0.5, T + 0.19, 0], [0.86, T + 0.29, 0.03]], 0.085, 0x4d3f30), lash([-0.13, T + 0.02, 0], [0.7, 1, 0], 0.27, 4, 0.032, 0x5c4d38), lash([-0.13, T + 0.02, 0], [-0.7, 1, 0], 0.27, 4, 0.032, 0x524532)]);
  b.trim('bell', 'leather', [[-0.42, 0.42].map(x => rope([[x, 4.78, 0.3], [x, 5.05, 0.3], [x, 5.4, 0.24], [x, 5.53, 0], [x, 5.4, -0.24], [x, 5.05, -0.3], [x, 4.78, -0.3]], 0.055, 0x2e2620, { vary: 0.3 })), iron([-0.95, T + 0.045, 0.02], [1, -0.08, 0], 0.24, 0.05), iron([0.85, T + 0.09, -0.03], [1, 0.2, 0], 0.235, 0.05), iron([-0.16, 5.72, 0.035], [0, 1, 0.05], 0.15, 0.04), limb([[0, 4.84, 0], [0, 4.98, 0], [0, 5.1, 0]], 12, t => [0.42, 0.36, 0.34][Math.round(t * 2)], () => shade(0x392c20, rnd(0.8, 1.2)))]);
  // Chains and a slack rope over the bell.
  const drape = (a0, y0, a1, y1, sag, n = 9) => Array.from({ length: n }, (_, i) => { const t = i / (n - 1); return at(mix(a0, a1, t), Math.max(mix(y0, y1, t) - sag * Math.sin(t * Math.PI), 0.1), 0.07); });
  const hang = (a, y, L) => { const p = at(a, y, 0.07); return chain([p, add(p, [0.02, -L / 2, 0]), add(p, [0, -L, 0.03])], 0.085, 0x33291f); };
  b.trim('bell', 'leather', [chain([[-0.42, 5.42, 0.26], ...drape(-0.75, 2.3, -1.15, 0.55, 0.12)], 0.095, 0x382c24), chain([[0.42, 5.3, 0.3], ...drape(0.8, 2.28, 1.15, 1.2, 0.05, 6)], 0.095, 0x33291f), chain([[0.42, 5.3, -0.3], ...drape(2.4, 2.3, 3.6, 1.7, 0.75, 11)], 0.095, 0x382c24), hang(1.15, 1.2, 1.5), hang(-1.15, 0.55, 1.0), hang(-2.7, 0.3, 0.8)]);
  // One old signal rope left: still tied behind, parted at the front.
  b.trim('bell', 'leather', [[rope(curve(drape(2.3, 1.62, 4.1, 0.75, 0.12, 7), 15), 0.036, 0x463a2a), rope(curve([...drape(4.1, 0.75, 4.35, 0.5, 0, 2), at(4.4, 0.05, 0.1), add(at(4.42, 0, 0.1), [0, -0.7, 0]), add(at(4.45, 0, 0.12), [0.05, -1.05, 0])], 10), 0.036, 0x3f3526)], ...[[2.3, 1.62], [4.1, 0.75]].map(([a, y]) => stone(frame(at(a, y, 0.04), [Math.sin(a), 0, Math.cos(a)]), [0.08, 0.07, 0.08], 0x2e2620))]);
  // Barnacles in colonies near the rim, moss on the shoulders.
  b.trim('bell', 'leather', [-0.85, 1.05, 1.9, 2.8, -2.2, -1.3].map(a0 => Array.from({ length: 9 }, () => { const a = a0 + rnd(-0.2, 0.2); return barnacle(at(a, rnd(0.06, 0.5) + bite(a), -0.01), unit([Math.sin(a), 0.35, Math.cos(a)]), rnd(0.03, 0.075)); })));
  b.trim('bell', 'cloth', Array.from({ length: 26 }, () => { const a = rnd(0, TAU), y = rnd(1.98, 2.48), r = rnd(0.14, 0.3); return noise([a * 1.5, 0, 7]) < 0.4 ? [] : moss(at(a, y, 0.02), unit([Math.sin(a) * 0.7, 1, Math.cos(a) * 0.7]), r); }));
  // Clapper: an iron pear with a lamp for an eye.
  const C = [0, 2.0, 0.12], P = [[0.02, -0.72], [0.17, -0.7], [0.21, -0.6], [0.2, -0.5], [0.4, -0.38], [0.53, -0.18], [0.56, 0.02], [0.5, 0.24], [0.35, 0.42], [0.2, 0.58], [0.11, 0.8], [0.09, 1.4]].map(([r, y]) => Array.from({ length: 18 }, (_, j) => { const a = j / 18 * TAU, q = r * (1 + 0.07 * (noise([Math.sin(a) * 3, y * 5, Math.cos(a) * 3]) - 0.5)); return add(C, [Math.sin(a) * q, y, Math.cos(a) * q]); }));
  b.trim('clapper', 'leather', [grid(P, (i, j, p) => blend(0x282524, 0x4d2f1f, step(0.4, 0.7, fbm(mul(p, 4)))), { close: true }), iron(add(C, [0, 0.42, 0]), [0, 1, 0], 0.37, 0.045)]);
  const F = add(C, [0, 0, 0.5]);
  b.trim('clapper', 'brass', [[{ op: 'lathe', profile: [[0.36, -0.12], [0.37, 0.05], [0.32, 0.12], [0.265, 0.1], [0.25, 0.0]], seg: 18, color: 0x604624, at: F, rot: [Math.PI / 2, 0, 0], smooth: true, vary: 0.2 }, ...[-1, 0, 1].map(i => ({ op: 'tube', path: [[i * 0.115, -0.25 + Math.abs(i) * 0.04, 0.09], [i * 0.125, 0, 0.17], [i * 0.115, 0.25 - Math.abs(i) * 0.04, 0.09]].map(v => add(F, v)), r: [0.017], seg: 5, color: 0x3a2b1c })), ...Array.from({ length: 8 }, (_, i) => { const a = i / 8 * TAU + 0.2; return { op: 'ball', r: 0.028, color: 0x3a2b1c, rings: 3, seg: 5, at: add(F, [Math.cos(a) * 0.33, Math.sin(a) * 0.33, 0.1]) }; })]]);
  b.trim('clapper', 'cloth', [[{ op: 'ball', r: 0.255, color: 0xc8701f, rings: 8, seg: 14, jitter: 0, smooth: true, glow: 1.0, size: [1, 1, 0.45], at: F, vary: 0.1 }, { op: 'ball', r: 0.12, color: 0xffc070, rings: 6, seg: 10, jitter: 0, smooth: true, glow: 1.8, size: [1, 1, 0.5], at: add(F, [0, 0, 0.085]) }]]);
  // Legs: quay stone bound round a core of timbers; each stands a little differently.
  const ST = [0x3a3835, 0x44413c, 0x32322f, 0x4a453e], TI = [0x483a2e, 0x3c3026, 0x504232, 0x43372b];
  [[1, 1], [-1, 1], [1, -1], [-1, -1]].forEach(([s, f], i) => {
    seed(70 + i); const Q = (r, y, side = 0) => [s * (r + side) * 0.7071, y, f * (r - side) * 0.7071], out = [s * 0.7071, 0, f * 0.7071], stones = [], beams = [], fuzz = [], bone = 'leg' + i;
    const put = (r, y, side, h, lean = 0.1, o = {}) => { const c = pick(ST); stones.push(stone(frame(Q(r, y, side), add([0, 1, 0], mul(out, lean)), out), h, n => blend(c, 0x353a2c, Math.max(0, n[1]) * 0.5), { cuts: 4, bevel: 0.11, skew: 0.1, ...o })); };
    // Foot: three splayed toes under a heel block.
    put(2.32, 0.33, 0, [0.5, 0.36, 0.5], -0.12, { cuts: 7 }); for (const t of [-1, 0, 1]) put(2.78 - Math.abs(t) * 0.18, 0.2 + rnd(0, 0.04), t * 0.42, [0.215, 0.23, 0.34], -0.35, { cuts: 4 });
    put(1.86, 0.19, 0.1, [0.3, 0.2, 0.22], 0.2);
    // Shin courses, stepping in, then the knee.
    for (const [y, r, w] of [[0.83, 2.33, 0.4], [1.2, 2.36, 0.37]]) for (const [dr, ds] of [[0.2, 0.19], [0.2, -0.19], [-0.19, 0.17], [-0.19, -0.18]]) put(r + dr + rnd(-0.03, 0.03), y + rnd(-0.03, 0.03), ds, [w * 0.52, 0.19, w * 0.53], rnd(-0.05, 0.08), { cuts: 3 });
    put(2.46, 1.68, 0, [0.4, 0.29, 0.4], 0.3, { cuts: 9 }); put(2.8, 1.72, 0.03, [0.24, 0.27, 0.13], -0.2);
    // Timbers rise from the knee to the haunch and lean in on the bell.
    for (const [r, side] of [[2.62, 0], [2.36, 0.3], [2.36, -0.3], [2.2, 0]]) beams.push(wood([Q(r, 1.72, side), Q(r + 0.02, 2.2, side * 0.95), Q(r - 0.03, 2.75, side * 0.9), Q(r - 0.18, 3.25 + rnd(0, 0.12), side * 0.8)], rnd(0.145, 0.175), pick(TI), 0.18));
    beams.push(wood([Q(2.74, 0.55, 0.36), Q(2.72, 1.3, 0.37), Q(2.62, 2.35 + rnd(0, 0.3), 0.33)], 0.1, 0x392d24, 0.2));
    // Haunch: a slab hunched over the rim, with smaller ones slid off it.
    put(2.22, 3.4, 0, [0.5, 0.33, 0.48], -0.45, { cuts: 8 }); put(1.98, 3.75, i % 2 ? 0.1 : -0.12, [0.33, 0.2, 0.3], -0.5, { cuts: 8 }); put(2.6, 3.12, i % 2 ? -0.22 : 0.24, [0.25, 0.26, 0.13], -0.15);
    b.trim(bone, 'leather', stones); b.trim(bone, 'leather', beams);
    b.trim(bone, 'leather', [lash(Q(2.41, 2.3), [0, 1, 0], 0.5, 5, 0.04, 0x463a2a), lash(Q(2.33, 2.95), [s * -0.1, 1, f * -0.1], 0.46, 3, 0.036, 0x3f3526), [rope(curve([Q(2.9, 2.2, 0.1), Q(2.97, 1.9, 0.16), Q(2.92, 1.5, 0.12), Q(2.96, 1.15, 0.2)], 9), 0.034, 0x524532)]]);
    b.trim(bone, 'leather', [iron(Q(2.34, 1.02), [0, 1, 0], 0.54, 0.055), i % 3 ? [] : chain(Array.from({ length: 13 }, (_, k) => { const a = k / 12 * TAU; return add(Q(2.45, 1.45 + 0.1 * Math.sin(a + i)), [Math.cos(a) * 0.52, 0, Math.sin(a) * 0.52]); }), 0.09, 0x33291f)]);
    b.trim(bone, 'leather', [Array.from({ length: 11 }, () => { const a = rnd(-1.6, 1.6) + Math.atan2(out[0], out[2]), y = rnd(0.35, 1.45), n = [Math.sin(a), 0.25, Math.cos(a)]; return barnacle(add(Q(2.34, y), mul(n, y < 0.6 ? 0.47 : 0.42)), unit(n), rnd(0.035, 0.08)); })]);
    for (let k = 0; k < 11; k++) { const d = rnd(-0.35, 0.4), w = rnd(-0.34, 0.34); fuzz.push(moss(add(Q(2.12, 3.83 - Math.max(0, d) * 0.55 - Math.abs(w) * 0.3, w), mul(out, d)), [out[0] * 0.5, 1, out[2] * 0.5], rnd(0.14, 0.27))); }; fuzz.push(moss(Q(2.75, 1.93), [0, 1, 0], 0.16), moss(Q(2.72, 0.45, 0.2), [0, 1, 0], 0.14));
    b.trim(bone, 'cloth', fuzz);
  });
  save('toller', b);
};

for (const n of process.argv.length > 2 ? process.argv.slice(2) : Object.keys(make)) make[n]();
