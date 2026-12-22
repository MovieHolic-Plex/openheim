// Writes content/bodies/keeper.json: a weathered lighthouse keeper in storm oilskins. Usage: node keeper.mjs [output]
import { Body, add, sub, mul, mix, unit, cross, shade, blend, face, along, tube, box, lathe, sheet, ribbon, linear, skinned } from './lib.mjs';
import { head, hat, features } from './head.mjs';
import { bones } from './bones.mjs';
import fs from 'node:fs';

const COAT = 0x494d40, DARK = 0x3e4135, LINING = 0x5a5340, SALT = 0x6c6c5c, KNIT = 0x7b7365, CORAL = 0x7a463c, CANVAS = 0x3b3d3d, BOOT = 0x383330, CUFF = 0x5c5141, GLOVE = 0x4d3f33, BELT = 0x4a3324, BRASS = 0x86683a, OLD = 0x5f4b2e, ROPE = 0x93805f, WOOD = 0x5e4430, IRON = 0x3e4048;
const M = { mirror: true }, PI = Math.PI;
const b = new Body({ bones, cell: 0.008, melt: 0.02, cloak: { outer: 0x46463a, lining: 0x3c3a30, length: 0.79, flare: 1.15, shoulders: [0.104, 0.105, 1.345] } });
const rnd = (i, k = 1) => { const v = Math.sin(i * 127.1 + k * 311.7) * 43758.5453; return v - Math.floor(v); };

head(b); hat(b);

// ------------------------------------------------------------------ coat
const torso = (layer, grow, o = {}, shoulders = true) => {
  b.put(layer, [0, 1.225, -0.002], [0, 1.35, -0.006], 0.158 + grow, 0.158 + grow, { bone: 'chest', flat: 0.74, ...o });
  if (shoulders) b.put(layer, [0.035, 1.452, -0.018], [0.168, 1.413, -0.012], 0.05 + grow, 0.046 + grow, { bone: 'chest', ...M, ...o });
  b.put(layer, [0, 1.1, 0], [0, 1.215, 0], 0.146 + grow, 0.155 + grow, { bone: 'spine', flat: 0.75, ...o });
  b.put(layer, [0, 0.985, 0], [0, 1.08, 0], 0.155 + grow, 0.146 + grow, { bone: 'pelvis', flat: 0.77, ...o });
};
// `t` runs 0..1 along the upper arm and 1..2 along the forearm; `out` leans towards the body
const arm = (t, out = 0, z = 0) => { const p = t < 1 ? [mix(0.185, 0.3686, t), mix(1.42, 1.202, t)] : [mix(0.3686, 0.5374, t - 1), mix(1.202, 1.0016, t - 1)]; return [p[0] - 0.765 * out, p[1] - 0.644 * out, -0.01 + z]; };
b.layer('coat', { color: COAT, cell: 0.0105, melt: 0.03 });
torso('coat', 0);
b.put('coat', arm(0.03), arm(0.93), 0.047, 0.051, { bone: 'armL', ...M });
b.put('coat', arm(1), arm(1.73), 0.051, 0.0495, { bone: 'foreL', ...M });
for (const [t, k, r] of [[0.72, 1, 0.014], [0.87, -1, 0.016], [1.04, 1, 0.0155], [1.2, -1, 0.014], [1.4, 1, 0.0125]]) {   // cloth gathers around the elbow
  const o = { bone: t < 1 ? 'armL' : 'foreL', ...M };
  b.chain('coat', [arm(t - 0.05 * k, 0.026, 0.036), arm(t, 0.044, 0.002), arm(t + 0.07 * k, 0.024, -0.038)], [r * 0.6, r, r * 0.5], o);
}
// and sags over the belt
for (const [x0, y0, x1, y1, r] of [[0.15, 1.165, 0.06, 1.118, 0.013], [0.155, 1.118, 0.075, 1.098, 0.015], [-0.152, 1.175, -0.07, 1.112, 0.014], [-0.15, 1.115, -0.09, 1.1, 0.015], [-0.13, 1.235, -0.075, 1.17, 0.011]]) {
  const z = x => 0.72 * Math.sqrt(0.15 ** 2 - Math.min(Math.abs(x), 0.149) ** 2) - 0.004; b.put('coat', [x0, y0, z(x0)], [x1, y1, z(x1)], r * 0.6, r, { bone: 'spine' });
}
b.layer('elbow', { bone: 'foreR', color: 0x3d3a30, material: 'leather', cell: 0.0075, melt: 0.008 });
{ const f = v => [-v[0], v[1], v[2]]; b.put('elbow', f(arm(1.02, -0.002)), f(arm(1.42, -0.002)), 0.0545, 0.054, { cap: true }); b.cut('elbow', f(arm(1.2, -0.02)), [0.765, -0.644, 0]); }
// opening at the throat
const V = [[0.012, 1.375, 0.114], [0.0, 1.56, 0.092], 0.009, 0.066];
b.carve('coat', ...V);

b.layer('cuffs', { bone: 'foreL', color: DARK, cell: 0.0075, melt: 0.012, ...M });
b.put('cuffs', arm(1.46), arm(1.86), 0.0555, 0.0585, { cap: true });
b.hem('cuffs', arm(1.8), [0.644, -0.765, 0], 0.1, M); b.hem('cuffs', arm(1.52), [-0.644, 0.765, 0], 0.1, { deep: 0.08 });

// skirt: panels fall in uneven folds and follow the thighs
const skirt = (y, grow = 0) => mix(0.232, 0.15, (y - 0.53) / 0.51) + grow;
b.layer('skirt', { bone: 'pelvis', color: COAT, cell: 0.009, melt: 0.024, loose: true });
b.put('skirt', [0, 1.06, 0], [0, 0.518, -0.0125], skirt(1.06), skirt(0.518), { flat: 0.83, cap: true });
for (let i = 0; i < 15; i++) {
  const a = 0.75 + (i + (rnd(i) - 0.5) * 0.5) / 14 * (2 * PI - 1.5), top = 0.86 + rnd(i, 2) * 0.12, r = 0.014 + rnd(i, 3) * 0.013, R0 = skirt(top) - 0.012, R1 = skirt(0.518) - r * 0.35;
  b.put('skirt', [Math.sin(a) * R0, top, Math.cos(a) * R0 * 0.83], [Math.sin(a + 0.05) * R1, 0.522, Math.cos(a + 0.05) * R1 * 0.83 - 0.013], 0.008, r, { cap: true });
}
b.hem('skirt', [0, 0.535, -0.012], [0.1, -1, 0.06]);
b.carve('skirt', [0, 0.625, 0], [0, 0.4, -0.013], skirt(0.625, -0.03), skirt(0.4, -0.02), { flat: 0.83, cap: true });
b.carve('skirt', [0.05, 0.8, 0.165], [0.085, 0.48, 0.2], 0.002, 0.055);        // the front hangs open lower down
b.carve('skirt', [0.0, 0.8, -0.165], [0.012, 0.48, -0.21], 0.002, 0.034);      // riding vent behind
for (let i = 0; i < 12; i++) {
  const a = i / 12 * 2 * PI, y = 0.527 + rnd(i, 7) * 0.035, R = skirt(y);
  b.paint('skirt', SALT, [Math.sin(a) * R, y, Math.cos(a) * R * 0.83 - 0.01], [Math.sin(a + 0.4) * R, 0.535 + rnd(i, 8) * 0.03, Math.cos(a + 0.4) * R * 0.83 - 0.01], 0.012, 0.016);
}

// a pocket that has carried too much for too long
{ const at = (a, y, off) => { const R = skirt(y, off); return [Math.sin(a) * R, y, Math.cos(a) * R * 0.83 - 0.004]; };
  b.layer('pocket', { bone: 'pelvis', color: shade(COAT, 0.94), cell: 0.0085, melt: 0.02, loose: true });
  const row = (l, y, a0, a1, off, r) => b.chain(l, [0, 0.33, 0.67, 1].map(t => at(mix(a0, a1, t), y - Math.sin(t * PI) * 0.006 - t * 0.006, off)), r);
  row('pocket', 0.84, -0.56, -1.08, -0.008, 0.013); row('pocket', 0.812, -0.55, -1.1, -0.005, 0.017); row('pocket', 0.782, -0.54, -1.1, -0.003, 0.021); row('pocket', 0.752, -0.56, -1.08, -0.004, 0.022);
  b.layer('pocket-flap', { bone: 'pelvis', color: 0x4f4a38, cell: 0.0075, melt: 0.02, loose: true });
  row('pocket-flap', 0.866, -0.52, -1.13, 0.003, 0.0085); row('pocket-flap', 0.852, -0.52, -1.14, 0.0085, 0.0085); row('pocket-flap', 0.838, -0.53, -1.14, 0.013, 0.008); row('pocket-flap', 0.824, -0.55, -1.12, 0.0165, 0.0075); }

// double-breasted front, buttoned well over to the left
b.layer('front', { color: shade(COAT, 1.08), cell: 0.009, melt: 0.024 });
torso('front', 0.0055, {}, false);
b.carve('front', [V[0][0] + 0.004, V[0][1], V[0][2]], V[1], V[2] + 0.002, V[3] + 0.004);
b.cut('front', [0.078, 1.2, 0], [1, 0.1, 0]); b.cut('front', [-0.104, 1.2, 0], [-1, 0.12, 0]);
b.cut('front', [0, 1.2, 0.035], [0, 0, -1]); b.cut('front', [0, 1.02, 0], [0, -1, 0]); b.cut('front', [0, 1.44, 0], [0, 1, 0]);
b.layer('apron', { bone: 'pelvis', color: shade(COAT, 1.08), cell: 0.009, melt: 0.018, loose: true });
b.put('apron', [0, 1.055, 0], [0, 0.511, -0.0125], skirt(1.055, 0.009), skirt(0.511, 0.009), { flat: 0.83, cap: true }); b.hem('apron', [0, 0.52, -0.012], [-0.09, -1, 0]);
b.carve('apron', [0, 0.95, 0], [0, 0.4, -0.013], skirt(0.95, -0.014), skirt(0.4, -0.012), { flat: 0.83, cap: true });
b.cut('apron', [0.082, 0.95, 0], [1, -0.15, 0]); b.cut('apron', [-0.1, 0.8, 0], [-1, 0.02, 0]); b.cut('apron', [0, 1, 0.05], [0, 0, -1]);
b.paint('apron', SALT, [-0.12, 0.535, 0.18], [0.0, 0.55, 0.2], 0.014, 0.02); b.paint('apron', SALT, [0.0, 0.55, 0.2], [0.1, 0.53, 0.18], 0.02, 0.012);

// a patch cut from some other coat
b.layer('patch', { bone: 'pelvis', color: 0x5c4c39, cell: 0.0075, melt: 0.008, loose: true });
b.put('patch', [0, 0.8, 0], [0, 0.56, -0.012], skirt(0.8, 0.0145), skirt(0.56, 0.0145), { flat: 0.83, cap: true });
for (const [p, n] of [[[0, 0.72, 0], [0.14, 1, 0]], [[0, 0.628, 0], [-0.06, -1, 0]], [[-0.086, 0.7, 0], [-1, 0.16, 0]], [[-0.012, 0.7, 0], [1, 0.05, 0]], [[0, 0.7, 0.02], [0, 0, -1]]]) b.cut('patch', p, n);

const on = (layers, x, y, off = 0) => { const { p, n } = b.hit(layers, [x, y, 0.4], [0, 0, -1]); return add(p, mul(n, off)); };
// storm collar, open at the throat
b.layer('collar', { color: DARK, cell: 0.0085, melt: 0.013 });
b.put('collar', [0, 1.468, -0.02], [0, 1.592, -0.027], 0.0955, 0.109, { flat: 0.96, cap: true }); b.hem('collar', [0, 1.564, -0.026], [0, 1, 0.24]);
b.carve('collar', [0, 1.44, -0.018], [0, 1.7, -0.03], 0.0805, 0.099, { flat: 0.96, cap: true });
b.carve('collar', [0, 1.45, 0.075], [0, 1.6, 0.095], 0.024, 0.07);

// storm yoke: a second thickness of the same cloth over the shoulders, ending at the sleeve seam
const YOKE = { x: 0.176, y: 1.32, tilt: 0.13, back: 0.32 };
b.layer('yoke', { color: 0x434739, cell: 0.0085, melt: 0.03 });
b.put('yoke', [0, 1.225, -0.002], [0, 1.35, -0.006], 0.1655, 0.1655, { flat: 0.74 });
b.put('yoke', [0.035, 1.452, -0.018], [0.168, 1.413, -0.012], 0.0555, 0.0505, M);
b.put('yoke', arm(0.03), arm(0.93), 0.0512, 0.0552, { bone: 'armL', ...M });
b.put('yoke', [0, 1.275, -0.024], [0, 1.42, -0.014], 0.163, 0.14, { flat: 0.74 });   // stands off the back, over the cloak that hangs from it
b.cut('yoke', [0, YOKE.y, 0], [YOKE.tilt, -1, YOKE.back], M);
b.cut('yoke', [YOKE.x, 1.42, 0], [1, -0.27, 0], M);
b.carve('yoke', [0.022, 1.3, 0.13], [0.006, 1.5, 0.12], 0.062, 0.066);

// ------------------------------------------------------------------ neck wear
b.layer('knit', { color: KNIT, cell: 0.006, melt: 0.005 });
b.put('knit', [0, 1.41, 0.032], [0, 1.455, 0.024], 0.067, 0.061, { bone: 'chest' });
{ // turned-down roll neck, ribbed; its rim is one clean ring
  const RIBS = 28, rim = [[0.046, 1.522, 0.3], [0.056, 1.533, 0.5], [0.0605, 1.5405, 0.7], [0.066, 1.5435, 0.95], [0.0725, 1.5425, 1], [0.0775, 1.537, 1], [0.0795, 1.527, 1], [0.0795, 1.514, 0.96], [0.077, 1.504, 0.8], [0.072, 1.501, 0.55], [0.0715, 1.487, 0.62, 0.006], [0.0715, 1.465, 0.85, 0.018], [0.069, 1.435, 0.95, 0.031], [0.069, 1.4, 1, 0.0395]];
  b.trim('neck', 'cloth', skinned(rim.map(([r, y, lit, out = 0], j) => Array.from({ length: RIBS * 3 + 1 }, (_, i) => {
    const a = i / (RIBS * 3) * 2 * PI, rib = i % 3 ? -0.5 : 1, R = r + rib * (j < 3 ? 0.0005 : 0.0013);
    return { p: [Math.sin(a) * R, y - 0.003 * Math.cos(a) + 0.0012 * Math.sin(2 * a + 1), -0.0105 + out + Math.cos(a) * R], c: linear(shade(KNIT, lit * (rib > 0 ? 1.04 : 0.82))) };
  })), true));
}
for (let i = -4; i <= 4; i++) b.chain('knit', [[i * 0.0115, 1.402, 0.0965], [i * 0.012, 1.48, 0.0745 - Math.abs(i) * 0.0015]], 0.0065, { bone: 'chest' });

b.layer('scarf', { color: CORAL, cell: 0.005, melt: 0.009, bone: 'chest' });
const ring = [[0.012, 1.468, 0.082], [0.05, 1.482, 0.064], [0.079, 1.503, 0.02], [0.077, 1.506, -0.035], [0.045, 1.504, -0.078], [0, 1.503, -0.09], [-0.045, 1.504, -0.078], [-0.077, 1.506, -0.035], [-0.079, 1.503, 0.02], [-0.045, 1.482, 0.066], [0.012, 1.468, 0.082]];
b.chain('scarf', ring, [0.011, 0.0125, 0.0115, 0.013, 0.012, 0.013, 0.012, 0.013, 0.0115, 0.0125, 0.011]);
b.chain('scarf', ring.map(([x, y, z]) => [x * 1.03, y - 0.013, z * 1.04]).slice(1, 10), [0.008, 0.009, 0.01, 0.009, 0.01, 0.009, 0.01, 0.009, 0.008]);
b.put('scarf', [0.004, 1.461, 0.0875], [0.02, 1.46, 0.0875], 0.0125, 0.012);
for (const x of b.blobs) if (['collar', 'knit', 'scarf'].includes(x.layer)) { x.a = add(x.a, [0, -0.008, 0.005]); x.b = add(x.b, [0, -0.01, x.layer === 'collar' ? 0.01 : 0.006]); }
// ------------------------------------------------------------------ belt and what hangs from it
b.layer('belt', { bone: 'pelvis', color: BELT, material: 'leather', rigid: true, cell: 0.0075, melt: 0.004 });
b.put('belt', [0.002, 1.047, 0], [-0.0015, 1.088, 0], 0.1625, 0.1605, { flat: 0.775, cap: true });
b.layer('sheath', { bone: 'pelvis', color: 0x3c2a1e, material: 'leather', rigid: true, cell: 0.007, melt: 0.004 });
b.put('sheath', [0.166, 1.055, -0.055], [0.206, 0.87, -0.075], 0.02, 0.011, { flat: 1.35 });
b.layer('roll', { bone: 'pelvis', color: 0x57513f, rigid: true, cell: 0.01, melt: 0.02 });
b.put('roll', [-0.13, 0.998, -0.142], [0.13, 0.998, -0.142], 0.04, 0.038, { cap: true }); b.hem('roll', [0.12, 0.998, -0.142], [1, 0, 0], 0.1); b.hem('roll', [-0.12, 0.998, -0.142], [-1, 0, 0], 0.1);

// ------------------------------------------------------------------ legs
b.layer('legs', { bone: 'legL', color: CANVAS, cell: 0.01, melt: 0.02, ...M });
b.put('legs', [0.094, 0.74, 0.001], [0.098, 0.52, 0.004], 0.086, 0.074); b.put('legs', [0.099, 0.5, 0.004], [0.099, 0.4, -0.004], 0.073, 0.074, { bone: 'shinL' });
b.put('legs', [0.06, 0.505, 0.036], [0.135, 0.482, 0.036], 0.029, 0.025, { bone: 'shinL' });
b.layer('boots', { bone: 'shinL', color: BOOT, material: 'leather', cell: 0.0095, melt: 0.022, ...M });
b.put('boots', [0.099, 0.4, -0.004], [0.1, 0.13, -0.014], 0.0725, 0.055); b.put('boots', [0.1, 0.36, -0.026], [0.1, 0.27, -0.024], 0.062, 0.056);
b.put('boots', [0.1, 0.105, -0.018], [0.1, 0.06, -0.034], 0.052, 0.046, { bone: 'footL' });
b.put('boots', [0.1, 0.1, -0.005], [0.104, 0.062, 0.075], 0.05, 0.046, { bone: 'footL' });
b.put('boots', [0.104, 0.056, 0.07], [0.109, 0.05, 0.14], 0.048, 0.0475, { bone: 'footL' });
for (const [y, z] of [[0.2, 0.04], [0.165, 0.043], [0.13, 0.05]]) b.carve('boots', [0.05, y + 0.012, z + 0.012], [0.15, y - 0.004, z + 0.012], 0.0065, 0.0065);
b.layer('tops', { bone: 'shinL', color: CUFF, material: 'leather', cell: 0.008, melt: 0.013, ...M });
b.put('tops', [0.099, 0.373, -0.006], [0.099, 0.474, -0.004], 0.0815, 0.089, { cap: true }); b.hem('tops', [0.099, 0.462, -0.004], [0.1, 1, -0.1], 0.0985, M); b.hem('tops', [0.099, 0.385, -0.004], [0, -1, 0], 0.0985, M); b.carve('tops', [0.099, 0.44, -0.006], [0.099, 0.48, -0.004], 0.07, 0.074, { cap: true });
b.layer('soles', { bone: 'footL', color: 0x1d1b1a, material: 'leather', rigid: true, cell: 0.0075, melt: 0.012, ...M });
b.put('soles', [0.1, 0.0, -0.042], [0.1, 0.034, -0.04], 0.048, 0.0485, { cap: true });
b.put('soles', [0.108, 0.003, 0.108], [0.108, 0.024, 0.108], 0.0535, 0.0535, { flat: 1.52, cap: true });
b.put('soles', [0.103, 0.012, -0.03], [0.106, 0.013, 0.06], 0.012, 0.012); b.ball('soles', [0.108, 0.013, 0.17], 0.009);

// ------------------------------------------------------------------ gloves, closed around an axis along Z
const hand = (d, n, z) => [0.5374 + d * 0.644 - n * 0.765, 1.0016 - d * 0.765 - n * 0.644, -0.01 + z];   // along the hand, towards the palm
b.layer('palm', { bone: 'handL', color: GLOVE, material: 'leather', cell: 0.0055, melt: 0.012, ...M });
b.put('palm', hand(-0.02, 0, 0), hand(0.02, 0.002, 0.002), 0.03, 0.028);
const rows = [-0.032, -0.0105, 0.011, 0.032];
rows.forEach((z, i) => b.put('palm', hand(0.012, 0.002, z * 0.55), hand(0.082 - Math.abs(i - 2) * 0.003, -0.001, z), 0.0165, 0.0135));
b.put('palm', hand(0.022, 0.012, 0.018), hand(0.048, 0.02, 0.036), 0.019, 0.0165);
rows.forEach((z, i) => {
  const k = [0.86, 0.96, 1, 0.94][i], l = b.layer('finger' + i, { bone: 'handL', color: shade(GLOVE, 0.95), material: 'leather', cell: 0.005, melt: 0.004, ...M });
  const c = (a, r) => hand(0.083 + Math.cos(a) * r * k, 0.0295 + Math.sin(a) * r * k, z);
  b.chain(l, [c(-1.62, 0.0305), c(-0.55, 0.034), c(0.52, 0.0325), c(1.5, 0.029), c(2.1, 0.026)], [0.0125, 0.0122, 0.0112, 0.0102, 0.0092].map(r => r * k));
});
b.layer('thumb', { bone: 'handL', color: shade(GLOVE, 0.95), material: 'leather', cell: 0.005, melt: 0.005, ...M });
b.chain('thumb', [hand(0.03, 0.014, 0.036), hand(0.054, 0.03, 0.05), hand(0.078, 0.053, 0.047), hand(0.09, 0.064, 0.032)], [0.0155, 0.0145, 0.0125, 0.0105]);
b.layer('gauntlet', { bone: 'handL', color: shade(GLOVE, 0.8), material: 'leather', cell: 0.0055, melt: 0.004, ...M });
b.put('gauntlet', hand(-0.012, 0, 0), hand(0.012, 0.001, 0), 0.0365, 0.0335, { cap: true });

// ------------------------------------------------------------------ hard details
const over = (layers, x, y, from = [0, 0, 1]) => b.hit(layers, add([x, y, 0], mul(from, 0.4)), mul(from, -1));
// lapels turned back from the throat
for (const s of [1, -1]) {
  const rows = [[1.383, 0.011, 0.015], [1.394, 0.016, 0.031], [1.409, 0.024, 0.049], [1.426, 0.033, 0.065], [1.444, 0.041, 0.077], [1.46, 0.048, 0.081], [1.472, 0.053, 0.077]];
  let g = rows.map(([y, i, o]) => [0, 0.2, 0.45, 0.75, 1].map(t => mix(i, o, t)).map(x => add(over(['front', 'coat', 'yoke'], 0.01 + s * x, y).p, [0, 0, 0.006])));
  // stiff cloth bridges the steps between the garments below it
  for (let n = 0; n < 3; n++) g = g.map((r, i) => r.map((p, j) => { const near = [g[i - 1]?.[j], g[i + 1]?.[j], r[j - 1], r[j + 1]].filter(Boolean); return [p[0], p[1], Math.max(p[2], near.reduce((t, q) => t + q[2], 0) / near.length)]; }));
  b.trim('chest', 'cloth', sheet(g.map(r => r.map(([x, y, z], j) => [x, y, z + [0.0055, 0.01, 0.0095, 0.006, 0.002][j]])), 0.009, 0x4d4b3d, s < 0));
}
// ends of the neckerchief
b.trim('chest', 'cloth', [ribbon([[0.013, 1.462, 0.099], [0.022, 1.443, 0.109], [0.034, 1.42, 0.1185], [0.043, 1.395, 0.127], [0.05, 1.37, 0.1325], [0.057, 1.345, 0.1355]], [0.007, 0.0125, 0.0175, 0.02, 0.0145, 0.001], 0.007, shade(CORAL, 0.95)), ribbon([[0.012, 1.462, 0.1], [0.002, 1.443, 0.107], [-0.007, 1.422, 0.114], [-0.013, 1.402, 0.1195], [-0.023, 1.379, 0.125]], [0.007, 0.012, 0.016, 0.0145, 0.001], 0.006, shade(CORAL, 0.85))].flat());
// toggles of horn with rope loops, set in pairs that do not quite line up
for (const [y, bone, x, tilt, horn] of [[1.318, 'chest', 0.05, 0.12, 0x8a7757], [1.232, 'spine', 0.06, -0.3, 0x5b4632], [1.128, 'spine', 0.058, 0.22, 0x8a7757], [0.985, 'pelvis', 0.064, 1.1, 0x74624a]]) {
  const L = y > 1.05 ? ['coat', 'front'] : ['skirt', 'apron'], jog = (y * 37 % 1 - 0.5) * 0.012, undone = tilt > 1, model = [];
  const at = (dx, dy, off) => { const { p, n } = over(L, x + dx, y + jog + dy); return add(p, mul(n, off)); };
  const c = over(L, x + 0.004, y + jog);
  const side = unit(cross([0, 1, 0], c.n)), q = k => add(add(c.p, mul(c.n, 0.0085)), add(mul(side, k), [0, -k * Math.sin(tilt), 0])).map((v, i) => i === 0 ? c.p[0] + (v - c.p[0]) * Math.cos(tilt) : v);
  model.push(tube([q(-0.019), q(-0.013), q(0), q(0.013), q(0.019)], [0.0025, 0.0052, 0.0064, 0.0052, 0.0025], horn, 7));
  if (undone) model.push(tube([at(0.045, 0.004, 0.002), at(0.034, -0.004, 0.004), at(0.027, -0.022, 0.0045), at(0.033, -0.03, 0.0045), at(0.04, -0.02, 0.004), at(0.045, -0.003, 0.002)], [0.003], ROPE, 5));
  else model.push(tube([at(0.045, 0.004, 0.002), at(0.024, 0.008, 0.003), at(0.006, 0.0075, 0.0145), at(0.001, 0, 0.0155), at(0.006, -0.0075, 0.0145), at(0.024, -0.007, 0.003), at(0.045, -0.003, 0.002)], [0.003], ROPE, 5));
  model.push(tube([at(-0.052, 0.003, 0.002), at(-0.03, 0.004, 0.003), at(-0.004, 0.001, 0.006), at(-0.03, -0.004, 0.003), at(-0.052, -0.004, 0.002)], [0.0028], ROPE, 5));
  for (const dx of [0.047, -0.054]) { const h = over(L, x + dx, y + jog); model.push(box(0.018, 0.021, 0.005, BELT, add(h.p, mul(h.n, 0.0015)), face(h.n))); }
  b.trim(bone, 'leather', model);
}
{ // belt buckle and loose tongue
  const z = over('belt', -0.006, 1.0675).p[2], f = (x, y) => [x, y, z + 0.005];
  b.trim('pelvis', 'brass', [tube([f(-0.032, 1.092), f(0.018, 1.092), f(0.024, 1.086), f(0.024, 1.049), f(0.018, 1.043), f(-0.032, 1.043), f(-0.036, 1.05), f(-0.036, 1.085), f(-0.032, 1.092)], [0.0038], BRASS, 6), tube([f(-0.034, 1.068), [-0.005, 1.068, z + 0.0085], f(0.024, 1.069)], [0.0028], OLD, 5)]);
  const t = [[0.03, 1.066], [0.055, 1.062], [0.078, 1.045], [0.088, 1.01], [0.09, 0.965]].map(([x, y]) => over(['belt', 'apron', 'skirt'], x, y));
  b.trim('pelvis', 'leather', t.slice(1).map((h, i) => { const a = add(t[i].p, mul(t[i].n, 0.004)), c = add(h.p, mul(h.n, 0.005)), d = sub(c, a); return box(0.024, Math.hypot(...d) + 0.005, 0.004, shade(BELT, 1.1), mul(add(a, c), 0.5), face(unit(add(t[i].n, h.n)), Math.atan2(-d[0], d[1])), { bevel: 0.001 }); }));
}
{ // pouch
  const c = b.hit('skirt', [-0.24, 0.985, 0.36], [0.55, 0, -0.84]), up = [0, 1, 0], r = unit(cross(up, c.n)), u = cross(c.n, r), at = (x, y, z) => add(c.p, add(add(mul(r, x), mul(u, y)), mul(c.n, z))), rot = (tip = 0) => { const f = face(c.n); return [f[0] + tip, f[1], 0]; };
  b.trim('pelvis', 'leather', [box(0.09, 0.082, 0.036, 0x4a3626, at(0, -0.004, 0.018), rot(), { bevel: 0.008, taper: 0.94 }), box(0.096, 0.05, 0.007, 0x3d2b1e, at(0, 0.018, 0.0395), rot(0.05), { bevel: 0.003 }), box(0.096, 0.007, 0.04, 0x3d2b1e, at(0, 0.0415, 0.019), rot(), { bevel: 0.003 }), box(0.017, 0.044, 0.004, BELT, at(0, 0.0, 0.0445), rot(0.05), { bevel: 0.001 }), box(0.016, 0.08, 0.006, BELT, at(-0.028, 0.066, 0.006), rot(), { bevel: 0.002 }), box(0.016, 0.08, 0.006, BELT, at(0.028, 0.066, 0.006), rot(), { bevel: 0.002 })]);
  b.trim('pelvis', 'brass', [{ op: 'ball', r: 0.0062, color: BRASS, rings: 5, seg: 8, jitter: 0, vary: 0, smooth: true, at: at(0, -0.014, 0.047) }]);
}
{ // knife: turned wooden grip above the sheath
  const a = [0.166, 1.055, -0.055], d = unit(sub(a, [0.206, 0.87, -0.075])), p = k => add(a, mul(d, k));
  b.trim('pelvis', 'leather', [tube([p(0.018), p(0.03), p(0.055), p(0.08), p(0.1), p(0.108)], [0.011, 0.0125, 0.0115, 0.0125, 0.014, 0.009], WOOD, 8)]);
  b.trim('pelvis', 'brass', [tube([p(0.012), p(0.022)], [0.0165], OLD, 8), tube([p(-0.18), p(-0.196)], [0.0135, 0.007], OLD, 8)]);
}
{ // coil of tarred rope on the right hip
  const c = [-0.208, 0.955, 0.012], loops = [];
  for (let k = 0; k < 4; k++) {
    const R = 0.058 + rnd(k) * 0.007, T = 0.094 + rnd(k, 3) * 0.01;
    loops.push(tube(Array.from({ length: 19 }, (_, i) => { const a = i / 18 * 2 * PI; return [c[0] - (k - 1.5) * 0.0105 + Math.cos(a) * 0.006 - 0.008 * Math.sin(a), c[1] + Math.cos(a) * T, c[2] + Math.sin(a) * R + (rnd(k, 2) - 0.5) * 0.012]; }), [0.0075], k % 2 ? ROPE : shade(ROPE, 0.86), 6));
  }
  loops.push(tube(Array.from({ length: 27 }, (_, i) => { const a = i / 26 * 2 * PI * 4; return [c[0] + Math.cos(a) * 0.026, c[1] + 0.066 + i * 0.0011, c[2] + Math.sin(a) * 0.022]; }), [0.0065], shade(ROPE, 0.92), 6));
  loops.push(tube([[-0.165, 1.085, 0.012], [-0.19, 1.075, 0.012], [-0.222, 1.04, 0.012], [-0.21, 1.02, 0.012], [-0.18, 1.045, 0.012]], [0.0085], BELT, 6));
  b.trim('pelvis', 'cloth', loops);
}
b.trim('pelvis', 'leather', [-0.07, 0.07].map(x => lathe([[0.04, -0.009], [0.0415, -0.007], [0.0415, 0.007], [0.04, 0.009]], 18, BELT, [x, 0.998, -0.142], [0, 0, PI / 2])));   // bedroll straps

{ // storm lantern on the left hip
  const o = [0.158, 0.875, 0.158], T = (p, seg, c, x = {}) => lathe(p, seg, c, o, [0, 0.3, 0], x), guard = [[-0.02, 0.024], [-0.004, 0.031], [0.012, 0.0325], [0.024, 0.03], [0.038, 0.026]];
  b.trim('pelvis', 'brass', [
    T([[0, -0.056], [0.034, -0.056], [0.037, -0.052], [0.037, -0.034], [0.031, -0.028], [0.02, -0.025], [0.02, -0.02], [0.027, -0.018]], 16, OLD),
    T([[0.027, 0.036], [0.028, 0.04], [0.024, 0.046], [0.018, 0.05], [0.018, 0.058], [0.026, 0.061], [0.024, 0.066], [0.008, 0.074], [0, 0.074]], 16, BRASS),
    ...[-1, 1].map(s => tube([[0.034 * s, -0.045, 0], [0.039 * s, -0.02, 0], [0.039 * s, 0.03, 0], [0.026 * s, 0.054, 0]].map(p => add(o, p)), [0.0032], BRASS, 6)),
    ...[0.6, 2.2, 3.8, 5.3].map(a => tube(guard.map(([y, r]) => add(o, [Math.sin(a) * r, y, Math.cos(a) * r])), [0.0013], OLD, 4)),
    tube([[-0.034, 0.03, 0], [-0.034, 0.07, 0], [-0.02, 0.094, 0], [0, 0.101, 0], [0.02, 0.094, 0], [0.034, 0.07, 0], [0.034, 0.03, 0]].map(p => add(o, p)), [0.0019], IRON, 5)]);
  b.trim('pelvis', 'paper', [T([[0.024, -0.02], [0.0285, -0.011]], 16, 0x9a6a38, { glow: 0.5 }), T([[0.0285, -0.011], [0.0305, -0.002], [0.031, 0.008]], 16, 0xd8a868, { glow: 1.7 }), T([[0.031, 0.008], [0.03, 0.018]], 16, 0xa87c4c, { glow: 0.8 }), T([[0.03, 0.018], [0.0275, 0.028], [0.0245, 0.037]], 16, 0x64553f, { glow: 0.3 })]);
  b.trim('pelvis', 'leather', [tube([[0.12, 1.085, 0.108], [0.13, 1.07, 0.125], [0.15, 1.02, 0.152], [0.158, 0.976, 0.158], [0.153, 0.984, 0.15], [0.143, 1.03, 0.139]], [0.0065], BELT, 6)]);
}

{ // a row of waxed stitches just inside the edge of the yoke, found by feeling down the cloth until it ends
  const hem = (x, side) => { let last; for (let y = 1.43; y > 1.25; y -= 0.0015) { try { const { p, n } = b.hit('yoke', [x, y, 0.4 * side], [0, 0, -side]); if (n[1] < -0.45) break; last = y; } catch { break; } } const { p, n } = b.hit('yoke', [x, last + 0.006, 0.4 * side], [0, 0, -side]); return add(p, mul(n, 0.0003)); };
  for (const [side, x0, x1, n] of [[1, 0.082, 0.148, 8], [-1, 0.004, 0.148, 16]]) for (const s of [1, -1]) {
    const path = Array.from({ length: n * 3 }, (_, i) => hem(s * mix(x0, x1, i / (n * 3 - 1)), side));
    b.trim('chest', 'cloth', path.flatMap((p, i) => i % 3 ? [] : [tube([p, path[i + 1], path[i + 2]], [0.0007, 0.0012, 0.0007], 0x7a7458, 4)]));
  }
}
features(b);
fs.writeFileSync(process.argv[2] ?? new URL('../../content/bodies/keeper.json', import.meta.url), b.json());
console.log(b.blobs.length, 'blobs,', b.trims.length, 'trims');
