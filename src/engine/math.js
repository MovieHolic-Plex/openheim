// Vectors are [x,y,z] arrays; matrices are column-major Float32Array(16).
export const TAU = Math.PI * 2;
export const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
export const lerp = (a, b, t) => a + (b - a) * t;
export const smooth = (a, b, v) => { const t = clamp((v - a) / (b - a), 0, 1); return t * t * (3 - 2 * t); };
export const mix3 = (a, b, t) => [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)];
export const add = (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
export const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
export const scale = (a, s) => [a[0] * s, a[1] * s, a[2] * s];
export const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
export const norm = (a) => scale(a, 1 / (Math.hypot(a[0], a[1], a[2]) || 1));
export const dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
export const distXZ = (a, b) => Math.hypot(a[0] - b[0], a[2] - b[2]);
/** Signed shortest difference b - a between two angles. */
export const angleDiff = (a, b) => ((b - a + Math.PI) % TAU + TAU) % TAU - Math.PI;
export const turn = (a, b, t) => a + angleDiff(a, b) * clamp(t, 0, 1);
/** Yaw 0 faces +Z. */
export const forward = (yaw) => [Math.sin(yaw), 0, Math.cos(yaw)];
/** Rotate a local offset by yaw. */
export const rotY = (p, yaw) => {
  const c = Math.cos(yaw), s = Math.sin(yaw);
  return [p[0] * c + p[2] * s, p[1], p[2] * c - p[0] * s];
};

export const mat = {
  identity: () => new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]),
  mul(a, b) {
    const o = new Float32Array(16);
    for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) {
      o[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3];
    }
    return o;
  },
  /** Translate * RotY * RotX * RotZ * Scale. `s` is a number or [x,y,z]. */
  trs(t, r = [0, 0, 0], s = 1) {
    const [sx, sy, sz] = typeof s === 'number' ? [s, s, s] : s;
    const cx = Math.cos(r[0]), nx = Math.sin(r[0]), cy = Math.cos(r[1]), ny = Math.sin(r[1]), cz = Math.cos(r[2]), nz = Math.sin(r[2]);
    return new Float32Array([
      (cy * cz + ny * nx * nz) * sx, cx * nz * sx, (cy * nx * nz - ny * cz) * sx, 0,
      (ny * nx * cz - cy * nz) * sy, cx * cz * sy, (ny * nz + cy * nx * cz) * sy, 0,
      ny * cx * sz, -nx * sz, cy * cx * sz, 0,
      t[0], t[1], t[2], 1]);
  },
  perspective(fov, aspect, near, far) {
    const f = 1 / Math.tan(fov / 2), n = 1 / (near - far);
    return new Float32Array([f / aspect, 0, 0, 0, 0, f, 0, 0, 0, 0, (far + near) * n, -1, 0, 0, 2 * far * near * n, 0]);
  },
  ortho(h, near, far) {
    return new Float32Array([1 / h, 0, 0, 0, 0, 1 / h, 0, 0, 0, 0, -2 / (far - near), 0, 0, 0, -(far + near) / (far - near), 1]);
  },
  lookAt(eye, target, up = [0, 1, 0]) {
    const z = norm(sub(eye, target)), x = norm(cross(up, z)), y = cross(z, x);
    return new Float32Array([x[0], y[0], z[0], 0, x[1], y[1], z[1], 0, x[2], y[2], z[2], 0, -dot(x, eye), -dot(y, eye), -dot(z, eye), 1]);
  },
  point: (m, p) => [
    m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
    m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
    m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14]],
};

/** Seeded PRNG (mulberry32). */
export function rng(seed) {
  let a = seed | 0;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export function hash2(x, y, seed = 0) {
  let h = Math.imul(x, 374761393) ^ Math.imul(y, 668265263) ^ Math.imul(seed + 1, 1442695041);
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  h = Math.imul(h ^ (h >>> 15), 2246822519);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

/** Smooth value noise in [-1, 1]. */
export function noise(x, y, seed = 0) {
  const ix = Math.floor(x), iy = Math.floor(y), fx = x - ix, fy = y - iy;
  const u = fx * fx * fx * (fx * (fx * 6 - 15) + 10), v = fy * fy * fy * (fy * (fy * 6 - 15) + 10);
  return lerp(
    lerp(hash2(ix, iy, seed), hash2(ix + 1, iy, seed), u),
    lerp(hash2(ix, iy + 1, seed), hash2(ix + 1, iy + 1, seed), u), v) * 2 - 1;
}

export function fbm(x, y, octaves, seed = 0) {
  let sum = 0, amp = 0.5;
  for (let i = 0; i < octaves; i++) {
    sum += noise(x, y, seed + i * 17) * amp;
    x = x * 2.03 + 11.7; y = y * 2.03 - 5.3; amp *= 0.5;
  }
  return sum;
}
