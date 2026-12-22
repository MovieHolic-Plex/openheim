//! Openheim native client.
//!   openheim                 play
//!   openheim --join ADDRESS   join a server right away
//!   openheim --new           keep the saved world as world.oldN.json and start over
//!   openheim --shots DIR     render a scripted playthrough to PNG files (no window); add "combat" for only the creatures, "wilds" for the far regions, "together [ADDRESS]" for several players on a server
//!   openheim --model ID FILE render one asset from four sides plus a close-up, e.g. prop/boulder, item/axe, piece/wall, body/keeper
//!   openheim --bench [VIEW]  time 600 off-screen frames at VIEW chunks of distance (default 5)
mod audio;
mod character;
mod chat;
mod creature;
mod gpu;
mod home;
mod menu;
mod scene;
mod ui;
#[cfg(target_arch = "wasm32")]
mod web;

use glam::Vec2;
use gpu::Gpu;
use menu::{Behind, Choice, Menu};
use home::Pack;
use openheim_core::{content::Content, sim::*};
use openheim_net::link::{self, Link, News, State, Why};
use scene::{Scene, environment};
use std::{cell::RefCell, collections::HashSet, rc::Rc, f32::consts::PI, path::PathBuf, sync::Arc};
use web_time::Instant;
use ui::{Hud, Online, View};
use winit::{application::ApplicationHandler, event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent}, event_loop::{ActiveEventLoop, EventLoop}, keyboard::{KeyCode, PhysicalKey}, window::{CursorGrabMode, Window, WindowId}};

const SEED: i32 = 20261;
const WEB: bool = cfg!(target_arch = "wasm32");
/// Seconds between automatic saves.
const AUTOSAVE: f32 = 60.0;

/// Fog closes in just before the streamed terrain ends.
fn fog(view: i32) -> f32 { 0.021 / view as f32 }

#[cfg(target_arch = "wasm32")]
fn main() {
    std::panic::set_hook(Box::new(|p| web::fail(&format!("Openheim stopped: {p}"))));
    wasm_bindgen_futures::spawn_local(async {
        use winit::platform::web::EventLoopExtWebSys;
        let ready = async { home::bring(&web::fetch(&format!("content.pack?v={}", web::build())).await?)?; EventLoop::new().map_err(|e| e.to_string()) };
        match ready.await { Ok(l) => l.spawn_app(App { state: None, new: false, join: None, coming: Default::default() }), Err(e) => web::fail(&e) }
    });
}
#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), String> {
    use std::path::Path;
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--shots") => { let dir = Path::new(args.get(1).ok_or("--shots needs a directory")?); match args.get(2).map(String::as_str) { Some("wilds") => Headless::new(5)?.wilds(dir), Some("combat") => Headless::new(5)?.fights(dir), Some("together") => Headless::new(5)?.together(dir, args.get(3).map(String::as_str)), _ => Headless::new(5)?.shots(dir) } }
        Some("--model") => { let (id, file) = args.get(1).zip(args.get(2)).ok_or("--model needs an id and a file")?; Headless::new(1)?.model(id, Path::new(file)) }
        Some("--bench") => { let view = args.get(1).map_or(Ok(5), |v| v.parse()).map_err(|e| format!("--bench: {e}"))?; Headless::new(view)?.bench(args.get(2).is_some_and(|a| a == "fight")); Ok(()) }
        Some(other) if other != "--new" && other != "--join" => Err(format!("unknown option {other}")),
        first => {
            let join = if first == Some("--join") { Some(args.get(1).ok_or("--join needs an address")?.clone()) } else { None };
            EventLoop::new().and_then(|l| l.run_app(&mut App { state: None, new: first == Some("--new"), join, coming: Default::default() })).map_err(|e| e.to_string())
        }
    }
}

struct Game { gpu: Gpu, sim: Sim, scene: Scene, hud: Hud, audio: Option<audio::Audio>, icons_of: u32,
    /// The connection while playing, or about to play, on a server; what that server sent instead of our own content.
    link: Option<Link>, fetched: Option<Pack> }
impl Game {
    fn new(mut gpu: Gpu, view: i32, world: impl FnOnce(Arc<Content>) -> Result<Sim, String>) -> Result<Self, String> {
        let Pack { content, dir, .. } = home::own()?;
        let sim = world(content.clone())?;
        let scene = Scene::new(&mut gpu, &content, dir, view)?;
        Ok(Self { gpu, sim, scene, hud: Hud::new(), audio: None, icons_of: 0, link: None, fetched: None })
    }
    /// Is the world on screen a server's?
    fn online(&self) -> bool { self.sim.requests.is_some() }
    fn join(&mut self, address: &str, key: &str, name: &str, password: &str) -> Result<(), String> {
        let own = home::own()?.print;
        self.fetched = None;
        self.link = Some(Link::new(address, key, name, password, own));
        Ok(())
    }
    /// Take in what the server sent. An error means that playing there is not possible.
    fn follow(&mut self) -> Result<(), Why> {
        let Some(mut link) = self.link.take() else { return Ok(()) };
        while let Some(news) = link.next(&mut self.sim) {
            let done = match news { News::Content(packed) => self.fetch(&packed, &mut link), News::World(world) => self.enter(&world) };
            done.map_err(Why::Unreachable)?;
        }
        for w in link.words.drain(..) { self.hud.chat.take(w, self.sim.id, self.hud.lang); }
        for text in self.hud.chat.out.drain(..) { link.say(&text); }
        if let State::Refused(why) = &link.state { return Err(why.clone()); }
        self.link = Some(link);
        Ok(())
    }
    fn fetch(&mut self, packed: &[u8], link: &mut Link) -> Result<(), String> {
        let pack = home::fetched(packed)?;
        let content = pack.content.clone();
        link.content = pack.print;
        if self.online() { self.scene.adopt(&mut self.gpu, &content)?; self.sim.reload(content.clone()); link.reloaded(&mut self.sim); }
        self.fetched = Some(pack);
        Ok(())
    }
    /// The world as the server describes it, on joining and after every break.
    fn enter(&mut self, world: &openheim_net::World) -> Result<(), String> {
        let Pack { content, dir, .. } = match &self.fetched { Some(p) => p.clone(), None => home::own()? };
        let stay = self.online() && self.sim.seed == world.seed;
        let (kind, yaw) = (self.sim.build.kind.clone(), self.sim.build.yaw);
        let sim = link::mirror(world, content);
        if stay { self.sim = sim; if self.sim.content.pieces.contains_key(&kind) { (self.sim.build.kind, self.sim.build.yaw) = (kind, yaw); } Ok(()) } else { self.show(sim, dir) }
    }
    /// Turn to another world.
    fn show(&mut self, sim: Sim, dir: PathBuf) -> Result<(), String> {
        self.scene = Scene::new(&mut self.gpu, &sim.content, dir, self.scene.view)?;
        self.sim = sim;
        self.hud.open = false; self.hud.menu = false; self.hud.chat.clear();
        self.icons_of = 0;
        if self.audio.is_some() { self.audio = Some(audio::Audio::new()); }
        Ok(())
    }
    /// One stretch of play, here or on the server.
    fn step(&mut self, input: Input, glide: bool, dt: f32) {
        if let Some(link) = self.link.as_mut().filter(|_| self.sim.requests.is_some()) { link.step(&mut self.sim, input, glide, dt); return; }
        self.sim.glide_held = glide;
        self.sim.step(input, dt);
    }
    /// Let the interface and the scene react to what just happened.
    fn react(&mut self, dt: f32) {
        self.hud.react(&self.sim);
        if let Some(a) = &mut self.audio { a.react(&self.sim, dt); }
        self.scene.react(&mut self.sim, dt);
        if self.icons_of != self.scene.revision {
            self.icons_of = self.scene.revision;
            let fresh = self.scene.icons(&mut self.gpu, &self.sim.content);
            for (_, old) in std::mem::replace(&mut self.hud.icons, fresh) { self.gpu.free_icon(old); }
        }
    }
    fn render(&mut self, day: f32, out: &wgpu::TextureView, size: (u32, u32)) {
        let env = environment(&self.sim, day, fog(self.scene.view));
        let cam = self.scene.camera(&self.sim);
        let mut frame = self.scene.draw(&self.sim, &cam, env.night);
        self.gpu.render(&mut frame, &cam, &env, out, size);
    }
}

// ---------------------------------------------------------------- window

struct App { state: Option<Play>, /// Start over instead of loading.
    new: bool, join: Option<String>, /// In a browser the GPU opens while the page goes on.
    coming: Rc<RefCell<Option<Result<Play, String>>>> }
struct Play { menu: Menu, menu_open: bool, started: bool, file: Option<PathBuf>, saved: Instant, window: Arc<Window>, surface: wgpu::Surface<'static>, game: Game, keys: HashSet<KeyCode>, attack: bool, jump: bool, dodge: bool, interact: bool, grabbed: bool, place: bool, dismantle: bool, block: bool, busy: bool, last: Instant, egui: egui_winit::State, fps: f32, #[cfg(target_arch = "wasm32")] typist: web::Typist, /// When the mouse was last taken.
    held: Instant, /// Frames and seconds since the resolution was last reconsidered.
    pace: (u32, f32) }

impl Play {
    fn window(events: &ActiveEventLoop) -> Result<Arc<Window>, String> {
        let attributes = Window::default_attributes().with_title("Openheim");
        #[cfg(not(target_arch = "wasm32"))]
        let attributes = attributes.with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0));
        #[cfg(target_arch = "wasm32")]
        let attributes = winit::platform::web::WindowAttributesExtWebSys::with_canvas(attributes, Some(web::canvas()));
        events.create_window(attributes).map(Arc::new).map_err(|e| e.to_string())
    }
    async fn open(window: Arc<Window>, new: bool, join: Option<String>) -> Result<Self, String> {
        let instance = gpu::instance();
        let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let gpu = Gpu::new(&instance, Some(&surface)).await?;
        let size = window.inner_size();
        gpu.configure(&surface, size.width, size.height, true);
        println!("{}", gpu.adapter);
        let mut file = None;
        let mut game = Game::new(gpu, if WEB { 5 } else { 7 }, |c| { let (sim, at) = home::open_world(SEED, c, new)?; file = at; Ok(sim) })?;
        // A page may only make sounds once somebody has touched it.
        if !WEB { game.audio = Some(audio::Audio::new()); }
        let egui = egui_winit::State::new(game.hud.ctx.clone(), egui::ViewportId::ROOT, &window, Some(window.scale_factor() as f32), None, None);
        let menu = Menu::new();
        game.hud.lang = menu.profile.lang;
        let mut play = Self { menu, menu_open: true, started: false, file, saved: Instant::now(), window, surface, game, egui, keys: HashSet::new(), attack: false, jump: false, dodge: false, interact: false, grabbed: false, place: false, dismantle: false, block: false, busy: false, last: Instant::now(), fps: 60.0, #[cfg(target_arch = "wasm32")] typist: web::Typist::new(), held: Instant::now(), pace: (0, 0.0) };
        if let Some(address) = join { play.choose(Choice::Join { address, password: String::new() }, None)?; }
        Ok(play)
    }
    fn behind(&self) -> Behind { if self.game.online() { Behind::Online } else if self.started { Behind::Alone } else { Behind::Title } }
    fn choose(&mut self, choice: Choice, events: Option<&ActiveEventLoop>) -> Result<(), String> {
        match choice {
            Choice::Back => self.menu_open = false,
            Choice::Alone => { self.go_home()?; self.started = true; self.menu_open = false; }
            Choice::Join { address, password } => {
                self.save();
                self.go_home()?;
                self.game.join(&address, &self.menu.profile.key, &self.menu.profile.name, &password)?;
                (self.menu.joining, self.menu_open) = (Some(address), true);
            }
            Choice::Cancel => { self.game.link = None; self.menu.joining = None; }
            Choice::Quit => if let Some(e) = events { e.exit(); },
        }
        Ok(())
    }
    /// Leave the server, if we are on one, and show our own world again.
    fn go_home(&mut self) -> Result<(), String> {
        self.game.link = None;
        self.menu.joining = None;
        if !self.game.online() { return Ok(()); }
        let Pack { content, dir, .. } = home::own()?;
        let (sim, file) = home::open_world(SEED, content, false)?;
        self.file = file;
        self.started = false;
        self.game.show(sim, dir)
    }
    fn save(&mut self) {
        self.saved = Instant::now();
        if self.game.online() { return; } // the server keeps that one
        if let Some(Err(e)) = self.file.as_ref().map(|f| home::save_world(&self.game.sim, f)) { eprintln!("could not save: {e}"); }
    }
    fn grab(&mut self, on: bool) {
        let mode = if on { CursorGrabMode::Locked } else { CursorGrabMode::None };
        let ok = self.window.set_cursor_grab(mode).or_else(|e| if on { self.window.set_cursor_grab(CursorGrabMode::Confined) } else { Err(e) }).is_ok();
        self.window.set_cursor_visible(!on);
        (self.grabbed, self.held) = (on && ok, Instant::now());
        if !on { self.keys.clear(); self.attack = false; self.block = false; }
    }
    fn frame(&mut self, events: &ActiveEventLoop) {
        let dt = self.last.elapsed().as_secs_f32().clamp(1e-4, 0.05);
        self.fps += (1.0 / dt - self.fps) * 0.05;
        self.last = Instant::now();
        // A slow computer gets fewer pixels rather than fewer frames.
        self.pace = (self.pace.0 + 1, self.pace.1 + dt);
        if self.pace.1 > 1.5 {
            let (fps, scale) = (self.pace.0 as f32 / self.pace.1, &mut self.game.gpu.scale);
            if fps < 45.0 { *scale = (*scale - if fps < 30.0 { 0.2 } else { 0.1 }).max(0.5); } else if fps > 57.0 && *scale < 1.0 && self.pace.1 > 12.0 { *scale = (*scale + 0.1).min(1.0); }
            if fps < 57.0 || self.pace.1 > 12.0 { self.pace = (0, 0.0); }
        }
        let axis = |a, b| f32::from(u8::from(self.keys.contains(&a))) - f32::from(u8::from(self.keys.contains(&b)));
        let input = Input { walk: Vec2::new(axis(KeyCode::KeyD, KeyCode::KeyA), axis(KeyCode::KeyW, KeyCode::KeyS)), cam_yaw: self.game.scene.cam_yaw, sprint: self.keys.contains(&KeyCode::ShiftLeft), jump: std::mem::take(&mut self.jump), dodge: std::mem::take(&mut self.dodge), attack: self.attack, block: self.block, interact: std::mem::take(&mut self.interact),
            aim: { let g = &mut self.game; let c = g.scene.camera(&g.sim); Some((c.eye, c.dir)) }, place: std::mem::take(&mut self.place), dismantle: std::mem::take(&mut self.dismantle), free: self.keys.contains(&KeyCode::ShiftLeft) };
        // Escape lets the mouse go without telling us.
        #[cfg(target_arch = "wasm32")]
        if self.grabbed && self.held.elapsed().as_millis() > 700 && !web::locked() { self.grab(false); }
        let was_online = self.game.online();
        if let Err(why) = self.game.follow() {
            eprintln!("{}", menu::explain(&why, 1));
            if let Err(e) = self.go_home() { eprintln!("{e}"); events.exit(); return; }
            (self.menu.notice, self.menu_open) = (Some(why), true);
        }
        if self.game.online() && !was_online { self.menu.joining = None; self.menu_open = false; self.saved = Instant::now(); }
        if self.menu_open && self.grabbed { self.grab(false); }
        let g = &mut self.game;
        if g.link.is_none() { g.scene.hot_reload(&mut g.gpu, &mut g.sim); }
        // Behind the menu our own world stands still; a server's goes on without waiting for us.
        if !self.menu_open { g.step(input, self.keys.contains(&KeyCode::Space), dt); }
        else if g.online() { g.step(Input { cam_yaw: input.cam_yaw, ..Input::default() }, false, dt); }
        else if !self.started { g.scene.cam_yaw += dt * 0.03; }
        let slept = g.sim.events.contains(&Event::Slept); // react() uses the events up
        g.react(dt);
        if slept || (self.started && self.saved.elapsed().as_secs_f32() > AUTOSAVE) { self.save(); }
        let g = &mut self.game;
        // Panels that opened or closed by themselves hand the mouse over.
        let busy = g.hud.busy();
        if busy != self.busy { self.busy = busy; if busy == self.grabbed { self.grab(!busy); } }
        let g = &mut self.game;
        g.scene.stream(&mut g.gpu, &g.sim);
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 { return; }
        let view = View { cam_yaw: g.scene.cam_yaw, day: g.sim.day(), playing: self.grabbed, fps: self.fps, cam: g.scene.camera(&g.sim),
            online: g.link.as_ref().filter(|_| g.sim.requests.is_some()).map(|l| Online { ping: l.ping, lost: l.state != State::Playing, restarting: l.state == State::Waiting { restarting: true } }) };
        #[cfg(not(target_arch = "wasm32"))]
        let raw = self.egui.take_egui_input(&self.window);
        #[cfg(target_arch = "wasm32")]
        let raw = {
            let mut raw = self.egui.take_egui_input(&self.window);
            self.typist.attend(!self.grabbed && g.hud.ctx.egui_wants_keyboard_input());
            let typed = self.typist.take();
            if g.hud.chat.open && typed.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::Escape, pressed: true, .. })) { g.hud.chat.open = false; }
            raw.events.extend(typed);
            raw.focused = true;
            raw
        };
        let (behind, mut choice) = (if g.sim.requests.is_some() { Behind::Online } else if self.started { Behind::Alone } else { Behind::Title }, None);
        let mut ui = if self.menu_open {
            let ctx = g.hud.ctx.clone();
            ctx.run_ui(raw, |ui| if let Some(c) = self.menu.draw(ui, &mut g.hud, behind) { choice = Some(c); })
        } else { g.hud.run(raw, &mut g.sim, &view) };
        // While the mouse steers the camera, egui must not bring the cursor back.
        let platform = std::mem::take(&mut ui.platform_output);
        if !self.grabbed { self.egui.handle_platform_output(&self.window, platform); }
        match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(tex) => { let view = tex.texture.create_view(&Default::default()); let day = g.sim.day(); let size = (tex.texture.width(), tex.texture.height()); g.render(day, &view, size); g.gpu.paint(&g.hud.ctx, ui, &view, size); self.window.pre_present_notify(); tex.present(); #[cfg(target_arch = "wasm32")] web::uncover(); }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {}
            _ => g.gpu.configure(&self.surface, size.width, size.height, true),
        }
        if let Some(c) = choice && let Err(e) = self.choose(c, Some(events)) { eprintln!("{e}"); self.menu.notice = Some(Why::Unreachable(e)); }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.state.is_some() { return; }
        let window = match Play::window(events) { Ok(w) => w, Err(e) => { eprintln!("could not open a window: {e}"); events.exit(); return; } };
        let opening = Play::open(window.clone(), self.new, self.join.clone());
        #[cfg(not(target_arch = "wasm32"))]
        match pollster::block_on(opening) { Ok(p) => self.state = Some(p), Err(e) => { eprintln!("could not start: {e}"); events.exit(); } }
        #[cfg(target_arch = "wasm32")]
        { let coming = self.coming.clone(); wasm_bindgen_futures::spawn_local(async move { *coming.borrow_mut() = Some(opening.await); window.request_redraw(); }); }
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let Some(come) = self.coming.borrow_mut().take() {
            match come { Ok(p) => self.state = Some(p), Err(e) => { eprintln!("{e}"); #[cfg(target_arch = "wasm32")] web::fail(&e); } }
        }
        let Some(p) = &mut self.state else { return };
        if !p.grabbed { let _ = p.egui.on_window_event(&p.window, &event); }
        if WEB && p.game.audio.is_none() && matches!(event, WindowEvent::MouseInput { .. } | WindowEvent::KeyboardInput { .. }) { p.game.audio = Some(audio::Audio::new()); }
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::Resized(s) if s.width > 0 && s.height > 0 => p.game.gpu.configure(&p.surface, s.width, s.height, true),
            WindowEvent::Focused(false) => { p.grab(false); if WEB && p.started { p.save(); } }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } if !p.game.hud.busy() && !p.menu_open => { let down = state == ElementState::Pressed; if p.grabbed { p.attack = down; p.place = down; } else if down { p.grab(true); } }
            WindowEvent::MouseInput { state, button: MouseButton::Right, .. } if p.grabbed => { p.block = state == ElementState::Pressed; p.dismantle |= p.block; }
            WindowEvent::MouseWheel { delta, .. } if p.grabbed => { let y = match delta { MouseScrollDelta::LineDelta(_, y) => y, MouseScrollDelta::PixelDelta(d) => d.y as f32 / 40.0 }; if p.game.sim.is_building() && !p.keys.contains(&KeyCode::ControlLeft) { p.game.sim.build.yaw += y.signum() * PI / 8.0; } else { p.game.scene.cam_dist = (p.game.scene.cam_dist - y * 0.5).clamp(2.2, 9.0); } }
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(key) = event.physical_key else { return };
                if event.state == ElementState::Released { p.keys.remove(&key); return; }
                p.keys.insert(key);
                if event.repeat { return; }
                if p.menu_open {
                    p.keys.clear(); // typing is not walking
                    if key == KeyCode::Escape { if p.menu.joining.is_some() { p.game.link = None; p.menu.joining = None; } else if p.behind() != Behind::Title { p.menu_open = false; } }
                    return;
                }
                if p.game.hud.chat.open {
                    p.keys.clear();
                    if key == KeyCode::Escape { p.game.hud.chat.open = false; }
                    return;
                }
                if let Some(slot) = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8].iter().position(|k| *k == key) { p.game.sim.use_slot(slot); }
                match key {
                    KeyCode::Tab | KeyCode::KeyI => { let open = !p.game.hud.busy(); p.game.hud.close(&mut p.game.sim); p.game.hud.open = open; }
                    KeyCode::Enter | KeyCode::NumpadEnter if p.game.online() && !p.game.hud.busy() => p.game.hud.chat.open = true,
                    KeyCode::KeyQ if p.game.sim.is_building() => { let menu = !p.game.hud.menu; p.game.hud.close(&mut p.game.sim); p.game.hud.menu = menu; }
                    KeyCode::KeyR if p.game.sim.is_building() => p.game.sim.build.yaw += PI / 8.0,
                    KeyCode::KeyX => p.dismantle = true,
                    KeyCode::KeyE if p.game.hud.busy() => p.game.hud.close(&mut p.game.sim),
                    KeyCode::Escape if p.game.hud.busy() => p.game.hud.close(&mut p.game.sim),
                    KeyCode::KeyE => p.interact = true,
                    KeyCode::Escape => if p.grabbed { p.grab(false) } else { p.save(); p.menu_open = true; }, KeyCode::Space => p.jump = true, KeyCode::KeyF => p.dodge = true, _ => {} }
            }
            WindowEvent::RedrawRequested => p.frame(events),
            _ => {}
        }
    }
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let (Some(p), DeviceEvent::MouseMotion { delta: (x, y) }) = (&mut self.state, event) && p.grabbed {
            let s = &mut p.game.scene;
            s.cam_yaw -= x as f32 * 0.0024;
            s.cam_pitch = (s.cam_pitch + y as f32 * 0.002).clamp(-0.95, 1.35);
        }
    }
    /// However the game was closed.
    fn exiting(&mut self, _: &ActiveEventLoop) { if let Some(p) = &mut self.state { p.save(); } }
    fn about_to_wait(&mut self, _: &ActiveEventLoop) { if let Some(p) = &self.state { p.window.request_redraw(); } }
}

#[cfg(not(target_arch = "wasm32"))]
mod headless;
#[cfg(not(target_arch = "wasm32"))]
use headless::Headless;
