//! Brings the Lamplighter to life: procedural animation with foot and hand IK, plus a simulated cloak.
//! Model space: feet at the origin, facing +Z, character's left is +X.
use glam::{Mat3, Mat4, Quat, Vec2, Vec3, Vec3Swizzles};
use openheim_core::{body::{Body, CloakStyle, SkinVertex}, math::angle_diff, shape::hex, sim::*};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// How far a resting arm points away from straight down.
const ARM_REST: f32 = 0.7;
const ANKLE: f32 = 0.09;
/// Centre of a closed left hand, relative to the wrist in rest pose.
const GRIP: Vec3 = Vec3::new(0.032, -0.084, 0.0);
const LEFT: usize = 0;
const RIGHT: usize = 1;

struct Limb { root: usize, mid: usize, end: usize }
struct Rig { pelvis: usize, spine: usize, chest: usize, neck: usize, head: usize, eyes: usize, arms: [Limb; 2], legs: [Limb; 2] }

pub struct Character {
    rig: Rig, rest: Vec<Vec3>, parent: Vec<Option<usize>>,
    lean: Vec2, last_vel: Vec2, air: f32, squash: f32, squash_vel: f32, was_grounded: bool, fall: f32, reach: f32, action: f32, look: Vec2, foot_drop: f32,
    cloak: Cloak,
    /// World matrix per bone, ready for the skinning shader.
    pub joints: Vec<Mat4>,
    /// Where a held item's origin goes; items are modelled along +Y.
    pub hand: Mat4,
    /// Where the fingers hold the bowstring, while drawing.
    pub nock: Option<Vec3>,
    /// The shield in front of the left fist, while the guard is up.
    pub shield: Option<Mat4>,
    guard: f32, glide: f32, aiming: f32, pull: f32, flinch: f32, flinch_vel: f32,
}

fn smooth(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
fn mix(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
fn ease(rate: f32, dt: f32) -> f32 { 1.0 - (-rate * dt).exp() }

/// Orientation of a limb that points along `down` in its rest pose (-Y) with its front (+Z) towards `front`.
fn aim(down: Vec3, front: Vec3) -> Quat {
    let y = -down.normalize_or(Vec3::NEG_Y);
    let z = (front - y * front.dot(y)).normalize_or(y.any_orthonormal_vector());
    Quat::from_mat3(&Mat3::from_cols(y.cross(z), y, z))
}
/// Orientation of a hand whose grip axis (+Z) follows `along`, with the knuckles towards `down`.
fn grip(along: Vec3, down: Vec3) -> Quat {
    let z = along.normalize_or(Vec3::Z);
    let y = (z * down.dot(z) - down).normalize_or(z.any_orthonormal_vector());
    Quat::from_mat3(&Mat3::from_cols(y.cross(z), y, z))
}
/// Joint position of a two-bone limb bending towards `pole`; also returns the reachable end point.
fn two_bone(root: Vec3, target: Vec3, a: f32, b: f32, pole: Vec3) -> (Vec3, Vec3) {
    let to = target - root;
    let d = to.length().clamp((a - b).abs() + 0.01, a + b - 0.002);
    let dir = to.normalize_or(Vec3::NEG_Y);
    let side = (pole - dir * pole.dot(dir)).normalize_or(dir.any_orthonormal_vector());
    let along = (a * a - b * b + d * d) / (2.0 * d);
    (root + dir * along + side * (a * a - along * along).max(0.0).sqrt(), root + dir * d)
}

/// One moment of a two-handed swing: right hand, haft direction, blade direction, torso twist and bend.
#[derive(Clone, Copy)]
struct Key { t: f32, hand: Vec3, haft: Vec3, blade: Vec3, twist: f32, bend: f32 }
const fn key(t: f32, hand: [f32; 3], haft: [f32; 3], blade: [f32; 3], twist: f32, bend: f32) -> Key { Key { t, hand: Vec3::from_array(hand), haft: Vec3::from_array(haft), blade: Vec3::from_array(blade), twist, bend } }
const CHOP: [Key; 6] = [
    key(0.0, [-0.2, 1.05, 0.26], [0.35, 0.75, 0.55], [0.0, -0.6, 0.8], -0.1, 0.05),
    key(0.3, [-0.27, 1.5, -0.02], [-0.25, 0.45, -0.85], [0.0, 0.9, 0.4], -0.62, -0.2),
    key(0.38, [-0.24, 1.53, 0.02], [-0.2, 0.6, -0.75], [0.0, 0.8, 0.6], -0.6, -0.22),
    key(0.5, [0.0, 1.12, 0.44], [0.14, -0.12, 1.0], [0.1, -1.0, -0.1], 0.32, 0.36),
    key(0.66, [0.08, 0.95, 0.4], [0.3, -0.5, 0.85], [0.1, -0.85, -0.5], 0.46, 0.44),
    key(1.0, [-0.2, 1.05, 0.26], [0.35, 0.75, 0.55], [0.0, -0.6, 0.8], -0.1, 0.05),
];
const SWEEP: [Key; 6] = [
    key(0.0, [-0.1, 1.05, 0.3], [0.45, 0.6, 0.55], [0.0, -0.6, 0.8], 0.0, 0.05),
    key(0.3, [0.24, 1.22, 0.14], [0.95, 0.3, -0.25], [-0.2, 0.0, 1.0], 0.72, 0.02),
    key(0.38, [0.25, 1.23, 0.13], [0.95, 0.3, -0.3], [-0.2, 0.0, 1.0], 0.74, 0.02),
    key(0.5, [-0.05, 1.12, 0.46], [0.0, 0.02, 1.0], [-1.0, 0.0, 0.0], -0.2, 0.2),
    key(0.66, [-0.32, 1.06, 0.26], [-0.85, 0.02, 0.45], [-0.5, 0.0, -0.9], -0.72, 0.16),
    key(1.0, [-0.2, 1.05, 0.26], [0.35, 0.75, 0.55], [0.0, -0.6, 0.8], -0.1, 0.05),
];
/// The blade goes into the ground, a foot helps, and the load is thrown aside.
const DIG_POSE: [Key; 6] = [
    key(0.0, [-0.2, 1.05, 0.26], [0.3, -0.75, 0.55], [0.0, 0.6, 0.8], -0.1, 0.1),
    key(0.26, [-0.14, 1.2, 0.26], [0.12, -0.95, 0.35], [0.0, 0.35, 0.9], -0.2, 0.05),
    key(0.34, [-0.13, 1.22, 0.27], [0.12, -0.95, 0.35], [0.0, 0.35, 0.9], -0.2, 0.05),
    key(0.46, [-0.05, 0.78, 0.46], [0.1, -0.85, 0.5], [0.0, 0.5, 0.85], 0.1, 0.62),
    key(0.72, [0.12, 1.0, 0.42], [0.55, -0.2, 0.75], [0.0, 1.0, 0.2], 0.62, 0.26),
    key(1.0, [-0.2, 1.05, 0.26], [0.3, -0.75, 0.55], [0.0, 0.6, 0.8], -0.1, 0.1),
];
fn sample(keys: &[Key], t: f32) -> Key {
    let i = keys.windows(2).position(|w| t < w[1].t).unwrap_or(keys.len() - 2);
    let (a, b) = (keys[i], keys[i + 1]);
    let raw = ((t - a.t) / (b.t - a.t)).clamp(0.0, 1.0);
    let k = if i == 2 { raw * raw } else { smooth(raw) }; // the strike accelerates all the way into the wood
    Key { t, hand: a.hand.lerp(b.hand, k), haft: a.haft.lerp(b.haft, k), blade: a.blade.lerp(b.blade, k), twist: mix(a.twist, b.twist, k), bend: mix(a.bend, b.bend, k) }
}

fn is_bow(sim: &Sim) -> bool { sim.held().is_some_and(|i| sim.content.items[i].ammo.is_some()) }

impl Character {
    pub fn new(body: &Body) -> Result<Self, String> {
        let find = |n: &str| body.bone(n).ok_or_else(|| format!("the player needs a bone \"{n}\""));
        let limb = |a: &str, b: &str, c: &str, side: &str| Ok::<_, String>(Limb { root: find(&format!("{a}{side}"))?, mid: find(&format!("{b}{side}"))?, end: find(&format!("{c}{side}"))? });
        let rig = Rig { pelvis: find("pelvis")?, spine: find("spine")?, chest: find("chest")?, neck: find("neck")?, head: find("head")?, eyes: find("eyes")?, arms: [limb("arm", "fore", "hand", "L")?, limb("arm", "fore", "hand", "R")?], legs: [limb("leg", "shin", "foot", "L")?, limb("leg", "shin", "foot", "R")?] };
        Ok(Self { rig, rest: body.bones.iter().map(|b| b.at).collect(), parent: body.bones.iter().map(|b| b.parent.as_deref().and_then(|p| body.bone(p))).collect(), joints: vec![Mat4::IDENTITY; body.bones.len()], hand: Mat4::IDENTITY, cloak: Cloak::new(body.cloak.unwrap_or(CloakStyle { outer: 0x1b4350, lining: 0x8f3f2c, length: 0.92, flare: 0.95, shoulders: [0.205, 0.135, 1.425] })), lean: Vec2::ZERO, last_vel: Vec2::ZERO, air: 0.0, squash: 0.0, squash_vel: 0.0, was_grounded: true, fall: 0.0, reach: 0.0, action: 0.0, look: Vec2::ZERO, foot_drop: 0.0, nock: None, shield: None, guard: 0.0, glide: 0.0, aiming: 0.0, pull: 0.0, flinch: 0.0, flinch_vel: 0.0 })
    }

    /// Rock back from a blow; 1 = a full hit.
    pub fn hurt(&mut self, k: f32) { self.flinch_vel += 26.0 * k; }
    /// Where the sail hangs and how far it is open, 0..1.
    pub fn sail(&self) -> (Mat4, f32) { (self.joints[self.rig.chest], smooth(self.glide)) }
    /// Bend down and grab something.
    pub fn pick_up(&mut self) { self.reach = 0.55; }

    fn length(&self, a: usize, b: usize) -> f32 { self.rest[a].distance(self.rest[b]) }
    /// Position of `bone` given the rotation and position already chosen for its parent.
    fn attach(&self, bone: usize, pos: &[Vec3], rot: &[Quat]) -> Vec3 { let p = self.parent[bone].expect("limbs have parents"); pos[p] + rot[p] * (self.rest[bone] - self.rest[p]) }

    pub fn update(&mut self, sim: &Sim, cam: Vec2, dt: f32) {
        let (p, t) = (&sim.player, sim.time);
        let n = self.rest.len();
        let (mut pos, mut rot) = (self.rest.clone(), vec![Quat::IDENTITY; n]);
        let (m, run, turn) = (smooth(p.pace), ((p.pace - 1.0) * 2.0).clamp(0.0, 1.0), p.gait / TAU);

        // Slow-moving state
        let local = |v: Vec2| { let f = forward(p.yaw); Vec2::new(v.x * f.y - v.y * f.x, v.dot(f)) }; // (left, forward)
        let accel = local((p.vel.xz() - self.last_vel) / dt.max(1e-3)).clamp_length_max(30.0);
        self.last_vel = p.vel.xz();
        self.lean += (accel * 0.009 - self.lean) * ease(7.0, dt);
        let airborne = !p.grounded && !p.swimming && p.dodge <= 0.0;
        self.air += (f32::from(u8::from(airborne)) - self.air) * ease(12.0, dt);
        if p.grounded && !self.was_grounded { self.squash_vel -= (self.fall * 0.13).min(1.8); }
        self.was_grounded = p.grounded; self.fall = -p.vel.y;
        self.squash_vel += (-self.squash * 190.0 - self.squash_vel * 17.0) * dt;
        self.squash += self.squash_vel * dt;
        self.reach = (self.reach - dt).max(0.0);
        let reach = (self.reach / 0.55 * PI).sin().max(0.0);
        self.action += (f32::from(u8::from(p.swing.is_some())) - self.action) * ease(if p.swing.is_some() { 22.0 } else { 7.0 }, dt);
        let want = Vec2::new(angle_diff(p.yaw, cam.x).clamp(-1.0, 1.0), (cam.y - 0.2).clamp(-0.5, 0.6));
        self.look += (want - self.look) * ease(7.0, dt);

        let toward = |on: bool| f32::from(u8::from(on));
        self.guard += (toward(p.blocking) - self.guard) * ease(17.0, dt);
        self.glide += (toward(p.gliding) - self.glide) * ease(8.0, dt);
        let bow = is_bow(sim);
        self.aiming += (toward(p.draw > 0.0 && bow) - self.aiming) * ease(if p.draw > 0.0 { 15.0 } else { 6.0 }, dt);
        if p.draw > 0.0 { self.pull = p.draw; } else { self.pull *= (-dt * 40.0).exp(); }
        self.flinch_vel += (-self.flinch * 170.0 - self.flinch_vel * 15.0) * dt; self.flinch += self.flinch_vel * dt;
        let (guard, aiming, flinch) = (smooth(self.guard), smooth(self.aiming), self.flinch);

        let swing = p.swing.map(|s| sample(match s.combo { 1 => &SWEEP, 0 | 2 => &CHOP, _ => &DIG_POSE }, s.t / s.len));
        let act = self.action;
        let (twist, bend) = swing.map_or((0.0, 0.0), |k| (k.twist * act, k.bend * act));
        // Guarding: crouched, left shoulder first. Drawing a bow: side on to the target.
        let (twist, bend) = (twist - 0.3 * guard - 0.95 * aiming + flinch * 0.35, bend + 0.2 * guard - flinch * 0.55);
        let still = (1.0 - m) * (1.0 - act) * (1.0 - guard) * (1.0 - aiming);
        let breath = (t * 1.9).sin();
        let phase = turn * TAU;

        // Pelvis: dips as weight lands, sways over the standing foot, turns with the leading leg
        let bob = -(2.0 * phase - 2.3).cos() * (0.028 + 0.016 * run) * m;
        let drop = 0.022 + 0.03 * m + 0.045 * run + 0.055 * act + 0.1 * guard + 0.03 * aiming + 0.05 * flinch.max(0.0) + 0.3 * reach + self.foot_drop - self.squash.min(0.05);
        // Standing still, the weight rests on the right leg: hip out, shoulders tipped back over it, a tired stoop.
        let sway = (t * 0.55).sin() * 0.35 - 0.8;
        pos[self.rig.pelvis] += Vec3::new(sway * 0.03 * still + (phase - 0.6).cos() * 0.018 * m, bob - drop.min(0.5) + breath * 0.003 * still, 0.04 * act - 0.05 * reach - 0.07 * flinch);
        let tilt = 0.42 * smooth(self.glide) + 0.05 * m + 0.13 * run + self.lean.y * 0.6 + bend * 0.35 + reach * 0.45;
        rot[self.rig.pelvis] = Quat::from_rotation_y(-phase.cos() * 0.16 * m + twist * 0.3) * Quat::from_rotation_x(tilt) * Quat::from_rotation_z(-self.lean.x * 0.7 + (phase - 0.6).cos() * 0.045 * m - sway * 0.05 * still);
        let counter = phase.cos() * 0.17 * m;
        rot[self.rig.spine] = rot[self.rig.pelvis] * Quat::from_rotation_y(counter + twist * 0.35) * Quat::from_rotation_x(0.03 * m + 0.05 * run + bend * 0.35 + reach * 0.4 + (0.05 + breath * 0.008) * still) * Quat::from_rotation_z(sway * 0.06 * still);
        rot[self.rig.chest] = rot[self.rig.spine] * Quat::from_rotation_y(counter * 0.9 + twist * 0.35) * Quat::from_rotation_x(bend * 0.3 + reach * 0.2 - 0.03 * run + (0.07 - breath * 0.014) * still) * Quat::from_rotation_z(sway * 0.03 * still);
        // The head ignores most of what the body does and keeps its eyes on the horizon.
        let facing = Quat::from_rotation_y(self.look.x) * Quat::from_rotation_x(self.look.y * 0.6 + reach * 0.5 + 0.03 + 0.12 * guard - 0.3 * flinch) * Quat::from_rotation_z((phase - 1.0).cos() * 0.03 * m);
        rot[self.rig.neck] = rot[self.rig.chest].slerp(facing, 0.45);
        rot[self.rig.head] = rot[self.rig.chest].slerp(facing, 0.88);
        rot[self.rig.eyes] = rot[self.rig.head];
        if p.swimming { rot[self.rig.neck] *= Quat::from_rotation_x(-0.5); rot[self.rig.head] *= Quat::from_rotation_x(-1.0); }
        for b in [self.rig.spine, self.rig.chest, self.rig.neck, self.rig.head, self.rig.eyes] { pos[b] = self.attach(b, &pos, &rot); }

        self.legs(sim, &mut pos, &mut rot, m, run, turn, dt);
        // Aim follows the camera; the body already faces it.
        let aim_at = Vec3::new(0.0, -cam.y.clamp(-0.8, 0.8).sin(), cam.y.clamp(-0.8, 0.8).cos());
        self.arms(sim, &mut pos, &mut rot, swing, m, run, phase, reach, aim_at);

        // Into the world
        let up = Vec3::Y * 0.62;
        let mut world = Mat4::from_rotation_translation(Quat::from_rotation_y(p.yaw), p.pos);
        if p.dodge > 0.0 { let k = 1.0 - p.dodge / DODGE; world *= Mat4::from_translation(up - Vec3::Y * 0.2 * (k * PI).sin()) * Mat4::from_rotation_x(smooth(k) * TAU) * Mat4::from_translation(-up); }
        if p.swimming { world *= Mat4::from_translation(Vec3::new(0.0, 0.85, 0.0)) * Mat4::from_rotation_x(1.15) * Mat4::from_translation(Vec3::new(0.0, -1.1, 0.0)); }
        for b in 0..n { self.joints[b] = world * Mat4::from_rotation_translation(rot[b], pos[b]) * Mat4::from_translation(-self.rest[b]); }
        let blink = if (t * 0.31).fract() < 0.035 || (t * 0.31 + 0.93).fract() < 0.02 { 0.12 } else { 1.0 };
        self.joints[self.rig.eyes] = world * Mat4::from_scale_rotation_translation(Vec3::new(1.0, blink, 1.0), rot[self.rig.eyes], pos[self.rig.eyes]) * Mat4::from_translation(-self.rest[self.rig.eyes]);
        let hand = self.rig.arms[RIGHT].end;
        let grip = Vec3::new(-GRIP.x, GRIP.y, GRIP.z);
        self.hand = world * Mat4::from_rotation_translation(rot[hand] * Quat::from_rotation_z(-ARM_REST) * Quat::from_rotation_x(FRAC_PI_2), pos[hand] + rot[hand] * grip);
        self.shield = (guard > 0.02).then(|| {
            // It opens like the umbrella it was.
            let left = self.rig.arms[LEFT].end;
            world * Mat4::from_scale_rotation_translation(Vec3::new(0.25 + 0.75 * guard, 0.25 + 0.75 * guard, 1.0), Quat::from_euler(glam::EulerRot::YXZ, 0.1, 0.12, 0.0), pos[left] + rot[left] * GRIP + Vec3::new(0.0, 0.0, 0.05))
        });
        self.nock = None;
        if bow {
            // The bow lives in the left hand: carried loosely, upright when aiming.
            let left = self.rig.arms[LEFT].end;
            let carried = rot[left] * Quat::from_rotation_z(ARM_REST) * Quat::from_rotation_x(FRAC_PI_2) * Quat::from_rotation_y(PI);
            let y = (Vec3::new(-0.16, 1.0, 0.0) - aim_at * aim_at.y).normalize();
            let x = y.cross(aim_at).normalize();
            let upright = Quat::from_mat3(&Mat3::from_cols(x, aim_at.cross(x), aim_at));
            self.hand = world * Mat4::from_rotation_translation(carried.slerp(upright, aiming), pos[left] + rot[left] * GRIP);
            if p.draw > 0.0 && aiming > 0.5 { self.nock = Some(world.transform_point3(pos[hand] + rot[hand] * grip)); }
        }
        self.cloak.update(&self.joints, &self.rig, &self.rest, p.pos, sim.ground(p.pos), t, dt);
    }

    fn legs(&mut self, sim: &Sim, pos: &mut [Vec3], rot: &mut [Quat], m: f32, run: f32, turn: f32, dt: f32) {
        let p = &sim.player;
        let (stance, half, lift) = (mix(0.62, 0.4, m) - run * 0.06, 0.36 * m + 0.12 * run, 0.05 + 0.11 * m + 0.13 * run);
        let mut lowest = 0.0f32;
        for side in [LEFT, RIGHT] {
            let leg = &self.rig.legs[side];
            let s = if side == LEFT { 1.0 } else { -1.0 };
            let u = (turn + side as f32 * 0.5).rem_euclid(1.0);
            // Planted foot slides back under the body, then peels off, swings through and reaches forward.
            let (z, mut y, mut pitch) = if u < stance {
                let k = u / stance;
                let peel = ((k - 0.55) / 0.45).max(0.0);
                (half * (1.0 - 2.0 * k), peel * peel * 0.075, if k < 0.18 { -0.28 * (1.0 - k / 0.18) } else { peel * 0.6 })
            } else {
                let k = (u - stance) / (1.0 - stance);
                (mix(-half, half, smooth(k)), 0.075 * (1.0 - k) + (k.powf(0.75) * PI).sin() * lift, mix(0.75, -0.28, smooth(k)))
            };
            y *= m; pitch *= m;
            let set = self.guard.max(self.aiming);
            let brace = self.action.max(set) * (1.0 - m) * s * 0.17 + (1.0 - m) * (1.0 - self.action) * s * 0.06;
            let mut foot = Vec3::new(s * (0.092 + 0.03 * self.action + 0.035 * set + (0.02 + 0.02 * s) * (1.0 - m)), y, z + brace);
            // Feet follow the ground they stand on.
            if p.grounded && p.dodge <= 0.0 {
                let place = p.pos + Quat::from_rotation_y(p.yaw) * foot;
                let rise = (sim.ground(place) - p.pos.y).clamp(-0.32, 0.32);
                foot.y += rise; lowest = lowest.min(rise);
                let ahead = Quat::from_rotation_y(p.yaw) * Vec3::Z * 0.15;
                pitch -= ((sim.ground(place + ahead) - sim.ground(place - ahead)) / 0.3).atan().clamp(-0.5, 0.5);
            }
            let tuck = if side == LEFT { Vec3::new(0.1, 0.34, 0.2) } else { Vec3::new(-0.1, 0.16, -0.16) };
            foot = foot.lerp(tuck + Vec3::Y * (p.vel.y * -0.012).clamp(-0.08, 0.1), self.air);
            foot = foot.lerp(Vec3::new(s * 0.09, 0.2 + s * 0.03, -0.42 - s * 0.08), smooth(self.glide));
            pitch = mix(mix(pitch, 0.45, self.air), 0.95, self.glide);
            if p.dodge > 0.0 { foot = Vec3::new(s * 0.1, 0.5, 0.22); pitch = 0.3; }
            if p.swimming { let k = (sim.time * 6.5 + side as f32 * PI).sin(); foot = Vec3::new(s * 0.09, 0.1 + k.abs() * 0.04, k * 0.2 - 0.05); pitch = 1.1; }

            let hip = self.attach(leg.root, pos, rot);
            let (thigh, shin) = (self.length(leg.root, leg.mid), self.length(leg.mid, leg.end));
            let turned = Quat::from_rotation_y(s * 0.1 + (0.1 + 0.16 * s) * (1.0 - m) * (1.0 - self.action));
            // Raising the heel pivots the foot about its ball, so the ankle comes up with it.
            let ankle = foot + Vec3::Y * (ANKLE + pitch.max(0.0) * 0.06);
            let (knee, end) = two_bone(hip, ankle, thigh, shin, turned * Vec3::new(0.0, 0.12, 1.0));
            let front = turned * Vec3::Z + Vec3::Y * 0.2;
            pos[leg.root] = hip; rot[leg.root] = aim(knee - hip, front);
            pos[leg.mid] = knee; rot[leg.mid] = aim(end - knee, front);
            pos[leg.end] = end; rot[leg.end] = turned * Quat::from_rotation_x(pitch);
        }
        self.foot_drop += (-lowest * 0.85 - self.foot_drop) * ease(12.0, dt);
    }

    #[allow(clippy::too_many_arguments)]
    fn arms(&self, sim: &Sim, pos: &mut [Vec3], rot: &mut [Quat], swing: Option<Key>, m: f32, run: f32, phase: f32, reach: f32, aim_at: Vec3) {
        let (p, t) = (&sim.player, sim.time);
        let armed = sim.held().is_some();
        for side in [RIGHT, LEFT] {
            let arm = &self.rig.arms[side];
            let s = if side == LEFT { 1.0 } else { -1.0 };
            let rest = Quat::from_rotation_z(-s * ARM_REST);
            let chest = rot[self.rig.chest];
            let shoulder = self.attach(arm.root, pos, rot);
            let (upper, lower) = (self.length(arm.root, arm.mid), self.length(arm.mid, arm.end));

            // Free swing, opposite to the leg on the same side
            let carry = if armed && side == RIGHT { 0.55 } else { 1.0 };
            let idle = (t * 0.9 + s).sin() * 0.03;
            let mut lift = -s * phase.cos() * (0.55 + 0.35 * run) * m * carry + (idle + 0.05 - s * 0.07) * (1.0 - m) - 0.06;
            let mut elbow = 0.28 + 0.55 * m + 0.55 * run + if armed && side == RIGHT { 0.22 } else { 0.0 } + lift.max(0.0) * 0.5;
            let mut out = 0.16 + 0.05 * m;
            lift = mix(lift, 0.35 + s * 0.35, self.air); out = mix(out, 0.85, self.air); elbow = mix(elbow, 0.6, self.air);
            // Arms wide on the bar of the sail, tilting with the turn.
            let glide = smooth(self.glide);
            lift = mix(lift, 0.12, glide); out = mix(out, 1.62 - s * self.lean.x * 0.6, glide); elbow = mix(elbow, 0.05, glide);
            if p.dodge > 0.0 { (lift, elbow, out) = (0.9, 1.7, 0.05); }
            if p.swimming { let k = t * 3.2 + side as f32 * PI; (lift, elbow, out) = (1.9 + k.sin() * 1.0, 0.5 + k.cos() * 0.3, 0.3); }
            let point = |a: f32, o: f32| chest * Vec3::new(s * o.sin(), -a.cos() * o.cos(), a.sin() * o.cos());
            let front = |a: f32| chest * Vec3::new(0.0, a.sin(), a.cos());
            let mut q = [aim(point(lift, out), front(lift)), aim(point(lift + elbow, out * mix(0.45, 1.02, glide)), front(lift + elbow)), Quat::IDENTITY];
            q[2] = q[1] * Quat::from_rotation_x(if armed && side == RIGHT { -0.35 } else { 0.1 });

            // Hands that hold or reach for something
            let grab_by = |along: Vec3, down: Vec3, target: Vec3, pole: Vec3| {
                let hand = grip(along, down);
                let wrist = target - hand * Vec3::new(-s * 0.03, -0.085, 0.0);
                let (joint, end) = two_bone(shoulder, wrist, upper, lower, chest * pole);
                let bend = shoulder.lerp(end, 0.5) - joint;
                [aim(joint - shoulder, bend), aim(end - joint, bend), hand]
            };
            let grab = |along: Vec3, down: Vec3, target: Vec3| grab_by(along, down, target, Vec3::new(s * 0.75, -0.8, -0.5));
            let mut blend = |target: [Quat; 3], w: f32| for i in 0..3 { q[i] = q[i].slerp(target[i], w); };
            let (guard, aiming) = (smooth(self.guard), smooth(self.aiming));
            if guard > 0.0 {
                // A weapon is held across the body in both hands; bare arms cross in front of the face.
                let (hand, haft) = (Vec3::new(-0.25, 1.13, 0.36), Vec3::new(0.86, 0.5, 0.08));
                let two = armed && !is_bow(sim);
                let shielded = sim.bag.slots.iter().flatten().any(|s| sim.content.items.get(&s.item).is_some_and(|d| d.block.is_some()));
                let pose = if shielded && side == LEFT { grab(Vec3::Y, Vec3::Z, Vec3::new(0.05, 1.27, 0.4)) } else if shielded && two { grab(Vec3::new(-0.1, 0.75, 0.65), Vec3::new(0.0, -0.6, 0.8), Vec3::new(-0.3, 1.02, 0.12)) }
                    else if two && side == RIGHT { grab(haft, Vec3::new(-0.2, 0.3, 1.0), hand) } else if two { grab(haft, Vec3::new(0.2, 0.2, 1.0), hand + haft * 0.46) }
                    else { grab(Vec3::new(-s * 0.35, 0.3, -0.9), Vec3::new(-s * 0.45, 1.0, 0.1), Vec3::new(-s * 0.05, 1.5, 0.3 + s * 0.035)) };
                blend(pose, guard);
            }
            if aiming > 0.0 {
                let bow = Vec3::new(0.03, 1.42, 0.12) + aim_at * 0.57;
                if side == LEFT { blend(grab_by(Vec3::Y, aim_at, bow, Vec3::new(0.6, -0.6, 0.0)), aiming); }
                else { blend(grab_by(Vec3::Y, aim_at, bow - aim_at * (0.215 + 0.33 * smooth(self.pull)) + Vec3::Y * 0.02, Vec3::new(-0.6, 0.25, -0.8)), aiming); }
            }
            if let Some(k) = swing {
                if side == RIGHT { blend(grab(k.haft, k.blade, k.hand), self.action); }
                else if armed { blend(grab(k.haft, k.blade, k.hand - k.haft.normalize() * 0.19), self.action); }
            }
            if reach > 0.0 && side == if armed { LEFT } else { RIGHT } { blend(grab(Vec3::new(-s * 0.8, 0.0, 0.5), Vec3::new(0.0, -1.0, 0.35), Vec3::new(s * 0.08, 0.12, 0.5)), smooth(reach * 1.4)); }

            pos[arm.root] = shoulder; rot[arm.root] = q[0] * rest;
            pos[arm.mid] = shoulder + q[0] * Vec3::NEG_Y * upper; rot[arm.mid] = q[1] * rest;
            pos[arm.end] = pos[arm.mid] + q[1] * Vec3::NEG_Y * lower; rot[arm.end] = q[2] * rest;
        }
    }

    pub fn cloak(&self) -> Vec<SkinVertex> { self.cloak.mesh(0) }
}

// ---------------------------------------------------------------- cloak

const W: usize = 15;
const H: usize = 15;

struct Cloak { style: CloakStyle, drop: f32, p: Vec<Vec3>, old: Vec<Vec3>, ready: bool }
struct Capsule { a: Vec3, b: Vec3, r: f32 }

impl Cloak {
    fn new(style: CloakStyle) -> Self { Self { style, drop: style.length / (H - 1) as f32, p: vec![Vec3::ZERO; W * H], old: vec![Vec3::ZERO; W * H], ready: false } }

    /// Attachment points around the shoulders and back, in rest pose.
    fn pin(&self, i: usize) -> Vec3 {
        let a = (72.0 + 216.0 * i as f32 / (W - 1) as f32).to_radians();
        let [w, d, h] = self.style.shoulders;
        Vec3::new(a.sin() * w, h - a.cos().max(0.0) * 0.05, a.cos() * d - 0.012)
    }
    fn rest_width(&self, row: usize) -> f32 { self.pin(6).distance(self.pin(7)) * (1.0 + self.style.flare * row as f32 / (H - 1) as f32) }

    #[allow(clippy::too_many_arguments)]
    fn update(&mut self, joints: &[Mat4], rig: &Rig, rest: &[Vec3], root: Vec3, ground: f32, t: f32, dt: f32) {
        let chest = joints[rig.chest];
        let pins: Vec<Vec3> = (0..W).map(|i| chest.transform_point3(self.pin(i))).collect();
        if !self.ready || self.p[W / 2].distance(pins[W / 2]) > 1.2 {
            for j in 0..H { for i in 0..W { let q = self.pin(i); let flare = 1.0 + 0.5 * j as f32 / H as f32; self.p[j * W + i] = chest.transform_point3(Vec3::new(q.x * flare, q.y - j as f32 * self.drop, q.z * flare - 0.03)); } }
            self.old = self.p.clone(); self.ready = true;
        }
        let at = |b: usize, offset: Vec3| joints[b].transform_point3(rest[b] + offset);
        let v = Vec3::new;
        let mut solids = vec![
            Capsule { a: at(rig.pelvis, v(0.05, -0.05, 0.0)), b: at(rig.chest, v(0.055, 0.13, 0.0)), r: 0.13 }, Capsule { a: at(rig.pelvis, v(-0.05, -0.05, 0.0)), b: at(rig.chest, v(-0.055, 0.13, 0.0)), r: 0.13 },
            Capsule { a: at(rig.pelvis, v(-0.1, 0.05, -0.13)), b: at(rig.pelvis, v(0.1, 0.05, -0.13)), r: 0.06 }, Capsule { a: at(rig.pelvis, v(-0.05, -0.2, -0.01)), b: at(rig.pelvis, v(0.05, -0.2, -0.01)), r: 0.17 },
        ];
        for l in &rig.legs { solids.push(Capsule { a: at(l.root, Vec3::ZERO), b: at(l.mid, Vec3::ZERO), r: 0.105 }); solids.push(Capsule { a: at(l.mid, Vec3::ZERO), b: at(l.end, Vec3::ZERO), r: 0.085 }); }
        for a in &rig.arms { solids.push(Capsule { a: at(a.root, Vec3::ZERO), b: at(a.mid, Vec3::ZERO), r: 0.092 }); solids.push(Capsule { a: at(a.mid, Vec3::ZERO), b: at(a.end, Vec3::ZERO), r: 0.078 }); }

        const STEPS: usize = 4;
        let h = (dt / STEPS as f32).max(1e-4);
        for step in 0..STEPS {
            let gust = 0.55 + 0.45 * (t * 0.7).sin() * (t * 1.9 + 1.0).sin();
            for j in 1..H { for i in 0..W {
                let k = j * W + i;
                let vel = (self.p[k] - self.old[k]).clamp_length_max(12.0 * h) * (1.0 - 1.7 * h);
                let flutter = (t * 6.0 + self.p[k].x * 3.0 + self.p[k].y * 5.0 + i as f32 * 0.4).sin();
                let wind = v(1.5, 0.25, 0.9) * gust * (1.0 + flutter * 0.8);
                self.old[k] = self.p[k];
                self.p[k] += vel + (Vec3::NEG_Y * 17.0 + wind) * h * h; // heavier than air: wet oilskin
            } }
            let follow = (step + 1) as f32 / STEPS as f32;
            for i in 0..W { let q = self.p[i].lerp(pins[i], follow); self.old[i] = q; self.p[i] = q; }
            for _ in 0..7 {
                for j in 0..H { for i in 0..W {
                    if i + 1 < W { self.link(j * W + i, j * W + i + 1, self.rest_width(j), 1.0); }
                    if j + 1 < H { self.link(j * W + i, (j + 1) * W + i, self.drop, 1.0); }
                    if i + 1 < W && j + 1 < H { let d = self.drop.hypot(self.rest_width(j)); self.link(j * W + i, (j + 1) * W + i + 1, d, 0.35); self.link(j * W + i + 1, (j + 1) * W + i, d, 0.35); }
                    if j + 2 < H { self.link(j * W + i, (j + 2) * W + i, self.drop * 2.0, 0.12); } // resists crumpling
                } }
                for k in W..W * H {
                    for c in &solids {
                        let axis = c.b - c.a;
                        let near = c.a + axis * ((self.p[k] - c.a).dot(axis) / axis.length_squared().max(1e-6)).clamp(0.0, 1.0);
                        let away = self.p[k] - near;
                        if away.length_squared() < c.r * c.r { self.p[k] = near + away.normalize_or(Vec3::NEG_Z) * c.r; self.old[k] = self.old[k].lerp(self.p[k], 0.25); }
                    }
                    // Too heavy to fly up behind a sudden turn.
                    let row = (k / W) as f32; self.p[k].y = self.p[k].y.min(pins[k % W].y - row * self.drop * 0.55);
                    if (self.p[k].xz() - root.xz()).length() < 2.0 { self.p[k].y = self.p[k].y.max(ground + 0.03); }
                }
            }
        }
    }
    fn link(&mut self, a: usize, b: usize, len: f32, stiff: f32) {
        let d = self.p[b] - self.p[a];
        let l = d.length().max(1e-5);
        // Pinned points never move; the other end takes the whole correction.
        let (wa, wb) = match (a < W, b < W) { (true, true) => return, (true, false) => (0.0, 1.0), (false, true) => (1.0, 0.0), _ => (0.5, 0.5) };
        let fix = d * ((l - len) / l) * stiff;
        self.p[a] += fix * wa; self.p[b] -= fix * wb;
    }

    /// Two smooth sheets, outside and lining, already in world space.
    fn mesh(&self, world_joint: u8) -> Vec<SkinVertex> {
        let get = |i: isize, j: isize| self.p[j.clamp(0, H as isize - 1) as usize * W + i.clamp(0, W as isize - 1) as usize];
        let (outer, lining) = (hex(self.style.outer), hex(self.style.lining));
        let vertex = |i: usize, j: usize, inside: bool| {
            let (x, y) = (i as isize, j as isize);
            let n = (get(x, y + 1) - get(x, y - 1)).cross(get(x + 1, y) - get(x - 1, y)).normalize_or(Vec3::NEG_Z);
            SkinVertex { pos: get(x, y) + n * if inside { -0.004 } else { 0.004 }, normal: if inside { -n } else { n }, color: if inside { lining } else { outer * (0.8 + 0.2 * j as f32 / H as f32) }, // The shader frays and soils the edges of anything with negative glow, using rest as 0..1 cloth coordinates.
                material: 0.0, glow: -1.0, rest: Vec3::new(i as f32 / (W - 1) as f32, j as f32 / (H - 1) as f32, 0.0), joints: [world_joint, 0, 0, 0], weights: [1.0, 0.0, 0.0, 0.0] }
        };
        let mut out = Vec::with_capacity(W * H * 12);
        for j in 0..H - 1 { for i in 0..W - 1 {
            let q = |s| [vertex(i, j, s), vertex(i, j + 1, s), vertex(i + 1, j + 1, s), vertex(i + 1, j, s)];
            let ([a, b, c, d], [e, f, g, h]) = (q(false), q(true));
            out.extend([a, b, c, a, c, d, e, g, f, e, h, g]);
        } }
        out
    }
}
