// Builds the wild things and the first tools: node native/tools/art/nature.mjs
import { writeFileSync } from 'node:fs';
const root = new URL('../../content/models/', import.meta.url);
const round = v => typeof v === 'number' ? Math.round(v * 1e4) / 1e4 : Array.isArray(v) ? v.map(round) : v;
const save = (id, prims) => writeFileSync(new URL(`${id}.json`, root), '[\n' + prims.map(p => '  ' + JSON.stringify(Object.fromEntries(Object.entries(p).map(([k, v]) => [k, round(v)])))).join(',\n') + '\n]\n');
const rng = seed => () => { seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
const add = (a, b, k = 1) => a.map((v, i) => v + b[i] * k);
const lerp = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);
const TAU = Math.PI * 2;

// ---- trees -------------------------------------------------------------
function tree({ seed, height, girth, lean, bark, limbs, from, reach, rise, droop, clump, flat, leaves, crown, strands = 0, strandColors = [], strandLength = [1, 2] }) {
  const r = rng(seed), R = (a, b) => a + (b - a) * r(), out = [];
  const wood = (path, radii, seg) => out.push({ op: 'tube', path, r: radii, seg, color: bark, smooth: true, vary: 0.1 });
  // The trunk wanders: it grew in wind.
  const N = 8, dir = R(0, TAU), kink = R(0, TAU), trunk = [], radii = [];
  for (let i = 0; i <= N; i++) {
    const t = i / N, bend = Math.sin(t * Math.PI * 1.5) * lean;
    trunk.push([Math.sin(dir) * bend + Math.sin(kink + t * 5) * 0.1 * t, -0.25 + (height + 0.25) * t, Math.cos(dir) * bend + Math.cos(kink + t * 4) * 0.1 * t]);
    radii.push(girth * (0.2 + 0.8 * (1 - t) ** 0.75) * (i === 0 ? 1.45 : i === 1 ? 1.05 : R(0.92, 1.1)));
  }
  wood(trunk, radii, 8);
  const on = t => { const f = Math.min(t * N, N - 1e-4), i = Math.floor(f); return { p: lerp(trunk[i], trunk[i + 1], f - i), r: radii[i] + (radii[i + 1] - radii[i]) * (f - i) }; };
  // Buttress roots, half in the ground.
  const roots = 6; for (let i = 0; i < roots; i++) {
    const a = i / roots * TAU + R(-0.35, 0.35), len = girth * R(2.6, 4.4), d = [Math.sin(a), 0, Math.cos(a)], side = [d[2], 0, -d[0]], w = R(-0.3, 0.3) * len;
    const up = on((girth * R(2.0, 3.0) + 0.25) / height).p, base = on((girth * 0.8 + 0.25) / height).p;
    wood([up, add(base, d, girth * 0.95), add(add([0, girth * 0.22, 0], d, len * 0.6), side, w * 0.4), add(add([0, -0.14, 0], d, len), side, w)], [girth * 0.3, girth * 0.42, girth * 0.25, girth * 0.08], 5);
  }
  // Broken snags low on the trunk.
  for (let i = 0; i < 3; i++) { const { p, r: tr } = on(R(0.22, 0.5)), a = R(0, TAU), d = [Math.sin(a), 0.35, Math.cos(a)]; wood([p, add(p, d, tr + R(0.12, 0.35))], [tr * 0.38, tr * 0.2], 5); }
  const puff = (p, k) => out.push({ op: 'ball', r: clump * k, color: leaves[Math.floor(r() * leaves.length)], at: p, size: [1, flat, 1], rings: 4, seg: 7, jitter: 0.25, seed: Math.floor(r() * 99), sway: 0.45, vary: 0.2 });
  const tips = [];
  for (let i = 0; i < limbs; i++) {
    const t = from + (1 - from) * (i / limbs) ** 0.9 * 0.94, { p, r: tr } = on(t), a = i * 2.4 + dir + R(-0.35, 0.35), len = reach * (1.08 - 0.5 * (t - from) / (1 - from)) * R(0.8, 1.12);
    const d = [Math.sin(a), 0, Math.cos(a)], side = [d[2], 0, -d[0]], s = R(-0.18, 0.18) * len;
    const mid = add(add(add(p, d, len * 0.48), [0, 1, 0], rise * len * 0.42), side, s), end = add(add(add(p, d, len), [0, 1, 0], rise * len - droop * len), side, s * 0.4), lr = Math.min(tr * 0.62, girth * 0.4);
    wood([p, add(add(p, d, len * 0.2), [0, 1, 0], rise * len * 0.1), mid, end], [lr, lr * 0.8, lr * 0.52, lr * 0.16], 5);
    const fork = add(add(add(mid, side, (s > 0 ? -1 : 1) * len * R(0.32, 0.46)), d, len * 0.24), [0, 1, 0], len * R(0.05, 0.2));
    wood([mid, lerp(mid, fork, 0.5), fork], [lr * 0.42, lr * 0.3, lr * 0.1], 4);
    puff(end, R(0.85, 1.12)); puff(fork, R(0.65, 0.95)); if (r() < 0.55) puff(add(mid, [R(-0.2, 0.2), clump * 0.4, R(-0.2, 0.2)]), R(0.55, 0.8));
    tips.push(end, fork);
  }
  for (let i = 0; i < crown; i++) puff(add(trunk[N], [R(-0.6, 0.6) * clump, R(-0.1, 0.35), R(-0.6, 0.6) * clump]), R(0.8, 1.1));
  for (let i = 0; i < strands; i++) {
    const at = tips[i % tips.length], a = R(0, TAU), k = clump * R(0.2, 0.9), h = Math.min(R(...strandLength), at[1] - 2.0);
    out.push({ op: 'cyl', r0: 0.02, r1: 0.13, h, seg: 4, color: strandColors[i % strandColors.length], at: [at[0] + Math.sin(a) * k, at[1] - h, at[2] + Math.cos(a) * k], sway: 0.9 });
  }
  return out;
}
save('prop/umbrella', tree({ seed: 11, height: 7.6, girth: 0.33, lean: 0.55, bark: 0x77695c, limbs: 9, from: 0.5, reach: 2.7, rise: 0.42, droop: 0, clump: 1.02, flat: 0.42, leaves: [0x86452f, 0x74392b, 0x8f5535, 0x693d2d], crown: 3 }));
save('prop/goldcap', tree({ seed: 29, height: 5.9, girth: 0.27, lean: 0.8, bark: 0x6f665a, limbs: 8, from: 0.4, reach: 2.2, rise: 0.6, droop: 0, clump: 0.86, flat: 0.5, leaves: [0x8c7038, 0x7b6434, 0x967a42, 0x6b5f36], crown: 3 }));
save('prop/bellwillow', tree({ seed: 47, height: 4.9, girth: 0.3, lean: 0.7, bark: 0x635d52, limbs: 8, from: 0.45, reach: 2.0, rise: 0.5, droop: 0.28, clump: 0.8, flat: 0.55, leaves: [0x4c6650, 0x3f5b4c, 0x5b7053, 0x44604f], crown: 2, strands: 30, strandColors: [0x4c6650, 0x64785a, 0x3f5b4c], strandLength: [0.9, 2.3] }));

// ---- bush --------------------------------------------------------------
{
  const r = rng(5), R = (a, b) => a + (b - a) * r(), out = [];
  for (let i = 0; i < 9; i++) {
    const a = i * 2.4 + R(-0.3, 0.3), len = R(0.32, 0.62), h = R(0.4, 0.8), end = [Math.sin(a) * len, h, Math.cos(a) * len];
    out.push({ op: 'tube', path: [[Math.sin(a) * 0.05, -0.05, Math.cos(a) * 0.05], [end[0] * 0.35, h * 0.55, end[2] * 0.35], end], r: [0.026, 0.018, 0.007], seg: 5, color: 0x54443a, smooth: true });
    out.push({ op: 'ball', r: R(0.2, 0.3), color: [0x4a5a38, 0x3d5036, 0x5a623a][i % 3], at: end, size: [1, 0.75, 1], rings: 3, seg: 6, jitter: 0.25, seed: i + 2, sway: 0.2 });
    // Berries hang in small bunches under the leaves.
    if (i % 2 === 0) for (let k = 0; k < 5; k++) { const b = k * 2.4; out.push({ op: 'ball', r: R(0.026, 0.036), color: k % 3 ? 0xb0402a : 0xc65a2e, at: [end[0] * 1.32 + Math.sin(b) * 0.045, h - 0.05 - k * 0.026, end[2] * 1.32 + Math.cos(b) * 0.045], rings: 4, seg: 6, jitter: 0.04, glow: 0.22, smooth: true }); }
  }
  save('prop/berrybush', out);
}

// ---- stone -------------------------------------------------------------
const rock = (r, color, at, size, rot, seed, detail = 9, cuts = 0.8, surface = undefined) => ({ op: 'rock', r, color, at, size, rot, seed, detail, cuts, rough: 0.025, vary: 0.02, smooth: true, ...(surface && { surface }) });
save('prop/boulder', [
  rock(1.15, 0x75736f, [0, 0.42, 0], [1.2, 0.86, 0.98], [0.1, 0.4, -0.13], 7, 13, 1),
  rock(0.72, 0x6b6966, [0.86, 0.16, 0.42], [1.1, 0.72, 0.9], [0.1, 1.2, 0.24], 13, 10, 0.95),
  rock(0.46, 0x7e7a72, [-0.98, 0.06, 0.5], [1.15, 0.7, 0.9], [0, 2.1, -0.1], 19, 8, 0.9),
  rock(0.22, 0x6f6c68, [0.35, 0.03, 1.12], [1.2, 0.7, 1], [0, 0.6, 0.1], 23, 6), rock(0.15, 0x7a766f, [-0.42, 0.02, 1.08], [1.1, 0.7, 1], [0, 1.6, 0], 31, 5),
]);
save('prop/pebble', [rock(0.17, 0x625f5a, [0, 0.07, 0], [1.25, 0.66, 0.95], [0.1, 0.5, 0.08], 3, 7, 0.9, 'plain'), rock(0.1, 0x56534f, [0.23, 0.04, 0.09], [1.1, 0.7, 1], [0, 1.4, 0], 8, 5, 0.9, 'plain'), rock(0.06, 0x6a665f, [0.08, 0.025, 0.22], [1, 0.7, 1.2], [0, 0.4, 0], 9, 5, 0.9, 'plain')]);
save('item/stone', [rock(0.16, 0x85817a, [0, 0.12, 0], [1.2, 0.78, 0.98], [0.1, 0.5, 0.12], 3, 8), rock(0.09, 0x6d6a66, [0.17, 0.06, 0.1], [1.1, 0.8, 1], [0, 1.1, 0], 8, 6)]);
{
  // Basalt: six-sided shafts, cracked across into drums, leaning on each other.
  const r = rng(17), R = (a, b) => a + (b - a) * r(), out = [];
  const spots = [[0, 0, 3.6], [0.82, 0.12, 2.5], [-0.42, 0.74, 2.9], [-0.46, -0.72, 1.75], [0.42, -0.76, 1.2], [0.43, 0.86, 1.4], [-0.9, 0.05, 2.1], [1.18, -0.62, 0.6]];
  spots.forEach(([x, z, h], i) => {
    const color = [0x5b5a5c, 0x646264, 0x555457][i % 3], yaw = R(-0.06, 0.06); let y = -0.5, dx = 0, dz = 0;
    while (y < h) {
      const drum = Math.min(R(0.55, 1.15), h - y + 0.05), w = 0.46 * R(0.95, 1.02), top = y + drum >= h;
      out.push({ op: 'lathe', profile: [[w * 0.95, 0], [w, 0.035], [w, drum - 0.05], [w * (top ? 0.86 : 0.95), drum], ...(top ? [[0, drum + 0.015]] : [])], seg: 6, color, at: [x + dx, y, z + dz], rot: [top ? R(-0.07, 0.07) : 0, yaw, top ? R(-0.07, 0.07) : 0], vary: 0.16 });
      y += drum; dx += R(-0.025, 0.025); dz += R(-0.025, 0.025);
    }
  });
  for (let i = 0; i < 6; i++) { const a = R(0, TAU), d = R(1.15, 1.6); out.push(rock(R(0.13, 0.3), 0x5e5c5d, [Math.sin(a) * d, 0.04, Math.cos(a) * d], [1.2, 0.7, 1], [0, R(0, 6), 0.1], i + 40, 6, 0.95)); }
  save('prop/column', out);
}

// A knapped blade. `rim` is its outline in the YZ plane; `ridge` points sit at half thickness; x is across.
function knap(rim, middle, thick, color, seed, edgeColor = color) {
  const r = rng(seed), out = [], n = rim.length, inner = rim.map(p => { const k = 0.2 + r() * 0.24; return [lerp(p, middle, k), thick * (0.72 + r() * 0.24)]; });
  const face = (p, s, c) => { const [a, b, d] = p, u = add(b, a, -1), v = add(d, a, -1); out.push({ op: 'tri', a, b: (u[1] * v[2] - u[2] * v[1]) * s > 0 ? b : d, c: (u[1] * v[2] - u[2] * v[1]) * s > 0 ? d : b, color: c, vary: 0.12, surface: 'plain' }); };
  for (const s of [1, -1]) for (let i = 0; i < n; i++) {
    const j = (i + 1) % n, a = [0, ...rim[i]], b = [0, ...rim[j]], A = [inner[i][1] * s, ...inner[i][0]], B = [inner[j][1] * s, ...inner[j][0]];
    face([a, b, A], s, edgeColor); face([b, B, A], s, color); face([A, B, [thick * s, ...middle]], s, color);
  }
  return out;
}
const wrap = (y0, y1, rx, turns, color, thick = 0.007, cx = 0) => ({ op: 'tube', path: Array.from({ length: turns * 10 + 1 }, (_, i) => { const a = i / 10 * TAU, t = i / (turns * 10); return [Math.sin(a) * rx + cx, y0 + (y1 - y0) * t + Math.sin(a * 0.5) * 0.004, Math.cos(a) * rx]; }), r: [thick], seg: 4, color, smooth: true, surface: 'cloth', vary: 0.2 });
const haft = (len, bow, color) => ({ op: 'tube', path: [[0, -0.3, 0.012], [0, -0.27, 0.006], [0, -0.12, 0], [0.003, 0.1, bow], [-0.003, 0.35, bow * 1.1], [0, len - 0.34, 0], [0, len - 0.3, 0]], r: [0.02, 0.03, 0.023, 0.021, 0.021, 0.024, 0.018], seg: 9, color, smooth: true, surface: 'wood', vary: 0.05 });
const loose = (y, z, s) => ({ op: 'tube', path: [[0.03 * s, y, z], [0.045 * s, y - 0.045, z + 0.012], [0.038 * s, y - 0.1, z - 0.004]], r: [0.006, 0.005, 0.003], seg: 4, color: 0x9b8a6b, surface: 'cloth' });

save('item/axe', [
  haft(1.04, -0.014, 0x7c5f45),
  ...knap([[0.515, -0.085], [0.53, 0.02], [0.49, 0.1], [0.452, 0.19], [0.5, 0.222], [0.565, 0.236], [0.632, 0.226], [0.688, 0.196], [0.655, 0.1], [0.632, 0.015], [0.645, -0.075], [0.585, -0.108]], [0.58, 0.045], 0.036, 0x55565a, 9, 0x6c6c6b),
  wrap(0.5, 0.665, 0.037, 6, 0xa08e6c, 0.0075), wrap(0.655, 0.51, 0.041, 3, 0x8d7b5c, 0.0065), loose(0.52, 0.02, 1), loose(0.53, -0.02, -1),
  wrap(-0.23, -0.03, 0.026, 8, 0x4e372b, 0.0068),
]);
save('item/pick', [
  haft(1.04, 0.01, 0x745a43),
  { op: 'tube', path: [[0, 0.5, 0.39], [0, 0.57, 0.27], [0, 0.625, 0.12], [0, 0.64, 0], [0, 0.625, -0.12], [0, 0.575, -0.25], [0, 0.53, -0.33]], r: [0.003, 0.021, 0.036, 0.043, 0.038, 0.026, 0.009], seg: 6, color: 0x515257, vary: 0.3 },
  wrap(0.575, 0.7, 0.043, 4, 0xa08e6c, 0.0075), wrap(0.69, 0.585, 0.047, 3, 0x8d7b5c, 0.0065), loose(0.58, 0.02, 1),
  wrap(-0.23, -0.05, 0.026, 7, 0x4e372b, 0.0068),
]);
const lay = (prims, at, rot) => prims.map(p => { // lay a blade flat on the ground
  const spin = v => { const [x, y, z] = v, c = Math.cos(rot), s = Math.sin(rot); return [at[0] + y * c + z * s, at[1] + x, at[2] - y * s + z * c]; };
  const q = { ...p, a: spin(p.a), b: spin(p.c), c: spin(p.b) }; return q;
});
save('prop/flintstone', [
  ...lay(knap([[-0.2, 0.0], [-0.12, 0.09], [0.02, 0.12], [0.16, 0.06], [0.24, -0.02], [0.12, -0.1], [-0.06, -0.11]], [0.01, 0.0], 0.055, 0x3b3d42, 3, 0x54555a), [0, 0.05, 0], 0.4),
  ...lay(knap([[-0.09, 0], [-0.03, 0.055], [0.06, 0.03], [0.1, -0.02], [0, -0.055]], [0, 0], 0.03, 0x45464a, 8, 0x86827a), [0.2, 0.03, 0.17], 1.6),
  rock(0.07, 0x6f6a5f, [-0.19, 0.03, 0.12], [1.2, 0.7, 1], [0, 0.4, 0], 4, 5, 0.9, 'plain'),
]);

// ---- wood --------------------------------------------------------------
const stick = (path, r, color = 0x6d5a49, seg = 7) => ({ op: 'tube', path, r, seg, color, smooth: true, surface: 'wood', vary: 0.06 });
save('prop/branch', [
  stick([[-0.55, 0.05, 0.05], [-0.25, 0.075, -0.02], [0.08, 0.06, 0.03], [0.36, 0.09, -0.05], [0.58, 0.07, -0.02]], [0.042, 0.047, 0.038, 0.026, 0.009]),
  stick([[-0.05, 0.065, 0.01], [0.1, 0.1, 0.15], [0.2, 0.08, 0.3]], [0.028, 0.019, 0.005], undefined, 5), stick([[0.2, 0.075, 0], [0.33, 0.15, -0.14], [0.42, 0.13, -0.24]], [0.02, 0.013, 0.004], undefined, 5),
  stick([[-0.3, 0.07, 0], [-0.33, 0.15, -0.07]], [0.022, 0.012], undefined, 5),
]);
{
  const log = (x, y, z, r, yaw, tone) => { const c = Math.cos(yaw), s = Math.sin(yaw), at = (t, dy = 0) => [x + t * c, y + dy, z - t * s]; return [
    { op: 'tube', path: [at(-0.31), at(-0.1, 0.008), at(0.12, -0.004), at(0.31)], r: [r, r * 0.97, r * 1.03, r * 0.94], seg: 10, color: tone, smooth: true, surface: 'plain', vary: 0.3 },
    ...[-1, 1].flatMap(e => [[1.0, 0x5b4838, 0.311], [0.9, 0xa98a62, 0.314], [0.55, 0x94744f, 0.316], [0.22, 0x7b5c3e, 0.318]].map(([k, color, d]) => ({ op: 'cyl', r0: r * k * 0.97, r1: r * k * 0.93, h: 0.004, seg: 10, color, at: at(e * d), rot: [0, yaw, -e * Math.PI / 2], vary: 0.12 }))) ]; };
  save('item/wood', [...log(0, 0.075, 0.075, 0.075, 0.04, 0x65523f), ...log(0.02, 0.07, -0.08, 0.07, -0.06, 0x5b4a3b), ...log(-0.01, 0.195, 0.0, 0.068, 0.12, 0x6c5844)]);
}
