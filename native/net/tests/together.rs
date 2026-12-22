//! Real sockets, real time: a host and players with a slow connection between them.
use glam::{Vec2, Vec3, Vec3Swizzles};
use openheim_core::{content::Content, inventory::{SLOTS, Stack}, sim::*};
use openheim_net::{TICK, files, host::{Config, Host}, Word, desk::mark, link::{Link, News, State, Why, mirror}, wire::ask};
use std::{io::{Read, Write}, net::{TcpListener, TcpStream}, path::{Path, PathBuf}, sync::{Arc, Mutex, MutexGuard, atomic::{AtomicBool, Ordering}, mpsc}, time::{Duration, Instant}};

const IDLE: Input = Input { walk: Vec2::ZERO, cam_yaw: 0.0, sprint: false, jump: false, dodge: false, attack: false, block: false, interact: false, aim: None, place: false, dismantle: false, free: false };
const AHEAD: Input = Input { walk: Vec2::Y, ..IDLE };

fn content_dir() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../content") }
fn content() -> Arc<Content> { Arc::new(Content::load(&content_dir()).unwrap()) }
fn scratch(name: &str) -> PathBuf { let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); d }

struct Server { host: Arc<Mutex<Host>>, stop: Arc<AtomicBool>, thread: Option<std::thread::JoinHandle<()>>, address: String }
impl Server {
    fn start(sim: Sim, port: u16, dir: PathBuf, password: &str, most: u32) -> Self { Self::kept(sim, port, dir, password, most, None) }
    fn kept(sim: Sim, port: u16, dir: PathBuf, password: &str, most: u32, desk: Option<PathBuf>) -> Self {
        let host = Host::open(sim, TcpListener::bind(("127.0.0.1", port)).unwrap(), Config { name: "Test".into(), password: password.into(), most, content_dir: dir, desk }).unwrap();
        let address = host.address().to_string();
        let (host, stop) = (Arc::new(Mutex::new(host)), Arc::new(AtomicBool::new(false)));
        let (h, s) = (host.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            let mut next = Instant::now();
            while !s.load(Ordering::SeqCst) { h.lock().unwrap().tick(); next += Duration::from_secs_f32(TICK); std::thread::sleep(next.saturating_duration_since(Instant::now())); }
        });
        Self { host, stop, thread: Some(thread), address }
    }
    fn quiet() -> Self { let mut s = Sim::new(20261, content()); s.spawning = false; Self::start(s, 0, content_dir(), "", 10) }
    fn host(&self) -> MutexGuard<'_, Host> { self.host.lock().unwrap() }
    fn halt(&mut self) { self.stop.store(true, Ordering::SeqCst); if let Some(t) = self.thread.take() { t.join().unwrap(); } self.host().close(); }
}

/// Passes everything on `ms` late, in both directions.
fn slow(to: &str, ms: u64) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let (address, to) = (l.local_addr().unwrap().to_string(), to.to_owned());
    std::thread::spawn(move || for a in l.incoming() {
        let a = a.unwrap();
        let Ok(b) = TcpStream::connect(&to) else { continue };
        for s in [&a, &b] { s.set_nodelay(true).unwrap(); }
        for (mut from, mut into) in [(a.try_clone().unwrap(), b.try_clone().unwrap()), (b, a)] {
            let (tx, rx) = mpsc::channel::<(Instant, Vec<u8>)>();
            std::thread::spawn(move || { let mut buf = vec![0; 65536]; while let Ok(n @ 1..) = from.read(&mut buf) { if tx.send((Instant::now(), buf[..n].to_vec())).is_err() { break; } } });
            std::thread::spawn(move || {
                for (t, bytes) in rx { std::thread::sleep((t + Duration::from_millis(ms)).saturating_duration_since(Instant::now())); if into.write_all(&bytes).is_err() { break; } }
                let _ = into.shutdown(std::net::Shutdown::Both);
            });
        }
    });
    address
}

struct Player { sim: Sim, link: Link, events: Vec<Event>, contents: usize, worlds: usize, new_content: Option<Arc<Content>>, jolt: f32, downloads: PathBuf }
impl Player {
    fn join(address: &str, name: &str) -> Self {
        let link = Link::new(address, &format!("{name}-key-0123456789"), name, "", files::fingerprint(&content_dir()).unwrap());
        let mut p = Self { sim: Sim::new(1, content()), link, events: vec![], contents: 0, worlds: 0, new_content: None, jolt: 0.0, downloads: scratch(&format!("down-{name}")) };
        p.until(|p| p.worlds > 0 && p.sim.time > 0.0);
        p
    }
    fn frame(&mut self, input: Input, dt: f32) {
        while let Some(news) = self.link.next(&mut self.sim) {
            match news {
                News::Content(packed) => {
                    self.contents += 1;
                    let c = Arc::new(Content::load(&files::unpack(&packed, &self.downloads).unwrap()).unwrap());
                    if self.sim.requests.is_some() { self.sim.reload(c.clone()); self.link.reloaded(&mut self.sim); }
                    self.new_content = Some(c);
                }
                News::World(w) => { self.worlds += 1; self.sim = mirror(&w, self.new_content.clone().unwrap_or_else(content)); }
            }
        }
        let before = self.sim.player.pos;
        self.link.step(&mut self.sim, input, false, dt);
        // What the eye would notice: movement beyond what running explains.
        self.jolt = self.jolt.max(self.sim.player.pos.xz().distance(before.xz()) - 9.0 * dt);
        self.events.append(&mut self.sim.events);
    }
    fn until(&mut self, done: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !done(self) { assert!(start.elapsed().as_secs() < 20, "waited in vain; {:?}", self.link.state); self.run(IDLE, 0.02); }
    }
    fn run(&mut self, input: Input, seconds: f32) { together(&mut [(self, input)], seconds); }
}
fn together(players: &mut [(&mut Player, Input)], seconds: f32) {
    let start = Instant::now();
    let mut last = start;
    while start.elapsed().as_secs_f32() < seconds {
        std::thread::sleep(Duration::from_millis(8));
        let dt = last.elapsed().as_secs_f32().clamp(1e-4, 0.05);
        last = Instant::now();
        for (p, input) in players.iter_mut() { p.frame(*input, dt); }
    }
}

#[test]
fn two_players_share_a_world_over_a_slow_line() {
    let server = Server::quiet();
    let far = slow(&server.address, 60);
    let (mut ann, mut bob) = (Player::join(&far, "Ann"), Player::join(&server.address, "Bob"));
    assert_eq!((ann.contents, server.host().players()), (0, 2));
    ann.jolt = 0.0;

    // Ann moves at once although the server learns of it 60 ms later, and the two agree in the end.
    let start = ann.sim.player.pos;
    for _ in 0..2 { ann.frame(Input { sprint: true, ..AHEAD }, 0.016); }
    assert!(ann.sim.player.pos.distance(start) > 0.01);
    for (x, y) in [(0.0, 1.0), (1.0, 0.3), (-1.0, 0.0)] {
        let run = Input { walk: Vec2::new(x, y), sprint: true, ..IDLE };
        together(&mut [(&mut ann, run), (&mut bob, IDLE)], 0.7);
        ann.frame(Input { jump: true, ..run }, 0.016);
    }
    together(&mut [(&mut ann, IDLE), (&mut bob, IDLE)], 1.0);
    let truth = server.host().sim.others.iter().find(|s| s.name == "Ann").unwrap().player.pos;
    assert!(ann.sim.player.pos.distance(truth) < 0.02, "{} {truth}", ann.sim.player.pos);
    assert!(ann.jolt < 0.12, "corrected by {} m", ann.jolt);
    assert!(ann.sim.player.pos.distance(start) > 3.0);
    assert!(ann.link.ping > 0.1 && bob.link.ping < 0.1, "{} {}", ann.link.ping, bob.link.ping);
    // Bob sees her there.
    let seen = &bob.sim.others[0];
    assert!(seen.name == "Ann" && seen.player.pos.distance(truth) < 0.05);

    // Ann gathers something: it lands in her pack and is gone for Bob too.
    let bush = { let h = server.host(); h.sim.props_near(Vec3::ZERO, 60.0).into_iter().find(|p| h.sim.content.props[&p.kind].gather.contains_key("wood")).unwrap() };
    server.host().sim.others.iter_mut().find(|s| s.name == "Ann").unwrap().player.pos = bush.pos + Vec3::Z * 0.4;
    together(&mut [(&mut ann, IDLE), (&mut bob, IDLE)], 0.5);
    ann.frame(Input { interact: true, ..IDLE }, 0.016);
    together(&mut [(&mut ann, IDLE), (&mut bob, IDLE)], 0.6);
    assert!(ann.sim.bag.count("wood") > 0 && bob.sim.gone.contains(&bush.id));
    assert!(ann.events.iter().any(|e| matches!(e, Event::Picked { .. })) && !bob.events.iter().any(Event::personal), "{:?}", bob.events);

    // The server carries out requests: she throws it all away and Bob sees it on the ground.
    ann.sim.throw(0);
    together(&mut [(&mut ann, IDLE), (&mut bob, IDLE)], 0.5);
    assert!(bob.sim.drops.iter().any(|d| d.item == "wood"));
}

#[test]
fn buildings_and_chests_are_shared() {
    let server = Server::quiet();
    let mut ann = Player::join(&slow(&server.address, 30), "Dora");
    let c = content();
    let ring = Vec3::from(ann.sim.terrain.ring.map(|v| v as f32));
    {
        let mut h = server.host();
        let land = h.sim.terrain.clone();
        let ground = move |p: Vec3| land.ground_at(f64::from(p.x), f64::from(p.z)) as f32;
        for (kind, at) in [("bench", ring + Vec3::X * 5.0), ("chest", ring + Vec3::Z)] { h.sim.building.place(&c, &ground, kind, Vec3::new(at.x, ground(at), at.z), 0.0).unwrap(); }
        let s = &mut h.sim.others[0];
        s.player.pos = Vec3::new(ring.x, ground(ring), ring.z);
        for (item, n) in [("hammer", 1), ("wood", 50), ("resin", 10), ("fibre", 10), ("stone", 30)] { s.bag.add(&c, item, n); }
    }
    ann.run(IDLE, 0.5);
    assert_eq!(ann.sim.building.list.len(), 2);
    ann.sim.use_slot(0);
    ann.sim.build.kind = "floor".into();
    let aim = Some((ann.sim.player.pos + Vec3::Y * 1.8, Vec3::new(-3.0, -1.8, 0.0).normalize()));
    ann.run(Input { aim, ..IDLE }, 0.2);
    assert!(ann.sim.build.ghost.as_ref().is_some_and(|g| g.refusal.is_none()), "{:?}", ann.sim.build);
    let shown = ann.sim.build.ghost.as_ref().unwrap().pos;
    ann.frame(Input { aim, place: true, ..IDLE }, 0.016);
    ann.run(Input { aim, ..IDLE }, 0.4);
    let floor = ann.sim.building.list.iter().find(|p| p.kind == "floor").expect("the floor stands");
    assert!(floor.pos.distance(shown) < 0.05, "it stands where it was shown");

    // The chest opens, takes the resin, and closes again.
    ann.frame(Input { interact: true, ..IDLE }, 0.016);
    ann.run(IDLE, 0.3);
    assert!(ann.sim.chest.is_some() && ann.events.contains(&Event::OpenChest), "{:?}", ann.events);
    let slot = ann.sim.bag.slots.iter().position(|s| s.as_ref().is_some_and(|s| s.item == "resin")).unwrap();
    ann.sim.stow(slot);
    ann.run(IDLE, 0.3);
    assert_eq!(ann.sim.slot(SLOTS), Some(&Stack { item: "resin".into(), n: 10 }));
    ann.sim.close_chest();
    ann.run(IDLE, 0.3);
    assert!(ann.sim.chest.is_none() && server.host().sim.others[0].chest.is_none());
}

#[test]
fn a_restart_is_only_a_pause() {
    let mut server = Server::quiet();
    let port: u16 = server.address.rsplit_once(':').unwrap().1.parse().unwrap();
    let mut ann = Player::join(&server.address, "Eve");
    server.host().sim.others[0].bag.add(&content(), "resin", 3);
    ann.run(AHEAD, 0.6);
    ann.run(IDLE, 0.3);
    let at = ann.sim.player.pos;
    server.halt();
    let file = scratch("restart").join("world.json");
    openheim_core::save::store(&server.host().sim, &file).unwrap();
    drop(server);
    ann.run(AHEAD, 0.5);
    assert_eq!(ann.link.state, State::Waiting { restarting: true });
    let server = Server::start(openheim_core::save::load(&file, content()).unwrap().unwrap(), port, content_dir(), "", 10);
    ann.until(|p| p.worlds == 2 && p.sim.bag.count("resin") == 3);
    ann.run(IDLE, 0.2);
    assert_eq!((&ann.link.state, server.host().players()), (&State::Playing, 1));
    assert!(ann.sim.player.pos.distance(at) < 0.1, "{} {at}", ann.sim.player.pos);
}

#[test]
fn changed_content_reaches_players_while_they_play() {
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() { let e = e.unwrap(); let t = to.join(e.file_name()); if e.path().is_dir() { copy(&e.path(), &t); } else { std::fs::copy(e.path(), t).unwrap(); } }
    }
    let dir = scratch("content");
    copy(&content_dir(), &dir);
    let edit = |stack: u32| {
        let f = dir.join("items.json");
        let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        v["wood"]["stack"] = stack.into();
        std::fs::write(f, v.to_string()).unwrap();
    };
    edit(77);
    let mut sim = Sim::new(20261, Arc::new(Content::load(&dir).unwrap()));
    sim.spawning = false;
    let server = Server::start(sim, 0, dir.clone(), "", 10);
    let mut ann = Player::join(&server.address, "Cat");
    assert_eq!((ann.contents, ann.sim.content.items["wood"].stack), (1, 77), "fetched on joining");
    std::thread::sleep(Duration::from_millis(1100)); // coarse file clocks
    edit(88);
    ann.until(|p| p.contents == 2);
    ann.run(AHEAD, 0.3);
    assert_eq!((ann.sim.content.items["wood"].stack, ann.worlds, &ann.link.state), (88, 1, &State::Playing), "without joining again");
}

#[test]
fn the_door_is_guarded() {
    let mut sim = Sim::new(20261, content());
    sim.spawning = false;
    let server = Server::start(sim, 0, content_dir(), "sesame", 1);
    let print = files::fingerprint(&content_dir()).unwrap();
    let info = ask(&server.address).unwrap();
    assert_eq!((info.name.as_str(), info.players, info.most, info.locked), ("Test", 0, 1, true));
    let enter = |password: &str, key: &str| {
        let (mut link, mut sim, start) = (Link::new(&server.address, key, "X", password, print), Sim::new(1, content()), Instant::now());
        while link.state == State::Dialing && start.elapsed().as_secs() < 10 { let _ = link.next(&mut sim); std::thread::sleep(Duration::from_millis(5)); }
        link
    };
    assert_eq!(enter("wrong", "key-0123456789-a").state, State::Refused(Why::WrongPassword));
    let first = enter("sesame", "key-0123456789-a");
    assert_eq!(first.state, State::Playing);
    assert_eq!(enter("sesame", "key-0123456789-b").state, State::Refused(Why::Full));
    // The same player from a second window takes over instead of being locked out.
    assert_eq!(enter("sesame", "key-0123456789-a").state, State::Playing);
    // Noise, silence and absurd lengths do no harm.
    for noise in [&b"GET / HTTP/1.1\r\n\r\n"[..], b"OPNH\x04\0\0\0\xff\xff\xff\xff", b"OPNH\x04\0\0\0\x02\0\0\0\x09\x09", b"OPNH\x63\0\0\0"] { TcpStream::connect(&server.address).unwrap().write_all(noise).unwrap(); }
    std::thread::sleep(Duration::from_millis(200));
    assert!(ask(&server.address).is_ok());
    assert!(matches!(ask("127.0.0.1:1"), Err(Why::Unreachable(_))));
}

#[test]
fn people_talk_and_admins_keep_order() {
    let desk = scratch("desk");
    std::fs::write(desk.join("admins.txt"), format!("{} Ann\n", mark("Gus-key-0123456789"))).unwrap();
    let mut sim = Sim::new(20261, content());
    sim.spawning = false;
    let server = Server::kept(sim, 0, content_dir(), "", 10, Some(desk));
    let far = slow(&server.address, 40);
    let (mut gus, mut hal, mut ivy) = (Player::join(&server.address, "Gus"), Player::join(&far, "Hal"), Player::join(&server.address, "Ivy"));
    let said = |p: &Player, w: &Word| p.link.words.contains(w);
    let wait = |a: &mut Player, b: &mut Player, c: &mut Player| together(&mut [(a, AHEAD), (b, AHEAD), (c, AHEAD)], 0.4);

    hal.link.say("  안녕\u{202e}\n하세요 ");
    wait(&mut gus, &mut hal, &mut ivy);
    let id = hal.sim.id;
    let hello = Word::Said { id, name: "Hal".into(), text: "안녕하세요".into() };
    assert!(said(&gus, &hello) && said(&hal, &hello) && said(&ivy, &hello), "{:?}", gus.link.words);
    // Only admins may, and nobody may do it to them.
    ivy.link.say("/ban Hal");
    ivy.link.say("/nonsense");
    gus.link.say("/kick gus");
    gus.link.say("/kick Zoe");
    wait(&mut gus, &mut hal, &mut ivy);
    assert_eq!(ivy.link.words[1..], [Word::NotAdmin, Word::Unknown]);
    assert_eq!(gus.link.words[1..], [Word::NotAdmin, Word::Nobody("Zoe".into())]);
    // Shouting is cut short, and said once.
    for _ in 0..40 { ivy.link.say("a"); }
    wait(&mut gus, &mut hal, &mut ivy);
    assert!(gus.link.words.iter().filter(|w| matches!(w, Word::Said { text, .. } if text == "a")).count() <= 5);
    assert_eq!(ivy.link.words.iter().filter(|w| **w == Word::TooFast).count(), 1);

    // Thrown out while running, over a slow line: told why, and not let in again.
    gus.link.say(&format!("/kick #{id}"));
    wait(&mut gus, &mut hal, &mut ivy);
    assert_eq!((&hal.link.state, server.host().players()), (&State::Refused(Why::Kicked), 2));
    assert!(said(&ivy, &Word::Kicked("Hal".into())));
    let enter = |name: &str| {
        let (mut link, mut sim, start) = (Link::new(&server.address, &format!("{name}-key-0123456789"), name, "", files::fingerprint(&content_dir()).unwrap()), Sim::new(1, content()), Instant::now());
        while link.state == State::Dialing && start.elapsed().as_secs() < 10 { let _ = link.next(&mut sim); std::thread::sleep(Duration::from_millis(5)); }
        link.state
    };
    assert_eq!(enter("Hal"), State::Refused(Why::Kicked));
    // Someone who already ran away can still be banned, and forgiven.
    drop(ivy);
    gus.run(IDLE, 0.3);
    gus.link.say("/ban ivy");
    gus.run(IDLE, 0.3);
    assert!(said(&gus, &Word::Banned("Ivy".into())), "{:?}", gus.link.words);
    assert_eq!(enter("Ivy"), State::Refused(Why::Banned));
    gus.run(IDLE, 2.0); // catch a breath
    gus.link.say("/unban Ivy");
    gus.run(IDLE, 0.3);
    assert_eq!(enter("Ivy"), State::Playing);
}

#[test]
fn builders_decide_who_helps() {
    let server = Server::quiet();
    let (mut lea, mut max) = (Player::join(&server.address, "Lea"), Player::join(&server.address, "Max"));
    let c = content();
    let ring = Vec3::from(lea.sim.terrain.ring.map(|v| v as f32));
    {
        let mut h = server.host();
        let land = h.sim.terrain.clone();
        let ground = move |p: Vec3| land.ground_at(f64::from(p.x), f64::from(p.z)) as f32;
        let id = h.sim.building.place(&c, &ground, "bench", Vec3::new(ring.x + 2.0, ground(ring + Vec3::X * 2.0), ring.z), 0.0).unwrap();
        h.sim.building.get_mut(id).unwrap().owner = "Lea-key-0123456789".into();
        for s in &mut h.sim.others { s.player.pos = Vec3::new(ring.x, ground(ring), ring.z); for (item, n) in [("hammer", 1), ("wood", 50)] { s.bag.add(&c, item, n); } }
    }
    let refused = |p: &mut Player| {
        p.sim.use_slot(0);
        p.sim.build.kind = "floor".into();
        let aim = Some((p.sim.player.pos + Vec3::Y * 1.8, Vec3::new(-3.0, -1.8, 0.0).normalize()));
        p.run(Input { aim, ..IDLE }, 0.3);
        p.sim.build.ghost.as_ref().expect("a ghost").refusal.clone()
    };
    together(&mut [(&mut lea, IDLE), (&mut max, IDLE)], 0.5);
    assert_eq!((refused(&mut lea), refused(&mut max)), (None, Some(Refusal::NotYours)), "shown before trying");
    max.link.say("/who");
    lea.link.say("/trust max");
    together(&mut [(&mut lea, IDLE), (&mut max, IDLE)], 0.5);
    assert_eq!(lea.link.words, [Word::Trusted(vec!["Max".into()])]);
    for w in [Word::Builder(Some("Lea".into())), Word::TrustedBy("Lea".into())] { assert!(max.link.words.contains(&w), "{:?}", max.link.words); }
    assert_eq!(refused(&mut max), None);
    lea.link.say("/untrust Max");
    together(&mut [(&mut lea, IDLE), (&mut max, IDLE)], 0.5);
    assert_eq!(refused(&mut max), Some(Refusal::NotYours));
}

#[test]
fn nobody_borrows_a_name() {
    let server = Server::quiet();
    let _ann = Player::join(&server.address, "Kim");
    let link = Link::new(&server.address, "another-key-0123456789", "kim", "", files::fingerprint(&content_dir()).unwrap());
    let mut other = Player { sim: Sim::new(1, content()), link, events: vec![], contents: 0, worlds: 0, new_content: None, jolt: 0.0, downloads: scratch("down-kim") };
    other.until(|p| p.worlds > 0);
    let names: Vec<String> = server.host().sim.others.iter().map(|s| s.name.clone()).collect();
    assert_eq!(names, ["Kim", "kim 2"]);
}

#[test]
fn nobody_outruns_the_clock() {
    let server = Server::quiet();
    let mut ann = Player::join(&server.address, "Fay");
    let start = server.host().sim.others[0].player.pos;
    // Four times as many seconds as have passed.
    let clock = Instant::now();
    while clock.elapsed().as_secs_f32() < 2.0 { for _ in 0..4 { ann.frame(AHEAD, 0.016); } std::thread::sleep(Duration::from_millis(16)); }
    let far = server.host().sim.others[0].player.pos.distance(start);
    assert!(far < 4.3 * 3.4, "{far} m in two seconds");
}

#[test]
fn holes_trunks_and_travellers_are_shared() {
    let server = Server::quiet();
    let (mut ann, mut bob) = (Player::join(&server.address, "Ann"), Player::join(&server.address, "Bob"));
    let spot = Vec3::new(0.0, 0.0, 13.0);
    {
        let mut h = server.host();
        let (c, y) = (h.sim.content.clone(), h.sim.ground(spot));
        for s in &mut h.sim.others { s.player.pos = spot.with_y(y) + if s.name == "Ann" { Vec3::ZERO } else { Vec3::X * 3.0 }; }
        let ann = h.sim.others.iter_mut().find(|s| s.name == "Ann").unwrap();
        for (item, n) in [("shovel", 1), ("oldcoin", 20)] { ann.bag.add(&c, item, n); }
        h.sim.fell(spot.with_y(y) + Vec3::new(-9.0, 0.0, 6.0), 0.0, "");
        let i = h.sim.spawn_creature("peddler", spot + Vec3::Z * -2.0);
        h.sim.creatures[i].mood_left = 100.0;
    }
    together(&mut [(&mut ann, IDLE), (&mut bob, IDLE)], 0.5);
    let dig = |p: &Player| { let eye = p.sim.player.pos + Vec3::new(0.0, 2.2, -1.0); Input { attack: true, aim: Some((eye, (p.sim.player.pos + Vec3::Z * 1.3 - eye).normalize())), ..IDLE } };
    let input = dig(&ann);
    together(&mut [(&mut ann, input), (&mut bob, IDLE)], 2.5);
    together(&mut [(&mut ann, IDLE), (&mut bob, IDLE)], 1.5);
    let truth = server.host().sim.terrain.changes().len();
    assert!(truth > 0 && ann.sim.bag.count("soil") > 0);
    for p in [&ann, &bob] { assert_eq!((p.sim.terrain.changes().len(), p.sim.logs.len()), (truth, 1)); }
    // Whoever comes later finds the same hole.
    let cat = Player::join(&server.address, "Cat");
    let (mut a, mut b) = (cat.sim.terrain.changes(), server.host().sim.terrain.changes());
    a.sort_unstable(); b.sort_unstable();
    assert_eq!(a, b);
    // Talking and trading go through the server.
    ann.frame(Input { interact: true, ..IDLE }, 0.016);
    together(&mut [(&mut ann, IDLE), (&mut bob, IDLE)], 0.4);
    assert!(ann.sim.talk.is_some() && ann.events.contains(&Event::OpenTalk));
    ann.sim.trade(0);
    together(&mut [(&mut ann, IDLE), (&mut bob, IDLE)], 0.4);
    assert_eq!((ann.sim.bag.count("chart"), ann.sim.bag.count("oldcoin")), (1, 12));
}
