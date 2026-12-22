//! What players do to the land and the land to them: digging, fallen trunks, blasts, cold, mud, crops and travellers.
use crate::{building::Piece, content::{PropDef, Weapon}, creatures::{Arrow, Creature, CreatureDef, Missile, Mood, Temper, ease, turn}, math::angle_diff, sim::{Event, Input, Refusal, Request, Sim, YARD, flat, forward}, terrain::{Biome, Prop, Spot}};
use glam::{Vec3, Vec3Swizzles};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

/// Strokes with a shovel, in place of the step of a combination.
pub const DIG: u8 = 3;
pub const FILL: u8 = 4;
pub const LEVEL: u8 = 5;
/// How far down and up the ground can be moved, and the highest step between neighbouring spots.
const DEEPEST: f32 = -5.0;
const HIGHEST: f32 = 4.0;
const STEEPEST: f32 = 1.6;
/// Heaped soil slides sooner than cut ground.
const HEAP: f32 = 0.95;
/// How far a shovel reaches.
pub const SPADE: f32 = 4.2;
/// Seconds a traveller stays.
const STAY: f32 = 260.0;

/// A felled trunk. It rolls downhill, and falls into pieces under an axe.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Log {
    pub id: u32,
    /// The tree it came from.
    pub kind: String,
    /// Middle of the trunk, and the direction it points.
    pub pos: Vec3, pub yaw: f32, pub len: f32, pub r: f32,
    /// Slope along its length, and how far it has rolled, in radians.
    pub tilt: f32, pub roll: f32,
    /// Metres per second sideways.
    pub speed: f32, pub hp: f32,
    #[serde(skip)] pub loot: Vec<(String, u32)>,
}
impl Log {
    fn side(&self) -> Vec3 { flat(forward(self.yaw + PI / 2.0)) }
    /// Distance on the map from the trunk's middle line.
    fn away(&self, p: Vec3) -> f32 {
        let (d, f) = (p.xz() - self.pos.xz(), forward(self.yaw));
        (d - f * d.dot(f).clamp(-self.len / 2.0, self.len / 2.0)).length()
    }
}

impl Sim {
    pub fn is_digging(&self) -> bool { self.held().is_some_and(|i| self.content.items[i].tool.as_ref().is_some_and(|t| t.kind == "shovel")) }

    /// Where a shovel would bite: the ground under the crosshair, if it is close enough.
    pub fn dig_spot(&self, aim: Option<(Vec3, Vec3)>) -> Vec3 {
        let me = self.player.pos;
        let ahead = me + flat(forward(self.player.yaw)) * 1.3;
        let mut spot = Vec3::new(ahead.x, self.ground(ahead), ahead.z);
        if let Some((eye, dir)) = aim {
            let mut t = 0.0;
            while t < 16.0 {
                let p = eye + dir * t;
                if p.y < self.ground(p) { if p.distance(me + Vec3::Y) < SPADE { spot = Vec3::new(p.x, self.ground(p), p.z); } break; }
                t += 0.1;
            }
        }
        spot
    }
    /// Why the ground here must stay as it is.
    pub fn may_dig(&self, at: Vec3) -> Option<Refusal> {
        if at.xz().length() < 8.0 || self.terrain.ring_distance(f64::from(at.x), f64::from(at.z)) < 18.0 { return Some(Refusal::Sacred); }
        self.building.near(at, YARD).any(|p| !self.may_touch(p)).then_some(Refusal::NotYours)
    }
    pub(crate) fn dig(&mut self, work: u8, aim: Option<(Vec3, Vec3)>) {
        let at = self.dig_spot(aim);
        if let Some(r) = self.may_dig(at) { self.events.push(Event::Refused(r)); return; }
        if work == FILL && !self.bag.remove("soil", 1) { self.events.push(Event::Refused(Refusal::NoMaterials)); return; }
        let feet = self.player.pos.y;
        let moved = self.shape_ground(at, 1.6, |now, k| match work {
            DIG => now - 0.42 * k,
            FILL => now + 0.42 * k,
            _ => now + (feet - now).clamp(-0.4, 0.4) * k.sqrt(),
        });
        if !moved { if work == FILL { self.bag.add(&self.content.clone(), "soil", 1); } return; }
        self.events.push(Event::Dug { at, up: work == FILL });
        if work != DIG { return; }
        // Soil goes straight into the pack; anything else lies in the hole.
        let content = self.content.clone();
        self.bag.add(&content, "soil", 1);
        let (x, z) = (f64::from(at.x), f64::from(at.z));
        let biome = self.terrain.biome(x, z, self.terrain.height(x, z)).key();
        for (item, chance) in content.digs.get(biome).into_iter().flatten() { if (self.rng.next() as f32) < *chance { self.drop_item(item, 1, at + Vec3::Y * 0.3); break; } }
    }
    /// Give every spot around `at` a new height. `to` gets the height now and 1 in the middle .. 0 at the edge. Returns whether anything moved.
    fn shape_ground(&mut self, at: Vec3, r: f32, to: impl Fn(f32, f32) -> f32) -> bool {
        let reach = r.ceil() as i32;
        let (cx, cz) = (at.x.round() as i32, at.z.round() as i32);
        let mut changed = false;
        for z in cz - reach..=cz + reach { for x in cx - reach..=cx + reach {
            let (fx, fz) = (f64::from(x), f64::from(z));
            let k = 1.0 - ((x as f32 - at.x).hypot(z as f32 - at.z) / r).powi(2);
            if k <= 0.05 { continue; }
            let (now, raised) = (self.terrain.ground_at(fx, fz) as f32, self.terrain.raised(fx, fz) as f32);
            let mut next = to(now, k);
            // Loose ground does not stand as a cliff.
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let beside = self.terrain.ground_at(f64::from(x + dx), f64::from(z + dz)) as f32;
                if (next - beside).abs() > (now - beside).abs() { next = next.clamp(beside - STEEPEST, beside + HEAP).clamp(next.min(now), next.max(now)); }
            }
            let by = ((raised + next - now).clamp(DEEPEST, HIGHEST) * 100.0).round() / 100.0;
            if (by - raised).abs() < 0.01 { continue; }
            self.terrain.raise((x, z), by);
            if self.vacant || !self.others.is_empty() { self.turned.push((x, z)); }
            changed = true;
        } }
        if changed { self.after_digging(at); }
        changed
    }
    /// Houses, trees and trunks notice that the ground has moved.
    fn after_digging(&mut self, at: Vec3) {
        if self.building.near(at, 8.0).next().is_some() {
            let lost = self.with_ground(|b, c, g| b.settle(c, g));
            if let Some(first) = lost.first() { self.events.push(Event::Collapsed { at: first.pos, n: lost.len() }); }
            for p in lost { self.spill(p, 0.5); }
        }
        for q in self.props_near(at, 3.0) {
            let (tree, hole) = (self.content.props[&q.kind].tree.is_some(), self.terrain.raised(f64::from(q.pos.x), f64::from(q.pos.z)));
            if tree && hole < -0.9 { let away = q.pos.xz() - at.xz(); let yaw = if away.length() > 0.1 { (-away.x).atan2(-away.y) } else { q.yaw }; let by = self.key.clone(); self.hit_tree(q, f32::INFINITY, yaw, by); }
        }
    }
    /// In a mirror: ground as the server describes it.
    pub fn put_ground(&mut self, spots: &[(Spot, i16)]) { for (at, by) in spots { self.terrain.raise(*at, f32::from(*by) / 100.0); } }

    // Stumps and trunks.

    /// Stumps within `r`: the trees that stood there.
    pub fn stumps_near(&self, pos: Vec3, r: f32) -> Vec<Prop> {
        if self.stumps.is_empty() { return vec![]; }
        let c = |v: f32| (v / crate::terrain::CHUNK as f32).floor() as i32;
        let mut out = vec![];
        for cz in c(pos.z - r)..=c(pos.z + r) { for cx in c(pos.x - r)..=c(pos.x + r) {
            if !self.stumps.iter().any(|s| (s.0, s.1) == (cx, cz)) { continue; }
            out.extend(self.terrain.props((cx, cz)).iter().filter(|p| self.stumps.contains(&p.id) && p.pos.xz().distance(pos.xz()) < r).cloned());
        } }
        out
    }
    pub(crate) fn clear_stumps(&mut self, pos: Vec3, r: f32) { for s in self.stumps_near(pos, r) { self.stumps.remove(&s.id); self.regrow.remove(&s.id); } }
    /// Take out the stump ahead with an axe or a shovel, so that no tree comes back. False when there is none.
    pub(crate) fn grub_stump(&mut self, weapon: Weapon) -> bool {
        if !self.held().is_some_and(|i| self.content.items[i].tool.as_ref().is_some_and(|t| t.kind == "axe" || t.kind == "shovel")) { return false; }
        let (pos, yaw) = (self.player.pos, self.player.yaw);
        let ahead = |p: &Prop| { let to = p.pos - pos; to.length() < 0.6 || angle_diff(yaw, to.x.atan2(to.z)).abs() < 0.9 };
        let Some(s) = self.stumps_near(pos, weapon.reach + 0.2).into_iter().filter(ahead).min_by(|a, b| a.pos.distance(pos).total_cmp(&b.pos.distance(pos))) else { return false };
        self.events.push(Event::Chop { at: s.pos + Vec3::Y * 0.3 });
        let taken = self.damage.entry(s.id).or_default();
        *taken += weapon.damage;
        if *taken < 34.0 { return true; }
        self.damage.remove(&s.id); self.stumps.remove(&s.id); self.regrow.remove(&s.id);
        self.events.push(Event::Split { at: s.pos });
        self.drop_item("wood", 1, s.pos + Vec3::Y * 0.4);
        true
    }

    /// The crown breaks on landing; what stays is the trunk with everything that can be had from it.
    pub(crate) fn lay_log(&mut self, tree: &Prop, yaw: f32, len: f32, def: &PropDef) {
        let mut loot: Vec<(String, u32)> = def.drops.iter().map(|(i, [lo, hi])| (i.clone(), lo + (self.rng.next() * f64::from(hi - lo + 1)) as u32)).filter(|l| l.1 > 0).collect();
        loot.sort();
        let len = (len * 0.72).max(2.0);
        let pos = tree.pos + flat(forward(yaw)) * (len / 2.0 + 0.4);
        self.next_log += 1;
        let mut log = Log { id: self.next_log, kind: tree.kind.clone(), pos, yaw, len, r: (def.radius * tree.scale * 0.85).clamp(0.2, 0.5), tilt: 0.0, roll: 0.0, speed: 0.0, hp: def.hp * 0.45, loot };
        self.rest_log(&mut log);
        self.logs.push(log);
        // Nobody needs a world full of trunks.
        if self.logs.len() > 60 { let old = self.logs.remove(0); self.burst(old); }
    }
    fn rest_log(&self, l: &mut Log) {
        let f = flat(forward(l.yaw)) * l.len * 0.42;
        let (a, b) = (self.ground(l.pos + f).max(-0.35), self.ground(l.pos - f).max(-0.35));
        l.tilt = (a - b).atan2(l.len * 0.84);
        l.pos.y = ((a + b) / 2.0).max(self.ground(l.pos).max(-0.35)) + l.r * 0.85;
    }
    pub(crate) fn roll_logs(&mut self, dt: f32) {
        let mut logs = std::mem::take(&mut self.logs);
        for l in &mut logs {
            let side = l.side();
            let slope = (self.ground(l.pos + side * 0.7) - self.ground(l.pos - side * 0.7)) / 1.4;
            // Bark grips until the slope is steep enough or it already rolls.
            if l.speed.abs() < 0.05 && slope.abs() < 0.24 { l.speed = 0.0; continue; }
            l.speed += (-slope * 9.0 - l.speed * 0.55 - l.speed.signum() * 0.5) * dt;
            l.speed = l.speed.clamp(-9.0, 9.0);
            let mut next = l.pos + side * l.speed * dt;
            let blocked = self.props_near(next, l.len / 2.0 + 1.0).iter().any(|q| { let d = &self.content.props[&q.kind]; d.radius > 0.0 && l.away(q.pos) < d.radius * q.scale + l.r * 0.5 })
                || self.building.at(&self.content, next + Vec3::Y * 0.1).is_some() || self.ground(next) < -0.9;
            if blocked { l.speed *= -0.25; if l.speed.abs() < 0.4 { l.speed = 0.0; } next = l.pos; }
            l.roll += l.speed * dt / l.r;
            l.pos = next;
            self.rest_log(l);
            if l.speed.abs() < 2.4 { continue; }
            let (from, blow) = (l.pos - side * l.speed.signum(), l.speed.abs() * 5.0);
            for seat in self.present() { let p = self.player_at(seat).pos; if l.away(p) < l.r + 0.4 && p.y < l.pos.y + 0.6 { self.seated(seat, |s| s.hurt(blow, from, false)); } }
            for i in 0..self.creatures.len() {
                let c = &self.creatures[i];
                if c.alive() && c.flash < 0.05 && l.away(c.pos) < l.r + self.content.creatures[&c.kind].radius && c.pos.y < l.pos.y + 0.6 { self.hit_creature(i, blow * 1.6, from, 1.2); }
            }
        }
        self.logs = logs;
    }
    /// Top of a trunk one stands on or steps over.
    pub(crate) fn log_top(&self, p: Vec3) -> f32 { self.logs.iter().filter(|l| l.away(p) < l.r + 0.12 && p.y > l.pos.y - l.r - 0.7).map(|l| l.pos.y + l.r * 0.8).filter(|top| p.y > top - 0.75).fold(f32::NEG_INFINITY, f32::max) }
    /// Chop the trunk ahead. False when there is none.
    pub(crate) fn chop_log(&mut self, weapon: Weapon) -> bool {
        let (pos, yaw) = (self.player.pos, self.player.yaw);
        let tip = pos + flat(forward(yaw)) * 1.1;
        let Some(i) = (0..self.logs.len()).filter(|i| self.logs[*i].away(tip) < weapon.reach - 0.9 && (self.logs[*i].pos.y - pos.y).abs() < 2.0).min_by(|a, b| self.logs[*a].away(tip).total_cmp(&self.logs[*b].away(tip))) else { return false };
        // A standing tree closer than the trunk comes first.
        let tier = self.content.props[&self.logs[i].kind].tier;
        let axe = self.held().and_then(|i| self.content.items[i].tool.as_ref()).is_some_and(|t| t.kind == "axe" && t.tier >= tier);
        if self.props_near(pos, 3.0).iter().any(|q| { let to = q.pos - pos; self.content.props[&q.kind].hp > 0.0 && to.xz().length() < self.logs[i].away(pos) && angle_diff(yaw, to.x.atan2(to.z)).abs() < 0.6 }) { return false; }
        let l = &mut self.logs[i];
        let near = { let f = flat(forward(l.yaw)); l.pos + f * (pos - l.pos).dot(f).clamp(-l.len / 2.0, l.len / 2.0) };
        if !axe { self.events.push(Event::WrongTool { tool: "axe".into() }); return true; }
        l.hp -= weapon.damage;
        self.events.push(Event::Chop { at: near + Vec3::Y * 0.2 });
        if self.logs[i].hp > 0.0 { return true; }
        let old = self.logs.remove(i);
        self.events.push(Event::Split { at: old.pos });
        if old.len < 2.7 { self.burst(old); return true; }
        // Cut in two: both halves keep their share and start to move apart.
        let f = flat(forward(old.yaw));
        for (n, end) in [(0, 1.0), (1, -1.0)] {
            self.next_log += 1;
            let loot = old.loot.iter().map(|(i, k)| (i.clone(), (k + n) / 2)).filter(|l| l.1 > 0).collect();
            let mut half = Log { id: self.next_log, pos: old.pos + f * old.len * 0.26 * end, yaw: old.yaw + self.rng.range(-0.12, 0.12), len: old.len / 2.0 - 0.1, speed: self.rng.range(-0.8, 0.8), hp: self.content.props[&old.kind].hp * 0.25, loot, ..old.clone() };
            self.rest_log(&mut half);
            self.logs.push(half);
        }
        true
    }
    /// A trunk falls into firewood.
    fn burst(&mut self, l: Log) {
        let f = flat(forward(l.yaw));
        for (item, mut n) in l.loot { while n > 0 { let k = n.min(2); n -= k; let along = self.rng.range(-0.4, 0.4) * l.len; self.drop_item(&item, k, l.pos + f * along + Vec3::Y * 0.4); } }
    }

    // Fire.

    /// Throw what is in hand, if it is made for that.
    pub(crate) fn hurl(&mut self, input: &Input) -> bool {
        let Some((item, damage)) = self.held().and_then(|i| Some((i.to_owned(), self.content.items[i].throws?))) else { return false };
        if !self.bag.remove(&item, 1) { return true; }
        let from = self.player.pos + Vec3::Y * 1.6;
        let ahead = flat(forward(self.player.yaw));
        let dir = input.aim.map_or(ahead, |(eye, dir)| (self.aimed_at(eye, dir) - from).normalize_or(ahead));
        self.arrows.push(Arrow { kind: Missile::Firepot, by: self.key.clone(), pos: from + dir * 0.6, vel: dir * 17.0 + Vec3::Y * 3.0, damage, stuck: false, life: 6.0 });
        true
    }
    /// Pods and pots that were lit go off a moment later, so that a field of them runs like a fuse.
    pub(crate) fn burn_fuses(&mut self, dt: f32) {
        for f in &mut self.fuses { f.1 -= dt; }
        let due: Vec<_> = self.fuses.extract_if(.., |f| f.1 <= 0.0).collect();
        for (at, _, damage, by) in due { self.explode(at, damage, &by); }
    }
    /// Hurts and breaks everything close by and leaves a crater. It is no way around the owner of a house: `by` is the key of who caused it.
    pub fn explode(&mut self, at: Vec3, damage: f32, by: &str) {
        let r = 2.2 + damage / 40.0;
        self.events.push(Event::Blast { at, r });
        let share = |p: Vec3, more: f32| (1.15 - (p - at).length() / (r + more)).clamp(0.0, 1.0);
        for seat in self.present() { let k = share(self.player_at(seat).pos + Vec3::Y * 0.9, 0.3); if k > 0.0 { self.seated(seat, |s| s.hurt(damage * 0.6 * k, at, false)); } }
        for i in 0..self.creatures.len() {
            let (def, c) = (&self.content.creatures[&self.creatures[i].kind], &self.creatures[i]);
            let k = share(c.pos + Vec3::Y * (at.y - c.pos.y).clamp(0.0, def.height), def.radius);
            if k > 0.0 && c.alive() { self.hit_creature(i, damage * k, at, 1.6); self.creatures[i].burn = 2.0; }
        }
        let hit: Vec<(u32, f32)> = self.building.near(at, r + 1.0).filter(|p| self.may_change(&p.owner, by)).map(|p| (p.id, share(p.pos + Vec3::Y, 1.0))).collect();
        for (id, k) in hit { self.batter(id, damage * 1.5 * k); }
        for q in self.props_near(at, r + 0.8) {
            let def = &self.content.props[&q.kind];
            if def.hp == 0.0 { continue; }
            let k = share(q.pos + Vec3::Y * 0.5, def.radius + 0.5);
            if def.tree.is_some() { let d = q.pos - at; self.hit_tree(q, damage * 1.2 * k, d.x.atan2(d.z), by.to_owned()); }
            else if def.blast.is_some() || def.tool.is_none() { self.mine(q, damage * 4.0 * k); }
            else { self.mine(q, damage * 1.2 * k); }
        }
        let logs: Vec<Log> = self.logs.extract_if(.., |l| l.away(at) < r && (l.pos.y - at.y).abs() < r).collect();
        for l in logs { self.burst(l); }
        if self.building.near(at, YARD).any(|p| !self.may_change(&p.owner, by)) || self.may_dig(at) == Some(Refusal::Sacred) || at.y - self.ground(at) > 1.6 { return; }
        self.shape_ground(at, r * 0.8, |now, k| now - 0.55 * k);
    }
    /// Is this vent breathing fire right now? Everyone can tell from the time.
    pub fn venting(&self, p: &Prop) -> bool { (self.time + (p.pos.x * 3.7 + p.pos.z).rem_euclid(6.0)).rem_euclid(6.0) < 1.5 }

    // Cold and mud.

    /// The region a point lies in.
    pub fn here(&self, p: Vec3) -> Biome { let (x, z) = (f64::from(p.x), f64::from(p.z)); self.terrain.biome(x, z, self.terrain.height(x, z)) }
    /// Share of the walking speed this ground allows.
    pub(crate) fn footing(&self, p: Vec3) -> f32 {
        if p.xz().length() < 90.0 { return 1.0; }
        match self.here(p) { Biome::Fen if p.y < 0.55 => 0.62, Biome::Rime => 0.88, _ => 1.0 }
    }
    /// Is there a fire to warm up at?
    pub fn by_fire(&self) -> bool { self.building.near(self.player.pos, 7.0).any(|p| self.content.pieces[&p.kind].fire) }
    fn wrapped(&self) -> bool {
        self.bag.slots.iter().flatten().any(|s| self.content.items.get(&s.item).is_some_and(|d| d.warm)) || self.player.meals.iter().any(|m| self.content.items.get(&m.item).and_then(|d| d.food.as_ref()).is_some_and(|f| f.warm))
    }
    /// What the place does to the player this tick.
    pub(crate) fn feel(&mut self, dt: f32) {
        let me = self.player.pos;
        let old = self.player.chill;
        let bitter = me.xz().length() > 90.0 && self.here(me) == Biome::Rime;
        let fire = old > 0.0 && self.by_fire();
        let rate = if fire { -0.12 } else if !bitter || self.wrapped() { -0.05 } else if self.building.covered(&self.content, me) { 0.003 } else if self.player.swimming { 0.06 } else if self.is_night() { 0.018 } else { 0.011 };
        self.player.chill = (old + rate * dt).clamp(0.0, 1.0);
        if old < 0.6 && self.player.chill >= 0.6 { self.events.push(Event::Cold); }
        // Frost bites once every two seconds.
        if self.player.chill >= 1.0 && (self.time / 2.0).floor() != ((self.time - dt) / 2.0).floor() { self.player.hp = (self.player.hp - 3.0).max(0.0); self.events.push(Event::Hurt(3.0)); }
        for q in self.props_near(me, 2.0) { if let Some(damage) = self.content.props[&q.kind].vent && self.venting(&q) && me.y < q.pos.y + 3.0 { self.hurt(damage, q.pos, false); } }
    }

    // Crops and charts.

    /// How far a planter's crop has grown, 0 to 1.
    pub fn growth(&self, p: &Piece) -> f32 { self.content.pieces[&p.kind].crop.as_ref().map_or(0.0, |c| ((self.time - p.born) / c.2).clamp(0.0, 1.0)) }
    pub(crate) fn harvest(&mut self, id: u32) {
        let Some(p) = self.building.get(id) else { return };
        if !self.may_touch(p) { self.events.push(Event::Refused(Refusal::NotYours)); return; }
        let Some((item, n, _)) = self.content.pieces[&p.kind].crop.clone().filter(|_| self.growth(p) >= 1.0) else { return };
        let (at, content, mut next) = (p.pos, self.content.clone(), self.bag.clone());
        if next.add(&content, &item, n) > 0 { self.events.push(Event::NoRoom); return; }
        self.bag = next;
        let time = self.time;
        if let Some(p) = self.building.get_mut(id) { p.born = time; }
        self.events.push(Event::Gathered { at });
        self.events.push(Event::Picked { item, n });
    }
    /// A chart marks the nearest thing of its kind, and is used up. False when it is no chart.
    pub(crate) fn read_chart(&mut self, i: usize) -> bool {
        let Some((item, kind)) = self.bag.slots.get(i).and_then(|s| s.as_ref()).and_then(|s| Some((s.item.clone(), self.content.items.get(&s.item)?.marks.clone()?))) else { return false };
        let me = self.player.pos;
        // Look close by first; most charts end there.
        let Some(at) = [150.0, 330.0, 620.0].into_iter().find_map(|r| self.props_near(me, r).into_iter().filter(|p| p.kind == kind).min_by(|a, b| a.pos.distance(me).total_cmp(&b.pos.distance(me)))) else { return true };
        self.bag.remove(&item, 1);
        self.mark = Some(at.pos);
        self.events.push(Event::Marked);
        true
    }

    // Travellers.

    /// The offer list of whoever the player talks to.
    pub fn trader(&self) -> Option<(&Creature, &CreatureDef)> { let c = self.creatures.iter().find(|c| Some(c.id) == self.talk)?; Some((c, self.content.creatures.get(&c.kind)?)) }
    pub fn trade(&mut self, i: usize) -> bool {
        let Some(t) = self.trader().and_then(|(_, d)| d.trades.get(i)).cloned() else { return false };
        if !self.bag.has(&t.give) || self.ask(Request::Trade(i)) { return false; }
        let (content, mut next) = (self.content.clone(), self.bag.clone());
        for (item, n) in &t.give { next.remove(item, *n); }
        if next.add(&content, &t.get.0, t.get.1) > 0 { self.events.push(Event::NoRoom); return false; }
        self.bag = next;
        self.events.push(Event::Traded { item: t.get.0 });
        true
    }
    /// Every now and then somebody comes walking by during the day.
    pub(crate) fn try_visit(&mut self, dt: f32) {
        self.visit_wait -= dt;
        let content = self.content.clone();
        let folk = |c: &Creature| content.creatures.get(&c.kind).is_some_and(|d| d.temper == Temper::Folk);
        if self.visit_wait > 0.0 || self.is_night() || self.creatures.iter().any(folk) { return; }
        self.visit_wait = 12.0;
        let playing = self.present();
        if playing.is_empty() { return; }
        let host = playing[(self.rng.next() * playing.len() as f64) as usize];
        let host = self.player_at(host).pos;
        let a = self.rng.range(0.0, PI * 2.0);
        let mut at = host + flat(forward(a)) * 36.0;
        at.y = self.ground(at);
        // Nobody visits a cliff, a lake or a fight.
        if at.y < 0.9 || (at.y - host.y).abs() > 7.0 || self.ground(host + (at - host) * 0.5) < 0.2 || self.creatures.iter().any(|c| c.mood == Mood::Chase) { return; }
        let biome = self.here(at).key();
        let who: Vec<&String> = content.creatures.iter().filter(|(_, d)| d.temper == Temper::Folk && d.spawn.as_ref().is_some_and(|s| s.biomes.iter().any(|b| b == biome))).map(|(k, _)| k).collect();
        if who.is_empty() { return; }
        let who = who[(self.rng.next() * who.len() as f64) as usize];
        let i = self.spawn_creature(who, at);
        self.creatures[i].mood_left = STAY;
        self.visit_wait = self.rng.range(260.0, 620.0);
    }
    /// A traveller walks up, stands by the player for a while, then moves on.
    pub(crate) fn visit(&mut self, c: &mut Creature, def: &CreatureDef, dt: f32) {
        c.mood_left -= dt;
        let to = self.player.pos - c.pos;
        let (d, bearing) = (to.xz().length(), to.x.atan2(to.z));
        let leaving = c.mood_left < 0.0 || self.is_night();
        if leaving { c.mood_left = c.mood_left.min(0.0); }
        // `walking` remembers whether it is on its way, so that it does not shuffle after every step of the player.
        c.walking = leaving || if c.walking { d > 3.4 } else { d > 9.0 };
        let face = if leaving { bearing + PI } else { bearing };
        let speed = if c.walking { def.speed } else { 0.0 };
        turn(&mut c.yaw, face, dt * 4.0);
        let step = flat(forward(c.yaw)) * speed * dt;
        let next = c.pos + step;
        let h = self.ground(next);
        if h > -0.4 && h - c.pos.y < 1.6 { c.pos = next; } else { c.yaw += dt * 5.0; }
        for q in self.props_near(c.pos, 2.0) {
            let (r, away) = (self.content.props[&q.kind].radius * q.scale, c.pos.xz() - q.pos.xz());
            if r > 0.0 && away.length() < r + 0.4 { c.pos += flat(away.normalize_or(glam::Vec2::X) * (r + 0.4 - away.length())); }
        }
        let (floor, _) = self.building.collide(&self.content, &mut c.pos, 0.35, 1.7);
        c.pos.y += (self.ground(c.pos).max(floor) - c.pos.y) * ease(12.0, dt);
        c.pace += (speed / 4.3 - c.pace) * ease(8.0, dt);
        c.gait += speed * dt * 2.1;
    }
}
