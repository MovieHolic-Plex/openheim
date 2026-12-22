//! Turns the simulation into draw calls: chunk streaming on worker threads, character pose, sky colours.
#[cfg(not(target_arch = "wasm32"))]
use crate::creature::MUD;
use crate::{character::Character, creature::Herd, gpu::{Camera, Env, Frame, Gpu, Look, Mesh, Skin}};
use glam::{Mat4, Vec2, Vec3, Vec3Swizzles};
use openheim_core::{content::{Content, stamp}, creatures::{Missile, Temper}, inventory::Inventory, math::Rng, shape::{Opts, Prim, Shape, Surface, Vertex, trs}, sim::*, terrain::*};
use std::{collections::{HashMap, HashSet}, path::PathBuf, sync::Arc, time::SystemTime};
use web_time::Instant;

const GRASS_RANGE: f32 = 120.0;
/// Tiles closer than this get dense grass; trees closer than LEAF_RANGE get real leaves.
const GRASS_NEAR: f32 = 38.0;
const LEAF_RANGE: f32 = 78.0;
/// Past this, trees carry fewer, larger leaves.
const FULL_LEAVES: f32 = 24.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
/// The number counts changes to the ground, so that what is dug gets built again.
enum Job { Chunk(ChunkId, bool, u32), Grass(ChunkId, bool, u32) }
type Built = (Job, Vec<Vertex>, Vec<Vertex>);
type Order = (Arc<Terrain>, Job, Vec<[f32; 4]>);
fn build((terrain, job, covered): Order) -> Built {
    let (a, b) = match job {
        Job::Chunk(id, near, _) => { terrain.props(id); terrain.chunk_mesh(id, if near { 1 } else { 4 }) }
        Job::Grass(id, near, _) => (terrain.grass_mesh(id, near, &covered), vec![]),
    };
    (job, a, b)
}
/// Builds land and grass beside the game: on threads of its own, or in a browser a few at a time between two frames.
#[cfg(not(target_arch = "wasm32"))]
struct Workers { orders: std::sync::mpsc::Sender<Order>, built: std::sync::mpsc::Receiver<Built> }
#[cfg(not(target_arch = "wasm32"))]
impl Workers {
    fn new() -> Self {
        use std::sync::{Mutex, mpsc};
        let ((orders, inbox), (outbox, built)) = (mpsc::channel::<Order>(), mpsc::channel());
        let inbox = Arc::new(Mutex::new(inbox));
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(2).clamp(1, 8)) {
            let (inbox, outbox) = (inbox.clone(), outbox.clone());
            std::thread::spawn(move || loop {
                let Ok(order) = inbox.lock().unwrap().recv() else { return };
                if outbox.send(build(order)).is_err() { return; }
            });
        }
        Self { orders, built }
    }
    fn order(&mut self, o: Order) { self.orders.send(o).expect("workers alive"); }
    fn ready(&mut self) -> Vec<Built> { self.built.try_iter().collect() }
}
#[cfg(target_arch = "wasm32")]
struct Workers(std::collections::VecDeque<Order>);
#[cfg(target_arch = "wasm32")]
impl Workers {
    fn new() -> Self { Self(Default::default()) }
    fn order(&mut self, o: Order) { self.0.push_back(o); }
    fn ready(&mut self) -> Vec<Built> {
        let (start, mut done) = (Instant::now(), vec![]);
        while start.elapsed().as_millis() < 5 && let Some(o) = self.0.pop_front() { done.push(build(o)); }
        done
    }
}

struct Chunk { near: bool, revision: u32, land: Arc<Mesh>, water: Option<Arc<Mesh>> }
struct Chip { pos: Vec3, vel: Vec3, life: f32, spin: f32, size: f32, mesh: String }

pub struct Scene {
    pub view: i32, pub cam_yaw: f32, pub cam_pitch: f32, pub cam_dist: f32,
    chunks: HashMap<ChunkId, Chunk>, grass: HashMap<ChunkId, (bool, u32, Option<Arc<Mesh>>)>, plants: HashMap<String, (Arc<Mesh>, [Arc<Mesh>; 2])>, pending: HashSet<Job>, workers: Workers,
    /// Rectangles built over in each grass tile, as last requested.
    covered: HashMap<ChunkId, Vec<[f32; 4]>>,
    models: HashMap<String, Arc<Mesh>>, player: Character, /// Everyone else, by seat id.
    others: HashMap<u32, Character>, /// Travellers, by creature id.
    folk: HashMap<u32, Character>, /// Fires that flare up: where, how far, seconds left.
    flashes: Vec<(Vec3, f32, f32)>, skin: Arc<Skin>, herd: Herd,
    /// Bumped when models change, so icons can be redrawn.
    pub revision: u32, chips: Vec<Chip>, rng: Rng, /// How far each door stands open, 0..1.
    doors: HashMap<u32, f32>, shake: f32, dir: PathBuf, stamp: Option<SystemTime>, checked: Instant,
}

impl Scene {
    pub fn new(gpu: &mut Gpu, content: &Content, dir: PathBuf, view: i32) -> Result<Self, String> {
        let mut s = Self { view, cam_yaw: 0.0, cam_pitch: 0.22, cam_dist: 5.2, chunks: HashMap::new(), grass: HashMap::new(), plants: HashMap::new(), pending: HashSet::new(), workers: Workers::new(), covered: HashMap::new(), models: HashMap::new(), player: Character::new(&content.bodies["keeper"])?, others: HashMap::new(), folk: HashMap::new(), flashes: vec![], skin: gpu.skin(&content.bodies["keeper"].build()), herd: Herd::new(gpu, content), revision: 0, chips: vec![], rng: Rng::new(5), doors: HashMap::new(), shake: 0.0, stamp: stamp(&dir), dir, checked: Instant::now() };
        s.build_models(gpu, content);
        Ok(s)
    }

    fn build_models(&mut self, gpu: &mut Gpu, content: &Content) {
        self.plants = content.props.iter().filter(|(id, d)| d.tree.is_some() || *id == "berrybush").filter_map(|(id, _)| { let (wood, leaves) = Shape::foliage(content.models.get(&format!("prop/{id}"))?); Some((id.clone(), (gpu.mesh(&wood, true)?, [gpu.thin_mesh(&leaves, true)?, gpu.thin_mesh(&Shape::sparse(&leaves), true)?]))) }).collect();
        self.models = content.models.iter().filter_map(|(id, m)| Some((id.clone(), gpu.mesh(&if id.strip_prefix("prop/").is_some_and(|k| self.plants.contains_key(k)) { Shape::distant(m) } else { Shape::build(m) }, true)?))).collect();
        // The bow in hand is drawn without its string, which bends; the string is a unit rod stretched between two points.
        for id in content.items.iter().filter(|(_, d)| d.ammo.is_some()).map(|(id, _)| id) {
            let stave: Vec<Prim> = content.models[&format!("item/{id}")].iter().filter(|p| !is_string(p)).cloned().collect();
            self.models.extend(gpu.mesh(&Shape::build(&stave), true).map(|m| (format!("held/{id}"), m)));
        }
        for id in content.pieces.iter().filter(|(_, d)| d.crop.is_some()).map(|(id, _)| id) {
            let whole: Vec<Prim> = content.models["piece/planter"].iter().chain(&content.models[&format!("piece/{id}")]).cloned().collect();
            self.models.extend(gpu.mesh(&Shape::build(&whole), true).map(|m| (format!("held/{id}"), m)));
        }
        let flake = Prim::Cyl { r0: 0.5, r1: 0.1, h: 0.6, seg: 4, color: 0xffffff, cap: None, open: false, o: Opts::default() };
        self.models.extend(gpu.mesh(&Shape::build(&[flake]), false).map(|m| ("fx/flake".into(), m)));
        let rod = Prim::Cyl { r0: 0.0035, r1: 0.0035, h: 1.0, seg: 5, color: 0xd9cfae, cap: None, open: true, o: Opts::default() };
        self.models.extend(gpu.mesh(&Shape::build(&[rod]), false).map(|m| ("held/string".into(), m)));
        self.models.extend(gpu.mesh(&wave(), false).map(|m| ("fx/wave".into(), m)));
        self.revision += 1;
    }

    /// Pick up edited content files. A broken file is reported and the old content stays.
    pub fn hot_reload(&mut self, gpu: &mut Gpu, sim: &mut Sim) {
        if self.checked.elapsed().as_millis() < 500 { return; }
        self.checked = Instant::now();
        let now = stamp(&self.dir);
        if now == self.stamp { return; }
        self.stamp = now;
        let started = Instant::now();
        match Content::load(&self.dir).and_then(|c| self.adopt(gpu, &c).map(|()| c)) {
            Ok(c) => { sim.reload(Arc::new(c)); println!("content reloaded in {:.1} ms", started.elapsed().as_secs_f32() * 1000.0); }
            Err(e) => eprintln!("content not reloaded: {e}"),
        }
    }
    /// Show everything with other models.
    pub fn adopt(&mut self, gpu: &mut Gpu, c: &Content) -> Result<(), String> {
        self.player = Character::new(&c.bodies["keeper"])?;
        self.others.clear();
        self.folk.clear();
        self.skin = gpu.skin(&c.bodies["keeper"].build());
        self.herd.reload(gpu, c);
        self.build_models(gpu, c);
        Ok(())
    }

    /// Request missing chunks and upload finished ones. Returns how many are still being built.
    pub fn stream(&mut self, gpu: &mut Gpu, sim: &Sim) -> usize {
        for (job, a, b) in self.workers.ready() {
            self.pending.remove(&job);
            match job {
                Job::Chunk(id, near, revision) => if let Some(land) = gpu.mesh(&a, true) { let water = gpu.mesh(&b, false); self.chunks.insert(id, Chunk { near, revision, land, water }); },
                Job::Grass(id, near, revision) => { let mesh = gpu.thin_mesh(&a, false); self.grass.insert(id, (near, revision, mesh)); }
            }
        }
        let pos = sim.player.pos;
        let (cx, cz) = chunk_of(f64::from(pos.x), f64::from(pos.z));
        let ring = |id: &ChunkId| (id.0 - cx).abs().max((id.1 - cz).abs());
        let grass_distance = |id: &ChunkId| pos.xz().distance((glam::Vec2::new(id.0 as f32, id.1 as f32) + 0.5) * GRASS as f32);
        let mut wanted = Vec::new();
        for z in cz - self.view..=cz + self.view { for x in cx - self.view..=cx + self.view {
            let near = ring(&(x, z)) <= 1;
            let revision = sim.terrain.revision((x, z));
            if self.chunks.get(&(x, z)).is_none_or(|c| near && !c.near || c.revision != revision) { wanted.push((ring(&(x, z)), Job::Chunk((x, z), near, revision))); }
        } }
        let bare = sim.building.bare(&|p| sim.ground(p));
        let inside = |id: &ChunkId| { let (x, z, g) = (id.0 as f32 * GRASS as f32, id.1 as f32 * GRASS as f32, GRASS as f32); bare.iter().filter(|b| b[0] < x + g && b[2] > x && b[1] < z + g && b[3] > z).copied().collect::<Vec<_>>() };
        let (gx, gz) = ((pos.x / GRASS as f32).floor() as i32, (pos.z / GRASS as f32).floor() as i32);
        for z in gz - 4..=gz + 4 { for x in gx - 4..=gx + 4 {
            let d = grass_distance(&(x, z));
            // A little slack keeps tiles from flipping back and forth at the border.
            let revision = sim.terrain.revision(chunk_of(f64::from(x) * GRASS + 1.0, f64::from(z) * GRASS + 1.0));
            let stale = match self.grass.get(&(x, z)) { None => true, Some((_, r, _)) if *r != revision => true, Some((true, ..)) => d > GRASS_NEAR + 14.0, Some((false, ..)) => d < GRASS_NEAR } || (!bare.is_empty() || !self.covered.is_empty()) && self.covered.get(&(x, z)).map_or(&[][..], Vec::as_slice) != inside(&(x, z));
            if d < GRASS_RANGE && stale { wanted.push((1, Job::Grass((x, z), d < GRASS_NEAR + 7.0, revision))); }
        } }
        wanted.sort_by_key(|w| w.0);
        for (_, job) in wanted { if self.pending.insert(job) {
            let covered = match job { Job::Grass(id, ..) => { let c = inside(&id); if c.is_empty() { self.covered.remove(&id); } else { self.covered.insert(id, c.clone()); } c } Job::Chunk(..) => vec![] };
            self.workers.order((sim.terrain.clone(), job, covered));
        } }
        let keep = self.view + 1;
        self.chunks.retain(|id, _| ring(id) <= keep);
        self.grass.retain(|id, _| grass_distance(id) < GRASS_RANGE + 30.0);
        self.pending.len()
    }

    #[cfg(not(target_arch = "wasm32"))]
    /// A lone model on bare ground, for the `--model` previewer. Returns the frame and the model's size.
    pub fn exhibit(&self, gpu: &mut Gpu, sim: &Sim, id: &str, turn: f32) -> Result<(Frame, f32), String> {
        let (mut f, at) = (Frame::default(), sim.player.pos);
        for c in self.chunks.values() { f.draw_as(&c.land, Mat4::IDENTITY, Surface::Ground); }
        let place = trs(at, Vec3::Y * turn, Vec3::ONE);
        if let Some(name) = id.strip_prefix("body/") {
            let body = sim.content.bodies.get(name).ok_or_else(|| format!("no bodies/{name}.json"))?;
            let verts = body.build();
            f.body(&gpu.skin(&verts), vec![place; body.bones.len()], Look { mud: if name == "keeper" { 1.0 } else { MUD }, ..Look::default() });
            return Ok((f, verts.iter().map(|v| v.pos.length()).fold(0.1, f32::max)));
        }
        let mesh = self.models.get(id).ok_or_else(|| format!("no models/{id}.json"))?;
        let size = Shape::build(&sim.content.models[id]).iter().map(|v| v.pos.length()).fold(0.1, f32::max);
        match id.strip_prefix("prop/") { Some(kind) => self.draw_prop(&mut f, kind, place, 0.0), None => f.draw(mesh, if id.starts_with("item/") { trs(at + Vec3::Y * size, Vec3::Y * turn, Vec3::ONE) } else { place }) }
        // The keeper stands by for scale next to anything big.
        if size > 1.0 { f.body(&self.skin, self.player.joints.iter().map(|m| trs(Vec3::new(size * 0.8 + 0.8, 0.0, 0.0), Vec3::ZERO, Vec3::ONE) * *m), Look::default()); }
        Ok((f, size))
    }

    pub fn icons(&self, gpu: &mut Gpu, content: &Content) -> HashMap<String, egui::TextureId> {
        let items = content.items.iter().map(|(id, d)| {
            let long = d.equip.as_deref() == Some("hand") && d.throws.is_none() || id == "arrow";
            let turn = if long { trs(Vec3::ZERO, Vec3::new(0.0, 0.0, -0.75), Vec3::ONE) * trs(Vec3::ZERO, Vec3::Y * 1.25, Vec3::ONE) } else { trs(Vec3::ZERO, Vec3::new(0.5, 0.0, 0.0), Vec3::ONE) * trs(Vec3::ZERO, Vec3::Y * 0.6, Vec3::ONE) };
            (id.clone(), format!("item/{id}"), turn)
        });
        let pieces = content.pieces.keys().map(|id| {
            let turn = trs(Vec3::ZERO, Vec3::new(0.45, 0.0, 0.0), Vec3::ONE) * trs(Vec3::ZERO, Vec3::Y * -0.6, Vec3::ONE);
            (format!("piece/{id}"), if content.pieces[id].crop.is_some() { format!("held/{id}") } else { format!("piece/{id}") }, turn)
        });
        items.chain(pieces).filter_map(|(name, model, turn)| Some((name, gpu.icon(self.models.get(&model)?, turn)))).collect()
    }

    pub fn react(&mut self, sim: &mut Sim, dt: f32) {
        let me = sim.player.pos;
        for e in std::mem::take(&mut sim.events) {
            // What others do far away does not shake our screen.
            let (before, felt) = (self.shake, e.place().map_or(1.0, |at| (1.3 - at.distance(me) / 25.0).clamp(0.0, 1.0)));
            match e {
            Event::Chop { at } => { self.shake = 0.06; self.spray(at, 7, 3.5); }
            Event::TreeLanded { from, to } => { self.shake = 0.35; for i in 1..6 { self.spray(from.lerp(to, i as f32 / 5.0) + Vec3::Y * 0.4, 4, 4.0); } }
            Event::Hurt(_) => { self.shake = 0.3; self.player.hurt(1.0); }
            Event::Blocked { perfect } => {
                self.shake = 0.1; self.player.hurt(0.35);
                let at = sim.player.pos + Vec3::new(forward(sim.player.yaw).x * 0.6, 1.3, forward(sim.player.yaw).y * 0.6);
                self.chips("item/wood", at, 5, 2.6, 0.12); if perfect { self.chips("item/resin", at, 12, 4.5, 0.1); }
            }
            Event::HitCreature { at, amount } => {
                self.shake = self.shake.max(0.035 + (amount * 0.0012).min(0.05));
                let kind = sim.creatures.iter().min_by(|a, b| a.pos.distance(at).total_cmp(&b.pos.distance(at))).map(|c| c.kind.as_str());
                let (mesh, size) = match kind { Some("wooldrop") => ("item/tuft", 0.34), Some("shardling") => ("item/skyglass", 0.22), Some("toller" | "beacon") => ("item/stone", 0.4), Some("palehound" | "fogelk") => ("item/hide", 0.16), Some("rimehorn") => ("item/tuft", 0.3), Some("mirehulk") => ("item/peat", 0.3), Some("cinderling" | "ashkite") => ("item/ember", 0.18), Some("fenwick") => ("item/reed", 0.18), Some("shellback") => ("item/shell", 0.18), _ => ("item/wood", 0.18) };
                self.chips(mesh, at, 6 + (amount * 0.12) as usize, 3.2, size);
            }
            Event::Killed { kind, at } => {
                let (mesh, n, size) = match kind.as_str() { "wooldrop" => ("item/tuft", 14, 0.4), "shardling" => ("item/skyglass", 16, 0.3), "toller" | "beacon" => ("item/stone", 40, 0.8), "mirehulk" => ("item/peat", 26, 0.45), "cinderling" => ("item/ember", 20, 0.25), _ => ("item/wood", 14, 0.22) };
                if sim.content.creatures.get(&kind).is_some_and(|d| d.temper == Temper::Boss) { self.shake = 0.6; }
                self.chips(mesh, at + Vec3::Y * 0.6, n, 4.2, size);
            }
            Event::Stomp { at } => {
                self.shake = self.shake.max(0.55 * (1.0 - at.distance(sim.player.pos) / 40.0).max(0.0));
                for i in 0..14 { let (s, c) = (i as f32 * 0.449).sin_cos(); let p = at + Vec3::new(s, 0.0, c) * 1.9; let y = sim.ground(p); self.chips("item/stone", Vec3::new(p.x, y + 0.15, p.z), 2, 4.2, 0.35); }
            }
            Event::Gathered { .. } => self.player.pick_up(),
            Event::Dug { at, .. } => { self.shake = 0.03; self.chips("item/soil", at + Vec3::Y * 0.2, 9, 3.0, 0.3); }
            Event::Split { at } => { self.shake = 0.12; self.spray(at + Vec3::Y * 0.3, 16, 3.8); }
            Event::Smashed { at } => { self.shake = 0.05; self.chips("item/clay", at + Vec3::Y * 0.4, 10, 3.2, 0.22); }
            Event::Spat { at } => self.chips("item/peat", at, 4, 1.6, 0.1),
            Event::Blast { at, r } => {
                self.shake = 0.7;
                self.flashes.push((at, r, 0.55));
                self.chips("item/ember", at, 26, 7.5, 0.35); self.chips("item/soil", at, 22, 7.0, 0.45); self.chips("item/stone", at, 8, 6.0, 0.3);
            }
            Event::WrongTool { .. } => self.shake = 0.05,
            Event::Built { at } => { self.shake = 0.04; self.spray(at + Vec3::Y * 0.3, 5, 2.0); }
            Event::Dismantled { at } => self.spray(at + Vec3::Y * 0.5, 8, 2.6),
            Event::Collapsed { at, n } => { self.shake = 0.3; self.spray(at + Vec3::Y * 0.8, (n * 5).min(40), 4.0); }
            _ => {}
            }
            if felt < 1.0 { self.shake = before.max(self.shake * felt); }
        }
        self.player.update(sim, Vec2::new(self.cam_yaw, self.cam_pitch), dt);
        self.others.retain(|id, _| sim.others.iter().any(|s| s.id == *id));
        for seat in 1..=sim.others.len() {
            let id = sim.others[seat - 1].id;
            if !self.others.contains_key(&id) && let Ok(c) = Character::new(&sim.content.bodies["keeper"]) { self.others.insert(id, c); }
            let Some(c) = self.others.get_mut(&id) else { continue };
            sim.seated(seat, |s| c.update(s, Vec2::new(s.player.yaw, 0.1), dt));
        }
        // Travellers walk like people: they borrow a seat while their pose is worked out.
        let folk: Vec<(u32, String, Player)> = sim.creatures.iter().filter(|c| sim.content.creatures.get(&c.kind).is_some_and(|d| d.temper == Temper::Folk)).map(|c| {
            let mut p = sim.fresh_seat("").player;
            let f = forward(c.yaw) * c.pace * 4.3;
            (p.pos, p.yaw, p.pace, p.gait, p.vel) = (c.pos, c.yaw, c.pace, c.gait, Vec3::new(f.x, 0.0, f.y));
            (c.id, c.kind.clone(), p)
        }).collect();
        self.folk.retain(|id, _| folk.iter().any(|f| f.0 == *id));
        for (id, kind, p) in folk {
            if !self.folk.contains_key(&id) && let Ok(c) = Character::new(&sim.content.bodies[&kind]) { self.folk.insert(id, c); }
            let Some(c) = self.folk.get_mut(&id) else { continue };
            // They look at whoever is close.
            let to = sim.player.pos - p.pos;
            let look = if to.length() < 9.0 { to.x.atan2(to.z) } else { p.yaw };
            let mut seat = sim.fresh_seat("");
            seat.player = p;
            sim.others.push(seat);
            let last = sim.others.len();
            sim.seated(last, |s| c.update(s, Vec2::new(look, 0.1), dt));
            sim.others.pop();
        }
        for f in &mut self.flashes { f.2 -= dt; }
        self.flashes.retain(|f| f.2 > 0.0);
        self.herd.update(sim, dt);
        for p in &sim.building.list { if sim.content.pieces[&p.kind].leaf.is_some() { let d = self.doors.entry(p.id).or_default(); *d += (f32::from(u8::from(p.open)) - *d) * (1.0 - (-dt * 9.0).exp()); } }
        self.shake *= (-dt * 6.0).exp();
        for c in &mut self.chips { c.life -= dt; c.vel.y -= 9.0 * dt; c.pos += c.vel * dt; c.spin += dt * 9.0; }
        self.chips.retain(|c| c.life > 0.0);
    }
    fn spray(&mut self, at: Vec3, n: usize, speed: f32) { self.chips("item/wood", at, n, speed, 0.18); }
    fn chips(&mut self, mesh: &str, at: Vec3, n: usize, speed: f32, size: f32) {
        for _ in 0..n { let r = &mut self.rng; let vel = Vec3::new(r.range(-0.5, 0.5), r.range(0.2, 0.9), r.range(-0.5, 0.5)) * speed; let life = r.range(0.4, 0.8); self.chips.push(Chip { pos: at, vel, life, spin: r.range(0.0, 6.0), size: size * r.range(0.6, 1.3), mesh: mesh.into() }); }
    }

    pub fn camera(&mut self, sim: &Sim) -> Camera {
        let (f, p) = (forward(self.cam_yaw), self.cam_pitch);
        let dir = Vec3::new(f.x * p.cos(), -p.sin(), f.y * p.cos());
        let look = sim.player.pos + Vec3::new(-f.y * 0.35, 1.65, f.x * 0.35);
        let solid: Vec<(Vec3, f32, f32)> = sim.props_near(look, self.cam_dist + 2.5).iter().filter_map(|p| { let d = &sim.content.props[&p.kind]; (d.radius > 0.0).then(|| (p.pos, d.radius * p.scale * 0.85 + 0.15, d.tree.map_or(1.3, |t| t * 0.7) * p.scale)) }).collect();
        let blocked = |q: Vec3| q.y < sim.ground(q) + 0.25 || sim.building.at(&sim.content, q).is_some() || solid.iter().any(|(at, r, h)| q.xz().distance(at.xz()) < *r && q.y < at.y + h);
        let mut d = 0.4;
        while d < self.cam_dist { let q = look - dir * (d + 0.2); if blocked(q) { break; } d += 0.15; }
        let mut j = || self.rng.range(-0.5, 0.5) * self.shake;
        let mut eye = look - dir * d + Vec3::new(j(), j(), j());
        eye.y = eye.y.max(0.25);
        Camera { eye, dir, fov: 1.0 + (sim.player.pace - 1.0).clamp(0.0, 0.5) * 0.12 }
    }

    fn draw_prop(&self, f: &mut Frame, kind: &str, at: Mat4, away: f32) {
        if let Some((wood, leaves)) = self.plants.get(kind).filter(|_| away < LEAF_RANGE) { f.draw_as(wood, at, Surface::Bark); f.draw(&leaves[usize::from(away > FULL_LEAVES)], at); return; }
        let surface = match kind { "boulder" | "column" | "pebble" | "flintstone" => Surface::Rock, _ if self.plants.contains_key(kind) => Surface::Bark, _ => Surface::Plain };
        if let Some(m) = self.models.get(&format!("prop/{kind}")) { f.draw_as(m, at, surface); }
    }

    fn draw_building(&self, f: &mut Frame, sim: &Sim, night: f32) {
        let building = sim.is_building();
        for p in &sim.building.list {
            let def = &sim.content.pieces[&p.kind];
            let Some(mesh) = self.models.get(&(if def.crop.is_some() { "piece/planter".into() } else { format!("piece/{}", p.kind) })) else { continue };
            // While building, colour shows how well each piece is held up.
            let tint = if !building { Vec3::ONE } else {
                let c = match p.support { s if s > 0.8 => Vec3::new(0.8, 1.05, 1.2), s if s > 0.5 => Vec3::new(0.9, 1.2, 0.8), s if s > 0.35 => Vec3::new(1.4, 1.05, 0.55), _ => Vec3::new(1.6, 0.6, 0.45) };
                if sim.build.target == Some(p.id) { c * 1.35 } else { c }
            };
            let at = trs(p.pos, Vec3::Y * p.yaw, Vec3::ONE);
            f.draw_tinted(mesh, at, tint, false);
            // A crop has a model of its own that grows out of the planter.
            if def.crop.is_some() && let Some(m) = self.models.get(&format!("piece/{}", p.kind)) {
                let k = 0.15 + 0.85 * sim.growth(p);
                f.draw_tinted(m, at * trs(Vec3::Y * 0.3 * (1.0 - k), Vec3::ZERO, Vec3::new(1.0, k, 1.0)), tint, false);
            }
            if let (Some(hinge), Some(leaf)) = (def.leaf, self.models.get(&format!("piece/{}-leaf", p.kind))) { f.draw_tinted(leaf, at * trs(hinge, Vec3::Y * self.doors.get(&p.id).copied().unwrap_or(0.0) * 1.75, Vec3::ONE), tint, false); }
            let t = sim.time + p.id as f32 * 1.7;
            let flicker = 1.0 + (t * 11.0).sin() * 0.06 + (t * 17.3).sin() * 0.05;
            if def.fire {
                let high = p.kind == "kiln";
                let up = if p.kind == "brazier" { 0.78 } else { 0.0 };
                f.light(p.world(if high { Vec3::new(0.0, 0.6, 1.2) } else { Vec3::Y * (0.8 + up) }), 10.0, Vec3::new(1.5, 0.66, 0.22) * flicker * (0.35 + 0.75 * night));
                if let Some(flame) = self.models.get("piece/flame") {
                    let spots: &[(Vec3, f32)] = if high { &[(Vec3::new(0.0, 0.05, 0.74), 0.8), (Vec3::new(0.12, 0.05, 0.66), 0.6), (Vec3::new(-0.13, 0.05, 0.68), 0.65)] } else { &[(Vec3::new(0.0, 0.16, 0.0), 1.0), (Vec3::new(0.16, 0.14, 0.1), 0.6), (Vec3::new(-0.15, 0.14, 0.08), 0.68), (Vec3::new(0.02, 0.14, -0.17), 0.55)] };
                    for (k, (o, size)) in spots.iter().enumerate() {
                        let w = t * 9.0 + k as f32 * 2.1;
                        f.draw(flame, at * trs(*o + Vec3::Y * up, Vec3::new(w.sin() * 0.12, w * 0.3, (w * 0.8).cos() * 0.12), Vec3::new(size * (1.0 + 0.1 * (w * 1.3).cos()), size * (1.0 + 0.24 * w.sin()), size * (1.0 + 0.1 * (w * 1.7).sin()))));
                    }
                }
            }
            if def.lamp { f.light(p.world(Vec3::new(0.0, 2.0, 0.45)), 13.0, Vec3::new(0.95, 0.56, 0.22) * flicker * (0.25 + 0.95 * night)); }
        }
        if let (Some(g), Some(mesh)) = (&sim.build.ghost, self.models.get(&format!("held/{}", sim.build.kind)).or_else(|| self.models.get(&format!("piece/{}", sim.build.kind)))) {
            let tint = if g.refusal.is_none() { Vec3::new(2.6, 6.5, 6.2) } else { Vec3::new(8.0, 1.3, 1.0) };
            let at = trs(g.pos, Vec3::Y * sim.build.yaw, Vec3::splat(1.004));
            f.draw_tinted(mesh, at, tint, true);
            if let (Some(hinge), Some(leaf)) = (sim.content.pieces[&sim.build.kind].leaf, self.models.get(&format!("piece/{}-leaf", sim.build.kind))) { f.draw_tinted(leaf, at * trs(hinge, Vec3::ZERO, Vec3::ONE), tint, true); }
        }
    }

    fn draw_combat(&self, f: &mut Frame, sim: &Sim, cam: &Camera) {
        self.herd.draw(f, sim, cam.eye);
        // A shock wave is a chain of short dust banks laid around its circle.
        if let Some(m) = self.models.get("fx/wave") {
            for r in &sim.rings {
                let n = (r.r * 5.0).clamp(18.0, 110.0) as usize;
                let width = std::f32::consts::TAU * r.r / n as f32;
                let fade = 1.0 / (1.0 + r.r * 0.03);
                let hot = Vec3::new(3.4, 1.45, 0.42) * fade * if r.hit.contains(&sim.id) { 0.45 } else { 1.0 };
                for i in 0..n {
                    let a = i as f32 / n as f32 * std::f32::consts::TAU;
                    let mut at = r.pos + Vec3::new(a.sin(), 0.0, a.cos()) * r.r;
                    at.y = sim.ground(at) - 0.06;
                    let tall = 1.15 + 0.35 * (a * 7.0 + sim.time * 5.0).sin() * (a * 13.0 - sim.time * 3.0).cos();
                    f.dust(m, trs(at, Vec3::Y * a, Vec3::new(width * 1.1, tall, 1.0)), hot);
                }
                for i in 0..4 { let a = i as f32 * 1.571 + 0.4; f.light(r.pos + Vec3::new(a.sin() * r.r, 0.5, a.cos() * r.r), 6.0, Vec3::new(1.3, 0.55, 0.16) * fade); }
            }
        }
        for a in &sim.arrows {
            let spin = Vec3::new(sim.time * 9.0, sim.time * 5.0, 0.0);
            let (id, at) = match a.kind {
                Missile::Arrow | Missile::FireArrow => ("item/arrow", Mat4::from_rotation_translation(along(a.vel), a.pos)),
                Missile::Spit => ("item/peat", trs(a.pos, spin, Vec3::splat(0.7))),
                Missile::Ember => ("item/ember", trs(a.pos, spin, Vec3::splat(0.8))),
                Missile::Firepot => ("item/firepot", trs(a.pos, spin, Vec3::splat(0.9))),
            };
            if let Some(m) = self.models.get(id) { f.draw(m, at); }
            match a.kind { Missile::Spit => f.light(a.pos, 4.0, Vec3::new(0.25, 0.6, 0.28)), Missile::Ember | Missile::Firepot | Missile::FireArrow if !a.stuck => f.light(a.pos, 6.0, Vec3::new(1.5, 0.6, 0.18)), _ => {} }
        }
        for c in sim.creatures.iter().filter(|c| c.burn > 0.0 && c.alive()) {
            let Some(d) = sim.content.creatures.get(&c.kind) else { continue };
            for k in 0..3 { let a = k as f32 * 2.1 + c.seed; self.flame(f, sim.time + a, c.pos + Vec3::new(a.sin() * d.radius * 0.6, d.height * (0.35 + 0.15 * k as f32), a.cos() * d.radius * 0.6), 0.8 + d.radius * 0.4); }
            f.light(c.pos + Vec3::Y * d.height * 0.6, 6.0, Vec3::new(1.4, 0.55, 0.16));
        }
        for (at, r, left) in &self.flashes {
            let k = left / 0.55;
            f.light(*at + Vec3::Y * 0.8, r * 5.0, Vec3::new(6.0, 2.6, 0.8) * k);
            let grown = r * (1.0 - k * k * 0.8);
            let h = |i: i32, n: i32| openheim_core::math::hash2(i, n, (at.x * 10.0) as i32) as f32;
            for i in 0..22 {
                let (a, far, up) = (h(i, 1) * 6.28, h(i, 2).sqrt() * grown * 0.7, h(i, 3));
                self.flame(f, sim.time + a, *at + Vec3::new(a.sin() * far, up * grown * 0.6 * (1.3 - k) - 0.2, a.cos() * far), (0.8 + (1.0 - far / grown) * 2.4) * k.powf(0.6));
            }
            if let Some(m) = self.models.get("fx/wave") {
                for i in 0..40 {
                    let a = i as f32 * 0.157;
                    let mut p = *at + Vec3::new(a.sin(), 0.0, a.cos()) * grown * 1.3;
                    p.y = sim.ground(p) - 0.05;
                    f.dust(m, trs(p, Vec3::Y * a, Vec3::new(grown * 0.24, 0.9 * k, 1.2)), Vec3::new(1.0, 0.6, 0.3) * k);
                }
            }
        }
        for c in &sim.creatures {
            let (Some(body), Some(skin)) = (self.folk.get(&c.id), self.herd.skin(&c.kind)) else { continue };
            f.body(skin, body.joints.iter().copied(), Look { tint: Vec3::ONE, ..Look::default() });
            f.cloth.extend(body.cloak());
            f.light(c.pos + Vec3::Y * 1.1, 7.0, Vec3::new(1.0, 0.66, 0.34) * 0.35);
        }
    }

    fn flame(&self, f: &mut Frame, w: f32, at: Vec3, size: f32) {
        let w = w * 9.0;
        if let Some(m) = self.models.get("piece/flame") { f.draw(m, trs(at, Vec3::new(w.sin() * 0.12, w * 0.3, (w * 0.8).cos() * 0.12), Vec3::new(size, size * (1.0 + 0.24 * w.sin()), size))); }
    }

    /// Rings of small stones show where the shovel will bite.
    fn draw_spade(&self, f: &mut Frame, sim: &Sim, cam: &Camera) {
        let Some(m) = self.models.get("fx/flake").filter(|_| sim.is_digging()) else { return };
        let at = sim.dig_spot(Some((cam.eye, cam.dir)));
        let tint = if sim.may_dig(at).is_some() { Vec3::new(3.0, 0.5, 0.4) } else { Vec3::new(2.4, 1.9, 1.0) };
        for i in 0..18 {
            let a = i as f32 * std::f32::consts::TAU / 18.0;
            let p = at + Vec3::new(a.sin(), 0.0, a.cos()) * 1.25;
            f.draw_tinted(m, trs(Vec3::new(p.x, sim.ground(p) + 0.03, p.z), Vec3::Y * a, Vec3::new(0.07, 0.07, 0.07)), tint, false);
        }
    }

    /// Snow, ash and lights over the marsh, depending on where the player is.
    fn draw_air(&self, f: &mut Frame, sim: &Sim, night: f32) {
        let me = sim.player.pos;
        let [fen, rime, ash] = sim.terrain.regions(f64::from(me.x), f64::from(me.z)).map(|v| v as f32);
        let h = |i: i32, k: i32| openheim_core::math::hash2(i, k, 78) as f32;
        let wrap = |v: f32, c: f32, w: f32| c + (v - c + w).rem_euclid(w * 2.0) - w;
        let t = sim.time;
        if let Some(m) = self.models.get("fx/flake") {
            for (much, n, fall, wind, size, tint) in [(rime, 420, 1.5, 1.7, 0.05, Vec3::splat(1.15)), (ash, 200, 0.45, 0.8, 0.03, Vec3::new(0.34, 0.31, 0.3))] {
                for i in 0..(much * n as f32) as i32 {
                    let p = Vec3::new(wrap(h(i, 1) * 40.0 + t * wind + (t * 0.8 + h(i, 4) * 9.0).sin(), me.x, 14.0), wrap(h(i, 2) * 40.0 - t * fall * (0.7 + 0.6 * h(i, 5)), me.y + 3.5, 5.5), wrap(h(i, 3) * 40.0 + t * wind * 0.4, me.z, 14.0));
                    f.draw_tinted(m, trs(p, Vec3::new(t * 2.0 + h(i, 6) * 6.0, t, 0.0), Vec3::splat(size * (0.6 + h(i, 7)))), tint, false);
                }
            }
        }
        if let Some(m) = self.models.get("item/ember") {
            for i in 0..(ash * 26.0) as i32 {
                let p = Vec3::new(wrap(h(i, 1) * 40.0 + t * 0.9, me.x, 13.0), me.y + (h(i, 2) * 7.0 + t * 0.7).rem_euclid(7.0), wrap(h(i, 3) * 40.0 + (t + h(i, 4) * 9.0).sin(), me.z, 13.0));
                f.draw(m, trs(p, Vec3::splat(t + h(i, 5) * 6.0), Vec3::splat(0.07)));
            }
        }
        // Lights that wander over the pools.
        if let Some(m) = self.models.get("fx/flake") {
            for i in 0..(fen * 16.0) as i32 {
                let (x, z) = (wrap(h(i, 1) * 60.0 + (t * 0.13 + h(i, 4) * 9.0).sin() * 5.0, me.x, 20.0), wrap(h(i, 2) * 60.0 + (t * 0.11 + h(i, 5) * 9.0).cos() * 5.0, me.z, 20.0));
                let p = Vec3::new(x, sim.ground(Vec3::new(x, 0.0, z)).max(0.0) + 0.8 + (t * 0.7 + h(i, 6) * 9.0).sin() * 0.5, z);
                let glow = (0.35 + 0.65 * night) * (0.5 + 0.5 * (t * 1.1 + h(i, 7) * 20.0).sin());
                f.draw_tinted(m, trs(p, Vec3::splat(t), Vec3::splat(0.05)), Vec3::new(1.5, 4.0, 1.7) * glow, true);
                if i < 5 { f.light(p, 6.0, Vec3::new(0.16, 0.5, 0.2) * glow); }
            }
        }
    }

    /// A keeper with cloak, sail, lantern and whatever they carry.
    #[allow(clippy::too_many_arguments)]
    fn draw_keeper(&self, f: &mut Frame, sim: &Sim, body: &Character, p: &Player, bag: &Inventory, selected: usize, look: Look, night: f32) {
        f.body(&self.skin, body.joints.iter().copied(), look);
        let (chest, open) = body.sail();
        if open > 0.05 && let Some(m) = self.models.get("piece/sail") { f.draw(m, chest * trs(Vec3::new(0.0, 1.38, -0.05), Vec3::X * (sim.time * 7.0).sin() * 0.03, Vec3::new(open, 0.6 + 0.4 * open, open))); }
        f.cloth.extend(body.cloak());
        self.draw_held(f, sim, body, p, bag, selected);
        // The lantern hangs at the left hip.
        let (lamp, ahead, left) = (0.1 + night * 0.55, forward(p.yaw) * 0.35, forward(p.yaw + 1.57) * 0.4);
        f.light(p.pos + Vec3::new(ahead.x + left.x, 1.0, ahead.y + left.y), 11.0, Vec3::new(1.25, 0.82, 0.42) * lamp);
    }

    fn draw_held(&self, f: &mut Frame, sim: &Sim, body: &Character, p: &Player, bag: &Inventory, selected: usize) {
        let block = |i: &str| sim.content.items.get(i).and_then(|d| d.block);
        let shield = bag.slots.iter().flatten().filter_map(|s| Some((block(&s.item)?, &s.item))).max_by(|a, b| a.0.total_cmp(&b.0));
        if let (Some(at), Some((_, item))) = (body.shield, shield) && let Some(m) = self.models.get(&format!("item/{item}")) { f.draw(m, at); }
        let Some(item) = sim.in_hand(bag, selected).filter(|_| !p.gliding && !p.swimming) else { return };
        let hand = body.hand;
        if sim.content.items[item].ammo.is_none() { if let Some(m) = self.models.get(&format!("item/{item}")) { f.draw(m, hand); } return; }
        if let Some(m) = self.models.get(&format!("held/{item}")) { f.draw(m, hand); }
        let nock = body.nock.unwrap_or(hand.transform_point3(Vec3::new(0.0, 0.0, -0.215)));
        if let Some(m) = self.models.get("held/string") {
            for y in [0.7, -0.7] {
                let tip = hand.transform_point3(Vec3::new(0.0, y, -0.205));
                f.draw(m, Mat4::from_scale_rotation_translation(Vec3::new(1.0, tip.distance(nock), 1.0), along(tip - nock), nock));
            }
        }
        if let (Some(_), Some(m)) = (body.nock, self.models.get("item/arrow")) {
            let to = (hand.transform_point3(Vec3::new(-0.02, 0.03, 0.0)) - nock).normalize_or(Vec3::Z);
            f.draw(m, Mat4::from_rotation_translation(along(to), nock + to * 0.36));
        }
    }

    pub fn draw(&self, sim: &Sim, cam: &Camera, night: f32) -> Frame {
        let mut f = Frame::default();
        for (id, c) in &self.chunks {
            f.draw_as(&c.land, Mat4::IDENTITY, Surface::Ground);
            if let Some(w) = &c.water { f.water(w); }
            let far = ((glam::Vec2::new(id.0 as f32, id.1 as f32) + 0.5) * CHUNK as f32).distance(cam.eye.xz()) > 150.0;
            for p in sim.terrain.props(*id).iter() {
                let def = &sim.content.props[&p.kind];
                if far && def.tree.is_none() && !matches!(p.kind.as_str(), "column" | "icespire" | "ruinlamp" | "ruinwall") { continue; }
                if sim.gone.contains(&p.id) {
                    if !far && sim.stumps.contains(&p.id) { self.draw_prop(&mut f, "stump", trs(p.pos, Vec3::Y * p.yaw, Vec3::splat(def.radius * p.scale / 0.4)), 0.0); }
                    continue;
                }
                if def.vent.is_some() && !far && sim.venting(p) {
                    for k in 0..4 { self.flame(&mut f, sim.time + k as f32 * 1.3 + p.yaw, p.pos + Vec3::Y * (0.5 + k as f32 * 0.55), 2.6 - k as f32 * 0.4); }
                    f.light(p.pos + Vec3::Y * 1.6, 11.0, Vec3::new(2.4, 1.0, 0.3));
                }
                self.draw_prop(&mut f, &p.kind, trs(p.pos, Vec3::Y * p.yaw, Vec3::splat(p.scale)), p.pos.distance(cam.eye));
                if let Some(color) = def.light && p.pos.distance(cam.eye) < 40.0 { f.light(p.pos + Vec3::Y, 5.5, color); }
            }
        }
        for m in self.grass.values().filter_map(|g| g.2.as_ref()) { f.draw(m, Mat4::IDENTITY); }
        self.draw_building(&mut f, sim, night);
        for t in &sim.falling {
            self.draw_prop(&mut f, &t.prop.kind, trs(t.prop.pos, Vec3::new(t.angle.min(2.0), t.yaw, 0.0), Vec3::ONE) * trs(Vec3::ZERO, Vec3::Y * (t.prop.yaw - t.yaw), Vec3::splat(t.prop.scale)), 0.0);
        }
        if let Some(m) = self.models.get("prop/trunk") {
            for l in sim.logs.iter().filter(|l| l.pos.distance(cam.eye) < 130.0) {
                let at = Mat4::from_translation(l.pos) * Mat4::from_rotation_y(l.yaw) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2 - l.tilt) * Mat4::from_rotation_y(l.roll) * Mat4::from_scale(Vec3::new(l.r * 2.0, l.len, l.r * 2.0)) * Mat4::from_translation(Vec3::Y * -0.5);
                f.draw(m, at);
            }
        }
        self.draw_air(&mut f, sim, night);
        self.draw_spade(&mut f, sim, cam);
        // Drifting motes: pollen in daylight, embers from the old lighthouses at night.
        if let Some(m) = self.models.get("item/resin") {
            for i in 0..70 {
                let h = |k: i32| openheim_core::math::hash2(i, k, 77) as f32;
                let drift = Vec3::new(sim.time * (0.25 + h(4) * 0.3), (sim.time * 0.5 + h(5) * 9.0).sin() * 0.35, sim.time * 0.12);
                let wrap = |v: f32, c: f32| c + (v - c + 13.0).rem_euclid(26.0) - 13.0;
                let (x, z) = (wrap(h(1) * 26.0 + drift.x, sim.player.pos.x), wrap(h(2) * 26.0 + drift.z, sim.player.pos.z));
                let y = sim.ground(Vec3::new(x, 0.0, z)).max(0.0) + 0.5 + h(3) * 3.2 + drift.y;
                let twinkle = 0.5 + 0.5 * (sim.time * 1.3 + h(6) * 20.0).sin();
                f.draw(m, trs(Vec3::new(x, y, z), Vec3::splat(sim.time), Vec3::splat((0.05 + 0.09 * night) * twinkle + 0.01)));
            }
        }
        for d in &sim.drops { if let Some(m) = self.models.get(&format!("item/{}", d.item)) { f.draw(m, trs(d.pos + Vec3::Y * (0.14 + (sim.time * 2.5 + d.pos.x).sin() * 0.05), Vec3::Y * (sim.time + d.pos.z), Vec3::splat(0.85))); } }
        for c in &self.chips { if let Some(m) = self.models.get(&c.mesh) { f.draw(m, trs(c.pos, Vec3::new(c.spin, c.spin * 0.7, 0.0), Vec3::splat(c.size * (c.life * 5.0).min(1.0)))); } }
        self.draw_combat(&mut f, sim, cam);
        self.draw_keeper(&mut f, sim, &self.player, &sim.player, &sim.bag, sim.selected, Look::default(), night);
        for s in &sim.others {
            let Some(c) = self.others.get(&s.id).filter(|_| s.player.pos.distance(cam.eye) < 140.0) else { continue };
            // A slight tint of their own tells people apart from afar.
            let tint = [Vec3::new(1.25, 0.82, 0.72), Vec3::new(0.75, 1.0, 1.3), Vec3::new(0.85, 1.2, 0.75), Vec3::new(1.25, 1.1, 0.65), Vec3::new(1.1, 0.8, 1.2)][s.id as usize % 5];
            self.draw_keeper(&mut f, sim, c, &s.player, &s.bag, s.selected, Look { tint, ..Look::default() }, night);
        }
        f
    }
}

/// Rotation that points a model's +Y along `v`.
fn along(v: Vec3) -> glam::Quat { glam::Quat::from_rotation_arc(Vec3::Y, v.normalize_or(Vec3::NEG_Y)) }
fn is_string(p: &Prim) -> bool { matches!(p, Prim::Tube { path, r, .. } if r[0] < 0.005 && path[0].distance(path[path.len() - 1]) > 1.0) }
/// One bank of a shock wave: a unit-wide ridge, 1 high, rolling towards +Z.
fn wave() -> Vec<Vertex> {
    let profile = [[-1.0, 0.0], [-0.45, 0.4], [0.05, 1.0], [0.3, 0.55], [0.4, 0.0]];
    let mut out = vec![];
    for w in profile.windows(2) {
        let p = |x: f32, k: [f32; 2]| Vec3::new(x, k[1], k[0]);
        let q = [p(-0.5, w[0]), p(0.5, w[0]), p(0.5, w[1]), p(-0.5, w[1])];
        let normal = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or(Vec3::Y);
        let flip = normal.y < 0.0;
        for i in if flip { [0, 2, 1, 0, 3, 2] } else { [0, 1, 2, 0, 2, 3] } { out.push(Vertex { pos: q[i], normal: if flip { -normal } else { normal }, color: Vec3::ONE, sway: 0.0, glow: 0.0, surface: 0.0 }); }
    }
    out
}

fn smooth(a: f32, b: f32, v: f32) -> f32 { openheim_core::math::smooth(f64::from(a), f64::from(b), f64::from(v)) as f32 }

pub fn environment(sim: &Sim, day: f32, fog: f32) -> Env {
    let sun = sun_dir(day);
    let (night, dusk, up) = (1.0 - smooth(-0.16, 0.06, sun.y), 1.0 - smooth(0.04, 0.42, sun.y.abs()), sun.y > -0.05);
    let k = if up { smooth(-0.05, 0.12, sun.y) } else { smooth(0.05, 0.25, -sun.y) };
    let v = Vec3::new;
    let blend = |day: Vec3, dusk_c: Vec3, night_c: Vec3| day.lerp(dusk_c, dusk).lerp(night_c, night);
    let above = |d: Vec3| v(d.x, d.y.max(0.12), d.z).normalize();
    // Every region has its own air.
    let [fen, rime, ash] = sim.terrain.regions(f64::from(sim.player.pos.x), f64::from(sim.player.pos.z)).map(|v| v as f32);
    let lit = 1.0 - 0.88 * night;
    let tint = |c: Vec3, k: [f32; 3], of: [Vec3; 3]| c.lerp(of[0] * lit, fen * k[0]).lerp(of[1] * lit, rime * k[1]).lerp(of[2] * lit, ash * k[2]);
    let fog = fog * (1.0 + 3.8 * fen + 1.6 * rime + 2.6 * ash);
    Env {
        sun, night, time: sim.time, fog, focus: sim.player.pos, light: above(if up { sun } else { -sun }),
        sun_col: if up { v(2.3, 2.0, 1.58).lerp(v(2.7, 1.05, 0.42), dusk) } else { v(0.2, 0.27, 0.46) } * k * (1.0 - 0.6 * fen - 0.15 * rime - 0.35 * ash),
        ambient: tint(blend(v(0.23, 0.28, 0.35), v(0.25, 0.2, 0.33), v(0.05, 0.075, 0.15)), [0.7, 0.5, 0.6], [v(0.3, 0.36, 0.32), v(0.31, 0.37, 0.47), v(0.33, 0.25, 0.21)]), zenith: tint(blend(v(0.1, 0.19, 0.32), v(0.1, 0.13, 0.34), v(0.006, 0.014, 0.045)), [0.8, 0.6, 0.85], [v(0.26, 0.33, 0.31), v(0.24, 0.33, 0.45), v(0.2, 0.13, 0.11)]), horizon: tint(blend(v(0.42, 0.56, 0.6), v(0.6, 0.34, 0.26), v(0.025, 0.05, 0.1)), [0.85, 0.7, 0.85], [v(0.42, 0.5, 0.45), v(0.6, 0.68, 0.76), v(0.46, 0.25, 0.15)]),
    }
}
