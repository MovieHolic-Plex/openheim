//! Placed building pieces: snapping, structural support, collision.
use crate::{content::Content, inventory::Inventory};
use glam::{Quat, Vec3, Vec3Swizzles};

/// Pieces with less support than this fall.
pub const COLLAPSE: f32 = 0.25;
/// Ledges up to this high are walked onto.
const STEP: f32 = 0.5;
pub const CHEST_SLOTS: usize = 16;

#[derive(Clone, Debug)]
pub struct Piece {
    pub id: u32, pub kind: String, pub pos: Vec3, pub yaw: f32, pub hp: f32,
    /// 1 on the ground, less with every step away from it.
    pub support: f32,
    /// Doors only.
    pub open: bool,
    /// Chests only.
    pub store: Option<Inventory>,
    /// Key of the player who built it; empty when it is everyone's. In a mirror, the number the server uses for them.
    pub owner: String,
    /// World time when its crop was planted.
    pub born: f32,
    lo: Vec3, hi: Vec3,
}
impl Piece {
    pub fn world(&self, local: Vec3) -> Vec3 { self.pos + Quat::from_rotation_y(self.yaw) * local }
    fn local(&self, world: Vec3) -> Vec3 { Quat::from_rotation_y(-self.yaw) * (world - self.pos) }
    fn boxes<'a>(&self, c: &'a Content) -> impl Iterator<Item = &'a [f32; 6]> { let d = &c.pieces[&self.kind]; d.boxes.iter().chain(d.door_box.iter().filter(|_| !self.open)) }
    /// Ground this piece covers: smallest and largest x and z.
    pub fn footprint(&self) -> [f32; 4] { [self.lo.x, self.lo.z, self.hi.x, self.hi.z] }
    fn touches(&self, o: &Piece) -> bool { (self.lo - 0.1).cmplt(o.hi).all() && (o.lo - 0.1).cmplt(self.hi).all() }
}

#[derive(Clone, Debug, Default)]
pub struct Building { pub list: Vec<Piece>, next: u32 }

type Ground<'a> = &'a dyn Fn(Vec3) -> f32;

impl Building {
    pub fn get(&self, id: u32) -> Option<&Piece> { self.list.iter().find(|p| p.id == id) }
    pub fn get_mut(&mut self, id: u32) -> Option<&mut Piece> { self.list.iter_mut().find(|p| p.id == id) }
    pub fn near(&self, pos: Vec3, r: f32) -> impl Iterator<Item = &Piece> { self.list.iter().filter(move |p| p.pos.distance(pos) < r) }

    fn make(&self, c: &Content, kind: &str, pos: Vec3, yaw: f32) -> Piece {
        let d = &c.pieces[kind];
        let store = (d.action.as_deref() == Some("chest")).then(|| Inventory { slots: vec![None; CHEST_SLOTS] });
        let mut p = Piece { id: self.next, kind: kind.into(), pos, yaw, hp: d.hp, support: 0.0, open: false, store, owner: String::new(), born: 0.0, lo: Vec3::INFINITY, hi: Vec3::NEG_INFINITY };
        for [x, y, z, w, h, d] in &d.boxes { for sx in [-0.5, 0.5] { for sz in [-0.5, 0.5] { for sy in [-0.5, 0.5] {
            let q = p.world(Vec3::new(x + w * sx, y + h * sy, z + d * sz));
            p.lo = p.lo.min(q); p.hi = p.hi.max(q);
        } } } }
        p
    }

    /// Support a new piece would have here.
    pub fn support_at(&self, c: &Content, ground: Ground, kind: &str, pos: Vec3, yaw: f32) -> f32 {
        let p = self.make(c, kind, pos, yaw);
        if on_ground(c, ground, &p) { return 1.0; }
        self.list.iter().filter(|q| !c.pieces[&q.kind].grounded && q.touches(&p)).map(|q| q.support * c.pieces[kind].span).fold(0.0, f32::max)
    }

    /// Returns the id of the new piece, or nothing when it would not stand.
    pub fn place(&mut self, c: &Content, ground: Ground, kind: &str, pos: Vec3, yaw: f32) -> Option<u32> {
        if self.support_at(c, ground, kind, pos, yaw) < COLLAPSE { return None; }
        let p = self.make(c, kind, pos, yaw);
        self.list.push(p);
        self.next += 1;
        self.solve(c, ground);
        Some(self.next - 1)
    }

    /// Puts back a saved piece without asking whether it stands. Call `reload` after the last one.
    pub(crate) fn restore(&mut self, c: &Content, kind: &str, pos: Vec3, yaw: f32) -> &mut Piece {
        let p = self.make(c, kind, pos, yaw);
        self.next += 1;
        self.list.push(p);
        self.list.last_mut().expect("just pushed")
    }

    /// Adds or replaces a piece exactly as a server describes it.
    pub fn put(&mut self, c: &Content, id: u32, kind: &str, pos: Vec3, yaw: f32) -> Option<&mut Piece> {
        if !c.pieces.contains_key(kind) { return None; }
        let p = Piece { id, ..self.make(c, kind, pos, yaw) };
        let i = self.list.iter().position(|q| q.id == id).unwrap_or_else(|| { self.list.push(p.clone()); self.list.len() - 1 });
        self.list[i] = p;
        Some(&mut self.list[i])
    }

    /// Removes a piece and everything that no longer stands without it. The removed piece comes first.
    pub fn remove(&mut self, c: &Content, ground: Ground, id: u32) -> Vec<Piece> {
        let Some(i) = self.list.iter().position(|p| p.id == id) else { return vec![] };
        let mut lost = vec![self.list.remove(i)];
        lost.extend(self.settle(c, ground));
        lost
    }
    /// Takes away whatever no longer stands, after the ground or a piece has gone.
    pub fn settle(&mut self, c: &Content, ground: Ground) -> Vec<Piece> {
        let mut lost = vec![];
        self.solve(c, ground);
        // Support never flows out of a weak piece upward again, so one pass settles it; loop for safety.
        while self.list.iter().any(|p| p.support < COLLAPSE) {
            lost.extend(self.list.extract_if(.., |p| p.support < COLLAPSE));
            self.solve(c, ground);
        }
        lost
    }

    /// Drop pieces whose rules disappeared from the content and refresh the rest.
    pub fn reload(&mut self, c: &Content, ground: Ground) { self.list.retain(|p| c.pieces.contains_key(&p.kind)); self.solve(c, ground); }

    /// Support: 1 on the ground, multiplied by each piece's `span` for every step away from it.
    fn solve(&mut self, c: &Content, ground: Ground) {
        let l = &mut self.list;
        let mut open = vec![];
        for i in 0..l.len() { let on = on_ground(c, ground, &l[i]); l[i].support = f32::from(u8::from(on)); if on { open.push(i); } }
        while let Some(i) = open.pop() {
            if c.pieces[&l[i].kind].grounded { continue; } // furniture carries nothing
            for j in 0..l.len() {
                if i == j || !l[i].touches(&l[j]) { continue; }
                let s = l[i].support * c.pieces[&l[j].kind].span;
                if s > l[j].support + 1e-4 { l[j].support = s; open.push(j); }
            }
        }
    }

    /// Where a piece aimed at `pos` clicks onto its neighbours, if any are in reach.
    pub fn snap(&self, c: &Content, kind: &str, pos: Vec3, yaw: f32) -> Option<Vec3> {
        let turn = Quat::from_rotation_y(yaw);
        let mine: Vec<Vec3> = c.pieces[kind].snaps.iter().map(|m| turn * *m).collect();
        let mut best: Option<(f32, Vec3)> = None;
        for p in self.near(pos, 5.0) { for s in &c.pieces[&p.kind].snaps { for m in &mine {
            let at = p.world(*s) - *m;
            let d = at.distance(pos);
            if d < best.map_or(1.1, |b| b.0 - 1e-3) && !self.taken(kind, at, yaw) { best = Some((d, at)); }
        } } }
        best.map(|b| b.1)
    }
    /// Is the same piece already here?
    pub fn taken(&self, kind: &str, at: Vec3, yaw: f32) -> bool { self.list.iter().any(|q| q.kind == kind && q.pos.distance(at) < 0.1 && ((q.yaw - yaw) / 2.0).sin().abs() < 0.1) }

    /// The piece that contains a world point. Used by aiming and the camera.
    pub fn at(&self, c: &Content, point: Vec3) -> Option<&Piece> {
        self.list.iter().find(|p| {
            if p.pos.xz().distance(point.xz()) > 2.2 || (p.pos.y - point.y).abs() > 3.0 { return false; }
            let q = p.local(point);
            if c.pieces[&p.kind].ramp.is_some() { return q.x.abs() < 1.0 && q.z.abs() < 1.0 && (q.y - (1.0 - q.z) - 0.05).abs() < 0.16; }
            p.boxes(c).any(|[x, y, z, w, h, d]| (q.x - x).abs() < w / 2.0 && (q.y - y).abs() < h / 2.0 && (q.z - z).abs() < d / 2.0)
        })
    }

    /// Push a standing cylinder out of walls. Returns the heights of the floor and the ceiling around it.
    pub fn collide(&self, c: &Content, pos: &mut Vec3, radius: f32, height: f32) -> (f32, f32) {
        let (mut floor, mut ceiling) = (f32::NEG_INFINITY, f32::INFINITY);
        for p in &self.list {
            if p.pos.xz().distance(pos.xz()) > 2.6 + radius { continue; }
            let mut q = p.local(*pos);
            if let Some([low, high]) = c.pieces[&p.kind].ramp {
                if q.x.abs() < 1.0 + radius * 0.3 && q.z.abs() < 1.0 + radius * 0.3 {
                    let y = (low + (high - low) * (1.0 - q.z) / 2.0).clamp(low, high) + 0.1;
                    if q.y > y - 0.7 { floor = floor.max(p.pos.y + y); }
                }
                continue;
            }
            for [x, y, z, w, h, d] in p.boxes(c) {
                let (dx, dz, top, bottom) = (q.x - x, q.z - z, y + h / 2.0, y - h / 2.0);
                let inside = |k: f32| dx.abs() < w / 2.0 + radius * k && dz.abs() < d / 2.0 + radius * k;
                if !inside(1.0) { continue; }
                if q.y >= top - STEP { if inside(0.4) { floor = floor.max(p.pos.y + top); } continue; }
                // Slabs overhead stop a jump instead of shoving sideways.
                if q.y + height <= bottom || (*h < 0.3 && *d > 1.0) { ceiling = ceiling.min(p.pos.y + bottom); continue; }
                let (px, pz) = (w / 2.0 + radius - dx.abs(), d / 2.0 + radius - dz.abs());
                let push = if px < pz { Vec3::X * px.copysign(dx) } else { Vec3::Z * pz.copysign(dz) };
                *pos += Quat::from_rotation_y(p.yaw) * push;
                q = p.local(*pos);
            }
        }
        (floor, ceiling)
    }

    /// Footprints of everything standing low enough to keep grass from growing.
    pub fn bare(&self, ground: Ground) -> Vec<[f32; 4]> { self.list.iter().filter(|p| p.lo.y - ground(p.pos) < 0.7).map(Piece::footprint).collect() }

    /// Is there a roof or an upper floor overhead?
    pub fn covered(&self, c: &Content, pos: Vec3) -> bool { self.list.iter().any(|p| (c.pieces[&p.kind].cover || p.kind == "floor") && p.pos.y > pos.y + 1.0 && p.pos.xz().distance(pos.xz()) < 1.5) }
}

fn on_ground(c: &Content, ground: Ground, p: &Piece) -> bool {
    std::iter::once(Vec3::ZERO).chain(c.pieces[&p.kind].snaps.iter().copied()).any(|s| { let w = p.world(s); w.y - ground(w) < 0.35 })
}
