//! Synthesised sound: no audio files.
//!
//! The game thread (`Audio`) turns events into `Cue`s and the surroundings into a `Scene`;
//! the sound thread (`Synth`) owns everything that rings and never allocates or waits.
use std::{collections::HashSet, f32::consts::{PI, TAU}, sync::{Arc, Mutex}};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use glam::{Vec2, Vec3, Vec3Swizzles};
use openheim_core::{creatures::{Mood, Temper}, sim::{Event, Sim, forward, sun_dir}, terrain::Biome};

// ---------------------------------------------------------------- shared

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ground { Grass, Sand, Stone, Wood, Water }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sfx {
    Chop, Mine, Crash, Step(Ground), Land(Ground), Swim, Rustle, Pick, Craft, Eat, Knock, Dismantle, Collapse, Refuse, Creak { open: bool }, Lid, Hurt, Died,
    Swing, Draw, Shot, Hit, Kill, Block, Perfect, Bell, Stomp, Sleep, Home, Victory, Dig, Boom, Spit, Coin,
}

/// One sound to start: loudness, position between the ears (-1..1), distance (0 near, 1 far) and pitch factor.
#[derive(Clone, Copy, Debug)]
struct Cue { sfx: Sfx, gain: f32, pan: f32, far: f32, pitch: f32 }

/// What the surroundings sound like; every level is 0..1.
#[derive(Clone, Copy, Debug, Default)]
struct Scene { wind: f32, surf: f32, surf_pan: f32, birds: f32, crickets: f32, fire: f32, fire_pan: f32, cover: f32, night: f32, tense: f32 }

const QUEUE: usize = 48;
struct Mailbox { cues: [Option<Cue>; QUEUE], len: usize, scene: Scene }

// ---------------------------------------------------------------- building blocks

struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 17; self.0 ^= self.0 << 5; self.0 as f32 / 2_147_483_648.0 - 1.0 }
    fn unit(&mut self) -> f32 { self.next() * 0.5 + 0.5 }
    fn range(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.unit() }
    fn below(&mut self, n: usize) -> usize { ((self.unit() * n as f32) as usize).min(n - 1) }
    fn chance(&mut self, p: f32) -> bool { self.unit() < p }
}

/// State variable filter: one state, three outputs (low, band, high).
#[derive(Clone, Copy, Default)]
struct Svf { a: f32, b: f32, g: f32, k: f32 }
impl Svf {
    fn tune(&mut self, hz: f32, q: f32, sr: f32) { self.g = (PI * (hz / sr).clamp(0.0003, 0.45)).tan(); self.k = 1.0 / q; }
    fn run(&mut self, x: f32) -> (f32, f32, f32) {
        let band = (self.a + self.g * (x - self.b)) / (1.0 + self.g * (self.g + self.k));
        let low = self.b + self.g * band;
        self.a = 2.0 * band - self.a; self.b = 2.0 * low - self.b;
        (low, band * self.k, x - self.k * band - low)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Wave { Sine, Triangle, Saw, Noise, /// Sine bent by a second one: frequency ratio and depth. The depth fades with the note.
    Fm(f32, f32) }
#[derive(Clone, Copy, PartialEq)]
enum Pass { All, Low, Band, High }
#[derive(Clone, Copy, PartialEq)]
enum Bus { Effect, Outdoor, Music }

/// Recipe for one voice; effects are built from several.
#[derive(Clone, Copy)]
struct Tone { wave: Wave, hz: f32, to: f32, len: f32, vol: f32, attack: f32, delay: f32, pass: Pass, cut: f32, cut_to: f32, q: f32, /// Hold the level and let go at the end, instead of dying away.
    hold: bool, vibrato: f32, room: f32 }
fn tone(wave: Wave, hz: f32, len: f32, vol: f32) -> Tone { Tone { wave, hz, to: hz, len, vol, attack: 0.002, delay: 0.0, pass: Pass::All, cut: 1000.0, cut_to: 1000.0, q: 0.8, hold: false, vibrato: 0.0, room: 0.12 } }
fn hiss(pass: Pass, cut: f32, len: f32, vol: f32) -> Tone { tone(Wave::Noise, 0.0, len, vol).filter(pass, cut) }
impl Tone {
    fn to(self, to: f32) -> Self { Self { to, ..self } }
    fn sweep(self, cut_to: f32) -> Self { Self { cut_to, ..self } }
    fn at(self, delay: f32) -> Self { Self { delay, ..self } }
    fn attack(self, attack: f32) -> Self { Self { attack, ..self } }
    fn q(self, q: f32) -> Self { Self { q, ..self } }
    fn room(self, room: f32) -> Self { Self { room, ..self } }
    fn filter(self, pass: Pass, cut: f32) -> Self { Self { pass, cut, cut_to: cut, ..self } }
    fn held(self) -> Self { Self { hold: true, ..self } }
    fn vibrato(self, vibrato: f32) -> Self { Self { vibrato, ..self } }
}

#[derive(Clone, Copy)]
struct Voice { on: bool, tone: Tone, bus: Bus, wait: f32, t: f32, phase: f32, phase2: f32, env: f32, fall: f32, hz: f32, bend: f32, cut: f32, cut_bend: f32, svf: Svf, l: f32, r: f32, tick: u32 }

/// Plucked string: a burst of noise circling in a damped loop.
struct Pluck { line: Vec<f32>, delay: f32, at: usize, last: f32, keep: f32, left: f32, wait: f32, l: f32, r: f32 }

const VOICES: usize = 112;
const PLUCKS: usize = 10;

/// Four damped delay lines feeding each other: a small, dark room.
struct Room { lines: [Vec<f32>; 4], at: [usize; 4], low: [f32; 4] }
impl Room {
    fn new(sr: f32) -> Self { Self { lines: [0.0437, 0.0531, 0.0613, 0.0729].map(|s| vec![0.0; (s * sr) as usize + 1]), at: [0; 4], low: [0.0; 4] } }
    fn run(&mut self, l: f32, r: f32) -> (f32, f32) {
        let mut o = [0.0; 4];
        for (i, o) in o.iter_mut().enumerate() { self.low[i] += (self.lines[i][self.at[i]] - self.low[i]) * 0.42; *o = self.low[i]; }
        let sum = (o[0] + o[1] + o[2] + o[3]) * 0.5;
        for i in 0..4 {
            // The tiny constant keeps the fading tail out of slow denormal numbers.
            self.lines[i][self.at[i]] = (o[i] - sum) * 0.84 + if i % 2 == 0 { l } else { r } + 1e-18;
            self.at[i] = (self.at[i] + 1) % self.lines[i].len();
        }
        (o[0] + o[2], o[1] + o[3])
    }
}

fn ears(pan: f32) -> (f32, f32) { let a = (pan.clamp(-0.92, 0.92) + 1.0) * PI / 4.0; (a.cos(), a.sin()) }
/// Semitones above the D below middle C.
fn pitch(semitones: i32) -> f32 { 146.83 * (semitones as f32 / 12.0).exp2() }
fn degree(mode: [i32; 7], d: i32) -> i32 { mode[d.rem_euclid(7) as usize] + 12 * d.div_euclid(7) }

// ---------------------------------------------------------------- the sound thread

/// Memory of the composer between notes.
struct Music { motif: [i32; 5], beats: [f32; 5], next: f32, index: usize, count: usize, shift: i32, step: u32, bowed: bool, fighting: bool }

struct Synth {
    sr: f32, rng: Noise, voices: [Voice; VOICES], plucks: [Pluck; PLUCKS], room: Room, music: Music,
    want: Scene, now: Scene, tick: usize,
    // Ambience
    gust: f32, gust_to: f32, gust_left: f32, wind: [Svf; 2], brown: [f32; 2], surf: [Svf; 2], swell: [f32; 2], waves: [f32; 2], muffle: [f32; 2], cricket: [f32; 2], cricket_tone: [f32; 2], next_bird: f32,
    ember: f32, crackle: Svf, flame: f32,
    // Output
    duck: f32, squeeze: f32, dc: [(f32, f32); 2],
}

/// Samples between updates of everything that changes slowly.
const SLOW: usize = 32;

impl Synth {
    fn new(sr: f32, seed: u32) -> Self {
        let voice = Voice { on: false, tone: tone(Wave::Sine, 100.0, 0.1, 0.0), bus: Bus::Effect, wait: 0.0, t: 0.0, phase: 0.0, phase2: 0.0, env: 0.0, fall: 1.0, hz: 0.0, bend: 1.0, cut: 0.0, cut_bend: 1.0, svf: Svf::default(), l: 0.0, r: 0.0, tick: 0 };
        let mut s = Self {
            sr, rng: Noise(seed | 1), voices: [voice; VOICES], room: Room::new(sr),
            plucks: std::array::from_fn(|_| Pluck { line: vec![0.0; (sr / 50.0) as usize + 4], delay: 100.0, at: 0, last: 0.0, keep: 0.0, left: 0.0, wait: 0.0, l: 0.0, r: 0.0 }),
            music: Music { motif: [0, 2, 4, 3, 1], beats: [2.0, 1.0, 1.0, 2.0, 3.0], next: 5.0, index: 0, count: 0, shift: 0, step: 0, bowed: false, fighting: false },
            want: Scene::default(), now: Scene::default(), tick: 0,
            gust: 0.4, gust_to: 0.5, gust_left: 0.0, wind: Default::default(), brown: [0.0; 2], surf: Default::default(), swell: [0.0; 2], waves: [0.0, 0.47], muffle: [0.0; 2], cricket: [0.0, 0.4], cricket_tone: [0.0; 2], next_bird: 1.5,
            ember: 0.0, crackle: Svf::default(), flame: 0.0,
            duck: 0.0, squeeze: 1.0, dc: [(0.0, 0.0); 2],
        };
        s.crackle.tune(2600.0, 1.6, sr);
        s
    }

    fn voice(&mut self, tone: Tone, bus: Bus, gain: f32, pan: f32) {
        // A free voice, or else the faintest one that is already sounding.
        let loud = |v: &Voice| v.env * (v.l + v.r) + if v.t < 0.02 { 1.0 } else { 0.0 };
        let free = self.voices.iter().position(|v| !v.on);
        let Some(i) = free.or_else(|| (0..VOICES).filter(|&i| self.voices[i].wait <= 0.0).min_by(|&a, &b| loud(&self.voices[a]).total_cmp(&loud(&self.voices[b])))) else { return };
        let (l, r) = ears(pan);
        let n = (tone.len * self.sr).max(1.0);
        let bend = |a: f32, b: f32| if a > 0.0 && b > 0.0 { ((b / a).ln() / n).exp() } else { 1.0 };
        self.voices[i] = Voice {
            on: true, tone, bus, wait: tone.delay, t: 0.0, phase: 0.0, phase2: 0.0, env: 1.0, fall: if tone.hold { 1.0 } else { (-6.9 / (n - tone.attack * self.sr).max(1.0)).exp() },
            hz: tone.hz, bend: bend(tone.hz, tone.to), cut: tone.cut, cut_bend: bend(tone.cut, tone.cut_to), svf: Svf::default(), l: l * gain * tone.vol, r: r * gain * tone.vol, tick: 0,
        };
    }

    fn pluck(&mut self, hz: f32, vol: f32, pan: f32, delay: f32, bright: f32, ring: f32) {
        let i = (0..PLUCKS).min_by(|&a, &b| self.plucks[a].left.total_cmp(&self.plucks[b].left)).unwrap_or(0);
        let p = &mut self.plucks[i];
        // The averaging filter in the loop adds half a sample of its own.
        p.delay = (self.sr / hz - 0.5).clamp(8.0, p.line.len() as f32 - 4.0);
        let n = p.delay as usize + 2;
        p.line.fill(0.0);
        let (mut low, mut mean) = (0.0, 0.0);
        for x in &mut p.line[..n] { low += (self.rng.next() - low) * bright; *x = low; mean += low / n as f32; }
        let peak = p.line[..n].iter().fold(0.01f32, |m, x| m.max((x - mean).abs()));
        for x in &mut p.line[..n] { *x = (*x - mean) / peak; }
        (p.at, p.last, p.keep, p.left, p.wait) = (n, 0.0, (-6.9 / (ring * hz)).exp(), ring, delay);
        let (l, r) = ears(pan);
        (p.l, p.r) = (l * vol, r * vol);
    }

    /// Start every voice of one effect.
    fn play(&mut self, c: Cue) {
        use Pass::{Band, High, Low};
        use Wave::{Fm, Saw, Sine, Triangle};
        self.duck = self.duck.max((c.gain * 0.8).min(1.0));
        let air = 1.0 - 0.65 * c.far.clamp(0.0, 1.0);
        let mut v = |t: Tone| {
            let (p, a) = (c.pitch, c.pitch * air);
            self.voice(Tone { hz: t.hz * p, to: t.to * p, cut: t.cut * a, cut_to: t.cut_to * a, room: t.room + 0.25 * c.far, ..t }, Bus::Effect, c.gain, c.pan);
        };
        match c.sfx {
            Sfx::Chop => {
                v(hiss(High, 2400.0, 0.02, 0.3)); v(hiss(Band, 850.0, 0.09, 0.8).sweep(420.0));
                for (r, len, vol) in [(1.0, 0.16, 0.42), (2.57, 0.09, 0.22), (4.4, 0.05, 0.12)] { v(tone(Sine, 205.0 * r, len, vol).to(190.0 * r)); }
                v(tone(Sine, 120.0, 0.13, 0.4).to(62.0)); v(hiss(Band, 1900.0, 0.05, 0.09).at(0.07)); v(hiss(Band, 2300.0, 0.04, 0.06).at(0.13));
            }
            Sfx::Mine => {
                v(hiss(High, 3500.0, 0.03, 0.45)); v(hiss(Band, 1500.0, 0.07, 0.4));
                for (r, len, vol) in [(1.0, 0.22, 0.13), (1.83, 0.16, 0.09), (2.71, 0.1, 0.07), (3.94, 0.06, 0.04)] { v(tone(Sine, 1370.0 * r, len, vol)); }
                v(tone(Sine, 170.0, 0.08, 0.35).to(90.0));
                for (at, cut) in [(0.09, 2800.0), (0.15, 3600.0), (0.24, 3100.0)] { v(hiss(Band, cut, 0.03, 0.09).at(at).q(3.0)); }
            }
            Sfx::Crash => {
                v(hiss(Low, 700.0, 1.6, 0.75).sweep(120.0).attack(0.03)); v(hiss(High, 2600.0, 1.3, 0.15).sweep(1400.0).attack(0.08));
                v(tone(Sine, 74.0, 0.9, 0.7).to(31.0)); v(tone(Triangle, 130.0, 0.3, 0.25).to(70.0));
                for (at, hz) in [(0.05, 260.0), (0.13, 340.0), (0.26, 220.0), (0.44, 300.0), (0.7, 250.0)] { v(tone(Fm(2.57, 1.5), hz, 0.09, 0.2).at(at)); v(hiss(Band, hz * 6.0, 0.05, 0.25).at(at)); }
            }
            Sfx::Step(g) | Sfx::Land(g) => {
                let k = if matches!(c.sfx, Sfx::Land(_)) { v(tone(Sine, 85.0, 0.14, 0.5).to(45.0)); 3.4 } else { 2.0 };
                match g {
                    Ground::Grass => { v(hiss(Low, 420.0, 0.07, 0.544 * k)); v(hiss(Band, 2600.0, 0.11, 0.128 * k).attack(0.025)); v(hiss(Band, 3800.0, 0.06, 0.068 * k).at(0.06).attack(0.02)); }
                    Ground::Sand => { v(hiss(Low, 350.0, 0.08, 0.34 * k)); v(hiss(Band, 1500.0, 0.15, 0.2 * k).attack(0.035).sweep(900.0)); }
                    Ground::Stone => { v(hiss(Band, 2100.0, 0.035, 0.192 * k)); v(tone(Sine, 480.0, 0.03, 0.054 * k).to(300.0)); v(hiss(High, 3800.0, 0.06, 0.03 * k).at(0.045)); v(hiss(Low, 260.0, 0.06, 0.18 * k)); }
                    Ground::Wood => { v(tone(Sine, 168.0, 0.1, 0.13 * k).to(140.0)); v(tone(Sine, 415.0, 0.05, 0.04 * k)); v(hiss(Band, 900.0, 0.04, 0.11 * k)); }
                    Ground::Water => { v(hiss(Band, 750.0, 0.2, 0.28 * k).attack(0.02).sweep(1700.0)); v(hiss(High, 3200.0, 0.16, 0.05 * k).at(0.05).attack(0.03)); v(tone(Sine, 420.0, 0.07, 0.07 * k).to(880.0).at(0.07)); v(tone(Sine, 610.0, 0.05, 0.05 * k).to(1250.0).at(0.13)); }
                }
            }
            Sfx::Swim => { v(hiss(Band, 520.0, 0.5, 0.45).attack(0.14).sweep(1100.0)); for (at, hz) in [(0.2, 380.0), (0.29, 520.0), (0.4, 450.0)] { v(tone(Sine, hz, 0.07, 0.06).to(hz * 2.1).at(at)); } }
            Sfx::Rustle => for (at, cut, vol) in [(0.0, 2900.0, 0.4), (0.07, 4200.0, 0.3), (0.15, 3400.0, 0.36), (0.24, 2500.0, 0.2)] { v(hiss(Band, cut, 0.12, vol).at(at).attack(0.03).q(1.2)); },
            Sfx::Pick => { v(tone(Triangle, 520.0, 0.09, 0.1).to(690.0)); v(tone(Sine, 780.0, 0.16, 0.08).at(0.06)); }
            Sfx::Craft => {
                for at in [0.0, 0.15] { v(tone(Fm(2.57, 1.2), 310.0, 0.08, 0.28).at(at)); v(hiss(Band, 1600.0, 0.04, 0.3).at(at)); }
                for (i, hz) in [440.0, 587.3, 659.3].into_iter().enumerate() { v(tone(Fm(2.0, 0.9), hz, 0.7, 0.12).at(0.28 + i as f32 * 0.08).room(0.4)); }
            }
            Sfx::Eat => { for (at, cut) in [(0.0, 1300.0), (0.16, 1050.0), (0.33, 1200.0)] { v(hiss(Band, cut, 0.07, 0.38).at(at).q(1.5)); v(hiss(High, 3000.0, 0.03, 0.12).at(at + 0.015)); } v(tone(Sine, 210.0, 0.12, 0.16).to(130.0).at(0.55)); }
            Sfx::Knock => for (at, k) in [(0.0, 1.0), (0.13, 0.7)] {
                v(hiss(Band, 1100.0, 0.035, 0.5 * k).at(at)); v(tone(Sine, 245.0, 0.11, 0.4 * k).to(225.0).at(at)); v(tone(Sine, 640.0, 0.05, 0.16 * k).at(at)); v(tone(Sine, 100.0, 0.08, 0.3 * k).to(65.0).at(at));
            },
            Sfx::Dismantle => { v(hiss(Band, 1500.0, 0.05, 0.4)); v(tone(Saw, 95.0, 0.16, 0.16).to(170.0).filter(Band, 900.0).q(3.0)); for (at, hz) in [(0.14, 290.0), (0.25, 215.0)] { v(tone(Fm(2.57, 1.0), hz, 0.1, 0.3).at(at)); v(hiss(Low, 900.0, 0.05, 0.25).at(at)); } }
            Sfx::Collapse => {
                v(hiss(Low, 500.0, 1.4, 0.7).sweep(90.0)); v(tone(Sine, 66.0, 0.8, 0.6).to(32.0));
                for (i, at) in [0.0, 0.09, 0.2, 0.28, 0.43, 0.55, 0.78, 1.0].into_iter().enumerate() { let hz = 180.0 + (i * 67 % 190) as f32; v(tone(Fm(2.57, 1.4), hz, 0.12, 0.26).at(at)); v(hiss(Band, hz * 5.0, 0.05, 0.3).at(at)); }
            }
            Sfx::Refuse => for (at, hz) in [(0.0, 196.0), (0.1, 165.0)] { v(tone(Triangle, hz, 0.11, 0.24).at(at).filter(Low, 900.0)); },
            Sfx::Creak { open } => {
                // Dry wood sticks and slips: a slow buzz through a few narrow resonances.
                let (a, b) = if open { (38.0, 74.0) } else { (70.0, 40.0) };
                for (cut, vol) in [(620.0, 0.34), (1240.0, 0.22), (2150.0, 0.12)] { v(tone(Saw, a, 0.5, vol).to(b).filter(Band, cut).sweep(cut * if open { 1.25 } else { 0.85 }).q(7.0).held().attack(0.06).vibrato(0.04)); }
                if open { v(hiss(Band, 1500.0, 0.03, 0.25)); } else { v(tone(Sine, 125.0, 0.14, 0.5).to(80.0).at(0.46)); v(hiss(Low, 900.0, 0.06, 0.5).at(0.46)); }
            }
            Sfx::Lid => { v(tone(Saw, 55.0, 0.22, 0.2).to(90.0).filter(Band, 800.0).q(6.0).held().attack(0.04)); v(tone(Sine, 190.0, 0.1, 0.3).to(150.0).at(0.2)); v(hiss(Band, 900.0, 0.04, 0.25).at(0.2)); }
            Sfx::Hurt => { v(hiss(Low, 600.0, 0.1, 0.6)); v(tone(Saw, 185.0, 0.24, 0.26).to(112.0).filter(Band, 720.0).q(1.6).attack(0.015)); v(tone(Sine, 95.0, 0.16, 0.45).to(50.0)); }
            Sfx::Died => { v(tone(Sine, 60.0, 1.6, 0.5).to(30.0)); for (i, hz) in [293.7, 261.6, 220.0, 146.8].into_iter().enumerate() { v(tone(Fm(1.0, 1.1), hz, 2.2, 0.15).at(0.3 + i as f32 * 0.42).attack(0.03).room(0.6)); } }
            Sfx::Swing => v(hiss(Band, 520.0, 0.2, 0.9).sweep(1900.0).attack(0.07).q(1.4)),
            Sfx::Draw => v(tone(Saw, 44.0, 0.5, 0.4).to(86.0).filter(Band, 1000.0).sweep(1500.0).q(6.0).held().attack(0.12)),
            Sfx::Shot => { v(tone(Triangle, 210.0, 0.2, 0.34).to(125.0)); v(tone(Fm(1.5, 2.0), 420.0, 0.07, 0.16)); v(hiss(Band, 2600.0, 0.22, 0.22).sweep(1100.0).attack(0.012)); }
            Sfx::Hit => { v(hiss(Low, 900.0, 0.09, 0.8).sweep(250.0)); v(tone(Sine, 170.0, 0.13, 0.5).to(58.0)); v(hiss(Band, 1700.0, 0.03, 0.3)); }
            Sfx::Kill => { v(hiss(Low, 700.0, 0.2, 0.7).sweep(150.0)); v(tone(Sine, 150.0, 0.3, 0.5).to(40.0)); v(tone(Saw, 330.0, 0.5, 0.16).to(95.0).filter(Band, 900.0).sweep(380.0).q(2.0).attack(0.03).at(0.05).room(0.3)); v(hiss(High, 3000.0, 0.5, 0.05).attack(0.1).at(0.25)); }
            Sfx::Block => { v(hiss(Band, 1500.0, 0.05, 0.55)); v(tone(Fm(2.57, 1.8), 235.0, 0.14, 0.45)); v(tone(Sine, 110.0, 0.12, 0.4).to(70.0)); }
            Sfx::Perfect => { v(hiss(High, 3000.0, 0.03, 0.35)); v(tone(Sine, 140.0, 0.12, 0.35).to(80.0)); for (r, len, vol) in [(1.0, 1.0, 0.16), (1.51, 0.8, 0.11), (2.67, 0.5, 0.08), (4.1, 0.25, 0.05)] { v(tone(Sine, 1174.7 * r, len, vol).room(0.35)); } }
            Sfx::Bell => {
                v(hiss(Band, 900.0, 0.06, 0.4)); v(tone(Sine, 55.0, 1.2, 0.35));
                for (r, len, vol) in [(0.5, 6.0, 0.26), (1.0, 5.0, 0.24), (1.004, 5.0, 0.16), (1.19, 3.8, 0.17), (1.5, 2.8, 0.09), (2.0, 2.6, 0.13), (2.74, 1.5, 0.07), (3.76, 0.8, 0.05), (5.3, 0.4, 0.03)] { v(tone(Sine, 116.5 * r, len, vol).room(0.35)); }
            }
            Sfx::Stomp => { v(tone(Sine, 78.0, 0.7, 0.85).to(27.0)); v(hiss(Low, 420.0, 0.6, 0.7).sweep(80.0)); for at in [0.12, 0.2, 0.31] { v(hiss(Band, 1200.0, 0.05, 0.14).at(at)); } }
            Sfx::Dig => { v(hiss(Band, 1100.0, 0.12, 0.5).sweep(500.0).attack(0.02)); v(hiss(Low, 420.0, 0.14, 0.6).at(0.03)); v(tone(Sine, 110.0, 0.1, 0.35).to(60.0).at(0.03)); for (at, cut) in [(0.26, 1800.0), (0.33, 2300.0), (0.41, 1600.0)] { v(hiss(Band, cut, 0.06, 0.13).at(at)); } }
            Sfx::Boom => { v(tone(Sine, 62.0, 1.3, 0.8).to(22.0)); v(hiss(Low, 900.0, 1.3, 0.8).sweep(70.0).room(0.4)); v(hiss(Band, 1800.0, 0.09, 0.5).sweep(500.0)); for (at, cut) in [(0.3, 1500.0), (0.44, 1900.0), (0.63, 1300.0), (0.85, 1700.0)] { v(hiss(Band, cut, 0.05, 0.12).at(at)); } }
            Sfx::Spit => { v(hiss(Band, 700.0, 0.14, 0.6).sweep(1900.0).attack(0.02).q(1.5)); v(tone(Sine, 240.0, 0.16, 0.3).to(520.0)); v(tone(Sine, 130.0, 0.12, 0.25).to(80.0)); }
            Sfx::Coin => for (at, hz) in [(0.0, 1568.0), (0.07, 2093.0), (0.17, 1760.0)] { v(tone(Fm(2.76, 0.8), hz, 0.32, 0.1).at(at).room(0.3)); },
            Sfx::Sleep => for (i, hz) in [440.0, 370.0, 293.7, 220.0, 293.7].into_iter().enumerate() { v(tone(Fm(2.0, 0.6), hz, 2.6, 0.14).at(i as f32 * 0.34).attack(0.02).room(0.7)); },
            Sfx::Home => for (i, hz) in [293.7, 440.0].into_iter().enumerate() { v(tone(Fm(2.0, 0.7), hz, 1.1, 0.15).at(i as f32 * 0.14).room(0.5)); },
            Sfx::Victory => { for (i, hz) in [293.7, 370.0, 440.0, 587.3, 740.0, 880.0].into_iter().enumerate() { v(tone(Fm(1.0, 1.2), hz, 2.4, 0.15).at(0.5 + i as f32 * 0.17).attack(0.01).room(0.6)); } v(tone(Saw, 146.8, 3.4, 0.07).at(0.5).held().attack(0.5).filter(Low, 700.0).vibrato(0.004).room(0.5)); }
        }
    }

    fn bow(&mut self, hz: f32, len: f32, vol: f32, pan: f32, delay: f32) {
        // Two slightly detuned strings under one soft bow.
        for (d, p) in [(0.9975, -0.2), (1.0025, 0.2)] {
            let t = tone(Wave::Saw, hz * d, len, vol).at(delay).attack((len * 0.3).min(1.1)).held().vibrato(0.004).filter(Pass::Low, (hz * 3.2).min(1300.0)).room(0.45);
            self.voice(t, Bus::Music, 1.0, pan + p);
        }
    }
    fn drum(&mut self, hz: f32, vol: f32, pan: f32) {
        self.voice(tone(Wave::Sine, hz * 1.7, 0.34, vol).to(hz * 0.8).room(0.3), Bus::Music, 1.0, pan);
        self.voice(hiss(Pass::Low, hz * 7.0, 0.06, vol * 0.7), Bus::Music, 1.0, pan);
    }

    /// Write the next note; called when the last one has had its time.
    fn compose(&mut self) {
        const DAY: [i32; 7] = [0, 2, 4, 5, 7, 9, 10];
        const NIGHT: [i32; 7] = [0, 2, 3, 5, 7, 8, 10];
        const FIGHT: [i32; 7] = [0, 1, 3, 5, 7, 8, 10];
        if self.music.fighting {
            let (step, bar) = (self.music.step % 8, self.music.step / 8);
            self.music.step += 1;
            let root = [0, 0, 1, -2][(bar % 4) as usize] - 12;
            if step == 0 { self.bow(pitch(root), 2.5, 0.06, 0.0, 0.0); self.bow(pitch(root + 7), 2.4, 0.03, 0.3, 0.0); }
            if [0, 3, 6].contains(&step) { self.drum(62.0, if step == 0 { 0.34 } else { 0.24 }, -0.1); }
            else if self.rng.chance(0.45) { let vol = self.rng.range(0.05, 0.12); self.drum(118.0, vol, 0.35); }
            if step % 2 == 0 || self.rng.chance(0.3) {
                let d = [0, 4, 2, 1, 4, 0, 3, 2][(step + bar % 3) as usize % 8];
                self.pluck(pitch(root + 12 + degree(FIGHT, d)), 0.11, -0.35, 0.0, 0.35, 0.9);
            }
            self.music.next += 0.29;
            return;
        }
        let night = self.now.night > 0.5;
        let (mode, root, beat) = if night { (NIGHT, -5, 0.86) } else { (DAY, 0, 0.66) };
        if self.music.index == 0 {
            // A new phrase: usually the old motif moved or slightly changed, now and then a fresh one.
            if self.rng.chance(0.3) { for i in 0..5 { self.music.motif[i] = (self.music.motif[(i + 4) % 5] + self.rng.below(5) as i32 - 2).clamp(-1, 6); self.music.beats[i] = [1.0, 1.0, 2.0, 1.5, 3.0][self.rng.below(5)]; } }
            else { let i = self.rng.below(5); self.music.motif[i] = (self.music.motif[i] + self.rng.below(3) as i32 - 1).clamp(-1, 6); }
            self.music.count = 4 + self.rng.below(5);
            self.music.shift = [0, 0, 2, 4, -1][self.rng.below(5)];
            self.music.bowed = self.rng.chance(if night { 0.45 } else { 0.25 });
            let len = self.music.count as f32 * beat * 1.8 + 2.0;
            let low = root + [0, 0, 5, -2][self.rng.below(4)];
            self.bow(pitch(low - 12), len, 0.028, -0.25, 0.0); self.bow(pitch(low - 5), len, 0.018, 0.25, 0.8);
        }
        let (i, last) = (self.music.index, self.music.index + 1 >= self.music.count);
        // Phrases come to rest on the root or the fifth.
        let d = if last { [0, 4, 7][self.rng.below(3)] } else { self.music.motif[i % 5] + self.music.shift };
        let semis = root + degree(mode, d);
        let len = self.music.beats[i % 5] * beat;
        let vol = self.rng.range(0.13, 0.19) * if night { 0.8 } else { 1.0 };
        if self.music.bowed { self.bow(pitch(semis), len + 0.7, 0.05, 0.1, 0.0); }
        else {
            let pan = self.rng.range(-0.25, 0.25);
            self.pluck(pitch(semis + if night { 0 } else { 12 }), vol, pan, 0.0, 0.3, 3.6);
            if i % 5 == 0 || last { self.pluck(pitch(semis - 12), vol * 0.7, -pan, 0.02, 0.2, 4.2); }
        }
        if last { self.music.index = 0; self.music.next += len + self.rng.range(9.0, 22.0); } else { self.music.index += 1; self.music.next += len; }
    }

    fn bird(&mut self) {
        let (pan, gain) = (self.rng.range(-0.9, 0.9), self.now.birds * self.rng.range(0.25, 1.0));
        let (hz, kind) = (self.rng.range(2300.0, 3900.0), self.rng.below(4));
        let n = 2 + self.rng.below(5);
        let mut at = 0.0;
        for i in 0..n {
            let (from, to, len) = match kind {
                0 => (hz, hz * 1.35, 0.09),                                  // rising chips
                1 => (hz * 1.2, hz * 0.78, 0.16),                            // falling whistle
                2 => (hz * if i % 2 == 0 { 1.0 } else { 1.19 }, hz * if i % 2 == 0 { 1.02 } else { 1.16 }, 0.13), // two notes
                _ => (hz * 0.36, hz * 0.33, 0.34),                           // a dove, far off
            };
            self.voice(tone(Wave::Fm(1.0, 0.25), from, len, 0.05).to(to).at(at).attack(len * 0.3).room(0.5), Bus::Outdoor, gain, pan);
            at += len + self.rng.range(0.03, 0.09) + if kind == 3 { 0.16 } else { 0.0 };
        }
        self.next_bird = self.rng.range(1.2, 6.5) / (0.3 + self.now.birds);
    }

    /// Everything that changes slowly.
    fn slow(&mut self) {
        let dt = SLOW as f32 / self.sr;
        let k = 1.0 - (-dt / 0.7).exp();
        let (n, w) = (&mut self.now, &self.want);
        for (n, w) in [(&mut n.wind, w.wind), (&mut n.surf, w.surf), (&mut n.surf_pan, w.surf_pan), (&mut n.birds, w.birds), (&mut n.crickets, w.crickets), (&mut n.fire, w.fire), (&mut n.fire_pan, w.fire_pan), (&mut n.cover, w.cover), (&mut n.night, w.night), (&mut n.tense, w.tense)] { *n += (w - *n) * k; }

        self.gust_left -= dt;
        if self.gust_left <= 0.0 { self.gust_left = self.rng.range(1.5, 5.0); self.gust_to = self.rng.range(0.1, 1.0); }
        self.gust += (self.gust_to - self.gust) * (dt * 0.6);
        for c in 0..2 {
            self.wind[c].tune(170.0 + 520.0 * self.gust * (0.5 + self.now.wind) + 40.0 * c as f32, 0.9, self.sr);
            // A wave gathers, breaks and drains away.
            let p = &mut self.waves[c];
            *p = (*p + dt / (8.3 + 1.9 * c as f32)).fract();
            let s = if *p < 0.3 { (*p / 0.3).powi(2) } else { (1.0 - (*p - 0.3) / 0.7).powi(2) };
            self.swell[c] = 0.12 + 0.88 * s;
            self.surf[c].tune(260.0 + 1900.0 * s, 0.6, self.sr);
        }
        if self.now.birds > 0.05 { self.next_bird -= dt; if self.next_bird <= 0.0 { self.bird(); } }

        let fight = if self.music.fighting { self.want.tense > 0.5 || self.now.tense > 0.12 } else { self.now.tense > 0.3 };
        if fight != self.music.fighting {
            self.music.fighting = fight; self.music.index = 0; self.music.step = 0;
            self.music.next = if fight { 0.0 } else { 9.0 };
        }
        self.music.next -= dt;
        if self.music.next <= 0.0 { self.compose(); }
        self.duck *= (-dt / 0.5).exp();
    }

    /// Next pair of samples.
    fn frame(&mut self) -> (f32, f32) {
        if self.tick == 0 { self.slow(); }
        self.tick = (self.tick + 1) % SLOW;
        let (sr, dt) = (self.sr, 1.0 / self.sr);
        // left and right of each bus, and what goes to the room
        let (mut buses, mut send) = ([[0.0f32; 2]; 3], [0.0f32; 2]);
        let quiet = [1.0, 1.0, 1.0 - 0.5 * self.duck];

        for v in &mut self.voices {
            if !v.on { continue; }
            if v.wait > 0.0 { v.wait -= dt; continue; }
            let t = &v.tone;
            let hz = if t.vibrato > 0.0 { v.hz * (1.0 + t.vibrato * (v.t * 5.2 * TAU).sin() * (v.t * 1.5).min(1.0)) } else { v.hz };
            let x = match t.wave {
                Wave::Sine => (v.phase * TAU).sin(),
                Wave::Triangle => 1.0 - 4.0 * (v.phase - 0.5).abs(),
                Wave::Saw => {
                    // Rounded at the jump, or it would alias.
                    let (p, d) = (v.phase, (hz * dt).max(1e-6));
                    let fix = if p < d { let q = p / d; 2.0 * q - q * q - 1.0 } else if p > 1.0 - d { let q = (p - 1.0) / d; q * q + 2.0 * q + 1.0 } else { 0.0 };
                    2.0 * p - 1.0 - fix
                }
                Wave::Noise => self.rng.next(),
                Wave::Fm(ratio, depth) => { v.phase2 = (v.phase2 + hz * ratio * dt).fract(); (v.phase * TAU + (v.phase2 * TAU).sin() * depth * v.env).sin() }
            };
            v.phase = (v.phase + hz * dt).fract();
            v.hz *= v.bend;
            let x = if t.pass == Pass::All { x } else {
                if v.tick % 16 == 0 { v.svf.tune(v.cut, t.q, sr); }
                v.tick += 1; v.cut *= v.cut_bend;
                let (low, band, high) = v.svf.run(x);
                match t.pass { Pass::Low => low, Pass::Band => band, _ => high }
            };
            let mut e = v.env * (v.t / t.attack).min(1.0);
            if t.hold { let r = ((t.len - v.t) / (t.len * 0.35)).clamp(0.0, 1.0); e *= r * r * (3.0 - 2.0 * r); }
            if v.t >= t.attack { v.env *= v.fall; }
            v.t += dt;
            if v.t >= t.len { v.on = false; }
            let (x, b) = (x * e * quiet[v.bus as usize], &mut buses[v.bus as usize]);
            let (l, r) = (x * v.l, x * v.r);
            b[0] += l; b[1] += r; send[0] += l * t.room; send[1] += r * t.room;
        }
        for p in &mut self.plucks {
            if p.left <= 0.0 { continue; }
            if p.wait > 0.0 { p.wait -= dt; continue; }
            let n = p.line.len();
            let back = p.delay as usize;
            let f = p.delay - back as f32;
            let read = |d: usize| p.line[(p.at + n - d) % n];
            let x = read(back) * (1.0 - f) + read(back + 1) * f;
            let y = (x + p.last) * 0.5 * p.keep;
            p.last = x; p.line[p.at % n] = y; p.at = (p.at + 1) % n;
            p.left -= dt;
            let y = y * (p.left * 10.0).min(1.0) * quiet[Bus::Music as usize];
            let (l, r) = (y * p.l, y * p.r);
            let b = &mut buses[Bus::Music as usize];
            b[0] += l; b[1] += r; send[0] += l * 0.35; send[1] += r * 0.35;
        }

        let s = self.now;
        let fire = if s.fire > 0.001 {
            if self.rng.unit() < 11.0 * dt { self.ember = self.rng.range(0.2, 1.0).powi(2); }
            self.ember *= 1.0 - 420.0 * dt;
            if self.ember < 1e-6 { self.ember = 0.0; }
            let n = self.rng.next();
            self.flame += (n - self.flame) * (TAU * 190.0 * dt).min(1.0);
            (self.crackle.run(n * self.ember).1 * 0.55 + self.flame * 0.16) * s.fire
        } else { 0.0 };
        let (fl, fr) = ears(s.fire_pan);
        let shore = ears(s.surf_pan);
        let shore = [shore.0, shore.1];
        let shut = 1.0 - (-TAU * (14000.0 * (1.0 - s.cover).powi(3) + 480.0) * dt).exp();
        for c in 0..2 {
            let n = self.rng.next();
            self.brown[c] += (n - self.brown[c]) * (TAU * 420.0 * dt).min(1.0);
            let wind = self.wind[c].run(self.brown[c]).0 * s.wind * (0.25 + self.gust) * 0.55;
            // One wave to each side, both heard a little everywhere.
            let surf = if s.surf > 0.001 { self.surf[c].run(n).0 * self.swell[c] * s.surf * 0.2 * (0.35 + 0.65 * shore[c]) } else { 0.0 };
            let cricket = if s.crickets > 0.001 {
                let period = 0.71 + 0.13 * c as f32;
                self.cricket[c] = (self.cricket[c] + dt) % (period * 5.0);
                self.cricket_tone[c] = (self.cricket_tone[c] + (4150.0 + 330.0 * c as f32) * dt).fract();
                let t = self.cricket[c] % period;
                // Three wing strokes, and every fifth call is left out.
                if t < 0.12 && self.cricket[c] < period * 4.0 { (t / 0.04 * PI).sin().powi(2) * (self.cricket_tone[c] * TAU).sin() * 0.014 * s.crickets } else { 0.0 }
            } else { 0.0 };
            let out = buses[Bus::Outdoor as usize][c] + wind + surf + cricket;
            self.muffle[c] += (out - self.muffle[c]) * shut;
        }
        let open = 1.0 - 0.45 * s.cover;
        let (rl, rr) = self.room.run(send[0], send[1]);
        let mut out = [fl * fire + rl * 0.5, fr * fire + rr * 0.5];
        for (c, o) in out.iter_mut().enumerate() {
            *o += buses[0][c] + buses[2][c] + self.muffle[c] * open;
            // Take out any offset (below 12 Hz).
            let (x, y) = self.dc[c];
            let y = *o - x + y * (1.0 - TAU * 12.0 * dt);
            self.dc[c] = (*o, y);
            *o = y * 0.8;
        }
        // Turn down fast when it gets loud and recover slowly; the curve catches what slips through.
        let peak = out[0].abs().max(out[1].abs());
        let want = if peak > 0.7 { 0.7 / peak } else { 1.0 };
        self.squeeze += (want - self.squeeze) * if want < self.squeeze { (1500.0 * dt).min(1.0) } else { 5.0 * dt };
        (soft(out[0] * self.squeeze), soft(out[1] * self.squeeze))
    }
}

/// Straight up to 0.7, then bends and never passes 0.97.
fn soft(x: f32) -> f32 { let a = x.abs(); if a <= 0.7 { x } else { x.signum() * (0.7 + 0.27 * ((a - 0.7) / 0.27).tanh()) } }

// ---------------------------------------------------------------- the device

fn open(mail: &Arc<Mutex<Mailbox>>) -> Option<cpal::Stream> {
    let device = cpal::default_host().default_output_device()?;
    let config = device.default_output_config().ok()?;
    let stream = match config.sample_format() {
        SampleFormat::F32 => start::<f32>(&device, config.into(), mail.clone()),
        SampleFormat::F64 => start::<f64>(&device, config.into(), mail.clone()),
        SampleFormat::I16 => start::<i16>(&device, config.into(), mail.clone()),
        SampleFormat::I32 => start::<i32>(&device, config.into(), mail.clone()),
        SampleFormat::U16 => start::<u16>(&device, config.into(), mail.clone()),
        SampleFormat::U8 => start::<u8>(&device, config.into(), mail.clone()),
        _ => None,
    }?;
    stream.play().ok()?;
    Some(stream)
}

fn start<T: SizedSample + FromSample<f32>>(device: &cpal::Device, config: cpal::StreamConfig, mail: Arc<Mutex<Mailbox>>) -> Option<cpal::Stream> {
    let channels = usize::from(config.channels).max(1);
    let seed = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(7, |d| d.subsec_nanos());
    let mut synth = Synth::new(config.sample_rate as f32, seed);
    device.build_output_stream(config, move |data: &mut [T], _: &cpal::OutputCallbackInfo| { receive(&mut synth, &mail); fill(&mut synth, data, channels); }, |_| {}, None).ok()
}

/// Collect what the game sent; when it is writing just now, the next buffer will do.
fn receive(synth: &mut Synth, mail: &Mutex<Mailbox>) {
    let Ok(mut m) = mail.try_lock() else { return };
    let (cues, len) = (m.cues, m.len);
    synth.want = m.scene;
    m.len = 0;
    drop(m);
    for c in cues[..len].iter().flatten() { synth.play(*c); }
}

fn fill<T: Sample + FromSample<f32>>(synth: &mut Synth, data: &mut [T], channels: usize) {
    for frame in data.chunks_mut(channels) {
        let (l, r) = synth.frame();
        match frame {
            [one] => *one = T::from_sample((l + r) * 0.5),
            [a, b, rest @ ..] => { *a = T::from_sample(l); *b = T::from_sample(r); rest.fill(T::EQUILIBRIUM); }
            [] => {}
        }
    }
}

// ---------------------------------------------------------------- the game thread

pub struct Audio {
    mail: Arc<Mutex<Mailbox>>, stream: Option<cpal::Stream>, rng: Noise, cues: Vec<Cue>, scene: Scene, look: f32,
    /// Doors that stood open in the last frame.
    open: HashSet<u32>,
    /// False until the first frame has been seen, so that a loaded house does not creak.
    seen: bool,
    stride: i32, grounded: bool, falling: f32, drawn: bool,
}

impl Audio {
    /// Never fails: without a sound device the game is silent.
    pub fn new() -> Self { let mut a = Self::silent(); a.stream = open(&a.mail); a }

    fn silent() -> Self {
        Self { mail: Arc::new(Mutex::new(Mailbox { cues: [None; QUEUE], len: 0, scene: Scene::default() })), stream: None, rng: Noise(0x5EED_1234), cues: Vec::new(), scene: Scene::default(), look: 0.0, open: HashSet::new(), seen: false, stride: 0, grounded: true, falling: 0.0, drawn: false }
    }

    /// Called once per frame after the simulation step, while `sim.events` still holds this frame's events.
    pub fn react(&mut self, sim: &Sim, dt: f32) {
        if self.stream.is_none() { return; }
        self.listen(sim, dt);
        if let Ok(mut m) = self.mail.lock() {
            m.scene = self.scene;
            for c in self.cues.drain(..) { if m.len < QUEUE { let i = m.len; m.cues[i] = Some(c); m.len += 1; } }
        }
        self.cues.clear();
    }

    /// Everything heard this frame goes into `cues` and `scene`.
    fn listen(&mut self, sim: &Sim, dt: f32) {
        self.events(sim);
        self.feet(sim);
        self.doors(sim);
        let drawn = sim.player.draw > 0.02;
        if drawn && !self.drawn { self.own(Sfx::Draw, 0.5); }
        self.drawn = drawn;
        // The surroundings change slowly; looking around five times a second is plenty.
        self.look -= dt;
        if self.look <= 0.0 { self.look = 0.2; self.scene = surroundings(sim); }
        self.seen = true;
    }

    /// A sound the player makes.
    fn own(&mut self, sfx: Sfx, gain: f32) { let pitch = self.rng.range(0.93, 1.07); self.cues.push(Cue { sfx, gain: gain * self.rng.range(0.88, 1.0), pan: 0.0, far: 0.0, pitch }); }
    /// A sound at a place; at `reach` metres it has half its strength.
    fn placed(&mut self, sim: &Sim, sfx: Sfx, at: Vec3, gain: f32, reach: f32) {
        let (pan, d) = bearing(sim, at);
        let gain = gain / (1.0 + (d / reach).powi(2));
        if gain > 0.004 { let pitch = self.rng.range(0.93, 1.07); self.cues.push(Cue { sfx, gain, pan, far: (d / 60.0).min(1.0), pitch }); }
    }

    fn events(&mut self, sim: &Sim) {
        let has = |f: fn(&Event) -> bool| sim.events.iter().any(f);
        let gathered = has(|e| matches!(e, Event::Gathered { .. }));
        let (died, killed) = (has(|e| matches!(e, Event::Died)), has(|e| matches!(e, Event::Killed { .. })));
        let mut picked = false;
        for e in &sim.events {
            match e {
                Event::Chop { at } => {
                    let pick = sim.held().and_then(|i| sim.content.items.get(i)).and_then(|d| d.tool.as_ref()).is_some_and(|t| t.kind == "pick");
                    self.placed(sim, if pick { Sfx::Mine } else { Sfx::Chop }, *at, 0.75, 12.0);
                }
                Event::WrongTool { .. } => { self.own(Sfx::Knock, 0.3); self.own(Sfx::Refuse, 0.35); }
                Event::TreeLanded { from, to } => self.placed(sim, Sfx::Crash, (*from + *to) * 0.5, 1.0, 22.0),
                Event::Hurt(n) => if !died { self.own(Sfx::Hurt, (0.5 + n / 60.0).min(1.0)); },
                Event::Died => self.own(Sfx::Died, 0.9),
                Event::Picked { .. } => if !picked { picked = true; self.own(Sfx::Pick, if gathered { 0.35 } else { 0.6 }); },
                Event::Gathered { at } => self.placed(sim, Sfx::Rustle, *at, 0.8, 10.0),
                Event::Crafted { .. } => self.own(Sfx::Craft, 0.7),
                Event::Ate => self.own(Sfx::Eat, 0.7),
                Event::Full | Event::NoRoom | Event::NeedsRoof | Event::Refused(_) => self.own(Sfx::Refuse, 0.5),
                Event::Built { at } => self.placed(sim, Sfx::Knock, *at, 0.8, 12.0),
                Event::Dismantled { at } => self.placed(sim, Sfx::Dismantle, *at, 0.7, 12.0),
                Event::Collapsed { at, n } => self.placed(sim, Sfx::Collapse, *at, (0.6 + *n as f32 * 0.05).min(1.0), 18.0),
                Event::OpenChest => self.own(Sfx::Lid, 0.6),
                Event::SpawnSet => self.own(Sfx::Home, 0.6),
                Event::Slept => self.own(Sfx::Sleep, 0.7),
                Event::Swung => self.own(Sfx::Swing, 0.55),
                Event::Shot => self.own(Sfx::Shot, 0.7),
                Event::HitCreature { at, .. } => if !killed { self.placed(sim, Sfx::Hit, *at, 0.75, 14.0); },
                Event::Killed { kind, at } => {
                    self.placed(sim, Sfx::Kill, *at, 0.85, 16.0);
                    if sim.content.creatures.get(kind).is_some_and(|d| d.temper == Temper::Boss) { self.own(Sfx::Victory, 0.9); }
                }
                Event::Blocked { perfect } => self.own(if *perfect { Sfx::Perfect } else { Sfx::Block }, 0.8),
                Event::Bell { at } => self.placed(sim, Sfx::Bell, *at, 1.0, 45.0),
                Event::Dug { at, .. } => self.placed(sim, Sfx::Dig, *at, 0.7, 12.0),
                Event::Blast { at, .. } => self.placed(sim, Sfx::Boom, *at, 1.0, 40.0),
                Event::Split { at } => self.placed(sim, Sfx::Dismantle, *at, 0.9, 14.0),
                Event::Smashed { at } => self.placed(sim, Sfx::Mine, *at, 0.7, 14.0),
                Event::Spat { at } => self.placed(sim, Sfx::Spit, *at, 0.8, 16.0),
                Event::OpenTalk => self.own(Sfx::Pick, 0.5),
                Event::Traded { .. } => self.own(Sfx::Coin, 0.8),
                Event::Marked => self.own(Sfx::Home, 0.6),
                Event::Cold => self.own(Sfx::Refuse, 0.4),
                Event::Stomp { at } => self.placed(sim, Sfx::Stomp, *at, 1.0, 20.0),
                _ => {}
            }
        }
    }

    fn feet(&mut self, sim: &Sim) {
        let p = &sim.player;
        // A foot comes down twice in every turn of the gait, a little after the legs pass their widest.
        let stride = ((p.gait - 0.9) / PI).floor() as i32;
        let stepped = stride != self.stride && self.seen;
        self.stride = stride;
        if p.swimming { if stepped && stride % 2 == 0 { self.own(Sfx::Swim, 0.6); } }
        else if p.grounded && !self.grounded && self.falling > 3.0 { self.own(Sfx::Land(underfoot(sim)), (self.falling / 14.0).clamp(0.3, 0.9)); }
        else if stepped && p.grounded && p.dodge <= 0.0 && p.pace > 0.12 { self.own(Sfx::Step(underfoot(sim)), 0.3 + 0.28 * p.pace.min(1.5)); }
        self.grounded = p.grounded || p.swimming;
        self.falling = if p.grounded { 0.0 } else { -p.vel.y };
    }

    fn doors(&mut self, sim: &Sim) {
        for p in &sim.building.list {
            let changed = if p.open { self.open.insert(p.id) } else { self.open.remove(&p.id) };
            if changed && self.seen { self.placed(sim, Sfx::Creak { open: p.open }, p.pos, 0.6, 9.0); }
        }
    }
}

/// Where a place lies between the ears, and how far it is.
fn bearing(sim: &Sim, at: Vec3) -> (f32, f32) {
    let (to, f) = (at - sim.player.pos, forward(sim.player.yaw));
    (to.xz().dot(Vec2::new(-f.y, f.x)) / to.length().max(2.0) * 0.85, to.length())
}

fn underfoot(sim: &Sim) -> Ground {
    let pos = sim.player.pos;
    // The highest piece that lies below the feet, if any.
    let piece = sim.building.near(pos, 3.5).filter(|p| { let [x0, z0, x1, z1] = p.footprint(); p.pos.y < pos.y + 0.15 && p.pos.y > pos.y - 2.6 && pos.x > x0 && pos.x < x1 && pos.z > z0 && pos.z < z1 }).max_by(|a, b| a.pos.y.total_cmp(&b.pos.y));
    let above = pos.y - sim.ground(pos);
    if let Some(p) = piece && (above > 0.1 || p.kind == "floor") {
        return if sim.content.pieces.get(&p.kind).is_some_and(|d| d.cost.contains_key("stone")) { Ground::Stone } else { Ground::Wood };
    }
    if pos.y < -0.05 { return Ground::Water; }
    if above > 0.25 { return Ground::Stone; }
    let (x, z) = (f64::from(pos.x), f64::from(pos.z));
    match sim.terrain.biome(x, z, f64::from(pos.y)) { Biome::Shore | Biome::Rime | Biome::Ash => Ground::Sand, Biome::Highland => Ground::Stone, _ => Ground::Grass }
}

fn surroundings(sim: &Sim) -> Scene {
    let pos = sim.player.pos;
    let sun = sun_dir(sim.day()).y;
    let day = ((sun + 0.05) / 0.25).clamp(0.0, 1.0);
    let night = ((0.08 - sun) / 0.25).clamp(0.0, 1.0);

    // Listen for the sea in rings around the player.
    let (mut surf, mut dir) = (if sim.ground(pos) < 1.0 { 1.0f32 } else { 0.0 }, Vec2::ZERO);
    let f = forward(sim.player.yaw);
    for (r, level) in [(8.0, 0.9f32), (20.0, 0.62), (38.0, 0.36), (60.0, 0.16)] {
        for i in 0..8 {
            let way = Vec2::from_angle(i as f32 * TAU / 8.0);
            if sim.ground(pos + Vec3::new(way.x, 0.0, way.y) * r) < 1.0 { surf = surf.max(level); dir += way * level; }
        }
    }
    surf *= 1.0 / (1.0 + (pos.y.max(0.0) / 25.0).powi(2));
    let side = dir.normalize_or_zero().dot(Vec2::new(-f.y, f.x)) * 0.7;

    let (mut fire, mut fire_pan) = (0.0f32, 0.0);
    for p in sim.building.near(pos, 16.0) {
        if !sim.content.pieces.get(&p.kind).is_some_and(|d| d.fire) { continue; }
        let (pan, d) = bearing(sim, p.pos);
        let level = 1.0 / (1.0 + (d / 3.5).powi(2)) * (1.0 - d / 16.0).max(0.0);
        fire += level; fire_pan += pan * level;
    }
    let boss = |kind: &str| sim.content.creatures.get(kind).is_some_and(|d| d.temper == Temper::Boss);
    let danger = sim.creatures.iter().any(|c| c.hp > 0.0 && (boss(&c.kind) || (c.mood == Mood::Chase && c.pos.distance(pos) < 32.0)));
    let forest = match sim.terrain.biome(f64::from(pos.x), f64::from(pos.z), f64::from(pos.y)) { Biome::Amberwood => 1.0, Biome::Meadow => 0.75, Biome::Shore => 0.35, Biome::Highland | Biome::Fen => 0.2, Biome::Rime | Biome::Ash => 0.0 };
    let weather = 0.5 + 0.3 * (sim.time * 0.021).sin() + 0.2 * (sim.time * 0.0083 + 1.0).sin();
    Scene {
        wind: (0.22 + 0.3 * weather + (pos.y.max(0.0) / 55.0).min(0.6) + 0.08 * night).min(1.0), surf, surf_pan: side,
        birds: day * forest * if danger { 0.2 } else { 1.0 }, crickets: night * (0.3 + 0.7 * forest) * if danger { 0.4 } else { 1.0 },
        fire: fire.min(1.0), fire_pan: fire_pan / fire.max(0.01), cover: f32::from(u8::from(sim.building.covered(&sim.content, pos))), night, tense: f32::from(u8::from(danger)),
    }
}

// ---------------------------------------------------------------- listening without ears

#[cfg(test)]
mod tests {
    use super::*;
    use openheim_core::content::Content;

    const EVERY: [Sfx; 43] = [
        Sfx::Chop, Sfx::Mine, Sfx::Crash, Sfx::Step(Ground::Grass), Sfx::Step(Ground::Sand), Sfx::Step(Ground::Stone), Sfx::Step(Ground::Wood), Sfx::Step(Ground::Water),
        Sfx::Land(Ground::Grass), Sfx::Land(Ground::Sand), Sfx::Land(Ground::Stone), Sfx::Land(Ground::Wood), Sfx::Land(Ground::Water), Sfx::Swim, Sfx::Rustle, Sfx::Pick, Sfx::Craft, Sfx::Eat, Sfx::Knock, Sfx::Dismantle, Sfx::Collapse,
        Sfx::Refuse, Sfx::Creak { open: true }, Sfx::Creak { open: false }, Sfx::Lid, Sfx::Hurt, Sfx::Died, Sfx::Swing, Sfx::Draw, Sfx::Shot, Sfx::Hit, Sfx::Kill, Sfx::Block, Sfx::Perfect, Sfx::Bell, Sfx::Stomp, Sfx::Sleep, Sfx::Home, Sfx::Victory, Sfx::Dig, Sfx::Boom, Sfx::Spit, Sfx::Coin,
    ];

    fn cue(sfx: Sfx) -> Cue { Cue { sfx, gain: 1.0, pan: 0.0, far: 0.0, pitch: 1.0 } }
    fn render(s: &mut Synth, seconds: f32) -> Vec<(f32, f32)> { (0..(s.sr * seconds) as usize).map(|_| s.frame()).collect() }
    /// Check a recording and return (peak, rms).
    fn check(name: &str, x: &[(f32, f32)]) -> (f32, f32) {
        assert!(x.iter().all(|(l, r)| l.is_finite() && r.is_finite()), "{name}: not finite");
        let n = x.len() as f32;
        let peak = x.iter().fold(0.0f32, |m, (l, r)| m.max(l.abs()).max(r.abs()));
        let rms = (x.iter().map(|(l, r)| l * l + r * r).sum::<f32>() / n / 2.0).sqrt();
        let (dl, dr) = x.iter().fold((0.0f64, 0.0f64), |(a, b), (l, r)| (a + f64::from(*l), b + f64::from(*r)));
        println!("{name:<28} peak {peak:.3}  rms {rms:.4}");
        assert!(peak < 1.0, "{name}: clips at {peak}");
        assert!(peak > 0.02, "{name}: silent, {peak}");
        assert!(dl.abs().max(dr.abs()) / f64::from(n) < 0.004, "{name}: offset");
        (peak, rms)
    }

    #[test]
    fn effects_are_clean() {
        for sr in [22050.0, 48000.0, 96000.0] { for sfx in EVERY {
            let mut s = Synth::new(sr, 9);
            s.music.next = 1e9;
            s.play(cue(sfx));
            let name = format!("{sfx:?} {sr}");
            let x = render(&mut s, 7.5);
            check(&name, &x[..(sr * 1.5) as usize]);
            assert!(x[x.len() - 200..].iter().all(|(l, _)| l.abs() < 0.03), "{name}: does not end");
        } }
    }

    #[test]
    fn a_crowd_of_sounds_stays_below_the_limit() {
        let mut s = Synth::new(48000.0, 3);
        for _ in 0..3 { for sfx in EVERY { s.play(cue(sfx)); } }
        check("everything at once", &render(&mut s, 3.0));
    }

    #[test]
    fn music_and_ambience_are_clean_and_quiet() {
        let day = Scene { wind: 0.5, birds: 1.0, surf: 0.6, ..Scene::default() };
        let night = Scene { wind: 0.4, crickets: 1.0, night: 1.0, fire: 0.8, ..Scene::default() };
        let mut open = 0.0;
        for (name, scene) in [("music alone", Scene::default()), ("day", day), ("night", night), ("indoors", Scene { cover: 1.0, ..day }), ("fight", Scene { tense: 1.0, ..night })] {
            let mut s = Synth::new(48000.0, 5);
            s.want = scene;
            let (peak, rms) = check(name, &render(&mut s, 20.0));
            assert!(peak < 0.72 && rms < 0.12, "{name}: too loud, {peak} {rms}");
            if name == "day" { open = rms; }
            if name == "indoors" { assert!(rms < open, "a roof should make it quieter"); }
        }
    }

    #[test]
    fn plucked_strings_are_in_tune() {
        let mut s = Synth::new(48000.0, 5);
        s.music.next = 1e9;
        s.pluck(220.0, 0.5, 0.0, 0.0, 0.3, 4.0);
        let x: Vec<f32> = render(&mut s, 1.0)[12000..].iter().map(|v| v.0).collect();
        let power = |hz: f32| { let (a, b) = x.iter().enumerate().fold((0.0f32, 0.0f32), |(a, b), (i, v)| { let (s, c) = (i as f32 / 48000.0 * hz * TAU).sin_cos(); (a + v * s, b + v * c) }); a.hypot(b) };
        let best = (200..=240).max_by(|&a, &b| power(a as f32).total_cmp(&power(b as f32)));
        assert!((219..=221).contains(&best.unwrap()), "{best:?}");
    }

    #[test]
    fn the_game_is_heard_from_the_right_side() {
        let content = Content::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../content")).unwrap();
        let mut sim = Sim::new(7, Arc::new(content));
        let mut a = Audio::silent();
        a.listen(&sim, 0.016);
        a.cues.clear();
        // Looking along +z, +x is to the left.
        sim.player.yaw = 0.0;
        let pos = sim.player.pos;
        sim.events = vec![Event::Bell { at: pos + Vec3::X * 10.0 }, Event::Bell { at: pos - Vec3::X * 60.0 }];
        a.listen(&sim, 0.016);
        assert_eq!(a.cues.len(), 2);
        assert!(a.cues[0].pan < -0.5 && a.cues[1].pan > 0.5 && a.cues[1].gain < a.cues[0].gain);
        a.cues.clear(); sim.events.clear();
        (sim.player.grounded, sim.player.pace) = (true, 1.0);
        for _ in 0..100 { sim.player.gait += 0.1; a.listen(&sim, 0.016); }
        assert_eq!(a.cues.iter().filter(|c| matches!(c.sfx, Sfx::Step(_))).count(), 3);
    }

    /// Needs a sound device, so it only runs on request; it makes no audible sound.
    #[test]
    #[ignore]
    fn the_device_takes_what_is_sent() {
        let a = Audio::new();
        assert!(a.stream.is_some(), "no sound device");
        { let mut m = a.mail.lock().unwrap(); m.cues[0] = Some(Cue { gain: 0.0, ..cue(Sfx::Pick) }); m.len = 1; }
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert_eq!(a.mail.lock().unwrap().len, 0);
    }

    #[test]
    fn every_sample_format_is_filled() {
        let mut s = Synth::new(44100.0, 5);
        s.play(cue(Sfx::Chop));
        let (mut a, mut b, mut c) = ([0i16; 600], [0u16; 600], [0.0f32; 601]);
        fill(&mut s, &mut a, 1); fill(&mut s, &mut b, 6); fill(&mut s, &mut c, 2);
        assert!(a.iter().any(|x| x.unsigned_abs() > 500));
        assert!(b[2..6].iter().all(|x| *x == 32768) && b.iter().any(|x| x.abs_diff(32768) > 300));
        assert!(c.iter().any(|x| x.abs() > 0.01));
    }
}
