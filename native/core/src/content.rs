//! Loads `content/*.json`. Edited files are picked up while the game runs.
use crate::{body::Body, shape::Prim};
use glam::Vec3;
use indexmap::IndexMap;
use serde::{Deserialize, de::DeserializeOwned};
use std::{collections::HashMap, path::{Path, PathBuf}, time::SystemTime};

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PropDef {
    /// Seconds until a gathered prop returns.
    #[serde(default)]
    pub regrow: f32,
    /// [Korean, English]
    pub name: [String; 2],
    #[serde(default)]
    pub hp: f32,
    pub tool: Option<String>,
    #[serde(default)]
    pub tier: i32,
    #[serde(default)]
    pub radius: f32,
    /// Trunk length; present only on things that topple.
    pub tree: Option<f32>,
    #[serde(default)]
    pub clump: bool,
    pub max_slope: Option<f64>,
    /// Turned by no more than this many radians, for things the wind has bent.
    pub turn: Option<f32>,
    #[serde(default)]
    pub drops: HashMap<String, [u32; 2]>,
    #[serde(default)]
    pub gather: HashMap<String, u32>,
    pub light: Option<Vec3>,
    /// Goes off with this much damage when it breaks.
    pub blast: Option<f32>,
    /// Breathes fire now and then: damage to whoever stands beside it.
    pub vent: Option<f32>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Food { pub hp: f32, pub stamina: f32, pub heal: f32, /// Seconds it lasts.
    pub time: f32, /// Keeps the cold out while it lasts.
    #[serde(default)] pub warm: bool }
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Weapon {
    pub damage: f32, pub speed: f32, #[serde(default)] pub reach: f32, pub stamina: f32,
    /// How hard it shoves.
    #[serde(default = "shove")] pub knock: f32,
    /// Stabs: a narrow hit instead of a sweep.
    #[serde(default)] pub thrust: bool,
    /// Sets what it hits on fire.
    #[serde(default)] pub burns: bool,
}
fn shove() -> f32 { 1.0 }
#[derive(Clone, Debug, Deserialize)]
pub struct Tool { pub kind: String, pub tier: i32 }

#[derive(Clone, Debug, Deserialize)]
pub struct ItemDef {
    /// [Korean, English]
    pub name: [String; 2],
    pub desc: Option<[String; 2]>,
    #[serde(default = "one")]
    pub stack: u32,
    pub recipe: Option<IndexMap<String, u32>>,
    #[serde(default = "one")]
    pub yields: u32,
    pub station: Option<String>,
    pub food: Option<Food>,
    pub weapon: Option<Weapon>,
    /// A bow's arrows: the item it shoots. Hold to draw, let go to shoot.
    pub ammo: Option<String>,
    pub tool: Option<Tool>,
    /// "hand" or "off"
    pub equip: Option<String>,
    pub block: Option<f32>,
    /// Holding it switches to building.
    #[serde(default)]
    pub builder: bool,
    /// Used at the Tolling Ring, it wakes this creature.
    pub summons: Option<String>,
    /// Used beside this prop instead of at the ring.
    #[serde(rename = "summonsAt")] pub summons_at: Option<String>,
    /// Thrown with the attack button; bursts with this much damage.
    pub throws: Option<f32>,
    /// Carrying it keeps the cold out.
    #[serde(default)] pub warm: bool,
    /// Using it marks the nearest prop of this kind.
    pub marks: Option<String>,
    /// Carrying it lets you glide.
    #[serde(default)]
    pub glide: bool,
}
fn one() -> u32 { 1 }

/// Rules of a building piece; its look is models/piece/<id>.json. Origin = bottom centre, +Z = front, grid unit 2 m.
#[derive(Clone, Debug, Deserialize)]
pub struct PieceDef {
    pub name: [String; 2], pub cost: IndexMap<String, u32>, pub hp: f32,
    /// Share of support kept when another piece carries this one.
    #[serde(default = "span")] pub span: f32,
    /// Points that click onto the snap points of other pieces.
    #[serde(default)] pub snaps: Vec<Vec3>,
    /// Collision [centre x, y, z, width, height, depth].
    pub boxes: Vec<[f32; 6]>,
    /// Walkable slope from the front (first height) to the back (second).
    pub ramp: Option<[f32; 2]>,
    /// Furniture: stands on something and carries nothing.
    #[serde(default)] pub grounded: bool,
    pub station: Option<String>, pub near: Option<String>,
    /// Grows this many of an item, and the seconds that takes.
    pub crop: Option<(String, u32, f32)>,
    /// "door", "bed", "chest" or "harvest"
    #[serde(rename = "use")] pub action: Option<String>,
    #[serde(rename = "doorBox")] pub door_box: Option<[f32; 6]>,
    /// Hinge of the door leaf (models/piece/<id>-leaf.json).
    pub leaf: Option<Vec3>,
    #[serde(default)] pub cover: bool, #[serde(default)] pub fire: bool, #[serde(default)] pub lamp: bool,
}
fn span() -> f32 { 0.8 }

#[derive(Clone, Debug)]
pub struct Content {
    pub items: IndexMap<String, ItemDef>,
    pub stations: HashMap<String, [String; 2]>,
    pub pieces: IndexMap<String, PieceDef>,
    /// Characters and creatures by name; "keeper" is the player.
    pub bodies: HashMap<String, Body>,
    pub creatures: IndexMap<String, crate::creatures::CreatureDef>,
    pub props: HashMap<String, PropDef>,
    pub spawns: HashMap<String, Vec<(String, f64)>>,
    /// What a shovel turns up in each region, and how likely.
    pub digs: HashMap<String, Vec<(String, f32)>>,
    pub models: HashMap<String, Vec<Prim>>,
}

/// Paths below the content folder, and their text.
pub type Files = Vec<(String, String)>;
/// Every .json below `dir`, in a fixed order and with the same line ends on every system.
pub fn gather(dir: &Path) -> Result<Files, String> {
    fn walk(root: &Path, dir: &Path, out: &mut Files) -> std::io::Result<()> {
        for e in std::fs::read_dir(dir)? {
            let path = e?.path();
            // Whatever tools leave behind is not content.
            if path.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')) { continue; }
            if path.is_dir() { walk(root, &path, out)?; }
            else if path.extension().is_some_and(|x| x == "json") {
                let name = path.strip_prefix(root).expect("below the root").iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("/");
                out.push((name, std::fs::read_to_string(&path)?.replace('\r', "")));
            }
        }
        Ok(())
    }
    let mut files = vec![];
    walk(dir, dir, &mut files).map_err(|e| format!("{}: {e}", dir.display()))?;
    files.sort();
    Ok(files)
}

impl Content {
    pub fn load(dir: &Path) -> Result<Self, String> { Self::parse(&gather(dir)?) }
    /// From files that are already in memory.
    pub fn parse(files: &Files) -> Result<Self, String> {
        fn read<T: DeserializeOwned>(files: &Files, file: &str) -> Result<T, String> {
            let (_, text) = files.iter().find(|f| f.0 == file).ok_or_else(|| format!("{file} is missing"))?;
            serde_json::from_str(text).map_err(|e| format!("{file}: {e}"))
        }
        /// Every file of a folder, keyed by its name.
        fn folder<T: DeserializeOwned>(files: &Files, name: &str) -> Result<HashMap<String, T>, String> {
            files.iter().filter_map(|(path, text)| Some((path, path.strip_prefix(name)?.strip_prefix('/')?.strip_suffix(".json").filter(|id| !id.contains('/'))?, text)))
                .map(|(path, id, text)| Ok((id.to_owned(), serde_json::from_str(text).map_err(|e| format!("{path}: {e}"))?))).collect()
        }
        let mut models = HashMap::new();
        for kind in ["prop", "item", "piece"] { models.extend(folder::<Vec<Prim>>(files, &format!("models/{kind}"))?.into_iter().map(|(id, m)| (format!("{kind}/{id}"), m))); }
        let c = Self { items: read(files, "items.json")?, stations: read(files, "stations.json")?, pieces: read(files, "pieces.json")?, bodies: folder(files, "bodies")?, creatures: read(files, "creatures.json")?, props: read(files, "props.json")?, spawns: read(files, "spawns.json")?, digs: read(files, "digs.json")?, models };
        for (biome, list) in &c.digs { for (id, _) in list { if !c.items.contains_key(id) { return Err(format!("digs.json: {biome} names unknown item \"{id}\"")); } } }
        for (biome, list) in &c.spawns { for (id, _) in list {
            if !c.props.contains_key(id) { return Err(format!("spawns.json: {biome} names unknown prop \"{id}\"")); }
        } }
        if !c.bodies.contains_key("keeper") { return Err("bodies/keeper.json is missing".into()); }
        for (name, b) in &c.bodies { b.validate().map_err(|e| format!("bodies/{name}.json: {e}"))?; }
        for (id, d) in &c.creatures {
            if !c.bodies.contains_key(id) { return Err(format!("bodies/{id}.json is missing")); }
            for i in d.drops.keys() { if !c.items.contains_key(i) { return Err(format!("creatures.json: {id} drops unknown item \"{i}\"")); } }
            for i in d.trades.iter().flat_map(|t| t.give.keys().chain(std::iter::once(&t.get.0))) { if !c.items.contains_key(i) { return Err(format!("creatures.json: {id} trades unknown item \"{i}\"")); } }
            for w in d.attacks.iter().filter_map(|a| a.what.as_ref()) { if !c.creatures.contains_key(w) { return Err(format!("creatures.json: {id} summons unknown creature \"{w}\"")); } }
        }
        for (id, d) in &c.pieces {
            if !c.models.contains_key(&format!("piece/{id}")) || (d.leaf.is_some() && !c.models.contains_key(&format!("piece/{id}-leaf"))) { return Err(format!("models/piece/{id}.json is missing")); }
            for i in d.cost.keys().chain(d.crop.iter().map(|k| &k.0)) { if !c.items.contains_key(i) { return Err(format!("pieces.json: {id} needs unknown item \"{i}\"")); } }
        }
        for (id, d) in &c.items {
            if !c.models.contains_key(&format!("item/{id}")) { return Err(format!("models/item/{id}.json is missing")); }
            if let Some(w) = d.summons.as_ref().filter(|w| !c.creatures.contains_key(*w)) { return Err(format!("items.json: {id} summons unknown creature \"{w}\"")); }
            for p in d.summons_at.iter().chain(&d.marks) { if !c.props.contains_key(p) { return Err(format!("items.json: {id} names unknown prop \"{p}\"")); } }
            for i in d.recipe.iter().flat_map(|r| r.keys()).chain(&d.ammo) { if !c.items.contains_key(i) { return Err(format!("items.json: {id} needs unknown item \"{i}\"")); } }
        }
        for (id, d) in &c.props { for i in d.drops.keys().chain(d.gather.keys()) { if !c.items.contains_key(i) { return Err(format!("props.json: {id} gives unknown item \"{i}\"")); } } }
        for id in c.props.keys() { if !c.models.contains_key(&format!("prop/{id}")) { return Err(format!("models/prop/{id}.json is missing")); } }
        for d in c.pieces.values() { for s in d.station.iter().chain(&d.near) { if !c.stations.contains_key(s) { return Err(format!("pieces.json: unknown station \"{s}\"")); } } }
        for d in c.items.values() { if let Some(s) = &d.station && !c.stations.contains_key(s) { return Err(format!("items.json: unknown station \"{s}\"")); } }
        Ok(c)
    }
}

/// Newest modification time in the content directory; compare to detect edits.
pub fn stamp(dir: &PathBuf) -> Option<SystemTime> {
    std::fs::read_dir(dir).ok()?.filter_map(|e| { let e = e.ok()?; if e.file_type().ok()?.is_dir() { stamp(&e.path()) } else { e.metadata().ok()?.modified().ok() } }).max()
}
