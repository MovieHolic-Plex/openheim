//! Openheim dedicated server.
//!   openheim-server [--port N] [--world FILE] [--name NAME] [--players N] [--password-file FILE] [--content DIR] [--seed N] [--building owner|everyone]
//!   openheim-server [--content DIR] --pack FILE     write the content as one file, for the browser
//!   openheim-server --ask ADDRESS     print how a running server is doing; fails when it does not answer
use openheim_core::{content::Content, save, sim::Sim};
use openheim_net::{files, PORT, TICK, host::{Config, Host}, wire};
use std::{net::TcpListener, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicBool, Ordering}}, time::{Duration, Instant}};

/// Seconds between automatic saves.
const AUTOSAVE: u64 = 60;

fn main() -> Result<(), String> {
    let (mut port, mut world, mut seed) = (PORT, PathBuf::from("world.json"), 20261);
    let mut config = Config { name: "Openheim".into(), password: String::new(), most: 10, content_dir: PathBuf::new(), desk: None };
    let (mut content, mut shared) = (None, false);
    let mut args = std::env::args().skip(1);
    while let Some(option) = args.next() {
        let value = args.next().ok_or_else(|| format!("{option} needs a value"))?;
        let number = |v: &str| v.parse::<i32>().map_err(|e| format!("{option}: {e}"));
        match option.as_str() {
            "--ask" => { let i = wire::ask(&value).map_err(|e| format!("{value}: {e:?}"))?; println!("{}: {} of {} players", i.name, i.players, i.most); return Ok(()); }
            "--pack" => { let (_, bytes) = files::pack(&content.map_or_else(find_content, Ok)?)?; return std::fs::write(&value, bytes).map_err(|e| format!("{value}: {e}")); }
            "--port" => port = value.parse().map_err(|e| format!("--port: {e}"))?,
            "--world" => world = value.into(),
            "--name" => config.name = value,
            "--players" => config.most = number(&value)?.clamp(1, 64) as u32,
            // Not on the command line, where every user of the machine could read it.
            "--password-file" => config.password = std::fs::read_to_string(&value).map_err(|e| format!("{value}: {e}"))?.trim().to_owned(),
            "--content" => content = Some(PathBuf::from(value)),
            // Among friends: everyone may change what the others built.
            "--building" => shared = match value.as_str() { "everyone" => true, "owner" => false, _ => return Err("--building is owner or everyone".into()) },
            "--seed" => seed = number(&value)?,
            _ => return Err(format!("unknown option {option}")),
        }
    }
    config.content_dir = content.map_or_else(find_content, Ok)?;
    // `admins.txt` and `bans.json` live next to the world.
    config.desk = Some(world.parent().unwrap_or(Path::new("")).to_owned());
    let rules = Arc::new(Content::load(&config.content_dir)?);
    let mut sim = save::load(&world, rules.clone())?.unwrap_or_else(|| Sim::new(seed, rules));
    sim.shared = shared;
    let listener = TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("port {port}: {e}"))?;
    let mut host = Host::open(sim, listener, config)?;
    println!("listening on {}, content {:016x}, world {}", host.address(), host.content(), world.display());

    let stop = Arc::new(AtomicBool::new(false));
    let asked = stop.clone();
    ctrlc::set_handler(move || asked.store(true, Ordering::SeqCst)).map_err(|e| e.to_string())?;
    let (step, mut next, mut saved, mut played) = (Duration::from_secs_f32(TICK), Instant::now(), Instant::now(), false);
    while !stop.load(Ordering::SeqCst) {
        host.tick();
        // Also once when the last player has left.
        let playing = host.players() > 0;
        if (playing && saved.elapsed().as_secs() >= AUTOSAVE) || (played && !playing) { saved = Instant::now(); if let Err(e) = save::store(&host.sim, &world) { eprintln!("could not save: {e}"); } }
        played = playing;
        next += step;
        let now = Instant::now();
        // After a long stall, do not rush through everything that was missed.
        if next + Duration::from_millis(250) < now { next = now; }
        std::thread::sleep(next.saturating_duration_since(now));
    }
    host.close();
    save::store(&host.sim, &world)?;
    println!("saved and stopped");
    Ok(())
}

/// `content/` next to the working directory, the executable, or the source tree.
fn find_content() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("content")));
    [Some(PathBuf::from("content")), exe, Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../content"))].into_iter().flatten().find(|p| p.join("props.json").exists()).ok_or_else(|| "content directory not found".into())
}
