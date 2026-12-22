//! Who may come in and who keeps order. Players are known by a mark, a hash of their secret key; the key itself is never written down here.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::VecDeque, fs, io::Write, net::IpAddr, path::PathBuf, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

use crate::No;

/// How long someone who was kicked stays out.
const KICKED: Duration = Duration::from_secs(5 * 60);
/// A new key is quickly made, so a ban covers the address too. Addresses change hands: that part ends after a week.
const ADDRESS_DAYS: u64 = 7;
/// People who left and can still be banned.
const RECENT: usize = 30;

pub fn mark(key: &str) -> String { Sha256::digest(key)[..16].iter().map(|b| format!("{b:02x}")).collect() }

#[derive(Clone, Debug, PartialEq)]
pub struct Person { pub name: String, pub mark: String, pub address: IpAddr }
#[derive(Clone, Serialize, Deserialize)]
struct Ban { name: String, mark: String, address: Option<IpAddr>, /// Seconds since 1970 until which the address is banned too.
    until: u64 }

/// Keeps `bans.json` and reads `admins.txt` in one folder; without a folder there are no admins and bans end with the server.
pub struct Desk { dir: Option<PathBuf>, bans: Vec<Ban>, kicked: Vec<(Person, Instant)>, recent: VecDeque<Person> }

fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
/// Everyone behind a tunnel or on this machine has a loopback address; it says nothing about who they are.
fn telling(a: IpAddr) -> Option<IpAddr> { Some(a).filter(|a| !a.is_loopback()) }
fn same(a: &str, b: &str) -> bool { a.to_lowercase() == b.to_lowercase() }

impl Desk {
    /// Fails when the list of bans cannot be read, rather than letting everyone back in.
    pub fn open(dir: Option<PathBuf>) -> Result<Self, String> {
        let bans = match dir.as_ref().map(|d| d.join("bans.json")) {
            Some(f) if f.exists() => fs::read(&f).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string())).map_err(|e| format!("{}: {e}", f.display()))?,
            _ => vec![],
        };
        Ok(Self { dir, bans, kicked: vec![], recent: VecDeque::new() })
    }
    /// `admins.txt` has a mark at the start of each line. Read every time, so that a change counts at once.
    pub fn is_admin(&self, mark: &str) -> bool {
        let Some(text) = self.dir.as_ref().and_then(|d| fs::read_to_string(d.join("admins.txt")).ok()) else { return false };
        text.lines().any(|l| l.split_whitespace().next() == Some(mark))
    }
    /// Why this person has to stay outside, if they have to.
    pub fn refuses(&mut self, p: &Person) -> Option<No> {
        if self.is_admin(&p.mark) { return None; }
        let at = telling(p.address);
        if self.bans.iter().any(|b| b.mark == p.mark || (at.is_some() && b.address == at && now() < b.until)) { return Some(No::Banned); }
        self.kicked.retain(|(_, t)| t.elapsed() < KICKED);
        self.kicked.iter().any(|(k, _)| k.mark == p.mark || (at.is_some() && telling(k.address) == at)).then_some(No::Kicked)
    }
    pub fn kick(&mut self, p: Person) { self.kicked.push((p, Instant::now())); }
    pub fn ban(&mut self, p: &Person) {
        self.bans.retain(|b| b.mark != p.mark);
        self.bans.push(Ban { name: p.name.clone(), mark: p.mark.clone(), address: telling(p.address), until: now() + ADDRESS_DAYS * 86400 });
        self.store();
    }
    /// Forgives everyone of that name. False when there is nobody.
    pub fn unban(&mut self, name: &str) -> bool {
        let n = self.bans.len();
        self.bans.retain(|b| !same(&b.name, name));
        let found = self.bans.len() < n;
        if found { self.store(); }
        found
    }
    pub fn banned(&self) -> Vec<String> { self.bans.iter().map(|b| b.name.clone()).collect() }
    pub fn left(&mut self, p: Person) {
        self.recent.retain(|r| r.mark != p.mark);
        self.recent.push_front(p);
        self.recent.truncate(RECENT);
    }
    /// Whoever of that name left last.
    pub fn who_left(&self, name: &str) -> Option<Person> { self.recent.iter().find(|p| same(&p.name, name)).cloned() }

    fn store(&self) {
        let Some(dir) = &self.dir else { return };
        let (file, fresh) = (dir.join("bans.json"), dir.join("bans.json.tmp"));
        let bytes = serde_json::to_vec_pretty(&self.bans).expect("plain data");
        let done = fs::create_dir_all(dir).and_then(|()| fs::File::create(&fresh)).and_then(|mut f| { f.write_all(&bytes)?; f.sync_all() }).and_then(|()| fs::rename(&fresh, &file));
        if let Err(e) = done { eprintln!("could not save the bans: {e}"); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn person(name: &str, key: &str, ip: &str) -> Person { Person { name: name.into(), mark: mark(key), address: ip.parse().unwrap() } }

    #[test]
    fn bans_outlive_the_server_and_a_new_key() {
        let dir = std::env::temp_dir().join(format!("openheim-desk-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut d = Desk::open(Some(dir.clone())).unwrap();
        let troll = person("Troll", "a", "203.0.113.5");
        d.ban(&troll);
        let mut d = Desk::open(Some(dir.clone())).unwrap();
        for p in [&troll, &person("Other", "b", "203.0.113.5"), &person("Troll", "a", "203.0.113.9")] { assert_eq!(d.refuses(p), Some(No::Banned)); }
        assert_eq!(d.refuses(&person("Troll", "c", "203.0.113.9")), None, "a name alone proves nothing");
        d.bans[0].until = 0;
        assert_eq!(d.refuses(&person("Other", "b", "203.0.113.5")), None, "the address is free again");
        assert_eq!(d.refuses(&troll), Some(No::Banned));
        fs::write(dir.join("admins.txt"), format!("# keepers\n{}  the owner\n", troll.mark)).unwrap();
        assert_eq!(d.refuses(&troll), None, "admins always get in");
        fs::remove_file(dir.join("admins.txt")).unwrap();
        assert!(d.unban("troll") && !d.unban("troll") && d.refuses(&troll).is_none());
        fs::write(dir.join("bans.json"), "[{").unwrap();
        assert!(Desk::open(Some(dir.clone())).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn neighbours_on_this_machine_are_told_apart() {
        let mut d = Desk::open(None).unwrap();
        d.kick(person("A", "a", "127.0.0.1"));
        assert_eq!((d.refuses(&person("A", "a", "127.0.0.1")), d.refuses(&person("B", "b", "127.0.0.1"))), (Some(No::Kicked), None));
    }
}
