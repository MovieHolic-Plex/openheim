//! Where the game keeps its things: folders on a computer, the page's own storage in a browser.
use openheim_core::{content::Content, save, sim::Sim};
use std::{path::PathBuf, sync::Arc};

/// Content ready for use. `dir` is watched for edits; in a browser it is empty.
#[derive(Clone)]
pub struct Pack { pub content: Arc<Content>, pub print: u64, pub dir: PathBuf }

#[cfg(not(target_arch = "wasm32"))]
mod place {
    use super::*;
    use openheim_net::files;
    use std::path::Path;

    /// `content/` next to the working directory, the executable, or the source tree.
    pub fn content_dir() -> Result<PathBuf, String> {
        let exe = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("content")));
        [Some(PathBuf::from("content")), exe, Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../content"))].into_iter().flatten().find(|p| p.join("props.json").exists()).ok_or_else(|| "content directory not found".into())
    }
    /// The game's folder in the user's own data directory.
    fn data() -> Option<PathBuf> {
        let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        let dir = if cfg!(windows) { var("APPDATA") } else if cfg!(target_os = "macos") { Some(var("HOME")?.join("Library/Application Support")) } else { var("XDG_DATA_HOME").or_else(|| Some(var("HOME")?.join(".local/share"))) };
        Some(dir?.join("openheim"))
    }
    fn open(dir: PathBuf) -> Result<Pack, String> { Ok(Pack { content: Arc::new(Content::load(&dir)?), print: files::fingerprint(&dir)?, dir }) }
    pub fn own() -> Result<Pack, String> { open(content_dir()?) }
    pub fn fetched(packed: &[u8]) -> Result<Pack, String> { open(files::unpack(packed, &data().unwrap_or_else(|| std::env::temp_dir().join("openheim")).join("servers"))?) }

    /// A small file of the game's own.
    pub fn read(name: &str) -> Option<String> { std::fs::read_to_string(data()?.join(name)).ok() }
    pub fn write(name: &str, text: &str) {
        let Some(dir) = data() else { return };
        if let Err(e) = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join(name), text)) { eprintln!("{name}: {e}"); }
    }
    /// The saved world, or a new one, and the file it is kept in. A file that cannot be read is left alone and the next name is used.
    pub fn open_world(seed: i32, content: Arc<Content>, new: bool) -> Result<(Sim, Option<PathBuf>), String> {
        let Some(dir) = data() else { eprintln!("no user data directory: this world will not be saved"); return Ok((Sim::new(seed, content), None)) };
        if new { save::retire(&dir.join("world.json"))?; }
        for n in 1..100 {
            let file = dir.join(if n == 1 { "world.json".into() } else { format!("world-{n}.json") });
            match save::load(&file, content.clone()) {
                Ok(sim) => return Ok((sim.unwrap_or_else(|| Sim::new(seed, content)), Some(file))),
                Err(e) => eprintln!("could not load {e}"),
            }
        }
        Err(format!("too many unreadable worlds in {}", dir.display()))
    }
    pub fn save_world(sim: &Sim, file: &Path) -> Result<(), String> { save::store(sim, file) }
    /// Every RandomState is seeded by the operating system.
    pub fn random() -> u64 { use std::hash::{BuildHasher, RandomState}; RandomState::new().hash_one(0) }
    /// Servers other than the listed ones, for trying things out.
    pub fn server() -> Option<String> { None }
}

#[cfg(target_arch = "wasm32")]
mod place {
    use super::*;
    use openheim_net::files;
    use std::{path::Path, sync::OnceLock};

    static OWN: OnceLock<Pack> = OnceLock::new();
    fn storage() -> Option<web_sys::Storage> { web_sys::window()?.local_storage().ok()? }

    /// The content came with the page.
    pub fn bring(packed: &[u8]) -> Result<(), String> { let _ = OWN.set(fetched(packed)?); Ok(()) }
    pub fn own() -> Result<Pack, String> { OWN.get().cloned().ok_or_else(|| "the content is not here yet".into()) }
    pub fn fetched(packed: &[u8]) -> Result<Pack, String> {
        let files = files::open(packed)?;
        Ok(Pack { content: Arc::new(Content::parse(&files)?), print: files::hash(&files), dir: PathBuf::new() })
    }
    pub fn read(name: &str) -> Option<String> { storage()?.get_item(name).ok()? }
    pub fn write(name: &str, text: &str) { if storage().is_none_or(|s| s.set_item(name, text).is_err()) { crate::web::log(&format!("{name} could not be kept")); } }
    pub fn open_world(seed: i32, content: Arc<Content>, _new: bool) -> Result<(Sim, Option<PathBuf>), String> {
        for n in 1..100 {
            let name = if n == 1 { "world.json".into() } else { format!("world-{n}.json") };
            let Some(text) = read(&name) else { return Ok((Sim::new(seed, content), Some(name.into()))) };
            match save::parse(&text, content.clone()) { Ok(sim) => return Ok((sim, Some(name.into()))), Err(e) => crate::web::log(&format!("could not load {name}: {e}")) }
        }
        Err("too many unreadable worlds".into())
    }
    pub fn save_world(sim: &Sim, file: &Path) -> Result<(), String> { write(&file.to_string_lossy(), &save::text(sim)?); Ok(()) }
    /// From the browser's own source; the standard library's is the same for everyone here.
    pub fn random() -> u64 {
        let mut b = [0; 8];
        web_sys::window().and_then(|w| w.crypto().ok()).and_then(|c| c.get_random_values_with_u8_array(&mut b).ok()).expect("the browser has a source of randomness");
        u64::from_le_bytes(b)
    }
    /// `?server=localhost:27700` in the address bar.
    pub fn server() -> Option<String> { let query = web_sys::window()?.location().search().ok()?; web_sys::UrlSearchParams::new_with_str(&query).ok()?.get("server") }
}
pub use place::*;
