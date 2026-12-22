//! Plays without a window: scripted screenshots, model previews and timing.
use crate::*;
use glam::Vec3;
use std::{path::Path, time::Duration};

const DT: f32 = 1.0 / 60.0;

pub struct Headless { game: Game, target: wgpu::Texture, view: wgpu::TextureView, loaded: Duration }
const SIZE: (u32, u32) = (1280, 720);

fn write_png(path: &Path, rgba: &[u8], width: u32, height: u32) -> Result<(), String> {
    let mut png = png::Encoder::new(std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?, width, height);
    png.set_color(png::ColorType::Rgba);
    png.write_header().and_then(|mut w| w.write_image_data(rgba)).map_err(|e| e.to_string())
}

impl Headless {
    pub fn new(view: i32) -> Result<Self, String> {
        let game = Game::new(pollster::block_on(Gpu::new(&gpu::instance(), None))?, view, |c| Ok(Sim::new(SEED, c)))?;
        let target = game.gpu.offscreen(SIZE);
        let mut h = Self { view: target.create_view(&Default::default()), game, target, loaded: Duration::ZERO };
        let start = Instant::now();
        h.load();
        h.loaded = start.elapsed();
        Ok(h)
    }
    fn load(&mut self) { while self.game.scene.stream(&mut self.game.gpu, &self.game.sim) > 0 { std::thread::sleep(Duration::from_micros(200)); } }
    fn step(&mut self, input: Input) {
        let cam = self.game.scene.camera(&self.game.sim);
        self.game.sim.step(Input { cam_yaw: self.game.scene.cam_yaw, aim: Some((cam.eye, cam.dir)), ..input }, DT);
        self.game.react(DT);
    }
    fn go(&mut self, x: f32, z: f32) { let p = &mut self.game.sim.player; p.pos = Vec3::new(x, 0.0, z); p.vel = Vec3::ZERO; let y = self.game.sim.ground(Vec3::new(x, 0.0, z)); self.game.sim.player.pos.y = y; self.load(); }

    pub fn shots(mut self, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let content = self.game.sim.content.clone();
        let idle = Input::default();
        // Close look at the character from every side
        self.wait(1.0);
        for (name, yaw, pitch, dist) in [("01-front", PI, 0.06, 1.9), ("02-three-quarter", PI - 0.75, 0.1, 1.9), ("03-side", PI / 2.0, 0.06, 1.9), ("04-back", 0.0, 0.12, 1.9), ("05-full", PI - 0.5, 0.26, 3.1), ("06-full-back", 0.7, 0.26, 3.1)] { self.pose(yaw, pitch, dist); self.shot(dir, name, 0.4, false)?; }
        for (name, yaw) in [("07-face", PI - 0.15), ("08-face-side", PI - 0.95)] { self.pose(yaw, 0.02, 0.85); self.shot(dir, name, 0.36, false)?; }
        self.game.sim.bag.add(&content, "axe", 1);
        // Motion strips, seen from the side
        for (name, input, wait) in [("walk", Input { walk: Vec2::Y, ..idle }, 1.0), ("run", Input { walk: Vec2::Y, sprint: true, ..idle }, 1.0)] {
            self.run(input, wait);
            for i in 0..6 { self.run(input, 0.075); self.pose(PI / 2.0, 0.24, 3.6); self.shot(dir, &format!("10-{name}-{i}"), 0.4, false)?; self.game.scene.cam_yaw = 0.0; }
        }
        self.run(Input { jump: true, ..idle }, 0.3); self.pose(PI / 2.0 + 0.4, 0.2, 3.6); self.shot(dir, "11-jump", 0.4, false)?; self.game.scene.cam_yaw = 0.0; self.wait(1.2);
        let tree = self.game.sim.props_near(Vec3::ZERO, 60.0).into_iter().find(|p| p.kind == "bellwillow").ok_or("no tree near spawn")?;
        self.go(tree.pos.x, tree.pos.z - 1.5);
        self.wait(0.6);
        for i in 0..18 { self.run(Input { attack: true, ..idle }, 0.065); self.pose(PI / 2.0 + 0.5, 0.24, 3.6); self.shot(dir, &format!("12-chop-{i:02}"), 0.4, false)?; self.game.scene.cam_yaw = 0.0; }
        for _ in 0..900 { self.step(Input { attack: true, ..idle }); if self.game.sim.gone.contains(&tree.id) { break; } }
        self.game.scene.cam_pitch = 0.22; self.game.scene.cam_dist = 5.2;
        self.wait(1.5);
        self.shot(dir, "13-falling", 0.4, true)?;
        // Interface
        for (item, n) in [("wood", 37), ("stone", 21), ("fibre", 12), ("resin", 6), ("berry", 9), ("mooncap", 4), ("flint", 8), ("hammer", 1), ("club", 1)] { self.game.sim.bag.add(&content, item, n); }
        for food in ["berry", "mooncap"] { let i = self.game.sim.bag.slots.iter().position(|s| s.as_ref().is_some_and(|s| s.item == food)).ok_or("food")?; self.game.sim.use_slot(i); }
        self.wait(2.5);
        let berry = self.game.sim.props_near(self.game.sim.player.pos, 60.0).into_iter().find(|p| p.kind == "berrybush").ok_or("no berries")?;
        self.go(berry.pos.x, berry.pos.z - 1.0);
        self.wait(0.4);
        self.shot(dir, "20-hud", 0.4, true)?;
        self.run(Input { interact: true, ..idle }, DT); self.wait(0.25);
        self.pose(PI / 2.0 + 0.6, 0.3, 3.4); self.shot(dir, "21-gather", 0.4, true)?; self.pose(0.0, 0.22, 5.2);
        self.game.hud.open = true;
        self.shot(dir, "22-pack", 0.4, true)?;
        self.game.hud.lang = 1;
        self.shot(dir, "23-pack-en", 0.4, true)?;
        self.game.hud.open = false; self.game.hud.lang = 0;
        let ring = self.game.sim.terrain.ring;
        self.go(ring[0] as f32 - 45.0, ring[2] as f32);
        self.run(Input { walk: Vec2::Y, ..idle }, 0.8);
        self.pose(0.35, 0.16, 3.6);
        for (name, day) in [("30-forest", 0.36), ("31-dusk", 0.735), ("32-night", 0.95)] { self.shot(dir, name, day, true)?; }
        self.pose(PI - 0.6, 0.02, 2.0); self.shot(dir, "33-night-face", 0.95, false)?;
        // Into the light: meadow, woods and shore
        self.go(4.0, 30.0); self.game.scene.cam_yaw = 1.2;
        self.run(Input { walk: Vec2::Y, ..idle }, 1.2);
        self.pose(1.25, 0.0, 4.4); self.shot(dir, "40-dawn-meadow", 0.292, false)?;
        self.pose(1.0, 0.05, 4.4); self.shot(dir, "41-morning", 0.35, false)?;
        self.go(ring[0] as f32 - 40.0, ring[2] as f32 + 12.0); self.wait(0.8);
        self.pose(1.15, -0.02, 4.0); self.shot(dir, "42-woods-light", 0.315, false)?;
        let shore = (0..4000).map(|i| (i as f32 * 0.35, i as f32 * 2.4)).map(|(r, a)| (r * a.sin(), r * a.cos())).find(|(x, z)| {
            let h = |d: f32| self.game.sim.ground(Vec3::new(x + 0.93 * d, 0.0, z + 0.36 * d));
            (2.0..3.2).contains(&h(0.0)) && h(18.0) < -0.5 && h(50.0) < -1.5
        }).ok_or("no shore")?;
        self.go(shore.0, shore.1); self.wait(0.8);
        self.pose(1.3, 0.06, 5.0); self.shot(dir, "43-shore", 0.3, false)?;
        self.pose(1.3 + PI, 0.06, 5.0); self.shot(dir, "44-shore-dusk", 0.725, false)?;
        self.house(dir)?;
        self.fights(dir)
    }

    /// A keeper's cottage, and the tools that made it.
    fn house(&mut self, dir: &Path) -> Result<(), String> {
        let content = self.game.sim.content.clone();
        let terrain = self.game.sim.terrain.clone();
        let ground = move |p: Vec3| terrain.ground_at(f64::from(p.x), f64::from(p.z)) as f32;
        // The flattest open patch near the start.
        let spread = |c: Vec3| { let h: Vec<f32> = (0..49).map(|i| ground(c + Vec3::new((i % 7 - 3) as f32 * 2.2, 0.0, (i / 7 - 3) as f32 * 2.2))).collect(); let (lo, hi) = h.iter().fold((f32::MAX, f32::MIN), |a, v| (a.0.min(*v), a.1.max(*v))); (hi - lo, hi, lo) };
        let trees = |s: &Sim, c: Vec3| s.props_near(c, 9.0).iter().filter(|p| s.content.props[&p.kind].hp > 0.0).count();
        let spot = (0..1600).map(|i| Vec3::new((i % 40 - 20) as f32 * 5.0, 0.0, (i / 40 - 20) as f32 * 5.0)).filter(|c| spread(*c).2 > 2.5 && trees(&self.game.sim, *c) == 0).min_by(|a, b| spread(*a).0.total_cmp(&spread(*b).0)).ok_or("no flat ground")?;
        let y = spread(spot).1 + 0.12;
        let (quarter, half) = (PI / 2.0, PI);
        let mut plan: Vec<(&str, [f32; 3], f32)> = vec![];
        for x in [-2.0, 0.0, 2.0] { for z in [-1.0, 1.0] { plan.push(("plinth", [x, -1.16, z], 0.0)); plan.push(("floor", [x, 0.0, z], 0.0)); } }
        for x in [-3.0, 3.0] { for z in [-2.0, 2.0] { plan.push(("post", [x, 0.0, z], 0.0)); } }
        plan.extend([("window", [-2.0, 0.0, 2.0], 0.0), ("door", [0.0, 0.0, 2.0], 0.0), ("wall", [2.0, 0.0, 2.0], 0.0), ("wall", [-2.0, 0.0, -2.0], 0.0), ("window", [0.0, 0.0, -2.0], 0.0), ("wall", [2.0, 0.0, -2.0], 0.0)]);
        plan.extend([("wall", [-3.0, 0.0, -1.0], quarter), ("wall", [-3.0, 0.0, 1.0], quarter), ("window", [3.0, 0.0, 1.0], quarter), ("wall", [3.0, 0.0, -1.0], quarter)]);
        for x in [-2.0, 0.0, 2.0] { plan.extend([("roof", [x, 2.0, 1.0], 0.0), ("roof", [x, 2.0, -1.0], half), ("ridge", [x, 4.0, 0.0], 0.0)]); }
        for x in [-3.0, 3.0] { plan.extend([("gable", [x, 2.0, 1.0], quarter), ("gable", [x, 2.0, -1.0], -quarter)]); }
        plan.extend([("plinth", [0.0, -1.16, 3.0], 0.0), ("floor", [0.0, 0.0, 3.0], 0.0), ("railing", [1.0, 0.0, 3.0], quarter), ("bed", [-2.2, 0.0, -0.7], 0.0), ("chest", [2.3, 0.0, -1.4], 0.0)]);
        let c = content.clone();
        let lay = |s: &mut Sim, kind: &str, at: Vec3, yaw: f32| s.building.place(&c, &ground, kind, at, yaw).ok_or_else(|| format!("{kind} at {at} does not stand"));
        for (kind, [px, py, pz], yaw) in plan { lay(&mut self.game.sim, kind, Vec3::new(spot.x + px, y + py, spot.z + pz), yaw)?; }
        for (kind, x, z, yaw) in [("bench", 5.4, 1.4, -0.35), ("hearth", 2.9, 5.0, 0.4), ("lantern", -2.0, 4.6, 0.3), ("kiln", 6.4, -2.0, -0.5), ("stonewall", -5.6, 3.0, 0.0), ("arch", -7.6, 3.0, 0.0)] {
            let at = Vec3::new(spot.x + x, 0.0, spot.z + z);
            let h = self.game.sim.ground(at);
            lay(&mut self.game.sim, kind, at + Vec3::Y * h, yaw)?;
        }
        self.game.sim.drops.clear();
        self.go(spot.x + 1.2, spot.z + 6.6);
        self.game.sim.player.yaw = PI + 0.3;
        self.wait(0.8);
        self.pose(PI + 0.42, 0.13, 8.0); self.shot(dir, "50-house", 0.4, false)?;
        self.shot(dir, "51-house-dusk", 0.735, false)?; self.shot(dir, "52-house-night", 0.93, false)?;
        self.pose(PI - 0.75, 0.3, 9.0); self.shot(dir, "53-house-side", 0.36, false)?;
        self.game.sim.player.pos = Vec3::new(spot.x + 0.9, y, spot.z + 1.0); self.wait(0.6);
        self.pose(PI + 0.9, 0.2, 2.6); self.shot(dir, "54-inside", 0.93, false)?;
        self.go(spot.x - 1.0, spot.z + 9.0); self.pose(PI, 0.2, 5.0);
        let hammer = self.game.sim.bag.slots.iter().position(|s| s.as_ref().is_some_and(|s| s.item == "hammer")).ok_or("hammer")?;
        self.game.sim.bag.add(&content, "wood", 60); self.game.sim.bag.shift(&content, hammer, 0); self.game.sim.use_slot(0);
        self.game.sim.build.kind = "halfwall".into();
        self.pose(PI + 0.55, 0.32, 4.6); self.wait(0.4); self.shot(dir, "55-place", 0.4, true)?;
        self.game.sim.build.kind = "bed".into(); self.wait(0.1); self.shot(dir, "56-refused", 0.4, true)?;
        self.game.hud.menu = true; self.shot(dir, "57-menu", 0.4, true)?; self.game.hud.menu = false;
        self.game.sim.player.pos = Vec3::new(spot.x + 2.0, y, spot.z - 0.6); self.game.sim.player.yaw = PI; self.wait(0.3);
        self.run(Input { interact: true, ..Input::default() }, DT);
        for i in [1, 2, 3] { self.game.sim.stow(i); }
        self.shot(dir, "58-chest", 0.4, true)
    }
    /// Hold creatures in chosen poses: `set` runs before every frame, and the rules stand still.
    fn hold(&mut self, seconds: f32, set: impl Fn(&mut Sim)) {
        for _ in 0..(seconds / DT).round() as usize { let s = &mut self.game.sim; s.time += DT; set(s); self.game.react(DT); }
    }
    /// Creatures, their attacks and deaths, and the keeper fighting back.
    pub fn fights(&mut self, dir: &Path) -> Result<(), String> {
        let content = self.game.sim.content.clone();
        self.game.sim.spawning = false; self.game.sim.creatures.clear();
        let terrain = self.game.sim.terrain.clone();
        let ground = |p: Vec3| terrain.ground_at(f64::from(p.x), f64::from(p.z)) as f32;
        let bumpy = |c: Vec3| (0..49).map(|i| (ground(c + Vec3::new((i % 7 - 3) as f32 * 3.0, 0.0, (i / 7 - 3) as f32 * 3.0)) - ground(c)).abs()).fold(0.0, f32::max);
        let spot = (0..1600).map(|i| Vec3::new((i % 40 - 20) as f32 * 7.0, 0.0, (i / 40 - 20) as f32 * 7.0)).filter(|c| ground(*c) > 2.5 && !self.game.sim.props_near(*c, 13.0).iter().any(|p| content.props[&p.kind].radius > 0.2)).min_by(|a, b| bumpy(*a).total_cmp(&bumpy(*b))).ok_or("no open ground")?;
        let spot = Vec3::new(spot.x, ground(spot), spot.z);
        self.go(spot.x, spot.z); self.game.sim.player.yaw = 0.0; self.wait(0.4);
        let cast = |s: &mut Sim, list: &[(&str, f32, f32, f32)]| { s.creatures.clear(); for (kind, x, z, yaw) in list { let i = s.spawn_creature(kind, spot + Vec3::new(*x, 0.0, *z)); s.creatures[i].yaw = *yaw; } };
        // Standing and walking
        cast(&mut self.game.sim, &[("wooldrop", 2.0, 3.0, PI + 0.6), ("wooldrop", 3.3, 4.6, 1.9), ("bramble", 0.4, 4.4, PI), ("shardling", -1.9, 3.6, PI - 0.5), ("shardling", -3.6, 5.4, 2.0)]);
        self.hold(0.3, |s| for (i, c) in s.creatures.iter_mut().enumerate() { if i == 1 || i == 4 { c.pace = 1.0; c.gait += 0.14; } });
        self.pose(0.0, 0.2, 3.4); self.shot(dir, "60-creatures", 0.4, true)?;
        self.shot(dir, "60-creatures-night", 0.93, false)?;
        // Wind-up, blow, flinch and death, side by side
        let line = [("shardling", 3.2, 3.6, PI - 0.4), ("shardling", 0.9, 3.8, PI - 0.4), ("bramble", -1.1, 3.6, PI - 0.4), ("wooldrop", -3.0, 3.6, PI - 0.4), ("bramble", 2.4, 6.2, PI), ("shardling", -1.0, 6.6, PI), ("wooldrop", -4.6, 6.0, PI)];
        for (name, wind, strike, dying) in [("61-creatures-attack", 0.9, 0.0, 0.2), ("61-creatures-strike", 0.0, 0.7, 0.5), ("61-creatures-lunge", 0.95, 0.0, 0.8)] {
            cast(&mut self.game.sim, &line);
            let lunge = usize::from(name.ends_with("lunge"));
            self.game.sim.events.push(Event::HitCreature { at: spot + Vec3::new(-3.0, 0.7, 3.6), amount: 21.0 });
            self.game.sim.events.push(Event::HitCreature { at: spot + Vec3::new(0.9, 0.7, 3.8), amount: 34.0 });
            self.hold(0.12, |s| for (i, c) in s.creatures.iter_mut().enumerate() { match i {
                0 => { c.attack = Some(lunge); (c.wind, c.strike) = (wind, strike); }
                1 => { c.attack = Some(1); (c.wind, c.strike) = (wind * 0.5, strike); c.hp = 21.0; c.flash = 0.6; }
                2 => { c.attack = Some(0); (c.wind, c.strike) = (wind, strike); c.hp = 25.0; }
                3 => { c.flash = 0.8; c.hp = 9.0; }
                _ => c.dying = dying,
            } });
            self.pose(0.0, 0.24, 3.8); self.shot(dir, name, 0.4, true)?;
        }
        // The Old Toller
        for (name, attack, wind, strike, dying, day, ring) in [("62-boss", 0, 0.0, 0.0, 0.0, 0.4, 0.0), ("62-boss-stomp", 0, 0.92, 0.0, 0.0, 0.4, 0.0), ("62-boss-slam", 0, 0.0, 0.8, 0.0, 0.4, 0.0), ("62-boss-ring", 1, 0.0, 0.5, 0.0, 0.73, 6.5), ("62-boss-dying", 0, 0.0, 0.0, 0.45, 0.4, 0.0)] {
            cast(&mut self.game.sim, &[("toller", 0.0, 9.5, PI - 0.35)]);
            if ring > 0.0 { self.game.sim.rings.push(openheim_core::creatures::Ring { pos: spot + Vec3::Z * 9.5, r: ring, damage: 26.0, hit: vec![] }); }
            if name == "62-boss-slam" { let at = spot + Vec3::Z * 9.5; self.game.sim.events.push(Event::Stomp { at }); }
            self.hold(0.15, |s| { let c = &mut s.creatures[0]; c.attack = Some(attack); (c.wind, c.strike, c.dying, c.hp) = (wind, strike, dying, if attack == 0 && wind == 0.0 { 900.0 } else { 520.0 }); });
            self.pose(0.12, 0.02, 5.4); self.shot(dir, name, day, true)?;
        }
        self.game.sim.rings.clear();
        // Guard: weapon, then umbrella buckler; hurt; little health
        self.game.sim.bag = Default::default();
        self.game.sim.bag.add(&content, "axe", 1);
        cast(&mut self.game.sim, &[("shardling", 0.2, 2.6, PI)]);
        let guard = |s: &mut Sim| { s.player.blocking = true; s.player.yaw = 0.0; let c = &mut s.creatures[0]; c.attack = Some(0); c.wind = 0.8; };
        self.hold(0.5, guard); self.pose(PI / 2.0 + 0.7, 0.14, 2.9); self.shot(dir, "63-guard", 0.4, true)?;
        self.game.sim.bag.add(&content, "buckler", 1);
        self.hold(0.3, guard); self.shot(dir, "63-guard-buckler", 0.4, true)?;
        self.game.sim.player.blocking = false;
        // Bow
        self.game.sim.player.hp = 45.0;
        self.game.sim.bag = Default::default();
        self.game.sim.bag.add(&content, "bow", 1); self.game.sim.bag.add(&content, "arrow", 20);
        cast(&mut self.game.sim, &[("bramble", 0.0, 12.0, PI)]);
        self.game.sim.arrows.push(openheim_core::creatures::Arrow { kind: Default::default(), by: String::new(), pos: spot + Vec3::new(0.8, 1.5, 3.0), vel: Vec3::new(0.0, 2.0, 30.0), damage: 1.0, stuck: false, life: 5.0 });
        self.hold(0.3, |_| ()); self.pose(PI / 2.0 + 0.5, 0.1, 2.8); self.shot(dir, "64-bow-carried", 0.4, true)?;
        let draw = |s: &mut Sim| { s.player.draw = 1.0; s.player.yaw = 0.0; };
        self.pose(0.0, 0.05, 3.2); self.hold(0.6, draw); self.shot(dir, "64-bow-behind", 0.4, true)?;
        self.pose(PI / 2.0 + 0.5, 0.05, 2.6); self.hold(DT, draw); self.shot(dir, "64-bow", 0.4, true)?;
        self.pose(-PI / 2.0 - 0.3, 0.05, 2.6); self.hold(DT, draw); self.shot(dir, "64-bow-side", 0.4, false)?;
        self.game.sim.player.draw = 0.0; self.pose(PI / 2.0 + 0.7, 0.14, 2.9);
        self.game.sim.player.blocking = false; self.game.sim.player.hp = 7.0; self.game.sim.events.push(Event::Hurt(17.0));
        self.hold(0.1, |_| ()); self.shot(dir, "63-hurt", 0.4, true)?;
        self.hold(0.9, |_| ()); self.shot(dir, "63-low-health", 0.4, true)?;
        self.pose(0.0, 0.22, 5.2); self.game.sim.player.draw = 0.0; self.game.sim.arrows.clear(); self.game.sim.creatures.clear();
        // A real fight, played through input
        self.game.sim.bag = Default::default(); self.game.sim.player.hp = 45.0; self.game.sim.player.pos = spot; self.game.sim.player.yaw = 0.0;
        self.game.sim.bag.add(&content, "axe", 1); self.game.sim.use_slot(0);
        cast(&mut self.game.sim, &[("shardling", 0.0, 7.0, PI)]);
        self.game.scene.cam_yaw = 0.0;
        for i in 0..6 {
            for _ in 0..24 {
                let s = &self.game.sim;
                let Some(c) = s.creatures.first() else { break };
                let to = c.pos - s.player.pos;
                self.game.scene.cam_yaw = to.x.atan2(to.z);
                self.step(Input { attack: to.length() < 2.6, walk: if to.length() > 2.2 { Vec2::Y } else { Vec2::ZERO }, ..Input::default() });
            }
            let yaw = self.game.scene.cam_yaw; self.pose(yaw + 0.9, 0.2, 4.2); self.shot(dir, &format!("65-fight-{i}"), 0.4, true)?; self.pose(yaw, 0.2, 4.2);
        }
        // Under the sail
        self.game.sim.creatures.clear(); self.game.sim.bag.add(&content, "glider", 1);
        self.game.sim.player.pos.y += 9.0; self.game.sim.player.grounded = false; self.game.sim.glide_held = true;
        self.game.scene.cam_yaw = 0.0; self.run(Input { walk: Vec2::Y, ..Input::default() }, 1.0);
        self.pose(0.5, 0.25, 4.0); self.shot(dir, "66-glide", 0.4, false)?; self.pose(PI - 0.7, 0.0, 3.4); self.shot(dir, "66-glide-front", 0.4, false)?;
        self.game.sim.glide_held = false; self.pose(0.0, 0.22, 5.2);
        Ok(())
    }
    /// The far regions, digging, trunks, blasts and travellers.
    pub fn wilds(&mut self, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let content = self.game.sim.content.clone();
        self.game.sim.spawning = false;
        let idle = Input::default();
        let find = |s: &Sim, k: usize| -> Option<Vec3> {
            (0..60_000).map(|i| (i as f32).sqrt() * 2.4).zip((0..).map(|i| i as f32 * 2.399_963)).map(|(r, a)| Vec3::new(r * a.sin(), 0.0, r * a.cos())).find(|c| {
                let deep = (0..5).all(|j| s.terrain.regions(f64::from(c.x) + [0.0, 30.0, -30.0, 0.0, 0.0][j], f64::from(c.z) + [0.0, 0.0, 0.0, 30.0, -30.0][j])[k] > 0.9);
                deep && s.ground(*c) > 0.4 && (0..8).all(|j| { let a = j as f32 * 0.785; (s.ground(*c + Vec3::new(a.sin(), 0.0, a.cos()) * 7.0) - s.ground(*c)).abs() < 2.0 }) && !s.props_near(*c, 4.0).iter().any(|p| content.props[&p.kind].radius > 0.0)
            })
        };
        for (k, name, day, cast) in [(0, "80-fen", 0.4, [("fenwick", 2.5, 8.0), ("mirehulk", -1.5, 9.0), ("fogelk", 6.0, 13.0), ("shellback", -4.5, 6.5)]), (1, "81-rime", 0.4, [("rimehorn", 1.8, 9.0), ("palehound", -2.4, 6.5), ("palehound", -4.2, 8.0), ("palehound", 5.2, 7.0)]), (2, "82-ash", 0.42, [("cinderling", 1.6, 6.0), ("cinderling", -0.6, 7.5), ("ashkite", -3.2, 7.5), ("cinderling", 4.0, 7.0)])] {
            let at = find(&self.game.sim, k).ok_or_else(|| format!("no place for {name}"))?;
            println!("{name} at {at}");
            self.game.sim.creatures.clear();
            self.go(at.x, at.z); self.wait(0.8);
            for (j, yaw) in [0.4, 2.5, 4.6].into_iter().enumerate() { self.pose(yaw, 0.1, 6.0); self.shot(dir, &format!("{name}-{j}"), day, true)?; }
            self.pose(0.4, 0.1, 6.0); self.shot(dir, &format!("{name}-night"), 0.95, false)?;
            for (kind, x, z) in cast { let i = self.game.sim.spawn_creature(kind, at + Vec3::new(x, 0.0, z)); self.game.sim.creatures[i].yaw = PI - 0.5; }
            self.hold(0.4, |s| for c in &mut s.creatures { let d = &s.content.creatures[&c.kind]; if d.hover > 0.0 { c.pos.y = s.terrain.ground_at(f64::from(c.pos.x), f64::from(c.pos.z)).max(0.0) as f32 + d.hover; } });
            self.pose(0.0, 0.12, 4.4); self.shot(dir, &format!("{name}-creatures"), day, true)?;
            self.hold(0.3, |s| for c in &mut s.creatures { c.attack = Some(0); c.wind = 0.9; c.pace = 1.0; c.gait += 0.12; });
            self.shot(dir, &format!("{name}-attack"), day, false)?;
            self.hold(0.2, |s| for c in &mut s.creatures { c.attack = Some(0); c.wind = 0.0; c.strike = 0.6; });
            self.shot(dir, &format!("{name}-strike"), day, false)?;
            self.hold(0.1, |s| for c in &mut s.creatures { c.dying = 0.42; });
            self.shot(dir, &format!("{name}-dying"), day, false)?;
            self.game.sim.creatures.clear();
        }
        // Around the ring: the ground, a trunk, a blast, travellers and the walking beacon
        let ring = self.game.sim.terrain.ring;
        let flat = (0..3000).map(|i| (22.0 + i as f32 * 0.03, i as f32 * 2.4)).map(|(r, a)| Vec3::new(ring[0] as f32 + r * a.sin(), 0.0, ring[2] as f32 + r * a.cos())).find(|c| { let s = &self.game.sim; s.ground(*c) > 2.0 && !s.props_near(*c, 9.0).iter().any(|p| content.props[&p.kind].radius > 0.0) && (0..8).all(|j| { let a = j as f32 * 0.785; (s.ground(*c + Vec3::new(a.sin(), 0.0, a.cos()) * 6.0) - s.ground(*c)).abs() < 1.0 }) }).ok_or("no flat place")?;
        self.go(flat.x, flat.z);
        self.game.sim.bag = Default::default();
        for (item, n) in [("shovel", 1), ("firepot", 10), ("emberaxe", 1), ("emberbow", 1), ("arrow", 50), ("frostblade", 1), ("hornspear", 1), ("greatshield", 1), ("soil", 30), ("oldcoin", 40), ("relic", 2), ("chart", 2), ("hide", 5)] { self.game.sim.bag.add(&content, item, n); }
        self.wait(0.4);
        self.pose(0.3, 0.75, 4.6);
        for i in 0..12 { self.run(Input { attack: true, ..idle }, 0.065); if i % 3 == 0 { self.shot(dir, &format!("83-dig-{i:02}"), 0.4, true)?; } }
        for j in 0..7 { self.pose(0.3 + (j % 3) as f32 * 0.35, 0.72, 4.6); self.game.sim.player.stamina = 70.0; self.run(Input { attack: true, ..idle }, 1.6); }
        self.pose(0.6, 0.5, 6.0); self.shot(dir, "83-pit", 0.4, true)?;
        for j in 0..5 { self.pose(-1.2 - (j % 2) as f32 * 0.4, 0.72, 4.6); self.game.sim.player.stamina = 70.0; self.run(Input { block: true, ..idle }, 1.6); }
        self.pose(-1.0, 0.4, 6.0); self.shot(dir, "83-heap", 0.4, true)?;
        let me = self.game.sim.player.pos;
        self.game.sim.fell(me + Vec3::new(-2.0, 0.0, 4.0), 1.5, "");
        self.run(idle, 3.4); self.pose(0.1, 0.25, 6.0); self.shot(dir, "84-log", 0.4, false)?;
        self.game.sim.use_slot(1); self.pose(2.6, 0.12, 4.6); self.wait(0.4);
        self.shot(dir, "85-firepot", 0.4, true)?;
        self.run(Input { attack: true, ..idle }, 0.4); self.wait(0.35); self.shot(dir, "85-thrown", 0.4, false)?;
        for i in 0..60 { self.step(idle); if self.game.sim.arrows.is_empty() { println!("burst after {i}"); break; } }
        self.wait(0.1); self.shot(dir, "85-blast", 0.4, false)?; self.wait(1.5); self.shot(dir, "85-crater", 0.4, false)?;
        self.game.sim.player.hp = 45.0;
        for (i, kind) in ["peddler", "hermit", "pilgrim"].into_iter().enumerate() { let c = self.game.sim.spawn_creature(kind, me + Vec3::new(-7.0 + i as f32 * 1.6, 0.0, -3.5)); let c = &mut self.game.sim.creatures[c]; (c.yaw, c.mood_left) = (0.0, 200.0); }
        self.go(me.x - 5.4, me.z - 1.2); self.wait(0.6);
        self.pose(PI, 0.12, 3.2); self.shot(dir, "86-folk", 0.4, true)?; self.shot(dir, "86-folk-night", 0.95, false)?;
        self.game.sim.player.yaw = PI; self.run(Input { interact: true, ..idle }, DT); self.wait(0.1); self.shot(dir, "86-talk", 0.4, true)?; self.game.hud.close(&mut self.game.sim);
        self.game.sim.creatures.clear();
        for (i, item) in ["emberaxe", "emberbow", "frostblade", "hornspear", "shovel"].into_iter().enumerate() {
            let slot = self.game.sim.bag.slots.iter().position(|s| s.as_ref().is_some_and(|s| s.item == item)).ok_or("item")?;
            self.game.sim.selected = slot; self.wait(0.3); let yaw = self.game.sim.player.yaw; self.pose(yaw + PI - 0.7, 0.1, 2.4); self.shot(dir, &format!("87-held-{i}"), 0.4, false)?;
        }
        self.game.hud.open = true; self.shot(dir, "88-pack", 0.4, true)?; self.game.hud.open = false;
        let boss = self.game.sim.spawn_creature("beacon", me + Vec3::new(-5.0, 0.0, 10.0)); self.game.sim.creatures[boss].yaw = PI - 0.4;
        for (name, day, attack, wind, strike) in [("89-beacon", 0.4, 0, 0.0, 0.0), ("89-beacon-night", 0.95, 1, 0.8, 0.0), ("89-beacon-slam", 0.72, 0, 0.0, 0.7)] {
            self.hold(0.2, |s| { let c = &mut s.creatures[0]; c.attack = Some(attack); (c.wind, c.strike) = (wind, strike); });
            self.pose(0.0, -0.05, 6.0); self.shot(dir, name, day, true)?;
        }
        Ok(())
    }
    /// Four players on one server, seen by one of them. Starts a server of its own unless told where to go.
    pub fn together(mut self, dir: &Path, address: Option<&str>) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        // The first screen
        for (name, notice, behind) in [("70-menu", None, Behind::Title), ("71-menu-in-game", Some(Why::Unreachable("timeout".into())), Behind::Online)] {
            self.game.render(0.36, &self.view, SIZE);
            let mut menu = Menu::new();
            menu.notice = notice;
            let raw = || egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(SIZE.0 as f32, SIZE.1 as f32))), ..Default::default() };
            let ctx = self.game.hud.ctx.clone();
            let mut out = ctx.run_ui(raw(), |ui| { menu.draw(ui, &mut self.game.hud, behind); });
            let next = ctx.run_ui(raw(), |ui| { menu.draw(ui, &mut self.game.hud, behind); });
            out.textures_delta.append(next.textures_delta);
            self.game.gpu.paint(&ctx, egui::FullOutput { textures_delta: out.textures_delta, ..next }, &self.view, SIZE);
            write_png(&dir.join(format!("{name}.png")), &self.game.gpu.read(&self.target), SIZE.0, SIZE.1)?;
        }
        let content = self.game.sim.content.clone();
        let print = home::own()?.print;
        let ring = Vec3::from(self.game.sim.terrain.ring.map(|v| v as f32));
        let cast = [("Haru", 0.0, 0.0, vec![("axe", 1)]), ("Mina", -1.7, 3.6, vec![("axe", 1)]), ("Joon", 0.6, 4.6, vec![("bow", 1), ("arrow", 20)]), ("Sol", 2.4, 3.4, vec![("club", 1), ("shield", 1)])];
        let key = |name: &str| format!("shots-{name}-0123456789");
        let address_is_ours = address.is_none();
        let own;
        let address = if let Some(a) = address { a } else {
            let mut world = Sim::new(SEED, content.clone());
            world.spawning = false;
            for (name, x, z, items) in &cast {
                let id = world.join(&key(name), name);
                let at = ring + Vec3::new(*x, 0.0, *z);
                let y = world.ground(at);
                let seat = world.others.last_mut().expect("just joined");
                seat.player.pos = Vec3::new(at.x, y, at.z);
                for (item, n) in items { seat.bag.add(&content, item, *n); }
                world.leave(id);
            }
            let hearth = ring + Vec3::new(3.6, 0.0, 6.5);
            let terrain = world.terrain.clone();
            let ground = |p: Vec3| terrain.ground_at(f64::from(p.x), f64::from(p.z)) as f32;
            world.building.place(&content, &ground, "hearth", hearth.with_y(ground(hearth)), 0.4);
            let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
            let mut host = openheim_net::host::Host::open(world, listener, openheim_net::host::Config { name: "Shots".into(), password: String::new(), most: 10, content_dir: home::content_dir()?, desk: None })?;
            own = host.address().to_string();
            std::thread::spawn(move || loop { host.tick(); std::thread::sleep(Duration::from_secs_f32(openheim_net::TICK)); });
            &own
        };
        let mut guests: Vec<(Sim, Link)> = cast[1..].iter().map(|c| (Sim::new(SEED, content.clone()), Link::new(address, &key(c.0), c.0, "", print))).collect();
        self.game.join(address, &key("Haru"), "Haru", "")?;
        // Nobody wants to read this on a real server.
        let mut lines = if address_is_ours { vec!["여기 화덕 옆으로 와", "나무 좀 더 있어? 지붕에 쓸 게 모자라", "Coming! 활은 내가 들고 있을게"] } else { vec![] };
        let mut last = Instant::now();
        let mut play = |h: &mut Self, seconds: f32, busy: bool| -> Result<(), String> {
            let start = Instant::now();
            while start.elapsed().as_secs_f32() < seconds {
                std::thread::sleep(Duration::from_millis(8));
                let dt = last.elapsed().as_secs_f32().clamp(1e-4, 0.05);
                last = Instant::now();
                for (i, (sim, link)) in guests.iter_mut().enumerate() {
                    while let Some(news) = link.next(sim) { if let News::World(w) = news { *sim = link::mirror(&w, content.clone()); } }
                    if busy && lines.len() > i && !lines[i].is_empty() { link.say(std::mem::take(&mut lines[i])); }
                    let t = start.elapsed().as_secs_f32();
                    let act = match i { 0 => Input { attack: true, cam_yaw: 2.6, ..Input::default() }, 1 => Input { attack: t % 1.6 < 1.4, cam_yaw: 0.7, aim: Some((sim.player.pos + Vec3::Y * 1.6, Vec3::new(0.6, 0.15, 0.7).normalize())), ..Input::default() }, _ => Input { block: true, cam_yaw: PI + 0.5, ..Input::default() } };
                    link.step(sim, if busy { act } else { Input::default() }, false, dt);
                    sim.events.clear();
                }
                h.game.follow().map_err(|e| format!("{e:?}"))?;
                let cam_yaw = h.game.scene.cam_yaw;
                if h.game.online() { h.game.step(Input { cam_yaw, ..Input::default() }, false, dt); h.game.react(dt); }
            }
            Ok(())
        };
        play(&mut self, 4.0, false)?;
        if !self.game.online() { return Err("could not join".into()); }
        self.load();
        play(&mut self, 0.6, false)?;
        self.pose(0.0, 0.2, 4.6);
        for i in 0..3 { play(&mut self, 0.9, true)?; self.shot(dir, &format!("72-together-{i}"), 0.4, true)?; }
        self.pose(0.35, 0.12, 3.4); play(&mut self, 1.2, true)?; self.shot(dir, "73-together-night", 0.93, true)?;
        self.game.hud.chat.open = true; self.game.hud.chat.text = "응, 지금 갈게".into();
        self.pose(0.0, 0.2, 4.6); self.shot(dir, "74-chat", 0.4, true)?; self.game.hud.chat.open = false;
        println!("{} others in sight, {:.0} ms", self.game.sim.others.len(), self.game.link.as_ref().map_or(0.0, |l| l.ping * 1000.0));
        Ok(())
    }
    fn run(&mut self, input: Input, seconds: f32) {
        let mut first = input;
        for _ in 0..(seconds / DT).round() as usize { self.step(first); (first.interact, first.jump) = (false, false); }
    }
    fn wait(&mut self, seconds: f32) { self.run(Input::default(), seconds); }
    fn pose(&mut self, yaw: f32, pitch: f32, dist: f32) { let s = &mut self.game.scene; (s.cam_yaw, s.cam_pitch, s.cam_dist) = (yaw, pitch, dist); }
    fn shot(&mut self, dir: &Path, name: &str, day: f32, hud: bool) -> Result<(), String> {
        self.load();
        self.game.render(day, &self.view, SIZE);
        if hud {
            let g = &mut self.game;
            let raw = || egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(SIZE.0 as f32, SIZE.1 as f32))), ..Default::default() };
            let view = View { cam_yaw: g.scene.cam_yaw, day, playing: true, fps: 60.0, cam: g.scene.camera(&g.sim), online: g.link.as_ref().map(|l| Online { ping: l.ping, lost: l.state != State::Playing, restarting: l.state == State::Waiting { restarting: true } }) };
            // The first pass only lays things out; textures it created are kept for the second.
            let mut out = g.hud.run(raw(), &mut g.sim, &view);
            let next = g.hud.run(raw(), &mut g.sim, &view);
            out.textures_delta.append(next.textures_delta);
            g.gpu.paint(&g.hud.ctx, egui::FullOutput { textures_delta: out.textures_delta, ..next }, &self.view, SIZE);
        }
        write_png(&dir.join(format!("{name}.png")), &self.game.gpu.read(&self.target), SIZE.0, SIZE.1)
    }

    /// Contact sheet: front, side, back, three-quarter from above; then two views in low light.
    pub fn model(mut self, id: &str, file: &Path) -> Result<(), String> {
        self.wait(0.5);
        const TILE: (u32, u32) = (640, 512);
        let (cols, rows) = (3, 2);
        let target = self.game.gpu.offscreen(TILE);
        let view = target.create_view(&Default::default());
        let mut sheet = vec![255u8; (TILE.0 * cols * TILE.1 * rows * 4) as usize];
        let shots = [(0.45, 0.2, 0.40, 1.0), (PI / 2.0, 0.12, 0.40, 1.0), (PI + 0.4, 0.2, 0.40, 1.0), (-0.7, 0.55, 0.40, 1.0), (0.6, 0.12, 0.40, 0.5), (0.45, 0.2, 0.93, 0.8)];
        for (i, (turn, pitch, day, near)) in shots.into_iter().enumerate() {
            let (mut frame, size) = self.game.scene.exhibit(&mut self.game.gpu, &self.game.sim, id, turn)?;
            let env = environment(&self.game.sim, day, 0.002);
            if day > 0.8 { frame.light(self.game.sim.player.pos + Vec3::new(size * 0.9, size * 0.9, size * 1.2), size * 5.0 + 2.0, Vec3::new(1.2, 0.8, 0.42)); }
            // The camera looks along -Z, so the front (+Z) of the model faces it.
            let dir = Vec3::new(0.0, -f32::sin(pitch), -f32::cos(pitch));
            let middle = self.game.sim.player.pos + Vec3::Y * size * if id.starts_with("item/") { 1.0 } else { 0.48 };
            let cam = gpu::Camera { eye: middle - dir * (size * 2.3 * near + 0.12), dir, fov: 0.8 };
            self.game.gpu.render(&mut frame, &cam, &env, &view, TILE);
            let tile = self.game.gpu.read(&target);
            let (x, y) = (i as u32 % cols * TILE.0 * 4, i as u32 / cols * TILE.1);
            for row in 0..TILE.1 { let (from, to) = ((row * TILE.0 * 4) as usize, ((y + row) * TILE.0 * cols * 4 + x) as usize); sheet[to..to + (TILE.0 * 4) as usize].copy_from_slice(&tile[from..from + (TILE.0 * 4) as usize]); }
        }
        println!("{id}: {} triangles", self.game.gpu.triangles);
        write_png(file, &sheet, TILE.0 * cols, TILE.1 * rows)
    }

    pub fn bench(&mut self, fight: bool) {
        let mut times = Vec::new();
        for i in 0..660 {
            let t = Instant::now();
            if fight { let s = &mut self.game.sim; s.player.hp = 45.0; while s.creatures.len() < 14 { let n = s.creatures.len(); let a = n as f32 * 2.4; let at = s.player.pos + Vec3::new(a.sin(), 0.0, a.cos()) * (4.0 + n as f32 * 0.7); s.spawn_creature(["shardling", "bramble", "wooldrop"][n % 3], at); } }
            self.step(Input { walk: Vec2::Y, ..Input::default() });
            self.game.scene.stream(&mut self.game.gpu, &self.game.sim);
            self.game.render(0.36, &self.view, SIZE);
            let cpu = t.elapsed().as_secs_f32() * 1000.0;
            self.game.gpu.wait();
            if i >= 60 { times.push((t.elapsed().as_secs_f32() * 1000.0, cpu)); }
        }
        let cpu = times.iter().map(|t| t.1).sum::<f32>() / times.len() as f32;
        let mean = times.iter().map(|t| t.0).sum::<f32>() / times.len() as f32;
        times.sort_by(|a, b| a.0.total_cmp(&b.0));
        println!("{} view={} load={:.0}ms frame={mean:.2}ms p99={:.2}ms cpu={cpu:.2}ms tris={}k", self.game.gpu.adapter, self.game.scene.view, self.loaded.as_secs_f32() * 1000.0, times[times.len() * 99 / 100].0, self.game.gpu.triangles / 1000);
    }
}
