use glam::{Vec2, Vec3, Vec3Swizzles};
use openheim_core::{body::SkinVertex, content::Content, inventory::Inventory, shape::Shape, sim::*, terrain::Terrain};
use std::{path::Path, sync::Arc};

const DT: f32 = 1.0 / 60.0;
fn dir() -> std::path::PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../content") }
fn content() -> Arc<Content> { Arc::new(Content::load(&dir()).unwrap()) }
fn run(sim: &mut Sim, input: Input, seconds: f32) { for _ in 0..(seconds / DT) as usize { sim.step(input, DT); } }

/// Stand beside the nearest tree that has room around it, facing it.
fn beside_tree() -> (Sim, openheim_core::terrain::Prop, f32) {
    let mut sim = Sim::new(20261, content());
    let tree = sim.props_near(Vec3::ZERO, 60.0).into_iter().find(|p| p.kind == "bellwillow").unwrap();
    sim.player.pos = tree.pos - Vec3::Z * 1.4;
    sim.player.pos.y = sim.ground(sim.player.pos);
    let c = sim.content.clone();
    sim.bag.add(&c, "axe", 1);
    (sim, tree, 0.0)
}

#[test]
fn world_matches_the_js_prototype() {
    let golden: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden.json")).unwrap()).unwrap();
    let c = content();
    for g in golden.as_array().unwrap() {
        let t = Terrain::new(g["seed"].as_i64().unwrap() as i32, c.clone());
        for i in 0..3 { assert!((t.ring[i] - g["ring"][i].as_f64().unwrap()).abs() < 1e-6); }
        for p in g["points"].as_array().unwrap() {
            let (x, z, h) = (p[0].as_f64().unwrap(), p[1].as_f64().unwrap(), p[2].as_f64().unwrap());
            // The regions beyond are newer than the prototype.
            if (0..9).any(|k| t.regions(x + f64::from(k % 3 - 1) * 2.0, z + f64::from(k / 3 - 1) * 2.0).iter().any(|r| *r > 0.0)) { continue; }
            assert!((t.ground_at(x, z) - h).abs() < 1e-4, "height at {x},{z}");
            assert_eq!(t.biome(x, z, t.height(x, z)).key(), p[3].as_str().unwrap());
        }
        for chunk in g["props"].as_array().unwrap() {
            let corner = |k: &str| chunk[k].as_i64().unwrap() as f64 * 64.0;
            if [(0.0, 0.0), (64.0, 0.0), (0.0, 64.0), (64.0, 64.0), (32.0, 32.0)].iter().any(|(a, b)| t.regions(corner("cx") + a, corner("cz") + b).iter().any(|r| *r > 0.0)) { continue; }
            let (mine, theirs) = (t.props((chunk["cx"].as_i64().unwrap() as i32, chunk["cz"].as_i64().unwrap() as i32)), chunk["list"].as_array().unwrap());
            if mine.iter().any(|p| p.id.2 >= 10_000) { continue; }
            let known: Vec<&str> = theirs.iter().map(|b| b[0].as_str().unwrap()).collect();
            let mine: Vec<_> = mine.iter().filter(|p| known.contains(&p.kind.as_str())).collect();
            assert_eq!(mine.len(), theirs.len());
            for (a, b) in mine.iter().zip(theirs) { assert_eq!(a.kind, b[0].as_str().unwrap()); assert!((f64::from(a.pos.x) - b[1].as_f64().unwrap()).abs() < 1e-3); }
        }
    }
}

#[test]
fn every_model_builds_finite_triangles() {
    let c = content();
    for (id, m) in &c.models {
        let v = Shape::build(m);
        assert!(!v.is_empty() && v.len() % 3 == 0 && v.iter().all(|v| v.pos.is_finite() && v.normal.is_finite()), "{id}");
    }
}

#[test]
fn walking_sprinting_and_jumping() {
    let speed = |input: Input| { let mut s = Sim::new(20261, content()); run(&mut s, input, 1.0); (s.player.pos.xz().length(), s.player.stamina) };
    let (walk, _) = speed(Input { walk: Vec2::Y, ..Input::default() });
    let (sprint, stamina) = speed(Input { walk: Vec2::Y, sprint: true, ..Input::default() });
    assert!(walk > 3.0 && sprint > walk * 1.3 && stamina < 70.0);
    let mut s = Sim::new(20261, content());
    let floor = s.player.pos.y;
    s.step(Input { jump: true, ..Input::default() }, DT);
    run(&mut s, Input::default(), 0.3);
    assert!(s.player.pos.y > floor + 1.0 && !s.player.grounded);
    run(&mut s, Input::default(), 1.0);
    assert!(s.player.grounded);
}

#[test]
fn trees_block_the_player() {
    let (mut s, tree, yaw) = beside_tree();
    run(&mut s, Input { walk: Vec2::Y, cam_yaw: yaw, ..Input::default() }, 0.5);
    assert!(s.player.pos.xz().distance(tree.pos.xz()) >= 0.6);
}

#[test]
fn chopping_fells_the_tree_and_its_wood_can_be_collected() {
    let (mut s, tree, yaw) = beside_tree();
    let chop = Input { attack: true, cam_yaw: yaw, ..Input::default() };
    for _ in 0..600 { if s.gone.contains(&tree.id) { break; } s.step(chop, DT); }
    assert!(s.gone.contains(&tree.id));
    run(&mut s, Input::default(), 5.0);
    assert!(s.events.iter().any(|e| matches!(e, Event::TreeLanded { .. })));
    assert!(s.falling.is_empty() && s.logs.len() == 1 && s.stumps.contains(&tree.id));
    // The trunk is cut in two, and the halves into firewood.
    for _ in 0..60 {
        let Some(l) = s.logs.first() else { break };
        s.player.pos = l.pos - Vec3::new(l.yaw.cos(), 0.0, -l.yaw.sin()) * 1.2;
        let to = l.pos - s.player.pos;
        s.player.stamina = 70.0;
        s.player.yaw = to.x.atan2(to.z);
        run(&mut s, Input { attack: true, cam_yaw: to.x.atan2(to.z), ..Input::default() }, 0.5);
    }
    assert!(s.logs.is_empty() && !s.drops.is_empty());
    for d in s.drops.iter().map(|d| d.pos).collect::<Vec<_>>() { s.player.pos = d; run(&mut s, Input::default(), 0.8); }
    assert!(s.bag.count("wood") >= 4, "{:?}", s.bag);
}

#[test]
fn a_falling_tree_hurts_whoever_stands_under_it() {
    let (mut s, tree, yaw) = beside_tree();
    while !s.gone.contains(&tree.id) { s.step(Input { attack: true, cam_yaw: yaw, ..Input::default() }, DT); }
    let f = forward(s.falling[0].yaw);
    s.player.pos = tree.pos + Vec3::new(f.x, 0.0, f.y) * 3.0;
    run(&mut s, Input::default(), 4.0);
    assert!(s.player.hp < 45.0);
}

#[test]
fn bare_hands_to_axe() {
    let mut s = Sim::new(20261, content());
    assert!(s.held().is_none() && !s.craft("axe"));
    for kind in ["branch", "pebble"] {
        for p in s.props_near(Vec3::ZERO, 120.0).into_iter().filter(|p| p.kind == kind).take(5) {
            s.player.pos = p.pos;
            s.step(Input { interact: true, ..Input::default() }, DT);
        }
    }
    assert!(s.bag.count("wood") >= 4 && s.bag.count("stone") >= 3, "{:?}", s.bag);
    assert!(s.craft("axe"));
    let slot = s.bag.slots.iter().position(|x| x.as_ref().is_some_and(|x| x.item == "axe")).unwrap();
    s.use_slot(slot);
    assert_eq!(s.held(), Some("axe"));
}

#[test]
fn trees_need_an_axe() {
    let (mut s, tree, yaw) = beside_tree();
    s.bag = Inventory::default();
    run(&mut s, Input { attack: true, cam_yaw: yaw, ..Input::default() }, 6.0);
    assert!(!s.gone.contains(&tree.id));
    assert!(s.events.iter().any(|e| matches!(e, Event::WrongTool { .. })));
}

#[test]
fn food_raises_limits_and_fills_three_slots() {
    let mut s = Sim::new(20261, content());
    let c = s.content.clone();
    s.bag.add(&c, "berry", 5);
    let before = s.max_hp();
    s.use_slot(0); s.use_slot(0);
    assert!(s.max_hp() > before && s.player.meals.len() == 1);
    assert_eq!(s.bag.count("berry"), 4, "a second helping is refused while full");
}

#[test]
fn inventory_never_loses_items() {
    let c = content();
    let mut b = Inventory::default();
    assert_eq!(b.add(&c, "wood", 60), 0);
    b.shift(&c, 1, 5); b.shift(&c, 5, 0); b.shift(&c, 0, 9);
    assert_eq!(b.count("wood"), 60);
    assert!(!b.remove("wood", 61) && b.remove("wood", 60) && b.count("wood") == 0);
    for slot in &mut b.slots { *slot = Some(openheim_core::inventory::Stack { item: "wood".into(), n: 50 }); }
    assert!(!b.craft(&c, "club"), "no room");
    assert_eq!(b.count("wood"), 1600);
}

#[test]
fn body_is_closed_and_fully_weighted() {
    let c = content();
    let body = &c.bodies["keeper"];
    let v: Vec<SkinVertex> = body.build();
    assert!(v.len() > 30_000 && v.len() % 3 == 0, "{}", v.len());
    for x in &v {
        assert!((x.weights.iter().sum::<f32>() - 1.0).abs() < 1e-3 && x.normal.is_finite());
        // Left-side limbs must not pull right-side skin.
        for (j, w) in x.joints.iter().zip(x.weights) { let name = &body.bones[*j as usize].name; if w > 0.01 && name.ends_with('L') && name != "legL" { assert!(x.pos.x > -0.02, "{name} at {}", x.pos); } }
    }
}

#[test]
fn bad_content_is_reported_with_the_file_name() {
    let tmp = std::env::temp_dir().join(format!("openheim-content-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() { let e = e.unwrap(); let to = to.join(e.file_name()); if e.path().is_dir() { copy(&e.path(), &to); } else { std::fs::copy(e.path(), to).unwrap(); } }
    }
    copy(&dir(), &tmp);
    std::fs::write(tmp.join("spawns.json"), r#"{"meadow":[["no-such-thing",0.1]]}"#).unwrap();
    let err = Content::load(&tmp).unwrap_err();
    std::fs::remove_dir_all(&tmp).unwrap();
    assert!(err.contains("spawns.json") && err.contains("no-such-thing"), "{err}");
}
