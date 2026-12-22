//! Saving and loading a world as versioned JSON. Creatures are not saved.
use crate::{building::CHEST_SLOTS, content::Content, inventory::{HOTBAR, Inventory, SLOTS, Stack}, sim::{Drop, MEALS, Meal, Player, Sim}, terrain::{PropId, Spot}};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fs, io::{ErrorKind, Write}, path::{Path, PathBuf}, sync::Arc};

/// Raise when older games could no longer read the file correctly.
const VERSION: u32 = 3;

type Slots = Vec<Option<Stack>>;

#[derive(Serialize, Deserialize)]
struct Save {
    version: u32, seed: i32, time: f32, player: SavedPlayer,
    #[serde(default)] bag: Slots,
    #[serde(default)] selected: usize,
    #[serde(default)] pieces: Vec<SavedPiece>,
    /// Missing props, and when they grow back if they do.
    #[serde(default)] gone: Vec<(PropId, Option<f32>)>,
    #[serde(default)] damage: Vec<(PropId, f32)>,
    #[serde(default)] drops: Vec<SavedDrop>,
    #[serde(default)] spawn: Option<Vec3>,
    /// Everyone who ever joined, whether playing right now or not. Since version 2.
    #[serde(default)] guests: Vec<SavedGuest>,
    #[serde(default)] trust: HashMap<String, Vec<(String, String)>>,
    /// Raised and lowered ground in centimetres. Since version 3.
    #[serde(default)] ground: Vec<(Spot, i16)>,
    /// Felled trees whose stumps are still there.
    #[serde(default)] stumps: Vec<PropId>,
    #[serde(default)] mark: Option<Vec3>,
}
#[derive(Serialize, Deserialize)]
struct SavedGuest { key: String, name: String, player: SavedPlayer, #[serde(default)] bag: Slots, #[serde(default)] selected: usize, #[serde(default)] spawn: Option<Vec3>, #[serde(default)] mark: Option<Vec3> }
#[derive(Serialize, Deserialize)]
struct SavedPlayer { pos: Vec3, yaw: f32, hp: f32, stamina: f32, #[serde(default)] meals: Vec<SavedMeal> }
#[derive(Serialize, Deserialize)]
struct SavedMeal { item: String, left: f32 }
#[derive(Serialize, Deserialize)]
struct SavedDrop { item: String, n: u32, pos: Vec3 }
#[derive(Serialize, Deserialize)]
struct SavedPiece { kind: String, pos: Vec3, yaw: f32, hp: f32, #[serde(default)] open: bool, #[serde(default)] store: Option<Slots>, #[serde(default)] owner: String, #[serde(default)] born: f32 }
/// The part every version shares.
#[derive(Deserialize)]
struct Header { version: u32 }

impl SavedPlayer {
    fn of(p: &Player) -> Self { Self { pos: p.pos, yaw: p.yaw, hp: p.hp, stamina: p.stamina, meals: p.meals.iter().map(|m| SavedMeal { item: m.item.clone(), left: m.left }).collect() } }
    fn put(self, p: &mut Player, c: &Content) {
        (p.pos, p.yaw, p.hp, p.stamina) = (self.pos, self.yaw, self.hp, self.stamina);
        p.meals = self.meals.into_iter().filter(|m| c.items.contains_key(&m.item)).take(MEALS).map(|m| Meal { item: m.item, left: m.left }).collect();
    }
}

impl Save {
    fn of(sim: &Sim) -> Self {
        // A tree still on its way down has not dropped its wood: save it standing, one blow from falling.
        let toppling: Vec<_> = sim.falling.iter().filter(|f| f.rest == 0.0).map(|f| &f.prop).collect();
        let nearly = toppling.iter().map(|t| (t.id, sim.content.props.get(&t.kind).map_or(0.0, |d| d.hp - 1.0)));
        let ground = sim.terrain.changes();
        // Fallen trunks are kept as the wood in them.
        let logs = sim.logs.iter().flat_map(|l| l.loot.iter().map(|(item, n)| SavedDrop { item: item.clone(), n: *n, pos: l.pos }));
        Self {
            // Worlds without guests still open in older games.
            version: if !ground.is_empty() { VERSION } else if sim.others.is_empty() && sim.absent.is_empty() { 1 } else { 2 }, seed: sim.seed, time: sim.time,
            player: SavedPlayer::of(&sim.player),
            guests: sim.others.iter().chain(&sim.absent).map(|s| SavedGuest { key: s.key.clone(), name: s.name.clone(), player: SavedPlayer::of(&s.player), bag: s.bag.slots.clone(), selected: s.selected, spawn: s.spawn, mark: s.mark }).collect(),
            bag: sim.bag.slots.clone(), selected: sim.selected,
            pieces: sim.building.list.iter().map(|p| SavedPiece { kind: p.kind.clone(), pos: p.pos, yaw: p.yaw, hp: p.hp, open: p.open, store: p.store.as_ref().map(|s| s.slots.clone()), owner: p.owner.clone(), born: p.born }).collect(),
            gone: sim.gone.iter().filter(|id| !toppling.iter().any(|t| t.id == **id)).map(|id| (*id, sim.regrow.get(id).copied())).collect(),
            damage: sim.damage.iter().map(|(id, n)| (*id, *n)).chain(nearly).collect(),
            drops: sim.drops.iter().map(|d| SavedDrop { item: d.item.clone(), n: d.n, pos: d.pos }).chain(logs).collect(),
            stumps: sim.stumps.iter().filter(|id| !toppling.iter().any(|t| t.id == **id)).copied().collect(), ground, mark: sim.mark,
            spawn: sim.spawn, trust: sim.trust.clone(),
        }
    }

    fn into_sim(self, content: Arc<Content>) -> Sim {
        let c = content.clone();
        let slots = |saved: Slots, len: usize| { let mut s: Slots = saved.into_iter().map(|s| s.filter(|s| s.n > 0 && c.items.contains_key(&s.item))).collect(); s.resize(len, None); Inventory { slots: s } };
        let mut sim = Sim::new(self.seed, content);
        for (at, by) in self.ground { sim.terrain.raise(at, f32::from(by) / 100.0); }
        sim.stumps = self.stumps.into_iter().collect();
        sim.mark = self.mark;
        sim.time = self.time;
        self.player.put(&mut sim.player, &c);
        for g in self.guests {
            let mut seat = sim.fresh_seat(&g.key);
            g.player.put(&mut seat.player, &c);
            (seat.name, seat.bag, seat.selected, seat.spawn) = (g.name, slots(g.bag, SLOTS), g.selected.min(HOTBAR - 1), g.spawn);
            seat.mark = g.mark;
            sim.absent.push(seat);
        }
        sim.bag = slots(self.bag, SLOTS);
        sim.selected = self.selected.min(HOTBAR - 1);
        let mut drops = self.drops;
        for s in self.pieces {
            let mut store = s.store;
            if c.pieces.contains_key(&s.kind) {
                let p = sim.building.restore(&c, &s.kind, s.pos, s.yaw);
                (p.hp, p.open, p.owner, p.born) = (s.hp, s.open, s.owner, s.born);
                if let Some(chest) = &mut p.store { *chest = slots(store.take().unwrap_or_default(), CHEST_SLOTS); }
            }
            // The chest is gone from the game; what was in it is not.
            drops.extend(store.into_iter().flatten().flatten().map(|i| SavedDrop { item: i.item, n: i.n, pos: s.pos + Vec3::Y * 0.6 }));
        }
        let terrain = sim.terrain.clone();
        sim.building.reload(&c, &|p| terrain.ground_at(f64::from(p.x), f64::from(p.z)) as f32);
        for (id, back) in self.gone { sim.gone.insert(id); if let Some(t) = back { sim.regrow.insert(id, t); } }
        sim.damage = self.damage.into_iter().collect();
        sim.drops = drops.into_iter().filter(|d| d.n > 0 && c.items.contains_key(&d.item)).map(|d| Drop { item: d.item, n: d.n, pos: d.pos, vel: Vec3::ZERO, age: 0.0 }).collect();
        (sim.spawn, sim.trust) = (self.spawn, self.trust);
        sim
    }
}

fn beside(path: &Path, extension: &str) -> PathBuf { let mut p = path.as_os_str().to_owned(); p.push(extension); p.into() }
fn say(path: &Path, e: impl std::fmt::Display) -> String { format!("{}: {e}", path.display()) }

enum Failure { Missing, Corrupt(String), Other(String) }
fn read(path: &Path) -> Result<Save, Failure> {
    let bytes = fs::read(path).map_err(|e| if e.kind() == ErrorKind::NotFound { Failure::Missing } else { Failure::Other(say(path, e)) })?;
    let Header { version } = serde_json::from_slice(&bytes).map_err(|e| Failure::Corrupt(say(path, e)))?;
    if version > VERSION { return Err(Failure::Other(say(path, "saved by a newer version of the game"))); }
    serde_json::from_slice(&bytes).map_err(|e| Failure::Corrupt(say(path, e)))
}

/// Where the current file goes when it is replaced. A corrupt one must not push out the good backup.
fn backup(path: &Path) -> PathBuf { beside(path, if matches!(read(path), Err(Failure::Corrupt(_))) { ".broken" } else { ".bak" }) }

/// The world as JSON.
pub fn text(sim: &Sim) -> Result<String, String> {
    let text = serde_json::to_string(&Save::of(sim)).map_err(|e| e.to_string())?;
    // Not-a-number turns into null, which would not load again.
    serde_json::from_str::<Save>(&text).map_err(|e| format!("the world cannot be saved: {e}"))?;
    Ok(text)
}
pub fn parse(text: &str, content: Arc<Content>) -> Result<Sim, String> {
    let Header { version } = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if version > VERSION { return Err("saved by a newer version of the game".into()); }
    Ok(serde_json::from_str::<Save>(text).map_err(|e| e.to_string())?.into_sim(content))
}

/// Writes the world. The previous file stays as `.bak`; `path` itself is replaced in one step.
pub fn store(sim: &Sim, path: &Path) -> Result<(), String> {
    let bytes = text(sim)?.into_bytes();
    if let Some(dir) = path.parent() { fs::create_dir_all(dir).map_err(|e| say(dir, e))?; }
    let fresh = beside(path, ".tmp");
    fs::File::create(&fresh).and_then(|mut f| { f.write_all(&bytes)?; f.sync_all() }).map_err(|e| say(&fresh, e))?;
    if path.exists() { let old = backup(path); fs::copy(path, &old).map_err(|e| say(&old, e))?; }
    fs::rename(&fresh, path).map_err(|e| say(path, e))
}

/// Reads a world; `None` when there is none yet. A corrupt file falls back to its `.bak`. Changes nothing on disk.
pub fn load(path: &Path, content: Arc<Content>) -> Result<Option<Sim>, String> {
    let save = match read(path) {
        Ok(s) => s,
        Err(Failure::Missing) => return Ok(None),
        Err(Failure::Other(e)) => return Err(e),
        Err(Failure::Corrupt(e)) => read(&beside(path, ".bak")).map_err(|_| e)?,
    };
    Ok(Some(save.into_sim(content)))
}

/// Moves a world out of the way so that a new one can start. Retired worlds are numbered and never overwritten.
pub fn retire(path: &Path) -> Result<(), String> {
    if !path.exists() { return Ok(()); }
    let kept = (1..).map(|n| path.with_extension(format!("old{n}.json"))).find(|p| !p.exists()).expect("a free number");
    fs::rename(path, kept).map_err(|e| say(path, e))
}
