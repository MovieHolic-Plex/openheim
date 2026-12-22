//! Poses and draws creatures from their skinned bodies.
//! Model space: feet at the origin, facing +Z, the creature's left is +X. Poses are written per kind in `pose`.
use crate::gpu::{Frame, Gpu, Look, Skin};
use glam::{EulerRot, Mat4, Quat, Vec3, Vec3Swizzles};
use openheim_core::{content::Content, creatures::*, sim::Sim};
use std::{collections::HashMap, f32::consts::PI, sync::Arc};

/// Creatures drawn at once, nearest first, and how far away they are still drawn.
const MAX: usize = 16;
const FAR: f32 = 150.0;
/// Creatures get less of the mud and salt painted on the keeper's clothes.
pub const MUD: f32 = 0.25;

struct Rig { skin: Arc<Skin>, names: Vec<String>, parent: Vec<Option<usize>>, rest: Vec<Vec3> }
/// Smoothed copies of the simulation's timers, so nothing snaps when an attack ends or is interrupted.
#[derive(Clone, Copy, Default)]
struct Motion { attack: Option<usize>, wind: f32, hit: f32, spin: f32, kick: f32, kick_vel: f32, flash: f32, stun: f32 }

pub struct Herd { rigs: HashMap<String, Rig>, motion: HashMap<u32, Motion> }

fn smooth(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
fn ease(rate: f32, dt: f32) -> f32 { 1.0 - (-rate * dt).exp() }
fn v(x: f32, y: f32, z: f32) -> Vec3 { Vec3::new(x, y, z) }

impl Herd {
    pub fn new(gpu: &Gpu, content: &Content) -> Self {
        let rigs = content.creatures.keys().map(|id| {
            let b = &content.bodies[id];
            (id.clone(), Rig { skin: gpu.skin(&b.build()), names: b.bones.iter().map(|b| b.name.clone()).collect(), parent: b.bones.iter().map(|x| x.parent.as_deref().and_then(|p| b.bone(p))).collect(), rest: b.bones.iter().map(|b| b.at).collect() })
        }).collect();
        Self { rigs, motion: HashMap::new() }
    }
    /// The body of a kind, for those who move like people.
    pub fn skin(&self, kind: &str) -> Option<&Arc<Skin>> { self.rigs.get(kind).map(|r| &r.skin) }
    /// New bodies after a content edit; movement carries on.
    pub fn reload(&mut self, gpu: &Gpu, content: &Content) { self.rigs = Self::new(gpu, content).rigs; }

    pub fn update(&mut self, sim: &Sim, dt: f32) {
        self.motion.retain(|id, _| sim.creatures.iter().any(|c| c.id == *id));
        for c in &sim.creatures {
            let m = self.motion.entry(c.id).or_default();
            if c.attack.is_some() { m.attack = c.attack; }
            if c.wind > 0.0 { m.wind = c.wind; } else { m.wind *= (-dt * 16.0).exp(); }
            let hit = smooth(c.strike * 2.5);
            m.hit += (hit - m.hit) * ease(if hit > m.hit { 34.0 } else { 7.0 }, dt);
            m.spin += dt * (m.wind * m.wind * 30.0 + m.hit * 24.0);
            if c.flash > m.flash + 0.3 { m.kick_vel += 20.0; }
            m.flash = c.flash;
            m.kick_vel += (-m.kick * 160.0 - m.kick_vel * 13.0) * dt; m.kick += m.kick_vel * dt;
            m.stun += (c.stun.min(1.0) - m.stun) * ease(10.0, dt);
        }
    }

    pub fn draw(&self, f: &mut Frame, sim: &Sim, eye: Vec3) {
        let mut near: Vec<(f32, &Creature)> = sim.creatures.iter().map(|c| (c.pos.distance(eye), c)).filter(|c| c.0 < FAR && sim.content.creatures.get(&c.1.kind).is_some_and(|d| d.temper != Temper::Folk)).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, c) in near.into_iter().take(MAX) {
            let (Some(rig), Some(def)) = (self.rigs.get(&c.kind), sim.content.creatures.get(&c.kind)) else { continue };
            let m = self.motion.get(&c.id).copied().unwrap_or(Motion { attack: c.attack, wind: c.wind, hit: c.strike, stun: c.stun.min(1.0), ..Motion::default() });
            let life = (1.0 - c.dying * 1.7).max(0.0);
            let pulse = 1.0 + 1.6 * m.wind * m.wind + 0.5 * m.hit;
            f.body(&rig.skin, joints(rig, c, &m, def, sim), Look { tint: Vec3::splat(1.0 - 0.45 * (1.0 - life)), flash: c.flash, glow: life * pulse, mud: MUD });
            if let Some(color) = def.light { f.light(def.lamp.map_or(c.pos + Vec3::Y * def.height * 0.55, |l| c.pos + Quat::from_rotation_y(c.yaw) * l * def.scale), 4.0 + def.height * 1.6, color * life * pulse); }
        }
    }
}

/// Offset, Euler angles (Y, then X, then Z) and scale of one bone relative to its rest pose.
struct Part<'a> { name: &'a str, shift: Vec3, rot: Vec3, size: Vec3 }
struct Beat<'a> { t: f32, seed: f32, pace: f32, gait: f32, wind: f32, hit: f32, spin: f32, stun: f32, /// 0..1 while falling over, before sinking.
    fall: f32, attack: Option<&'a Attack> }

fn joints(rig: &Rig, c: &Creature, m: &Motion, def: &CreatureDef, sim: &Sim) -> Vec<Mat4> {
    let boss = def.temper == Temper::Boss;
    let fall = if boss { c.dying / 0.6 } else { c.dying / 0.5 }.clamp(0.0, 1.0);
    let beat = Beat { t: sim.time, seed: c.seed, pace: smooth(c.pace), gait: c.gait, wind: m.wind, hit: m.hit, spin: m.spin, stun: m.stun, fall, attack: m.attack.and_then(|i| def.attacks.get(i)) };
    let (own, parts) = pose(def.moves.as_deref().unwrap_or(&c.kind), &beat);

    // Stand on the slope, flinch away from blows, sink once the body has come to rest.
    let r = def.radius * 0.8;
    let h = |x: f32, z: f32| sim.ground(c.pos + v(x, 0.0, z));
    let slope = if (h(0.0, 0.0) - c.pos.y).abs() < 0.4 { v(h(-r, 0.0) - h(r, 0.0), 2.0 * r, h(0.0, -r) - h(0.0, r)).normalize_or(Vec3::Y) } else { Vec3::Y };
    let level = Quat::IDENTITY.slerp(Quat::from_rotation_arc(Vec3::Y, slope), if boss { 0.2 } else { 0.8 });
    let sink = smooth((c.dying - 0.6) / 0.4) * def.height * 1.05;
    let heft = if boss { 0.14 } else { 1.0 };
    let kick = m.kick * heft;
    let away = c.pos.xz() - sim.player.pos.xz();
    let shove = v(away.x, 0.0, away.y).normalize_or_zero() * kick * 0.16;
    let dizzy = v((sim.time * 5.0).cos() * 0.06, 0.0, (sim.time * 10.0).sin() * 0.15) * m.stun * heft.max(0.3);
    let root = Mat4::from_rotation_translation(level * Quat::from_rotation_y(c.yaw), c.pos - Vec3::Y * sink + shove)
        * Mat4::from_scale_rotation_translation(v(1.0 + kick * 0.14, 1.0 - kick * 0.2, 1.0 + kick * 0.14), Quat::from_euler(EulerRot::YXZ, 0.0, -kick * 0.28 + dizzy.x, dizzy.z), Vec3::ZERO) * Mat4::from_scale(Vec3::splat(def.scale)) * own;

    let mut world: Vec<Mat4> = Vec::with_capacity(rig.rest.len());
    for (i, name) in rig.names.iter().enumerate() {
        let (above, from) = rig.parent[i].map_or((root, Vec3::ZERO), |p| (world[p], rig.rest[p]));
        let (shift, rot, size) = parts.iter().find(|p| p.name == name).map_or((Vec3::ZERO, Vec3::ZERO, Vec3::ONE), |p| (p.shift, p.rot, p.size));
        world.push(above * Mat4::from_scale_rotation_translation(size, Quat::from_euler(EulerRot::YXZ, rot.y, rot.x, rot.z), rig.rest[i] - from + shift));
    }
    world.iter().zip(&rig.rest).map(|(m, at)| *m * Mat4::from_translation(-*at)).collect()
}

/// Turn the whole body about a point.
fn about(pivot: Vec3, rot: Vec3) -> Mat4 { Mat4::from_translation(pivot) * Mat4::from_euler(EulerRot::YXZ, rot.y, rot.x, rot.z) * Mat4::from_translation(-pivot) }
/// A fall that speeds up, lands at 0.7 and rocks once.
fn topple(k: f32) -> f32 { if k < 0.7 { (k / 0.7).powi(2) } else { 1.0 - ((k - 0.7) / 0.3 * PI).sin() * 0.09 } }

/// Whole-body transform plus the bones that differ from the rest pose.
fn pose(kind: &str, b: &Beat) -> (Mat4, Vec<Part<'static>>) {
    let mut parts: Vec<Part<'static>> = Vec::with_capacity(8);
    let mut set = |name: &'static str, shift: Vec3, rot: Vec3, size: Vec3| parts.push(Part { name, shift, rot, size });
    let (t, one, zero) = (b.t + b.seed, Vec3::ONE, Vec3::ZERO);
    let alive = 1.0 - b.fall;
    // Wind-ups pull back early, hold, and shiver just before the blow.
    let w = (1.0 - (1.0 - b.wind).powi(2)) * alive;
    let shiver = (b.t * 52.0).sin() * b.wind.powi(4) * alive;
    let hit = b.hit * alive;
    let down = topple(b.fall);
    let root = match kind {
        "wooldrop" => {
            let hop = b.gait.sin().abs() * b.pace * alive;
            let swing = b.gait.sin() * 0.85 * b.pace * alive;
            let still = (1.0 - b.pace) * alive;
            let graze = smooth((t * 0.45).sin() * 2.0) * still;
            let breath = (t * 2.2).sin() * 0.018 * alive;
            let squash = 0.09 * (1.0 - hop) * b.pace;
            set("body", v(0.0, hop * 0.3 + breath - graze * 0.05, 0.0), v(graze * 0.12 - b.gait.cos() * b.gait.sin().signum() * 0.14 * b.pace * alive, 0.0, 0.0), v(1.0 + squash * 0.6, 1.0 - squash + breath, 1.0 + squash * 0.6));
            let nibble = (t * 13.0).sin() * 0.05 * graze;
            set("head", v(0.0, -0.12 * graze - 0.1 * down, 0.03 * graze), v(graze * 0.75 + nibble - 0.12 * b.pace + down * 0.5, (t * 0.8).sin() * 0.45 * still * (1.0 - graze), 0.0), one);
            let flick = ((t * 1.3).sin() * 6.0 - 5.0).max(0.0) * still;
            // Ears stream back and flap with every hop.
            set("earL", zero, v(-0.7 * b.pace, 0.0, 0.35 + hop * 1.0 + flick * 0.5 - down * 0.4), one);
            set("earR", zero, v(-0.7 * b.pace, 0.0, -0.35 - hop * 1.0 + down * 0.4), one);
            let limp = down * 0.5;
            set("legA", v(0.0, hop * 0.24, 0.0), v(swing - limp, 0.0, 0.0), one);
            set("legB", v(0.0, hop * 0.24, 0.0), v(swing * 0.8 - limp * 0.5, 0.0, 0.0), one);
            set("legC", v(0.0, hop * 0.24, 0.0), v(-swing + limp, 0.0, 0.0), one);
            about(v(-0.34, 0.12, 0.0), v(0.0, 0.0, 1.5 * down))
        }
        "bramble" => {
            // Coils back and swells, spinning on the spot, then comes rolling with its eye shut.
            let sway = (t * 1.1).sin() * 0.1 * (1.0 - b.pace) * alive;
            let swell = 1.0 + 0.2 * w + (t * 2.0).sin() * 0.015;
            let shift = v(shiver * 0.05, 0.1 * w - 0.34 * down, -0.32 * w);
            let flat = v(1.0 + 0.32 * down, 1.0 - 0.55 * down, 1.0 + 0.32 * down);
            set("ball", shift, v(b.gait * 1.2 * (1.0 - down) + b.spin + sway, 0.0, 0.0), flat * swell);
            let shut = smooth(hit * 2.5).max(down);
            let blink = if (t * 0.37).fract() < 0.03 { 0.15 } else { 1.0 };
            let open = (1.0 + 0.75 * w) * (1.0 - shut).max(0.02);
            set("eye", shift + v(sway * 0.3, 0.02 * w, 0.09 * w - 0.25 * shut), v(0.0, (t * 0.7).sin() * 0.15 * (1.0 - w), 0.0), v(open, open * blink, open));
            Mat4::IDENTITY
        }
        "shardling" => {
            let lunge = b.attack.is_some_and(|a| a.kind == AttackKind::Lunge);
            let bob = (t * 2.4).sin() * 0.025 * alive + (b.gait * 3.2).cos().abs() * 0.035 * b.pace;
            let click = ((t * 0.9).sin() * 5.0 - 4.0).max(0.0) * (t * 24.0).sin() * 0.16 * (1.0 - w) * alive;
            // Melee: rears up with both claws high, then slams. Lunge: sinks low with claws cocked, then shoots forward.
            let (lift, back, pitch, raise, spread) = if lunge {
                (-0.3 * w + 0.12 * hit, -0.34 * w + 0.3 * hit, -0.12 * w + 0.1 * hit, 0.45 * w - 0.35 * hit, 0.95 * w - 0.55 * hit)
            } else { (0.2 * w - 0.16 * hit, -0.14 * w + 0.26 * hit, -0.5 * w + 0.4 * hit, -1.35 * w + 0.75 * hit, 0.45 * w - 0.6 * hit) };
            let drop = lift + bob - 0.12 * b.stun;
            set("body", v(shiver * 0.03, drop, back), v(pitch, 0.0, shiver * 0.03), one);
            let curl = down * 0.9;
            set("clawL", v(0.0, 0.0, if lunge { -0.12 * w + 0.22 * hit } else { 0.1 * hit }), v(raise + click - curl, spread - curl * 0.7, 0.0), one);
            set("clawR", v(0.0, 0.0, if lunge { -0.12 * w + 0.22 * hit } else { 0.1 * hit }), v(raise - click - curl, -spread + curl * 0.7, 0.0), one);
            for (i, name) in ["leg0", "leg1", "leg2", "leg3"].into_iter().enumerate() {
                let (s, front) = (if i % 2 == 0 { 1.0 } else { -1.0 }, if i < 2 { 1.0 } else { -1.0 });
                let phase = b.gait * 1.6 + if i == 0 || i == 3 { 0.0 } else { PI };
                let step = phase.cos().max(0.0) * b.pace * alive;
                // Hips ride with the body while the feet stay planted: what the hip loses in height the leg opens outward.
                let open = -drop * 1.7;
                let twitch = (b.t * 30.0 + i as f32 * 1.9).sin() * 0.25 * (b.fall * PI).sin();
                set(name, v(0.0, drop * 0.85 + step * 0.05, back * 0.6), v(-pitch * 0.3 * front, -s * phase.sin() * 0.42 * b.pace * alive, s * (open + step * 0.42 - curl * 0.9 + twitch)), one);
            }
            // Over onto its back.
            let up = (b.fall / 0.7).clamp(0.0, 1.0);
            Mat4::from_translation(v(0.0, (up * PI).sin() * 0.45 - 0.1 * down, 0.0)) * about(v(0.0, 0.62, 0.0), v(0.0, 0.0, 2.75 * down))
        }
        "toller" => {
            let kind = b.attack.map(|a| a.kind);
            let stomp = f32::from(u8::from(kind == Some(AttackKind::Melee)));
            let ring = f32::from(u8::from(kind == Some(AttackKind::Ring)));
            let call = f32::from(u8::from(kind == Some(AttackKind::Summon)));
            // Ringing swings wider and wider; its last swing is the blow.
            let toll = (b.wind * b.wind * 15.0).sin() * 0.42 * w * ring + hit * 0.5 * ring * (b.t * 15.0).sin();
            let tremble = (b.t * 38.0).sin() * 0.05 * (w + hit) * call + shiver * 0.03;
            let tread = (b.gait * 2.0).cos() * 0.1 * b.pace * alive;
            let height = (t * 1.3).sin() * 0.07 * alive + tread + stomp * (0.85 * w - 1.15 * hit) + call * (0.9 * w + 0.25 * hit) - 2.05 * down;
            let rock = if b.fall > 0.7 { ((b.fall - 0.7) * 26.0).sin() * 0.1 * (1.0 - b.fall) * 3.0 } else { 0.0 };
            set("bell", v(tremble, height, stomp * (-0.2 * w + 0.45 * hit)), v(stomp * (-0.34 * w + 0.36 * hit) + 0.2 * down, tremble, toll + b.gait.sin() * 0.09 * b.pace * alive + 0.34 * down + rock), one);
            set("clapper", zero, v((t * 1.7).sin() * 0.12 * alive + stomp * (0.4 * w - 0.5 * hit), 0.0, -toll * 1.9 + (b.gait + 1.0).sin() * 0.25 * b.pace * alive + call * (b.t * 21.0).sin() * 0.6 * (w + hit) - 0.3 * down), one);
            for (i, name) in ["leg0", "leg1", "leg2", "leg3"].into_iter().enumerate() {
                let (sx, sz) = (if i % 2 == 0 { 1.0 } else { -1.0 }, if i < 2 { 1.0 } else { -1.0 });
                let phase = b.gait + if i == 0 || i == 3 { 0.0 } else { PI };
                let step = phase.cos().max(0.0).powf(0.7) * 0.55 * b.pace * alive;
                let front = if i < 2 { stomp } else { 0.0 };
                // The legs give way one after another.
                let buckle = topple((b.fall * 1.35 - i as f32 * 0.09).clamp(0.0, 1.0));
                set(name, v(0.0, step + front * 0.95 * w - buckle * 1.75, front * 0.05 * w), v(phase.sin() * 0.3 * b.pace * alive - front * (0.62 * w - 0.3 * hit) - sz * 1.15 * buckle, 0.0, sx * (1.05 * buckle + 0.06 * call * w)), one);
            }
            Mat4::IDENTITY
        }
        "beast" => {
            // Lunge: sinks back on its haunches, then stretches out. Anything else is a toss of the head.
            let lunge = b.attack.is_some_and(|a| a.kind == AttackKind::Lunge);
            let l = f32::from(u8::from(lunge));
            let still = (1.0 - b.pace) * alive;
            let run = b.gait * 1.5;
            let bound = run.sin().abs() * b.pace * alive;
            let graze = smooth((t * 0.31).sin() * 2.2 - 0.6) * still * (1.0 - w);
            let breath = (t * 1.8).sin() * 0.012 * alive;
            set("body", v(shiver * 0.02, bound * 0.09 + breath - (0.12 * l + 0.03) * w + 0.08 * hit * l, (-0.2 * w + 0.32 * hit) * l), v(run.cos() * 0.07 * b.pace * alive + (0.12 * w - 0.1 * hit) * l, 0.0, b.gait.sin() * 0.025 * b.pace), one);
            set("neck", zero, v(graze * 0.75 - 0.1 * b.pace - 0.35 * w + 0.75 * hit * (1.0 - 0.6 * l) + 0.35 * down, (t * 0.6).sin() * 0.3 * still * (1.0 - graze), 0.0), one);
            set("head", zero, v(graze * 0.35 + 0.35 * w - 0.3 * hit * (1.0 - l), (t * 0.6 + 0.5).sin() * 0.2 * still * (1.0 - graze), 0.0), one);
            set("jaw", zero, v(0.1 + 0.45 * w * (1.0 - hit) + 0.5 * hit * l - 0.45 * smooth(hit * 2.0 - 1.0) * l + 0.25 * down, 0.0, 0.0), one);
            set("tail", zero, v(-0.35 * b.pace - 0.3 * w, (t * 2.3).sin() * 0.25 * alive + b.gait.sin() * 0.2 * b.pace, 0.0), one);
            // Trot: legs across from each other move together.
            for (i, name) in ["legFL", "legFR", "legBL", "legBR"].into_iter().enumerate() {
                let phase = run + if i == 0 || i == 3 { 0.0 } else { PI };
                let step = phase.cos().max(0.0) * b.pace * alive;
                let front = if i < 2 { 1.0 } else { -1.0 };
                let reach = l * (0.45 * w * front - 0.75 * hit * front);
                set(name, v(0.0, step * 0.12 - (0.12 * l + 0.03) * w, (-0.2 * w + 0.32 * hit) * l), v(phase.sin() * -0.62 * b.pace * alive + reach - front * 0.35 * down, 0.0, 0.0), one);
            }
            about(v(-0.28, 0.1, 0.0), v(0.0, 0.0, 1.45 * down))
        }
        "hulk" => {
            let sweep = b.attack.is_some_and(|a| a.kind == AttackKind::Lunge || a.kind == AttackKind::Spit);
            let k = f32::from(u8::from(sweep));
            let sway = b.gait.sin() * b.pace * alive;
            let breath = (t * 1.1).sin() * 0.02 * alive;
            set("body", v(sway * 0.05, breath + (b.gait * 2.0).cos() * 0.05 * b.pace - 0.08 * w - 0.12 * hit, 0.0), v(0.08 + 0.1 * b.pace - 0.32 * w + 0.5 * hit, -0.3 * w * (1.0 - k) + 0.35 * hit * (1.0 - k), sway * 0.09 + shiver * 0.03), v(1.0, 1.0 + breath, 1.0));
            set("head", zero, v(-0.1 + 0.15 * w - 0.2 * hit + 0.25 * down, (t * 0.7).sin() * 0.22 * (1.0 - b.pace) * alive, -sway * 0.06), one);
            // The right arm does the hitting; both go up when it throws itself forward.
            set("armR", zero, v(-sway * 0.45 - 2.3 * w + 1.25 * hit - 0.4 * down, 0.0, -0.12 - 0.3 * w), one);
            set("armL", zero, v(sway * 0.45 - (0.5 + 1.8 * k) * w + 0.9 * hit * k - 0.4 * down, 0.0, 0.12 + 0.25 * w), one);
            for (name, side) in [("legL", 1.0), ("legR", -1.0f32)] {
                let phase = b.gait + if side > 0.0 { 0.0 } else { PI };
                set(name, v(0.0, phase.cos().max(0.0) * 0.14 * b.pace * alive, 0.0), v(-phase.sin() * 0.5 * b.pace * alive, 0.0, 0.0), one);
            }
            // It falls backward, all of it at once.
            about(v(0.0, 0.05, -0.3), v(-1.5 * down, 0.0, 0.1 * down))
        }
        "drifter" => {
            let drift = (t * 1.6).sin() * 0.07 * alive;
            let beat = (t * (3.2 + 5.0 * b.pace)).sin();
            let flap = beat * (0.24 + 0.3 * b.pace) * alive - 0.5 * w + 0.7 * hit;
            set("body", v(0.0, drift - 1.25 * down, -0.25 * w + 0.2 * hit), v(0.22 * b.pace - 0.4 * w + 0.35 * hit + 0.6 * down, 0.0, (t * 0.9).sin() * 0.08 * alive + shiver * 0.04), v(1.0 + 0.1 * w, 1.0 + 0.12 * w - 0.4 * down, 1.0 + 0.1 * w));
            set("lure", zero, v((t * 1.3).sin() * 0.14 - 0.5 * w + 0.8 * hit, (t * 0.8).sin() * 0.2, 0.0), Vec3::splat(1.0 + 0.5 * w));
            set("finL", zero, v(0.0, 0.0, flap - 0.9 * down), one);
            set("finR", zero, v(0.0, 0.0, -flap + 0.9 * down), one);
            set("tail", zero, v((t * 1.9).sin() * 0.16 * alive - 0.2 * b.pace, (t * 1.2).sin() * 0.22 * alive, 0.0), one);
            Mat4::IDENTITY
        }
        _ => about(zero, v(0.0, 0.0, 1.5 * down)),
    };
    (root, parts)
}
