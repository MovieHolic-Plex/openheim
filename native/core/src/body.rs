//! Grows one seamless, skinned character mesh from `content/bodies/*.json`.
//! Garments and limbs are blobs that melt together inside a `layer`; layers stay crisp against each other.
use crate::shape::{Prim, Shape, Vertex, hex};
use bytemuck::{Pod, Zeroable};
use glam::{IVec3, Vec3};
use serde::Deserialize;
use std::collections::HashMap;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SkinVertex { pub pos: Vec3, pub normal: Vec3, pub color: Vec3, pub material: f32, pub glow: f32, pub rest: Vec3, pub joints: [u8; 4], pub weights: [f32; 4] }

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Material { #[default] Cloth, Leather, Brass, Paper, Skin, Hair, Eye }

/// What a blob does to its layer.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Add,
    /// Hollow it out: eye sockets, folds, seams.
    Carve,
    /// Leave the shape alone and only colour it: lips, stubble, stains.
    Paint,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Bone { pub name: String, pub parent: Option<String>, /// Rest position in model space; feet at y = 0, facing +Z.
    pub at: Vec3 }

/// A round cone from `a` to `b`.
#[derive(Clone, Debug, Deserialize)]
pub struct Blob {
    pub bone: String, pub layer: String, pub a: Vec3, pub b: Vec3, pub ra: f32, pub rb: f32, pub color: u32,
    #[serde(default)] pub material: Material,
    /// Squash front to back.
    #[serde(default = "one")] pub flat: f32,
    /// Cut the round ends off, for hems and cuffs.
    #[serde(default)] pub cap: bool,
    /// Follow only this bone: for belts, pouches and plates.
    #[serde(default)] pub rigid: bool,
    /// Hangs over the limbs below and is carried along by them, like a coat skirt.
    #[serde(default)] pub loose: bool,
    /// Also make the right-hand twin of a left-hand blob.
    #[serde(default)] pub mirror: bool,
    #[serde(default)] pub mode: Mode,
    /// Finer voxels for the whole layer this blob belongs to.
    pub cell: Option<f32>,
    /// Melt distance for the whole layer.
    pub melt: Option<f32>,
}
fn one() -> f32 { 1.0 }

/// Hard-surface detail fixed to one bone; primitives are placed relative to it.
#[derive(Clone, Debug, Deserialize)]
pub struct Trim { pub bone: String, #[serde(default)] pub material: Material, #[serde(default)] pub mirror: bool, pub model: Vec<Prim> }

/// Colours and cut of a simulated cloak.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct CloakStyle { pub outer: u32, pub lining: u32, pub length: f32, pub flare: f32,
    /// Half width and half depth of the shoulders it hangs from, and the height of its collar.
    #[serde(default = "shoulders")] pub shoulders: [f32; 3] }
fn shoulders() -> [f32; 3] { [0.205, 0.135, 1.425] }

#[derive(Clone, Debug, Deserialize)]
pub struct Body { pub cloak: Option<CloakStyle>, pub bones: Vec<Bone>, /// Voxel size in metres.
    pub cell: f32, pub melt: f32, pub blobs: Vec<Blob>, pub trims: Vec<Trim> }

struct Solid { bone: usize, layer: usize, a: Vec3, b: Vec3, ra: f32, rb: f32, flat: f32, cap: bool, rigid: bool, loose: bool, color: Vec3, material: Material, mode: Mode, cell: Option<f32>, melt: Option<f32> }

impl Solid {
    fn distance(&self, p: Vec3) -> f32 {
        let squash = |v: Vec3| Vec3::new(v.x, v.y, v.z / self.flat);
        let (p, a, b) = (squash(p), squash(self.a), squash(self.b));
        let (axis, rel) = (b - a, p - a);
        let len = axis.length().max(1e-5);
        let along = rel.dot(axis) / len;
        let t = (along / len).clamp(0.0, 1.0);
        let mut d = (rel - axis * t).length() - (self.ra + (self.rb - self.ra) * t);
        if self.cap { d = ((rel - axis * (along / len)).length() - (self.ra + (self.rb - self.ra) * t)).max((along - len).max(-along)); }
        d * self.flat.min(1.0)
    }
}

fn smin(a: f32, b: f32, k: f32) -> f32 { let h = (k - (a - b).abs()).max(0.0) / k; a.min(b) - h * h * k * 0.25 }
fn twin(name: &str) -> String { name.strip_suffix('L').map_or_else(|| name.to_owned(), |n| format!("{n}R")) }
const FLIP: Vec3 = Vec3::new(-1.0, 1.0, 1.0);

impl Body {
    pub fn bone(&self, name: &str) -> Option<usize> { self.bones.iter().position(|b| b.name == name) }

    pub fn validate(&self) -> Result<(), String> {
        for (i, b) in self.bones.iter().enumerate() { if let Some(p) = &b.parent && self.bone(p).is_none_or(|p| p >= i) { return Err(format!("bone \"{}\" must come after its parent \"{p}\"", b.name)); } }
        for (name, mirror) in self.blobs.iter().map(|b| (&b.bone, b.mirror)).chain(self.trims.iter().map(|t| (&t.bone, t.mirror))) {
            if self.bone(name).is_none() || (mirror && self.bone(&twin(name)).is_none()) { return Err(format!("unknown bone \"{name}\"")); }
        }
        if !(0.004..0.1).contains(&self.cell) { return Err("cell must be between 0.004 and 0.1".into()); }
        if self.blobs.iter().filter_map(|b| b.cell).any(|c| !(0.0025..0.1).contains(&c)) { return Err("blob cell must be between 0.0025 and 0.1".into()); }
        for b in &self.blobs { if b.mode != Mode::Add && !self.blobs.iter().any(|o| o.layer == b.layer && o.mode == Mode::Add) { return Err(format!("layer \"{}\" has nothing to carve or paint", b.layer)); } }
        Ok(())
    }

    fn solids(&self) -> Vec<Solid> {
        let mut layers: Vec<&str> = vec![];
        let mut out = vec![];
        for b in &self.blobs {
            let layer = layers.iter().position(|l| *l == b.layer).unwrap_or_else(|| { layers.push(&b.layer); layers.len() - 1 });
            let mut push = |bone: &str, m: Vec3| out.push(Solid { bone: self.bone(bone).expect("validated"), layer, a: b.a * m, b: b.b * m, ra: b.ra, rb: b.rb, flat: b.flat, cap: b.cap, rigid: b.rigid, loose: b.loose, color: hex(b.color), material: b.material, mode: b.mode, cell: b.cell, melt: b.melt });
            push(&b.bone, Vec3::ONE);
            if b.mirror { push(&twin(&b.bone), FLIP); }
        }
        out
    }

    /// Triangles in rest pose with bone weights. Every layer gets its own surface, which keeps hems and cuffs crisp.
    pub fn build(&self) -> Vec<SkinVertex> {
        let (solids, tools): (Vec<_>, Vec<_>) = self.solids().into_iter().partition(|s| s.mode == Mode::Add);
        let layers = solids.iter().map(|s| s.layer + 1).max().unwrap_or(0);
        // Layers do not depend on each other, so a few threads share them.
        #[cfg(not(target_arch = "wasm32"))]
        let next = std::sync::atomic::AtomicUsize::new(0);
        #[cfg(target_arch = "wasm32")]
        let mut done: Vec<(usize, Vec<SkinVertex>)> = (0..layers).map(|l| (l, self.surface(&solids, &tools, l))).collect();
        #[cfg(not(target_arch = "wasm32"))]
        let mut done: Vec<(usize, Vec<SkinVertex>)> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..std::thread::available_parallelism().map_or(4, |n| n.get())).map(|_| scope.spawn(|| {
                let mut mine = vec![];
                loop { let l = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed); if l >= layers { return mine; } mine.push((l, self.surface(&solids, &tools, l))); }
            })).collect();
            workers.into_iter().flat_map(|w| w.join().expect("layer builder panicked")).collect()
        });
        done.sort_by_key(|(l, _)| *l);
        let mut out: Vec<SkinVertex> = done.into_iter().flat_map(|(_, v)| v).collect();
        for t in &self.trims { out.extend(self.trim(t, false)); if t.mirror { out.extend(self.trim(t, true)); } }
        out
    }

    fn surface(&self, all: &[Solid], tools: &[Solid], layer: usize) -> Vec<SkinVertex> {
        let mine: Vec<&Solid> = all.iter().filter(|s| s.layer == layer).collect();
        let of_layer = || mine.iter().copied().chain(tools.iter().filter(|s| s.layer == layer));
        let cell = of_layer().filter_map(|s| s.cell).reduce(f32::min).unwrap_or(self.cell);
        let melt = of_layer().filter_map(|s| s.melt).reduce(f32::min).unwrap_or(self.melt);
        let carve: Vec<&Solid> = tools.iter().filter(|s| s.layer == layer && s.mode == Mode::Carve).collect();
        let paint: Vec<&Solid> = tools.iter().filter(|s| s.layer == layer && s.mode == Mode::Paint).collect();
        let field = |p: Vec3| {
            let d = mine.iter().map(|s| s.distance(p)).reduce(|a, b| smin(a, b, melt)).unwrap_or(1.0);
            carve.iter().fold(d, |d, s| -smin(-d, s.distance(p), (melt * 0.5).max(1e-4)))
        };
        let others = |p: Vec3| all.iter().filter(|s| s.layer != layer).map(|s| s.distance(p)).fold(f32::INFINITY, f32::min);
        let (lo, hi) = mine.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), s| { let r = Vec3::splat(s.ra.max(s.rb) + cell * 3.0); (lo.min(s.a.min(s.b) - r), hi.max(s.a.max(s.b) + r)) });
        let n = ((hi - lo) / cell).ceil().as_ivec3() + 1;
        let index = |c: IVec3| (c.x + n.x * (c.y + n.y * c.z)) as usize;
        let at = |c: IVec3| lo + c.as_vec3() * cell;
        let mut grid = vec![1.0f32; (n.x * n.y * n.z) as usize];
        // Blocks far from the surface are filled from one sample.
        const B: i32 = 4;
        for bz in 0..=n.z / B { for by in 0..=n.y / B { for bx in 0..=n.x / B {
            let base = IVec3::new(bx, by, bz) * B;
            let mid = field(at(base) + cell * B as f32 * 0.5);
            let far = mid.abs() > cell * B as f32 * 2.0 + melt * 0.25;
            for z in 0..B { for y in 0..B { for x in 0..B { let c = base + IVec3::new(x, y, z); if c.cmplt(n).all() { grid[index(c)] = if far { mid } else { field(at(c)) }; } } } }
        } } }

        // Surface nets: one vertex per crossed cell, one quad per crossed edge.
        let mut verts: Vec<SkinVertex> = vec![];
        let mut ids: HashMap<IVec3, usize> = HashMap::new();
        for z in 0..n.z - 1 { for y in 0..n.y - 1 { for x in 0..n.x - 1 {
            let c = IVec3::new(x, y, z);
            let corner = |i: usize| c + IVec3::new(i as i32 & 1, (i as i32 >> 1) & 1, i as i32 >> 2);
            let v: [f32; 8] = std::array::from_fn(|i| grid[index(corner(i))]);
            if v.iter().all(|d| *d > 0.0) || v.iter().all(|d| *d <= 0.0) { continue; }
            let (mut sum, mut count) = (Vec3::ZERO, 0.0);
            for i in 0..8 { for bit in [1, 2, 4] { let j = i | bit; if j != i && (v[i] > 0.0) != (v[j] > 0.0) { sum += at(corner(i)).lerp(at(corner(j)), v[i] / (v[i] - v[j])); count += 1.0; } } }
            ids.insert(c, verts.len());
            let mut v = self.skin(sum / count, cell, all, &mine, &field, &others);
            for s in &paint { let k = (0.5 - s.distance(v.pos) / (cell * 3.0)).clamp(0.0, 1.0); v.color = v.color.lerp(s.color, k * k * (3.0 - 2.0 * k)); }
            verts.push(v);
        } } }
        let buried: Vec<bool> = verts.iter().map(|v| others(v.pos) < -0.03).collect();
        let mut out = vec![];
        for z in 1..n.z - 1 { for y in 1..n.y - 1 { for x in 1..n.x - 1 {
            let c = IVec3::new(x, y, z);
            for (axis, u, w) in [(IVec3::X, IVec3::Y, IVec3::Z), (IVec3::Y, IVec3::Z, IVec3::X), (IVec3::Z, IVec3::X, IVec3::Y)] {
                let (inside, next) = (grid[index(c)] <= 0.0, grid[index(c + axis)] <= 0.0);
                if inside == next { continue; }
                let q = [c - u - w, c - w, c, c - u].map(|k| ids.get(&k).copied());
                let [Some(a), Some(b), Some(d), Some(e)] = q else { continue };
                if [a, b, d, e].iter().all(|i| buried[*i]) { continue; }
                let order = if inside { [a, b, d, a, d, e] } else { [a, d, b, a, e, d] };
                out.extend(order.map(|i| verts[i]));
            }
        } } }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn skin(&self, pos: Vec3, cell: f32, all: &[Solid], mine: &[&Solid], field: &impl Fn(Vec3) -> f32, others: &impl Fn(Vec3) -> f32) -> SkinVertex {
        let e = cell * 0.6;
        let grad = |axis: Vec3| field(pos + axis * e) - field(pos - axis * e);
        let normal = Vec3::new(grad(Vec3::X), grad(Vec3::Y), grad(Vec3::Z)).normalize_or(Vec3::Y);
        // Creases between garments collect shade.
        let shade = [0.02, 0.05, 0.1].iter().map(|h| { let p = pos + normal * *h; (field(p).min(others(p)) / h).clamp(0.0, 1.0) }).sum::<f32>() / 3.0;
        let near = mine.iter().min_by(|a, b| a.distance(pos).total_cmp(&b.distance(pos))).expect("layer has blobs");
        // Weigh the closest bone against its direct relatives only, so one leg never drags the other.
        let related = |b: usize| b == near.bone || !near.rigid && (self.parent(b) == Some(near.bone) || self.parent(near.bone) == Some(b));
        let mut reach: HashMap<usize, f32> = HashMap::new();
        for s in all.iter().filter(|s| related(s.bone)) { let d = s.distance(pos); reach.entry(s.bone).and_modify(|v| *v = v.min(d)).or_insert(d); }
        let closest = reach.values().copied().fold(f32::INFINITY, f32::min);
        let mut w: Vec<(usize, f32)> = reach.into_iter().map(|(b, d)| (b, (-(d - closest) / if near.loose { 0.06 } else { 0.022 }).exp() * if near.loose && b != near.bone { 5.0 } else { 1.0 })).filter(|w| w.1 > 0.02).collect();
        w.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        w.truncate(4);
        let total: f32 = w.iter().map(|w| w.1).sum();
        let (mut joints, mut weights) = ([0; 4], [0.0; 4]);
        for (i, (b, k)) in w.into_iter().enumerate() { joints[i] = b as u8; weights[i] = k / total; }
        SkinVertex { pos, normal, color: near.color * (0.45 + 0.55 * shade), material: near.material as u8 as f32, glow: 0.0, rest: pos, joints, weights }
    }
    fn parent(&self, i: usize) -> Option<usize> { self.bones[i].parent.as_deref().and_then(|p| self.bone(p)) }

    fn trim(&self, t: &Trim, mirrored: bool) -> Vec<SkinVertex> {
        let name = if mirrored { twin(&t.bone) } else { t.bone.clone() };
        let bone = self.bone(&name).expect("validated");
        let mut v = Shape::build(&t.model);
        smooth_normals(&mut v, 0.7);
        if mirrored { for f in v.chunks_exact_mut(3) { for x in f.iter_mut() { x.pos *= FLIP; x.normal *= FLIP; } f.swap(1, 2); } }
        v.into_iter().map(|x| { let pos = x.pos + self.bones[bone].at; SkinVertex { pos, normal: x.normal, color: x.color, material: t.material as u8 as f32, glow: x.glow, rest: pos, joints: [bone as u8, 0, 0, 0], weights: [1.0, 0.0, 0.0, 0.0] } }).collect()
    }
}

/// Average normals of touching faces whose angle is below acos(`limit`).
pub fn smooth_normals(v: &mut [Vertex], limit: f32) {
    let key = |p: Vec3| (p * 2000.0).round().as_ivec3();
    let mut at: HashMap<IVec3, Vec<Vec3>> = HashMap::new();
    for x in v.iter() { at.entry(key(x.pos)).or_default().push(x.normal); }
    for x in v { let n = x.normal; x.normal = at[&key(x.pos)].iter().filter(|m| m.dot(n) > limit).sum::<Vec3>().normalize_or(n); }
}
