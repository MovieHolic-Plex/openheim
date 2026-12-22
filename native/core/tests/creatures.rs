use glam::Vec3;
use openheim_core::{content::Content, creatures::Mood, sim::*};
use std::{path::Path, sync::Arc};

const DT: f32 = 1.0 / 60.0;
const IDLE: Input = Input { walk: glam::Vec2::ZERO, cam_yaw: 0.0, sprint: false, jump: false, dodge: false, attack: false, block: false, interact: false, aim: None, place: false, dismantle: false, free: false };
fn run(sim: &mut Sim, input: Input, seconds: f32) { for _ in 0..(seconds / DT) as usize { sim.step(input, DT); } }

/// The flat middle of the Tolling Ring, without wildlife, with these items in the bag. The player looks along +Z.
fn arena(items: &[(&str, u32)]) -> Sim {
    let content = Arc::new(Content::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../content")).unwrap());
    let mut s = Sim::new(20261, content.clone());
    s.spawning = false;
    s.player.pos = Vec3::from(s.terrain.ring.map(|v| v as f32));
    s.player.pos.y = s.ground(s.player.pos);
    for (item, n) in items { s.bag.add(&content, item, *n); }
    s
}
/// A creature this far in front of the player, facing them.
fn face(s: &mut Sim, kind: &str, away: f32) -> usize {
    let i = s.spawn_creature(kind, s.player.pos + Vec3::Z * away);
    let c = &mut s.creatures[i];
    (c.yaw, c.heading) = (std::f32::consts::PI, std::f32::consts::PI);
    i
}
fn hurts(s: &Sim) -> Vec<f32> { s.events.iter().filter_map(|e| if let Event::Hurt(n) = e { Some(*n) } else { None }).collect() }
/// Steps until the first creature is this far into its wind-up.
fn until_wind(s: &mut Sim, input: Input, wind: f32) { for _ in 0..600 { if s.creatures[0].wind > wind { return; } s.step(input, DT); } panic!("it never attacked"); }

#[test]
fn attacks_hurt_and_a_guard_holds_them_back() {
    let guard = Input { block: true, ..IDLE };
    let mut s = arena(&[]);
    face(&mut s, "bramble", 4.0);
    run(&mut s, IDLE, 3.0);
    assert_eq!(hurts(&s)[0], 13.0);

    let mut s = arena(&[]);
    face(&mut s, "bramble", 4.0);
    run(&mut s, guard, 3.0);
    assert!(s.events.contains(&Event::Blocked { perfect: false }));
    assert_eq!(hurts(&s)[0], 6.0, "bare hands hold back 7");

    let mut s = arena(&[("buckler", 1)]);
    face(&mut s, "bramble", 4.0);
    run(&mut s, guard, 3.0);
    assert!(s.events.contains(&Event::Blocked { perfect: false }) && hurts(&s).is_empty() && s.player.stamina < 70.0);

    // A shield does not cover the back.
    let mut s = arena(&[("buckler", 1)]);
    s.player.yaw = std::f32::consts::PI;
    face(&mut s, "bramble", 4.0);
    run(&mut s, Input { cam_yaw: std::f32::consts::PI, ..guard }, 3.0);
    assert_eq!(hurts(&s)[0], 13.0);
}

#[test]
fn a_perfect_block_staggers_and_a_dodge_avoids() {
    let mut s = arena(&[]);
    face(&mut s, "shardling", 1.8);
    until_wind(&mut s, IDLE, 0.9);
    run(&mut s, Input { block: true, ..IDLE }, 0.25);
    assert!(s.events.contains(&Event::Blocked { perfect: true }) && hurts(&s).is_empty());
    assert!(s.creatures[0].stun > 1.0 && s.creatures[0].attack.is_none());

    let mut s = arena(&[]);
    face(&mut s, "shardling", 1.8);
    until_wind(&mut s, IDLE, 0.9);
    s.step(Input { dodge: true, ..IDLE }, DT);
    run(&mut s, IDLE, 0.4);
    assert!(hurts(&s).is_empty());
}

#[test]
fn a_kill_drops_loot_and_the_body_disappears() {
    let mut s = arena(&[("club", 1)]);
    face(&mut s, "wooldrop", 1.5);
    s.creatures[0].stun = 10.0;
    run(&mut s, Input { attack: true, walk: glam::Vec2::Y, ..IDLE }, 2.5); // a hit shoves it back, so follow
    assert!(s.events.contains(&Event::Swung) && s.events.iter().any(|e| matches!(e, Event::HitCreature { .. })));
    assert!(s.events.iter().any(|e| matches!(e, Event::Killed { kind, .. } if kind == "wooldrop")));
    run(&mut s, IDLE, 1.0);
    assert!(s.creatures.is_empty());
    assert!(["meat", "tuft"].iter().all(|i| s.bag.count(i) + s.drops.iter().filter(|d| d.item == *i).map(|d| d.n).sum::<u32>() > 0));
}

#[test]
fn timid_creatures_run_away() {
    let mut s = arena(&[]);
    face(&mut s, "wooldrop", 5.0);
    run(&mut s, IDLE, 2.0);
    assert!(s.creatures[0].mood == Mood::Flee && s.creatures[0].pace > 0.8 && s.creatures[0].gait > 1.0);
    assert!(s.creatures[0].pos.distance(s.player.pos) > 8.0);
}

#[test]
fn a_drawn_bow_shoots_what_is_under_the_crosshair() {
    let mut s = arena(&[("bow", 1), ("arrow", 5)]);
    face(&mut s, "shardling", 10.0);
    s.creatures[0].stun = 10.0;
    let eye = s.player.pos + Vec3::new(0.6, 2.0, -4.0);
    let aim = Some((eye, (s.creatures[0].pos + Vec3::Y * 0.6 - eye).normalize()));
    run(&mut s, Input { attack: true, aim, ..IDLE }, 1.0);
    assert!(s.player.draw > 0.9 && s.arrows.is_empty());
    run(&mut s, Input { aim, ..IDLE }, 0.6);
    assert!(s.events.contains(&Event::Shot) && s.bag.count("arrow") == 4 && s.player.draw == 0.0);
    assert!(s.creatures[0].hp < 58.0 && s.arrows.is_empty(), "{:?}", s.arrows);
}

#[test]
fn the_chime_wakes_the_toller_only_at_the_ring() {
    let mut s = arena(&[("chime", 2)]);
    let ring = s.player.pos;
    s.player.pos = ring + Vec3::X * 20.0;
    s.use_slot(0);
    assert!(s.creatures.is_empty() && s.bag.count("chime") == 2);
    s.player.pos = ring;
    s.use_slot(0); s.use_slot(0);
    assert_eq!((s.creatures.len(), s.bag.count("chime")), (1, 1), "one at a time");
    assert!(s.creatures[0].kind == "toller" && s.events.contains(&Event::Bell { at: Vec3::from(s.terrain.ring.map(|v| v as f32)) }));
    for _ in 0..3600 { s.step(IDLE, DT); if s.events.contains(&Event::Died) { break; } }
    assert!(s.events.iter().any(|e| matches!(e, Event::Stomp { .. })) && s.events.contains(&Event::Died));
    assert!(s.creatures.is_empty() && s.rings.is_empty(), "dying ends the fight");
}

#[test]
fn the_glider_slows_a_fall() {
    let fall = |items: &[(&str, u32)]| { let mut s = arena(items); s.player.pos.y += 20.0; s.player.grounded = false; s.glide_held = true; run(&mut s, IDLE, 1.0); s.player.vel.y };
    assert!(fall(&[]) < -15.0 && fall(&[("glider", 1)]) > -2.0);
}

#[test]
fn wildlife_appears_but_never_crowds() {
    let mut s = arena(&[]);
    s.spawning = true;
    s.player.pos = Vec3::new(0.0, s.ground(Vec3::ZERO), 0.0);
    for _ in 0..2400 { s.step(IDLE, 0.05); s.player.hp = 45.0; }
    assert!(!s.creatures.is_empty() && s.creatures.len() <= 15, "{}", s.creatures.len());
    assert!(s.creatures.iter().all(|c| c.pos.is_finite() && c.pos.y > -1.0));
}

/// Plays a whole fight through player input alone. Returns seconds taken and health left.
fn duel(kind: &str, weapon: &str, meals: &[&str]) -> (f32, f32) {
    let mut s = arena(&[(weapon, 1), ("buckler", 1)]);
    for m in meals { let c = s.content.clone(); s.bag.add(&c, m, 1); let i = s.bag.slots.iter().position(|x| x.as_ref().is_some_and(|x| x.item == *m)).unwrap(); s.use_slot(i); }
    let i = s.bag.slots.iter().position(|x| x.as_ref().is_some_and(|x| x.item == weapon)).unwrap();
    s.use_slot(i);
    s.player.hp = s.max_hp();
    face(&mut s, kind, 9.0);
    for tick in 0..60 * 240 {
        if s.events.iter().any(|e| matches!(e, Event::Died)) { return (tick as f32 * DT, 0.0); }
        if s.events.iter().any(|e| matches!(e, Event::Killed { kind: k, .. } if k == kind)) { return (tick as f32 * DT, s.player.hp); }
        let me = s.player.pos;
        let Some(c) = s.creatures.iter().filter(|c| c.alive()).min_by(|a, b| a.pos.distance(me).total_cmp(&b.pos.distance(me))).cloned() else { s.step(IDLE, DT); continue };
        let (def, to) = (&s.content.creatures[&c.kind], c.pos - me);
        let (away, reach) = ((to.x * to.x + to.z * to.z).sqrt() - def.radius, 1.6);
        let wave = s.rings.iter().any(|r| { let gap = r.pos.distance(me) - r.r; (0.0..2.2).contains(&gap) });
        let danger = c.wind > 0.55 || c.strike > 0.0;
        let tired = s.player.stamina < 18.0;
        // Against the boss: circle, roll through the blow. Against the rest: hold the guard.
        let boss = c.kind == "toller";
        let side = if danger { if boss { 1.0 } else { 0.0 } } else if tired && boss { 0.6 } else { 0.0 };
        let ahead = if danger || (tired && !boss) { if boss { 0.0 } else { -0.4 } } else if away > reach { 1.0 } else { 0.0 };
        let input = Input { cam_yaw: to.x.atan2(to.z), walk: glam::Vec2::new(side, ahead), jump: wave, block: danger && !boss, attack: !danger && !tired && away < reach + 0.4, dodge: boss && c.wind > 0.86 && away < 5.0, ..IDLE };
        s.step(input, DT);
    }
    (240.0, s.player.hp)
}

#[test]
fn careful_play_beats_every_enemy_with_the_gear_of_its_stage() {
    for (kind, weapon, meals) in [("bramble", "club", &["berry", "mooncap"][..]), ("shardling", "spear", &["berry", "mooncap", "roast"]), ("toller", "skyblade", &["berry", "roast", "stew"])] {
        let (time, hp) = duel(kind, weapon, meals);
        assert!(hp > 0.0 && time < 200.0, "{kind} with {weapon}: {time:.0} s, {hp:.0} hp");
    }
}
