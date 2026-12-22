use glam::{Vec2, Vec3};
use openheim_core::{content::Content, sim::*};
use std::{path::Path, sync::Arc};

const DT: f32 = 1.0 / 60.0;
fn content() -> Arc<Content> { Arc::new(Content::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../content")).unwrap()) }
fn run(sim: &mut Sim, input: Input, seconds: f32) { for _ in 0..(seconds / DT) as usize { sim.step(input, DT); } }

/// The spawn meadow with a hammer in hand and plenty of materials.
fn builder() -> Sim {
    let mut s = Sim::new(20261, content());
    let c = s.content.clone();
    for (item, n) in [("hammer", 1), ("wood", 400), ("stone", 200), ("resin", 50), ("fibre", 20)] { s.bag.add(&c, item, n); }
    s
}
/// Look straight down at a point from above and act.
fn aim(s: &mut Sim, at: Vec3, input: Input) { s.step(Input { aim: Some((at + Vec3::Y * 3.0, Vec3::NEG_Y)), ..input }, DT); }
fn put(s: &mut Sim, kind: &str, at: Vec3, yaw: f32) -> bool {
    let n = s.building.list.len();
    (s.build.kind, s.build.yaw) = (kind.into(), yaw);
    aim(s, at, Input { place: true, ..Input::default() });
    s.building.list.len() > n
}

#[test]
fn building_needs_a_bench_and_materials_and_pays_the_cost() {
    let mut s = builder();
    let at = s.player.pos + Vec3::new(0.0, 0.0, 3.0);
    assert!(!put(&mut s, "floor", at, 0.0));
    assert!(s.events.contains(&Event::Refused(Refusal::NoStation("bench".into()))));
    let wood = s.bag.count("wood");
    assert!(put(&mut s, "bench", at + Vec3::X * 3.0, 0.0), "{:?}", s.build);
    assert_eq!(s.bag.count("wood"), wood - s.content.pieces["bench"].cost["wood"]);
    assert!(put(&mut s, "floor", at, 0.0), "{:?}", s.build);
    s.bag.remove("wood", s.bag.count("wood"));
    assert!(!put(&mut s, "wall", at, 0.0));
}

#[test]
fn pieces_snap_carry_each_other_and_collapse_together() {
    let mut s = builder();
    let c = s.content.clone();
    let y = s.ground(Vec3::ZERO);
    let ground = move |_: Vec3| y;
    let b = &mut s.building;
    let base = b.place(&c, &ground, "floor", Vec3::new(0.0, y + 0.1, 0.0), 0.0).unwrap();
    let at = b.snap(&c, "wall", Vec3::new(0.1, y + 0.2, 0.9), 0.0).unwrap();
    assert!(at.distance(Vec3::new(0.0, y + 0.1, 1.0)) < 1e-3, "{at}");
    // A tower: support falls with height until a wall no longer stands.
    let mut walls = 0;
    while b.place(&c, &ground, "wall", at + Vec3::Y * 2.0 * walls as f32, 0.0).is_some() { walls += 1; assert!(walls < 40); }
    assert!((6..20).contains(&walls), "{walls}");
    assert!(b.place(&c, &ground, "wall", Vec3::new(30.0, y + 9.0, 0.0), 0.0).is_none(), "floating wall");
    let first = b.list.iter().find(|p| p.kind == "wall").unwrap().id;
    let lost = b.remove(&c, &ground, first);
    assert_eq!(lost.len(), walls, "everything above the first wall falls");
    assert_eq!(b.list.iter().map(|p| p.id).collect::<Vec<_>>(), [base]);
}

#[test]
fn walls_block_doors_open_and_stairs_climb() {
    let mut s = builder();
    let c = s.content.clone();
    let y = s.ground(Vec3::ZERO) + 1.5;
    let flat = move |_: Vec3| y;
    let spot = Vec3::new(0.0, y + 1.0, 0.0);
    for z in [0.0, 2.0, 4.0, 6.0] { for x in [-2.0, 0.0, 2.0] { s.building.place(&c, &flat, "plinth", Vec3::new(x, y, z), 0.0).unwrap(); } }
    let door = s.building.place(&c, &flat, "door", spot + Vec3::Z * 3.0, 0.0).unwrap();
    s.player.pos = spot + Vec3::Z * 0.5;
    let walk = Input { walk: Vec2::Y, ..Input::default() };
    run(&mut s, walk, 1.5);
    assert!(s.player.pos.z < 3.0 && (s.player.pos.y - spot.y).abs() < 0.05, "door holds: {}", s.player.pos);
    s.step(Input { interact: true, ..Input::default() }, DT);
    assert!(s.building.get(door).unwrap().open);
    run(&mut s, walk, 0.6);
    assert!(s.player.pos.z > 3.4, "{}", s.player.pos);
    s.building.place(&c, &flat, "stairs", spot + Vec3::Z * 6.0, std::f32::consts::PI).unwrap();
    s.player.pos = spot + Vec3::Z * 4.4;
    run(&mut s, walk, 0.45);
    assert!(s.player.pos.y > spot.y + 0.7, "{}", s.player.pos);
}

#[test]
fn chests_keep_items_and_give_them_back() {
    let mut s = builder();
    let at = s.player.pos + Vec3::Z * 2.0;
    assert!(put(&mut s, "bench", at + Vec3::X * 4.0, 0.0) && put(&mut s, "chest", at, 0.0), "{:?}", s.build);
    s.player.pos = at - Vec3::Z * 0.9;
    s.player.yaw = 0.0;
    s.step(Input { interact: true, ..Input::default() }, DT);
    assert!(s.chest.is_some(), "{:?}", s.action());
    let (slot, stone) = (s.bag.slots.iter().position(|x| x.as_ref().is_some_and(|x| x.item == "stone")).unwrap(), s.bag.count("stone"));
    s.stow(slot);
    assert_eq!(s.bag.count("stone"), stone - 50);
    s.shift(openheim_core::inventory::SLOTS, slot);
    assert_eq!(s.bag.count("stone"), stone);
    s.stow(slot);
    aim(&mut s, at, Input { dismantle: true, ..Input::default() });
    assert!(s.chest.is_none() && s.drops.iter().any(|d| d.item == "stone" && d.n == 50));
}

#[test]
fn bench_unlocks_recipes_and_bed_skips_the_night() {
    let mut s = builder();
    let c = s.content.clone();
    for (item, n) in [("flint", 8), ("fibre", 8)] { s.bag.add(&c, item, n); }
    assert!(!s.can_craft("pick"));
    let at = s.player.pos + Vec3::Z * 3.0;
    assert!(put(&mut s, "bench", at, 0.0) && s.craft("pick"));
    assert!(put(&mut s, "bed", at + Vec3::X * 3.0, 0.0), "{:?}", s.build);
    s.player.pos = at + Vec3::new(3.0, 0.5, 0.0);
    s.step(Input { interact: true, ..Input::default() }, DT);
    assert!(s.events.contains(&Event::SpawnSet) && s.spawn.is_some(), "{:?}", s.action());
    s.time = 0.6 * 1080.0;
    s.step(Input { interact: true, ..Input::default() }, DT);
    assert!(s.events.contains(&Event::NeedsRoof));
    s.building.place(&c, &|p| p.y, "roof", at + Vec3::new(3.0, 2.5, 0.0), 0.0).unwrap();
    s.step(Input { interact: true, ..Input::default() }, DT);
    assert!(s.events.contains(&Event::Slept) && (0.26..0.3).contains(&s.day()), "{}", s.day());
    s.player.hp = -1.0;
    s.step(Input::default(), DT);
    assert!(s.events.contains(&Event::Died) && s.player.pos.distance(s.spawn.unwrap()) < 0.5);
}
