//! Several players in one world. `Sim` keeps one player in its own fields; everybody else waits in `others`.
//! Rules are written for "the" player, and `seated` lets any player take that place for the length of a call.
use crate::{building::Piece, creatures::Temper, inventory::Inventory, sim::{BuildMode, Event, Input, Player, Sim}};
use glam::{Vec2, Vec3};

/// Everything that belongs to one player.
#[derive(Clone, Debug)]
pub struct Seat {
    /// 0 is the player at this computer; guests count up from 1 and ids are not reused.
    pub id: u32,
    /// Recognises a returning guest. Never shown to other players.
    pub key: String,
    pub name: String,
    pub player: Player, pub bag: Inventory, pub selected: usize, pub build: BuildMode, pub chest: Option<u32>, pub spawn: Option<Vec3>, pub glide_held: bool,
    /// Whom they are talking to, and the place a chart points at.
    pub talk: Option<u32>, pub mark: Option<Vec3>,
    /// Nobody sits here; only ever true for the server's own seat.
    pub vacant: bool,
    /// Lying in bed, waiting for everyone else.
    pub asleep: bool,
    /// What happened to this player alone. Events of the world are in `Sim::events`.
    pub events: Vec<Event>,
}

impl Event {
    /// Where it happened, for things in the world.
    pub fn place(&self) -> Option<Vec3> {
        match self {
            Event::Chop { at } | Event::Gathered { at } | Event::Built { at } | Event::Dismantled { at } | Event::Collapsed { at, .. } | Event::HitCreature { at, .. } | Event::Killed { at, .. } | Event::Bell { at } | Event::Stomp { at } | Event::Dug { at, .. } | Event::Blast { at, .. } | Event::Split { at } | Event::Smashed { at } | Event::Spat { at } => Some(*at),
            Event::TreeLanded { from, to } => Some((*from + *to) / 2.0),
            _ => None,
        }
    }
    /// Concerns only the player who caused it, not everyone nearby.
    pub fn personal(&self) -> bool {
        matches!(self, Event::WrongTool { .. } | Event::Hurt(_) | Event::Picked { .. } | Event::Gathered { .. } | Event::Crafted { .. } | Event::Ate | Event::Full | Event::NoRoom | Event::Refused(_) | Event::OpenChest | Event::OpenCraft
            | Event::SpawnSet | Event::Slept | Event::LieDown | Event::NeedsRoof | Event::Died | Event::Swung | Event::Shot | Event::Blocked { .. }
            | Event::OpenTalk | Event::Traded { .. } | Event::Marked | Event::Cold)
    }
}

impl Sim {
    /// Positions around the table of everyone who is playing: 0 is `self.player`, n is `others[n - 1]`.
    pub fn present(&self) -> Vec<usize> { (0..self.others.len() + 1).filter(|i| if *i == 0 { !self.vacant } else { !self.others[*i - 1].vacant }).collect() }
    pub fn seat_of(&self, id: u32) -> Option<usize> { if id == self.id { Some(0) } else { self.others.iter().position(|s| s.id == id).map(|i| i + 1) } }
    pub fn player_at(&self, seat: usize) -> &Player { if seat == 0 { &self.player } else { &self.others[seat - 1].player } }
    /// The playing seat closest to a point.
    pub fn nearest(&self, at: Vec3) -> Option<usize> { self.present().into_iter().min_by(|a, b| self.player_at(*a).pos.distance_squared(at).total_cmp(&self.player_at(*b).pos.distance_squared(at))) }

    fn swap(&mut self, seat: usize) {
        let s = &mut self.others[seat - 1];
        macro_rules! swap { ($($f:ident),*) => { $(std::mem::swap(&mut self.$f, &mut s.$f);)* } }
        swap!(id, key, name, player, bag, selected, build, chest, spawn, glide_held, vacant, asleep, talk, mark);
    }
    /// Run rules with another player in the place of `self.player`. Their personal events go to their own list.
    pub fn seated<T>(&mut self, seat: usize, run: impl FnOnce(&mut Self) -> T) -> T {
        if seat == 0 { return run(self); }
        let mark = self.events.len();
        self.swap(seat);
        let result = run(self);
        self.swap(seat);
        let personal: Vec<Event> = self.events.extract_if(mark.., |e| e.personal()).collect();
        self.others[seat - 1].events.extend(personal);
        result
    }

    /// Let a guest in, with everything they had when they left. Returns their id.
    pub fn join(&mut self, key: &str, name: &str) -> u32 {
        if let Some(s) = self.others.iter().find(|s| s.key == key) { return s.id; }
        self.next_seat += 1;
        let id = self.next_seat;
        let mut seat = match self.absent.iter().position(|s| s.key == key) { Some(i) => self.absent.swap_remove(i), None => {
            // Newcomers do not land on top of each other.
            let (mut s, a) = (self.fresh_seat(key), id as f32 * 2.4);
            s.player.pos += Vec3::new(a.sin(), 0.0, a.cos()) * 1.6;
            s.player.pos.y = self.ground(s.player.pos);
            s
        } };
        self.events.push(Event::Arrived(name.to_owned()));
        (seat.id, seat.name) = (id, name.to_owned());
        self.others.push(seat);
        id
    }
    /// A guest left; their things wait for them.
    pub fn leave(&mut self, id: u32) {
        let Some(i) = self.others.iter().position(|s| s.id == id) else { return };
        let mut s = self.others.remove(i);
        s.talk = None;
        (s.chest, s.asleep, s.glide_held, s.build.ghost, s.build.target) = (None, false, false, None, None);
        s.player.vel = Vec3::ZERO;
        s.events.clear();
        self.events.push(Event::Left(s.name.clone()));
        // Whoever only looked in leaves nothing behind to remember.
        if s.spawn.is_some() || self.building.list.iter().any(|p| p.owner == s.key) || s.bag.slots.iter().any(Option::is_some) { self.absent.push(s); }
        self.try_sleep();
    }
    pub fn fresh_seat(&self, key: &str) -> Seat {
        let pos = Vec3::new(0.0, self.ground(Vec3::ZERO), 0.0);
        Seat { id: 0, key: key.to_owned(), name: String::new(), player: Player::new(pos), bag: Inventory::default(), selected: 0, build: BuildMode::default(), chest: None, spawn: None, talk: None, mark: None, glide_held: false, vacant: false, asleep: false, events: vec![] }
    }

    /// May the player with this key change what `owner` built? Everybody may change what is nobody's.
    pub fn may_change(&self, owner: &str, key: &str) -> bool {
        owner.is_empty() || self.shared || owner == key || self.stewards.contains(key) || self.trust.get(owner).is_some_and(|t| t.iter().any(|(k, _)| k == key))
    }
    /// May the player in the seat change this piece?
    pub fn may_touch(&self, p: &Piece) -> bool { match &self.rights { Some(r) => p.owner.is_empty() || r.contains(&p.owner), None => self.may_change(&p.owner, &self.key) } }
    /// The last known name of a player.
    pub fn name_of(&self, key: &str) -> Option<&str> { self.others.iter().chain(&self.absent).find(|s| s.key == key).map(|s| s.name.as_str()) }

    /// Advance the world. Players without an entry in `inputs` stand still.
    pub fn step_all(&mut self, inputs: &[(u32, Input)], dt: f32) {
        for seat in self.present() {
            let id = if seat == 0 { self.id } else { self.others[seat - 1].id };
            let input = inputs.iter().find(|(i, _)| *i == id).map_or_else(Input::default, |(_, input)| *input);
            self.seated(seat, |s| s.act(input, dt));
        }
        self.advance(dt);
    }
    /// Everything that moves by itself. Players take their turns with `act`.
    pub fn advance(&mut self, dt: f32) {
        self.time += dt;
        self.regrow_props();
        self.try_sleep();
        if !self.present().is_empty() { self.update_creatures(dt); }
        self.fly_arrows(dt);
        self.fall_trees(dt);
        self.roll_logs(dt);
        self.burn_fuses(dt);
        self.collect(dt);
        for seat in self.present() { if self.player_at(seat).hp <= 0.0 { self.seated(seat, Self::wake); } }
    }
    /// The night passes once everyone is in bed.
    pub(crate) fn try_sleep(&mut self) {
        let everyone = self.present();
        if everyone.is_empty() || !everyone.iter().all(|&i| if i == 0 { self.asleep } else { self.others[i - 1].asleep }) { return; }
        self.skip_night();
        for seat in everyone { self.seated(seat, |s| { s.asleep = false; s.player.hp = s.max_hp(); s.events.push(Event::Slept); }); }
    }
    /// Moving gets you out of bed.
    pub(crate) fn stir(&mut self, input: &Input) { if input.walk != Vec2::ZERO || input.jump || input.dodge || input.attack { self.asleep = false; } }

    /// After a player falls, whatever hunted them loses interest. The boss stays while someone still faces it.
    pub(crate) fn call_off(&mut self) {
        let (me, content) = (self.id, self.content.clone());
        if self.present().len() <= 1 {
            self.creatures.retain(|c| c.mood != crate::creatures::Mood::Chase && content.creatures[&c.kind].temper != Temper::Boss);
            self.rings.clear();
        } else {
            for c in self.creatures.iter_mut().filter(|c| c.target == me && content.creatures[&c.kind].temper != Temper::Boss) { c.mood = crate::creatures::Mood::Idle; }
        }
    }
}
