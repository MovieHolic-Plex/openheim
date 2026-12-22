//! Deterministic noise and small helpers. Bit-compatible with the JS prototype, so seeds give the same islands.
use std::f64::consts::TAU;

pub fn clamp01(v: f64) -> f64 { v.clamp(0.0, 1.0) }
pub fn lerp(a: f64, b: f64, t: f64) -> f64 { a + (b - a) * t }
pub fn smooth(a: f64, b: f64, v: f64) -> f64 {
    let t = clamp01((v - a) / (b - a));
    t * t * (3.0 - 2.0 * t)
}
/// Signed shortest difference `b - a` between two angles.
pub fn angle_diff(a: f32, b: f32) -> f32 {
    let (t, p) = (TAU as f32, std::f32::consts::PI);
    (b - a + p).rem_euclid(t) - p
}

pub fn hash2(x: i32, y: i32, seed: i32) -> f64 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263) ^ (seed.wrapping_add(1) as u32).wrapping_mul(1_442_695_041);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h = (h ^ (h >> 15)).wrapping_mul(2_246_822_519);
    f64::from(h ^ (h >> 16)) / 4_294_967_296.0
}

/// Smooth value noise in [-1, 1].
pub fn noise(x: f64, y: f64, seed: i32) -> f64 {
    let (fx0, fy0) = (x.floor(), y.floor());
    let (ix, iy, fx, fy) = (fx0 as i32, fy0 as i32, x - fx0, y - fy0);
    let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (u, v) = (fade(fx), fade(fy));
    lerp(
        lerp(hash2(ix, iy, seed), hash2(ix + 1, iy, seed), u),
        lerp(hash2(ix, iy + 1, seed), hash2(ix + 1, iy + 1, seed), u),
        v,
    ) * 2.0 - 1.0
}

pub fn fbm(mut x: f64, mut y: f64, octaves: i32, seed: i32) -> f64 {
    let (mut sum, mut amp) = (0.0, 0.5);
    for i in 0..octaves {
        sum += noise(x, y, seed + i * 17) * amp;
        x = x * 2.03 + 11.7;
        y = y * 2.03 - 5.3;
        amp *= 0.5;
    }
    sum
}

/// mulberry32
pub struct Rng(u32);
impl Rng {
    pub fn new(seed: i32) -> Self { Self(seed as u32) }
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let a = self.0;
        let mut t = (a ^ (a >> 15)).wrapping_mul(1 | a);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.next() as f32 }
}
