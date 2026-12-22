//! Seeded islands: heights, biomes, prop placement and chunk geometry. Safe to call from worker threads.
use crate::{content::Content, math::*, shape::{Opts, Shape, Vertex, hex}};
use glam::{Mat4, Vec3};
use std::{collections::HashMap, sync::{Arc, RwLock}};

pub const CHUNK: f64 = 64.0;
pub const CELL: f64 = 2.0;
pub const N: usize = 33;
pub const GRASS: f64 = 32.0;
pub type ChunkId = (i32, i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Biome { Shore, Meadow, Amberwood, Highland }
impl Biome {
    pub fn key(self) -> &'static str { match self { Self::Shore => "shore", Self::Meadow => "meadow", Self::Amberwood => "amberwood", Self::Highland => "highland" } }
}

/// Stable identity of a generated prop: its chunk and index in that chunk.
pub type PropId = (i32, i32, u32);

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Prop { pub id: PropId, pub kind: String, pub pos: Vec3, pub yaw: f32, pub scale: f32 }

type Heights = [f32; N * N];

pub struct Terrain {
    seed: i32,
    pub ring: [f64; 3],
    content: Arc<Content>,
    heights: RwLock<HashMap<ChunkId, Arc<Heights>>>,
    props: RwLock<HashMap<ChunkId, Arc<Vec<Prop>>>>,
}

pub fn chunk_of(x: f64, z: f64) -> ChunkId { ((x / CHUNK).floor() as i32, (z / CHUNK).floor() as i32) }

impl Terrain {
    pub fn new(seed: i32, content: Arc<Content>) -> Self {
        let mut t = Self { seed, ring: [f64::INFINITY; 3], content, heights: RwLock::default(), props: RwLock::default() };
        t.ring = t.find_ring();
        t
    }

    fn continent(&self, x: f64, z: f64) -> f64 { fbm(x / 380.0, z / 380.0, 3, self.seed) * 1.5 + 0.6 * (-(x.hypot(z) / 250.0).powi(2)).exp() - 0.02 }

    pub fn highland(&self, x: f64, z: f64) -> f64 {
        smooth(0.0, 0.26, fbm(x / 250.0 + 9.0, z / 250.0 - 4.0, 2, self.seed + 50)) * smooth(0.12, 0.4, self.continent(x, z)) * smooth(70.0, 150.0, x.hypot(z))
    }

    /// Exact procedural height. Gameplay uses `ground_at`, which matches the rendered mesh.
    pub fn height(&self, x: f64, z: f64) -> f64 {
        let (s, land, d) = (self.seed, self.continent(x, z), x.hypot(z));
        let mut h = land * 22.0 + fbm(x / 70.0, z / 70.0, 3, s + 90) * 6.0 * smooth(-0.1, 0.3, land);
        let m = self.highland(x, z);
        if m > 0.0 {
            h += m * (10.0 + 26.0 * noise(x / 110.0, z / 110.0, s + 130).abs());
            let k = h / 5.0;
            let step = (k.floor() + smooth(0.6, 1.0, k - k.floor())) * 5.0; // basalt terraces
            h = lerp(h, step + noise(x / 9.0, z / 9.0, s) * 0.3, m);
        }
        h = lerp(3.0 + noise(x / 20.0, z / 20.0, s) * 0.5, h, smooth(12.0, 50.0, d));
        if self.ring[0].is_finite() { h = lerp(self.ring[1], h, smooth(15.0, 36.0, self.ring_distance(x, z))); }
        h
    }
    pub fn ring_distance(&self, x: f64, z: f64) -> f64 { (x - self.ring[0]).hypot(z - self.ring[2]) }

    fn find_ring(&self) -> [f64; 3] {
        let mut r = Rng::new(self.seed + 99);
        for i in 0..600 {
            let a = r.next() * 6.283;
            let d = 200.0 + r.next() * 90.0 + f64::from(i) * 0.3;
            let (x, z) = (a.sin() * d, a.cos() * d);
            let h = self.height(x, z);
            if (4.0..=16.0).contains(&h) && [(24.0, 0.0), (-24.0, 0.0), (0.0, 24.0), (0.0, -24.0)].iter().all(|(p, q)| (self.height(x + p, z + q) - h).abs() < 5.0) { return [x, h, z]; }
        }
        [160.0, 5.0, 0.0]
    }

    pub fn biome(&self, x: f64, z: f64, h: f64) -> Biome {
        if h < 1.3 { Biome::Shore }
        else if self.highland(x, z) > 0.35 { Biome::Highland }
        else if fbm(x / 170.0 - 3.0, z / 170.0 + 8.0, 2, self.seed + 200) > -0.02 && x.hypot(z) > 40.0 { Biome::Amberwood }
        else { Biome::Meadow }
    }

    fn grid(&self, id: ChunkId) -> Arc<Heights> {
        if let Some(g) = self.heights.read().unwrap().get(&id) { return g.clone(); }
        let mut g = [0.0; N * N];
        for j in 0..N { for i in 0..N { g[j * N + i] = self.height(f64::from(id.0) * CHUNK + i as f64 * CELL, f64::from(id.1) * CHUNK + j as f64 * CELL) as f32; } }
        self.heights.write().unwrap().entry(id).or_insert_with(|| Arc::new(g)).clone()
    }

    /// Height of the visible ground surface.
    pub fn ground_at(&self, x: f64, z: f64) -> f64 {
        let id = chunk_of(x, z);
        let g = self.grid(id);
        let (u, v) = ((x - f64::from(id.0) * CHUNK) / CELL, (z - f64::from(id.1) * CHUNK) / CELL);
        let (i, j) = ((u as usize).min(N - 2), (v as usize).min(N - 2));
        let (fx, fz) = (u - i as f64, v - j as f64);
        let at = |i: usize, j: usize| f64::from(g[j * N + i]);
        let (a, b, c, d) = (at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j));
        if fz > fx { a + (b - a) * fz + (c - b) * fx } else { a + (d - a) * fx + (c - d) * fz }
    }
    pub fn slope_at(&self, x: f64, z: f64) -> f64 {
        (self.ground_at(x + 1.0, z) - self.ground_at(x - 1.0, z)).hypot(self.ground_at(x, z + 1.0) - self.ground_at(x, z - 1.0)) / 2.0
    }

    pub fn color(&self, x: f64, z: f64, h: f64, slope: f64) -> Vec3 {
        let (s, n) = (self.seed, fbm(x / 14.0, z / 14.0, 2, self.seed + 300));
        let k = |a, b, v| smooth(a, b, v) as f32;
        let amber = k(-0.1, 0.06, fbm(x / 170.0 - 3.0, z / 170.0 + 8.0, 2, s + 200)) * k(35.0, 60.0, x.hypot(z));
        let mut c = hex(0x47563a).lerp(hex(0x6e6644), k(-0.15, 0.4, n));
        c = c.lerp(hex(0x6e4d33).lerp(hex(0x4c372a), k(-0.3, 0.3, n)), amber);
        c = c.lerp(hex(0x6a5674), k(0.2, 0.5, self.highland(x, z)));
        c = c.lerp(hex(0x4a4856).lerp(hex(0x6f6c7c), k(-0.3, 0.4, n)), k(0.55, 0.95, slope));
        c = hex(0xc2a878).lerp(c, k(0.9, 1.9, h + n * 0.6));
        c = hex(0x86829a).lerp(c, k(9.0, 14.0, self.ring_distance(x, z) + n * 3.0));
        hex(0x3f5a5e).lerp(c, k(-5.0, -0.2, h))
    }

    /// Generated props of a chunk, before anything the player removed.
    pub fn props(&self, id: ChunkId) -> Arc<Vec<Prop>> {
        if let Some(p) = self.props.read().unwrap().get(&id) { return p.clone(); }
        let mut list = Vec::new();
        let mut r = Rng::new((hash2(id.0, id.1, self.seed) * 2f64.powi(31)).floor() as i32);
        let step = 4.0;
        for j in 0..16 { for i in 0..16 {
            let x = f64::from(id.0) * CHUNK + f64::from(i) * step + r.next() * step;
            let z = f64::from(id.1) * CHUNK + f64::from(j) * step + r.next() * step;
            let (roll, yaw, size) = (r.next(), r.next() * 6.283, r.next());
            let h = self.ground_at(x, z);
            if h < 0.6 || x.hypot(z) < 5.0 || self.ring_distance(x, z) < 17.0 { continue; }
            let clump = 0.45 + smooth(-0.35, 0.35, noise(x / 24.0, z / 24.0, self.seed + 400)) * 1.1;
            let mut acc = 0.0;
            for (kind, chance) in self.content.spawns.get(self.biome(x, z, h).key()).into_iter().flatten() {
                let def = &self.content.props[kind];
                acc += chance * if def.clump { clump } else { 1.0 };
                if roll >= acc { continue; }
                if self.slope_at(x, z) < def.max_slope.unwrap_or(0.75) {
                    list.push(Prop { id: (id.0, id.1, list.len() as u32), kind: kind.clone(), pos: Vec3::new(x as f32, h as f32 - 0.05, z as f32), yaw: yaw as f32, scale: (0.8 + size * 0.5) as f32 });
                }
                break;
            }
        } }
        self.props.write().unwrap().entry(id).or_insert_with(|| Arc::new(list)).clone()
    }

    /// Land and water triangles. `step` > 1 gives a coarser level of detail. In water vertices color.x is the depth.
    pub fn chunk_mesh(&self, id: ChunkId, step: usize) -> (Vec<Vertex>, Vec<Vertex>) {
        let g = self.grid(id);
        let p = |i: usize, j: usize| Vec3::new((f64::from(id.0) * CHUNK + i as f64 * CELL) as f32, g[j * N + i], (f64::from(id.1) * CHUNK + j as f64 * CELL) as f32);
        let (mut s, mut water) = (Shape::default(), Vec::new());
        let (land, skirt, len) = (Opts { vary: Some(0.1), ..Opts::default() }, Opts { vary: Some(0.0), ..Opts::default() }, step as f32 * CELL as f32);
        let shade = |v: Vec3, slope: f32| self.color(f64::from(v.x), f64::from(v.z), f64::from(v.y), f64::from(slope));
        for j in (0..N - 1).step_by(step) { for i in (0..N - 1).step_by(step) {
            let (a, b, c, d) = (p(i, j), p(i, j + step), p(i + step, j + step), p(i + step, j));
            for (t, rise) in [([a, b, c], (c.y - b.y).hypot(b.y - a.y)), ([a, c, d], (d.y - a.y).hypot(c.y - d.y))] {
                s.tri(&Mat4::IDENTITY, t, shade((t[0] + t[1] + t[2]) / 3.0, rise / len), &land);
            }
            if a.y.min(b.y).min(c.y).min(d.y) < 0.3 {
                water.extend([a, b, c, a, c, d].map(|v| Vertex { pos: Vec3::new(v.x, 0.0, v.z), normal: Vec3::Y, color: Vec3::new(-v.y, 0.0, 0.0), sway: 0.0, glow: 0.0, surface: 0.0 }));
            }
        } }
        // Skirts hide cracks between levels of detail.
        for i in (0..N - 1).step_by(step) { for (a, b) in [(p(i + step, 0), p(i, 0)), (p(i, N - 1), p(i + step, N - 1)), (p(0, i), p(0, i + step)), (p(N - 1, i + step), p(N - 1, i))] {
            let (c, down) = (shade(a, 0.0), Vec3::Y * 6.0);
            s.tri(&Mat4::IDENTITY, [a - down, b - down, b], c, &skirt);
            s.tri(&Mat4::IDENTITY, [a - down, b, a], c, &skirt);
        } }
        (s.verts, water)
    }

    /// Grass of one GRASS x GRASS tile, leaving out the `covered` rectangles [x0, z0, x1, z1]. `near` tiles are dense with curved blades; far ones use fewer, wider blades.
    pub fn grass_mesh(&self, (gx, gz): ChunkId, near: bool, covered: &[[f32; 4]]) -> Vec<Vertex> {
        let mut r = Rng::new((hash2(gx, gz, self.seed + 5) * 2f64.powi(31)).floor() as i32);
        // What grows here changes slowly, so sample it once per square metre: colour, tip colour, density, height, flower.
        const M: usize = GRASS as usize + 2;
        struct Patch { base: Vec3, tip: Vec3, density: f64, height: f32, flower: Option<Vec3> }
        let patches: Vec<Patch> = (0..M * M).map(|i| {
            let (x, z) = (f64::from(gx) * GRASS + (i % M) as f64 - 0.5, f64::from(gz) * GRASS + (i / M) as f64 - 0.5);
            let h = self.ground_at(x, z);
            let bare = h < 1.7 || self.ring_distance(x, z) < 13.0 || self.slope_at(x, z) > 0.7;
            let lush = smooth(-0.45, 0.45, fbm(x / 13.0, z / 13.0, 2, self.seed + 500)) as f32;
            let (density, low, high, tip) = match self.biome(x, z, h) {
                Biome::Amberwood => (0.85, 0.26, 0.6, 0x90704a), Biome::Highland => (0.7, 0.2, 0.5, 0x81778a), _ => (1.0, 0.4, 0.95, 0x8d885e),
            };
            let bloom = noise(x / 6.0, z / 6.0, self.seed + 600) > 0.62;
            let kind = noise(x / 40.0, z / 40.0, self.seed + 610);
            let base = self.color(x, z, h, 0.0);
            Patch { base, tip: base.lerp(hex(tip), 0.6), density: if bare { 0.0 } else { density * (0.72 + 0.28 * f64::from(lush)) }, height: low + (high - low) * lush, flower: bloom.then(|| hex(if kind > 0.1 { 0x9a8fc0 } else if kind > -0.25 { 0xcdc8b8 } else { 0xb8714c })) }
        }).collect();

        let count = if near { 40_000 } else { 7_500 };
        let mut out = Vec::with_capacity(count * if near { 9 } else { 3 });
        for _ in 0..count {
            let (u, w) = (r.next() * GRASS, r.next() * GRASS);
            let (roll, tall, turn, jx, jz) = (r.next(), r.next() as f32, r.next() as f32 * 6.283, r.next(), r.next());
            // Looking the patch up with a jittered position hides the square-metre grid.
            let p = &patches[(u + jx * 1.6 + 0.2) as usize % M + (w + jz * 1.6 + 0.2) as usize % M * M];
            if roll > p.density { continue; }
            let (x, z) = (f64::from(gx) * GRASS + u, f64::from(gz) * GRASS + w);
            if covered.iter().any(|[x0, z0, x1, z1]| (x0 - 0.05..x1 + 0.05).contains(&(x as f32)) && (z0 - 0.05..z1 + 0.05).contains(&(z as f32))) { continue; }
            let h = self.ground_at(x, z);
            if h < 1.6 { continue; }
            let root = Vec3::new(x as f32, h as f32 - 0.03, z as f32);
            let flower = p.flower.filter(|_| roll < 0.05);
            let size = p.height * (0.62 + 0.6 * tall) * if flower.is_some() { 1.25 } else { 1.0 };
            let width = if near { 0.013 + 0.012 * tall } else { 0.05 + 0.03 * tall };
            let (side, lean) = (Vec3::new(turn.cos(), 0.0, -turn.sin()) * width, Vec3::new(turn.sin(), 0.0, turn.cos()) * size * (0.18 + 0.32 * tall));
            let shade = 0.75 + 0.5 * tall;
            // Half up, half sideways: enough shape to catch low sun without flickering.
            let normal = (Vec3::Y * 1.4 + Vec3::new(turn.sin(), 0.0, turn.cos()) * 0.6).normalize();
            let v = |pos: Vec3, color: Vec3, bend: f32| Vertex { pos, normal, color: color * shade, sway: bend * size * 1.6, glow: 0.0, surface: 0.0 };
            let (dark, mid) = (p.base * 0.34, p.base.lerp(p.tip, 0.35) * 0.85);
            let tip = root + lean + Vec3::Y * size;
            if near {
                let knee = root + lean * 0.3 + Vec3::Y * size * 0.55;
                let [a, b] = [v(root - side, dark, 0.0), v(root + side, dark, 0.0)];
                let [c, d] = [v(knee - side * 0.75, mid, 0.4), v(knee + side * 0.75, mid, 0.4)];
                out.extend([a, b, d, a, d, c, c, d, v(tip, p.tip, 1.0)]);
                if let Some(color) = flower {
                    for k in 0..3 { let q = turn + k as f32 * 2.094; let petal = |a: f32, r: f32| v(tip + Vec3::new(a.sin() * r, r * 0.55, a.cos() * r), color, 1.0); out.extend([v(tip, color * 0.6, 1.0), petal(q - 0.6, 0.055), petal(q + 0.6, 0.055)]); }
                }
            } else {
                out.extend([v(root - side, dark, 0.0), v(root + side, dark, 0.0), v(tip, flower.unwrap_or(p.tip), 1.0)]);
            }
        }
        out
    }
}
