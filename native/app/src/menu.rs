//! The first screen: play alone or join others. Also remembers who the player is.
use crate::ui::{CORAL, Hud, INK, LAMP, PAPER, TEAL, dim};
use egui::{Align2, Color32, Rect, RichText, Stroke, StrokeKind, TextEdit, Ui, pos2, vec2};
use openheim_net::{Info, NAME_LENGTH, clean_name, link::Why, wire::ask_then};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::{Arc, Mutex}, time::Duration};
use web_time::Instant;

/// Servers anyone may join, listed in `servers.json`.
#[derive(Clone, Deserialize)]
struct Listed { /// [Korean, English]
    name: [String; 2], address: String }

/// Kept in the user's data directory.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile { pub name: String, /// Recognises this player on servers they return to. Anyone who has it can play as them.
    pub key: String, pub address: String, pub lang: usize }
impl Default for Profile {
    fn default() -> Self {
        use crate::home::random;
        Self { name: String::new(), key: format!("{:016x}{:016x}", random(), random()), address: String::new(), lang: 0 }
    }
}
const FILE: &str = "player.json";
impl Profile {
    pub fn load() -> Self {
        let fresh = || { let p = Self::default(); p.store(); p };
        crate::home::read(FILE).and_then(|t| serde_json::from_str::<Self>(&t).ok()).filter(|p| p.key.len() >= 16 && p.lang < 2).unwrap_or_else(fresh)
    }
    pub fn store(&self) {
        crate::home::write(FILE, &serde_json::to_string_pretty(self).expect("plain data"));
    }
}

pub enum Choice { /// Close the menu and go on.
    Back, Alone, Join { address: String, password: String }, Cancel, Quit }
/// What the menu needs to know about the game behind it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Behind { /// Nothing was started yet.
    Title, Alone, Online }

/// A page cannot reach just any server, nor close itself.
const WEB: bool = cfg!(target_arch = "wasm32");
type Answer = Result<Info, Why>;
pub struct Menu { pub profile: Profile, password: String, listed: Vec<Listed>, answers: Arc<Mutex<HashMap<String, Answer>>>, asked: Option<Instant>, /// What went wrong last time.
    pub notice: Option<Why>, /// The address being joined.
    pub joining: Option<String> }

impl Menu {
    pub fn new() -> Self {
        let mut listed: Vec<Listed> = serde_json::from_str(include_str!("../servers.json")).expect("servers.json is checked by a test");
        if let Some(address) = crate::home::server() { listed = vec![Listed { name: [address.clone(), address.clone()], address }]; }
        Self { profile: Profile::load(), password: String::new(), listed, answers: Arc::default(), asked: None, notice: None, joining: None }
    }
    /// Ask the listed servers how full they are, now and then.
    fn look(&mut self) {
        if self.asked.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) { return; }
        self.asked = Some(Instant::now());
        for s in &self.listed {
            let (address, answers) = (s.address.clone(), self.answers.clone());
            ask_then(&s.address, move |a| { answers.lock().unwrap().insert(address, a); });
        }
    }

    pub fn draw(&mut self, ui: &mut Ui, hud: &mut Hud, behind: Behind) -> Option<Choice> {
        self.look();
        let (r, mut choice) = (ui.max_rect(), None);
        let say = |ko: &str, en: &str| if hud.lang == 0 { ko } else { en }.to_owned();
        ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(if behind == Behind::Title { 70 } else { 120 }));
        let height = if self.joining.is_some() { 152.0 } else { (if WEB { 216.0 } else { 354.0 }) + 56.0 * self.listed.len() as f32 + if behind == Behind::Online { 46.0 } else { 0.0 } };
        let panel = Rect::from_center_size(r.center() + vec2(0.0, 48.0), vec2(460.0, height));
        hud.text(ui, pos2(r.center().x, (panel.top() - 62.0).max(r.top() + 40.0)), Align2::CENTER_CENTER, "OPENHEIM", 54.0, LAMP);
        ui.painter().rect(panel, 14.0, Color32::from_rgba_unmultiplied(27, 27, 43, 238), Stroke::new(1.0, dim(LAMP, 0.3)), StrokeKind::Inside);

        let (x, width) = (panel.left() + 28.0, panel.width() - 56.0);
        let mut y = panel.top() + 26.0;
        let mut row = |h: f32| { let at = Rect::from_min_size(pos2(x, y), vec2(width, h)); y += h + 12.0; at };
        let button = |text: String, main: bool| { let b = egui::Button::new(RichText::new(text).size(17.0).color(if main { INK } else { PAPER })); if main { b.fill(CORAL) } else { b } };

        if let Some(address) = &self.joining {
            let at = row(44.0);
            hud.text(ui, at.center(), Align2::CENTER_CENTER, &format!("{} {address}", say("들어가는 중", "Joining")), 17.0, PAPER);
            if ui.put(row(44.0), button(say("그만두기", "Cancel"), false)).clicked() { choice = Some(Choice::Cancel); }
            return choice;
        }
        match behind {
            Behind::Online => if ui.put(row(44.0), button(say("돌아가기", "Back to the game"), true)).clicked() { choice = Some(Choice::Back); },
            Behind::Alone => if ui.put(row(44.0), button(say("이어서 하기", "Continue"), true)).clicked() { choice = Some(Choice::Back); },
            Behind::Title => if ui.put(row(44.0), button(say("혼자 하기", "Play alone"), true)).clicked() { choice = Some(Choice::Alone); },
        }
        if behind == Behind::Online && ui.put(row(34.0), button(say("나가서 혼자 하기", "Leave and play alone"), false)).clicked() { choice = Some(Choice::Alone); }

        hud.text(ui, row(20.0).left_center() + vec2(0.0, 6.0), Align2::LEFT_CENTER, &say("함께 하기", "Play together"), 15.0, LAMP);
        let mut field = |ui: &mut Ui, label: String, hint: String, text: &mut String, most: usize, secret: bool| {
            let at = row(34.0);
            hud.text(ui, at.left_center(), Align2::LEFT_CENTER, &label, 14.0, dim(PAPER, 0.8));
            let edit = TextEdit::singleline(text).char_limit(most).password(secret).hint_text(hint).vertical_align(egui::Align::Center).font(egui::FontId::proportional(15.0));
            ui.put(Rect::from_min_max(pos2(at.left() + 92.0, at.top()), at.max), edit)
        };
        field(ui, say("이름", "Name"), say("다른 사람에게 보이는 이름", "What others see"), &mut self.profile.name, NAME_LENGTH, false);
        let join = |address: &str, password: &str| Some(Choice::Join { address: address.trim().to_owned(), password: password.to_owned() });
        if !WEB {
        let typed = field(ui, say("주소", "Address"), "example.com".into(), &mut self.profile.address, 200, false);
        field(ui, say("비밀번호", "Password"), say("없으면 비워 둔다", "Leave empty if there is none"), &mut self.password, 64, true);
        let entered = typed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let ready = !self.profile.address.trim().is_empty();
        if (ui.put(row(40.0), button(say("이 주소로 들어가기", "Join this address"), false)).clicked() || entered) && ready { choice = join(&self.profile.address, &self.password); }
        }
        let answers = self.answers.lock().unwrap();
        for s in &self.listed {
            let at = row(44.0);
            if ui.put(at, button(s.name[hud.lang].clone(), false).stroke(Stroke::new(1.0, dim(LAMP, 0.6)))).clicked() { choice = join(&s.address, ""); }
            let (state, color) = match answers.get(&s.address) {
                Some(Ok(i)) => (format!("{} / {}", i.players, i.most), TEAL),
                Some(Err(Why::Version(_))) => (say("새 버전 필요", "Needs an update"), LAMP),
                Some(Err(_)) => (say("쉬는 중", "Offline"), dim(PAPER, 0.5)),
                None => ("…".into(), dim(PAPER, 0.5)),
            };
            hud.text(ui, at.right_center() - vec2(14.0, 0.0), Align2::RIGHT_CENTER, &state, 13.0, color);
        }
        drop(answers);
        if let Some(why) = &self.notice { hud.text(ui, pos2(r.center().x, panel.top() - 14.0), Align2::CENTER_CENTER, &explain(why, hud.lang), 14.5, CORAL); }
        let at = row(30.0);
        let half = vec2(if WEB { at.width() } else { at.width() / 2.0 - 6.0 }, at.height());
        if ui.put(Rect::from_min_size(at.min, half), egui::Button::new(if hud.lang == 0 { "English" } else { "한국어" })).clicked() { hud.lang = 1 - hud.lang; self.profile.lang = hud.lang; self.profile.store(); }
        if !WEB && ui.put(Rect::from_min_size(at.min + vec2(half.x + 12.0, 0.0), half), egui::Button::new(if hud.lang == 0 { "끝내기" } else { "Quit" })).clicked() { choice = Some(Choice::Quit); }

        if let Some(Choice::Join { .. }) = &choice { self.notice = None; self.profile.name = clean_name(&self.profile.name); self.profile.store(); }
        choice
    }
}

pub fn explain(why: &Why, lang: usize) -> String {
    let say = |ko: &str, en: &str| if lang == 0 { ko } else { en }.to_owned();
    match why {
        Why::Version(theirs) if WEB && *theirs > openheim_net::PROTOCOL => say("서버가 새 버전입니다. 이 페이지를 새로고침해 주세요", "The server is newer. Please reload this page"),
        Why::Version(theirs) if *theirs > openheim_net::PROTOCOL => say("서버가 새 버전입니다. 게임을 다시 내려받아 주세요 (github.com/MovieHolic-Plex/openheim)", "The server is newer. Please download the game again (github.com/MovieHolic-Plex/openheim)"),
        Why::Version(_) => say("서버가 아직 옛 버전입니다", "The server still runs an older version"),
        Why::Full => say("자리가 다 찼습니다", "The server is full"),
        Why::WrongPassword => say("비밀번호가 다릅니다", "Wrong password"),
        Why::Kicked => say("관리자가 내보냈습니다. 5분 뒤에 다시 들어올 수 있습니다", "An admin sent you out. You can come back in five minutes"),
        Why::Banned => say("이 서버에서 차단되었습니다", "You are banned from this server"),
        Why::Unreachable(e) => format!("{} ({e})", say("서버에 닿지 않습니다", "Cannot reach the server")),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_server_list_can_be_read() { let l: Vec<super::Listed> = serde_json::from_str(include_str!("../servers.json")).unwrap(); assert!(l.iter().all(|s| !s.address.is_empty())); }
}
