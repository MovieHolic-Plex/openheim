//! HUD, pack and crafting. Reads the simulation and calls its public actions; keeps no game state of its own.
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use openheim_core::{content::ItemDef, creatures::Temper, inventory::{HOTBAR, SLOTS}, sim::*, terrain::Biome};
use std::{collections::HashMap, f32::consts::{PI, TAU}};

pub const INK: Color32 = Color32::from_rgb(24, 23, 36);
pub const PAPER: Color32 = Color32::from_rgb(251, 234, 208);
pub const LAMP: Color32 = Color32::from_rgb(255, 207, 134);
pub const CORAL: Color32 = Color32::from_rgb(238, 107, 69);
pub const TEAL: Color32 = Color32::from_rgb(84, 199, 192);
pub fn dim(c: Color32, a: f32) -> Color32 { c.gamma_multiply(a) }

pub struct Hud {
    pub ctx: egui::Context,
    pub icons: HashMap<String, egui::TextureId>,
    /// 0 = Korean, 1 = English
    pub lang: usize,
    /// Pack and crafting, or pack and chest.
    pub open: bool,
    /// Choosing a building piece.
    pub menu: bool,
    /// Talking to a traveller; seconds the conversation has been over, since a server answers late.
    pub talking: bool, silence: f32,
    /// The region the player is in, and its name while it is shown.
    region: Option<Biome>, title: f32,
    pub chat: crate::chat::Chat,
    chosen: Option<String>,
    gains: Vec<(String, u32, f32)>, toast: Option<(String, f32)>, wood_seen: bool, felled: bool, hurt: f32, tired: f32,
    /// Damage numbers: where, how much, when, sideways drift.
    hits: Vec<(glam::Vec3, f32, f32, f32)>,
    /// Boss health shown a moment late, so each blow leaves a pale trail.
    boss_trail: f32,
}
pub struct View { pub cam_yaw: f32, pub day: f32, pub playing: bool, pub fps: f32, pub cam: crate::gpu::Camera, /// Set while playing with others.
    pub online: Option<Online> }
/// How the connection is doing.
#[derive(Clone, Copy)]
pub struct Online { pub ping: f32, pub lost: bool, pub restarting: bool }
impl View {
    /// Screen position of a point in the world; None behind the camera.
    fn project(&self, r: Rect, p: glam::Vec3) -> Option<Pos2> {
        let v = glam::Mat4::look_to_rh(self.cam.eye, self.cam.dir, glam::Vec3::Y).transform_point3(p);
        if v.z > -0.3 { return None; }
        let k = r.height() / 2.0 / (self.cam.fov / 2.0).tan() / -v.z;
        Some(r.center() + vec2(v.x, -v.y) * k)
    }
}

impl Hud {
    pub fn new() -> Self {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert("ui".into(), egui::FontData::from_static(include_bytes!("../assets/Pretendard-SemiBold.otf")).into());
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] { fonts.families.entry(family).or_default().insert(0, "ui".into()); }
        ctx.set_fonts(fonts);
        ctx.set_theme(egui::Theme::Dark);
        ctx.all_styles_mut(|s| {
            s.interaction.selectable_labels = false;
            s.visuals.override_text_color = Some(PAPER);
            s.visuals.panel_fill = Color32::TRANSPARENT;
            for w in [&mut s.visuals.widgets.inactive, &mut s.visuals.widgets.hovered, &mut s.visuals.widgets.active] { w.corner_radius = CornerRadius::same(8); }
            s.visuals.widgets.inactive.weak_bg_fill = Color32::from_white_alpha(14);
            s.visuals.widgets.hovered.weak_bg_fill = dim(LAMP, 0.22);
            s.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, LAMP);
        });
        Self { ctx, icons: HashMap::new(), lang: 0, open: false, menu: false, talking: false, silence: 0.0, region: None, title: 0.0, chat: Default::default(), chosen: None, gains: vec![], toast: None, wood_seen: false, felled: false, hurt: 0.0, tired: 0.0, hits: vec![], boss_trail: 0.0 }
    }

    fn say(&self, ko: &str, en: &str) -> String { if self.lang == 0 { ko } else { en }.to_owned() }

    /// Is a panel open that needs the mouse?
    pub fn busy(&self) -> bool { self.open || self.menu || self.talking || self.chat.open }
    pub fn close(&mut self, sim: &mut Sim) { self.open = false; self.menu = false; self.talking = false; self.chat.open = false; sim.close_chest(); }

    fn refusal(&self, sim: &Sim, r: &Refusal) -> String {
        match r {
            Refusal::NoStation(s) => { let name = sim.content.stations.get(s).map_or(s.as_str(), |n| n[self.lang].as_str()); if self.lang == 0 { format!("{name}가 가까이 있어야 한다") } else { format!("Needs a {} nearby", name.to_lowercase()) } }
            Refusal::NoMaterials => self.say("재료가 부족하다", "Not enough materials"),
            Refusal::TooFar => self.say("너무 멀다", "Too far away"),
            Refusal::Unsupported => self.say("받쳐 줄 것이 없다", "Nothing holds it up"),
            Refusal::Sacred => self.say("이곳의 땅은 팔 수 없다", "This ground cannot be dug"),
            Refusal::Occupied => self.say("이미 자리가 찼다", "Something is already there"),
            Refusal::NotYours => self.say("다른 사람이 지은 곳이다. 지은 사람이 /trust로 허락할 수 있다", "Someone else built here. They can let you with /trust"),
        }
    }

    pub fn react(&mut self, sim: &Sim) {
        for e in &sim.events {
            let text = match e {
                Event::Picked { item, n } => { match self.gains.iter_mut().find(|g| &g.0 == item) { Some(g) => { g.1 += n; g.2 = 2.6; } None => self.gains.push((item.clone(), *n, 2.6)) } continue; }
                Event::Crafted { item } => { self.gains.push((item.clone(), sim.content.items[item].yields, 2.6)); continue; }
                Event::Hurt(_) => { self.hurt = 1.0; continue; }
                Event::HitCreature { at, amount } => { let side = (self.hits.len() as f32 * 2.4 + sim.time * 7.0).sin(); self.hits.push((*at, *amount, sim.time, side)); continue; }
                Event::TreeLanded { .. } => { self.felled = true; continue; }
                Event::WrongTool { tool } if tool == "pick" => self.say("곡괭이가 필요하다", "You need a pick"),
                Event::WrongTool { tool } if tool == "shovel" => self.say("삽이 필요하다", "You need a shovel"),
                Event::WrongTool { .. } => self.say("도끼가 필요하다", "You need an axe"),
                Event::Full => self.say("배가 부르다", "Too full for that"),
                Event::NoRoom => self.say("가방이 가득 찼다", "Your pack is full"),
                Event::Refused(r) => self.refusal(sim, r),
                Event::Collapsed { .. } => self.say("받침을 잃고 무너졌다", "It lost its support and fell"),
                Event::SpawnSet => self.say("이제 이곳에서 깨어난다. 밤에는 잘 수 있다", "You will wake here. Come back at night to sleep"),
                Event::NeedsRoof => self.say("지붕 아래에서만 잘 수 있다", "You can only sleep under a roof"),
                Event::LieDown => self.say("모두 누우면 아침이 온다", "Morning comes once everyone is in bed"),
                Event::Slept => self.say("푹 잤다. 새 아침이다", "You slept well. A new morning"),
                Event::Died => { self.hurt = 1.0; self.say("쓰러졌다가 정신을 차렸다", "You collapsed, and came to") }
                Event::OpenTalk => { (self.talking, self.silence, self.open, self.menu, self.chat.open) = (true, 0.0, false, false, false); continue; }
                Event::Traded { item } => { let n = sim.trader().and_then(|(_, d)| d.trades.iter().find(|t| &t.get.0 == item)).map_or(1, |t| t.get.1); self.gains.push((item.clone(), n, 2.6)); continue; }
                Event::Marked => self.say("나침반에 묻힌 자리가 표시되었다. 삽을 챙기자", "The buried spot is on your compass. Bring a shovel"),
                Event::Cold => self.say("몸이 얼어 간다. 불을 쬐거나 두꺼운 옷을 챙겨야 한다", "You are freezing. Find a fire or something warm to wear"),
                Event::Dug { .. } | Event::Blast { .. } | Event::Split { .. } | Event::Smashed { .. } | Event::Spat { .. } => continue,
                Event::OpenChest | Event::OpenCraft => { self.open = true; self.menu = false; self.chat.open = false; continue; }
                Event::Chop { .. } | Event::Gathered { .. } | Event::Ate | Event::Built { .. } | Event::Dismantled { .. } | Event::Killed { .. } | Event::Swung | Event::Shot | Event::Blocked { .. } | Event::Bell { .. } | Event::Stomp { .. } => continue,
                Event::Arrived(name) => if self.lang == 0 { format!("{name} 님이 왔다") } else { format!("{name} joined") },
                Event::Left(name) => if self.lang == 0 { format!("{name} 님이 떠났다") } else { format!("{name} left") },
            };
            self.toast = Some((text, 2.0));
        }
    }

    pub fn run(&mut self, input: egui::RawInput, sim: &mut Sim, view: &View) -> egui::FullOutput {
        let ctx = self.ctx.clone();
        ctx.run_ui(input, |ui| self.draw(ui, sim, view))
    }

    fn draw(&mut self, ui: &mut Ui, sim: &mut Sim, view: &View) {
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        self.hurt = (self.hurt - dt * 2.0).max(0.0);
        self.tired = if sim.player.stamina < 4.0 { 1.0 } else { (self.tired - dt * 3.0).max(0.0) };
        self.gains.iter_mut().for_each(|g| g.2 -= dt);
        self.gains.retain(|g| g.2 > 0.0);
        if let Some(t) = &mut self.toast { t.1 -= dt; }
        self.toast.take_if(|t| t.1 <= 0.0);
        self.wood_seen |= sim.bag.count("wood") >= 4 && sim.bag.count("stone") >= 3;

        let r = ui.max_rect();
        // Red at the edges after a blow; a slow heartbeat when little health is left.
        let low = (1.0 - sim.player.hp / sim.max_hp() / 0.35).clamp(0.0, 1.0);
        let beat = 0.62 + 0.38 * (sim.time * (4.0 + 3.0 * low)).sin().max(0.0).powi(3);
        let red = (self.hurt * 0.42).max(low * beat * 0.42);
        if red > 0.01 { vignette(ui.painter(), r, dim(Color32::from_rgb(150, 14, 24), red), r.height() * (0.2 + 0.14 * low)); }
        self.names(ui, sim, view, r);
        self.combat(ui, sim, view, r, dt);
        self.vitals(ui, sim, r);
        self.place(ui, sim, r, dt);
        self.silence = if sim.talk.is_some() { 0.0 } else { self.silence + dt };
        if self.talking && self.silence > 0.6 { self.talking = false; }
        self.compass(ui, sim, view, r);
        self.goal(ui, sim, r);
        self.messages(ui, sim, view, r);
        let slots = HOTBAR as f32 * 56.0 - 6.0;
        for i in 0..HOTBAR { let at = Rect::from_min_size(pos2(r.center().x - slots / 2.0 + i as f32 * 56.0, r.bottom() - 68.0), Vec2::splat(50.0)); if self.slot(ui, sim, i, at, "hot").clicked() { sim.use_slot(i); } }
        if self.menu && !sim.is_building() { self.menu = false; }
        if view.online.is_some() && !self.open && !self.menu { let lang = self.lang; self.chat.draw(ui, lang, r); }
        if self.talking { self.talk(ui, sim, r); } else if self.open { self.pack(ui, sim, r); } else if self.menu { self.pieces(ui, sim, r); } else if sim.is_building() { self.build_bar(ui, sim, r); } else if sim.is_digging() { let n = sim.bag.count("soil"); let text = if self.lang == 0 { format!("클릭 파기 · 우클릭 메우기(흙 {n}) · Shift+클릭 고르기") } else { format!("Click digs · Right fills ({n} soil) · Shift+click levels") }; self.pill(ui, pos2(r.center().x, r.bottom() - 96.0), None, &text, 0.9); }
    }

    // ------------------------------------------------ pieces of the HUD

    /// The name of a region when the player walks into it, and how cold it is.
    fn place(&mut self, ui: &Ui, sim: &Sim, r: Rect, dt: f32) {
        let here = sim.here(sim.player.pos);
        if self.region != Some(here) { self.title = if self.region.is_some() && here != Biome::Shore { 4.0 } else { 0.0 }; if here != Biome::Shore { self.region = Some(here); } }
        self.title = (self.title - dt).max(0.0);
        if self.title > 0.0 {
            let name = match self.region { Some(Biome::Fen) => ["안개늪", "Mistfen"], Some(Biome::Rime) => ["서리마루", "Rimefell"], Some(Biome::Ash) => ["잿불벌", "Emberwaste"], Some(Biome::Amberwood) => ["호박숲", "Amberwood"], Some(Biome::Highland) => ["하늘고원", "Skyglass heights"], _ => ["종버들 들판", "Bellwillow meadow"] };
            self.text(ui, pos2(r.center().x, r.top() + r.height() * 0.24), Align2::CENTER_CENTER, name[self.lang], 38.0, dim(LAMP, (self.title.min(4.0 - self.title) * 1.4).clamp(0.0, 1.0)));
        }
        let chill = sim.player.chill;
        if chill > 0.08 {
            let ice = Color32::from_rgb(150, 200, 235);
            if chill > 0.5 { vignette(ui.painter(), r, dim(ice, (chill - 0.5) * 0.55), r.height() * 0.2); }
            let c = pos2(r.left() + 43.0, r.bottom() - 138.0);
            ui.painter().circle_filled(c, 15.0, dim(INK, 0.75));
            for i in 0..3 { let a = i as f32 * PI / 3.0; let d = vec2(a.cos(), a.sin()) * 8.0; ui.painter().line_segment([c - d, c + d], Stroke::new(2.0, ice)); }
            ui.painter().add(Shape::line((0..=32).map(|k| { let a = k as f32 / 32.0 * TAU * chill - PI / 2.0; c + vec2(a.cos(), a.sin()) * 13.5 }).collect(), Stroke::new(3.0, ice)));
            self.text(ui, c + vec2(24.0, 0.0), Align2::LEFT_CENTER, &if chill >= 1.0 { self.say("얼어붙는 중", "Freezing") } else { self.say("추위", "Cold") }, 13.0, ice);
        }
    }

    /// A traveller's words and what they trade.
    fn talk(&mut self, ui: &mut Ui, sim: &mut Sim, r: Rect) {
        let Some((c, d)) = sim.trader().map(|(c, d)| (c.clone(), d.clone())) else { return };
        let size = vec2(560.0, 126.0 + d.trades.len() as f32 * 54.0);
        let panel = Rect::from_center_size(r.center() + vec2(0.0, 30.0), size);
        ui.painter().rect(panel, 14.0, Color32::from_rgba_unmultiplied(27, 27, 43, 244), Stroke::new(1.0, dim(LAMP, 0.3)), StrokeKind::Inside);
        self.text(ui, panel.min + vec2(26.0, 32.0), Align2::LEFT_CENTER, &d.name[self.lang], 20.0, LAMP);
        // Something else to say every little while.
        if !d.lines.is_empty() { let i = ((sim.time / 14.0) as usize + c.seed as usize) % d.lines.len(); self.text(ui, panel.min + vec2(26.0, 64.0), Align2::LEFT_CENTER, &d.lines[i][self.lang], 15.0, PAPER); }
        for (i, t) in d.trades.iter().enumerate() {
            let row = Rect::from_min_size(panel.min + vec2(26.0, 92.0 + i as f32 * 54.0), vec2(size.x - 52.0, 46.0));
            let hit = ui.interact(row, ui.id().with(("trade", i)), Sense::click());
            let ready = sim.bag.has(&t.give);
            ui.painter().rect_filled(row, 8.0, if hit.hovered() && ready { dim(LAMP, 0.22) } else { Color32::from_white_alpha(12) });
            let mut x = row.left() + 26.0;
            for (item, n) in &t.give {
                self.icon(ui, item, Rect::from_center_size(pos2(x, row.center().y), Vec2::splat(36.0)), if ready { 1.0 } else { 0.6 });
                self.text(ui, pos2(x + 22.0, row.center().y), Align2::LEFT_CENTER, &format!("{}/{n}", sim.bag.count(item)), 13.0, if sim.bag.count(item) >= *n { PAPER } else { CORAL });
                x += 84.0;
            }
            let mid = pos2(row.left() + 250.0, row.center().y);
            ui.painter().arrow(mid, vec2(26.0, 0.0), Stroke::new(2.0, dim(LAMP, 0.7)));
            self.icon(ui, &t.get.0, Rect::from_center_size(mid + vec2(60.0, 0.0), Vec2::splat(38.0)), 1.0);
            let name = &sim.content.items[&t.get.0].name[self.lang];
            self.text(ui, mid + vec2(86.0, 0.0), Align2::LEFT_CENTER, &if t.get.1 > 1 { format!("{name} ×{}", t.get.1) } else { name.clone() }, 15.0, dim(PAPER, if ready { 1.0 } else { 0.6 }));
            let detail = self.describe(&sim.content.items[&t.get.0]);
            if hit.clicked() { sim.trade(i); }
            if !detail.is_empty() { hit.on_hover_text(detail); }
        }
    }


    /// Who the others are, how many, and whether the line holds.
    fn names(&self, ui: &Ui, sim: &Sim, view: &View, r: Rect) {
        for s in &sim.others {
            let far = s.player.pos.distance(sim.player.pos);
            let Some(at) = view.project(r, s.player.pos + glam::Vec3::Y * 2.15).filter(|_| far < 70.0) else { continue };
            self.text(ui, at, Align2::CENTER_CENTER, &s.name, (17.0 - far * 0.08).max(12.0), dim(PAPER, ((70.0 - far) / 20.0).min(1.0)));
        }
        let Some(o) = view.online else { return };
        let n = sim.others.len() + 1;
        let text = if self.lang == 0 { format!("{n}명 함께 · {:.0} ms", o.ping * 1000.0) } else { format!("{n} playing · {:.0} ms", o.ping * 1000.0) };
        self.text(ui, r.right_top() + vec2(-24.0, 72.0), Align2::RIGHT_CENTER, &text, 12.0, dim(PAPER, 0.7));
        self.text(ui, r.right_top() + vec2(-24.0, 90.0), Align2::RIGHT_CENTER, &self.say("Enter 대화", "Enter to chat"), 12.0, dim(PAPER, 0.7));
        if o.lost {
            let text = if o.restarting { self.say("서버를 새로 고치는 중입니다. 곧 이어집니다", "The server is being updated. You will be back in a moment") } else { self.say("연결이 끊겼습니다. 다시 잇는 중입니다", "Connection lost. Trying again") };
            self.pill(ui, r.center() - vec2(0.0, 60.0), None, &text, 1.0);
        }
    }

    /// Damage numbers, health of wounded creatures, the boss and the bow.
    fn combat(&mut self, ui: &Ui, sim: &Sim, view: &View, r: Rect, dt: f32) {
        self.hits.retain(|h| (0.0..0.95).contains(&(sim.time - h.2)));
        let paint = ui.painter();
        let mut boss = None;
        for c in sim.creatures.iter().filter(|c| c.dying <= 0.0) {
            let Some(d) = sim.content.creatures.get(&c.kind) else { continue };
            let far = c.pos.distance(sim.player.pos);
            if d.temper == Temper::Boss { if far < d.sight.max(40.0) { boss = Some((c, d)); } continue; }
            if c.hp >= d.hp || far > 20.0 { continue; }
            let Some(at) = view.project(r, c.pos + glam::Vec3::Y * (d.height + 0.45)) else { continue };
            let fade = ((20.0 - far) / 4.0).min(1.0);
            let bar = Rect::from_center_size(at, vec2((90.0 - far * 1.6).max(48.0), 6.0));
            paint.rect_filled(bar.expand(2.0), 4.0, dim(INK, 0.8 * fade));
            let mut fill = bar; fill.set_width(bar.width() * (c.hp / d.hp).clamp(0.0, 1.0));
            paint.rect_filled(fill, 3.0, dim(CORAL.lerp_to_gamma(PAPER, c.flash * 0.8), fade));
        }
        match boss {
            Some((c, d)) => {
                let share = (c.hp / d.hp).clamp(0.0, 1.0);
                if self.boss_trail < share { self.boss_trail = share; }
                self.boss_trail += (share - self.boss_trail) * (1.0 - (-dt * 2.2).exp());
                let bar = Rect::from_center_size(pos2(r.center().x, r.top() + 104.0), vec2((r.width() * 0.5).min(640.0), 12.0));
                self.text(ui, bar.center_top() - vec2(0.0, 17.0), Align2::CENTER_CENTER, &d.name[self.lang], 21.0, LAMP);
                paint.rect(bar.expand(3.0), 3.0, dim(INK, 0.85), Stroke::new(1.0, dim(LAMP, 0.55)), StrokeKind::Outside);
                let part = |w: f32| Rect::from_min_size(bar.min, vec2(bar.width() * w, bar.height()));
                paint.rect_filled(part(self.boss_trail), 1.0, dim(PAPER, 0.75));
                paint.rect_filled(part(share), 1.0, CORAL);
                paint.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * share, 3.0)), 1.0, Color32::from_white_alpha(45));
                for s in [-1.0, 1.0] { let e = bar.center() + vec2(s * (bar.width() / 2.0 + 3.0), 0.0); paint.add(Shape::convex_polygon(vec![e + vec2(0.0, -10.0), e + vec2(s * 10.0, 0.0), e + vec2(0.0, 10.0), e + vec2(s * -10.0, 0.0)], LAMP, Stroke::NONE)); }
            }
            None => self.boss_trail = 0.0,
        }
        for (at, amount, born, side) in &self.hits {
            let age = sim.time - born;
            let Some(p) = view.project(r, *at + glam::Vec3::Y * 0.95) else { continue };
            let (fade, pop) = (((0.95 - age) / 0.35).min(1.0), 1.0 + 0.5 * (1.0 - age / 0.12).max(0.0));
            let p = p + vec2(side * (12.0 + age * 26.0), -58.0 * (1.0 - (1.0 - age).powi(3)));
            self.text(ui, p, Align2::CENTER_CENTER, &format!("{:.0}", amount.max(1.0)), (17.0 + amount.sqrt()) * pop, dim(if *amount >= 25.0 { LAMP } else { PAPER }, fade));
        }
        let draw = sim.player.draw;
        if draw > 0.0 {
            // An arc under the crosshair closes as the string comes back.
            let arc = |from: f32, to: f32| -> Vec<Pos2> { (0..=32).map(|k| { let a = PI / 2.0 + from + (to - from) * k as f32 / 32.0; r.center() + vec2(a.cos(), a.sin()) * 24.0 }).collect() };
            let (half, full) = (1.15, draw >= 0.98);
            paint.add(Shape::line(arc(-half, half), Stroke::new(6.0, dim(INK, 0.6))));
            paint.add(Shape::line(arc(-half * draw, half * draw), Stroke::new(if full { 5.0 } else { 3.5 }, if full { LAMP } else { PAPER })));
        }
    }

    fn vitals(&self, ui: &Ui, sim: &Sim, r: Rect) {
        let (p, paint) = (&sim.player, ui.painter());
        let (x, y) = (r.left() + 24.0, r.bottom() - 26.0);
        let bar = |y: f32, h: f32, value: f32, max: f32, color: Color32| {
            let back = Rect::from_min_size(pos2(x, y - h), vec2(90.0 + max * 1.5, h));
            paint.rect_filled(back.expand(2.0), h, dim(INK, 0.75));
            let mut fill = back; fill.set_width(back.width() * (value / max).clamp(0.0, 1.0));
            if fill.width() > h * 0.5 { paint.rect_filled(fill, h, color); paint.rect_filled(Rect::from_min_size(fill.min + vec2(h * 0.4, h * 0.18), vec2((fill.width() - h * 0.8).max(0.0), h * 0.2)), h, Color32::from_white_alpha(50)); }
            back
        };
        let shake = (self.tired * 40.0).sin() * self.tired * 4.0;
        bar(y + shake, 8.0, p.stamina, sim.max_stamina(), if self.tired > 0.0 { CORAL } else { LAMP });
        let hp = bar(y - 17.0, 18.0, p.hp, sim.max_hp(), CORAL);
        self.text(ui, hp.center(), Align2::CENTER_CENTER, &format!("{:.0} / {:.0}", p.hp.ceil(), sim.max_hp()), 12.0, PAPER);
        for i in 0..MEALS {
            let c = pos2(x + 19.0 + i as f32 * 46.0, y - 64.0);
            paint.circle_filled(c, 20.0, dim(INK, 0.75));
            let Some(m) = p.meals.get(i) else { paint.circle_stroke(c, 18.0, Stroke::new(1.5, Color32::from_white_alpha(30))); continue };
            self.icon(ui, &m.item, Rect::from_center_size(c, Vec2::splat(30.0)), 1.0);
            let left = sim.content.items[&m.item].food.map_or(0.0, |f| m.left / f.time);
            let ring: Vec<Pos2> = (0..=48).map(|k| { let a = k as f32 / 48.0 * TAU * left - PI / 2.0; c + vec2(a.cos(), a.sin()) * 18.5 }).collect();
            paint.add(Shape::line(ring, Stroke::new(3.0, TEAL)));
        }
        if p.meals.is_empty() { self.text(ui, pos2(x + 142.0, y - 64.0), Align2::LEFT_CENTER, &self.say("배고픔", "Hungry"), 13.0, dim(PAPER, 0.8)); }
    }

    fn compass(&self, ui: &Ui, sim: &Sim, view: &View, r: Rect) {
        let (paint, c, half) = (ui.painter(), pos2(r.center().x, r.top() + 34.0), 210.0);
        paint.line_segment([c + vec2(-half, 14.0), c + vec2(half, 14.0)], Stroke::new(1.5, dim(LAMP, 0.35)));
        let to = sim.terrain.ring;
        let ring = (to[0] as f32 - sim.player.pos.x).atan2(to[2] as f32 - sim.player.pos.z);
        let names = [("N", 0.0), ("E", -PI / 2.0), ("S", PI), ("W", PI / 2.0)];
        let mark = sim.mark.map(|m| ("x", (m.x - sim.player.pos.x).atan2(m.z - sim.player.pos.z)));
        for (name, a) in names.into_iter().chain((0..24).map(|i| ("", i as f32 * TAU / 24.0))).chain([("*", ring)]).chain(mark) {
            let d = openheim_core::math::angle_diff(a, view.cam_yaw) / 1.15;
            if d.abs() > 1.0 { continue; }
            let (at, fade) = (c + vec2(d * half, 0.0), 1.0 - d.abs().powi(3));
            match name { "" => { paint.line_segment([at + vec2(0.0, 9.0), at + vec2(0.0, 14.0)], Stroke::new(1.0, dim(LAMP, 0.4 * fade))); } "*" => bell(paint, at, dim(LAMP, fade)), "x" => { for s in [-1.0, 1.0] { paint.line_segment([at + vec2(-6.0 * s, -6.0), at + vec2(6.0 * s, 6.0)], Stroke::new(3.0, dim(CORAL, fade))); } if let Some(m) = sim.mark { self.text(ui, at + vec2(0.0, 28.0), Align2::CENTER_CENTER, &format!("{:.0} m", m.distance(sim.player.pos)), 12.0, dim(PAPER, fade)); } } n => self.text(ui, at, Align2::CENTER_CENTER, n, 16.0, dim(PAPER, fade)) }
        }
        paint.add(Shape::convex_polygon(vec![c + vec2(-5.0, 22.0), c + vec2(5.0, 22.0), c + vec2(0.0, 15.0)], LAMP, Stroke::NONE));
        let (h, min) = ((view.day * 24.0) as u32, (view.day * 1440.0) as u32 % 60 / 10 * 10);
        let at = pos2(r.right() - 24.0, r.top() + 34.0);
        self.text(ui, at, Align2::RIGHT_CENTER, &format!("{h:02}:{min:02}"), 16.0, PAPER);
        let day = (6..19).contains(&h);
        paint.circle_filled(at - vec2(60.0, 0.0), 7.0, if day { LAMP } else { Color32::from_rgb(200, 210, 240) });
        self.text(ui, at + vec2(0.0, 20.0), Align2::RIGHT_CENTER, &format!("{:.0} fps", view.fps), 11.0, dim(PAPER, 0.5));
    }

    fn goal(&self, ui: &Ui, sim: &Sim, r: Rect) {
        let axe = sim.bag.count("axe") > 0;
        let has = |what: &str| sim.building.list.iter().any(|p| { let d = &sim.content.pieces[&p.kind]; p.kind == what || d.station.as_deref() == Some(what) });
        let kills = |item: &str| sim.bag.count(item) > 0;
        let text = if self.felled && has("bed") && kills("beaconeye") { self.say("군도의 불을 하나씩 다시 밝힌다", "Light the isles again, one by one") }
            else if self.felled && has("bed") && kills("lodestone") { self.say("늪의 무너진 등대 곁에서 자철석을 쓴다", "Use the lodestone beside a ruined lamp") }
            else if self.felled && has("bed") && kills("glider") { self.say("안개늪과 서리마루, 잿불벌을 찾아 나선다", "Set out for Mistfen, Rimefell and Emberwaste") }
            else if self.felled && has("bed") && kills("shovel") { self.say("삽으로 땅을 파고 돌무더기 곁의 보물을 찾는다", "Dig with the shovel, and look for treasure beside cairns") }
            else if self.felled && has("bed") && sim.bag.count("skyaxe") + sim.bag.count("skyblade") + sim.bag.count("spear") > 0 { self.say("삽을 만들어 땅을 파 본다", "Craft a shovel and break some ground") }
            else if self.felled && has("bed") { self.say("불을 피우고 궤짝을 채우며 집을 넓힌다", "Light a hearth, fill chests and grow the house") }
            else if self.felled && has("bench") { self.say("벽과 지붕을 올리고 침상을 놓는다", "Raise walls and a roof, then make a bed") }
            else if self.felled && sim.bag.count("hammer") > 0 { self.say("망치를 들고 작업대를 놓는다 (Q 목록)", "Hold the hammer and place a workbench (Q for the list)") }
            else if self.felled { self.say("나무를 모아 건축 망치를 만든다", "Gather wood and craft a builder hammer") }
            else if axe { self.say("돌도끼로 나무를 벤다. 쓰러지는 쪽을 조심!", "Fell a tree with the axe. Mind where it lands!") }
            else if self.wood_seen { self.say("Tab을 열어 돌도끼를 만든다", "Open Tab and craft a stone axe") }
            else { self.say("나뭇가지 4개와 돌 3개를 줍는다", "Gather 4 branches and 3 loose stones") };
        let at = r.left_top() + vec2(24.0, 24.0);
        ui.painter().rect_filled(Rect::from_min_size(at, vec2(3.0, 40.0)), 2.0, CORAL);
        self.text(ui, at + vec2(14.0, 9.0), Align2::LEFT_CENTER, &self.say("지금 할 일", "Next"), 12.0, LAMP);
        self.text(ui, at + vec2(14.0, 30.0), Align2::LEFT_CENTER, &text, 16.0, PAPER);
    }

    fn messages(&self, ui: &Ui, sim: &Sim, view: &View, r: Rect) {
        for (i, (item, n, left)) in self.gains.iter().enumerate() {
            let fade = left.min(1.0);
            let row = Rect::from_min_size(pos2(r.right() - 224.0 + (1.0 - fade) * 24.0, r.center().y - 60.0 + i as f32 * 42.0), vec2(200.0, 36.0));
            ui.painter().rect_filled(row, 8.0, dim(INK, 0.72 * fade));
            self.icon(ui, item, Rect::from_center_size(row.left_center() + vec2(22.0, 0.0), Vec2::splat(30.0)), fade);
            self.text(ui, row.left_center() + vec2(46.0, 0.0), Align2::LEFT_CENTER, &sim.content.items[item].name[self.lang], 14.0, dim(PAPER, fade));
            self.text(ui, row.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, &format!("+{n}"), 14.0, dim(LAMP, fade));
        }
        if let Some((text, left)) = &self.toast { self.pill(ui, pos2(r.center().x, r.bottom() - 150.0), None, text, left.min(1.0)); }
        if self.busy() { return; }
        if !view.playing { self.pill(ui, pos2(r.center().x, r.center().y + 90.0), None, &self.say("클릭해서 시작 · WASD 이동 · Shift 달리기 · F 구르기 · Tab 가방 · Esc 메뉴", "Click to play · WASD move · Shift sprint · F dodge · Tab pack · Esc menu"), 1.0); return; }
        ui.painter().circle(r.center(), 2.5, Color32::WHITE, Stroke::new(1.0, Color32::from_black_alpha(140)));
        let piece = |id: u32| sim.building.get(id);
        let label = sim.action().map(|a| match a {
            Action::Gather(p) => sim.content.props[&p.kind].name[self.lang].clone(),
            Action::Door(id) => if piece(id).is_some_and(|p| p.open) { self.say("문 닫기", "Close door") } else { self.say("문 열기", "Open door") },
            Action::Chest(_) => self.say("궤짝 열기", "Open chest"),
            Action::Bed(_) => if (0.27..0.74).contains(&view.day) { self.say("여기서 깨어나기", "Wake here from now on") } else { self.say("자기", "Sleep") },
            Action::Harvest(_, true) => self.say("거두기", "Harvest"),
            Action::Harvest(id, false) => { let left = piece(id).map_or(0.0, |p| sim.content.pieces[&p.kind].crop.as_ref().map_or(0.0, |c| c.2 * (1.0 - sim.growth(p)))); if self.lang == 0 { format!("자라는 중 ({:.0}분)", (left / 60.0).ceil()) } else { format!("Growing ({:.0} min)", (left / 60.0).ceil()) } }
            Action::Talk(id) => sim.creatures.iter().find(|c| c.id == id).map_or(String::new(), |c| { let n = &sim.content.creatures[&c.kind].name[self.lang]; if self.lang == 0 { format!("{n}와 이야기하기") } else { format!("Talk to {}", n.to_lowercase()) } }),
            Action::Station(id) => piece(id).map_or(String::new(), |p| sim.content.pieces[&p.kind].name[self.lang].clone()),
        });
        if let Some(text) = label { self.pill(ui, pos2(r.center().x, r.center().y + 76.0), Some("E"), &text, 1.0); }
    }

    /// What the hammer will place, what it costs and what is wrong with the spot.
    fn build_bar(&self, ui: &Ui, sim: &Sim, r: Rect) {
        let Some(d) = sim.content.pieces.get(&sim.build.kind) else { return };
        let bar = Rect::from_center_size(pos2(r.center().x, r.bottom() - 112.0), vec2(442.0, 62.0));
        ui.painter().rect(bar, 10.0, dim(INK, 0.78), Stroke::new(1.0, dim(LAMP, 0.35)), StrokeKind::Inside);
        self.icon(ui, &format!("piece/{}", sim.build.kind), Rect::from_center_size(bar.left_center() + vec2(36.0, 0.0), Vec2::splat(54.0)), 1.0);
        self.text(ui, bar.left_center() + vec2(72.0, -13.0), Align2::LEFT_CENTER, &d.name[self.lang], 16.0, PAPER);
        for (i, (need, n)) in d.cost.iter().enumerate() {
            let (at, have) = (bar.left_center() + vec2(72.0 + i as f32 * 78.0, 13.0), sim.bag.count(need));
            self.icon(ui, need, Rect::from_center_size(at + vec2(11.0, 0.0), Vec2::splat(24.0)), 1.0);
            self.text(ui, at + vec2(26.0, 0.0), Align2::LEFT_CENTER, &format!("{have}/{n}"), 13.0, if have >= *n { PAPER } else { CORAL });
        }
        let keys = [self.say("Q 목록 · 휠 회전", "Q list · Wheel turns"), self.say("클릭 놓기 · 우클릭 해체", "Click places · Right removes"), self.say("Shift 붙지 않게", "Shift ignores snapping")];
        for (i, k) in keys.iter().enumerate() { self.text(ui, bar.right_center() + vec2(-14.0, -17.0 + i as f32 * 17.0), Align2::RIGHT_CENTER, k, 11.5, dim(PAPER, 0.62)); }
        if let Some(why) = sim.build.ghost.as_ref().and_then(|g| g.refusal.as_ref()) { self.pill(ui, bar.center_top() - vec2(0.0, 24.0), None, &self.refusal(sim, why), 1.0); }
    }

    /// Every building piece with its cost.
    fn pieces(&mut self, ui: &mut Ui, sim: &mut Sim, r: Rect) {
        ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(90));
        const COLS: usize = 7;
        let (cell, gap, rows) = (vec2(138.0, 104.0), 8.0, sim.content.pieces.len().div_ceil(COLS));
        let size = vec2(COLS as f32 * (cell.x + gap) - gap + 52.0, rows as f32 * (cell.y + gap) - gap + 92.0);
        let panel = Rect::from_center_size(r.center() - vec2(0.0, 26.0), size);
        ui.painter().rect(panel, 14.0, Color32::from_rgba_unmultiplied(27, 27, 43, 244), Stroke::new(1.0, dim(LAMP, 0.3)), StrokeKind::Inside);
        self.text(ui, panel.min + vec2(26.0, 34.0), Align2::LEFT_CENTER, &self.say("건축", "Build"), 20.0, LAMP);
        let content = sim.content.clone();
        for (i, (id, d)) in content.pieces.iter().enumerate() {
            let at = Rect::from_min_size(panel.min + vec2(26.0 + (i % COLS) as f32 * (cell.x + gap), 66.0 + (i / COLS) as f32 * (cell.y + gap)), cell);
            let hit = ui.interact(at, ui.id().with(("piece", i)), Sense::click());
            let (picked, ready) = (sim.build.kind == *id, sim.bag.has(&d.cost));
            ui.painter().rect(at, 9.0, if picked { dim(LAMP, 0.24) } else if hit.hovered() { Color32::from_white_alpha(28) } else { Color32::from_white_alpha(10) }, Stroke::new(1.0, if picked { LAMP } else { Color32::from_white_alpha(22) }), StrokeKind::Inside);
            self.icon(ui, &format!("piece/{id}"), Rect::from_center_size(at.center_top() + vec2(0.0, 33.0), Vec2::splat(58.0)), if ready { 1.0 } else { 0.5 });
            self.text(ui, at.center_top() + vec2(0.0, 71.0), Align2::CENTER_CENTER, &d.name[self.lang], 13.5, dim(PAPER, if ready { 1.0 } else { 0.6 }));
            let width = d.cost.len() as f32 * 38.0;
            for (k, (need, n)) in d.cost.iter().enumerate() {
                let c = at.center_top() + vec2(k as f32 * 38.0 - width / 2.0 + 10.0, 90.0);
                self.icon(ui, need, Rect::from_center_size(c, Vec2::splat(18.0)), 1.0);
                self.text(ui, c + vec2(12.0, 0.0), Align2::LEFT_CENTER, &n.to_string(), 12.0, if sim.bag.count(need) >= *n { PAPER } else { CORAL });
            }
            if hit.clicked() { sim.build.kind = id.clone(); self.menu = false; }
        }
    }

    /// Bag on the left, recipes on the right, details of the chosen recipe below them.
    fn pack(&mut self, ui: &mut Ui, sim: &mut Sim, r: Rect) {
        ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(90));
        let size = vec2(892.0, 500.0);
        let panel = Rect::from_center_size(r.center() - vec2(0.0, 20.0), size);
        ui.painter().rect(panel, 14.0, Color32::from_rgba_unmultiplied(27, 27, 43, 244), Stroke::new(1.0, dim(LAMP, 0.3)), StrokeKind::Inside);
        let bag = panel.min + vec2(26.0, 26.0);
        self.text(ui, bag + vec2(0.0, 8.0), Align2::LEFT_CENTER, &self.say("가방", "Pack"), 20.0, LAMP);
        for i in 0..SLOTS {
            let gap = if i >= HOTBAR { 12.0 } else { 0.0 };
            let at = Rect::from_min_size(bag + vec2((i % HOTBAR) as f32 * 56.0, 34.0 + (i / HOTBAR) as f32 * 56.0 + gap), Vec2::splat(50.0));
            let slot = self.slot(ui, sim, i, at, "bag");
            if slot.clicked() { if sim.chest.is_some() { sim.stow(i); } else { sim.use_slot(i); } }
            if slot.secondary_clicked() { sim.throw(i); }
        }
        self.text(ui, bag + vec2(0.0, 288.0), Align2::LEFT_CENTER, &self.say("클릭 사용 · 끌어서 옮기기 · 우클릭 버리기", "Click to use · Drag to move · Right-click to drop"), 12.0, dim(PAPER, 0.6));
        let language = Rect::from_min_size(pos2(bag.x, panel.bottom() - 54.0), vec2(120.0, 30.0));
        if ui.put(language, egui::Button::new(if self.lang == 0 { "English" } else { "한국어" })).clicked() { self.lang = 1 - self.lang; }

        let list = Rect::from_min_size(panel.min + vec2(500.0, 26.0), vec2(366.0, 290.0));
        if sim.chest.is_some() {
            self.text(ui, list.min + vec2(0.0, 8.0), Align2::LEFT_CENTER, &self.say("궤짝", "Chest"), 20.0, LAMP);
            const COLS: usize = 6;
            for i in 0..openheim_core::building::CHEST_SLOTS {
                let at = Rect::from_min_size(list.min + vec2((i % COLS) as f32 * 56.0, 34.0 + (i / COLS) as f32 * 56.0), Vec2::splat(50.0));
                if self.slot(ui, sim, SLOTS + i, at, "chest").clicked() { sim.stow(SLOTS + i); }
            }
            self.text(ui, list.min + vec2(0.0, 220.0), Align2::LEFT_CENTER, &self.say("클릭하면 반대편으로 옮긴다", "Click to send to the other side"), 12.0, dim(PAPER, 0.6));
            return;
        }
        self.text(ui, list.min + vec2(0.0, 8.0), Align2::LEFT_CENTER, &self.say("제작", "Craft"), 20.0, LAMP);
        let mut rows: Vec<String> = sim.content.items.iter().filter(|(_, d)| d.recipe.is_some()).map(|(id, _)| id.clone()).collect();
        rows.sort_by_key(|id| (!sim.can_craft(id), sim.content.items[id].station.is_some()));
        let mut area = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(list.min + vec2(0.0, 34.0), list.max)));
        egui::ScrollArea::vertical().auto_shrink(false).show(&mut area, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for id in &rows {
                let (rect, hit) = ui.allocate_exact_size(vec2(ui.available_width() - 6.0, 42.0), Sense::click());
                let ready = sim.can_craft(id);
                let picked = self.chosen.as_ref() == Some(id);
                let fill = if picked { dim(LAMP, 0.24) } else if hit.hovered() { Color32::from_white_alpha(26) } else { Color32::from_white_alpha(10) };
                ui.painter().rect_filled(rect, 8.0, fill);
                self.icon(ui, id, Rect::from_center_size(rect.left_center() + vec2(26.0, 0.0), Vec2::splat(36.0)), if ready { 1.0 } else { 0.45 });
                self.text(ui, rect.left_center() + vec2(54.0, 0.0), Align2::LEFT_CENTER, &sim.content.items[id].name[self.lang], 15.0, dim(PAPER, if ready { 1.0 } else { 0.55 }));
                if ready { ui.painter().circle_filled(rect.right_center() - vec2(16.0, 0.0), 4.0, TEAL); }
                if hit.clicked() { self.chosen = Some(id.clone()); }
                if hit.double_clicked() { sim.craft(id); }
            }
        });
        let detail = Rect::from_min_max(pos2(list.left(), list.bottom() + 14.0), panel.max - vec2(26.0, 24.0));
        ui.painter().line_segment([detail.left_top(), detail.right_top()], Stroke::new(1.0, dim(LAMP, 0.25)));
        let Some(id) = self.chosen.clone().or_else(|| rows.first().cloned()) else { return };
        let Some(d) = sim.content.items.get(&id).cloned() else { return };
        let at = detail.min + vec2(0.0, 26.0);
        self.text(ui, at, Align2::LEFT_CENTER, &if d.yields > 1 { format!("{} ×{}", d.name[self.lang], d.yields) } else { d.name[self.lang].clone() }, 17.0, PAPER);
        self.text(ui, at + vec2(0.0, 22.0), Align2::LEFT_CENTER, &self.describe(&d), 13.0, dim(PAPER, 0.7));
        for (i, (need, n)) in d.recipe.iter().flatten().enumerate() {
            let (cell, have) = (at + vec2(i as f32 * 76.0, 46.0), sim.bag.count(need));
            self.icon(ui, need, Rect::from_min_size(cell, Vec2::splat(32.0)), 1.0);
            self.text(ui, cell + vec2(36.0, 17.0), Align2::LEFT_CENTER, &format!("{have}/{n}"), 14.0, if have >= *n { PAPER } else { CORAL });
        }
        let action = Rect::from_min_size(pos2(detail.right() - 126.0, detail.bottom() - 38.0), vec2(126.0, 38.0));
        if let Some(s) = d.station.as_ref().filter(|s| !sim.near_station(s)) { self.text(ui, action.right_center(), Align2::RIGHT_CENTER, &format!("{} {}", sim.content.stations.get(s).map_or(s.as_str(), |n| n[self.lang].as_str()), self.say("필요", "needed")), 14.0, CORAL); return; }
        let ready = sim.can_craft(&id);
        let label = egui::RichText::new(self.say("만들기", "Craft")).size(16.0).color(if ready { INK } else { dim(PAPER, 0.5) });
        let mut button = egui::Button::new(label);
        if ready { button = button.fill(CORAL); }
        if ui.put(action, button).clicked() && ready { sim.craft(&id); }
    }

    fn describe(&self, d: &ItemDef) -> String {
        if let Some(t) = &d.desc { return t[self.lang].clone(); }
        if let Some(f) = d.food { return if self.lang == 0 { format!("체력 +{:.0}  기력 +{:.0}  {:.0}분", f.hp, f.stamina, f.time / 60.0) } else { format!("Health +{:.0}  Stamina +{:.0}  {:.0} min", f.hp, f.stamina, f.time / 60.0) }; }
        if let Some(w) = d.weapon { return if self.lang == 0 { format!("공격력 {:.0}  기력 소모 {:.0}", w.damage, w.stamina) } else { format!("Damage {:.0}  Stamina {:.0}", w.damage, w.stamina) }; }
        if let Some(b) = d.block { return if self.lang == 0 { format!("방어 {b:.0}") } else { format!("Block {b:.0}") }; }
        String::new()
    }

    /// An inventory slot; draggable while the pack is open.
    fn slot(&self, ui: &mut Ui, sim: &mut Sim, i: usize, at: Rect, group: &str) -> Response {
        let stack = sim.slot(i).cloned();
        let hit = ui.interact(at, ui.id().with((group, i)), if self.open { Sense::click_and_drag() } else { Sense::hover() });
        let active = i == sim.selected;
        ui.painter().rect(at, 9.0, if active { dim(LAMP, 0.28) } else { dim(INK, 0.72) }, Stroke::new(if active { 2.0 } else { 1.0 }, if active { LAMP } else if hit.hovered() && self.open { TEAL } else { Color32::from_white_alpha(28) }), StrokeKind::Inside);
        if i < HOTBAR { self.text(ui, at.min + vec2(5.0, 9.0), Align2::LEFT_CENTER, &(i + 1).to_string(), 11.0, dim(PAPER, 0.55)); }
        if let Some(s) = &stack {
            self.icon(ui, &s.item, at.shrink(4.0), if hit.dragged() { 0.35 } else { 1.0 });
            if s.n > 1 { self.text(ui, at.max - vec2(5.0, 9.0), Align2::RIGHT_CENTER, &s.n.to_string(), 13.0, PAPER); }
            hit.dnd_set_drag_payload(i);
            if hit.dragged() && let Some(p) = ui.pointer_latest_pos() { let top = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, ui.id())); if let Some(t) = self.icons.get(&s.item) { top.image(*t, Rect::from_center_size(p, Vec2::splat(46.0)), full(), Color32::WHITE); } }
            if self.open { hit.clone().on_hover_text(format!("{}\n{}", sim.content.items[&s.item].name[self.lang], self.describe(&sim.content.items[&s.item])).trim_end().to_owned()); }
        }
        if let Some(from) = hit.dnd_release_payload::<usize>() { sim.shift(*from, i); }
        hit
    }

    fn icon(&self, ui: &Ui, item: &str, at: Rect, alpha: f32) { if let Some(t) = self.icons.get(item) { ui.painter().image(*t, at, full(), Color32::WHITE.gamma_multiply(alpha)); } }
    pub fn text(&self, ui: &Ui, at: Pos2, align: Align2, text: &str, size: f32, color: Color32) {
        let a = f32::from(color.a()) / 255.0;
        ui.painter().text(at + vec2(0.0, 1.5), align, text, FontId::proportional(size), Color32::BLACK.gamma_multiply(0.6 * a));
        ui.painter().text(at, align, text, FontId::proportional(size), color);
    }
    fn pill(&self, ui: &Ui, center: Pos2, key: Option<&str>, text: &str, alpha: f32) {
        let paint = ui.painter();
        let g = paint.layout_no_wrap(text.to_owned(), FontId::proportional(15.0), dim(PAPER, alpha));
        let lead = if key.is_some() { 34.0 } else { 0.0 };
        let r = Rect::from_center_size(center, g.size() + vec2(28.0 + lead, 14.0));
        paint.rect_filled(r, 9.0, dim(INK, 0.75 * alpha));
        if let Some(k) = key { let c = r.left_center() + vec2(23.0, 0.0); paint.rect_filled(Rect::from_center_size(c, Vec2::splat(22.0)), 5.0, PAPER); paint.text(c, Align2::CENTER_CENTER, k, FontId::proportional(14.0), INK); }
        paint.galley(pos2(r.left() + 14.0 + lead, r.center().y - g.size().y / 2.0), g, PAPER);
    }
}

/// Colour that fades in from all four edges of the screen.
fn vignette(paint: &egui::Painter, r: Rect, color: Color32, depth: f32) {
    let mut mesh = egui::Mesh::default();
    let inner = r.shrink2(vec2(depth * 1.3, depth));
    let ring = |r: Rect| [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
    for (corners, c) in [(ring(r), color), (ring(r.shrink2(vec2(depth * 0.5, depth * 0.38))), dim(color, 0.42)), (ring(inner), Color32::TRANSPARENT)] { for p in corners { mesh.colored_vertex(p, c); } }
    for band in 0..2u32 { for i in 0..4u32 { let (a, b) = (band * 4 + i, band * 4 + (i + 1) % 4); mesh.add_triangle(a, b, b + 4); mesh.add_triangle(a, b + 4, a + 4); } }
    paint.add(Shape::mesh(mesh));
}
fn full() -> Rect { Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)) }
fn bell(paint: &egui::Painter, c: Pos2, color: Color32) {
    paint.add(Shape::convex_polygon(vec![c + vec2(-3.5, -7.0), c + vec2(3.5, -7.0), c + vec2(5.5, 2.0), c + vec2(8.0, 5.0), c + vec2(-8.0, 5.0), c + vec2(-5.5, 2.0)], color, Stroke::NONE));
    paint.circle_filled(c + vec2(0.0, 7.0), 2.0, color);
}
