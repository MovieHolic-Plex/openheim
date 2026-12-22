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
pub enum Biome { Shore, Meadow, Amberwood, Highland, /// Drowned meadow under fog.
    Fen, /// Snow and black rock; the cold wears you down.
    Rime, /// Ash plains over a fire that never went out.
    Ash }
impl Biome {
    pub fn key(self) -> &'static str { match self { Self::Shore => "shore", Self::Meadow => "meadow", Self::Amberwood => "amberwood", Self::Highland => "highland", Self::Fen => "fen", Self::Rime => "rime", Self::Ash => "ash" } }
}

/// Stable identity of a generated prop: its chunk and index in that chunk.
pub type PropId = (i32, i32, u32);

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Prop { pub id: PropId, pub kind: String, pub pos: Vec3, pub yaw: f32, pub scale: f32 }

type Heights = [f32; N * N];
/// A corner of the ground at whole metres, where digging changes it.
pub type Spot = (i32, i32);
/// Changes by digging inside one chunk, metre by metre, including both edges.
const M: usize = 65;
/// Raised or lowered ground, and how often it has changed.
type Dug = (u32, Arc<[f32]>);

pub struct Terrain {
    seed: i32,
    pub ring: [f64; 3],
    content: Arc<Content>,
    heights: RwLock<HashMap<ChunkId, Arc<Heights>>>,
    props: RwLock<HashMap<ChunkId, Arc<Vec<Prop>>>>,
    dug: RwLock<HashMap<ChunkId, Dug>>,
}

pub fn chunk_of(x: f64, z: f64) -> ChunkId { ((x / CHUNK).floor() as i32, (z / CHUNK).floor() as i32) }

impl Terrain {
    pub fn new(seed: i32, content: Arc<Content>) -> Self {
        let mut t = Self { seed, ring: [f64::INFINITY; 3], content, heights: RwLock::default(), props: RwLock::default(), dug: RwLock::default() };
        t.ring = t.find_ring();
        t
    }

    fn continent(&self, x: f64, z: f64) -> f64 { fbm(x / 380.0, z / 380.0, 3, self.seed) * 1.5 + 0.6 * (-(x.hypot(z) / 250.0).powi(2)).exp() - 0.02 }

    pub fn highland(&self, x: f64, z: f64) -> f64 {
        smooth(0.0, 0.26, fbm(x / 250.0 + 9.0, z / 250.0 - 4.0, 2, self.seed + 50)) * smooth(0.12, 0.4, self.continent(x, z)) * smooth(70.0, 150.0, x.hypot(z))
    }

    /// How much of each far region is here: fen, rime, ash. Nothing of them near the start or the ring.
    pub fn regions(&self, x: f64, z: f64) -> [f64; 3] {
        let (s, d) = (self.seed, x.hypot(z));
        if d < 100.0 || !self.ring[0].is_finite() { return [0.0; 3]; }
        let free = smooth(34.0, 75.0, self.ring_distance(x, z));
        let rime = smooth(0.0, 0.14, fbm(x / 280.0 + 20.0, z / 280.0 - 7.0, 2, s + 70)) * smooth(230.0, 300.0, d);
        let ash = smooth(0.0, 0.14, fbm(x / 300.0 - 15.0, z / 300.0 + 11.0, 2, s + 71)) * smooth(330.0, 410.0, d) * (1.0 - rime);
        let fen = smooth(0.0, 0.14, fbm(x / 170.0 + 5.0, z / 170.0 + 31.0, 2, s + 72)) * smooth(105.0, 150.0, d) * (1.0 - rime) * (1.0 - ash) * (1.0 - smooth(0.1, 0.35, self.highland(x, z)));
        [fen * free, rime * free, ash * free]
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
        let [fen, rime, ash] = self.regions(x, z);
        let dry = smooth(0.0, 0.14, land);
        if fen > 0.0 { h = lerp(h, 0.72 + noise(x / 13.0, z / 13.0, s + 140) * 1.15 + noise(x / 4.5, z / 4.5, s + 141) * 0.16, fen * dry); }
        if rime > 0.0 { h += rime * dry * (3.0 + 24.0 * (1.0 - noise(x / 95.0, z / 95.0, s + 150).abs()).powi(3) + noise(x / 16.0, z / 16.0, s + 151) * 1.2); }
        if ash > 0.0 { h = lerp(h, 8.0 + noise(x / 70.0, z / 70.0, s + 160) * 3.4 - 3.2 * smooth(0.45, 0.75, noise(x / 24.0, z / 24.0, s + 161)), ash * dry * 0.85); }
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
        let [fen, rime, ash] = self.regions(x, z);
        if fen > 0.5 && h > -0.8 { return Biome::Fen; }
        if h > 0.4 && rime > 0.5 { return Biome::Rime; }
        if h > 0.4 && ash > 0.5 { return Biome::Ash; }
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
    pub fn ground_at(&self, x: f64, z: f64) -> f64 { self.untouched(x, z) + self.raised(x, z) }
    /// How far digging has raised or lowered the ground here.
    pub fn raised(&self, x: f64, z: f64) -> f64 {
        let map = self.dug.read().unwrap();
        if map.is_empty() { return 0.0; }
        let id = chunk_of(x, z);
        let Some((_, g)) = map.get(&id) else { return 0.0 };
        let (u, v) = (x - f64::from(id.0) * CHUNK, z - f64::from(id.1) * CHUNK);
        let (i, j) = ((u as usize).min(M - 2), (v as usize).min(M - 2));
        let (fx, fz) = (u - i as f64, v - j as f64);
        let at = |i: usize, j: usize| f64::from(g[j * M + i]);
        let (a, b, c, d) = (at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j));
        if fz > fx { a + (b - a) * fz + (c - b) * fx } else { a + (d - a) * fx + (c - d) * fz }
    }
    /// Set how far the ground is raised at one spot.
    pub fn raise(&self, (x, z): Spot, by: f32) {
        let side = CHUNK as i32;
        let (cx, cz) = (x.div_euclid(side), z.div_euclid(side));
        let mut map = self.dug.write().unwrap();
        // Spots on an edge belong to every chunk that shares it.
        for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let (id, i, j) = ((cx - dx, cz - dz), x.rem_euclid(side) + dx * side, z.rem_euclid(side) + dz * side);
            if i > side || j > side { continue; }
            let (rev, old) = map.remove(&id).unwrap_or_else(|| (0, vec![0.0; M * M].into()));
            let mut g = old.to_vec();
            g[j as usize * M + i as usize] = by;
            map.insert(id, (rev + 1, g.into()));
            // Whatever stands there moves with the ground.
            self.props.write().unwrap().remove(&id);
        }
    }
    /// Counts changes to a chunk's ground.
    pub fn revision(&self, id: ChunkId) -> u32 { self.dug.read().unwrap().get(&id).map_or(0, |d| d.0) }
    /// Everything ever dug, in centimetres.
    pub fn changes(&self) -> Vec<(Spot, i16)> {
        let side = CHUNK as i32;
        self.dug.read().unwrap().iter().flat_map(|(id, (_, g))| { let id = *id; g.iter().enumerate().filter(|(k, h)| **h != 0.0 && k % M < M - 1 && k / M < M - 1).map(move |(k, h)| ((id.0 * side + (k % M) as i32, id.1 * side + (k / M) as i32), (h * 100.0).round() as i16)).collect::<Vec<_>>() }).collect()
    }
    /// Take over what was dug in an earlier copy of the same land.
    pub fn inherit(&self, old: &Self) { self.dug.write().unwrap().clone_from(&old.dug.read().unwrap()); }

    /// The ground as it was before anybody dug.
    fn untouched(&self, x: f64, z: f64) -> f64 {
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
        let [fen, rime, ash] = self.regions(x, z).map(|v| v as f32);
        c = c.lerp(hex(0x3a3a2a).lerp(hex(0x4c5535), k(-0.3, 0.3, n)), fen);
        c = hex(0xc2a878).lerp(c, k(0.9, 1.9, h + n * 0.6).max(fen));
        // Snow slides off the steep parts and leaves black rock.
        c = c.lerp(hex(0x9db1c6).lerp(hex(0xbccbd9), k(-0.3, 0.3, n)).lerp(hex(0x3f4450), k(0.7, 1.05, slope)), rime);
        c = c.lerp(hex(0x3d3835).lerp(hex(0x5e5650), k(-0.35, 0.35, n)).lerp(hex(0x453029), k(-0.3, 0.8, noise(x / 26.0, z / 26.0, s + 162)) * 0.8), ash);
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
            let h = self.untouched(x, z);
            let biome = self.biome(x, z, h);
            if h < if biome == Biome::Fen { 0.12 } else { 0.6 } || x.hypot(z) < 5.0 || self.ring_distance(x, z) < 17.0 { continue; }
            let clump = 0.45 + smooth(-0.35, 0.35, noise(x / 24.0, z / 24.0, self.seed + 400)) * 1.1;
            let mut acc = 0.0;
            for (kind, chance) in self.content.spawns.get(biome.key()).into_iter().flatten() {
                let def = &self.content.props[kind];
                acc += chance * if def.clump { clump } else { 1.0 };
                if roll >= acc { continue; }
                if self.incline(x, z) < def.max_slope.unwrap_or(0.75) {
                    list.push(Prop { id: (id.0, id.1, list.len() as u32), kind: kind.clone(), pos: Vec3::new(x as f32, h as f32 - 0.05, z as f32), yaw: def.turn.map_or(yaw as f32, |t| yaw as f32 / 6.283 * t), scale: (0.8 + size * 0.5) as f32 });
                }
                break;
            }
        } }
        self.ruin(id, &mut list);
        for p in &mut list { p.pos.y += self.raised(f64::from(p.pos.x), f64::from(p.pos.z)) as f32; }
        self.props.write().unwrap().entry(id).or_insert_with(|| Arc::new(list)).clone()
    }

    /// Some chunks hold what is left of a lighthouse, or a cairn beside something buried.
    fn ruin(&self, id: ChunkId, list: &mut Vec<Prop>) {
        let mut r = Rng::new((hash2(id.0, id.1, self.seed + 900) * 2f64.powi(31)).floor() as i32);
        let roll = r.next();
        if roll > 0.17 { return; }
        let (x, z) = ((f64::from(id.0) + 0.3 + r.next() * 0.4) * CHUNK, (f64::from(id.1) + 0.3 + r.next() * 0.4) * CHUNK);
        let h = self.untouched(x, z);
        let fen = self.biome(x, z, h) == Biome::Fen;
        if x.hypot(z) < 60.0 || self.ring_distance(x, z) < 45.0 || h < if fen { -0.4 } else { 1.6 } || self.incline(x, z) > 0.45 { return; }
        // Distance from the middle, direction, turn relative to that direction.
        let site: &[(&str, f64, f64, f64)] = if fen { &[("ruinlamp", 0.0, 0.0, 0.4), ("ruinwall", 5.0, 0.6, 1.57), ("urn", 3.0, 2.4, 0.0), ("urn", 3.6, 2.8, 1.0), ("crate", 4.4, 4.2, 0.5), ("mound", 7.0, 5.2, 0.0)] }
            else if roll < 0.09 { &[("ruinwall", 4.2, 0.0, 1.57), ("ruinwall", 4.2, 2.1, 1.57), ("ruinlamp", 1.4, 3.6, 0.7), ("urn", 2.6, 0.9, 0.0), ("urn", 3.1, 1.3, 2.0), ("crate", 2.4, 5.2, 0.4), ("crate", 3.3, 5.6, 1.1), ("signpost", 8.0, 4.3, 0.0)] }
            else { &[("cairn", 0.0, 0.0, 0.0), ("mound", 3.4, 1.9, 0.0), ("urn", 2.0, 4.0, 0.3)] };
        let turn = r.next() * 6.283;
        // Numbers of their own, so that everything else in the chunk keeps its number.
        for (n, (kind, far, way, face)) in site.iter().enumerate() {
            if !self.content.props.contains_key(*kind) { continue; }
            let a = turn + way;
            let (px, pz) = (x + a.sin() * far, z + a.cos() * far);
            let solid = self.content.props[*kind].radius;
            list.retain(|p| f64::from(p.pos.x - px as f32).hypot(f64::from(p.pos.z - pz as f32)) > f64::from(solid) + 1.0 || site.iter().any(|s| s.0 == p.kind));
            list.push(Prop { id: (id.0, id.1, 10_000 + n as u32), kind: (*kind).into(), pos: Vec3::new(px as f32, self.untouched(px, pz) as f32 - 0.05, pz as f32), yaw: (a + face) as f32, scale: 1.0 });
        }
    }
    fn incline(&self, x: f64, z: f64) -> f64 { (self.untouched(x + 1.0, z) - self.untouched(x - 1.0, z)).hypot(self.untouched(x, z + 1.0) - self.untouched(x, z - 1.0)) / 2.0 }

    /// Land and water triangles. `step` > 1 gives a coarser level of detail. In water vertices color.x is the depth.
    pub fn chunk_mesh(&self, id: ChunkId, step: usize) -> (Vec<Vertex>, Vec<Vertex>) {
        let g = self.grid(id);
        let p = |i: usize, j: usize| Vec3::new((f64::from(id.0) * CHUNK + i as f64 * CELL) as f32, g[j * N + i], (f64::from(id.1) * CHUNK + j as f64 * CELL) as f32);
        let (mut s, mut water) = (Shape::default(), Vec::new());
        let (land, skirt, len) = (Opts { vary: Some(0.1), ..Opts::default() }, Opts { vary: Some(0.0), ..Opts::default() }, step as f32 * CELL as f32);
        let shade = |v: Vec3, slope: f32| self.color(f64::from(v.x), f64::from(v.z), f64::from(v.y), f64::from(slope));
        let dug = self.dug.read().unwrap().get(&id).map(|d| d.1.clone());
        let moved = |i: usize, j: usize| dug.as_ref().map_or(0.0, |g| g[j * M + i]);
        for j in (0..N - 1).step_by(step) { for i in (0..N - 1).step_by(step) {
            let (a, b, c, d) = (p(i, j), p(i, j + step), p(i + step, j + step), p(i + step, j));
            // Where somebody dug, the ground is drawn metre by metre.
            if step == 1 && dug.is_some() && (0..9).any(|k| moved(i * 2 + k % 3, j * 2 + k / 3) != 0.0) {
                let q = |u: usize, v: usize| {
                    let (fu, fv) = (u as f32 / 2.0, v as f32 / 2.0);
                    let flat = if fv > fu { a + (b - a) * fv + (c - b) * fu } else { a + (d - a) * fu + (c - d) * fv };
                    flat + Vec3::Y * moved(i * 2 + u, j * 2 + v)
                };
                for v in 0..2 { for u in 0..2 {
                    let (a, b, c, d) = (q(u, v), q(u, v + 1), q(u + 1, v + 1), q(u + 1, v));
                    let turned = [(u, v), (u, v + 1), (u + 1, v + 1), (u + 1, v)].map(|(u, v)| moved(i * 2 + u, j * 2 + v).abs()).into_iter().fold(0.0, f32::max);
                    for (t, rise) in [([a, b, c], (c.y - b.y).hypot(b.y - a.y)), ([a, c, d], (d.y - a.y).hypot(c.y - d.y))] {
                        let soil = hex(0x3f2c20).lerp(hex(0x59402d), (hash2((t[0].x * 2.0) as i32, (t[1].z * 2.0) as i32, 5)) as f32);
                        s.tri(&Mat4::IDENTITY, t, shade((t[0] + t[1] + t[2]) / 3.0, rise).lerp(soil, (turned * 4.0).min(0.92)), &land);
                    }
                    if a.y.min(b.y).min(c.y).min(d.y) < 0.3 { water.extend([a, b, c, a, c, d].map(|v| Vertex { pos: Vec3::new(v.x, 0.0, v.z), normal: Vec3::Y, color: Vec3::new(-v.y, 0.0, 0.0), sway: 0.0, glow: 0.0, surface: 0.0 })); }
                } }
                continue;
            }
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
            let biome = self.biome(x, z, h);
            let bare = h < if biome == Biome::Fen { 0.15 } else { 1.7 } || self.raised(x, z).abs() > 0.08 || self.ring_distance(x, z) < 13.0 || self.slope_at(x, z) > 0.7;
            let lush = smooth(-0.45, 0.45, fbm(x / 13.0, z / 13.0, 2, self.seed + 500)) as f32;
            let (density, low, high, tip) = match biome {
                Biome::Fen => (0.9, 0.35, 1.15, 0x77794a), Biome::Rime => (0.13, 0.12, 0.34, 0x9a9684), Biome::Ash => (0.1, 0.14, 0.4, 0x6b4a38),
                Biome::Amberwood => (0.85, 0.26, 0.6, 0x90704a), Biome::Highland => (0.7, 0.2, 0.5, 0x81778a), _ => (1.0, 0.4, 0.95, 0x8d885e),
            };
            let bloom = noise(x / 6.0, z / 6.0, self.seed + 600) > 0.62 && !matches!(biome, Biome::Rime | Biome::Ash);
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
            if h < if self.regions(x, z)[0] > 0.5 { 0.12 } else { 1.6 } { continue; }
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
