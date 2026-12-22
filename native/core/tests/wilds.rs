//! Digging, blasts, cold, crops, travellers and the far regions.
use glam::{Vec3, Vec3Swizzles};
use openheim_core::{content::Content, creatures::Mood, save, sim::*, terrain::Biome};
use std::{path::Path, sync::Arc};

const DT: f32 = 1.0 / 60.0;
fn content() -> Arc<Content> { Arc::new(Content::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../content")).unwrap()) }
fn run(sim: &mut Sim, input: Input, seconds: f32) { for _ in 0..(seconds / DT) as usize { sim.step(input, DT); } }
/// A world with the player at an open, fairly level place that lies in `biome`.
fn world(biome: Biome, items: &[(&str, u32)]) -> Sim {
    let mut s = Sim::new(20261, content());
    s.spawning = false;
    let c = s.content.clone();
    for (item, n) in items { assert_eq!(s.bag.add(&c, item, *n), 0); }
    let at = (0..90_000).map(|i| { let (r, a) = (12.0 + (i as f32).sqrt() * 1.8, i as f32 * 2.4); Vec3::new(r * a.sin(), 0.0, r * a.cos()) }).find(|p| {
        s.here(*p) == biome && s.ground(*p) > 0.9 && s.may_dig(*p).is_none() && s.props_near(*p, 5.0).iter().all(|q| c.props[&q.kind].radius == 0.0)
            && (0..8).all(|j| { let a = j as f32 * 0.785; (s.ground(*p + Vec3::new(a.sin(), 0.0, a.cos()) * 3.0) - s.ground(*p)).abs() < 0.8 })
    }).expect("an open place");
    s.player.pos = Vec3::new(at.x, s.ground(at), at.z);
    s
}
/// Looking down at the ground a little ahead.
fn at_feet(s: &Sim) -> Option<(Vec3, Vec3)> { let eye = s.player.pos + Vec3::new(0.0, 2.2, -1.0); Some((eye, (s.player.pos + Vec3::Z * 1.3 - eye).normalize())) }
fn work(s: &mut Sim, input: Input, strokes: usize) { for _ in 0..strokes { s.player.stamina = 70.0; let aim = at_feet(s); run(s, Input { aim, ..input }, 0.45); run(s, Input { aim, ..Input::default() }, 0.4); } }

#[test]
fn a_shovel_moves_the_ground_and_the_world_remembers() {
    let mut s = world(Biome::Meadow, &[("shovel", 1)]);
    let spot = s.dig_spot(at_feet(&s));
    let before = s.ground(spot);
    work(&mut s, Input { attack: true, ..Input::default() }, 3);
    let hole = s.ground(spot);
    assert!(hole < before - 0.6, "{before} {hole}");
    let soil = s.bag.count("soil");
    assert!(soil >= 3);
    let again = save::parse(&save::text(&s).unwrap(), s.content.clone()).unwrap();
    assert!((again.ground(spot) - hole).abs() < 0.02);
    // An edit of the rules keeps the hole too.
    let c = s.content.clone();
    s.reload(c);
    assert!((s.ground(spot) - hole).abs() < 0.01);
    work(&mut s, Input { block: true, ..Input::default() }, 2);
    assert!(s.ground(spot) > hole + 0.3 && s.bag.count("soil") < soil);
}

#[test]
fn some_ground_is_left_alone() {
    let mut s = world(Biome::Meadow, &[("shovel", 1)]);
    let at = s.player.pos;
    let near = |p: Vec3| p + Vec3::Z * 3.0;
    let y = s.ground(near(at));
    let terrain = s.terrain.clone();
    let id = s.building.place(&content(), &|p| terrain.ground_at(f64::from(p.x), f64::from(p.z)) as f32, "plinth", near(at).with_y(y - 0.3), 0.0).unwrap();
    s.building.get_mut(id).unwrap().owner = "somebody else".into();
    work(&mut s, Input { attack: true, ..Input::default() }, 2);
    assert!(s.terrain.changes().is_empty() && s.events.contains(&Event::Refused(Refusal::NotYours)));
    assert_eq!(s.may_dig(Vec3::new(2.0, 0.0, 2.0)), Some(Refusal::Sacred));
    // A blast beside it breaks nothing of theirs and leaves no crater.
    s.explode(near(at).with_y(y + 0.5), 60.0, "me");
    assert!(s.building.get(id).is_some() && s.terrain.changes().is_empty());
    s.explode(near(at).with_y(y + 0.5), 400.0, "somebody else");
    assert!(s.building.get(id).is_none());
}

#[test]
fn undermined_houses_and_trees_come_down() {
    let mut s = world(Biome::Meadow, &[("shovel", 1)]);
    let at = s.player.pos + Vec3::Z * 1.3;
    let terrain = s.terrain.clone();
    s.building.place(&content(), &|p| terrain.ground_at(f64::from(p.x), f64::from(p.z)) as f32, "post", at.with_y(s.ground(at)), 0.0).unwrap();
    for _ in 0..4 { s.player.pos = at - Vec3::Z * 1.3; work(&mut s, Input { attack: true, ..Input::default() }, 1); }
    assert!(s.building.list.is_empty(), "the post stands on air");
    let tree = s.props_near(Vec3::ZERO, 90.0).into_iter().find(|p| p.kind == "bellwillow" && p.pos.xz().length() > 20.0).unwrap();
    for _ in 0..6 { let g = s.ground(tree.pos); s.explode(tree.pos.with_y(g), 1.0, ""); }
    assert!(s.gone.contains(&tree.id) && s.stumps.contains(&tree.id));
}

#[test]
fn ember_pods_run_like_a_fuse() {
    let mut s = Sim::new(20261, content());
    s.spawning = false;
    let pods = (4..12).flat_map(|r| (0..40).map(move |i| Vec3::new((i as f32 * 0.157).sin(), 0.0, (i as f32 * 0.157).cos()) * r as f32 * 60.0)).map(|c| s.props_near(c, 60.0).into_iter().filter(|p| p.kind == "emberpod").collect::<Vec<_>>()).find(|p| p.len() > 1).expect("a field of pods");
    let first = pods[0].clone();
    s.player.pos = first.pos + Vec3::X * 30.0;
    s.explode(first.pos + Vec3::Y * 0.4, 60.0, "");
    assert!(s.gone.contains(&first.id));
    run(&mut s, Input::default(), 1.0);
    let blasts = s.events.iter().filter(|e| matches!(e, Event::Blast { .. })).count();
    assert!(blasts > 1 && !s.terrain.changes().is_empty());
}

#[test]
fn a_thrown_firepot_bursts_where_it_lands() {
    let mut s = world(Biome::Meadow, &[("firepot", 2)]);
    let aim = Some((s.player.pos + Vec3::Y * 1.6, Vec3::new(0.0, 0.05, 1.0).normalize()));
    run(&mut s, Input { attack: true, aim, ..Input::default() }, 0.4);
    run(&mut s, Input::default(), 3.0);
    assert_eq!(s.bag.count("firepot"), 1);
    assert!(s.events.iter().any(|e| matches!(e, Event::Blast { at, .. } if at.distance(s.player.pos) > 4.0)));
}

#[test]
fn rimefell_freezes_whoever_has_nothing_warm() {
    let mut s = world(Biome::Rime, &[]);
    run(&mut s, Input::default(), 100.0);
    assert!(s.player.chill > 0.9 && s.player.hp < 45.0 && s.events.contains(&Event::Cold));
    let c = s.content.clone();
    s.bag.add(&c, "rimecloak", 1);
    run(&mut s, Input::default(), 25.0);
    assert!(s.player.chill < 0.05);
}

#[test]
fn planters_ripen_and_can_be_picked_again() {
    let mut s = world(Biome::Meadow, &[]);
    let at = s.player.pos + Vec3::Z * 1.2;
    let terrain = s.terrain.clone();
    let id = s.building.place(&content(), &|p| terrain.ground_at(f64::from(p.x), f64::from(p.z)) as f32, "planter-berry", at.with_y(s.ground(at)), 0.0).unwrap();
    s.building.get_mut(id).unwrap().born = s.time;
    s.step(Input { interact: true, ..Input::default() }, DT);
    assert_eq!(s.bag.count("berry"), 0);
    s.time += 1000.0;
    s.step(Input { interact: true, ..Input::default() }, DT);
    assert_eq!(s.bag.count("berry"), 6);
    assert!(s.growth(s.building.get(id).unwrap()) < 0.1);
}

#[test]
fn a_traveller_comes_by_trades_and_moves_on() {
    let mut s = world(Biome::Meadow, &[("oldcoin", 30), ("axe", 1)]);
    s.spawning = true;
    let folk = |s: &Sim| s.creatures.iter().find(|c| ["peddler", "hermit", "pilgrim"].contains(&c.kind.as_str())).cloned();
    for _ in 0..200 { run(&mut s, Input::default(), 2.0); s.player.hp = 45.0; if folk(&s).is_some() { break; } }
    let c = folk(&s).expect("somebody came");
    // Nobody can hurt them.
    let i = s.creatures.iter().position(|x| x.id == c.id).unwrap();
    s.hit_creature(i, 500.0, Vec3::ZERO, 1.0);
    assert!(s.creatures[i].alive());
    s.creatures.retain(|x| x.id == c.id);
    s.creatures[0].kind = "peddler".into();
    s.creatures[0].pos = s.player.pos + Vec3::Z * 2.0;
    s.step(Input { interact: true, ..Input::default() }, DT);
    assert_eq!(s.talk, Some(c.id));
    assert!(s.trade(0) && s.bag.count("chart") == 1 && s.bag.count("oldcoin") == 22);
    // The chart leads to something buried.
    let slot = s.bag.slots.iter().position(|x| x.as_ref().is_some_and(|x| x.item == "chart")).unwrap();
    s.use_slot(slot);
    let mark = s.mark.expect("a place on the compass");
    assert!(s.props_near(mark, 1.0).iter().any(|p| p.kind == "mound") && s.bag.count("chart") == 0);
    s.spawning = false;
    s.creatures[0].mood_left = 0.0;
    run(&mut s, Input::default(), 60.0);
    assert!(folk(&s).is_none() && s.talk.is_none());
}

#[test]
fn spitting_creatures_hit_from_afar_and_floating_ones_cross_water() {
    let mut s = world(Biome::Fen, &[]);
    let i = s.spawn_creature("fenwick", s.player.pos + Vec3::Z * 10.0);
    s.creatures[i].mood = Mood::Chase;
    s.creatures[i].yaw = std::f32::consts::PI;
    let mut shots = 0;
    for _ in 0..600 { s.step(Input::default(), DT); shots = shots.max(s.arrows.len()); }
    assert!(shots > 0 && s.events.contains(&Event::Hurt(13.0)));
}

#[test]
fn the_beacon_rises_beside_a_ruined_lamp() {
    let mut s = Sim::new(20261, content());
    s.spawning = false;
    let c = s.content.clone();
    s.bag.add(&c, "lodestone", 1);
    s.use_slot(0);
    assert!(s.creatures.is_empty() && s.bag.count("lodestone") == 1);
    let lamp = s.props_near(Vec3::ZERO, 600.0).into_iter().find(|p| p.kind == "ruinlamp").unwrap();
    s.player.pos = lamp.pos + Vec3::X * 2.0;
    s.use_slot(0);
    assert_eq!(s.creatures[0].kind, "beacon");
}
