//! Game rules with no rendering or window code, so tests and a future server can run them.
use crate::{building::{Building, COLLAPSE, Piece}, content::{Content, Weapon}, creatures::{Mood, Temper}, inventory::{HOTBAR, Inventory, SLOTS}, math::{Rng, angle_diff}, seats::Seat, terrain::{CHUNK, Prop, PropId, Terrain}};
use crate::wilds::{DIG, FILL, LEVEL};
use glam::{Vec2, Vec3, Vec3Swizzles};
use serde::{Deserialize, Serialize};
use std::{collections::{HashMap, HashSet}, f32::consts::{FRAC_PI_2, PI, TAU}, sync::Arc};

pub(crate) const RADIUS: f32 = 0.35;
const HEIGHT: f32 = 1.75;
/// How far away pieces can be placed.
const BUILD_REACH: f32 = 9.0;
const GRAVITY: f32 = 21.0;
const FISTS: Weapon = Weapon { damage: 5.0, speed: 1.3, reach: 1.9, stamina: 5.0, knock: 1.0, thrust: false, burns: false };
/// A guard raised this recently turns a blow aside completely.
const PERFECT: f32 = 0.2;
/// Damage held back without a shield.
const BARE_BLOCK: f32 = 7.0;
const BASE_HP: f32 = 45.0;
const BASE_STAMINA: f32 = 70.0;
pub const MEALS: usize = 3;
pub const DODGE: f32 = 0.5;
/// Metres around someone's pieces where only they and those they trust can build.
pub(crate) const YARD: f32 = 6.0;
/// Seconds in a day.
pub const DAY: f32 = 1080.0;

/// One tick of player intent.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Input { pub walk: Vec2, pub cam_yaw: f32, pub sprint: bool, pub jump: bool, pub dodge: bool, pub attack: bool, /// Held: raise the guard.
    pub block: bool, pub interact: bool,
    /// Camera position and direction; where building pieces are aimed.
    pub aim: Option<(Vec3, Vec3)>, pub place: bool, pub dismantle: bool, /// Ignore snap points.
    pub free: bool }

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Swing { pub t: f32, pub len: f32, pub combo: u8, done: bool }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Player {
    pub meals: Vec<Meal>,
    pub pos: Vec3, pub vel: Vec3, pub yaw: f32, pub hp: f32, pub stamina: f32, pub grounded: bool, pub swimming: bool,
    /// Smoothed speed, 1 = walking.
    pub pace: f32, pub gait: f32, pub swing: Option<Swing>, pub dodge: f32, /// Guard raised; bow drawn 0..1.
    pub blocking: bool, pub draw: f32, /// Sailing on the glider.
    pub gliding: bool, /// Seconds the guard has been up, and seconds nothing can hurt you.
    pub guard: f32, pub invuln: f32,
    /// How cold they are: 0 warm, 1 freezing.
    pub chill: f32,
    dodge_dir: Vec2, combo: u8, combo_wait: f32, stamina_wait: f32,
    /// Standing on something that was built.
    pub(crate) on_piece: bool,
}
impl Player {
    pub(crate) fn new(pos: Vec3) -> Self {
        Self { meals: vec![], pos, vel: Vec3::ZERO, yaw: 0.0, hp: BASE_HP, stamina: BASE_STAMINA, grounded: true, swimming: false, pace: 0.0, gait: 0.0, swing: None, dodge: 0.0, blocking: false, draw: 0.0, gliding: false, guard: 0.0, invuln: 0.0, chill: 0.0, dodge_dir: Vec2::ZERO, combo: 0, combo_wait: 0.0, stamina_wait: 0.0, on_piece: false }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Meal { pub item: String, pub left: f32 }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Falling { pub prop: Prop, pub yaw: f32, pub angle: f32, pub speed: f32, pub(crate) rest: f32, /// Key of whoever felled it.
    #[serde(skip)] pub(crate) by: String }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drop { pub item: String, pub n: u32, pub pos: Vec3, #[serde(skip)] pub(crate) vel: Vec3, #[serde(skip)] pub(crate) age: f32 }

/// Things the presentation layer reacts to with sound, chips and shake.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Event { Chop { at: Vec3 }, WrongTool { tool: String }, TreeLanded { from: Vec3, to: Vec3 }, Hurt(f32), Picked { item: String, n: u32 }, Gathered { at: Vec3 }, Crafted { item: String }, Ate, Full, NoRoom, Built { at: Vec3 }, Dismantled { at: Vec3 }, Collapsed { at: Vec3, n: usize }, Refused(Refusal), OpenChest, OpenCraft, SpawnSet, Slept, /// In bed, but others are still up.
    LieDown, NeedsRoof, Died,
    /// A creature was hit; the last hit also sends `Killed`.
    HitCreature { at: Vec3, amount: f32 }, Killed { kind: String, at: Vec3 }, Swung, Shot, Blocked { perfect: bool }, Bell { at: Vec3 }, Stomp { at: Vec3 }, /// Someone joined or left.
    Arrived(String), Left(String),
    /// A shovel took ground away, or put some back.
    Dug { at: Vec3, up: bool }, Blast { at: Vec3, r: f32 }, /// A trunk was cut in two, or into firewood.
    Split { at: Vec3 }, /// Something brittle broke.
    Smashed { at: Vec3 }, /// A creature spat.
    Spat { at: Vec3 }, OpenTalk, Traded { item: String }, Marked, /// The cold has started to hurt.
    Cold }

/// Why a piece cannot be placed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Refusal { NoStation(String), NoMaterials, TooFar, Unsupported, Occupied, /// Someone else built this, or something right beside it.
    NotYours, /// Nobody digs at the ring or where everyone arrives.
    Sacred }
/// The piece in hand, before it is placed.
#[derive(Clone, Debug)]
pub struct Ghost { pub pos: Vec3, pub refusal: Option<Refusal>, pub support: f32 }
#[derive(Clone, Debug)]
pub struct BuildMode { pub kind: String, pub yaw: f32, pub ghost: Option<Ghost>, /// The placed piece under the crosshair.
    pub target: Option<u32> }
impl Default for BuildMode { fn default() -> Self { Self { kind: "floor".into(), yaw: 0.0, ghost: None, target: None } } }
/// What E would do.
#[derive(Clone, Debug)]
pub enum Action { Gather(Prop), Door(u32), Chest(u32), Bed(u32), Station(u32), /// A planter, and whether it is ripe.
    Harvest(u32, bool), Talk(u32) }

/// What a player asks for besides moving. A mirror sends these to the server instead of doing them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Request { Use(usize), Craft(String), Throw(usize), Shift(usize, usize), Stow(usize), /// Also ends a conversation.
    CloseChest, Trade(usize) }

pub struct Sim {
    /// Set when this is a mirror of a world on a server: requests wait here to be sent, and nothing is decided locally.
    pub requests: Option<Vec<Request>>,
    /// Other people playing in this world, and guests who left; see `seats`.
    pub others: Vec<Seat>, pub absent: Vec<Seat>,
    /// Whom each player lets change what they built: key to keys and names.
    pub trust: HashMap<String, Vec<(String, String)>>,
    pub talk: Option<u32>, pub mark: Option<Vec3>,
    /// Felled trees that left a stump, and trunks lying about.
    pub stumps: HashSet<PropId>, pub logs: Vec<crate::wilds::Log>, pub(crate) next_log: u32,
    /// Things about to go off: where, seconds left, damage, and the key of who lit them.
    /// On a server: spots of ground that changed and still have to be told.
    pub turned: Vec<crate::terrain::Spot>, pub(crate) fuses: Vec<(Vec3, f32, f32, String)>, pub(crate) visit_wait: f32, /// Keys of those who may change everything.
    pub stewards: HashSet<String>, /// Everyone may change everything.
    pub shared: bool, /// In a mirror: whose pieces this player may change.
    pub rights: Option<HashSet<String>>,
    /// Nobody plays at this computer: a dedicated server.
    pub vacant: bool, pub id: u32, pub key: String, pub name: String, pub asleep: bool, pub(crate) next_seat: u32,
    pub terrain: Arc<Terrain>, pub content: Arc<Content>, pub player: Player, pub time: f32,
    pub gone: HashSet<PropId>, pub(crate) regrow: HashMap<PropId, f32>, pub selected: usize, pub damage: HashMap<PropId, f32>, pub falling: Vec<Falling>, pub drops: Vec<Drop>, pub bag: Inventory, pub building: Building, pub build: BuildMode, /// Chest whose contents are on screen.
    pub chest: Option<u32>, pub creatures: Vec<crate::creatures::Creature>, pub rings: Vec<crate::creatures::Ring>, pub arrows: Vec<crate::creatures::Arrow>, pub spawn: Option<Vec3>, pub events: Vec<Event>,
    /// Jump is being held; the client keeps this up to date. Glides when a glider is carried.
    pub glide_held: bool, /// Creatures appear by themselves.
    pub spawning: bool, pub(crate) spawn_wait: f32, pub(crate) next_creature: u32,
    pub(crate) rng: Rng, pub seed: i32,
}

pub fn forward(yaw: f32) -> Vec2 { Vec2::new(yaw.sin(), yaw.cos()) }
pub(crate) fn flat(v: Vec2) -> Vec3 { Vec3::new(v.x, 0.0, v.y) }
fn ease(rate: f32, dt: f32) -> f32 { 1.0 - (-rate * dt).exp() }

impl Sim {
    pub fn new(seed: i32, content: Arc<Content>) -> Self {
        let terrain = Arc::new(Terrain::new(seed, content.clone()));
        let pos = Vec3::new(0.0, terrain.ground_at(0.0, 0.0) as f32, 0.0);
        let player = Player::new(pos);
        Self { requests: None, others: vec![], absent: vec![], talk: None, mark: None, stumps: HashSet::new(), logs: vec![], next_log: 0, turned: vec![], fuses: vec![], visit_wait: 100.0, trust: HashMap::new(), stewards: HashSet::new(), shared: false, rights: None, vacant: false, id: 0, key: String::new(), name: String::new(), asleep: false, next_seat: 0, terrain, content, player, time: 0.0, gone: HashSet::new(), regrow: HashMap::new(), selected: 0, damage: HashMap::new(), falling: vec![], drops: vec![], bag: Inventory::default(), building: Building::default(), build: BuildMode::default(), chest: None, creatures: vec![], rings: vec![], arrows: vec![], spawn: None, events: vec![], glide_held: false, spawning: true, spawn_wait: 0.0, next_creature: 0, rng: Rng::new(seed + 1), seed }
    }

    /// A picture of someone else's world, kept up to date by the network client.
    pub fn mirror(seed: i32, content: Arc<Content>, id: u32) -> Self { Self { requests: Some(vec![]), rights: Some(HashSet::new()), id, spawning: false, ..Self::new(seed, content) } }
    /// In a mirror, pass the request on and return true.
    pub(crate) fn ask(&mut self, r: Request) -> bool { self.requests.as_mut().map(|q| q.push(r)).is_some() }
    pub fn request(&mut self, r: &Request) {
        match r { Request::Use(i) => self.use_slot(*i), Request::Craft(item) => { self.craft(item); } Request::Throw(i) => self.throw(*i), Request::Shift(from, to) => self.shift(*from, *to), Request::Stow(i) => self.stow(*i), Request::CloseChest => self.close_chest(), Request::Trade(i) => { self.trade(*i); } }
    }
    /// In a mirror: what this player's own input leads to, shown before the server answers. Changes nothing but the player.
    pub fn predict(&mut self, input: Input, dt: f32) { self.stir(&input); self.ready_arms(&input, dt); self.move_player(input, dt); self.swing(input, dt); }

    /// Swap in edited content. The seed keeps the land the same; the player and felled trees stay.
    pub fn reload(&mut self, content: Arc<Content>) {
        self.falling.retain(|f| content.props.contains_key(&f.prop.kind));
        let terrain = Terrain::new(self.seed, content.clone());
        terrain.inherit(&self.terrain);
        self.terrain = Arc::new(terrain);
        self.logs.retain(|l| content.props.contains_key(&l.kind));
        self.creatures.retain(|c| content.creatures.contains_key(&c.kind));
        for c in &mut self.creatures { c.attack = None; (c.wind, c.strike) = (0.0, 0.0); }
        self.content = content;
        self.with_ground(|b, c, g| b.reload(c, g));
        for seat in 0..self.others.len() + 1 { self.seated(seat, |s| if !s.content.pieces.contains_key(&s.build.kind) { s.build.kind = s.content.pieces.keys().next().cloned().unwrap_or_default(); }); }
    }
    /// Building calculations need the rules and the height of the land next to the pieces.
    pub(crate) fn with_ground<T>(&mut self, run: impl FnOnce(&mut Building, &Content, &dyn Fn(Vec3) -> f32) -> T) -> T {
        let (terrain, content) = (self.terrain.clone(), self.content.clone());
        run(&mut self.building, &content, &|p| terrain.ground_at(f64::from(p.x), f64::from(p.z)) as f32)
    }

    pub fn ground(&self, p: Vec3) -> f32 { self.terrain.ground_at(f64::from(p.x), f64::from(p.z)) as f32 }

    pub fn props_near(&self, pos: Vec3, r: f32) -> Vec<Prop> {
        let c = |v: f32| (v / CHUNK as f32).floor() as i32;
        let mut out = Vec::new();
        for cz in c(pos.z - r)..=c(pos.z + r) { for cx in c(pos.x - r)..=c(pos.x + r) {
            out.extend(self.terrain.props((cx, cz)).iter().filter(|p| p.pos.xz().distance(pos.xz()) < r && !self.gone.contains(&p.id)).cloned());
        } }
        out
    }

    fn meal_bonus(&self, of: fn(&crate::content::Food) -> f32) -> f32 {
        self.player.meals.iter().filter_map(|m| self.content.items.get(&m.item)?.food.as_ref().map(|f| of(f) * (0.35 + m.left / f.time).min(1.0))).sum()
    }
    pub fn max_hp(&self) -> f32 { (BASE_HP + self.meal_bonus(|f| f.hp)).round() }
    pub fn max_stamina(&self) -> f32 { (BASE_STAMINA + self.meal_bonus(|f| f.stamina)).round() }

    /// Item in the selected hotbar slot, if it is something you hold.
    pub fn held(&self) -> Option<&str> { self.in_hand(&self.bag, self.selected) }
    pub fn in_hand<'a>(&self, bag: &'a Inventory, selected: usize) -> Option<&'a str> {
        let s = bag.slots[selected].as_ref()?;
        (self.content.items.get(&s.item)?.equip.as_deref() == Some("hand")).then_some(s.item.as_str())
    }
    fn weapon(&self) -> Weapon { self.held().and_then(|i| self.content.items[i].weapon).unwrap_or(FISTS) }
    /// What the weapon in hand shoots, if it is a bow.
    fn ammo(&self) -> Option<String> { self.held().and_then(|i| self.content.items[i].ammo.clone()) }

    /// Ring a chime at the Tolling Ring. Returns false when it stays silent.
    fn summon(&mut self, i: usize) -> bool {
        let Some(item) = self.bag.slots.get(i).and_then(|s| s.as_ref()).map(|s| s.item.clone()) else { return false };
        let Some(kind) = self.content.items.get(&item).and_then(|d| d.summons.clone()) else { return false };
        let ring = match self.content.items[&item].summons_at.clone() {
            None => Vec3::from(self.terrain.ring.map(|v| v as f32)),
            Some(at) => match self.props_near(self.player.pos, 6.0).into_iter().find(|p| p.kind == at) { Some(p) => p.pos, None => return false },
        };
        if self.player.pos.xz().distance(ring.xz()) > 6.0 || self.creatures.iter().any(|c| c.kind == kind) { return false; }
        self.bag.remove(&item, 1);
        self.events.push(Event::Bell { at: ring });
        let boss = self.spawn_creature(&kind, ring + Vec3::Z * 11.0);
        let c = &mut self.creatures[boss];
        (c.yaw, c.mood, c.rest) = (PI, Mood::Chase, 3.0);
        true
    }

    /// Number keys and clicks: eat food, ring a chime, otherwise take the slot in hand.
    pub fn use_slot(&mut self, i: usize) {
        let content = self.content.clone();
        let used = |s: &Self| s.bag.slots.get(i).and_then(|s| s.as_ref()).and_then(|s| content.items.get(&s.item)).is_some_and(|d| d.food.is_some() || d.summons.is_some() || d.marks.is_some());
        if self.ask(Request::Use(i)) { if i < HOTBAR && !used(self) { self.selected = i; } return; }
        if self.summon(i) || self.read_chart(i) { return; }
        let food = self.bag.slots.get(i).and_then(|s| s.as_ref()).filter(|s| self.content.items.get(&s.item).is_some_and(|d| d.food.is_some())).map(|s| s.item.clone());
        match food {
            Some(item) => self.eat(&item),
            None if i < HOTBAR => self.selected = i,
            None => { let c = self.content.clone(); self.bag.shift(&c, i, self.selected); }
        }
    }
    fn eat(&mut self, item: &str) {
        let food = self.content.items[item].food.expect("checked by use_slot");
        let same = self.player.meals.iter().position(|m| m.item == item);
        if same.map_or(self.player.meals.len() >= MEALS, |i| self.player.meals[i].left > food.time * 0.6) { self.events.push(Event::Full); return; }
        self.bag.remove(item, 1);
        match same { Some(i) => self.player.meals[i].left = food.time, None => self.player.meals.push(Meal { item: item.into(), left: food.time }) }
        self.player.hp = (self.player.hp + food.hp * 0.4).min(self.max_hp());
        self.events.push(Event::Ate);
    }
    pub fn near_station(&self, kind: &str) -> bool {
        let reach = if kind == "bench" { 14.0 } else { 5.0 };
        self.building.near(self.player.pos, reach).any(|p| self.content.pieces[&p.kind].station.as_deref() == Some(kind))
    }
    pub fn can_craft(&self, item: &str) -> bool { self.content.items.get(item).is_some_and(|d| d.station.as_ref().is_none_or(|s| self.near_station(s)) && d.recipe.as_ref().is_some_and(|r| self.bag.has(r))) }
    pub fn craft(&mut self, item: &str) -> bool {
        if !self.can_craft(item) || self.ask(Request::Craft(item.into())) { return false; }
        let done = self.bag.craft(&self.content, item);
        self.events.push(if done { Event::Crafted { item: item.into() } } else { Event::NoRoom });
        done
    }

    /// The prop that E would pick up.
    pub fn gatherable(&self) -> Option<Prop> {
        let (pos, yaw) = (self.player.pos, self.player.yaw);
        let score = |p: &Prop| { let to = p.pos - pos; to.length() + angle_diff(yaw, to.x.atan2(to.z)).abs() * 0.4 };
        self.props_near(pos, 2.2).into_iter().filter(|p| !self.content.props[&p.kind].gather.is_empty()).min_by(|a, b| score(a).total_cmp(&score(b)))
    }
    /// The nearest thing E works on: something to gather, or furniture to use.
    pub fn action(&self) -> Option<Action> {
        let (pos, yaw) = (self.player.pos, self.player.yaw);
        let score = |at: Vec3| { let to = at - pos; to.length() + angle_diff(yaw, to.x.atan2(to.z)).abs() * 0.4 };
        let gather = self.gatherable().map(|p| (score(p.pos), Action::Gather(p)));
        let used = self.building.near(pos, 2.5).filter_map(|p| {
            let d = &self.content.pieces[&p.kind];
            let act = match d.action.as_deref() { Some("door") => Action::Door(p.id), Some("chest") => Action::Chest(p.id), Some("bed") => Action::Bed(p.id), Some("harvest") => Action::Harvest(p.id, self.growth(p) >= 1.0), _ if d.station.is_some() => Action::Station(p.id), _ => return None };
            Some((score(p.pos), act))
        });
        let folk = self.creatures.iter().filter(|c| self.content.creatures.get(&c.kind).is_some_and(|d| d.temper == Temper::Folk) && c.pos.distance(pos) < 3.4).map(|c| (score(c.pos) - 0.8, Action::Talk(c.id)));
        gather.into_iter().chain(used).chain(folk).min_by(|a, b| a.0.total_cmp(&b.0)).map(|a| a.1)
    }
    fn interact(&mut self) {
        match self.action() {
            Some(Action::Gather(p)) => self.gather(p),
            Some(Action::Door(id)) => if let Some(p) = self.building.get_mut(id) { p.open = !p.open; }
            Some(Action::Chest(id)) if self.building.get(id).is_some_and(|p| !self.may_touch(p)) => self.events.push(Event::Refused(Refusal::NotYours)),
            Some(Action::Chest(id)) => { self.chest = Some(id); self.events.push(Event::OpenChest); }
            Some(Action::Bed(id)) => self.rest(id),
            Some(Action::Harvest(id, _)) => self.harvest(id),
            Some(Action::Talk(id)) => { self.talk = Some(id); self.events.push(Event::OpenTalk); }
            Some(Action::Station(_)) => self.events.push(Event::OpenCraft),
            None => {}
        }
    }
    /// A bed sets where you wake; at night, under a roof, it also skips to morning.
    fn rest(&mut self, bed: u32) {
        let Some(pos) = self.building.get(bed).map(|b| b.pos) else { return };
        self.spawn = Some(pos + Vec3::Y * 0.5);
        if (0.27..0.74).contains(&self.day()) { self.events.push(Event::SpawnSet); return; }
        if !self.building.covered(&self.content, pos) { self.events.push(Event::NeedsRoof); return; }
        self.asleep = true;
        if self.present().len() > 1 { self.events.push(Event::LieDown); }
    }
    pub(crate) fn skip_night(&mut self) { self.time += (0.27 - self.day()).rem_euclid(1.0) * DAY; self.creatures.retain(|c| self.content.creatures[&c.kind].temper == Temper::Boss); }

    /// Slots of the pack, continued by those of the open chest.
    pub fn slot(&self, i: usize) -> Option<&crate::inventory::Stack> {
        if i < SLOTS { return self.bag.slots[i].as_ref(); }
        self.building.get(self.chest?)?.store.as_ref()?.slots.get(i - SLOTS)?.as_ref()
    }
    /// Move, merge or swap between any two of those slots.
    pub fn shift(&mut self, from: usize, to: usize) {
        if self.ask(Request::Shift(from, to)) { return; }
        let content = self.content.clone();
        let Some(store) = self.chest.and_then(|id| self.building.get_mut(id)).and_then(|p| p.store.as_mut()) else { if from.max(to) < SLOTS { self.bag.shift(&content, from, to); } return };
        self.bag.slots.append(&mut store.slots);
        self.bag.shift(&content, from, to);
        store.slots = self.bag.slots.split_off(SLOTS);
    }
    pub fn close_chest(&mut self) { if self.chest.take().is_some() | self.talk.take().is_some() { self.ask(Request::CloseChest); } }
    /// Send a whole slot to the other side, chest to pack or back.
    pub fn stow(&mut self, i: usize) {
        if self.ask(Request::Stow(i)) { return; }
        let content = self.content.clone();
        let Some(store) = self.chest.and_then(|id| self.building.get_mut(id)).and_then(|p| p.store.as_mut()) else { return };
        let (from, to, k) = if i < SLOTS { (&mut self.bag, store, i) } else { (store, &mut self.bag, i - SLOTS) };
        let Some(s) = from.slots.get_mut(k).and_then(Option::take) else { return };
        let left = to.add(&content, &s.item, s.n);
        if left > 0 { from.slots[k] = Some(crate::inventory::Stack { n: left, ..s }); }
    }

    /// Is the builder's hammer in hand?
    pub fn is_building(&self) -> bool { self.held().is_some_and(|i| self.content.items[i].builder) }

    pub fn update_build(&mut self, input: &Input) {
        (self.build.ghost, self.build.target) = (None, None);
        let Some((eye, dir)) = input.aim.filter(|_| self.is_building()) else { return };
        let content = self.content.clone();
        let Some(def) = content.pieces.get(&self.build.kind) else { return };
        // March the view ray from beside the player to the first piece or the ground.
        let (head, mut t) = (self.player.pos + Vec3::Y * 1.5, 0.0);
        t += eye.distance(head) * 0.8;
        let end = eye.distance(head) + BUILD_REACH;
        let mut point = eye + dir * t;
        while t < end {
            point = eye + dir * t;
            if let Some(p) = self.building.at(&content, point) { self.build.target = Some(p.id); break; }
            if point.y < self.ground(point) { point.y = self.ground(point); break; }
            t += 0.06;
        }
        if input.dismantle { if let Some(id) = self.build.target { self.dismantle(id); } return; }
        let (kind, yaw) = (self.build.kind.clone(), self.build.yaw);
        let snapped = if input.free { None } else { self.building.snap(&content, &kind, point, yaw) };
        let pos = snapped.unwrap_or(point + Vec3::Y * if def.grounded { 0.0 } else { 0.05 });
        let support = self.with_ground(|b, c, g| b.support_at(c, g, &kind, pos, yaw));
        let crowded = self.building.taken(&kind, pos, yaw) || (def.grounded && self.building.near(pos, 0.9).any(|q| content.pieces[&q.kind].grounded));
        let refusal = if def.station.is_none() && !self.near_station("bench") { Some(Refusal::NoStation("bench".into())) }
            else if let Some(s) = def.near.as_ref().filter(|s| !self.near_station(s)) { Some(Refusal::NoStation(s.clone())) }
            else if !self.bag.has(&def.cost) { Some(Refusal::NoMaterials) }
            else if pos.distance(self.player.pos) > BUILD_REACH { Some(Refusal::TooFar) }
            else if self.building.near(pos, YARD).any(|p| !self.may_touch(p)) { Some(Refusal::NotYours) }
            else if crowded { Some(Refusal::Occupied) }
            else if support < COLLAPSE { Some(Refusal::Unsupported) } else { None };
        self.build.ghost = Some(Ghost { pos, refusal: refusal.clone(), support });
        if !input.place { return; }
        if let Some(r) = refusal { self.events.push(Event::Refused(r)); return; }
        let Some(id) = self.with_ground(|b, c, g| b.place(c, g, &kind, pos, yaw)) else { return };
        if let Some(p) = self.building.get_mut(id) { p.owner.clone_from(&self.key); p.born = self.time; }
        for (item, n) in &def.cost { self.bag.remove(item, *n); }
        // Plants and stumps make way for the house.
        self.clear_stumps(pos, 2.0);
        for p in self.props_near(pos, 1.6) { let d = &content.props[&p.kind]; if d.tree.is_none() && d.hp == 0.0 { self.gone.insert(p.id); self.regrow.remove(&p.id); } }
        self.player.swing = Some(Swing { t: 0.1, len: 0.42, combo: 0, done: true });
        self.events.push(Event::Built { at: pos });
    }
    fn dismantle(&mut self, id: u32) {
        if self.building.get(id).is_some_and(|p| !self.may_touch(p)) { self.events.push(Event::Refused(Refusal::NotYours)); return; }
        let lost = self.with_ground(|b, c, g| b.remove(c, g, id));
        let Some(first) = lost.first() else { return };
        let at = first.pos;
        self.events.push(Event::Dismantled { at });
        if lost.len() > 1 { self.events.push(Event::Collapsed { at, n: lost.len() - 1 }); }
        for p in lost { self.spill(p, 1.0); }
    }
    /// Turn a lost piece back into materials on the ground, together with whatever was inside.
    pub(crate) fn spill(&mut self, p: Piece, share: f32) {
        if self.chest == Some(p.id) { self.chest = None; }
        let cost = self.content.pieces[&p.kind].cost.iter().map(|(i, n)| (i.clone(), (*n as f32 * share) as u32)).filter(|c| c.1 > 0).collect::<Vec<_>>();
        for (item, n) in cost.into_iter().chain(p.store.into_iter().flat_map(|s| s.slots).flatten().map(|s| (s.item, s.n))) {
            let vel = Vec3::new(self.rng.range(-1.2, 1.2), 3.0, self.rng.range(-1.2, 1.2));
            self.drops.push(Drop { item, n, pos: p.pos + Vec3::Y * 0.6, vel, age: 0.0 });
        }
    }
    pub(crate) fn batter(&mut self, id: u32, amount: f32) {
        let Some(p) = self.building.get_mut(id) else { return };
        p.hp -= amount;
        if p.hp > 0.0 { return; }
        let at = p.pos;
        let lost = self.with_ground(|b, c, g| b.remove(c, g, id));
        self.events.push(Event::Collapsed { at, n: lost.len() });
        for p in lost { self.spill(p, 0.5); }
    }

    fn gather(&mut self, p: Prop) {
        let def = self.content.props[&p.kind].clone();
        let content = self.content.clone();
        let mut next = self.bag.clone();
        if def.gather.iter().any(|(item, n)| next.add(&content, item, *n) > 0) { self.events.push(Event::NoRoom); return; }
        self.bag = next;
        self.gone.insert(p.id); self.regrow.insert(p.id, self.time + def.regrow);
        self.events.push(Event::Gathered { at: p.pos });
        for (item, n) in def.gather { self.events.push(Event::Picked { item, n }); }
    }
    /// Throw a whole slot on the ground ahead.
    pub fn throw(&mut self, slot: usize) {
        if self.ask(Request::Throw(slot)) { return; }
        let Some(s) = self.bag.slots.get_mut(slot).and_then(Option::take) else { return };
        let f = flat(forward(self.player.yaw));
        self.drops.push(Drop { item: s.item, n: s.n, pos: self.player.pos + f * 0.6 + Vec3::Y * 1.2, vel: f * 5.0 + Vec3::Y * 2.0, age: -1.0 });
    }

    fn spend(&mut self, n: f32) -> bool {
        let p = &mut self.player;
        if p.stamina < n.min(4.0) { return false; }
        p.stamina = (p.stamina - n).max(0.0);
        p.stamina_wait = 0.9;
        true
    }

    /// Advance a world with one player.
    pub fn step(&mut self, input: Input, dt: f32) { self.step_all(&[(self.id, input)], dt); }
    pub(crate) fn regrow_props(&mut self) {
        let time = self.time;
        let back: Vec<PropId> = self.regrow.iter().filter(|(_, t)| **t < time).map(|(id, _)| *id).collect();
        for id in back {
            self.regrow.remove(&id);
            // No tree grows back into a house.
            if self.stumps.remove(&id) && self.terrain.props((id.0, id.1)).iter().find(|p| p.id == id).is_none_or(|p| self.building.near(p.pos, 4.0).next().is_some()) { continue; }
            self.gone.remove(&id);
        }
    }
    /// One player's turn.
    pub fn act(&mut self, input: Input, dt: f32) {
        self.stir(&input);
        for m in &mut self.player.meals { m.left -= dt; }
        self.player.meals.retain(|m| m.left > 0.0 && self.content.items.contains_key(&m.item));
        self.player.hp = (self.player.hp + dt * (0.25 + self.meal_bonus(|f| f.heal) * 0.18)).min(self.max_hp());
        if input.interact { self.interact(); }
        self.update_build(&input);
        if self.chest.and_then(|id| self.building.get(id)).is_some_and(|c| c.pos.distance(self.player.pos) > 4.0) { self.chest = None; }
        if self.talk.is_some_and(|id| self.creatures.iter().find(|c| c.id == id).is_none_or(|c| c.pos.distance(self.player.pos) > 5.0)) { self.talk = None; }
        self.feel(dt);
        self.ready_arms(&input, dt);
        self.move_player(input, dt);
        self.swing(input, dt);
    }
    /// Too badly hurt: come to at the bed, or where the journey began.
    pub(crate) fn wake(&mut self) {
        let at = self.spawn.unwrap_or_else(|| Vec3::new(0.0, self.ground(Vec3::ZERO), 0.0));
        let p = &mut self.player;
        (p.pos, p.vel, p.swing, p.dodge, p.hp) = (at, Vec3::ZERO, None, 0.0, BASE_HP);
        p.meals.clear();
        (p.blocking, p.draw, p.guard, p.invuln, p.gliding, p.chill) = (false, 0.0, 0.0, 0.0, false, 0.0);
        self.asleep = false;
        self.call_off();
        self.events.push(Event::Died);
    }

    pub(crate) fn drop_item(&mut self, item: &str, n: u32, pos: Vec3) {
        let vel = Vec3::new(self.rng.range(-1.2, 1.2), 3.0, self.rng.range(-1.2, 1.2));
        self.drops.push(Drop { item: item.into(), n, pos, vel, age: 0.0 });
    }

    /// Hurt the player. Blows can be blocked from the front; returns true when one was turned aside completely.
    pub fn hurt(&mut self, mut amount: f32, from: Vec3, blow: bool) -> bool {
        let to = from - self.player.pos;
        if self.player.invuln > 0.0 || self.player.hp <= 0.0 { return false; }
        if blow && self.player.blocking && angle_diff(self.player.yaw, to.x.atan2(to.z)).abs() < 1.2 {
            if self.player.guard < PERFECT { self.events.push(Event::Blocked { perfect: true }); return true; }
            // Too tired to hold the guard: the blow goes through.
            if self.spend(12.0) {
                let shield = self.bag.slots.iter().flatten().filter_map(|s| self.content.items.get(&s.item)?.block).fold(BARE_BLOCK, f32::max);
                amount -= shield;
                self.events.push(Event::Blocked { perfect: false });
                if amount < 1.0 { return false; }
            }
        }
        let amount = amount.round();
        let p = &mut self.player;
        p.hp = (p.hp - amount).max(0.0);
        p.invuln = 0.35;
        p.vel -= flat(to.xz().normalize_or_zero()) * 5.0;
        self.events.push(Event::Hurt(amount));
        false
    }

    /// Raise the guard, draw the bow and let the arrow go.
    fn ready_arms(&mut self, input: &Input, dt: f32) {
        let (weapon, ammo) = (self.weapon(), self.ammo());
        self.player.invuln -= dt;
        let free = self.player.dodge <= 0.0 && !self.player.swimming && !self.is_building();
        let guard = input.block && free && ammo.is_none() && !self.is_digging() && self.player.swing.is_none();
        self.player.guard = if guard && self.player.blocking { self.player.guard + dt } else { 0.0 };
        self.player.blocking = guard;
        let Some(ammo) = ammo.filter(|a| free && self.bag.count(a) > 0) else { self.player.draw = 0.0; return };
        if input.attack {
            if self.player.draw > 0.0 || self.spend(weapon.stamina) { self.player.draw = (self.player.draw + dt * 1.25 * weapon.speed).min(1.0); }
        } else {
            let draw = std::mem::take(&mut self.player.draw);
            if draw > 0.2 && self.requests.is_none() && self.bag.remove(&ammo, 1) { self.shoot(draw, weapon.damage, input.aim); }
        }
    }

    fn move_player(&mut self, input: Input, dt: f32) {
        let f = forward(input.cam_yaw);
        let wish = (f * input.walk.y + Vec2::new(-f.y, f.x) * input.walk.x).normalize_or_zero();
        let moving = wish != Vec2::ZERO;
        let start = self.player.pos;
        self.player.swimming = start.y < -1.05 && self.ground(start) < -1.05;
        let swim = self.player.swimming;

        if input.dodge && self.player.grounded && self.player.dodge <= 0.0 && !swim && self.spend(16.0) {
            let dir = if moving { wish } else { -f };
            self.player.dodge = DODGE; self.player.invuln = 0.36; (self.player.blocking, self.player.draw) = (false, 0.0); self.player.dodge_dir = dir; self.player.swing = None; self.player.yaw = dir.x.atan2(dir.y);
        }
        let careful = self.player.blocking || self.player.draw > 0.0;
        let sprint = input.sprint && moving && !careful && self.player.stamina > 1.0 && !swim;
        if sprint { self.player.stamina -= dt * 7.0; self.player.stamina_wait = 0.6; }
        let speed = if swim { 2.3 } else if sprint { 6.8 } else { 4.3 } * if self.player.swing.is_some() { 0.35 } else if careful { 0.5 } else { 1.0 };
        // Mud and deep snow hold the feet.
        let speed = if swim || self.player.on_piece || !self.player.grounded { speed } else { speed * self.footing(start) };
        let mut target = wish * speed;
        if self.player.dodge > 0.0 { self.player.dodge -= dt; target = self.player.dodge_dir * 8.5; }
        let jump = input.jump && self.player.grounded && self.player.dodge <= 0.0 && self.spend(8.0);

        let sail = self.glide_held && self.bag.slots.iter().flatten().any(|s| self.content.items.get(&s.item).is_some_and(|d| d.glide));
        let p = &mut self.player;
        p.gliding = sail && !p.grounded && !swim && p.vel.y < 0.0;
        let mut v = p.vel.xz().lerp(target, ease(if p.grounded || swim { 12.0 } else if p.gliding { 2.5 } else { 3.0 }, dt));
        if p.gliding { v = v.lerp(forward(p.yaw) * 9.0, (dt * 2.0).min(1.0)); }
        if jump { p.vel.y = 7.6; p.grounded = false; }
        if swim { p.vel.y += ((-1.15 - p.pos.y) * 4.0 - p.vel.y) * (dt * 6.0).min(1.0); } else { p.vel.y -= GRAVITY * dt; }
        if p.gliding { p.vel.y = p.vel.y.max(-1.7); }
        p.vel = Vec3::new(v.x, p.vel.y, v.y);

        // Steep ground cannot be climbed.
        let mut pos = start + flat(v) * dt;
        let (run, rise) = (v.length() * dt, self.ground(pos) - self.ground(start));
        if !self.player.on_piece && start.y - self.ground(start) < 0.25 && run > 1e-4 && rise / run > 1.35 { pos = start; }
        pos.y = start.y + self.player.vel.y * dt;
        for q in self.props_near(pos, 3.0) {
            let (r, away) = (self.content.props[&q.kind].radius * q.scale, pos.xz() - q.pos.xz());
            if r > 0.0 && away.length() < r + RADIUS && pos.y < q.pos.y + 3.0 { pos += flat(away.normalize_or(Vec2::X) * (r + RADIUS - away.length())); }
        }
        for c in self.creatures.iter().filter(|c| c.alive()) {
            let (r, away) = (self.content.creatures[&c.kind].radius * 0.8 + RADIUS, pos.xz() - c.pos.xz());
            if away.length() < r && (pos.y - c.pos.y).abs() < 3.0 { pos += flat(away.normalize_or(Vec2::X) * (r - away.length())); }
        }
        let (floor, ceiling) = self.building.collide(&self.content, &mut pos, RADIUS, HEIGHT);
        if pos.y + HEIGHT > ceiling && self.player.vel.y > 0.0 { pos.y = ceiling - HEIGHT; self.player.vel.y = 0.0; }
        let floor = floor.max(self.log_top(pos));
        let land = self.ground(pos);
        self.player.on_piece = floor > land && pos.y - floor < 0.45;
        let (ground, max_stamina) = (land.max(floor), self.max_stamina());
        let p = &mut self.player;
        // Keep feet on the ground when walking downhill.
        if pos.y <= ground || (p.grounded && p.vel.y <= 0.0 && pos.y - ground < 0.45) { pos.y = ground; p.vel.y = 0.0; p.grounded = true; } else { p.grounded = false; }
        p.pos = pos;

        let face = if p.swing.is_some() || p.blocking || p.draw > 0.0 { Some((input.cam_yaw, 16.0)) } else if moving && p.dodge <= 0.0 { Some((wish.x.atan2(wish.y), 11.0)) } else { None };
        if let Some((yaw, rate)) = face { p.yaw += angle_diff(p.yaw, yaw) * (dt * rate).min(1.0); }
        let real = v.length();
        p.pace += ((real / 4.3).min(1.5) - p.pace) * (dt * 10.0).min(1.0);
        p.gait += real * dt * 2.1;
        p.stamina_wait -= dt;
        if p.stamina_wait < 0.0 { p.stamina += dt * if p.blocking { 4.5 } else { 15.0 } * if p.chill > 0.5 { 0.6 } else { 1.0 }; }
        p.stamina = p.stamina.min(max_stamina);
    }

    fn swing(&mut self, input: Input, dt: f32) {
        match self.player.swing {
            Some(mut s) => {
                s.t += dt;
                let hit = !s.done && s.t > s.len * 0.42;
                s.done |= hit;
                self.player.swing = (s.t <= s.len).then_some(s);
                if self.player.swing.is_none() { self.player.combo_wait = 0.5; }
                if hit && self.requests.is_none() && !self.hurl(&input) { self.strike(s.combo, input.aim); }
            }
            None => {
                self.player.combo_wait -= dt;
                let Weapon { speed, stamina, .. } = self.weapon();
                let digging = self.is_digging();
                if (input.attack || (digging && input.block)) && self.ammo().is_none() && !self.player.blocking && !self.is_building() && self.player.dodge <= 0.0 && !self.player.swimming && self.spend(stamina) {
                    self.events.push(Event::Swung);
                    // A shovel digs, fills up, or levels to where the digger stands.
                    let work = if input.sprint { LEVEL } else if input.block { FILL } else { DIG };
                    let p = &mut self.player;
                    if digging { p.swing = Some(Swing { t: 0.0, len: 0.62 / speed, combo: work, done: false }); return; }
                    p.combo = if p.combo_wait > 0.0 { (p.combo + 1) % 3 } else { 0 };
                    p.swing = Some(Swing { t: 0.0, len: if p.combo == 2 { 0.72 } else { 0.52 } / speed, combo: p.combo, done: false });
                }
            }
        }
    }

    fn strike(&mut self, combo: u8, aim: Option<(Vec3, Vec3)>) {
        let (pos, yaw, weapon) = (self.player.pos, self.player.yaw, self.weapon());
        let (power, knock) = if combo == 2 { (weapon.damage * 1.6, weapon.knock * 1.7) } else { (weapon.damage, weapon.knock) };
        let struck: Vec<usize> = self.creatures.iter().enumerate().filter(|(_, c)| {
            let (def, to) = (&self.content.creatures[&c.kind], c.pos - pos);
            c.alive() && def.temper != Temper::Folk && to.length() < weapon.reach + def.radius + if def.height > 3.0 { 1.0 } else { 0.0 } && angle_diff(yaw, to.x.atan2(to.z)).abs() < if weapon.thrust { 0.55 } else { 1.05 }
        }).map(|(i, _)| i).collect();
        for i in &struck { self.hit_creature(*i, power, pos, knock); if weapon.burns { self.creatures[*i].burn = 4.0; } }
        if !struck.is_empty() || (combo < DIG && self.chop_log(weapon)) { return; }
        let target = self.props_near(pos, 3.6).into_iter().filter(|q| {
            let (def, to) = (&self.content.props[&q.kind], q.pos - pos);
            def.hp > 0.0 && (combo < DIG || def.tool.as_deref() == Some("shovel") || def.tool.is_none()) && to.xz().length() < weapon.reach + def.radius * q.scale && angle_diff(yaw, to.x.atan2(to.z)).abs() < 0.9
        }).min_by(|a, b| a.pos.distance(pos).total_cmp(&b.pos.distance(pos)));
        let Some(q) = target else { if !self.grub_stump(weapon) && combo >= DIG { self.dig(combo, aim); } return };
        let def = &self.content.props[&q.kind];
        let tool = self.held().and_then(|i| self.content.items[i].tool.as_ref());
        if def.tool.is_some() && tool.is_none_or(|t| Some(&t.kind) != def.tool.as_ref() || t.tier < def.tier) { self.events.push(Event::WrongTool { tool: def.tool.clone().unwrap_or_default() }); return; }
        if def.tree.is_none() { self.mine(q, weapon.damage); return; }
        self.events.push(Event::Chop { at: q.pos + (pos - q.pos) * 0.3 + Vec3::Y * 1.1 });
        let lean = self.rng.range(-0.15, 0.15);
        self.hit_tree(q, weapon.damage * if combo == 2 { 1.6 } else { 1.0 }, yaw + lean, self.key.clone());
    }

    pub(crate) fn mine(&mut self, q: Prop, amount: f32) {
        let def = self.content.props[&q.kind].clone();
        let brittle = def.tool.is_none();
        if !brittle { self.events.push(Event::Chop { at: q.pos + Vec3::Y }); }
        let taken = self.damage.entry(q.id).or_default();
        *taken += amount;
        if *taken < def.hp { return; }
        self.damage.remove(&q.id); self.gone.insert(q.id);
        if def.regrow > 0.0 { self.regrow.insert(q.id, self.time + def.regrow); }
        if brittle { self.events.push(Event::Smashed { at: q.pos }); }
        if let Some(damage) = def.blast { self.fuses.push((q.pos + Vec3::Y * 0.4, 0.25, damage, self.key.clone())); }
        for (item, [lo, hi]) in def.drops { let n = lo + (self.rng.next() * f64::from(hi - lo + 1)) as u32; if n > 0 { self.drops.push(Drop { item, n, pos: q.pos + Vec3::Y, vel: Vec3::Y * 4.0, age: 0.0 }); } }
    }

    pub(crate) fn hit_tree(&mut self, q: Prop, amount: f32, yaw: f32, by: String) {
        let hp = self.content.props[&q.kind].hp;
        let taken = self.damage.entry(q.id).or_default();
        *taken += amount;
        if *taken >= hp { self.damage.remove(&q.id); self.gone.insert(q.id); self.stumps.insert(q.id); self.regrow.insert(q.id, self.time + DAY * 2.0); self.falling.push(Falling { prop: q, yaw, angle: 0.02, speed: 0.15, rest: 0.0, by }); }
    }

    /// A tree comes down here, felled by the player with key `by`. For trying things out.
    pub fn fell(&mut self, at: Vec3, yaw: f32, by: &str) {
        let Some(kind) = self.content.props.iter().find(|(_, d)| d.tree.is_some()).map(|(k, _)| k.clone()) else { return };
        self.falling.push(Falling { prop: Prop { id: (0, 0, 0), kind, pos: at, yaw: 0.0, scale: 1.0 }, yaw, angle: 0.02, speed: 0.15, rest: 0.0, by: by.into() });
    }
    pub(crate) fn fall_trees(&mut self, dt: f32) {
        let mut landed = Vec::new();
        for f in &mut self.falling {
            if f.rest > 0.0 { f.rest -= dt; continue; }
            f.speed += f.angle.sin() * 3.2 * dt;
            f.angle += f.speed * dt;
            let reach = self.content.props[&f.prop.kind].tree.unwrap_or(1.0) * f.prop.scale * 0.8;
            let tip = f.prop.pos + flat(forward(f.yaw)) * reach;
            let slope = (self.terrain.ground_at(f64::from(tip.x), f64::from(tip.z)) as f32 - f.prop.pos.y).atan2(reach);
            if f.angle > FRAC_PI_2 - slope - 0.12 { f.rest = 0.5; landed.push((f.prop.clone(), f.yaw, f.by.clone())); }
        }
        self.falling.retain(|f| f.rest == 0.0 || f.rest > 0.02);
        for (tree, yaw, by) in landed { self.land(&tree, yaw, &by); }
    }

    /// A falling tree hurts whoever is under it and can knock over the next one. It is no way around the owner of a house.
    fn land(&mut self, tree: &Prop, yaw: f32, by: &str) {
        let (def, dir) = (self.content.props[&tree.kind].clone(), forward(yaw));
        let len = def.tree.unwrap_or(1.0) * tree.scale;
        let under = |pos: Vec3, width: f32| { let d = pos.xz() - tree.pos.xz(); let along = d.dot(dir); along > 0.8 && along < len && d.perp_dot(dir).abs() < width };
        self.events.push(Event::TreeLanded { from: tree.pos, to: tree.pos + flat(dir) * len });
        for seat in self.present() { if under(self.player_at(seat).pos, 0.9) { self.seated(seat, |s| s.hurt(30.0, tree.pos, false)); } }
        let crushed: Vec<usize> = self.creatures.iter().enumerate().filter(|(_, c)| under(c.pos, 1.0 + self.content.creatures[&c.kind].radius)).map(|(i, _)| i).collect();
        for i in crushed { self.hit_creature(i, 70.0, tree.pos, 1.0); }
        let crushed: Vec<u32> = self.building.near(tree.pos, len + 2.0).filter(|p| under(p.pos, 1.3) && self.may_change(&p.owner, by)).map(|p| p.id).collect();
        for id in crushed { self.batter(id, 70.0); }
        for q in self.props_near(tree.pos, len) { if self.content.props[&q.kind].tree.is_some() && under(q.pos, 0.8) { self.hit_tree(q, 35.0, yaw, by.to_owned()); } }
        self.lay_log(tree, yaw, len, &def);
    }

    /// Things on the ground fall, roll and drift to whoever stands closest.
    pub(crate) fn collect(&mut self, dt: f32) {
        let mut drops = std::mem::take(&mut self.drops);
        for d in &mut drops {
            d.age += dt;
            let ground = self.ground(d.pos).max(-0.2).max(self.building.collide(&self.content, &mut d.pos.clone(), 0.05, 0.1).0);
            let taker = self.nearest(d.pos).map(|seat| (seat, self.player_at(seat).pos + Vec3::Y * 0.8)).filter(|(_, chest)| d.age > 0.7 && d.pos.distance(*chest) < 2.6);
            if let Some((_, chest)) = taker { d.pos = d.pos.lerp(chest, (dt * 9.0 / d.pos.distance(chest)).min(1.0)); }
            else if d.pos.y > ground + 0.02 || d.vel.y > 0.0 { d.vel.y -= 14.0 * dt; d.pos += d.vel * dt; d.pos.y = d.pos.y.max(ground); }
            let Some((seat, _)) = taker.filter(|(_, chest)| d.pos.distance(*chest) < 0.6) else { continue };
            let left = self.seated(seat, |s| {
                let left = s.bag.add(&s.content, &d.item, d.n);
                if left < d.n { s.events.push(Event::Picked { item: d.item.clone(), n: d.n - left }); }
                left
            });
            if left > 0 { d.age = -3.0; }
            d.n = left;
        }
        drops.retain(|d| d.n > 0);
        self.drops = drops;
    }

    /// Sun elevation driver: 0..1 over a day, 0.5 = noon.
    pub fn day(&self) -> f32 { (0.31 + self.time / DAY).fract() }
    pub fn is_night(&self) -> bool { !(0.25..0.75).contains(&self.day()) }
}

pub fn sun_dir(day: f32) -> Vec3 { let a = (day - 0.25) * TAU; Vec3::new(a.cos(), a.sin(), 0.42).normalize() }
