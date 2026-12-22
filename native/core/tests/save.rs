use glam::Vec3;
use openheim_core::{content::Content, inventory::Stack, save, sim::*};
use std::{fs, path::{Path, PathBuf}, sync::Arc};

const DT: f32 = 1.0 / 60.0;
fn content() -> Arc<Content> { Arc::new(Content::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../content")).unwrap()) }
/// A path in a fresh directory of its own for every test.
fn file(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("save-{test}"));
    let _ = fs::remove_dir_all(&dir);
    dir.join("deep/world.json")
}
fn bak(path: &Path) -> PathBuf { path.with_extension("json.bak") }
fn stack(item: &str, n: u32) -> Option<Stack> { Some(Stack { item: item.into(), n }) }
fn load(path: &Path) -> Sim { save::load(path, content()).unwrap().unwrap() }

/// A hut with a chest beside the start, and a few things in the bag.
fn hut() -> Sim {
    let mut s = Sim::new(77, content());
    let (c, t) = (s.content.clone(), s.terrain.clone());
    let ground = move |p: Vec3| t.ground_at(f64::from(p.x), f64::from(p.z)) as f32;
    let at = Vec3::new(4.0, s.ground(Vec3::new(4.0, 0.0, 4.0)) + 0.1, 4.0);
    s.building.place(&c, &ground, "floor", at, 0.0).unwrap();
    s.building.place(&c, &ground, "wall", at - Vec3::Z, 0.0).unwrap();
    let door = s.building.place(&c, &ground, "door", at + Vec3::Z, 0.0).unwrap();
    s.building.get_mut(door).unwrap().open = true;
    s.building.get_mut(door).unwrap().hp = 12.5;
    let chest = s.building.place(&c, &ground, "chest", at + Vec3::Y * 0.1, 0.4).unwrap();
    s.building.get_mut(chest).unwrap().store.as_mut().unwrap().slots[5] = stack("resin", 3);
    s.bag.slots[0] = stack("axe", 1);
    s.bag.slots[20] = stack("wood", 17);
    s.selected = 2;
    s
}

#[test]
fn a_world_survives_the_round_trip() {
    let path = file("round");
    let mut s = hut();
    assert!(save::load(&path, content()).unwrap().is_none());
    // One tree felled long ago, one only notched, and a bush that grows back.
    let trees: Vec<_> = s.props_near(Vec3::ZERO, 120.0).into_iter().filter(|p| p.kind == "bellwillow").take(2).collect();
    s.gone.insert(trees[0].id);
    s.damage.insert(trees[1].id, 9.0);
    let bush = s.props_near(Vec3::ZERO, 120.0).into_iter().find(|p| p.kind == "berrybush").unwrap();
    s.player.pos = bush.pos - Vec3::Z;
    s.step(Input { interact: true, ..Input::default() }, DT);
    let picked = s.gone.iter().copied().find(|id| *id != trees[0].id).expect("gathered something");
    s.player.meals.push(Meal { item: "berry".into(), left: 100.0 });
    s.player.yaw = 1.25;
    s.throw(20);
    (s.time, s.player.hp, s.player.stamina, s.spawn) = (500.0, 31.0, 22.0, Some(Vec3::new(1.0, 2.0, 3.0)));
    save::store(&s, &path).unwrap();

    let mut l = load(&path);
    assert_eq!((l.time, l.player.pos, l.player.yaw, l.player.hp, l.player.stamina, l.spawn, l.selected), (s.time, s.player.pos, s.player.yaw, s.player.hp, s.player.stamina, s.spawn, s.selected));
    assert_eq!((l.player.meals[0].item.as_str(), l.player.meals[0].left), ("berry", 100.0));
    assert_eq!(l.bag.slots, s.bag.slots);
    assert_eq!((l.drops.len(), l.drops[0].item.as_str(), l.drops[0].n, l.drops[0].pos), (1, "wood", 17, s.drops[0].pos));
    assert_eq!((&l.gone, &l.damage), (&s.gone, &s.damage));
    let far = Vec3::new(50.0, 0.0, 9.0);
    assert_eq!(l.ground(far), s.ground(far), "same seed, same land");
    assert_eq!(l.building.list.len(), 4);
    for (a, b) in l.building.list.iter().zip(&s.building.list) {
        assert_eq!((&a.kind, a.pos, a.yaw, a.hp, a.open, a.support, a.footprint()), (&b.kind, b.pos, b.yaw, b.hp, b.open, b.support, b.footprint()));
        assert_eq!(a.store.as_ref().map(|i| &i.slots), b.store.as_ref().map(|i| &i.slots));
    }
    // The bush returns, the tree does not.
    l.time = 1e6;
    l.step(Input::default(), DT);
    assert!(!l.gone.contains(&picked) && l.gone.contains(&trees[0].id));
}

#[test]
fn a_tree_caught_mid_fall_still_gives_its_wood() {
    let path = file("falling");
    let mut s = Sim::new(20261, content());
    let tree = s.props_near(Vec3::ZERO, 60.0).into_iter().find(|p| p.kind == "bellwillow").unwrap();
    s.player.pos = tree.pos - Vec3::Z * 1.4;
    s.player.pos.y = s.ground(s.player.pos);
    s.bag.slots[0] = stack("axe", 1);
    let chop = |s: &mut Sim, ticks: usize| for _ in 0..ticks { s.step(Input { attack: true, ..Input::default() }, DT); if !s.falling.is_empty() { break; } };
    chop(&mut s, 3000);
    assert!(s.gone.contains(&tree.id));
    save::store(&s, &path).unwrap();
    let mut l = load(&path);
    assert!(!l.gone.contains(&tree.id));
    chop(&mut l, 120);
    assert!(l.gone.contains(&tree.id), "one more blow fells it");
}

#[test]
fn unknown_things_are_skipped() {
    let path = file("unknown");
    let mut s = hut();
    s.bag.slots[1] = stack("gone-item", 4);
    s.player.meals.push(Meal { item: "gone-item".into(), left: 9.0 });
    save::store(&s, &path).unwrap();
    // The chest is no longer in the game; its contents end up on the floor.
    fs::write(&path, fs::read_to_string(&path).unwrap().replace("\"chest\"", "\"gone-piece\"")).unwrap();
    let mut l = load(&path);
    assert_eq!((&l.bag.slots[0], &l.bag.slots[1], &l.bag.slots[20]), (&stack("axe", 1), &None, &stack("wood", 17)));
    assert!(l.player.meals.is_empty());
    assert_eq!(l.building.list.len(), 3);
    assert_eq!((l.drops.len(), l.drops[0].item.as_str(), l.drops[0].n), (1, "resin", 3));
    l.step(Input::default(), DT);
}

#[test]
fn a_corrupt_file_falls_back_and_is_never_deleted() {
    let path = file("corrupt");
    let mut s = hut();
    s.time = 100.0;
    save::store(&s, &path).unwrap();
    s.time = 200.0;
    save::store(&s, &path).unwrap();
    assert_eq!(load(&path).time, 200.0);
    let half = fs::read(&path).unwrap()[..200].to_vec();
    fs::write(&path, &half).unwrap();
    assert_eq!(load(&path).time, 100.0);
    // Saving again keeps both the good backup and the broken file.
    save::store(&s, &path).unwrap();
    assert_eq!((load(&path).time, load(&bak(&path)).time), (200.0, 100.0));
    assert_eq!(fs::read(path.with_extension("json.broken")).unwrap(), half);

    fs::write(&path, "nonsense").unwrap();
    fs::write(bak(&path), "{}").unwrap();
    assert!(save::load(&path, content()).is_err());
    assert_eq!((fs::read_to_string(&path).unwrap().as_str(), fs::read_to_string(bak(&path)).unwrap().as_str()), ("nonsense", "{}"));
}

#[test]
fn newer_saves_are_refused_and_retired_ones_kept() {
    let path = file("newer");
    let s = hut();
    save::store(&s, &path).unwrap();
    save::store(&s, &path).unwrap();
    let newer = fs::read_to_string(&path).unwrap().replace("\"version\":1", "\"version\":999");
    fs::write(&path, &newer).unwrap();
    assert!(save::load(&path, content()).is_err());
    save::retire(&path).unwrap();
    let kept = |n: u32| fs::read_to_string(path.with_extension(format!("old{n}.json")));
    assert_eq!(kept(1).unwrap(), newer);
    assert!(save::load(&path, content()).unwrap().is_none());
    save::store(&s, &path).unwrap();
    save::retire(&path).unwrap();
    assert!(kept(1).unwrap() == newer && kept(2).is_ok());
    for n in [1, 2] { fs::remove_file(path.with_extension(format!("old{n}.json"))).unwrap(); }
}
