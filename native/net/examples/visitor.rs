//! Joins a server, walks in circles for a while and tells what it sees: `cargo run -p openheim-net --example visitor -- ADDRESS SECONDS [NAME]`.
//! Lines typed meanwhile are said in the chat.
use glam::Vec2;
use openheim_core::{content::Content, sim::{Input, Sim}};
use openheim_net::{files, link::{Link, News, State, mirror}};
use std::{path::Path, sync::Arc, time::{Duration, Instant}};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (address, seconds) = (args.first().ok_or("an address, please")?, args.get(1).map_or(Ok(10.0), |s| s.parse::<f32>()).map_err(|e| e.to_string())?);
    let name = args.get(2).map_or("Visitor", String::as_str);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content");
    let mut content = Arc::new(Content::load(&dir)?);
    let mut sim = Sim::new(1, content.clone());
    let mut link = Link::new(address, &format!("visitor-{name}-0123456789"), name, "", files::fingerprint(&dir)?);
    let (type_in, typed) = std::sync::mpsc::channel();
    std::thread::spawn(move || for line in std::io::stdin().lines().map_while(Result::ok) { if type_in.send(line).is_err() { return; } });
    let (start, mut last, mut state) = (Instant::now(), Instant::now(), None);
    let mut told = Instant::now();
    while start.elapsed().as_secs_f32() < seconds {
        std::thread::sleep(Duration::from_millis(16));
        let dt = last.elapsed().as_secs_f32().clamp(1e-4, 0.05);
        last = Instant::now();
        let at = start.elapsed().as_secs_f32();
        while let Some(news) = link.next(&mut sim) {
            match news {
                News::Content(packed) => {
                    let dir = files::unpack(&packed, &std::env::temp_dir().join("openheim-visitor"))?;
                    content = Arc::new(Content::load(&dir)?);
                    link.content = files::fingerprint(&dir)?;
                    if sim.requests.is_some() { sim.reload(content.clone()); link.reloaded(&mut sim); }
                    println!("{at:6.1} s  content {:016x}", link.content);
                }
                News::World(w) => { sim = mirror(&w, content.clone()); println!("{at:6.1} s  in the world as {}", w.you); }
            }
        }
        if state.as_ref() != Some(&link.state) { println!("{at:6.1} s  {:?}", link.state); state = Some(link.state.clone()); }
        link.step(&mut sim, Input { walk: Vec2::Y, cam_yaw: at * 0.8, ..Input::default() }, false, dt);
        sim.events.clear();
        if link.state == State::Playing { while let Ok(line) = typed.try_recv() { link.say(&line); } }
        for w in link.words.drain(..) { println!("{at:6.1} s  {w:?}"); }
        if let State::Refused(_) = link.state { return Ok(()); }
        if told.elapsed().as_secs() >= 10 { told = Instant::now(); println!("{at:6.1} s  at {:.1}, {} others, {} creatures, {:.0} ms", sim.player.pos, sim.others.len(), sim.creatures.len(), link.ping * 1000.0); }
    }
    Ok(())
}
