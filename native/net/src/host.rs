//! Runs a world that others play in.
use crate::{Built, Change, FROM_CLIENT, Frame, Info, No, Other, Own, PROTOCOL, Slots, Step, TICK, ToClient, ToServer, Word, World, clean_name, clean_text, desk::{Desk, Person, mark}, files, greet, greeting, pack, receive, web};
use glam::Vec3;
use openheim_core::{building::Piece, content::{Content, stamp}, inventory::HOTBAR, sim::{Drop, Event, Input, Sim}, terrain::PropId, wilds::Log};
use std::{collections::{HashMap, HashSet, VecDeque}, io::{Read, Write}, net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream}, path::PathBuf, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc::{Receiver, SyncSender, TryRecvError, sync_channel}}, time::{Duration, Instant, SystemTime}};

pub struct Config { pub name: String, pub password: String, pub most: u32, pub content_dir: PathBuf, /// Folder of `admins.txt` and `bans.json`.
    pub desk: Option<PathBuf> }

/// Open sockets altogether and from one address, playing or not.
const SOCKETS: usize = 96;
const SOCKETS_EACH: usize = 12;
/// Seconds of a player's own time that may be made up at once after a hiccup.
const CATCH_UP: f32 = 0.6;
/// Metres within which players see creatures, and hear what happens.
const SEEN: f32 = 110.0;
const HEARD: f32 = 70.0;
/// Lines a player may say in one breath, and seconds until they may say one more.
const BREATH: f32 = 5.0;
const PAUSE: f32 = 1.5;

/// A player who passed the door.
struct Guest { key: String, name: String, content: u64, inbox: Receiver<ToServer>, outbox: SyncSender<Arc<Vec<u8>>>, socket: TcpStream, from: IpAddr }
struct Conn { id: u32, guest: Guest, who: Person, breath: f32, hushed: bool, todo: VecDeque<ToServer>, budget: f32, silent: f32, ack: u32, bag: Slots, rights: Option<Vec<u32>>, drops: Vec<Drop>, logs: Vec<Log>, gone: bool }
impl Conn {
    fn tell(&mut self, letter: &Arc<Vec<u8>>) { self.gone |= self.guest.outbox.try_send(letter.clone()).is_err(); }
}
fn word(w: Word) -> Arc<Vec<u8>> { Arc::new(pack(&ToClient::Word(w))) }

pub struct Host {
    pub sim: Sim,
    conns: Vec<Conn>, door: Receiver<Guest>, info: Arc<Mutex<Info>>, address: SocketAddr,
    dir: PathBuf, stamp: Option<SystemTime>, looked: Instant, content: u64, packed: Arc<Vec<u8>>,
    /// What everyone was told about buildings and missing props.
    pieces: HashMap<u32, Built>, builders: HashMap<String, u32>, gone: HashSet<PropId>, stumps: HashSet<PropId>, tick: u32, closed: Arc<AtomicBool>, desk: Desk,
}

/// Counts sockets, and forgets each one when it closes.
#[derive(Default)]
struct Crowd(Mutex<HashMap<IpAddr, usize>>);
struct Ticket(Arc<Crowd>, IpAddr);
impl Crowd {
    fn enter(self: &Arc<Self>, ip: IpAddr) -> Option<Ticket> {
        let mut m = self.0.lock().unwrap();
        if m.values().sum::<usize>() >= SOCKETS || (!ip.is_loopback() && m.get(&ip).is_some_and(|n| *n >= SOCKETS_EACH)) { return None; }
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
fn receive_guest(mut socket: TcpStream, mut ticket: Ticket, door: &SyncSender<Guest>, info: &Mutex<Info>, password: &str) -> std::io::Result<()> {
    socket.set_nodelay(true)?;
    socket.set_read_timeout(Some(Duration::from_secs(5)))?;
    socket.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut first = [0];
    socket.peek(&mut first)?;
    // A browser: its real address is only believed when it comes through a proxy on this machine.
    let browser = first == *b"G";
    if browser && let Some(real) = web::accept(&mut socket)?.filter(|_| ticket.1.is_loopback()) {
        let crowd = ticket.0.clone();
        drop(ticket);
        let Some(t) = crowd.enter(real) else { return Ok(()) };
        ticket = t;
    }
    let (from, line) = (ticket.1, socket);
    let mut socket: Box<dyn Read + Send> = if browser { Box::new(web::FromWeb::new(line.try_clone()?)) } else { Box::new(line.try_clone()?) };
    let mut writer: Box<dyn Write + Send> = if browser { Box::new(web::ToWeb(line.try_clone()?)) } else { Box::new(line.try_clone()?) };
    let theirs = greeting(&mut socket)?;
    greet(&mut writer)?;
    if theirs != PROTOCOL { return Ok(()); }
    let ToServer::Join { key, name, password: given, content } = receive(&mut socket, FROM_CLIENT)? else {
        let answer = info.lock().unwrap().clone();
        return writer.write_all(&pack(&ToClient::Info(answer)));
    };
    if given != password {
        std::thread::sleep(Duration::from_secs(1)); // guessing takes a while
        return writer.write_all(&pack(&ToClient::Refused(No::WrongPassword)));
    }
    if key.len() < 16 || key.len() > 64 { return Ok(()); }
    let (outbox, letters) = sync_channel::<Arc<Vec<u8>>>(600);
    // Bounded: a player who floods the server only slows down their own connection.
    let (forward, inbox) = sync_channel(256);
    let end = line.try_clone()?;
    std::thread::spawn(move || {
        if letters.into_iter().all(|l| writer.write_all(&l).is_ok()) {
            // The last words get lost when a socket closes on somebody who is still talking.
            let _ = end.shutdown(Shutdown::Write);
            std::thread::sleep(Duration::from_secs(1));
        }
        let _ = end.shutdown(Shutdown::Both);
    });
    if door.send(Guest { key, name: clean_name(&name), content, inbox, outbox, socket: line.try_clone()?, from }).is_err() { return Ok(()); }
    line.set_read_timeout(Some(Duration::from_secs(12)))?;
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
/// Builders are told apart by numbers; their keys are nobody's business.
fn told(p: &Piece, builders: &mut HashMap<String, u32>, shared: bool) -> Built {
    let next = builders.len() as u32 + 1;
    let owner = if shared || p.owner.is_empty() { 0 } else if let Some(n) = builders.get(&p.owner) { *n } else { builders.insert(p.owner.clone(), next); next };
    Built { owner, id: p.id, kind: p.kind.clone(), pos: p.pos, yaw: p.yaw, hp: p.hp, support: p.support, open: p.open, born: p.born }
}

impl Host {
    pub fn open(mut sim: Sim, listener: TcpListener, config: Config) -> Result<Self, String> {
        sim.vacant = true;
        let desk = Desk::open(config.desk)?;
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
            let _ = std::thread::Builder::new().spawn(move || { let _ = receive_guest(socket, ticket, &door, &info, &password); });
        });
        let mut builders = HashMap::new();
        let (pieces, gone) = (sim.building.list.iter().map(|p| (p.id, told(p, &mut builders, sim.shared))).collect(), sim.gone.clone());
        let stumps = sim.stumps.clone();
        Ok(Self { stumps, sim, conns: vec![], door, info, address, stamp: stamp(&config.content_dir), dir: config.content_dir, looked: Instant::now(), content, packed: Arc::new(pack(&ToClient::Content(packed))), pieces, builders, gone, tick: 0, closed, desk })
    }
    pub fn address(&self) -> SocketAddr { self.address }
    pub fn players(&self) -> usize { self.conns.len() }
    pub fn content(&self) -> u64 { self.content }

    fn admit(&mut self, guest: Guest) {
        // The same player again: their old connection is dead, even if nobody noticed yet.
        for c in self.conns.iter_mut().filter(|c| c.guest.key == guest.key) { c.gone = true; }
        self.dismiss();
        let mut who = Person { name: guest.name.clone(), mark: mark(&guest.key), address: guest.from };
        if let Some(no) = self.desk.refuses(&who) { println!("{} was turned away: {no:?}", who.name); let _ = guest.outbox.try_send(Arc::new(pack(&ToClient::Refused(no)))); return; }
        // Nobody passes for somebody else who is here.
        let taken = |name: &str| self.conns.iter().any(|c| c.who.name.to_lowercase() == name.to_lowercase());
        if taken(&who.name) { who.name = (2..).map(|n| format!("{} {n}", guest.name)).find(|n| !taken(n)).expect("there are enough numbers"); }
        if self.conns.len() as u32 >= self.info.lock().unwrap().most { let _ = guest.outbox.try_send(Arc::new(pack(&ToClient::Refused(No::Full)))); return; }
        if self.desk.is_admin(&who.mark) { self.sim.stewards.insert(guest.key.clone()); } else { self.sim.stewards.remove(&guest.key); }
        let id = self.sim.join(&guest.key, &who.name);
        let world = World { you: id, name: who.name.clone(), seed: self.sim.seed, pieces: self.pieces.values().cloned().collect(), gone: self.gone.iter().copied().collect(), stumps: self.stumps.iter().copied().collect(), ground: self.sim.terrain.changes() };
        if guest.content != self.content { let _ = guest.outbox.try_send(self.packed.clone()); }
        let _ = guest.outbox.try_send(Arc::new(pack(&ToClient::World(world))));
        println!("{} joined as {id}", who.name);
        self.conns.push(Conn { id, guest, who, breath: BREATH, hushed: false, todo: VecDeque::new(), budget: CATCH_UP, silent: 0.0, ack: 0, bag: vec![], rights: None, drops: vec![], logs: vec![], gone: false });
    }
    /// Seats of closed connections are given up.
    fn dismiss(&mut self) {
        for c in self.conns.extract_if(.., |c| c.gone) {
            println!("{} left", c.who.name);
            self.desk.left(c.who);
            let _ = c.guest.socket.shutdown(Shutdown::Both);
            self.sim.leave(c.id);
        }
    }

    /// Out with them. They are told why before the line is cut.
    fn eject(&mut self, i: usize, no: No) {
        let c = self.conns.remove(i);
        let _ = c.guest.outbox.try_send(Arc::new(pack(&ToClient::Refused(no))));
        self.sim.leave(c.id);
        self.desk.left(c.who);
    }
    fn everyone(&mut self, w: Word) { let w = word(w); for c in &mut self.conns { c.tell(&w); } }
    /// Player number `id` said something.
    fn hear(&mut self, id: u32, text: &str) {
        let Some(i) = self.conns.iter().position(|c| c.id == id) else { return };
        let c = &mut self.conns[i];
        if c.breath < 1.0 { if !std::mem::replace(&mut c.hushed, true) { c.tell(&word(Word::TooFast)); } return; }
        (c.breath, c.hushed) = (c.breath - 1.0, false);
        let text = clean_text(text);
        if text.is_empty() { return; }
        let who = c.who.clone();
        let Some(command) = text.strip_prefix('/') else { return self.everyone(Word::Said { id, name: who.name, text }) };
        let (verb, whom) = command.split_once(' ').map_or((command, ""), |(v, w)| (v, w.trim()));
        let answer = match verb {
            "list" => Some(Word::Here(self.conns.iter().map(|c| (c.id, c.who.name.clone())).collect())),
            "id" => Some(Word::Mark(who.mark)),
            "who" => Some(Word::Builder(self.builder_near(id))),
            "trust" | "untrust" => Some(self.trust(i, whom, verb == "trust")),
            "kick" | "ban" | "unban" | "bans" if !self.desk.is_admin(&who.mark) => Some(Word::NotAdmin),
            "bans" => Some(Word::Bans(self.desk.banned())),
            "unban" if self.desk.unban(whom) => { println!("{} let {whom} back in", who.name); Some(Word::Unbanned(whom.to_owned())) }
            "kick" | "ban" => self.throw_out(&who, whom, verb == "ban"),
            "unban" => Some(Word::Nobody(whom.to_owned())),
            _ => Some(Word::Unknown),
        };
        if let Some(a) = answer { self.conns[i].tell(&word(a)); }
    }
    /// `whom` is a name, or # and a number.
    fn find(&self, whom: &str) -> Option<usize> {
        let number = whom.strip_prefix('#').and_then(|n| n.parse::<u32>().ok());
        self.conns.iter().position(|c| number.map_or_else(|| c.who.name.to_lowercase() == whom.to_lowercase(), |n| c.id == n))
    }
    fn builder_near(&self, id: u32) -> Option<String> {
        let at = self.sim.player_at(self.sim.seat_of(id)?).pos;
        let p = self.sim.building.near(at, 6.0).min_by(|a, b| a.pos.distance_squared(at).total_cmp(&b.pos.distance_squared(at)))?;
        self.sim.name_of(&p.owner).map(str::to_owned)
    }
    /// Player `i` lets somebody change what they built, or no longer does. Without a name it only tells whom they trust.
    fn trust(&mut self, i: usize, whom: &str, yes: bool) -> Word {
        let (key, name) = (self.conns[i].guest.key.clone(), self.conns[i].who.name.clone());
        if yes && !whom.is_empty() {
            let Some(j) = self.find(whom).filter(|j| *j != i) else { return Word::Nobody(whom.to_owned()) };
            let friend = (self.conns[j].guest.key.clone(), self.conns[j].who.name.clone());
            let list = self.sim.trust.entry(key.clone()).or_default();
            list.retain(|(k, _)| *k != friend.0);
            list.push(friend);
            self.conns[j].tell(&word(Word::TrustedBy(name)));
        } else if !whom.is_empty() {
            let now = self.find(whom).map(|j| self.conns[j].guest.key.clone());
            let list = self.sim.trust.entry(key.clone()).or_default();
            let n = list.len();
            // By the name they had back then, or the one they have now.
            list.retain(|(k, name)| name.to_lowercase() != whom.to_lowercase() && Some(k) != now.as_ref());
            if list.len() == n { return Word::Nobody(whom.to_owned()); }
        }
        Word::Trusted(self.sim.trust.get(&key).into_iter().flatten().map(|(_, n)| n.clone()).collect())
    }
    /// `whom` as in `find`. Returns what to tell the admin when nothing came of it.
    fn throw_out(&mut self, by: &Person, whom: &str, ban: bool) -> Option<Word> {
        let here = self.find(whom);
        let Some(target) = here.map(|i| self.conns[i].who.clone()).or_else(|| self.desk.who_left(whom).filter(|_| ban)) else { return Some(Word::Nobody(whom.to_owned())) };
        if self.desk.is_admin(&target.mark) { return Some(Word::NotAdmin); }
        println!("{} {} {}", by.name, if ban { "banned" } else { "kicked" }, target.name);
        if ban { self.desk.ban(&target); } else { self.desk.kick(target.clone()); }
        if let Some(i) = here { self.eject(i, if ban { No::Banned } else { No::Kicked }); }
        self.everyone(if ban { Word::Banned(target.name) } else { Word::Kicked(target.name) });
        None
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
        let mut said = vec![];
        for c in &mut self.conns {
            c.breath = (c.breath + TICK / PAUSE).min(BREATH);
            loop {
                match c.guest.inbox.try_recv() {
                    Ok(ToServer::Say(text)) => said.push((c.id, text)),
                    Ok(m) => { c.silent = 0.0; c.todo.push_back(m); if c.todo.len() > 1000 { c.gone = true; break; } }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => { c.gone = true; break; }
                }
            }
        }
        self.dismiss();
        for (id, text) in said { self.hear(id, &text); }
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
                        ToServer::Ask | ToServer::Join { .. } | ToServer::Say(_) => {}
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
            let t = told(p, &mut self.builders, self.sim.shared);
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
        if self.stumps != self.sim.stumps {
            changes.extend(self.sim.stumps.difference(&self.stumps).map(|id| Change::Stump(*id)));
            changes.extend(self.stumps.difference(&self.sim.stumps).map(|id| Change::Cleared(*id)));
            self.stumps.clone_from(&self.sim.stumps);
        }
        if !self.sim.turned.is_empty() {
            let mut spots = std::mem::take(&mut self.sim.turned);
            spots.sort_unstable();
            spots.dedup();
            changes.push(Change::Ground(spots.into_iter().map(|(x, z)| ((x, z), (self.sim.terrain.raised(f64::from(x), f64::from(z)) * 100.0).round() as i16)).collect()));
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
            let mut rights: Vec<u32> = self.builders.iter().filter(|(key, _)| self.sim.may_change(key, &c.guest.key)).map(|(_, n)| *n).collect();
            rights.sort_unstable();
            let rights = (c.rights.as_ref() != Some(&rights)).then(|| { c.rights = Some(rights.clone()); rights });
            let Some(seat) = self.sim.others.iter_mut().find(|s| s.id == c.id) else { continue };
            let at = seat.player.pos;
            let near = |p: Vec3, r: f32| p.distance(at) < r;
            let bag = (c.bag != seat.bag.slots).then(|| { c.bag.clone_from(&seat.bag.slots); c.bag.clone() });
            let drops: Vec<Drop> = self.sim.drops.iter().filter(|d| near(d.pos, HEARD)).cloned().collect();
            let moved = drops.len() != c.drops.len() || drops.iter().zip(&c.drops).any(|(a, b)| a.pos != b.pos || a.n != b.n || a.item != b.item);
            if moved { c.drops.clone_from(&drops); }
            let logs: Vec<Log> = self.sim.logs.iter().filter(|l| near(l.pos, SEEN)).cloned().collect();
            let rolled = logs.len() != c.logs.len() || logs.iter().zip(&c.logs).any(|(a, b)| a.id != b.id || a.pos != b.pos);
            if rolled { c.logs.clone_from(&logs); }
            let chest = seat.chest.and_then(|id| Some((id, self.sim.building.get(id)?.store.as_ref()?.slots.clone())));
            let frame = Frame {
                tick: self.tick, time: self.sim.time, changes: changes.clone(), drops: moved.then_some(drops), logs: rolled.then_some(logs),
                own: Own { ack: c.ack, player: seat.player.clone(), asleep: seat.asleep, chest, bag, rights, events: std::mem::take(&mut seat.events), talk: seat.talk, mark: seat.mark },
                others: everyone.iter().filter(|o| o.id != c.id).cloned().collect(),
                creatures: self.sim.creatures.iter().filter(|x| near(x.pos, SEEN)).cloned().collect(),
                rings: self.sim.rings.clone(),
                arrows: self.sim.arrows.iter().filter(|a| near(a.pos, SEEN)).cloned().collect(),
                falling: self.sim.falling.iter().filter(|f| near(f.prop.pos, SEEN)).cloned().collect(),
                // The bell carries across the island.
                events: events.iter().filter(|e| e.place().is_none_or(|p| near(p, if matches!(e, Event::Bell { .. }) { 400.0 } else if matches!(e, Event::Blast { .. }) { 180.0 } else { HEARD }))).cloned().collect(),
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
