// Building pieces: ship's carpentry, rope and stone. node native/tools/art/pieces.mjs
import { writeFileSync } from 'node:fs';
const root = new URL('../../content/models/piece/', import.meta.url);
const round = v => typeof v === 'number' ? Math.round(v * 1e4) / 1e4 : Array.isArray(v) ? v.map(round) : v;
const save = (id, prims) => writeFileSync(new URL(`${id}.json`, root), '[\n' + prims.flat(9).map(p => '  ' + JSON.stringify(Object.fromEntries(Object.entries(p).filter(([, v]) => v !== undefined).map(([k, v]) => [k, k === 'color' ? v : round(v)])))).join(',\n') + '\n]\n');
let seed = 1; const reset = s => { seed = s; };
const rnd = () => { seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
const R = (a, b) => a + (b - a) * rnd(), TAU = Math.PI * 2, D45 = Math.PI / 4;
const shade = (c, k) => [16, 8, 0].reduce((s, b) => s | Math.min(255, Math.round(((c >> b) & 255) * k)) << b, 0);

const WOOD = 0x6f5a47, DARK = 0x483a30, IRON = 0x3f4044, BRASS = 0x7a5c33, STONE = 0x7a7772, ROPE = 0x9a865f, LINEN = 0xa89878, CLAY = 0x74443a;
const wood = (w, h, d, at, o = {}) => ({ op: 'box', w, h, d, color: shade(o.color ?? WOOD, R(0.82, 1.1)), at, bevel: o.bevel ?? 0.012, vary: 0.05, surface: o.surface ?? 'wood', ...(o.rot && { rot: o.rot }), ...(o.taper && { taper: o.taper }) });
const rail = (w, h, d, at, o = {}) => wood(w, h, d, at, { color: DARK, surface: 'beam', ...o });
const peg = (x, y, z, s = 1) => ({ op: 'cyl', r0: 0.021, r1: 0.017, h: 0.018, seg: 5, color: 0x3a2c22, at: [x, y, z], rot: [s * Math.PI / 2, 0, 0], surface: 'plain' });
const iron = (w, h, d, at, rot) => ({ op: 'box', w, h, d, color: IRON, at, bevel: 0.005, surface: 'metal', ...(rot && { rot }) });
const tube = (path, r, seg, color, surface, o = {}) => ({ op: 'tube', path, r: [r].flat(), seg, color, smooth: true, surface, vary: 0.1, ...o });
const block = (w, h, d, at, rot) => ({ op: 'box', w: w - 0.018, h: h - 0.018, d, color: shade(STONE, R(0.78, 1.12)), at, bevel: 0.028, vary: 0.05, surface: 'masonry', rot: rot ?? [R(-0.012, 0.012), R(-0.012, 0.012), 0] });
const lash = (at, r, h, turns, axis = 'y') => { const n = turns * 8; return tube(Array.from({ length: n + 1 }, (_, i) => { const a = i / 8 * TAU, t = (i / n - 0.5) * h, c = Math.cos(a) * r, s = Math.sin(a) * r; return axis === 'y' ? [at[0] + c, at[1] + t, at[2] + s] : axis === 'x' ? [at[0] + t, at[1] + c, at[2] + s] : [at[0] + c, at[1] + s, at[2] + t]; }), 0.014, 4, ROPE, 'cloth'); };
/** Uneven widths that add up to `total`. */
const widths = (n, total, wobble = 0.16) => { const w = Array.from({ length: n }, () => 1 + R(-wobble, wobble)), s = w.reduce((a, b) => a + b); return w.map(v => v / s * total); };
/** Upright planks over x0..x1 between heights given by functions of x. */
const planks = (n, x0, x1, low, high, d = 0.085) => { let x = x0; return widths(n, x1 - x0).map(w => { const c = x + w / 2, a = low(c) , b = high(c) - R(0, 0.018); x += w; return wood(w - 0.012, b - a, d + R(-0.012, 0.012), [c, (a + b) / 2, R(-0.008, 0.008)]); }); };
const both = f => [f(1), f(-1)];

reset(3);
{ let z = -1; save('floor', [widths(7, 2).map(d => { const c = z + d / 2; z += d; return wood(2 - R(0, 0.02), 0.075, d - 0.012, [R(-0.005, 0.005), -0.0375 - R(0, 0.008), c], { surface: 'beam' }); }), [-0.72, 0, 0.72].map(x => wood(0.15, 0.1, 1.96, [x, -0.125, 0], { color: DARK })), [-0.72, 0.72].map(x => [-0.86, -0.3, 0.3, 0.86].map(z2 => ({ ...peg(x, -0.006, z2), rot: [0, 0, 0] })))]); }

reset(5);
const rails = (y, h = 0.13) => [rail(2, h, 0.17, [0, y, 0]), both(s => [-0.8, -0.27, 0.27, 0.8].map(x => peg(x, y, s * 0.082, s)))];
const backing = h => ({ op: 'box', w: 1.985, h, d: 0.03, color: 0x2c241e, at: [0, h / 2 + 0.02, 0], surface: 'wood', vary: 0 });
save('wall', [backing(1.95), planks(7, -1, 1, () => 0.015, () => 1.985), rails(0.16), rails(1.84), both(s => rail(1.96, 0.075, 0.03, [0, 1.02, s * 0.058]))]);
reset(6);
save('halfwall', [backing(0.9), planks(7, -1, 1, () => 0.015, () => 0.93), rails(0.16), rail(2, 0.07, 0.22, [0, 0.965, 0]), both(s => [-0.8, 0, 0.8].map(x => peg(x, 0.8, s * 0.047, s)))]);

// A round lamp window, brass-rimmed.
reset(7);
{
  const cy = 1.12, r = 0.44, n = 24, sq = a => { const c = Math.sin(a), s = Math.cos(a), k = 0.5 / Math.max(Math.abs(c), Math.abs(s)); return [c * k, cy + s * k]; }, fill = [];
  for (let i = 0; i < n; i++) { const a = i / n * TAU, b = (i + 1) / n * TAU, [ax, ay] = sq(a), [bx, by] = sq(b), ci = [Math.sin(a) * r, cy + Math.cos(a) * r], cj = [Math.sin(b) * r, cy + Math.cos(b) * r]; for (const s of [1, -1]) { const q = [[...ci, s * 0.045], [ax, ay, s * 0.045], [bx, by, s * 0.045], [...cj, s * 0.045]]; fill.push({ op: 'quad', a: q[0], b: q[s > 0 ? 1 : 3], c: q[2], d: q[s > 0 ? 3 : 1], color: shade(WOOD, 0.94), vary: 0.02, surface: 'wood' }); } }
  const ring = (rr, t, z, color, surface) => tube(Array.from({ length: 25 }, (_, i) => { const a = i / 24 * TAU; return [Math.sin(a) * rr, cy + Math.cos(a) * rr, z]; }), t, 6, color, surface);
  save('window', [planks(2, -1, -0.5, () => 0.015, () => 1.985), planks(2, 0.5, 1, () => 0.015, () => 1.985), planks(3, -0.5, 0.5, () => 0.015, () => cy - 0.5), planks(3, -0.5, 0.5, () => cy + 0.5, () => 1.985), fill, rails(0.16), rails(1.84),
    ring(r + 0.015, 0.042, 0.03, BRASS, 'metal'), ring(r + 0.015, 0.042, -0.03, BRASS, 'metal'),
    { op: 'cyl', r0: r, r1: r, h: 0.016, seg: 24, color: 0xb98a4a, at: [0, cy, -0.008], rot: [Math.PI / 2, 0, 0], glow: 0.28, vary: 0.06, surface: 'glass' },
    rail(0.88, 0.04, 0.055, [0, cy, 0]), wood(0.04, 0.88, 0.055, [0, cy, 0], { color: DARK })]);
}

reset(9);
save('door', [both(s => [wood(0.14, 1.99, 0.18, [s * 0.67, 0.995, 0], { color: DARK }), planks(1, Math.min(s * 0.745, s), Math.max(s * 0.745, s), () => 0.015, () => 1.985)]), rail(2, 0.12, 0.2, [0, 1.94, 0]), both(s => rail(0.27, 0.12, 0.17, [s * 0.865, 0.16, 0])), both(s => [-0.67, 0.67].map(x => peg(x, 1.94, s * 0.1, s))), rail(1.2, 0.03, 0.2, [0, 0.015, 0]), lash([-0.67, 0.75, 0], 0.115, 0.09, 3), lash([0.67, 1.35, 0], 0.115, 0.09, 3)]);
{
  let x = 0.01; const ring = (r, t, at) => tube(Array.from({ length: 13 }, (_, i) => { const a = i / 12 * TAU; return [at[0] + Math.sin(a) * r, at[1] + Math.cos(a) * r, at[2]]; }), t, 5, BRASS, 'metal');
  save('door-leaf', [{ op: 'box', w: 1.16, h: 1.8, d: 0.02, color: 0x2c241e, at: [0.6, 0.955, 0], surface: 'wood', vary: 0 }, widths(5, 1.18).map(w => { const c = x + w / 2; x += w; return wood(w - 0.01, 1.83 + R(-0.01, 0.01), 0.055, [c, 0.955, 0]); }), both(s => [0.36, 1.5].map(y => rail(1.1, 0.13, 0.03, [0.6, y, s * 0.04]))), both(s => rail(1.42, 0.1, 0.026, [0.6, 0.93, s * 0.038], { rot: [0, 0, s * 0.82] })),
    [0.36, 1.5].map(y => [iron(0.78, 0.05, 0.012, [0.4, y, 0.062]), iron(0.78, 0.05, 0.012, [0.4, y, -0.062]), { op: 'cyl', r0: 0.026, r1: 0.026, h: 0.14, seg: 8, color: IRON, at: [0.0, y - 0.07, 0], surface: 'metal', smooth: true }]), both(s => [ring(0.055, 0.011, [1.06, 0.93, s * 0.075]), iron(0.07, 0.1, 0.014, [1.06, 0.99, s * 0.05])])]);
}

// ---- roof --------------------------------------------------------------
const tile = (x, y, z, w, len, rot, tone = 1) => ({ op: 'box', w: w - 0.01, h: 0.034, d: len, color: shade(CLAY, tone * R(0.72, 1.12)), at: [x, y, z], rot: [rot + R(-0.015, 0.015), R(-0.02, 0.02), 0], bevel: 0, taper: 0.97, vary: 0.08, surface: 'masonry' });
reset(11);
{
  const tiles = [], rows = 9;
  // Rows overlap like fish scales, each a little proud of the one above; the eaves overhang slightly.
  for (let i = 0; i < rows; i++) { const t = (i + 0.4) / rows; let x = -1; const list = widths(6, 2 , 0.22); if (i % 2) list.reverse(); for (const w of list) { tiles.push(tile(x + w / 2, 2 * t + 0.13, 1 - 2 * t + 0.035, w, 0.44, D45 - 0.075)); x += w; } }
  save('roof', [tiles, { op: 'box', w: 1.99, h: 0.035, d: 2.8, color: shade(WOOD, 0.85), at: [0, 1.04, -0.0], rot: [D45, 0, 0], surface: 'beam', vary: 0.02 }, [-0.86, 0, 0.86].map(x => ({ ...wood(0.11, 0.11, 2.8, [x, 0.965, -0.045], { color: DARK }), rot: [D45, 0, 0] })), rail(2, 0.09, 0.07, [0, 0.045, 0.99])]);
}
reset(12);
{
  const caps = [], n = 5; for (let i = 0; i < n; i++) { const x = -1 + (i + 0.5) * 2 / n; for (const s of [1, -1]) caps.push(tile(x, 0.115, s * 0.15, 2 / n, 0.4, s * D45)); caps.push({ op: 'tube', path: [[x - 0.23, 0.235, 0], [x + 0.2, 0.25, 0]], r: [0.075, 0.09], seg: 8, color: shade(CLAY, R(0.75, 1.05)), smooth: true, surface: 'masonry', vary: 0.05 }); }
  save('ridge', [caps, rail(2, 0.14, 0.12, [0, 0.0, 0]), lash([-0.6, 0.23, 0], 0.1, 0.05, 2, 'x'), lash([0.62, 0.23, 0], 0.1, 0.05, 2, 'x')]);
}
reset(13);
{
  const slant = (x0, x1, z) => { const h = x => Math.max(0.02, x + 1 - 0.02), a = [x0, 0.015], b = [x1, 0.015], c = [x1, h(x1)], d = [x0, h(x0)], color = shade(WOOD, R(0.82, 1.1)), f = p => [...p, z], g = p => [...p, -z], q = (A, B, C, E) => ({ op: 'quad', a: A, b: B, c: C, d: E, color, vary: 0.02, surface: 'wood' }); return [q(f(a), f(b), f(c), f(d)), q(g(b), g(a), g(d), g(c)), q(f(b), g(b), g(c), f(c)), q(g(a), f(a), f(d), g(d))]; };
  let x = -0.96; save('gable', [widths(7, 1.96).map(w => { const r = slant(x, x + w - 0.012, 0.043 + R(-0.006, 0.006)); x += w; return r; }), rail(2, 0.13, 0.17, [0, 0.09, 0]), { ...rail(2.78, 0.12, 0.17, [-0.03, 0.96, 0]), rot: [0, 0, D45] }, wood(0.12, 1.9, 0.16, [0.93, 0.95, 0], { color: DARK }), both(s => [-0.7, 0, 0.7].map(px => peg(px, 0.09, s * 0.086, s)))]);
}

reset(15);
save('stairs', [Array.from({ length: 8 }, (_, i) => { const y = (i + 1) * 0.25, z = 1 - (i + 0.5) * 0.25; return [rail(1.78, 0.055, 0.31, [0, y - 0.03, z + 0.02], { color: WOOD }), both(s => peg(s * 0.8, y - 0.03, z + 0.176, 1))]; }), both(s => ({ ...wood(0.08, 0.27, 2.78, [s * 0.93, 0.92, 0], { color: DARK }), rot: [D45, 0, 0] })), both(s => wood(0.1, 0.2, 0.1, [s * 0.93, 0.1, 0.93], { color: DARK }))]);

// ---- frame -------------------------------------------------------------
reset(17);
save('post', [wood(0.25, 1.98, 0.25, [0, 0.99, 0], { color: DARK, bevel: 0.035, taper: 0.96 }), wood(0.31, 0.12, 0.31, [0, 0.06, 0], { bevel: 0.03, color: DARK }), wood(0.3, 0.09, 0.3, [0, 1.945, 0], { bevel: 0.02 }), lash([0, 1.72, 0], 0.158, 0.16, 5), both(s => peg(0, 1.3, s * 0.125, s))]);
save('beam', [rail(1.99, 0.24, 0.24, [0, 0, 0], { bevel: 0.032 }), both(s => [iron(0.07, 0.252, 0.252, [s * 0.86, 0, 0]), both(k => peg(s * 0.7, 0, k * 0.122, k))])]);
save('brace', [{ ...rail(2.7, 0.17, 0.15, [0, 1, 0], { bevel: 0.025 }), rot: [0, 0, D45] }, both(s => wood(0.2, 0.2, 0.19, [s * 0.9, 1 + s * 0.9, 0], { color: DARK, bevel: 0.03 })), both(s => both(k => peg(s * 0.72, 1 + s * 0.72, k * 0.078, k)))]);
reset(19);
{
  const sag = (y, x0, x1) => tube(Array.from({ length: 7 }, (_, i) => { const t = i / 6; return [x0 + (x1 - x0) * t, y - Math.sin(t * Math.PI) * 0.06, 0]; }), 0.022, 6, ROPE, 'cloth');
  save('railing', [[-0.93, 0, 0.93].map(x => wood(0.11, 0.97, 0.11, [x, 0.485, 0], { color: DARK, bevel: 0.02 })), rail(2, 0.075, 0.13, [0, 0.965, 0], { color: WOOD, bevel: 0.02 }), [0.36, 0.66].map(y => [sag(y, -0.93, 0), sag(y, 0, 0.93), [-0.93, 0, 0.93].map(x => lash([x, y, 0], 0.072, 0.05, 2))])]);
}

// ---- stone -------------------------------------------------------------
reset(21);
{
  const out = [], H = 1 / 3; for (let c = 0; c < 3; c++) { const cut = c % 2 ? [-1, -0.42, 0.3, 1] : [-1, -0.25, 0.4, 1]; for (let i = 0; i < 3; i++) { const w = cut[i + 1] - cut[i], x = (cut[i] + cut[i + 1]) / 2, y = (c + 0.5) * H; for (const [z, d] of c % 2 ? [[-0.45, 1.1], [0.55, 0.9]] : [[-0.55, 0.9], [0.45, 1.1]]) out.push(block(w, H, d - 0.018, [x, y, z], [0, 0, 0])); } }
  save('plinth', out);
}
reset(23);
const course = (cuts, y, h, d = 0.48) => cuts.slice(1).map((x, i) => block(x - cuts[i], h, d + R(-0.03, 0.02), [(x + cuts[i]) / 2, y, R(-0.008, 0.008)]));
save('stonewall', [[-1, -0.35, 0.28, 1], [-1, -0.62, 0.05, 0.6, 1], [-1, -0.2, 0.45, 1], [-1, -0.55, 0.1, 1], [-1, -0.3, 0.38, 1]].map((cuts, i) => course(cuts, i * 0.4 + 0.2, 0.4)));
reset(25);
{
  const r = 0.64, cy = 0.94, n = 9, v = [], fill = [], dep = 0.225;
  for (let i = 0; i < n; i++) { const a = (i + 0.5) / n * Math.PI - Math.PI / 2, k = r + 0.13; v.push({ ...block(0.275, i === 4 ? 0.34 : 0.27, 0.5, [Math.sin(a) * (k + (i === 4 ? 0.03 : 0)), cy + Math.cos(a) * (k + (i === 4 ? 0.03 : 0)), 0], [0, 0, -a]), taper: 1.28 }); }
  const N = 16, arc = i => { const a = i / N * Math.PI - Math.PI / 2; return [Math.sin(a) * 0.8, cy + Math.cos(a) * 0.8]; }, top = i => { const x = -1 + 2 * i / N; return [x, 1.99]; };
  for (let i = 0; i < N; i++) { const A = arc(i), B = arc(i + 1), C = top(i + 1), E = top(i); for (const s of [1, -1]) { const q = [A, B, C, E].map(p => [...p, s * dep]); fill.push({ op: 'quad', a: q[0], b: q[s > 0 ? 1 : 3], c: q[2], d: q[s > 0 ? 3 : 1], color: shade(STONE, 0.86), vary: 0.03, surface: 'masonry' }); } }
  for (const s of [1, -1]) for (const z of [1]) fill.push({ op: 'box', w: 0.2, h: 1.06, d: 0.45, color: shade(STONE, 0.86), at: [s * 0.9, 1.46, 0], vary: 0.03, surface: 'masonry' });
  save('arch', [both(s => [0, 1, 2].map(i => block(0.36, 0.315, 0.5, [s * 0.82, i * 0.315 + 0.157, 0]))), v, fill, course([-1, -0.4, 0.35, 1], 1.93, 0.14, 0.52)]);
}

// ---- furniture ---------------------------------------------------------
reset(27);
save('bench', [
  widths(3, 0.78).reduce(([out, z], d) => [[...out, rail(1.7, 0.085, d - 0.01, [0, 0.86 + R(-0.004, 0.004), z + d / 2], { color: WOOD, bevel: 0.015 })], z + d], [[], -0.39])[0],
  both(s => both(k => wood(0.11, 0.84, 0.11, [s * 0.68, 0.41, k * 0.28], { color: DARK, bevel: 0.018, rot: [k * -0.07, 0, s * 0.05] }))), both(s => wood(0.08, 0.1, 0.62, [s * 0.69, 0.27, 0], { color: DARK })), rail(1.36, 0.045, 0.44, [0, 0.33, 0], { color: WOOD }), both(k => rail(1.4, 0.11, 0.05, [0, 0.77, k * 0.31])),
  // Vise, mallet, chisels, a coil of rope and work in progress.
  wood(0.26, 0.2, 0.07, [-0.52, 0.8, 0.44], { color: DARK, bevel: 0.015 }), { op: 'cyl', r0: 0.022, r1: 0.022, h: 0.14, seg: 8, color: IRON, at: [-0.52, 0.8, 0.46], rot: [Math.PI / 2, 0, 0], surface: 'metal', smooth: true }, tube([[-0.62, 0.8, 0.585], [-0.42, 0.8, 0.585]], 0.011, 6, IRON, 'metal'),
  wood(0.1, 0.1, 0.17, [0.02, 0.955, 0.12], { color: DARK, rot: [0, 0.5, 0], bevel: 0.015 }), tube([[0.04, 0.945, 0.16], [0.17, 0.93, 0.37]], [0.017, 0.02], 7, WOOD, 'wood'),
  [0, 1, 2].map(i => [tube([[0.33 + i * 0.085, 0.92, -0.2], [0.34 + i * 0.085, 0.92, -0.06]], [0.019, 0.015], 7, 0x7a5236, 'wood'), iron(0.022, 0.006, 0.13, [0.345 + i * 0.085, 0.914, 0.005], [0, 0.05, 0])]),
  [0, 1, 2].map(i => tube(Array.from({ length: 17 }, (_, k) => { const a = k / 16 * TAU; return [0.62 + Math.cos(a) * (0.13 - i * 0.012), 0.925 + i * 0.03, 0.16 + Math.sin(a) * (0.13 - i * 0.012)]; }), 0.017, 5, ROPE, 'cloth')),
  rail(0.62, 0.05, 0.14, [-0.42, 0.93, -0.16], { rot: [0, 0.13, 0], color: 0xa58259 }), [0, 1, 2].map(i => tube([[-0.5 + i * 0.16, 0.39, -0.12], [-0.46 + i * 0.16, 0.39, 0.14]], 0.045, 8, 0x5f4c3b, 'bark'))]);
{
  reset(29);
  const stones = Array.from({ length: 11 }, (_, i) => { const a = i / 11 * TAU + R(-0.08, 0.08); return { op: 'rock', r: R(0.13, 0.165), color: shade(0x6b6864, R(0.8, 1.1)), at: [Math.sin(a) * 0.46, 0.08, Math.cos(a) * 0.46], size: [1.05, 0.85, 0.85], rot: [0, a, 0], detail: 6, cuts: 0.9, rough: 0.03, seed: i + 3, smooth: true, vary: 0.03, surface: 'plain' }; });
  const logs = [0, 1, 2, 3].map(i => { const a = i / 4 * TAU + 0.4; return tube([[Math.sin(a) * 0.32, 0.06, Math.cos(a) * 0.32], [Math.sin(a) * -0.03, 0.2, Math.cos(a) * -0.03]], [0.052, 0.04], 7, 0x2f2622, 'bark'); });
  const embers = Array.from({ length: 9 }, (_, i) => ({ op: 'rock', r: R(0.035, 0.06), color: 0xc2481e, at: [R(-0.2, 0.2), 0.05, R(-0.2, 0.2)], detail: 4, cuts: 0.9, seed: i, glow: R(0.9, 1.8), surface: 'plain' }));
  const legs = [0, 1, 2].map(i => { const a = i / 3 * TAU + 0.5; return tube([[Math.sin(a) * 0.56, 0, Math.cos(a) * 0.56], [Math.sin(a) * -0.03, 1.28, Math.cos(a) * -0.03]], [0.02, 0.014], 6, IRON, 'metal'); });
  save('hearth', [{ op: 'cyl', r0: 0.42, r1: 0.4, h: 0.05, seg: 12, color: 0x2b2624, surface: 'plain' }, stones, logs, embers, legs, lash([0, 1.2, 0], 0.035, 0.05, 3), tube([[0, 1.2, 0], [0, 0.98, 0]], 0.008, 4, IRON, 'metal'), tube(Array.from({ length: 9 }, (_, i) => { const a = i / 8 * Math.PI; return [Math.cos(a) * 0.18, 0.8 + Math.sin(a) * 0.18, 0]; }), 0.009, 4, IRON, 'metal'),
    { op: 'lathe', profile: [[0, 0.56], [0.1, 0.57], [0.18, 0.63], [0.205, 0.71], [0.185, 0.79], [0.205, 0.81], [0.175, 0.81], [0.16, 0.78], [0, 0.775]], seg: 14, color: 0x35363a, smooth: true, surface: 'metal' }]);
  reset(31);
  const bricks = []; for (let c = 0; c < 7; c++) { const y = c * 0.2 + 0.1, r = c < 4 ? 0.74 - c * 0.012 : 0.7 * Math.cos((c - 3.4) * 0.36), tilt = c < 4 ? 0 : -(c - 3) * 0.28, n = Math.max(7, Math.round(r * 15)); for (let i = 0; i < n; i++) { const a = (i + (c % 2) * 0.5) / n * TAU; if (y < 0.72 && Math.cos(a) > 0.86) continue; bricks.push({ ...block(TAU * r / n, 0.205, 0.2, [Math.sin(a) * (r - 0.09), y, Math.cos(a) * (r - 0.09)], [tilt, a, 0]), color: shade(c > 3 ? 0x7d6355 : STONE, R(0.76, 1.08)) }); } }
  const mouth = Array.from({ length: 7 }, (_, i) => { const a = (i + 0.5) / 7 * Math.PI - Math.PI / 2; return block(0.17, 0.17, 0.32, [Math.sin(a) * 0.33, 0.42 + Math.cos(a) * 0.33, 0.72], [0, 0, -a]); });
  save('kiln', [{ op: 'lathe', profile: [[0.62, 0], [0.6, 0.8], [0.5, 1.1], [0.28, 1.34], [0, 1.4]], seg: 14, color: 0x241d1b, surface: 'plain' }, bricks, mouth, both(s => [0, 1].map(i => block(0.17, 0.21, 0.32, [s * 0.33, i * 0.21 + 0.105, 0.72]))), { op: 'box', w: 0.5, h: 0.03, d: 0.5, color: 0xb8431c, at: [0, 0.04, 0.68], glow: 1.3, surface: 'plain' },
    { op: 'lathe', profile: [[0.19, 1.3], [0.17, 1.72], [0.2, 1.74], [0.2, 1.82], [0.12, 1.82], [0.11, 1.5], [0, 1.5]], seg: 10, color: 0x6f5a4e, surface: 'masonry' }, tube([[0.62, 0.0, 0.55], [0.5, 0.9, 0.66]], 0.016, 6, IRON, 'metal'), iron(0.17, 0.02, 0.2, [0.64, 0.03, 0.56], [0.2, 0.2, 0])]);
}
reset(33);
{
  const quilt = (w, h, d, at, color, o = {}) => ({ op: 'box', w, h, d, color, at, bevel: 0.045, vary: 0.05, surface: 'cloth', smooth: true, ...o });
  save('bed', [both(s => both(k => wood(0.1, k < 0 ? 0.86 : 0.52, 0.1, [s * 0.47, k < 0 ? 0.43 : 0.26, k * 0.95], { color: DARK, bevel: 0.022 }))), both(s => wood(0.05, 0.2, 1.86, [s * 0.48, 0.25, 0], { surface: 'beam' })), [0.3, 0.5, 0.7].map(y => rail(0.9, 0.17, 0.04, [0, y, -0.95], { color: WOOD })), rail(0.9, 0.24, 0.045, [0, 0.33, 0.95], { color: WOOD }),
    quilt(0.9, 0.17, 1.82, [0, 0.31, 0], 0x7d6f58), quilt(0.62, 0.13, 0.32, [0.02, 0.43, -0.7], LINEN, { rot: [0.12, 0.05, 0] }), quilt(0.99, 0.09, 1.16, [0, 0.4, 0.3], 0x3d4a45), quilt(1.0, 0.1, 0.22, [0, 0.42, -0.2], 0x8a7c62, { rot: [0.05, 0.02, 0] }), quilt(0.5, 0.1, 0.3, [0.1, 0.48, 0.62], 0x6b443a, { rot: [0, 0.25, 0] }), lash([-0.47, 0.72, -0.95], 0.075, 0.07, 3), lash([0.47, 0.72, -0.95], 0.075, 0.07, 3)]);
}
reset(35);
{
  const lid = []; for (let i = 0; i < 6; i++) { const a = (i + 0.5) / 6 * Math.PI - Math.PI / 2; lid.push(rail(1.06, 0.05, 0.185, [0, 0.45 + Math.cos(a) * 0.2, Math.sin(a) * 0.3], { rot: [Math.atan2(Math.sin(a) * 0.2, Math.cos(a) * 0.3) , 0, 0], color: WOOD })); }
  const strap = x => tube(Array.from({ length: 11 }, (_, i) => { const a = i / 10 * Math.PI - Math.PI / 2; return [x, 0.46 + Math.cos(a) * 0.226, Math.sin(a) * 0.325]; }), 0.02, 4, IRON, 'metal');
  const end = s => Array.from({ length: 8 }, (_, i) => { const p = k => { const a = k / 8 * Math.PI - Math.PI / 2; return [s * 0.51, 0.45 + Math.cos(a) * 0.2, Math.sin(a) * 0.3]; }, c = [s * 0.51, 0.45, 0]; return { op: 'tri', a: c, b: s > 0 ? p(i + 1) : p(i), c: s > 0 ? p(i) : p(i + 1), color: shade(WOOD, 0.9), vary: 0.02, surface: 'wood' }; });
  save('chest', [both(k => [0.115, 0.32].map(y => rail(1.06, 0.2, 0.05, [0, y, k * 0.275], { color: WOOD }))), both(s => [0.115, 0.32].map(y => wood(0.05, 0.2, 0.52, [s * 0.5, y, 0]))), rail(1.02, 0.04, 0.54, [0, 0.03, 0]), rail(1.08, 0.04, 0.62, [0, 0.435, 0]), lid, both(end), both(s => [strap(s * 0.33), both(k => iron(0.045, 0.42, 0.014, [s * 0.33, 0.21, k * 0.306]))]),
    { op: 'box', w: 0.14, h: 0.16, d: 0.03, color: BRASS, at: [0, 0.4, 0.315], bevel: 0.01, surface: 'metal' }, { op: 'cyl', r0: 0.018, r1: 0.018, h: 0.01, seg: 8, color: 0x1f1c1a, at: [0, 0.39, 0.33], rot: [Math.PI / 2, 0, 0] }, both(s => tube(Array.from({ length: 7 }, (_, i) => { const a = i / 6 * Math.PI; return [s * (0.53 + Math.sin(a) * 0.05), 0.31 - Math.sin(a) * 0.09, Math.cos(a) * 0.11]; }), 0.016, 5, ROPE, 'cloth'))]);
}
reset(37);
save('lantern', [wood(0.15, 2.36, 0.15, [0, 1.18, 0], { color: DARK, bevel: 0.022, taper: 0.88 }), wood(0.42, 0.09, 0.13, [0, 0.045, 0], { color: DARK, bevel: 0.02 }), wood(0.13, 0.09, 0.42, [0, 0.05, 0], { color: DARK, bevel: 0.02 }), wood(0.09, 0.09, 0.66, [0, 2.24, 0.2], { bevel: 0.015 }), { ...wood(0.06, 0.5, 0.06, [0, 2.05, 0.18], {}), rot: [D45, 0, 0] }, lash([0, 2.24, 0.03], 0.1, 0.12, 4),
  tube([[0, 2.2, 0.45], [0, 2.1, 0.45]], 0.008, 4, IRON, 'metal'), { op: 'lathe', profile: [[0, 2.13], [0.04, 2.1], [0.05, 2.07], [0.115, 2.02], [0.125, 2.0], [0.09, 2.0]], seg: 12, color: BRASS, at: [0, 0, 0.45], smooth: true, surface: 'metal' }, { op: 'lathe', profile: [[0.06, 1.77], [0.092, 1.82], [0.098, 1.9], [0.085, 1.98], [0.07, 2.01]], seg: 12, color: 0xd99a45, at: [0, 0, 0.45], glow: 1.7, smooth: true, surface: 'glass' }, { op: 'lathe', profile: [[0, 1.7], [0.09, 1.7], [0.105, 1.73], [0.07, 1.78]], seg: 12, color: BRASS, at: [0, 0, 0.45], smooth: true, surface: 'metal' },
  [0, 1, 2, 3].map(i => { const a = i / 4 * TAU + 0.78, x = Math.sin(a), z = Math.cos(a); return tube([[x * 0.095, 1.75, 0.45 + z * 0.095], [x * 0.115, 1.88, 0.45 + z * 0.115], [x * 0.105, 2.01, 0.45 + z * 0.105]], 0.007, 4, BRASS, 'metal'); })]);
