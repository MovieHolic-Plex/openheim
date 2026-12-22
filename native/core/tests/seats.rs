//! Several players sharing one world.
use glam::{Vec2, Vec3};
use openheim_core::{content::Content, creatures::{Mood, Ring}, save, sim::*};
use std::{path::Path, sync::Arc};

const DT: f32 = 1.0 / 60.0;
fn content() -> Arc<Content> { Arc::new(Content::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../content")).unwrap()) }
fn run(s: &mut Sim, inputs: &[(u32, Input)], seconds: f32) { for _ in 0..(seconds / DT) as usize { s.step_all(inputs, DT); } }

/// Two players four metres apart on the flat Tolling Ring. Returns the world and the guest's id.
fn pair() -> (Sim, u32) {
    let mut s = Sim::new(20261, content());
    s.spawning = false;
    let ann = s.join("ann-key", "Ann");
    let ring = Vec3::from(s.terrain.ring.map(|v| v as f32));
    for (seat, x) in [(0, -2.0), (1, 2.0)] { s.seated(seat, |s| { let at = ring + Vec3::X * x; s.player.pos = Vec3::new(at.x, s.ground(at), at.z); }); }
    (s, ann)
}

#[test]
fn everyone_moves_by_their_own_input() {
    let (mut s, ann) = pair();
    let (host, guest) = (s.player.pos, s.others[0].player.pos);
    run(&mut s, &[(0, Input { walk: Vec2::Y, ..Input::default() }), (ann, Input { walk: -Vec2::Y, sprint: true, ..Input::default() })], 1.0);
    assert!(s.player.pos.z > host.z + 3.0 && s.others[0].player.pos.z < guest.z - 4.0);
    assert!(s.player.stamina > s.others[0].player.stamina);
    assert_eq!((s.id, s.others[0].id, s.others[0].name.as_str()), (0, ann, "Ann"));
}

#[test]
fn bags_and_personal_events_stay_apart() {
    let (mut s, ann) = pair();
    let c = s.content.clone();
    let at = s.others[0].player.pos + Vec3::Y;
    s.seated(1, |s| { s.bag.add(&c, "wood", 5); s.throw(0); });
    assert_eq!(s.drops.len(), 1);
    run(&mut s, &[], 1.0); // it flies off and settles
    s.drops[0].pos = at;
    run(&mut s, &[], 2.5);
    assert_eq!((s.bag.count("wood"), s.others[0].bag.count("wood")), (0, 5));
    assert!(s.others[0].events.iter().any(|e| matches!(e, Event::Picked { item, n: 5 } if item == "wood")));
    assert!(s.events.iter().all(|e| !e.personal()), "{:?}", s.events);
    // A door opened by one is open for all.
    let floor = s.others[0].player.pos;
    let door = s.building.place(&c, &|p| p.y, "door", floor + Vec3::Z, 0.0).unwrap();
    s.step_all(&[(ann, Input { interact: true, ..Input::default() })], DT);
    assert!(s.building.get(door).unwrap().open);
}

#[test]
fn creatures_hunt_the_nearest_and_the_wave_hits_everyone_once() {
    let (mut s, ann) = pair();
    let near = s.others[0].player.pos + Vec3::X * 5.0;
    let i = s.spawn_creature("bramble", near);
    s.creatures[i].mood = Mood::Chase;
    let mut hurt = false;
    for _ in 0..600 { s.step_all(&[], DT); hurt |= s.others[0].events.iter().any(|e| matches!(e, Event::Hurt(_))); if hurt { break; } }
    assert!(hurt && s.creatures[i].target == ann);
    assert!(!s.events.iter().any(|e| matches!(e, Event::Hurt(_))), "the host was not touched");
    s.creatures.clear();
    let heal = |s: &mut Sim| for seat in 0..2 { s.seated(seat, |s| { s.player.hp = 45.0; s.player.invuln = 0.0; s.events.retain(|e| !e.personal()); }); };
    heal(&mut s);
    s.others[0].events.clear();
    s.rings.push(Ring { pos: s.player.pos - Vec3::X * 4.0, r: 1.0, damage: 10.0, hit: vec![] });
    run(&mut s, &[], 2.0);
    let count = |e: &[Event]| e.iter().filter(|e| matches!(e, Event::Hurt(_))).count();
    assert_eq!((count(&s.events), count(&s.others[0].events)), (1, 1));
}

#[test]
fn the_night_passes_only_when_all_sleep() {
    let (mut s, ann) = pair();
    let c = s.content.clone();
    for seat in 0..2 {
        let at = s.player_at(seat).pos;
        s.building.place(&c, &|p| p.y, "bed", at + Vec3::Z, 0.0).unwrap();
        s.building.place(&c, &|p| p.y, "roof", at + Vec3::new(0.0, 2.5, 1.0), 0.0).unwrap();
    }
    s.time = 0.6 * 1080.0;
    let bed = Input { interact: true, ..Input::default() };
    s.step_all(&[(0, bed)], DT);
    assert!(s.asleep && s.is_night() && s.events.contains(&Event::LieDown), "{:?}", s.events);
    s.step_all(&[(0, Input { walk: Vec2::Y, ..Input::default() }), (ann, bed)], DT);
    assert!(!s.asleep && s.others[0].asleep && s.is_night());
    // Leaving the game does not keep the others awake.
    s.step_all(&[(0, Input { walk: Vec2::Y, ..Input::default() })], DT);
    s.asleep = true;
    s.others[0].asleep = false;
    s.leave(ann);
    assert!(!s.is_night() && s.events.contains(&Event::Slept));
}

#[test]
fn a_fallen_guest_wakes_while_the_boss_fights_on() {
    let (mut s, ann) = pair();
    let at = s.player.pos + Vec3::Z * 12.0;
    s.spawn_creature("toller", at);
    s.others[0].player.hp = -1.0;
    s.step_all(&[], DT);
    assert!(s.others[0].events.contains(&Event::Died) && s.others[0].player.hp > 0.0);
    assert_eq!((s.creatures.len(), s.others[0].id), (1, ann));
    s.player.hp = -1.0;
    s.leave(ann);
    s.step_all(&[], DT);
    assert!(s.creatures.is_empty(), "nobody is left to fight it");
}

#[test]
fn guests_find_their_things_after_leaving_and_after_a_restart() {
    let (mut s, ann) = pair();
    let c = s.content.clone();
    s.others[0].bag.add(&c, "resin", 7);
    let pos = s.others[0].player.pos;
    s.leave(ann);
    assert!(s.others.is_empty());
    let again = s.join("ann-key", "Ann");
    assert!(again != ann && s.others[0].bag.count("resin") == 7);
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("seats/world.json");
    save::store(&s, &path).unwrap();
    let mut l = save::load(&path, content()).unwrap().unwrap();
    assert!(l.others.is_empty() && l.absent.len() == 1);
    l.join("ann-key", "Annie");
    assert_eq!((l.others[0].bag.count("resin"), l.others[0].player.pos, l.others[0].name.as_str()), (7, pos, "Annie"));
    l.join("bob-key", "Bob");
    assert_eq!(l.others[1].bag.count("resin"), 0);
}

#[test]
fn a_dedicated_server_has_no_player_of_its_own() {
    let mut s = Sim::new(20261, content());
    s.vacant = true;
    let home = s.player.pos;
    s.spawn_creature("shardling", home + Vec3::Z * 3.0);
    run(&mut s, &[(0, Input { walk: Vec2::Y, ..Input::default() })], 1.0);
    assert_eq!((s.player.pos, s.player.hp), (home, 45.0));
    let id = s.join("k", "Guest");
    run(&mut s, &[(id, Input::default())], 5.0);
    assert!(s.others[0].events.iter().any(|e| matches!(e, Event::Hurt(_))) && s.player.hp == 45.0);
}

#[test]
fn a_house_belongs_to_whoever_built_it() {
    let (mut s, ann) = pair();
    s.vacant = true;
    s.join("bob-key", "Bob");
    let c = s.content.clone();
    let at = s.others[0].player.pos;
    for seat in [1, 2] { s.seated(seat, |s| { s.player.pos = at; for (item, n) in [("hammer", 1), ("wood", 200), ("stone", 50), ("resin", 20), ("fibre", 20)] { s.bag.add(&c, item, n); } }); }
    // Look straight down at a spot and act there.
    fn work(s: &mut Sim, seat: usize, kind: &str, x: f32, input: Input) -> Vec<Event> {
        s.others[seat - 1].events.clear();
        s.seated(seat, |s| { s.build.kind = kind.into(); let at = s.player.pos + Vec3::new(x, 3.0, 0.0); s.act(Input { aim: Some((at, Vec3::NEG_Y)), ..input }, DT); });
        s.others[seat - 1].events.clone()
    }
    let (place, dismantle, no) = (Input { place: true, ..Input::default() }, Input { dismantle: true, ..Input::default() }, Event::Refused(Refusal::NotYours));
    work(&mut s, 1, "bench", 2.0, place);
    work(&mut s, 1, "chest", -2.0, place);
    assert_eq!(s.building.list.iter().map(|p| p.owner.as_str()).collect::<Vec<_>>(), ["ann-key"; 2], "{:?}", s.others[0].build);

    let chest = s.building.list[1].pos;
    let open = |s: &mut Sim, seat: usize| { s.others[seat - 1].player.pos = chest + Vec3::Z; s.seated(seat, |s| { s.player.yaw = std::f32::consts::PI; s.act(Input { interact: true, ..Input::default() }, DT); }); let r = s.others[seat - 1].chest.take().is_some(); s.others[seat - 1].player.pos = at; r };
    assert!(work(&mut s, 2, "floor", 2.0, dismantle).contains(&no));
    assert!(work(&mut s, 2, "floor", 0.0, place).contains(&no));
    assert!(!open(&mut s, 2) && open(&mut s, 1));
    // Not with a tree either, unless it is her own.
    let tree = |s: &mut Sim, by: &str| { let n = s.building.list.len(); for _ in 0..8 { s.fell(chest - Vec3::Z * 3.0, 0.0, by); } for _ in 0..600 { s.advance(DT); } s.building.list.len() < n };
    assert!(!tree(&mut s, "bob-key"));

    // Kept over a restart, and Bob may once she trusts him.
    let file = std::env::temp_dir().join(format!("openheim-owner-{}.json", std::process::id()));
    s.trust.insert("ann-key".into(), vec![("bob-key".into(), "Bob".into())]);
    s.leave(ann);
    save::store(&s, &file).unwrap();
    let mut s = save::load(&file, content()).unwrap().unwrap();
    s.vacant = true;
    s.join("bob-key", "Bob");
    s.join("eve-key", "Eve");
    assert_eq!(s.name_of("ann-key"), Some("Ann"));
    assert!(s.may_change("ann-key", "bob-key") && !s.may_change("ann-key", "eve-key"));
    s.others[0].player.pos = at;
    assert!(open(&mut s, 1));
    assert!(tree(&mut s, "ann-key"));
    s.others[0].player.pos = at;
    s.drops.clear();
    assert!(work(&mut s, 1, "floor", 2.0, dismantle).iter().all(|e| *e != no));
    assert!(s.building.list.is_empty(), "{:?}", s.building.list);
    let _ = std::fs::remove_file(&file);
}
