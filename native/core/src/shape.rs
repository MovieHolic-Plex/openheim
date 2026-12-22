//! Models are lists of primitives in `content/*.json`; this turns them into flat-shaded triangles.
use crate::math::hash2;
use bytemuck::{Pod, Zeroable};
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::Deserialize;
use std::f32::consts::{PI, TAU};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub pos: Vec3,
    pub normal: Vec3,
    pub color: Vec3,
    /// How far wind moves this vertex.
    pub sway: f32,
    pub glow: f32,
    /// Which brushwork the shader uses; see `Surface`.
    pub surface: f32,
}

/// Material painted by the shader. `Auto` keeps whatever the kind of object uses by default.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Surface { #[default] Auto = 0, Plain = 1, Ground = 2, Bark = 3, Rock = 4, Wood = 5, Masonry = 6, Metal = 7, Glass = 8, Cloth = 9, /// Wood lying down: grain along X.
    Beam = 10 }

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(untagged)]
pub enum Size {
    Uniform(f32),
    Axes(Vec3),
}

/// Options shared by every primitive.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct Opts {
    #[serde(default)]
    pub at: Vec3,
    #[serde(default)]
    pub rot: Vec3,
    pub size: Option<Size>,
    #[serde(default)]
    pub sway: f32,
    #[serde(default)]
    pub glow: f32,
    /// Random brightness per face.
    pub vary: Option<f32>,
    #[serde(default)]
    pub surface: Surface,
    /// Shade edges softly.
    #[serde(default)]
    pub smooth: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Prim {
    Box { w: f32, h: f32, d: f32, color: u32, taper: Option<f32>, /// Chamfer width.
        #[serde(default)] bevel: f32, #[serde(flatten)] o: Opts },
    /// Cylinder or cone standing on `at`.
    Cyl { r0: f32, r1: f32, h: f32, seg: u32, color: u32, cap: Option<u32>, #[serde(default)] open: bool, #[serde(flatten)] o: Opts },
    /// Lumpy low-poly ball.
    Ball { r: f32, color: u32, rings: Option<i32>, seg: Option<i32>, jitter: Option<f32>, seed: Option<i32>, #[serde(flatten)] o: Opts },
    /// Profile of [radius, height] points spun around Y, listed bottom to top.
    Lathe { profile: Vec<[f32; 2]>, seg: u32, color: u32, #[serde(flatten)] o: Opts },
    /// Round bar along a path, with one radius per point (the last one repeats).
    Tube { path: Vec<Vec3>, r: Vec<f32>, seg: u32, color: u32, #[serde(flatten)] o: Opts },
    /// Weathered stone: a ball with flat cuts and noise. `cuts` 0..1 is how chiselled it is.
    Rock { r: f32, color: u32, detail: Option<i32>, rough: Option<f32>, cuts: Option<f32>, seed: Option<i32>, #[serde(flatten)] o: Opts },
    Tri { a: Vec3, b: Vec3, c: Vec3, color: u32, #[serde(flatten)] o: Opts },
    Quad { a: Vec3, b: Vec3, c: Vec3, d: Vec3, color: u32, #[serde(flatten)] o: Opts },
}

/// 0xRRGGBB in sRGB to linear.
pub fn hex(c: u32) -> Vec3 { Vec3::from([16, 8, 0].map(|s| (((c >> s) & 255) as f32 / 255.0).powf(2.2))) }

/// Translate * RotY * RotX * RotZ * Scale.
pub fn trs(at: Vec3, rot: Vec3, size: Vec3) -> Mat4 { Mat4::from_scale_rotation_translation(size, Quat::from_euler(EulerRot::YXZ, rot.y, rot.x, rot.z), at) }

#[derive(Default)]
pub struct Shape {
    pub verts: Vec<Vertex>,
    faces: i32,
}

impl Shape {
    pub fn tri(&mut self, m: &Mat4, p: [Vec3; 3], color: Vec3, o: &Opts) {
        let p = p.map(|v| m.transform_point3(v));
        let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        let k = 1.0 + (hash2(self.faces, 7, 0) as f32 - 0.5) * o.vary.unwrap_or(0.14);
        self.faces += 1;
        self.verts.extend(p.map(|pos| Vertex { pos, normal, color: color * k, sway: o.sway, glow: o.glow, surface: o.surface as u8 as f32 }));
    }
    fn quad(&mut self, m: &Mat4, [a, b, c, d]: [Vec3; 4], color: Vec3, o: &Opts) {
        self.tri(m, [a, b, c], color, o);
        self.tri(m, [a, c, d], color, o);
    }

    pub fn build(prims: &[Prim]) -> Vec<Vertex> {
        let mut s = Self::default();
        prims.iter().for_each(|p| s.add(p));
        s.verts
    }

    /// Split a plant into its solid wood and loose two-sided leaves.
    /// Canopies are the swaying balls of a model; swaying cones become hanging strands.
    /// A plant at the horizon: trunk, thick limbs and canopy lumps.
    pub fn distant(prims: &[Prim]) -> Vec<Vertex> {
        let keep: Vec<Prim> = prims.iter().filter(|p| match p { Prim::Tube { path, r, .. } => r[0] > 0.085 && path.len() > 3 && path[0].y.max(path[path.len() - 1].y) > 1.0, Prim::Cyl { o, .. } => o.sway == 0.0, _ => true }).map(|p| match p { Prim::Tube { path, r, color, o, .. } => Prim::Tube { path: path.clone(), r: r.clone(), seg: 4, color: *color, o: *o }, p => p.clone() }).collect();
        Self::build(&keep)
    }

    /// The same leaves for distant plants: a quarter of them, each twice as large.
    pub fn sparse(leaves: &[Vertex]) -> Vec<Vertex> {
        leaves.chunks_exact(6).step_by(4).flat_map(|leaf| { let base = leaf[0].pos; leaf.iter().map(move |v| Vertex { pos: base + (v.pos - base) * 1.95, ..*v }) }).collect()
    }

    pub fn foliage(prims: &[Prim]) -> (Vec<Vertex>, Vec<Vertex>) {
        let (mut solid, mut leaves) = (Self::default(), vec![]);
        let mut rng = crate::math::Rng::new(prims.len() as i32 * 7 + 3);
        let mut leaf = |at: Vec3, out: Vec3, along: Vec3, size: f32, color: Vec3, sway: f32| {
            let normal = (out + Vec3::new(rng.range(-0.5, 0.5), rng.range(-0.25, 0.5), rng.range(-0.5, 0.5))).normalize_or(Vec3::Y);
            let dir = (along - normal * along.dot(normal)).normalize_or(normal.any_orthonormal_vector());
            let side = normal.cross(dir) * size * 0.32;
            let tint = color * rng.range(0.72, 1.22);
            let v = |pos: Vec3, k: f32| Vertex { pos, normal: (out * 0.8 + normal * 0.4).normalize_or(Vec3::Y), color: tint * k, sway, glow: 0.0, surface: 0.0 };
            let (tip, belly) = (at + dir * size, at + dir * size * 0.42 - normal * size * 0.07);
            leaves.extend([v(at, 0.62), v(belly + side, 0.95), v(tip, 1.12), v(at, 0.62), v(tip, 1.12), v(belly - side, 0.95)]);
        };
        let mut dice = crate::math::Rng::new(91);
        for p in prims {
            match p {
                Prim::Ball { r, color, o, .. } if o.sway > 0.0 => {
                    let squash = match o.size { Some(Size::Axes(v)) => v, Some(Size::Uniform(s)) => Vec3::splat(s), None => Vec3::ONE };
                    let tufts = (24.0 * r * r).max(15.0 * r + 8.0) as i32;
                    for _ in 0..tufts {
                        // Leaves gather in tufts, which leaves gaps for light between them.
                        let (y, a) = (dice.range(-0.75, 1.0), dice.range(0.0, TAU));
                        let ring = (1.0 - y * y).sqrt();
                        let dir = Vec3::new(ring * a.sin(), y, ring * a.cos());
                        let center = o.at + dir * squash * r * dice.range(0.78, 1.1);
                        let out = (dir / squash.max(Vec3::splat(0.2))).normalize();
                        let light = 0.62 + 0.42 * (y * 0.5 + 0.5);
                        for k in 0..13 {
                            let spin = k as f32 * 2.4 + a * 5.0;
                            let spread = Vec3::new(spin.sin(), dice.range(-0.35, 0.4), spin.cos());
                            leaf(center + spread * dice.range(0.02, 0.24) * (r * 1.6).min(1.0), out, spread + out * 0.3 - Vec3::Y * 0.25, dice.range(0.13, 0.27) * (r * 1.4).clamp(0.45, 1.0), hex(*color) * light, o.sway);
                        }
                    }
                }
                Prim::Cyl { r1, h, color, o, .. } if o.sway > 0.0 => {
                    let n = (h * 22.0) as i32;
                    for i in 0..n { let (t, spin) = (i as f32 / n as f32, i as f32 * 2.4); let out = Vec3::new(spin.sin(), 0.2, spin.cos()); leaf(o.at + Vec3::Y * h * t + out * r1 * t * 0.8, out, out * 0.5 - Vec3::Y, dice.range(0.1, 0.19), hex(*color) * (0.6 + 0.4 * t), o.sway * (1.2 - t)); }
                }
                _ => solid.add(p),
            }
        }
        crate::body::smooth_normals(&mut solid.verts, 0.55);
        (solid.verts, leaves)
    }

    fn add(&mut self, prim: &Prim) {
        let start = self.verts.len();
        self.emit(prim);
        let (Prim::Box { o, .. } | Prim::Cyl { o, .. } | Prim::Ball { o, .. } | Prim::Lathe { o, .. } | Prim::Tube { o, .. } | Prim::Rock { o, .. } | Prim::Tri { o, .. } | Prim::Quad { o, .. }) = prim;
        if o.smooth && !matches!(prim, Prim::Rock { .. }) { crate::body::smooth_normals(&mut self.verts[start..], 0.45); }
    }

    fn emit(&mut self, prim: &Prim) {
        let matrix = |o: &Opts| trs(o.at, o.rot, match o.size { None => Vec3::ONE, Some(Size::Uniform(s)) => Vec3::splat(s), Some(Size::Axes(v)) => v });
        match prim {
            Prim::Box { w, h, d, color, taper, bevel, o } if *bevel > 0.0 => {
                let (m, t, half) = (matrix(o), taper.unwrap_or(1.0), Vec3::new(*w, *h, *d) / 2.0);
                let b = bevel.min(half.min_element() * 0.95);
                // Eight corners split into three points each, then faces, edges and corner triangles.
                let point = |s: Vec3, axis: usize| { let mut p = half - b; p[axis] += b; let p = p * s; let k = 1.0 + (t - 1.0) * (p.y / half.y * 0.5 + 0.5); Vec3::new(p.x * k, p.y, p.z * k) };
                let color = hex(*color);
                let mut face = |mut p: Vec<Vec3>, out: Vec3| { if (p[1] - p[0]).cross(p[2] - p[0]).dot(out) < 0.0 { p.reverse(); } for i in 1..p.len() - 1 { self.tri(&m, [p[0], p[i], p[i + 1]], color, o); } };
                let signs = [-1.0, 1.0];
                for a in 0..3 { let (u, v) = ((a + 1) % 3, (a + 2) % 3); for s in signs {
                    let c = |i: f32, j: f32| { let mut q = Vec3::ZERO; q[a] = s; q[u] = i; q[v] = j; q };
                    face([c(-1.0, -1.0), c(1.0, -1.0), c(1.0, 1.0), c(-1.0, 1.0)].map(|q| point(q, a)).to_vec(), c(0.0, 0.0));
                    for r in signs { let c = |i: f32| { let mut q = Vec3::ZERO; q[a] = i; q[u] = s; q[v] = r; q }; face(vec![point(c(-1.0), u), point(c(1.0), u), point(c(1.0), v), point(c(-1.0), v)], c(0.0)); }
                } }
                for i in 0..8 { let s = Vec3::new(signs[i & 1], signs[i >> 1 & 1], signs[i >> 2]); face(vec![point(s, 0), point(s, 1), point(s, 2)], s); }
            }
            Prim::Lathe { profile, seg, color, o } => {
                let (m, color) = (matrix(o), hex(*color));
                let at = |i: u32, [r, y]: [f32; 2]| { let a = i as f32 / *seg as f32 * TAU; Vec3::new(a.sin() * r, y, a.cos() * r) };
                for w in profile.windows(2) { for i in 0..*seg {
                    let (a, b, c, d) = (at(i, w[0]), at(i + 1, w[0]), at(i + 1, w[1]), at(i, w[1]));
                    if w[0][0] > 1e-5 { self.tri(&m, [a, b, c], color, o); }
                    if w[1][0] > 1e-5 { self.tri(&m, [a, c, d], color, o); }
                } }
            }
            Prim::Tube { path, r, seg, color, o } => {
                let (m, color) = (matrix(o), hex(*color));
                if path.len() < 2 || r.is_empty() { return; }
                let mut side = (path[1] - path[0]).any_orthogonal_vector().normalize_or(Vec3::X);
                let rings: Vec<Vec<Vec3>> = path.iter().enumerate().map(|(i, p)| {
                    let along = (path[(i + 1).min(path.len() - 1)] - path[i.saturating_sub(1)]).normalize_or(Vec3::Y);
                    side = (side - along * side.dot(along)).normalize_or(along.any_orthonormal_vector());
                    let (other, radius) = (along.cross(side), r[i.min(r.len() - 1)]);
                    (0..=*seg).map(|k| { let a = k as f32 / *seg as f32 * TAU; *p + (side * a.cos() + other * a.sin()) * radius }).collect()
                }).collect();
                for w in rings.windows(2) { for k in 0..*seg as usize { self.quad(&m, [w[0][k], w[0][k + 1], w[1][k + 1], w[1][k]], color, o); } }
                let (first, last, end) = (&rings[0], &rings[rings.len() - 1], path[path.len() - 1]);
                for k in 0..*seg as usize { self.tri(&m, [path[0], first[k + 1], first[k]], color, o); self.tri(&m, [end, last[k], last[k + 1]], color, o); }
            }
            Prim::Rock { r, color, detail, rough, cuts, seed, o } => {
                let (m, color, n, rough, cuts, seed) = (matrix(o), hex(*color), detail.unwrap_or(9).clamp(3, 40), rough.unwrap_or(0.12), cuts.unwrap_or(0.6), seed.unwrap_or(1));
                let mut rng = crate::math::Rng::new(seed * 131 + 7);
                let planes: Vec<(Vec3, f32)> = (0..11).map(|_| { let n = Vec3::new(rng.range(-1.0, 1.0), rng.range(-0.8, 1.0), rng.range(-1.0, 1.0)).normalize_or(Vec3::Y); (n, 1.0 - cuts * rng.range(0.08, 0.42)) }).collect();
                let at = |i: i32, k: i32| {
                    let (v, u) = (i as f32 / n as f32 * PI, (k % (n * 2)) as f32 / (n * 2) as f32 * TAU);
                    let d = Vec3::new(v.sin() * u.sin(), v.cos(), v.sin() * u.cos());
                    let cut = planes.iter().map(|(n, limit)| { let k = d.dot(*n); if k > 0.05 { limit / k } else { 9.0 } }).fold(1.0f32, f32::min);
                    let q = d.as_dvec3() * 2.6;
                    let bump = crate::math::noise(q.x + q.y * 0.7, q.z - q.y * 0.9, seed) + 0.5 * crate::math::noise(q.x * 2.7 + q.y * 1.9, q.z * 2.7 - q.y, seed + 9);
                    d * r * cut * (1.0 + bump as f32 * rough)
                };
                let start = self.verts.len();
                for i in 0..n { for k in 0..n * 2 {
                    let (a, b, c, d) = (at(i, k), at(i + 1, k), at(i + 1, k + 1), at(i, k + 1));
                    if i < n - 1 { self.tri(&m, [a, b, c], color, o); }
                    if i > 0 { self.tri(&m, [a, c, d], color, o); }
                } }
                // Smooth rocks are lit by the chisel cuts themselves, so facets stay flat and their edges only slightly worn.
                if o.smooth {
                    let (back, turn) = (m.inverse(), glam::Mat3::from_mat4(m).inverse().transpose());
                    for v in &mut self.verts[start..] {
                        let d = back.transform_point3(v.pos).normalize_or(Vec3::Y);
                        let reach = |n: Vec3, limit: f32| { let k = d.dot(n); if k > 0.05 { limit / k } else { 9.0 } };
                        let cut = planes.iter().map(|(n, l)| reach(*n, *l)).fold(1.0f32, f32::min);
                        let sum = planes.iter().fold(d * (-(1.0 - cut) * 45.0).exp(), |s, (n, l)| s + *n * (-(reach(*n, *l) - cut) * 45.0).exp());
                        v.normal = (turn * sum).normalize_or(v.normal);
                    }
                }
            }
            Prim::Box { w, h, d, color, taper, o, .. } => {
                let (m, t, x, y, z) = (matrix(o), taper.unwrap_or(1.0), w / 2.0, h / 2.0, d / 2.0);
                let v = Vec3::new;
                let p = [v(-x, -y, z), v(x, -y, z), v(x * t, y, z * t), v(-x * t, y, z * t), v(-x, -y, -z), v(x, -y, -z), v(x * t, y, -z * t), v(-x * t, y, -z * t)];
                for f in [[0, 1, 2, 3], [5, 4, 7, 6], [1, 5, 6, 2], [4, 0, 3, 7], [3, 2, 6, 7], [4, 5, 1, 0]] { self.quad(&m, f.map(|i| p[i]), hex(*color), o); }
            }
            Prim::Cyl { r0, r1, h, seg, color, cap, open, o } => {
                let (m, color, cap) = (matrix(o), hex(*color), hex(cap.unwrap_or(*color)));
                let at = |i: u32, r: f32, y: f32| { let a = i as f32 / *seg as f32 * TAU; Vec3::new(a.sin() * r, y, a.cos() * r) };
                for i in 0..*seg {
                    let (a0, b0, a1, b1) = (at(i, *r0, 0.0), at(i + 1, *r0, 0.0), at(i, *r1, *h), at(i + 1, *r1, *h));
                    if *r0 > 0.0 { self.tri(&m, [a0, b0, b1], color, o); }
                    if *r1 > 0.0 { self.tri(&m, [a0, b1, a1], color, o); }
                    if *r1 > 0.0 && !open { self.tri(&m, [Vec3::Y * *h, a1, b1], cap, o); }
                    if *r0 > 0.0 && !open { self.tri(&m, [Vec3::ZERO, b0, a0], cap, o); }
                }
            }
            Prim::Ball { r, color, rings, seg, jitter, seed, o } => {
                let (m, color, rings, seg, j, seed) = (matrix(o), hex(*color), rings.unwrap_or(4), seg.unwrap_or(7), jitter.unwrap_or(0.12), seed.unwrap_or(1));
                let at = |i: i32, k: i32| {
                    let (v, u) = (i as f32 / rings as f32 * PI, (k as f32 + (i % 2) as f32 * 0.5) / seg as f32 * TAU);
                    let lump = hash2(i * 31 + if i % rings != 0 { k % seg } else { 0 }, seed, 5) as f32;
                    Vec3::new(v.sin() * u.sin(), v.cos(), v.sin() * u.cos()) * r * (1.0 + (lump - 0.5) * 2.0 * j)
                };
                for i in 0..rings { for k in 0..seg {
                    let (a, b, c, d) = (at(i, k), at(i + 1, k), at(i + 1, k + 1), at(i, k + 1));
                    if i < rings - 1 { self.tri(&m, [a, b, c], color, o); }
                    if i > 0 { self.tri(&m, [a, c, d], color, o); }
                } }
            }
            Prim::Tri { a, b, c, color, o } => self.tri(&Mat4::IDENTITY, [*a, *b, *c], hex(*color), o),
            Prim::Quad { a, b, c, d, color, o } => self.quad(&Mat4::IDENTITY, [*a, *b, *c, *d], hex(*color), o),
        }
    }
}
