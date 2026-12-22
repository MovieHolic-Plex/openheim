//! Joins a world that runs elsewhere and keeps a mirror of it.
//! The player's own steps are predicted at once and corrected when the host answers; everyone else is shown a moment late, between two known frames.
use crate::{Built, Change, FROM_SERVER, Frame, Info, No, Other, Own, PROTOCOL, Slots, Step, TICK, ToClient, ToServer, Word, World, greet, greeting, pack, receive, with_port};
use glam::Vec3;
use openheim_core::{content::Content, creatures::{Creature, RING_SPEED}, inventory::{Inventory, SLOTS, Stack}, math::angle_diff, sim::{Drop, Event, Falling, Input, Player, Sim}};
use std::{collections::VecDeque, io::{BufReader, Write}, net::{Shutdown, TcpStream, ToSocketAddrs}, sync::{Arc, mpsc::{Receiver, Sender, SyncSender, channel, sync_channel}}, time::{Duration, Instant}};

/// How far behind the host the others are shown, in seconds. Covers uneven arrival.
const DELAY: f64 = 0.1;
const RETRY: Duration = Duration::from_millis(1500);
/// Corrections larger than this are shown as a jump.
const JUMP: f32 = 2.5;

#[derive(Clone, Debug, PartialEq)]
pub enum Why { Unreachable(String), /// The server speaks this protocol, not ours.
    Version(u32), Full, WrongPassword, Kicked, Banned }
#[derive(Clone, Debug, PartialEq)]
pub enum State { Dialing, Playing, /// The connection broke; it is tried again until it works.
    Waiting { restarting: bool }, /// Trying again would not help.
    Refused(Why) }
/// What the game has to do before `next` is called again.
pub enum News { /// Unpack with `files::unpack` and load; the server's rules and models replace ours.
    Content(Vec<u8>), /// Make a mirror of this world with `mirror`.
    World(World) }

enum Post { Open(Sender<Vec<u8>>), Got(ToClient), End(Why) }

pub struct Link {
    pub address: String, pub state: State, /// Seconds between a step and the host's answer to it.
    pub ping: f32,
    key: String, name: String, password: String, /// Fingerprint of the content in use.
    pub content: u64, /// What was said since somebody last looked; take it out.
    pub words: Vec<Word>,
    /// The name others see.
    called: String,
    post: Receiver<Post>, out: Option<Sender<Vec<u8>>>, played: bool, restarting: bool, retry: Instant, heard: Instant,
    seq: u32, pending: VecDeque<Step>, unsent: Vec<Step>, since: f32, sent: VecDeque<(u32, Instant)>, own: Option<Own>, bag: Slots, build: (String, f32),
    /// Distance between where the player is and where they are shown, shrinking to nothing; `shown` is the part now included in `sim.player.pos`.
    drift: Vec3, shown: Vec3, /// Has the host told us where we are since we joined?
    placed: bool,
    frames: VecDeque<Frame>, clock: Option<f64>, falling: Vec<Falling>, falling_age: f32, drops: Vec<Drop>,
}

fn dial(address: &str, hello: ToServer) -> Receiver<Post> {
    let (tell, post) = sync_channel(4000);
    let address = with_port(address);
    std::thread::spawn(move || { let why = talk(&address, &hello, &tell).err().unwrap_or(Why::Unreachable("closed".into())); let _ = tell.send(Post::End(why)); });
    post
}
fn open(address: &str) -> Result<TcpStream, Why> {
    let lost = |e: std::io::Error| Why::Unreachable(e.to_string());
    let mut last = Why::Unreachable("no such address".into());
    for a in address.to_socket_addrs().map_err(lost)? {
        match TcpStream::connect_timeout(&a, Duration::from_secs(5)) {
            Ok(mut s) => {
                s.set_nodelay(true).and_then(|()| s.set_read_timeout(Some(Duration::from_secs(8)))).and_then(|()| s.set_write_timeout(Some(Duration::from_secs(8)))).and_then(|()| greet(&mut s)).map_err(lost)?;
                let theirs = greeting(&mut s).map_err(lost)?;
                return if theirs == PROTOCOL { Ok(s) } else { Err(Why::Version(theirs)) };
            }
            Err(e) => last = lost(e),
        }
    }
    Err(last)
}
fn talk(address: &str, hello: &ToServer, tell: &SyncSender<Post>) -> Result<(), Why> {
    let lost = |e: std::io::Error| Why::Unreachable(e.to_string());
    let mut socket = open(address)?;
    socket.write_all(&pack(hello)).map_err(lost)?;
    let (out, letters) = channel::<Vec<u8>>();
    let mut writer = socket.try_clone().map_err(lost)?;
    // Ends, and hangs up, when the link is dropped.
    std::thread::spawn(move || { for l in letters { if writer.write_all(&l).is_err() { break; } } let _ = writer.shutdown(Shutdown::Both); });
    if tell.send(Post::Open(out)).is_err() { return Ok(()); }
    let mut socket = BufReader::new(socket);
    while tell.send(Post::Got(receive(&mut socket, FROM_SERVER).map_err(lost)?)).is_ok() {}
    Ok(())
}
/// Ask a server how it is doing without joining.
pub fn ask(address: &str) -> Result<Info, Why> {
    let lost = |e: std::io::Error| Why::Unreachable(e.to_string());
    let mut s = open(&with_port(address))?;
    s.write_all(&pack(&ToServer::Ask)).map_err(lost)?;
    match receive(&mut s, 4096).map_err(lost)? { ToClient::Info(i) => Ok(i), _ => Err(Why::Unreachable("an odd answer".into())) }
}

fn owner(number: u32) -> String { if number == 0 { String::new() } else { number.to_string() } }
fn build(sim: &mut Sim, b: &Built) { let content = sim.content.clone(); if let Some(p) = sim.building.put(&content, b.id, &b.kind, b.pos, b.yaw) { (p.hp, p.support, p.open) = (b.hp, b.support, b.open); p.owner = owner(b.owner); } }
pub fn mirror(world: &World, content: Arc<Content>) -> Sim {
    let mut sim = Sim::mirror(world.seed, content, world.you);
    for p in &world.pieces { build(&mut sim, p); }
    sim.gone = world.gone.iter().copied().collect();
    sim
}

/// Slots without items this content does not know.
fn slots(content: &Content, slots: &Slots, len: usize) -> Inventory {
    let mut s: Vec<Option<Stack>> = slots.iter().map(|s| s.clone().filter(|s| content.items.contains_key(&s.item))).collect();
    s.resize(len, None);
    Inventory { slots: s }
}
/// Does this content know everything the event names?
fn makes_sense(content: &Content, e: &Event) -> bool { match e { Event::Picked { item, .. } | Event::Crafted { item } => content.items.contains_key(item), _ => true } }

fn mix(a: f32, b: f32, k: f32) -> f32 { a + (b - a) * k }
fn turn(a: f32, b: f32, k: f32) -> f32 { a + angle_diff(a, b) * k }
fn place(a: Vec3, b: Vec3, k: f32) -> Vec3 { if a.distance(b) > 6.0 { b } else { a.lerp(b, k) } }
fn between(a: &Creature, b: &Creature, k: f32) -> Creature {
    Creature { pos: place(a.pos, b.pos, k), yaw: turn(a.yaw, b.yaw, k), pace: mix(a.pace, b.pace, k), gait: mix(a.gait, b.gait, k), wind: if b.wind < a.wind { a.wind } else { mix(a.wind, b.wind, k) }, strike: mix(a.strike, b.strike, k), flash: b.flash, stun: b.stun, dying: mix(a.dying, b.dying, k), hp: b.hp, ..a.clone() }
}
fn walk(a: &Player, b: &Player, k: f32) -> Player {
    let mut p = a.clone();
    (p.pos, p.vel, p.yaw) = (place(a.pos, b.pos, k), a.vel.lerp(b.vel, k), turn(a.yaw, b.yaw, k));
    (p.pace, p.gait, p.draw, p.dodge) = (mix(a.pace, b.pace, k), mix(a.gait, b.gait, k), mix(a.draw, b.draw, k), mix(a.dodge, b.dodge, k));
    if let (Some(s), Some(n)) = (&mut p.swing, &b.swing) && n.combo == s.combo && n.t > s.t { s.t = mix(s.t, n.t, k); }
    p
}

impl Link {
    /// Start connecting. `key` recognises the player when they come back; it is a secret between them and the server.
    pub fn new(address: &str, key: &str, name: &str, password: &str, content: u64) -> Self {
        let hello = ToServer::Join { key: key.into(), name: name.into(), password: password.into(), content };
        Self {
            address: address.into(), state: State::Dialing, ping: 0.0, key: key.into(), name: name.into(), password: password.into(), content, words: vec![], called: name.into(),
            post: dial(address, hello), out: None, played: false, restarting: false, retry: Instant::now(), heard: Instant::now(),
            seq: 0, pending: VecDeque::new(), unsent: vec![], since: 0.0, sent: VecDeque::new(), own: None, bag: vec![], build: (String::new(), 0.0), drift: Vec3::ZERO, shown: Vec3::ZERO, placed: false,
            frames: VecDeque::new(), clock: None, falling: vec![], falling_age: 0.0, drops: vec![],
        }
    }
    fn redial(&mut self) {
        self.post = dial(&self.address, ToServer::Join { key: self.key.clone(), name: self.name.clone(), password: self.password.clone(), content: self.content });
        self.heard = Instant::now();
        self.retry = Instant::now() + Duration::from_secs(3600); // set again when this attempt ends
    }
    fn send(&mut self, m: &ToServer) { if let Some(o) = &self.out { let _ = o.send(pack(m)); } }
    /// Say something to everyone, or give a command.
    pub fn say(&mut self, text: &str) { if self.state == State::Playing { self.send(&ToServer::Say(text.to_owned())); } }
    fn lose(&mut self) { self.out = None; self.state = State::Waiting { restarting: self.restarting }; self.retry = Instant::now() + RETRY; }

    /// Take in what arrived. Call until it returns nothing; act on what it returns first.
    pub fn next(&mut self, sim: &mut Sim) -> Option<News> {
        while let Ok(post) = self.post.try_recv() {
            self.heard = Instant::now();
            match post {
                Post::Open(out) => self.out = Some(out),
                Post::Got(ToClient::Content(packed)) => { self.frames.clear(); return Some(News::Content(packed)); }
                Post::Got(ToClient::World(w)) => {
                    (self.state, self.played, self.restarting, self.placed) = (State::Playing, true, false, false);
                    self.pending.clear(); self.unsent.clear(); self.sent.clear(); self.frames.clear(); self.falling.clear(); self.drops.clear();
                    (self.own, self.clock, self.drift, self.shown, self.build) = (None, None, Vec3::ZERO, Vec3::ZERO, (String::new(), 0.0));
                    self.called.clone_from(&w.name);
                    return Some(News::World(w));
                }
                Post::Got(ToClient::Frame(f)) => if self.state == State::Playing { self.take(sim, *f); },
                Post::Got(ToClient::Restarting) => self.restarting = true,
                // Being full can pass; a wrong password cannot.
                Post::Got(ToClient::Refused(No::Full)) if self.played => {}
                Post::Got(ToClient::Refused(no)) => self.state = State::Refused(match no { No::Full => Why::Full, No::WrongPassword => Why::WrongPassword, No::Kicked => Why::Kicked, No::Banned => Why::Banned }),
                Post::Got(ToClient::Word(w)) => self.words.push(w),
                Post::Got(ToClient::Info(_)) => {}
                Post::End(why) => {
                    if matches!(self.state, State::Refused(_)) { break; }
                    if matches!(why, Why::Version(_)) || !self.played { self.out = None; self.state = State::Refused(why); } else { self.lose(); }
                }
            }
        }
        if self.state == State::Playing && self.heard.elapsed() > Duration::from_secs(6) { self.lose(); }
        if matches!(self.state, State::Waiting { .. }) && Instant::now() > self.retry { self.redial(); }
        None
    }

    fn take(&mut self, sim: &mut Sim, mut f: Frame) {
        let c = sim.content.clone();
        for change in std::mem::take(&mut f.changes) {
            match change {
                Change::Piece(b) => { let store = sim.building.get_mut(b.id).and_then(|p| p.store.take()); build(sim, &b); if let (Some(s), Some(p)) = (store, sim.building.get_mut(b.id)) { p.store = Some(s); } }
                Change::Lost(id) => sim.building.list.retain(|p| p.id != id),
                Change::Gone(id) => { sim.gone.insert(id); }
                Change::Regrown(id) => { sim.gone.remove(&id); }
            }
        }
        if let Some(d) = f.drops.take() { self.drops = d; }
        (self.falling, self.falling_age) = (std::mem::take(&mut f.falling), 0.0);
        while let Some((_, at)) = self.sent.pop_front_if(|s| s.0 <= f.own.ack) { self.ping += (at.elapsed().as_secs_f32() - self.ping) * 0.1; }
        let mut own = std::mem::replace(&mut f.own, Own { ack: 0, player: sim.player.clone(), asleep: false, chest: None, bag: None, rights: None, events: vec![] });
        // The swing was heard when it was predicted.
        sim.events.extend(own.events.drain(..).filter(|e| *e != Event::Swung && makes_sense(&c, e)));
        if let Some(b) = own.bag.take() { sim.bag = slots(&c, &b, SLOTS); self.bag = b; }
        if let Some(r) = own.rights.take() { sim.rights = Some(r.into_iter().map(owner).collect()); }
        self.own = Some(own);
        self.frames.push_back(f);
        if self.frames.len() > 120 { self.frames.pop_front(); }
    }
    /// After the content changed: show the pack again with what is now known.
    pub fn reloaded(&mut self, sim: &mut Sim) { sim.bag = slots(&sim.content, &self.bag, SLOTS); }

    /// One frame of play. Takes the place of `Sim::step`.
    pub fn step(&mut self, sim: &mut Sim, input: Input, glide: bool, dt: f32) {
        if self.state != State::Playing { return; }
        sim.player.pos -= std::mem::take(&mut self.shown);
        if let Some(own) = self.own.take() { self.settle(sim, own); }

        let asked = sim.requests.as_mut().map(std::mem::take).unwrap_or_default();
        if !asked.is_empty() { self.flush(); for r in asked { self.send(&ToServer::Do(r)); } }
        if (sim.build.kind.as_str(), sim.build.yaw) != (self.build.0.as_str(), self.build.1) { self.build = (sim.build.kind.clone(), sim.build.yaw); self.flush(); self.send(&ToServer::Build { kind: sim.build.kind.clone(), yaw: sim.build.yaw }); }

        self.seq += 1;
        let aimed = input.place || input.dismantle || input.attack || sim.player.draw > 0.0;
        let step = Step { seq: self.seq, dt, input: Input { aim: input.aim.filter(|_| aimed), ..input }, glide, selected: sim.selected as u8 };
        sim.glide_held = glide;
        sim.predict(step.input, dt);
        sim.update_build(&Input { place: false, dismantle: false, ..input });
        self.pending.push_back(step);
        // Unanswered for ten seconds at a hundred frames: the connection is about to be given up anyway.
        if self.pending.len() > 1000 { self.pending.pop_front(); }
        self.unsent.push(step);
        self.since += dt;
        if self.since > 0.015 || input.attack || input.interact || input.dodge || input.jump || input.place { self.flush(); }

        self.drift *= (-dt * 10.0).exp();
        self.shown = self.drift;
        sim.player.pos += self.shown;
        self.show(sim, dt);
    }
    fn flush(&mut self) {
        self.since = 0.0;
        if self.unsent.is_empty() { return; }
        self.sent.push_back((self.seq, Instant::now()));
        let steps = std::mem::take(&mut self.unsent);
        self.send(&ToServer::Steps(steps));
    }

    /// Start from what the host says and walk the steps it has not seen yet once more.
    fn settle(&mut self, sim: &mut Sim, own: Own) {
        let c = sim.content.clone();
        while self.pending.pop_front_if(|s| s.seq <= own.ack).is_some() {}
        let before = sim.player.pos;
        sim.player = own.player;
        sim.player.meals.retain(|m| c.items.get(&m.item).is_some_and(|d| d.food.is_some()));
        let mark = sim.events.len();
        for s in &self.pending { sim.glide_held = s.glide; sim.predict(s.input, s.dt); }
        sim.events.truncate(mark);
        sim.asleep = own.asleep;
        sim.chest = own.chest.map(|(id, store)| { if let Some(p) = sim.building.get_mut(id) { p.store = Some(slots(&c, &store, openheim_core::building::CHEST_SLOTS)); } id });
        self.drift += before - sim.player.pos;
        if !std::mem::replace(&mut self.placed, true) || !self.drift.is_finite() || self.drift.length() > JUMP { self.drift = Vec3::ZERO; }
    }

    /// Place everyone and everything else where they were a moment ago.
    fn show(&mut self, sim: &mut Sim, dt: f32) {
        let at = |f: &Frame| f64::from(f.tick) * f64::from(TICK);
        let Some(newest) = self.frames.back().map(at) else { return };
        let target = newest - DELAY;
        let clock = self.clock.map_or(target, |c| c + f64::from(dt));
        let clock = if (target - clock).abs() > 0.4 { target } else { clock + (target - clock) * f64::from(1.0 - (-dt * 2.0).exp()) };
        self.clock = Some(clock);
        let content = sim.content.clone();
        for f in self.frames.iter_mut().filter(|f| at(f) <= clock) { sim.events.extend(f.events.drain(..).filter(|e| makes_sense(&content, e) && !matches!(e, Event::Arrived(who) if *who == self.called))); }
        while self.frames.get(1).is_some_and(|f| at(f) <= clock) { self.frames.pop_front(); }
        let a = &self.frames[0];
        let b = self.frames.get(1).unwrap_or(a);
        let k = if at(b) > at(a) { ((clock - at(a)) / (at(b) - at(a))).clamp(0.0, 1.0) as f32 } else { 0.0 };
        let since = ((clock - at(a)) as f32).clamp(0.0, 0.2);
        sim.time = if b.time - a.time > 1.0 { b.time } else { mix(a.time, b.time, k) };

        sim.creatures = a.creatures.iter().filter(|c| content.creatures.contains_key(&c.kind)).map(|c| b.creatures.iter().find(|n| n.id == c.id).map_or_else(|| c.clone(), |n| between(c, n, k))).collect();
        sim.rings.clone_from(&a.rings);
        for r in &mut sim.rings { r.r += RING_SPEED * since; }
        sim.arrows.clone_from(&a.arrows);
        for w in sim.arrows.iter_mut().filter(|w| !w.stuck) { w.pos += w.vel * since; }
        self.falling_age = (self.falling_age + dt).min(0.1);
        sim.falling = self.falling.iter().filter(|f| content.props.contains_key(&f.prop.kind)).cloned().collect();
        for f in &mut sim.falling { f.angle += f.speed * self.falling_age; }

        // Things on the ground glide from where they were seen to where they are.
        let old = std::mem::take(&mut sim.drops);
        let ease = 1.0 - (-dt * 18.0).exp();
        sim.drops = self.drops.iter().filter(|d| content.items.contains_key(&d.item)).map(|d| {
            let from = old.iter().filter(|o| o.item == d.item).map(|o| o.pos).min_by(|x, y| x.distance_squared(d.pos).total_cmp(&y.distance_squared(d.pos))).filter(|p| p.distance(d.pos) < 1.5);
            let mut d = d.clone();
            if let Some(p) = from { d.pos = p.lerp(d.pos, ease); }
            d
        }).collect();

        let mut seats = std::mem::take(&mut sim.others);
        for o in &a.others {
            let Other { id, name, player, held, shield } = o;
            let i = seats.iter().position(|s| s.id == *id).unwrap_or_else(|| { seats.push(sim.fresh_seat("")); seats.len() - 1 });
            let s = &mut seats[i];
            s.id = *id;
            s.name.clone_from(name);
            s.player = b.others.iter().find(|n| n.id == *id).map_or_else(|| player.clone(), |n| walk(player, &n.player, k));
            // Their hands are all we know of their pack.
            for (slot, item) in [held, shield].into_iter().enumerate() { s.bag.slots[slot] = item.as_ref().filter(|i| content.items.contains_key(*i)).map(|i| Stack { item: i.clone(), n: 1 }); }
        }
        seats.retain(|s| a.others.iter().any(|o| o.id == s.id));
        sim.others = seats;
    }
}
