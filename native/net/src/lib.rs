//! Playing together over TCP. `host` runs a world for others, `link` joins one.
//! The host decides everything; a player's own movement is also predicted on their computer so that it feels immediate.
#[cfg(not(target_arch = "wasm32"))]
pub mod desk;
pub mod files;
#[cfg(not(target_arch = "wasm32"))]
pub mod host;
pub mod link;
#[cfg(not(target_arch = "wasm32"))]
mod web;
pub mod wire;

use glam::Vec3;
use openheim_core::{creatures::{Arrow, Creature, Ring}, inventory::Stack, sim::{Drop, Event, Falling, Input, Player, Request}, terrain::{PropId, Spot}, wilds::Log};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::io::{self, Read, Write};

/// Raise this whenever a message changes shape. `tests/protocol.rs` notices when it was forgotten.
pub const PROTOCOL: u32 = 4;
pub const PORT: u16 = 27700;
const MAGIC: [u8; 4] = *b"OPNH";
/// Seconds between two frames from the host.
pub const TICK: f32 = 1.0 / 30.0;
pub const NAME_LENGTH: usize = 16;
pub const TEXT_LENGTH: usize = 200;
/// Largest message each side accepts.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const FROM_CLIENT: usize = 64 << 10;
pub(crate) const FROM_SERVER: usize = 32 << 20;

/// One stretch of a player's own time. `dt` is theirs, so that both sides calculate the same movement.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Step { pub seq: u32, pub dt: f32, pub input: Input, pub glide: bool, pub selected: u8 }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ToServer {
    /// How is it going? Answered with `Info`.
    Ask,
    Join { key: String, name: String, password: String, content: u64 },
    Steps(Vec<Step>),
    Do(Request),
    /// The piece in hand and its turn.
    Build { kind: String, yaw: f32 },
    /// Something for everyone, or a command when it begins with a slash.
    Say(String),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Info { pub name: String, pub players: u32, pub most: u32, pub locked: bool }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum No { Full, WrongPassword, Kicked, Banned }

/// A line in the chat. Only the first is a player's; the rest comes from the server and is put into words by the game.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Word {
    Said { id: u32, name: String, text: String },
    /// Who is here, with their numbers.
    Here(Vec<(u32, String)>),
    /// What to write into `admins.txt` to make this player an admin.
    Mark(String),
    Kicked(String), Banned(String), Unbanned(String), Bans(Vec<String>),
    /// Whom the receiver lets change what they built; and somebody who now lets them.
    Trusted(Vec<String>), TrustedBy(String),
    /// Who built the nearest piece, if it is anybody's.
    Builder(Option<String>),
    Nobody(String), NotAdmin, Unknown, TooFast,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ToClient {
    Info(Info),
    Refused(No),
    /// Every content file, packed by `files`. Sent before `World` when the player's own differ, and again after an edit.
    Content(Vec<u8>),
    World(World),
    Frame(Box<Frame>),
    /// The server stops for a moment, usually for an update.
    Restarting,
    Word(Word),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Built { pub id: u32, pub kind: String, pub pos: Vec3, pub yaw: f32, pub hp: f32, pub support: f32, pub open: bool, /// Number of the builder, 0 when it is everyone's.
    pub owner: u32, /// When its crop was planted.
    pub born: f32 }
/// Everything that differs from what the seed gives.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct World { pub you: u32, /// The receiver's name, which differs from the one they asked for when somebody here already has it.
    pub name: String, pub seed: i32, pub pieces: Vec<Built>, pub gone: Vec<PropId>, pub stumps: Vec<PropId>, /// Raised and lowered ground in centimetres.
    pub ground: Vec<(Spot, i16)> }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Change { Piece(Built), Lost(u32), Gone(PropId), Regrown(PropId), Stump(PropId), Cleared(PropId), Ground(Vec<(Spot, i16)>) }
pub type Slots = Vec<Option<Stack>>;
/// The receiver's own state after their step `ack`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Own {
    pub ack: u32, pub player: Player, pub asleep: bool, pub chest: Option<(u32, Slots)>,
    /// Only when it changed.
    pub bag: Option<Slots>,
    /// Numbers of the builders whose pieces the receiver may change. Only when it changed.
    pub rights: Option<Vec<u32>>,
    pub events: Vec<Event>, pub talk: Option<u32>, pub mark: Option<Vec3>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Other { pub id: u32, pub name: String, pub player: Player, pub held: Option<String>, pub shield: Option<String> }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Frame {
    pub tick: u32, pub time: f32, pub own: Own, pub others: Vec<Other>, pub changes: Vec<Change>,
    /// Only when they changed.
    pub drops: Option<Vec<Drop>>, pub logs: Option<Vec<Log>>,
    pub creatures: Vec<Creature>, pub rings: Vec<Ring>, pub arrows: Vec<Arrow>, pub falling: Vec<Falling>, pub events: Vec<Event>,
}

fn bad(e: impl std::fmt::Display) -> io::Error { io::Error::new(io::ErrorKind::InvalidData, e.to_string()) }

/// A message with its length in front.
pub(crate) fn pack<T: Serialize>(message: &T) -> Vec<u8> {
    let mut out = postcard::to_extend(message, vec![0; 4]).expect("messages can always be encoded");
    let n = (out.len() - 4) as u32;
    out[..4].copy_from_slice(&n.to_le_bytes());
    out
}
pub(crate) fn receive<T: DeserializeOwned>(from: &mut impl Read, most: usize) -> io::Result<T> {
    let mut n = [0; 4];
    from.read_exact(&mut n)?;
    let n = u32::from_le_bytes(n) as usize;
    if n > most { return Err(bad("the message is too long")); }
    // Grows with what really arrives, not with what was announced.
    let mut bytes = vec![];
    if from.take(n as u64).read_to_end(&mut bytes)? < n { return Err(io::ErrorKind::UnexpectedEof.into()); }
    postcard::from_bytes(&bytes).map_err(bad)
}
/// Both sides begin with this, whatever their version.
pub(crate) fn greet(to: &mut impl Write) -> io::Result<()> {
    let mut b = MAGIC.to_vec();
    b.extend(PROTOCOL.to_le_bytes());
    to.write_all(&b)
}
/// The other side's protocol number.
pub(crate) fn greeting(from: &mut impl Read) -> io::Result<u32> {
    let mut b = [0; 8];
    from.read_exact(&mut b)?;
    if b[..4] != MAGIC { return Err(bad("this is not an Openheim server")); }
    Ok(u32::from_le_bytes([b[4], b[5], b[6], b[7]]))
}
/// Adds the usual port to an address without one.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn with_port(address: &str) -> String {
    let a = address.trim();
    match a.rsplit_once(':') {
        Some((host, port)) if port.parse::<u16>().is_ok() && (!host.contains(':') || host.ends_with(']')) => a.to_owned(),
        Some(_) if !a.starts_with('[') => format!("[{a}]:{PORT}"),
        _ => format!("{a}:{PORT}"),
    }
}
/// Letters that cannot be seen.
const BLANK: [char; 4] = ['\u{115f}', '\u{1160}', '\u{3164}', '\u{ffa0}'];
/// One line without anything that would upset the lines around it.
pub fn clean_text(text: &str) -> String {
    let odd = |c: char| c.is_control() || BLANK.contains(&c) || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
    text.chars().filter(|c| !odd(*c)).take(TEXT_LENGTH).collect::<String>().trim().to_owned()
}
/// A name fit to be shown to others.
pub fn clean_name(name: &str) -> String {
    let n: String = name.chars().filter(|c| (c.is_alphanumeric() && !BLANK.contains(c)) || " _-.".contains(*c)).take(NAME_LENGTH).collect();
    let n = n.trim();
    if n.is_empty() { "Keeper".into() } else { n.to_owned() }
}
