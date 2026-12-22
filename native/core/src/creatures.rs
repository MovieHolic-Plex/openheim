//! Creatures: data-driven stats and attacks from `content/creatures.json`, spawning, AI and damage.
use crate::{math::angle_diff, sim::{Event, RADIUS, Sim, forward}};
use glam::{Vec2, Vec3, Vec3Swizzles};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Temper { Timid, Hostile, Boss, /// Travellers: they come by, talk, trade and go on.
    Folk }
/// What a traveller offers: gives `get` for everything in `give`.
#[derive(Clone, Debug, Deserialize)]
pub struct Trade { pub give: IndexMap<String, u32>, pub get: (String, u32) }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AttackKind { Melee, Lunge, Ring, Summon, /// Something flies at the player.
    Spit }

/// One attack: wind up (readable), strike, recover. Seconds.
#[derive(Clone, Debug, Deserialize)]
pub struct Attack {
    pub kind: AttackKind, pub range: f32, pub windup: f32, pub active: f32, pub recover: f32,
    #[serde(default)] pub damage: f32, #[serde(default)] pub reach: f32, #[serde(default)] pub speed: f32, #[serde(default)] pub stomp: bool,
    pub what: Option<String>, /// What it spits burns.
    #[serde(default)] pub burns: bool, #[serde(default)] pub count: u32, #[serde(default)] pub cooldown: f32,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Spawn { pub biomes: Vec<String>, pub day: f32, pub night: f32, pub group: u32, #[serde(rename = "highlandDay")] pub highland_day: Option<f32> }
/// Its look is bodies/<id>.json.
#[derive(Clone, Debug, Deserialize)]
pub struct CreatureDef {
    /// [Korean, English]
    pub name: [String; 2],
    pub hp: f32, pub speed: f32, pub radius: f32, pub height: f32, pub temper: Temper, #[serde(default)] pub sight: f32,
    #[serde(default)] pub drops: IndexMap<String, [u32; 2]>, pub spawn: Option<Spawn>, #[serde(default)] pub attacks: Vec<Attack>, pub light: Option<Vec3>,
    /// Floats this high above ground and water.
    #[serde(default)] pub hover: f32,
    /// Moves like this: "beast", "hulk", "drifter", or the name of another creature.
    pub moves: Option<String>,
    /// Drawn this much larger than its body file.
    #[serde(default = "whole")] pub scale: f32,
    /// Where its light sits on the body; without it, a little above the middle.
    pub lamp: Option<Vec3>,
    /// Calls others of its kind when hurt.
    #[serde(default)] pub pack: bool,
    /// Travellers only: things they say, [Korean, English], and what they trade.
    #[serde(default)] pub lines: Vec<[String; 2]>, #[serde(default)] pub trades: Vec<Trade>,
}
fn whole() -> f32 { 1.0 }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mood { #[default] Idle, Flee, Chase }

/// What drawing and sound read; the skipped fields matter only to whoever runs the world.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Creature {
    pub id: u32, pub kind: String, pub pos: Vec3, pub yaw: f32, pub hp: f32, #[serde(skip)] pub vel: Vec2, pub mood: Mood,
    /// Smoothed speed 0..1 and distance-driven walk phase in radians.
    pub pace: f32, pub gait: f32,
    /// Current attack (index into the definition), its wind-up 0..1 and its strike 0..1.
    pub attack: Option<usize>, pub wind: f32, pub strike: f32,
    /// 1 right after being hit, fading out; seconds of stagger left; 0 alive, 0..1 while dying.
    pub flash: f32, pub stun: f32, pub dying: f32,
    /// Seconds it keeps burning.
    pub burn: f32,
    /// Random 0..10, to keep animations out of step.
    pub seed: f32,
    /// Id of the player it is after.
    #[serde(skip)] pub target: u32,
    /// What the AI remembers: seconds left in this mood, seconds into the attack, rest before the next one.
    #[serde(skip)] pub mood_left: f32, #[serde(skip)] pub attack_t: f32, #[serde(skip)] pub rest: f32,
    /// Where it wanders, and whether it walks or grazes.
    #[serde(skip)] pub heading: f32, #[serde(skip)] pub walking: bool,
    /// The current attack has landed, its stomp has sounded.
    #[serde(skip)] pub landed: bool, #[serde(skip)] pub stomped: bool,
    /// Seconds until each attack may be used again.
    #[serde(skip)] pub cooldowns: Vec<f32>,
}
impl Creature {
    pub fn alive(&self) -> bool { self.dying == 0.0 }
    /// Is this point in or right next to its body?
    pub fn contains(&self, d: &CreatureDef, p: Vec3) -> bool { p.xz().distance(self.pos.xz()) < d.radius + 0.25 && p.y > self.pos.y - 0.2 && p.y < self.pos.y + d.height + 0.2 }
    pub fn stagger(&mut self, seconds: f32) { self.stun = seconds; self.attack = None; (self.wind, self.strike, self.stomped) = (0.0, 0.0, false); }
}
/// A shock wave rolling outward from the boss; jump over it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ring { pub pos: Vec3, pub r: f32, pub damage: f32, /// Players it has already passed.
    pub hit: Vec<u32> }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Arrow { pub kind: Missile, /// Key of whoever shot it.
    #[serde(skip)] pub by: String, pub pos: Vec3, pub vel: Vec3, pub damage: f32, pub stuck: bool, pub life: f32 }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Missile { #[default] Arrow, /// Sets its target on fire.
    FireArrow, Spit, Ember, Firepot }
impl Missile { pub fn hostile(self) -> bool { matches!(self, Self::Spit | Self::Ember) } }

const MOST: usize = 14;
const MOST_OF_A_KIND: usize = 5;
/// Creatures this far away are forgotten.
const FAR: f32 = 95.0;
const SPAWN_EVERY: f32 = 1.6;
/// Metres per second at which a shock wave spreads.
pub const RING_SPEED: f32 = 11.0;

pub(crate) fn ease(rate: f32, dt: f32) -> f32 { (rate * dt).min(1.0) }
pub(crate) fn turn(yaw: &mut f32, to: f32, k: f32) { *yaw += angle_diff(*yaw, to) * k.min(1.0); }
pub(crate) fn bearing(from: Vec3, to: Vec3) -> f32 { (to.x - from.x).atan2(to.z - from.z) }

impl Sim {
    /// Put a creature on the ground. Returns its index in `creatures`.
    pub fn spawn_creature(&mut self, kind: &str, at: Vec3) -> usize {
        let def = &self.content.creatures[kind];
        let (hp, attacks) = (def.hp, def.attacks.len());
        let yaw = self.rng.range(0.0, TAU);
        self.next_creature += 1;
        self.creatures.push(Creature { id: self.next_creature, kind: kind.into(), pos: Vec3::new(at.x, self.ground(at), at.z), yaw, heading: yaw, hp, seed: self.rng.range(0.0, 10.0), mood_left: self.rng.range(0.0, 3.0), cooldowns: vec![0.0; attacks], ..Creature::default() });
        self.creatures.len() - 1
    }

    fn try_spawn(&mut self) {
        let playing = self.present();
        let crowd = playing.len();
        if crowd == 0 || self.creatures.len() >= (MOST + 6 * (crowd - 1)).min(40) { return; }
        let around = playing[(self.rng.next() * crowd as f64) as usize];
        let (a, r) = (self.rng.range(0.0, TAU), self.rng.range(38.0, 68.0));
        let mut at = self.player_at(around).pos + Vec3::new(a.sin(), 0.0, a.cos()) * r;
        at.y = self.ground(at);
        let (x, z) = (f64::from(at.x), f64::from(at.z));
        let home = self.spawn.iter().chain(self.others.iter().filter_map(|o| o.spawn.as_ref())).any(|s| s.distance(at) < 30.0) || self.nearest(at).is_some_and(|i| self.player_at(i).pos.distance(at) < 30.0);
        let biome = self.terrain.biome(x, z, self.terrain.height(x, z)).key();
        if at.y < if biome == "fen" { -0.3 } else { 1.0 } || at.xz().length() < 30.0 || home || self.terrain.ring_distance(x, z) < 30.0 || self.building.near(at, 18.0).next().is_some() { return; }
        let content = self.content.clone();
        let options: Vec<(&String, &Spawn)> = content.creatures.iter().filter(|(_, d)| d.temper != Temper::Folk).filter_map(|(k, d)| Some((k, d.spawn.as_ref().filter(|s| s.biomes.iter().any(|b| b == biome))?))).collect();
        if options.is_empty() { return; }
        let (kind, s) = options[(self.rng.next() * options.len() as f64) as usize];
        let chance = if self.is_night() { s.night } else { s.highland_day.filter(|_| biome == "highland").unwrap_or(s.day) };
        if self.rng.next() as f32 >= chance || self.creatures.iter().filter(|c| &c.kind == kind).count() >= MOST_OF_A_KIND + 2 * (crowd - 1) { return; }
        for i in 0..s.group { self.spawn_creature(kind, at + Vec3::new(i as f32 * 1.7, 0.0, i as f32)); }
    }

    /// Hurt a creature. Staggered and unaware ones take 1.8 times as much.
    pub fn hit_creature(&mut self, i: usize, amount: f32, from: Vec3, knock: f32) {
        let content = self.content.clone();
        let luck = self.rng.range(0.9, 1.1);
        let c = &mut self.creatures[i];
        if !c.alive() || content.creatures[&c.kind].temper == Temper::Folk { return; }
        let def = &content.creatures[&c.kind];
        let timid = def.temper == Temper::Timid;
        let open = c.stun > 0.0 || (!timid && c.mood == Mood::Idle);
        let amount = (amount * luck * if open { 1.8 } else { 1.0 }).round();
        c.hp -= amount; c.flash = 1.0;
        c.vel = (c.pos - from).xz().normalize_or_zero() * if def.temper == Temper::Boss { 0.0 } else { 5.0 * knock };
        (c.mood, c.mood_left) = (if timid { Mood::Flee } else { Mood::Chase }, 6.0);
        let at = c.pos + Vec3::Y * def.height * 0.6;
        let dead = c.hp <= 0.0;
        if dead { c.dying = 0.001; c.attack = None; (c.wind, c.strike) = (0.0, 0.0); }
        let (kind, near) = (c.kind.clone(), c.pos);
        self.events.push(Event::HitCreature { at, amount });
        if def.pack { for o in self.creatures.iter_mut().filter(|o| o.kind == kind && o.alive() && o.pos.distance(near) < 16.0) { (o.mood, o.mood_left) = (Mood::Chase, 6.0); } }
        if !dead { return; }
        let (kind, pos) = (self.creatures[i].kind.clone(), self.creatures[i].pos);
        self.events.push(Event::Killed { kind, at: pos });
        for (item, [lo, hi]) in &def.drops {
            let n = lo + (self.rng.next() * f64::from(hi - lo + 1)) as u32;
            if n > 0 { self.drop_item(item, n, pos + Vec3::Y); }
        }
    }

    pub(crate) fn update_creatures(&mut self, dt: f32) {
        self.spawn_wait -= dt;
        if self.spawning && self.spawn_wait < 0.0 { self.spawn_wait = SPAWN_EVERY; self.try_spawn(); self.try_visit(SPAWN_EVERY); }
        let content = self.content.clone();
        // Summoned creatures join at the end of the list and start next tick.
        for i in 0..self.creatures.len() {
            let mut c = std::mem::take(&mut self.creatures[i]);
            let def = &content.creatures[&c.kind];
            if c.alive() {
                // It turns to whoever is closest, but finishes a blow it has begun.
                let seat = self.seat_of(c.target).filter(|s| c.attack.is_some() && self.present().contains(s)).or_else(|| self.nearest(c.pos)).expect("someone is playing");
                self.seated(seat, |s| { c.target = s.id; if def.temper == Temper::Folk { s.visit(&mut c, def, dt); } else { s.live(&mut c, def, i, dt); } });
            } else { c.flash = (c.flash - dt * 6.0).max(0.0); c.dying += dt * if def.temper == Temper::Boss { 0.35 } else { 1.3 }; }
            let burn = if c.alive() { c.burn } else { 0.0 };
            c.burn = (c.burn - dt).max(0.0);
            let from = c.pos;
            self.creatures[i] = c;
            // Twice a second the fire bites.
            if burn > 0.0 && (burn * 2.0).floor() != ((burn - dt) * 2.0).floor() { self.hit_creature(i, 3.0, from, 0.0); }
        }
        let players: Vec<Vec3> = self.present().into_iter().map(|i| self.player_at(i).pos).collect();
        self.creatures.retain(|c| c.dying < 1.0 && !(content.creatures[&c.kind].temper == Temper::Folk && c.mood_left < -40.0) && (content.creatures[&c.kind].temper == Temper::Boss || players.iter().any(|p| c.pos.xz().distance(p.xz()) < FAR)));
        self.roll_rings(dt);
    }

    fn live(&mut self, c: &mut Creature, def: &CreatureDef, i: usize, dt: f32) {
        c.flash = (c.flash - dt * 6.0).max(0.0);
        c.rest -= dt; c.mood_left -= dt;
        for k in &mut c.cooldowns { *k -= dt; }
        let (boss, me) = (def.temper == Temper::Boss, self.player.pos);
        let (d, to_player) = (c.pos.xz().distance(me.xz()), bearing(c.pos, me));
        let (mut speed, mut face) = (0.0, c.yaw);
        if c.stun > 0.0 { c.stun = (c.stun - dt).max(0.0); }
        else if let Some(k) = c.attack { speed = self.attack(c, def, &def.attacks[k], dt); face = c.yaw; }
        else {
            // Things behind it are noticed at half the distance.
            let sees = def.sight * if angle_diff(c.yaw, to_player).abs() < 1.3 { 1.0 } else { 0.5 };
            match c.mood {
                _ if def.temper == Temper::Timid && d < 7.0 => (c.mood, c.mood_left) = (Mood::Flee, 3.0),
                Mood::Idle if def.temper != Temper::Timid && d < sees => c.mood = Mood::Chase,
                Mood::Flee if c.mood_left < 0.0 => c.mood = Mood::Idle,
                Mood::Chase if d > def.sight * 2.2 => c.mood = Mood::Idle,
                _ => {}
            }
            match c.mood {
                Mood::Flee => { face = to_player + PI + (c.seed + self.time * 1.5).sin() * 0.7; speed = def.speed; }
                Mood::Chase => {
                    face = to_player;
                    let choice = if c.rest < 0.0 && angle_diff(c.yaw, to_player).abs() < 0.5 { self.choose(c, def, d) } else { None };
                    if let Some(k) = choice { self.begin(c, def, k); }
                    else if d > def.radius + 1.1 { speed = def.speed * if boss && c.hp < def.hp / 2.0 { 1.45 } else { 1.0 }; }
                }
                Mood::Idle => {
                    if c.mood_left < 0.0 { c.mood_left = self.rng.range(2.0, 6.0); c.heading = c.yaw + self.rng.range(-1.5, 1.5); c.walking = self.rng.next() < 0.55; }
                    face = c.heading;
                    if c.walking { speed = def.speed * 0.28; }
                }
            }
        }
        turn(&mut c.yaw, face, dt * if boss { 1.6 } else { 6.0 });

        let step = (forward(c.yaw) * speed + c.vel) * dt;
        c.vel *= (-dt * 5.0).exp();
        let next = c.pos + Vec3::new(step.x, 0.0, step.y);
        let h = self.ground(next);
        // No swimming and no climbing cliffs, unless it floats.
        if def.hover > 0.0 || (h > -0.6 && h - c.pos.y < 1.6) { c.pos = next; } else if c.mood == Mood::Idle { c.heading = c.yaw + 2.0; }
        if !boss && def.hover == 0.0 { for q in self.props_near(c.pos, 2.0) {
            let (r, away) = (self.content.props[&q.kind].radius * q.scale, c.pos.xz() - q.pos.xz());
            if r > 0.0 && away.length() < r + 0.4 { let push = away.normalize_or(Vec2::X) * (r + 0.4 - away.length()); c.pos += Vec3::new(push.x, 0.0, push.y); }
        } }
        for (j, o) in self.creatures.iter().enumerate() {
            if j == i || !o.alive() { continue; }
            let (r, away) = (def.radius + self.content.creatures[&o.kind].radius, c.pos.xz() - o.pos.xz());
            if away.length() < r { let push = away.normalize_or(Vec2::X) * (r - away.length()) * 0.5; c.pos += Vec3::new(push.x, 0.0, push.y); }
        }
        let (floor, _) = self.building.collide(&self.content, &mut c.pos, def.radius.min(0.9), def.height);
        let rest = if def.hover > 0.0 { self.ground(c.pos).max(floor).max(0.0) + def.hover + (self.time * 1.1 + c.seed).sin() * 0.25 } else { self.ground(c.pos).max(floor) };
        c.pos.y += (rest - c.pos.y) * ease(12.0, dt);
        c.pace += ((speed / def.speed).min(1.0) - c.pace) * ease(8.0, dt);
        c.gait += speed * dt * if boss { 1.1 } else { 2.4 };
    }

    fn choose(&mut self, c: &Creature, def: &CreatureDef, d: f32) -> Option<usize> {
        let mut ready = vec![];
        for (k, a) in def.attacks.iter().enumerate() {
            // The shock wave is for players who keep their distance.
            if d < a.range + RADIUS && c.cooldowns.get(k).is_none_or(|t| *t <= 0.0) && (a.kind != AttackKind::Ring || d > 5.0 || self.rng.next() < 0.02) { ready.push(k); }
        }
        if ready.is_empty() { None } else { Some(ready[(self.rng.next() * ready.len() as f64) as usize]) }
    }
    fn begin(&mut self, c: &mut Creature, def: &CreatureDef, k: usize) {
        let a = &def.attacks[k];
        c.attack = Some(k); c.attack_t = 0.0; (c.landed, c.stomped) = (false, false);
        c.cooldowns.resize(def.attacks.len(), 0.0);
        c.cooldowns[k] = a.cooldown;
        if matches!(a.kind, AttackKind::Ring | AttackKind::Summon) { self.events.push(Event::Bell { at: c.pos }); }
    }

    /// Advance the current attack. Returns how fast it carries the creature forward.
    fn attack(&mut self, c: &mut Creature, def: &CreatureDef, a: &Attack, dt: f32) -> f32 {
        let me = self.player.pos;
        c.attack_t += dt;
        if c.attack_t < a.windup {
            c.wind = c.attack_t / a.windup;
            // Late in the wind-up it commits to a direction, so stepping aside works.
            turn(&mut c.yaw, bearing(c.pos, me), dt * if c.wind < 0.75 { 5.0 } else { 0.5 });
            return 0.0;
        }
        c.wind = 0.0;
        let t = c.attack_t - a.windup;
        if t >= a.active {
            c.strike = (1.0 - (t - a.active) * 4.0).max(0.0);
            if t > a.active + a.recover { c.attack = None; c.strike = 0.0; c.rest = self.rng.range(0.3, 1.0); }
            return 0.0;
        }
        c.strike = t / a.active;
        if a.stomp && c.strike > 0.5 && !c.stomped { c.stomped = true; self.events.push(Event::Stomp { at: c.pos }); }
        if c.landed { return if a.kind == AttackKind::Lunge { a.speed } else { 0.0 }; }
        match a.kind {
            AttackKind::Spit => {
                c.landed = true;
                let from = c.pos + Vec3::Y * def.height * 0.7 + { let f = forward(c.yaw) * (def.radius + 0.2); Vec3::new(f.x, 0.0, f.y) };
                for n in 0..a.count.max(1) {
                    let to = me + Vec3::Y * 0.9 - from;
                    // Aimed a little high, since it falls on the way.
                    let t = to.length() / a.speed;
                    let wide = if n == 0 { 0.0 } else { self.rng.range(-3.0, 3.0) };
                    self.arrows.push(Arrow { kind: if a.burns { Missile::Ember } else { Missile::Spit }, by: String::new(), pos: from, vel: to.normalize_or(Vec3::Z) * a.speed + Vec3::Y * (4.5 * t) + Vec3::new(wide, 0.0, wide), damage: a.damage, stuck: false, life: 5.0 });
                }
                self.events.push(Event::Spat { at: from });
            }
            AttackKind::Ring => { c.landed = true; self.rings.push(Ring { pos: c.pos, r: 2.0, damage: a.damage, hit: vec![] }); self.events.push(Event::Stomp { at: c.pos }); }
            AttackKind::Summon => {
                c.landed = true;
                if let Some(what) = &a.what { for n in 0..a.count {
                    let f = forward(n as f32 * 3.0 + c.yaw) * 5.0;
                    let s = self.spawn_creature(what, c.pos + Vec3::new(f.x, 0.0, f.y));
                    self.creatures[s].mood = Mood::Chase;
                } }
            }
            AttackKind::Melee | AttackKind::Lunge => {
                let reach = if a.kind == AttackKind::Lunge { def.radius + 0.8 } else { a.reach };
                // Everyone in the way is struck; one perfect guard is enough to throw it off balance.
                let mut turned = false;
                for seat in self.present() {
                    let p = self.player_at(seat).pos;
                    let ahead = angle_diff(c.yaw, bearing(c.pos, p)).abs() < 1.1;
                    if ahead && (!a.stomp || c.stomped) && c.pos.xz().distance(p.xz()) < reach + RADIUS && c.pos.distance(p) < reach + 2.0 {
                        c.landed = true;
                        turned |= self.seated(seat, |s| s.hurt(a.damage, c.pos, true));
                    }
                }
                if turned { c.stagger(if def.temper == Temper::Boss { 1.2 } else { 2.0 }); return 0.0; }
            }
        }
        if a.kind == AttackKind::Lunge { a.speed } else { 0.0 }
    }

    fn roll_rings(&mut self, dt: f32) {
        for r in &mut self.rings { r.r += dt * RING_SPEED; }
        for seat in self.present() { self.seated(seat, |s| {
            let me = s.player.pos;
            if me.y - s.ground(me) >= 0.55 { return; }
            let mut hits = vec![];
            for r in &mut s.rings { if !r.hit.contains(&s.id) && (r.pos.xz().distance(me.xz()) - r.r).abs() < 0.7 { r.hit.push(s.id); hits.push((r.damage, r.pos)); } }
            for (damage, from) in hits { s.hurt(damage, from, false); }
        }); }
        self.rings.retain(|r| r.r < 26.0);
    }

    /// First thing under the crosshair, so arrows leaving the player meet it.
    pub(crate) fn aimed_at(&self, eye: Vec3, dir: Vec3) -> Vec3 {
        let mut t = eye.distance(self.player.pos + Vec3::Y * 1.45) + 1.0;
        while t < 60.0 {
            let p = eye + dir * t;
            if p.y < self.ground(p) || self.building.at(&self.content, p).is_some() || self.creatures.iter().any(|c| c.alive() && c.contains(&self.content.creatures[&c.kind], p)) { return p; }
            t += 0.25;
        }
        eye + dir * 60.0
    }
    pub(crate) fn shoot(&mut self, draw: f32, damage: f32, aim: Option<(Vec3, Vec3)>) {
        let from = self.player.pos + Vec3::Y * 1.45;
        let f = forward(self.player.yaw);
        let ahead = Vec3::new(f.x, 0.0, f.y);
        let dir = aim.map_or(ahead, |(eye, dir)| (self.aimed_at(eye, dir) - from).normalize_or(ahead));
        let kind = if self.held().and_then(|i| self.content.items[i].weapon).is_some_and(|w| w.burns) { Missile::FireArrow } else { Missile::Arrow };
        self.arrows.push(Arrow { kind, by: self.key.clone(), pos: from + dir * 0.6, vel: dir * (14.0 + 32.0 * draw), damage: damage * (0.4 + draw * 0.8), stuck: false, life: 6.0 });
        self.events.push(Event::Shot);
    }
    pub(crate) fn fly_arrows(&mut self, dt: f32) {
        const STEPS: u8 = 4;
        let content = self.content.clone();
        let h = dt / f32::from(STEPS);
        let mut arrows = std::mem::take(&mut self.arrows);
        for a in &mut arrows {
            a.life -= dt;
            if a.stuck { continue; }
            let trunks = self.props_near(a.pos, 4.0);
            for _ in 0..STEPS {
                a.vel.y -= 9.0 * h;
                a.pos += a.vel * h;
                if a.kind.hostile() {
                    let hit = self.present().into_iter().find(|&s| { let p = self.player_at(s).pos; p.xz().distance(a.pos.xz()) < 0.6 && a.pos.y > p.y - 0.1 && a.pos.y < p.y + 1.9 });
                    if let Some(seat) = hit { let from = a.pos - a.vel; self.seated(seat, |s| s.hurt(a.damage, from, true)); a.life = 0.0; break; }
                } else if let Some(i) = self.creatures.iter().position(|c| c.alive() && content.creatures[&c.kind].temper != Temper::Folk && c.contains(&content.creatures[&c.kind], a.pos)) {
                    if a.kind == Missile::Firepot { self.explode(a.pos, a.damage, &a.by); a.life = 0.0; break; }
                    if a.kind == Missile::FireArrow { self.creatures[i].burn = 4.0; }
                    self.hit_creature(i, a.damage, a.pos - a.vel, 0.7);
                    a.life = 0.0;
                    break;
                }
                let trunk = trunks.iter().any(|q| { let r = content.props[&q.kind].radius * q.scale; a.pos.xz().distance(q.pos.xz()) < r && a.pos.y < q.pos.y + 3.0 });
                if trunk || a.pos.y < self.ground(a.pos) || self.building.at(&content, a.pos).is_some() {
                    if a.kind == Missile::Firepot { self.explode(a.pos, a.damage, &a.by); }
                    if !matches!(a.kind, Missile::Arrow | Missile::FireArrow) { a.life = 0.0; break; }
                    a.stuck = true;
                    // Some arrows survive and can be picked up again.
                    if self.rng.next() < 0.6 { a.life = 0.0; self.drop_item("arrow", 1, a.pos); }
                    break;
                }
            }
        }
        arrows.retain(|a| a.life > 0.0);
        self.arrows = arrows;
    }
}
