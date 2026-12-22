//! Runs a world that others play in.
use crate::{Built, Change, FROM_CLIENT, Frame, Info, No, Other, Own, PROTOCOL, Slots, Step, TICK, ToClient, ToServer, World, clean_name, files, greet, greeting, pack, receive};
use glam::Vec3;
use openheim_core::{building::Piece, content::{Content, stamp}, inventory::HOTBAR, sim::{Drop, Event, Input, Sim}, terrain::PropId};
use std::{collections::{HashMap, HashSet, VecDeque}, io::Write, net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream}, path::PathBuf, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc::{Receiver, SyncSender, TryRecvError, sync_channel}}, time::{Duration, Instant, SystemTime}};

pub struct Config { pub name: String, pub password: String, pub most: u32, pub content_dir: PathBuf }

/// Open sockets altogether and from one address, playing or not.
const SOCKETS: usize = 96;
const SOCKETS_EACH: usize = 12;
/// Seconds of a player's own time that may be made up at once after a hiccup.
const CATCH_UP: f32 = 0.6;
/// Metres within which players see creatures, and hear what happens.
const SEEN: f32 = 110.0;
const HEARD: f32 = 70.0;

/// A player who passed the door.
struct Guest { key: String, name: String, content: u64, inbox: Receiver<ToServer>, outbox: SyncSender<Arc<Vec<u8>>>, socket: TcpStream }
struct Conn { id: u32, guest: Guest, todo: VecDeque<ToServer>, budget: f32, silent: f32, ack: u32, bag: Slots, drops: Vec<Drop>, gone: bool }

pub struct Host {
    pub sim: Sim,
    conns: Vec<Conn>, door: Receiver<Guest>, info: Arc<Mutex<Info>>, address: SocketAddr,
    dir: PathBuf, stamp: Option<SystemTime>, looked: Instant, content: u64, packed: Arc<Vec<u8>>,
    /// What everyone was told about buildings and missing props.
    pieces: HashMap<u32, Built>, gone: HashSet<PropId>, tick: u32, closed: Arc<AtomicBool>,
}

/// Counts sockets, and forgets each one when it closes.
#[derive(Default)]
struct Crowd(Mutex<HashMap<IpAddr, usize>>);
struct Ticket(Arc<Crowd>, IpAddr);
impl Crowd {
    fn enter(self: &Arc<Self>, ip: IpAddr) -> Option<Ticket> {
        let mut m = self.0.lock().unwrap();
        if m.values().sum::<usize>() >= SOCKETS || m.get(&ip).is_some_and(|n| *n >= SOCKETS_EACH) { return None; }
        *m.entry(ip).or_default() += 1;
        Some(Ticket(self.clone(), ip))
    }
}
impl std::ops::Drop for Ticket {
    fn drop(&mut self) {
        let mut m = self.0.0.lock().unwrap();
        if let Some(n) = m.get_mut(&self.1) { *n -= 1; if *n == 0 { m.remove(&self.1); } }
    }
}

/// First words with whoever connects. Players go on to `door`; this thread then passes on what they send.
fn receive_guest(mut socket: TcpStream, door: &SyncSender<Guest>, info: &Mutex<Info>, password: &str) -> std::io::Result<()> {
    socket.set_nodelay(true)?;
    socket.set_read_timeout(Some(Duration::from_secs(5)))?;
    socket.set_write_timeout(Some(Duration::from_secs(10)))?;
    let theirs = greeting(&mut socket)?;
    greet(&mut socket)?;
    if theirs != PROTOCOL { return Ok(()); }
    let ToServer::Join { key, name, password: given, content } = receive(&mut socket, FROM_CLIENT)? else {
        let answer = info.lock().unwrap().clone();
        return socket.write_all(&pack(&ToClient::Info(answer)));
    };
    if given != password {
        std::thread::sleep(Duration::from_secs(1)); // guessing takes a while
        return socket.write_all(&pack(&ToClient::Refused(No::WrongPassword)));
    }
    if key.len() < 16 || key.len() > 64 { return Ok(()); }
    let (outbox, letters) = sync_channel::<Arc<Vec<u8>>>(600);
    // Bounded: a player who floods the server only slows down their own connection.
    let (forward, inbox) = sync_channel(256);
    let mut writer = socket.try_clone()?;
    std::thread::spawn(move || {
        for l in letters { if writer.write_all(&l).is_err() { break; } }
        let _ = writer.shutdown(Shutdown::Both);
    });
    if door.send(Guest { key, name: clean_name(&name), content, inbox, outbox, socket: socket.try_clone()? }).is_err() { return Ok(()); }
    socket.set_read_timeout(Some(Duration::from_secs(12)))?;
    let mut socket = std::io::BufReader::new(socket);
    while forward.send(receive(&mut socket, FROM_CLIENT)?).is_ok() {}
    Ok(())
}

/// Nothing a client sends is believed: numbers must be sane and the aim must start near the player.
fn sane(step: Step, at: Vec3) -> Step {
    let Step { seq, dt, mut input, glide, selected } = step;
    if !input.walk.is_finite() || !input.cam_yaw.is_finite() { input = Input::default(); }
    input.cam_yaw %= std::f32::consts::TAU;
    input.aim = input.aim.and_then(|(eye, dir)| Some((eye, dir.try_normalize()?))).filter(|(eye, _)| eye.is_finite() && eye.distance(at) < 16.0);
    Step { seq, dt: if dt.is_finite() { dt.clamp(1e-4, 0.05) } else { 1e-4 }, input, glide, selected: selected.min(HOTBAR as u8 - 1) }
}
fn told(p: &Piece) -> Built { Built { id: p.id, kind: p.kind.clone(), pos: p.pos, yaw: p.yaw, hp: p.hp, support: p.support, open: p.open } }

impl Host {
    pub fn open(mut sim: Sim, listener: TcpListener, config: Config) -> Result<Self, String> {
        sim.vacant = true;
        let (content, packed) = files::pack(&config.content_dir)?;
        let info = Arc::new(Mutex::new(Info { name: config.name, players: 0, most: config.most, locked: !config.password.is_empty() }));
        let (door_in, door) = sync_channel(16);
        let address = listener.local_addr().map_err(|e| e.to_string())?;
        let (shared, password, crowd) = (info.clone(), Arc::new(config.password), Arc::new(Crowd::default()));
        let closed = Arc::new(AtomicBool::new(false));
        let done = closed.clone();
        std::thread::spawn(move || for socket in listener.incoming() {
            if done.load(Ordering::SeqCst) { return; }
            let Ok(socket) = socket else { std::thread::sleep(Duration::from_millis(50)); continue };
            let Some(ticket) = socket.peer_addr().ok().and_then(|a| crowd.enter(a.ip())) else { continue };
            let (door, info, password) = (door_in.clone(), shared.clone(), password.clone());
            // Out of threads: turn this one away and carry on.
            let _ = std::thread::Builder::new().spawn(move || { let _ticket = ticket; let _ = receive_guest(socket, &door, &info, &password); });
        });
        let (pieces, gone) = (sim.building.list.iter().map(|p| (p.id, told(p))).collect(), sim.gone.clone());
        Ok(Self { sim, conns: vec![], door, info, address, stamp: stamp(&config.content_dir), dir: config.content_dir, looked: Instant::now(), content, packed: Arc::new(pack(&ToClient::Content(packed))), pieces, gone, tick: 0, closed })
    }
    pub fn address(&self) -> SocketAddr { self.address }
    pub fn players(&self) -> usize { self.conns.len() }
    pub fn content(&self) -> u64 { self.content }

    fn admit(&mut self, guest: Guest) {
        // The same player again: their old connection is dead, even if nobody noticed yet.
        for c in self.conns.iter_mut().filter(|c| c.guest.key == guest.key) { c.gone = true; }
        self.dismiss();
        if self.conns.len() as u32 >= self.info.lock().unwrap().most { let _ = guest.outbox.try_send(Arc::new(pack(&ToClient::Refused(No::Full)))); return; }
        let id = self.sim.join(&guest.key, &guest.name);
        let world = World { you: id, seed: self.sim.seed, pieces: self.pieces.values().cloned().collect(), gone: self.gone.iter().copied().collect() };
        if guest.content != self.content { let _ = guest.outbox.try_send(self.packed.clone()); }
        let _ = guest.outbox.try_send(Arc::new(pack(&ToClient::World(world))));
        println!("{} joined as {id}", guest.name);
        self.conns.push(Conn { id, guest, todo: VecDeque::new(), budget: CATCH_UP, silent: 0.0, ack: 0, bag: vec![], drops: vec![], gone: false });
    }
    /// Seats of closed connections are given up.
    fn dismiss(&mut self) {
        for c in self.conns.extract_if(.., |c| c.gone) {
            println!("{} left", c.guest.name);
            let _ = c.guest.socket.shutdown(Shutdown::Both);
            self.sim.leave(c.id);
        }
    }

    /// Edited content reaches everyone without a break. Broken content is reported and the old one stays.
    fn refresh(&mut self) {
        if self.looked.elapsed() < Duration::from_secs(1) { return; }
        self.looked = Instant::now();
        let now = stamp(&self.dir);
        if now == self.stamp { return; }
        self.stamp = now;
        match Content::load(&self.dir).and_then(|c| Ok((c, files::pack(&self.dir)?))) {
            Ok((_, (hash, _))) if hash == self.content => {}
            Ok((content, (hash, packed))) => {
                self.sim.reload(Arc::new(content));
                self.content = hash;
                self.packed = Arc::new(pack(&ToClient::Content(packed)));
                for c in &mut self.conns { c.gone |= c.guest.outbox.try_send(self.packed.clone()).is_err(); }
                println!("content updated to {hash:016x}");
            }
            Err(e) => eprintln!("content not updated: {e}"),
        }
    }

    /// Advance the world by `TICK` and tell everyone.
    pub fn tick(&mut self) {
        self.refresh();
        while let Ok(guest) = self.door.try_recv() { self.admit(guest); }
        for c in &mut self.conns {
            loop {
                match c.guest.inbox.try_recv() {
                    Ok(m) => { c.silent = 0.0; c.todo.push_back(m); if c.todo.len() > 1000 { c.gone = true; break; } }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => { c.gone = true; break; }
                }
            }
        }
        self.dismiss();
        self.info.lock().unwrap().players = self.conns.len() as u32;
        // An empty world waits.
        if self.conns.is_empty() { self.sim.events.clear(); return; }

        for c in &mut self.conns {
            let Some(seat) = self.sim.seat_of(c.id) else { c.gone = true; continue };
            c.budget = (c.budget + TICK * 1.05).min(CATCH_UP); // a little extra, or a backlog would stay for ever
            c.silent += TICK;
            let queued: f32 = c.todo.iter().filter_map(|m| if let ToServer::Steps(s) = m { Some(s) } else { None }).flatten().map(|s| if s.dt.is_finite() { s.dt.clamp(0.0, 0.05) } else { 0.0 }).sum();
            // More time than has passed: the surplus is acknowledged but not played.
            let mut surplus = (queued - CATCH_UP * 2.0).max(0.0);
            self.sim.seated(seat, |s| {
                while c.budget > 0.0 && let Some(m) = c.todo.pop_front() {
                    match m {
                        ToServer::Steps(steps) => for step in steps {
                            let step = sane(step, s.player.pos);
                            c.ack = step.seq;
                            if surplus > 0.0 { surplus -= step.dt; continue; }
                            c.budget -= step.dt;
                            s.selected = usize::from(step.selected);
                            s.glide_held = step.glide;
                            if s.player.hp > 0.0 { s.act(step.input, step.dt); }
                        },
                        ToServer::Do(r) => s.request(&r),
                        ToServer::Build { kind, yaw } => if s.content.pieces.contains_key(&kind) && yaw.is_finite() { (s.build.kind, s.build.yaw) = (kind, yaw); },
                        ToServer::Ask | ToServer::Join { .. } => {}
                    }
                }
                // Whoever says nothing for a while still falls and rests.
                if c.silent > 0.5 && s.player.hp > 0.0 { s.act(Input::default(), TICK); }
            });
        }
        self.sim.advance(TICK);
        self.tick += 1;
        self.send();
    }

    fn send(&mut self) {
        let mut changes = vec![];
        for p in &self.sim.building.list {
            let t = told(p);
            if self.pieces.get(&p.id) != Some(&t) { changes.push(Change::Piece(t.clone())); self.pieces.insert(p.id, t); }
        }
        if self.pieces.len() > self.sim.building.list.len() {
            let here: HashSet<u32> = self.sim.building.list.iter().map(|p| p.id).collect();
            self.pieces.retain(|id, _| { let keep = here.contains(id); if !keep { changes.push(Change::Lost(*id)); } keep });
        }
        if self.gone != self.sim.gone {
            changes.extend(self.sim.gone.difference(&self.gone).map(|id| Change::Gone(*id)));
            changes.extend(self.gone.difference(&self.sim.gone).map(|id| Change::Regrown(*id)));
            self.gone.clone_from(&self.sim.gone);
        }
        let events = std::mem::take(&mut self.sim.events);
        let content = self.sim.content.clone();
        let everyone: Vec<Other> = self.sim.others.iter().map(|s| {
            let def = |i: &str| content.items.get(i);
            let held = s.bag.slots[s.selected].as_ref().map(|s| &s.item).filter(|i| def(i).is_some_and(|d| d.equip.as_deref() == Some("hand")));
            let shield = s.bag.slots.iter().flatten().filter_map(|s| Some((def(&s.item)?.block?, &s.item))).max_by(|a, b| a.0.total_cmp(&b.0)).map(|s| s.1);
            Other { id: s.id, name: s.name.clone(), player: s.player.clone(), held: held.cloned(), shield: shield.cloned() }
        }).collect();
        for c in &mut self.conns {
            let Some(seat) = self.sim.others.iter_mut().find(|s| s.id == c.id) else { continue };
            let at = seat.player.pos;
            let near = |p: Vec3, r: f32| p.distance(at) < r;
            let bag = (c.bag != seat.bag.slots).then(|| { c.bag.clone_from(&seat.bag.slots); c.bag.clone() });
            let drops: Vec<Drop> = self.sim.drops.iter().filter(|d| near(d.pos, HEARD)).cloned().collect();
            let moved = drops.len() != c.drops.len() || drops.iter().zip(&c.drops).any(|(a, b)| a.pos != b.pos || a.n != b.n || a.item != b.item);
            if moved { c.drops.clone_from(&drops); }
            let chest = seat.chest.and_then(|id| Some((id, self.sim.building.get(id)?.store.as_ref()?.slots.clone())));
            let frame = Frame {
                tick: self.tick, time: self.sim.time, changes: changes.clone(), drops: moved.then_some(drops),
                own: Own { ack: c.ack, player: seat.player.clone(), asleep: seat.asleep, chest, bag, events: std::mem::take(&mut seat.events) },
                others: everyone.iter().filter(|o| o.id != c.id).cloned().collect(),
                creatures: self.sim.creatures.iter().filter(|x| near(x.pos, SEEN)).cloned().collect(),
                rings: self.sim.rings.clone(),
                arrows: self.sim.arrows.iter().filter(|a| near(a.pos, SEEN)).cloned().collect(),
                falling: self.sim.falling.iter().filter(|f| near(f.prop.pos, SEEN)).cloned().collect(),
                // The bell carries across the island.
                events: events.iter().filter(|e| e.place().is_none_or(|p| near(p, if matches!(e, Event::Bell { .. }) { 400.0 } else { HEARD }))).cloned().collect(),
            };
            // Someone whose connection is many seconds behind starts afresh.
            c.gone |= c.guest.outbox.try_send(Arc::new(pack(&ToClient::Frame(Box::new(frame))))).is_err();
        }
    }

    /// Say goodbye. Players come back by themselves once the server runs again.
    pub fn close(&mut self) {
        self.closed.store(true, Ordering::SeqCst);
        // Knock on our own door, so that whoever waits there looks up and leaves.
        let _ = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], self.address.port())), Duration::from_millis(500));
        let bye = Arc::new(pack(&ToClient::Restarting));
        for c in &mut self.conns { let _ = c.guest.outbox.try_send(bye.clone()); }
        std::thread::sleep(Duration::from_millis(300));
        for c in &mut self.conns { c.gone = true; }
        self.dismiss();
    }
}
