// Helpers for authoring content/bodies/*.json: a copy of the engine's distance field, so trims can sit exactly on the skin.
export const add = (a, b) => a.map((v, i) => v + b[i]), sub = (a, b) => a.map((v, i) => v - b[i]), mul = (a, k) => a.map(v => v * k);
export const dot = (a, b) => a.reduce((s, v, i) => s + v * b[i], 0), len = a => Math.hypot(...a), unit = a => mul(a, 1 / (len(a) || 1));
export const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
export const mix = (a, b, t) => a + (b - a) * t;
export const shade = (c, k) => [16, 8, 0].reduce((s, h) => s | Math.max(0, Math.min(255, Math.round(((c >> h) & 255) * k))) << h, 0);
export const blend = (a, b, t) => [16, 8, 0].reduce((s, h) => s | Math.round(mix((a >> h) & 255, (b >> h) & 255, t)) << h, 0);
const r = v => Array.isArray(v) ? v.map(r) : typeof v === 'number' ? Math.round(v * 1e4) / 1e4 : v;

export class Body {
  constructor(o) { Object.assign(this, { cell: 0.008, melt: 0.02, ...o }); this.blobs = []; this.trims = []; this.layers = {}; this.at = Object.fromEntries(o.bones.map(b => [b.name, b.at])); }
  layer(name, o) { this.layers[name] = { bone: 'chest', ...o }; return name; }
  put(layer, a, b, ra, rb, o = {}) {
    const { cell, melt, ...base } = this.layers[layer];
    const first = !this.blobs.some(x => x.layer === layer);
    const m = { ...base, ...(first ? { cell, melt } : {}), ...o };
    this.blobs.push({ ...m, layer, a, b, ra, rb }); return this;
  }
  ball(layer, a, ra, o) { return this.put(layer, a, add(a, [0, 0.0004, 0]), ra, ra, o); }
  chain(layer, pts, rs, o) { for (let i = 0; i + 1 < pts.length; i++) this.put(layer, pts[i], pts[i + 1], Array.isArray(rs) ? rs[i] : rs, Array.isArray(rs) ? rs[i + 1] : rs, o); return this; }
  carve(layer, a, b, ra, rb, o) { return this.put(layer, a, b, ra, rb, { ...o, mode: 'carve' }); }
  paint(layer, color, a, b, ra, rb, o) { return this.put(layer, a, b, ra, rb, { ...o, color, mode: 'paint' }); }
  /** Cut away everything beyond the plane through `at` facing `n`. */
  cut(layer, at, n, o) { const c = add(at, mul(unit(n), 4)); return this.put(layer, c, add(c, [0, 0.001, 0]), 4, 4, { ...o, mode: 'carve' }); }
  /** Trim a shape flat beyond `a` along `d`; unlike `cap` the edge comes out rounded. */
  hem(layer, a, d, r = 0.4, o = {}) { d = unit(d); return this.carve(layer, a, add(a, mul(d, o.deep ?? 0.12)), r, r, { ...o, deep: undefined, cap: true }); }
  trim(bone, material, model, mirror) { this.trims.push({ bone, material, ...(mirror ? { mirror: true } : {}), model: model.flat().map(p => this.local(p, bone)) }); }
  local(p, bone) { const o = this.at[bone], q = { ...p }; if (q.path) q.path = q.path.map(v => sub(v, o)); for (const k of 'abcd') if (Array.isArray(q[k])) q[k] = sub(q[k], o); if (!q.path && !Array.isArray(q.a)) q.at = sub(q.at ?? [0, 0, 0], o); return q; }

  static dist(s, p) {
    const f = s.flat ?? 1, q = v => [v[0], v[1], v[2] / f], a = q(s.a), ax = sub(q(s.b), a), re = sub(q(p), a), L = Math.max(len(ax), 1e-5), al = dot(re, ax) / L, t = Math.max(0, Math.min(1, al / L));
    let d = len(sub(re, mul(ax, t))) - mix(s.ra, s.rb, t);
    if (s.cap) d = Math.max(len(sub(re, mul(ax, al / L))) - mix(s.ra, s.rb, al / L), al - L, -al);
    return d * Math.min(f, 1);
  }
  solids(layer) { const f = v => [-v[0], v[1], v[2]]; return this.blobs.filter(b => b.layer === layer).flatMap(b => b.mirror ? [b, { ...b, a: f(b.a), b: f(b.b) }] : [b]); }
  field(layer) {
    const all = this.solids(layer), melt = all.reduce((m, s) => s.melt ?? m, this.melt), sm = (a, b, k) => { const h = Math.max(k - Math.abs(a - b), 0) / k; return Math.min(a, b) - h * h * k * 0.25; };
    const on = all.filter(s => !s.mode), off = all.filter(s => s.mode === 'carve');
    return p => off.reduce((d, s) => -sm(-d, Body.dist(s, p), Math.max(melt * 0.5, 1e-4)), on.map(s => Body.dist(s, p)).reduce((a, b) => sm(a, b, melt)));
  }
  /** First hit of a ray on any of the layers: { p, n }. */
  hit(layers, from, dir) {
    const fs = [layers].flat().map(l => this.field(l)), f = p => Math.min(...fs.map(g => g(p))); dir = unit(dir); let t = 0;
    for (let i = 0; i < 400; i++) { const d = f(add(from, mul(dir, t))); if (d < 1e-4) break; t += Math.max(d * 0.6, 1e-4); if (t > 1.5) throw Error(`ray misses ${layers} from ${from}`); }
    const p = add(from, mul(dir, t)), e = 0.002, g = i => { const o = [0, 0, 0]; o[i] = e; return f(add(p, o)) - f(sub(p, o)); };
    return { p, n: unit([g(0), g(1), g(2)]) };
  }
  /** Colour the engine gives this spot of a layer: nearest blob, then paint, then the shade that gathers in creases. */
  tone(layer, p, n) {
    const all = this.solids(layer), on = all.filter(s => !s.mode), cell = all.reduce((m, s) => Math.min(m, s.cell ?? 1), 1), lin = c => [16, 8, 0].map(h => (((c >> h) & 255) / 255) ** 2.2);
    let c = lin(on.reduce((a, s) => Body.dist(s, p) < Body.dist(a, p) ? s : a).color);
    for (const s of all) if (s.mode === 'paint') { const k = Math.max(0, Math.min(1, 0.5 - Body.dist(s, p) / (cell * 3))), q = lin(s.color), w = k * k * (3 - 2 * k); c = c.map((v, i) => mix(v, q[i], w)); }
    const f = this.field(layer), rest = this.blobs.filter(b => b.layer !== layer && !b.mode).flatMap(b => b.mirror ? [b, { ...b, a: [-b.a[0], b.a[1], b.a[2]], b: [-b.b[0], b.b[1], b.b[2]] }] : [b]);
    const dark = [0.02, 0.05, 0.1].reduce((t, h) => { const q = add(p, mul(n, h)); return t + Math.max(0, Math.min(1, Math.min(f(q), ...rest.map(s => Body.dist(s, q))) / h)); }, 0) / 3;
    return c.map(v => v * (0.45 + 0.55 * dark));
  }
  json() {
    const line = o => JSON.stringify(Object.fromEntries(Object.entries(o).filter(([, v]) => v !== undefined && v !== false).map(([k, v]) => [k, Array.isArray(v) && k === 'model' ? v.map(p => Object.fromEntries(Object.entries(p).filter(([, v]) => v !== undefined).map(([k, v]) => [k, r(v)]))) : r(v)])));
    return `{\n  "cell": ${this.cell},\n  "melt": ${this.melt},\n  "cloak": ${line(this.cloak)},\n  "bones": [\n${this.bones.map(b => '    ' + line(b)).join(',\n')}\n  ],\n  "blobs": [\n${this.blobs.map(b => '    ' + line(b)).join(',\n')}\n  ],\n  "trims": [\n${this.trims.map(b => '    ' + line(b)).join(',\n')}\n  ]\n}\n`;
  }
}
/** Euler angles that turn +Z onto `n`, rolled by `roll`. */
export const face = (n, roll = 0) => [-Math.asin(Math.max(-1, Math.min(1, n[1]))), Math.atan2(n[0], n[2]), roll];
/** Euler angles that turn +Y onto `d` (for lathes and cylinders). */
export const along = d => { d = unit(d); return [Math.acos(Math.max(-1, Math.min(1, d[1]))), Math.atan2(d[0], d[2]), 0]; };
export const tube = (path, r, color, seg = 6, o = {}) => ({ op: 'tube', path, r: [r].flat(), seg, color, smooth: true, vary: 0, ...o });
export const box = (w, h, d, color, at, rot = [0, 0, 0], o = {}) => ({ op: 'box', w, h, d, color, at, rot, bevel: Math.min(w, h, d) * 0.25, vary: 0.05, ...o });
export const lathe = (profile, seg, color, at, rot = [0, 0, 0], o = {}) => ({ op: 'lathe', profile, seg, color, at, rot, smooth: true, vary: 0, ...o });

/** Cloth cut to an outline: a grid of surface points (rows top or bottom first) with walls of `thick` down to what lies beneath. */
export const sheet = (g, thick, color, flip, back = [0, 0, -1]) => {
  const out = [], q = (a, b, c, d, k) => out.push(flip ? { op: 'quad', a: d, b: c, c: b, d: a, color: shade(color, k), vary: 0 } : { op: 'quad', a, b, c, d, color: shade(color, k), vary: 0 });
  const w = g[0].length - 1, n = g.length - 1, low = p => add(p, mul(back, thick));
  for (let i = 0; i < n; i++) { for (let j = 0; j < w; j++) q(g[i][j], g[i][j + 1], g[i + 1][j + 1], g[i + 1][j], 1); q(g[i][w], low(g[i][w]), low(g[i + 1][w]), g[i + 1][w], 0.7); q(g[i + 1][0], low(g[i + 1][0]), low(g[i][0]), g[i][0], 0.7); }
  for (let j = 0; j < w; j++) { q(g[0][j], low(g[0][j]), low(g[0][j + 1]), g[0][j + 1], 0.7); q(g[n][j + 1], low(g[n][j + 1]), low(g[n][j]), g[n][j], 0.7); }
  return out;
};
/** A strip of cloth along a path in front of the chest, creased down the middle. */
export const ribbon = (path, half, fold, color) => sheet([...path].reverse().map((p, i, all) => { const w = [...half].reverse()[i]; return [[p[0] - w, p[1] - w * 0.15, p[2] - fold], [p[0] - w * 0.35, p[1], p[2]], [p[0] + w * 0.35, p[1], p[2] - fold * 0.25], [p[0] + w, p[1] + w * 0.15, p[2] - fold * 1.1]]; }), 0.003, color, false);
/** Linear colour triple back to 0xRRGGBB. */
export const hex = c => c.reduce((s, v) => s * 256 + Math.max(0, Math.min(255, Math.round(255 * Math.max(v, 0) ** (1 / 2.2)))), 0);
export const linear = c => [16, 8, 0].map(h => (((c >> h) & 255) / 255) ** 2.2);
/** Quads over a grid of { p, c } (c is a linear colour), each quad in the mean colour of its corners. */
export const skinned = (g, flip) => g.slice(1).flatMap((row, i) => row.slice(1).map((_, j) => {
  const q = [g[i][j], g[i][j + 1], row[j + 1], row[j]], [a, b, c, d] = (flip ? [...q].reverse() : q).map(v => v.p);
  return { op: 'quad', a, b, c, d, color: hex([0, 1, 2].map(k => q.reduce((t, v) => t + v.c[k], 0) / 4)), vary: 0 };
}));
