// The head of the keeper. Everything is measured from the point between the eyes, in metres.
// A few large planes make the skull and face; lids, lips, brows and sideburns are thin sheets fitted onto that skin.
import { add, mul, mix, shade, blend, linear, skinned } from './lib.mjs';
export const H = [0, 1.671, 0.014];
export const h = (x, y, z) => [x, H[1] + y, H[2] + z];
const M = { mirror: true };
export const SKIN = 0x957060, RED = 0x92675a, LIP = 0x74493f, STUBBLE = 0x655950, HAIR = 0x6b645c, BROW = 0x554c45, HAT = 0x4c4532, HAT2 = 0x595039;
const EYE = [0.0318, 0, 0.0628], R = 0.0165;   // centre and radius of an eyeball

export function head(b) {
  b.layer('face', { bone: 'head', color: SKIN, material: 'skin', cell: 0.0035, melt: 0.013 });
  const F = (p, q, ra, rb, o) => b.put('face', h(...p), h(...q), ra, rb, o), C = (p, q, ra, rb, o) => b.carve('face', h(...p), h(...q), ra, rb, o);
  const plane = (p, n, o) => b.cut('face', h(...p), n, o);
  // ---- masses
  F([0, 0.0235, -0.004], [0, 0.0175, -0.016], 0.0755, 0.0745, { flat: 1.2 });     // cranium
  F([0, 0.045, 0.022], [0, 0.008, 0.02], 0.063, 0.064);                          // forehead
  F([0, -0.012, 0.0085], [0, -0.068, 0.025], 0.068, 0.0495);                    // cheeks down to the mouth
  F([0, -0.068, 0.03], [0, -0.09, 0.054], 0.046, 0.027);                       // down to the chin
  F([-0.007, -0.066, 0.0515], [0.007, -0.066, 0.0515], 0.0325, 0.0325);          // teeth behind the lips
  F([0.0085, -0.0935, 0.0745], [0.0, -0.0935, 0.0745], 0.015, 0.015, M);         // chin
  F([0.0125, -0.095, 0.0695], [0.0475, -0.071, 0.006], 0.0125, 0.012, M);        // jaw
  F([0.0475, -0.071, 0.006], [0.0585, -0.02, 0.0], 0.012, 0.0125, M);              // jaw hinge
  F([0.046, -0.057, 0.012], [0.0495, -0.032, 0.014], 0.0145, 0.015, M);          // chewing muscle
  F([0.028, -0.026, 0.0545], [0.0515, -0.0165, 0.034], 0.018, 0.0175, M);        // cheekbone
  F([0.0515, -0.0165, 0.034], [0.064, -0.01, -0.004], 0.0175, 0.009, M);
  F([0.0, 0.0165, 0.0785], [0.024, 0.0195, 0.0735], 0.0125, 0.0115, M);           // brow ridge
  F([0.024, 0.0195, 0.0735], [0.0505, 0.0115, 0.0535], 0.0115, 0.0095, M);
  // ---- planes
  plane([0, 0, -0.034], [0, 0, -1]);                                              // the back is under the hair
  plane([0, 0.062, 0], [0, 1, 0.25]);                                             // and the top under the hat
  plane([0.0685, 0, 0.0], [1, -0.06, 0.02], M);                                   // side of the head
  C([0.137, 0.036, 0.075], [0.137, 0.02, 0.075], 0.077, 0.077, M);                // temple
  C([0.146, -0.06, 0.122], [0.146, -0.078, 0.114], 0.1105, 0.11, M);             // lean cheek
  // ---- eye sockets
  C([0.0335, -0.001, 0.0935], [0.036, -0.001, 0.0925], 0.0205, 0.02, M);
  C([0.0185, 0.0, 0.094], [0.0185, -0.006, 0.095], 0.0125, 0.012, M);
  // ---- nose: long and straight, a hair off centre where it was once broken
  F([0, 0.011, 0.082], [0.0006, -0.011, 0.0905], 0.0056, 0.0056);
  F([0.0006, -0.011, 0.0905], [0, -0.034, 0.1025], 0.0056, 0.0062);
  F([0, -0.0355, 0.0995], [0, -0.043, 0.0885], 0.0052, 0.0056);                   // septum
  F([0.008, -0.0375, 0.0925], [0.0102, -0.038, 0.084], 0.0044, 0.0056, M);        // wings
  F([0.0015, -0.014, 0.0805], [0.0045, -0.034, 0.081], 0.008, 0.0095, M);         // side planes down to the cheek
  C([-0.008, -0.084, 0.101], [0.008, -0.084, 0.101], 0.0085, 0.0085);             // under the lower lip
  // the fold from the wing of the nose past the mouth, a shallow groove that follows the skin
  const fold = [[0.0185, -0.036], [0.0245, -0.0475], [0.0292, -0.06], [0.0305, -0.073]].map(([x, y]) => { const { p, n } = b.hit('face', h(x, y, 0.2), [0, 0, -1]); return add(p, mul(n, 0.0028)); });
  for (let i = 0; i < 3; i++) b.carve('face', fold[i], fold[i + 1], [0.002, 0.003, 0.0026, 0.0014][i], [0.002, 0.003, 0.0026, 0.0014][i + 1], M);

  // ---- colour: weather on the high places, a day-old beard as one soft shadow
  const P = (color, p, q, ra, rb, o) => b.paint('face', color, h(...p), h(...q), ra, rb, o);
  for (const [g, t] of [[0.011, 0.2], [0.0065, 0.45], [0.002, 0.72], [-0.0025, 0.95]]) {
    const c = blend(SKIN, STUBBLE, t);
    P(c, [0, -0.097, 0.066], [0.046, -0.08, 0.02], 0.031 + g, 0.025 + g, M);
    P(c, [0.046, -0.08, 0.02], [0.068, -0.035, 0.004], 0.025 + g, 0.011 + g, M);
    P(blend(SKIN, STUBBLE, t * 0.8), [0.004, -0.056, 0.09], [0.029, -0.074, 0.074], 0.007 + g, 0.0135 + g, M);
  }
  P(blend(SKIN, RED, 0.7), [0.045, -0.026, 0.07], [0.056, -0.018, 0.05], 0.007, 0.005, M);
  P(blend(SKIN, RED, 0.8), [0, -0.022, 0.104], [0, -0.036, 0.112], 0.004, 0.0065);

  // ---- neck, its own skin so the jaw keeps a clean edge
  b.layer('neck', { bone: 'neck', color: 0x8c685a, material: 'skin', cell: 0.0065, melt: 0.014 });
  b.put('neck', [0, 1.612, -0.004], [0, 1.47, -0.02], 0.0525, 0.057);
  b.put('neck', [0.05, 1.61, -0.006], [0.016, 1.49, 0.03], 0.0105, 0.011, M);
  b.put('neck', [0, 1.57, 0.038], [0, 1.545, 0.036], 0.012, 0.011);
  b.paint('neck', 0x5c4238, [0.03, 1.62, -0.07], [0.03, 1.5, -0.08], 0.05, 0.05, M);   // shade under the flap

  // ---- ears and hair
  b.layer('ears', { bone: 'head', color: 0x8d6556, material: 'skin', cell: 0.003, melt: 0.005, ...M });
  const ear = (u, v, out = 0) => h(0.0675 + u * 0.4 + out, -0.012 + v, -0.004 - u);   // u goes back along the ear, v up
  b.chain('ears', [ear(-0.004, -0.004), ear(-0.003, 0.014), ear(0.006, 0.0255), ear(0.018, 0.026), ear(0.0265, 0.015), ear(0.027, 0), ear(0.021, -0.015), ear(0.011, -0.025), ear(0.001, -0.03), ear(-0.002, -0.018)], [0.003, 0.0032, 0.0036, 0.0038, 0.0038, 0.0034, 0.0032, 0.0046, 0.005, 0.003]);
  b.chain('ears', [ear(0.004, 0.018, -0.003), ear(0.016, 0.012, -0.002), ear(0.019, -0.002, -0.002), ear(0.012, -0.015, -0.002), ear(0.002, -0.022, -0.003)], [0.004, 0.005, 0.005, 0.0045, 0.004]);
  b.chain('ears', [ear(0.002, 0.006, -0.006), ear(0.012, 0.0, -0.005), ear(0.004, -0.01, -0.006)], 0.006);
  b.carve('ears', ear(0.0065, 0.003, 0.008), ear(0.0065, -0.009, 0.008), 0.0058, 0.0062);
  b.carve('ears', ear(0.0075, 0.019, 0.0055), ear(0.0195, 0.011, 0.0055), 0.0022, 0.0022);

  b.layer('hair', { bone: 'head', color: HAIR, material: 'hair', cell: 0.007, melt: 0.008 });
  b.put('hair', h(0, 0.0225, -0.008), h(0, 0.013, -0.02), 0.0785, 0.0765, { flat: 1.2 }); b.ball('hair', h(0, 0.02, -0.09), 0.01);
  b.put('hair', h(0, -0.02, -0.036), h(0, -0.062, -0.03), 0.0605, 0.05, { color: 0x7a736a });
  b.cut('hair', h(0, 0, 0.03), [0, -0.12, 1]);
}

/** The fine parts of the face. Call it last: they take their shade from everything around them. */
export function features(b) {
  const bump = (x, w) => Math.exp(-((x / w) ** 2)), smooth = t => { t = Math.max(0, Math.min(1, t)); return t * t * (3 - 2 * t); };
  const front = (x, y) => b.hit('face', h(x, y, 0.2), [0, 0, -1]), soft = (a, c, k) => { const d = Math.max(k - Math.abs(a - c), 0) / k; return Math.max(a, c) + d * d * k * 0.25; };
  const tint = (c, to, k) => { const q = linear(to); return c.map((v, i) => mix(v, q[i], k)); };
  const both = (bone, material, grid, flip = false) => { b.trim(bone, material, skinned(grid, flip)); b.trim(bone, material, skinned(grid.map(r => r.map(v => ({ ...v, p: [-v.p[0], v.p[1], v.p[2]] }))), !flip)); };

  // ---- eyelids: one ring of skin around the opening, from the eyeball out into the socket
  const N = 40, [ex, ey, ez] = EYE, ball = r => ez + Math.sqrt(Math.max(R * R - r * r, 0)), bulge = r => ez + R + 0.0017 - r * r / (2 * R) - 40000 * r ** 4;
  const opening = a => {                                                         // 0 is the outer corner, a quarter turn is up
    const c = Math.cos(a), s = Math.sin(a), up = s >= 0, x = 0.0148 * Math.sign(c) * Math.abs(c) ** 0.92;
    const u = x / 0.0148, corner = mix(-0.0014, -0.0006, (u + 1) / 2), rise = up ? 0.004 * (1 - Math.min(Math.abs(u + 0.1), 1) ** 2.3) : -0.0049 * (1 - Math.min(Math.abs(u - 0.12), 1) ** 2.1);
    return [x, Math.abs(c) > 0.9999 ? corner : corner + rise];
  };
  const rows = [-1, 0, 0.09, 0.2, 0.34, 0.48, 0.64, 0.82, 1];
  const lids = rows.map(t => Array.from({ length: N + 1 }, (_, i) => {
    const a = i / N * Math.PI * 2, [ox, oy] = opening(a), up = Math.max(Math.sin(a), 0), low = Math.max(-Math.sin(a), 0), k = Math.max(t, 0);
    const far = [Math.cos(a) * 0.0225, Math.sin(a) * (up ? 0.0145 : 0.0155) - 0.001], x = mix(ox, far[0], k), y = mix(oy, far[1], k), r = Math.hypot(x, y);
    if (t < 0) return { p: h(ex + x, ey + y, ball(r) - 0.0008), c: linear(up > 0 ? 0x1e1310 : 0x6d463d) };
    const { p, n } = front(ex + x, ey + y), z0 = p[2] - H[2], hood = up * (0.0013 * bump(t - 0.62, 0.2) - 0.0009 * bump(t - 0.36, 0.09)), bag = low * (0.0011 * bump(t - 0.4, 0.17) - 0.0009 * bump(t - 0.7, 0.1));
    const z = t === 1 ? z0 - 0.0012 : t < 0.05 ? Math.max(bulge(r), ball(r) + 0.0008) : soft(bulge(r) + hood + bag, z0, 0.0035);
    let c = b.tone('face', p, n);
    c = tint(c, 0x6e4a3e, up * 0.5 * bump(t - 0.36, 0.1) + low * 0.42 * bump(t - 0.68, 0.13) + 0.12 * (1 - k));
    if (t < 0.15) c = tint(c, 0x21140f, t < 0.05 ? (up ? 0.95 : 0.35) : up ? 0.62 * Math.min(1, up * 3) : 0.12);
    return { p: h(ex + x, ey + y, z), c };
  }));
  both('head', 'skin', lids, true);

  // ---- eyeballs: rings around the line of sight, shaded by the upper lid
  const rings = [0, 0.0014, 0.0029, 0.0036, 0.0052, 0.0064, 0.0073, 0.0095, 0.0125, 0.0158], S = 28;
  for (const s of [1, -1]) {
    const grid = rings.map(r => Array.from({ length: S + 1 }, (_, j) => {
      const a = j / S * Math.PI * 2, x = Math.cos(a) * r, y = Math.sin(a) * r - 0.0003;
      const c = r < 0.0033 ? 0x0a0b0d : r < 0.0044 ? 0x4a5452 : r < 0.0058 ? 0x5f6863 : r < 0.0069 ? 0x22282a : 0x9f9387;
      let l = linear(c).map(v => v * (r > 0.0033 && r < 0.0058 ? 1 - 0.35 * Math.sin(a) : 1));
      if (r > 0.0069) l = tint(l, 0x8a6a5e, smooth((Math.abs(x) - 0.009) / 0.006) * 0.7);
      return { p: h(s * ex + x, ey + y, ez + Math.sqrt(R * R - r * r)), c: l.map(v => v * mix(1, 0.34, smooth((y - 0.0002) / 0.0046))) };
    }));
    // rings share no colour across their edges, so pupil and iris stay crisp
    b.trim('eyes', 'eye', grid.slice(1).flatMap((row, i) => skinned([grid[i].map((v, j) => ({ ...v, c: row[j].c })), row], true)));
  }
  b.trim('eyes', 'eye', [1, -1].map(s => ({ op: 'ball', r: 0.0011, color: 0xe8e6dc, rings: 4, seg: 8, jitter: 0, vary: 0, glow: 0.45, at: h(s * ex + 0.0024, ey + 0.0014, ez + R - 0.0003), size: [1, 1.1, 0.4] })));

  // ---- mouth: closed, level, a little dry. Each row: side, place across the lip, lift, dye
  const W = 0.0248, full = (u, k) => Math.max(1 - Math.abs(u / 0.9) ** k, 0), seam = u => -0.0678 + 0.0009 * u * u - 0.0004 * u, upper = u => 0.0042 * full(u, 1.7) - 0.0006 * bump(u, 0.13), lower = u => 0.006 * full(u, 2.2);
  const lip = [[1, 2, -0.0008, 0], [1, 1.6, 0.0001, 0], [1, 1.25, 0.0005, 0.1], [1, 0.95, 0.0009, 0.42], [1, 0.65, 0.0012, 0.8], [1, 0.32, 0.0011, 1], [1, 0.1, 0.0005, 1.25], [1, 0, -0.0005, 1.95], [-1, 0.1, 0.0005, 1.2], [-1, 0.35, 0.0014, 0.95], [-1, 0.65, 0.0016, 0.7], [-1, 0.95, 0.0011, 0.35], [-1, 1.25, 0.0005, 0.08], [-1, 1.55, 0.0001, 0], [-1, 1.9, -0.0008, 0]];
  b.trim('head', 'skin', skinned(lip.map(([side, k, lift, dye]) => Array.from({ length: 27 }, (_, i) => {
    const u = i / 13 - 1, end = Math.max(1 - Math.abs(u) ** 4, 0), y = seam(u) + side * k * ((side > 0 ? upper(u) : lower(u)) + 0.0006), { p, n } = front(u * W, y);
    let c = b.tone('face', p, n);
    c = tint(c, LIP, Math.min(dye, 1) * 0.66 * smooth((0.97 - Math.abs(u)) / 0.35)); if (dye > 1) c = tint(c, 0x2e1915, (dye - 1) * 0.95 * smooth((1.05 - Math.abs(u)) / 0.35));
    return { p: add(p, mul(n, Math.abs(u) === 1 ? -0.0008 : lift > 0 ? mix(0.0002, lift, end) : lift)), c };
  })), true));
  // nostrils
  b.trim('head', 'skin', [1, -1].map(s => ({ op: 'ball', r: 0.0036, color: 0x3a221c, rings: 6, seg: 10, jitter: 0, vary: 0, smooth: true, at: h(s * 0.0056, -0.0413, 0.0925), rot: [0.25, s * 0.3, 0], size: [0.7, 0.5, 1.3] })));

  // ---- brows: thin wedges of hair that follow the ridge
  const arch = t => [mix(0.0115, 0.0515, t), 0.0165 + 0.0068 * Math.sin(Math.min(t * 1.25, 1.35) * 1.45) - 0.0055 * smooth((t - 0.55) / 0.45)], thick = t => 0.0031 * smooth(t * 5 + 0.25) * (1 - 0.72 * smooth((t - 0.45) / 0.55));
  both('head', 'skin', [1.25, 0.8, 0, -0.8, -1.25].map((v, i) => Array.from({ length: 17 }, (_, j) => {
    const t = j / 16, [x, y] = arch(t), end = j === 0 || j === 16, { p, n } = front(x, y + v * thick(t) * (1 + 0.08 * Math.sin(j * 2.7 + i)));
    return { p: add(p, mul(n, end || Math.abs(v) > 1 ? -0.0008 : (0.0017 - 0.0007 * Math.abs(v)) * (1 - 0.35 * t))), c: linear(shade(BROW, 1 + 0.2 * Math.sin(j * 5.3 + i * 2))) };
  })), true);

  // ---- throat: the engine drops skin that lies deep inside the collar, so the part seen over the roll neck is laid on again
  b.trim('neck', 'skin', skinned([1.578, 1.572, 1.556, 1.54, 1.524, 1.51].map((y, i) => Array.from({ length: 33 }, (_, j) => {
    const a = j / 32 * Math.PI * 2, d = [Math.sin(a), 0, Math.cos(a)], { p, n } = b.hit('neck', add([0, y, -0.012], mul(d, 0.2)), mul(d, -1));
    return { p: add(p, mul(n, i ? 0.0007 : -0.0008)), c: b.tone('neck', p, n).map(v => v * mix(1, 0.6, i / 5)) };
  })), true));

  // ---- sideburns: cropped hair running from the hat down past the ear
  both('head', 'hair', [0.042, 0.03, 0.014, -0.002, -0.016, -0.027].map((y, i, all) => Array.from({ length: 7 }, (_, j) => {
    const v = j / 6, w = [0.026, 0.024, 0.019, 0.0155, 0.0115, 0.0065][i], z = 0.004 + (1 - v) * w, { p, n } = b.hit('face', h(0.25, y + 0.002 * Math.sin(j * 2.3 + i), z), [-1, 0, 0]);
    return { p: add(p, mul(n, j === 0 || j === 6 || i === all.length - 1 ? -0.0008 : 0.0011)), c: linear(blend(HAIR, STUBBLE, i / 6)) };
  })), true);
}

/** Oilskin rain hat: a soft low crown, a plain drooping brim that is longer behind, and a flap over the neck. */
export function hat(b) {
  b.layer('hat', { bone: 'head', color: HAT, cell: 0.0065, melt: 0.026, rigid: true });
  b.put('hat', h(0, 0.034, -0.011), h(0.002, 0.05, -0.02), 0.0885, 0.081, { flat: 1.18 });
  b.ball('hat', h(0, 0.04, -0.105), 0.008); b.ball('hat', h(0, 0.04, 0.078), 0.008);        // keeps the deep skull inside the voxel grid
  b.cut('hat', h(0, 0.016, 0), [0, -1, 0.12]); b.cut('hat', h(0, 0.108, 0), [0.1, 1, -0.16]);
  b.carve('hat', h(0.17, 0.09, 0.0), h(0.15, 0.12, -0.05), 0.085, 0.08); b.carve('hat', h(-0.145, 0.13, 0.05), h(-0.14, 0.13, 0.06), 0.078, 0.078);
  const skin = (a, y, off) => { const d = [Math.sin(a), 0, Math.cos(a)], { p, n } = b.hit('hat', add(h(0, y, -0.015), d.map(v => v * 0.25)), d.map(v => -v)); return p.map((v, i) => v + n[i] * off); };
  for (const a of [0.55, 2.0, 3.3, 4.75]) { const p = [0.045, 0.07, 0.092].map(y => skin(a + y, y, 0.005)); for (let i = 0; i < 2; i++) b.carve('hat', p[i], p[i + 1], 0.0018, 0.0018); }
  // brim: one sheet of oilskin that droops with its own weight, short in front and long behind
  const N = 32, brim = (i, t, low = 0) => {
    const a = i / N * Math.PI * 2, c = Math.cos(a), back = Math.max(-c, 0) ** 1.3, front = Math.max(c, 0), side = Math.max(1 - back - front, 0);
    const r = 0.08 + t * (0.031 * front + 0.03 * side + 0.058 * back + 0.002 * Math.sin(2 * a + 0.6)), drop = 0.012 * front + 0.032 * side + 0.05 * back + 0.004 * Math.sin(2 * a + 1.1) + 0.0025 * Math.sin(3 * a);
    return h(0.001 + Math.sin(a) * r, 0.036 + 0.011 * c + 0.009 * (1 - t) ** 3 - drop * t ** 1.45 - low, -0.014 + c * r * 1.17);
  };
  const edge = [[0, 0.004], [0.5, 0.0045], [0.9, 0.0045], [1, 0.0035], [1.03, 0.001], [1.01, -0.001], [0.92, 0], [0.7, 0], [0.45, 0], [0.22, 0], [0, 0]], quads = [];
  for (let j = 0; j + 1 < edge.length; j++) for (let i = 0; i < N; i++) {
    const p = (q, k) => brim(i + k, ...edge[j + q]);
    quads.push({ op: 'quad', a: p(0, 0), b: p(0, 1), c: p(1, 1), d: p(1, 0), color: j < 2 ? shade(HAT, 0.6) : j < 6 ? HAT2 : HAT, vary: 0 });
  }
  b.trim('head', 'cloth', quads);
  // the flap over the neck is a real sheet: a solid blob here would swallow the neck behind it
  const PLEATS = [[2.3, 0.004], [2.8, 0.008], [3.4, 0.0065], [3.95, 0.005]], COLS = 30, down = [0.012, -0.015, -0.04, -0.065, -0.088, -0.104], thin = u => 0.0045 * Math.min(1, 6 * u, 6 * (1 - u));
  const cloth = (u, y, inside) => {
    const k = (0.01 - y) / 0.13, a0 = mix(1.72, 1.3, k), a = mix(a0, Math.PI * 2 - a0, u), r = mix(0.0875, 0.1, k) + PLEATS.reduce((t, [p, w]) => t + w * k * Math.exp(-(((a - p) / 0.17) ** 2)), 0) - inside * thin(u);
    return h(Math.sin(a) * r, y + 0.004 * Math.sin(a) * k + 0.006 * Math.cos(a) * k, mix(-0.016, -0.036, k) + Math.cos(a) * r * 1.13);
  };
  const profile = [...down.map(y => [y, 0, 1]), [-0.107, 0.5, 0.75], ...[...down].reverse().map(y => [y, 1, 0.55])];
  b.trim('head', 'cloth', skinned(profile.map(([y, inside, lit]) => Array.from({ length: COLS + 1 }, (_, i) => ({ p: cloth(i / COLS, y, inside), c: linear(shade(HAT, lit * (inside ? 1 : 0.8 + 0.2 * Math.min(1, (0.012 - y) / 0.05)))) }))), true));
}
