//! What people say to each other, at the lower left. Lines fade while playing and come back while typing.
use crate::ui::{CORAL, INK, LAMP, PAPER, TEAL, dim};
use egui::{Color32, FontId, Key, Rect, TextEdit, TextFormat, Ui, pos2, text::LayoutJob, vec2};
use openheim_net::{TEXT_LENGTH, Word};
use std::collections::HashSet;
use web_time::Instant;

const WIDTH: f32 = 400.0;
/// Seconds a line stays, and how many are kept.
const STAY: f32 = 14.0;
const KEPT: usize = 100;

struct Line { who: Option<String>, mine: bool, text: String, color: Color32, born: Instant }
#[derive(Default)]
pub struct Chat { pub open: bool, pub text: String, lines: Vec<Line>, /// Names, in small letters, that this player does not want to hear.
    muted: HashSet<String>, /// Typed and not sent yet.
    pub out: Vec<String> }

impl Chat {
    pub fn clear(&mut self) { *self = Self { muted: std::mem::take(&mut self.muted), ..Self::default() }; }
    fn add(&mut self, who: Option<String>, mine: bool, text: String, color: Color32) {
        self.lines.push(Line { who, mine, text, color, born: Instant::now() });
        if self.lines.len() > KEPT { self.lines.remove(0); }
    }
    fn note(&mut self, text: String) { self.add(None, false, text, LAMP); }
    /// Something arrived. `me` is this player's number.
    pub fn take(&mut self, word: Word, me: u32, lang: usize) {
        let ko = lang == 0;
        let say = |k: &str, e: &str| if ko { k } else { e }.to_owned();
        let list = |names: Vec<String>| if names.is_empty() { say("없음", "nobody") } else { names.join(", ") };
        let text = match word {
            Word::Said { id, name, text } => { if id == me || !self.muted.contains(&name.to_lowercase()) { self.add(Some(name), id == me, text, PAPER); } return; }
            Word::Here(all) => format!("{}: {}", say("함께 있는 사람", "Here now"), list(all.into_iter().map(|(id, name)| format!("{name} #{id}")).collect())),
            Word::Mark(m) => format!("{}: {m}", say("서버의 admins.txt에 넣을 표식", "Your mark for the server's admins.txt")),
            Word::Kicked(n) => if ko { format!("{n} 님을 내보냈습니다") } else { format!("{n} was kicked") },
            Word::Banned(n) => if ko { format!("{n} 님을 차단했습니다") } else { format!("{n} was banned") },
            Word::Unbanned(n) => if ko { format!("{n} 님의 차단을 풀었습니다") } else { format!("{n} may come back") },
            Word::Bans(names) => format!("{}: {}", say("차단된 사람", "Banned"), list(names)),
            Word::Trusted(names) => format!("{}: {}", say("내가 지은 것을 고칠 수 있는 사람", "May change what you built"), list(names)),
            Word::TrustedBy(n) => if ko { format!("이제 {n} 님이 지은 것을 고칠 수 있습니다") } else { format!("You may now change what {n} built") },
            Word::Builder(Some(n)) => if ko { format!("{n} 님이 지었습니다") } else { format!("Built by {n}") },
            Word::Builder(None) => say("가까이에 주인이 있는 것이 없습니다", "Nothing here belongs to anyone"),
            Word::Nobody(n) => if ko { format!("'{n}'(이)라는 사람이 없습니다") } else { format!("There is nobody called '{n}'") },
            Word::NotAdmin => say("그럴 권한이 없습니다", "You may not do that"),
            Word::Unknown => say("모르는 명령입니다. /help를 보세요", "Unknown command. Try /help"),
            Word::TooFast => { self.add(None, false, say("조금 천천히 말해 주세요", "Slow down a little"), CORAL); return; }
        };
        self.note(text);
    }
    /// Sends what was typed, or does it here when it only concerns this player.
    fn submit(&mut self, lang: usize) {
        let text = std::mem::take(&mut self.text).trim().to_owned();
        self.open = false;
        let ko = lang == 0;
        if text == "/help" {
            for l in if ko { ["/list 함께 있는 사람 · /mute 이름 안 듣기, 다시 치면 풀기", "/trust 이름 내가 지은 것을 고치게 허락 · /untrust 이름 · /who 누가 지었나", "관리자: /kick 이름 · /ban 이름 · /unban 이름 · /bans", "이름 대신 /list에 나온 #번호도 됩니다"] } else { ["/list who is here · /mute NAME stop or resume hearing someone", "/trust NAME may change what you built · /untrust NAME · /who built this", "Admins: /kick NAME · /ban NAME · /unban NAME · /bans", "Instead of a name, the #number from /list works too"] } { self.note(l.into()); }
        } else if let Some(name) = text.strip_prefix("/mute").filter(|n| n.is_empty() || n.starts_with(' ')).map(str::trim) {
            let key = name.to_lowercase();
            if name.is_empty() { let mut all: Vec<_> = self.muted.iter().cloned().collect(); all.sort(); self.note(format!("{}: {}", if ko { "안 듣는 사람" } else { "Muted" }, if all.is_empty() { "-".into() } else { all.join(", ") })); }
            else if self.muted.remove(&key) { self.note(if ko { format!("{name} 님의 말을 다시 듣습니다") } else { format!("You hear {name} again") }); }
            else { self.muted.insert(key); self.note(if ko { format!("{name} 님의 말을 듣지 않습니다") } else { format!("You no longer hear {name}") }); }
        } else if !text.is_empty() { self.out.push(text); }
    }

    pub fn draw(&mut self, ui: &mut Ui, lang: usize, r: Rect) {
        let left = r.left() + 24.0;
        let mut bottom = r.bottom() - 124.0;
        if self.open {
            let field = Rect::from_min_size(pos2(left, bottom - 32.0), vec2(WIDTH, 32.0));
            let hint = if lang == 0 { "Enter 보내기 · Esc 닫기 · /help" } else { "Enter to send · Esc to close · /help" };
            let edit = TextEdit::singleline(&mut self.text).char_limit(TEXT_LENGTH).hint_text(hint).vertical_align(egui::Align::Center).font(FontId::proportional(15.0));
            ui.painter().rect_filled(field.expand(3.0), 8.0, dim(INK, 0.9));
            let edit = ui.put(field, edit);
            if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) { self.submit(lang); } else if !edit.has_focus() { edit.request_focus(); }
        }
        bottom -= 42.0;
        // Newest at the bottom, as many as fit below the goal.
        for l in self.lines.iter().rev().take(if self.open { 14 } else { 6 }) {
            let alpha = if self.open { 1.0 } else { (STAY - l.born.elapsed().as_secs_f32()).clamp(0.0, 1.0) };
            if alpha <= 0.0 { break; }
            let mut job = LayoutJob { wrap: egui::text::TextWrapping { max_width: WIDTH - 16.0, break_anywhere: false, ..Default::default() }, ..Default::default() };
            let format = |c: Color32| TextFormat { font_id: FontId::proportional(14.5), color: dim(c, alpha), ..Default::default() };
            if let Some(w) = &l.who { job.append(w, 0.0, format(if l.mine { TEAL } else { LAMP })); }
            job.append(&l.text, if l.who.is_some() { 8.0 } else { 0.0 }, format(l.color));
            let g = ui.painter().layout_job(job);
            let back = Rect::from_min_size(pos2(left, bottom - g.size().y - 6.0), g.size() + vec2(16.0, 6.0));
            if back.top() < r.top() + 120.0 { break; }
            ui.painter().rect_filled(back, 6.0, dim(INK, 0.62 * alpha));
            ui.painter().galley(back.min + vec2(8.0, 3.0), g, PAPER);
            bottom = back.top() - 3.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn said(name: &str) -> Word { Word::Said { id: 2, name: name.into(), text: "hi".into() } }
    #[test]
    fn typed_sent_and_closed_with_the_keyboard() {
        let (ctx, mut c) = (egui::Context::default(), Chat { open: true, ..Chat::default() });
        let r = Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 720.0));
        let enter = |pressed| egui::Event::Key { key: Key::Enter, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        let frame = |c: &mut Chat, events: Vec<egui::Event>| { let _ = ctx.run_ui(egui::RawInput { screen_rect: Some(r), events, ..Default::default() }, |ui| c.draw(ui, 0, r)); };
        // The Enter that opened it must not send an empty line.
        frame(&mut c, vec![enter(true), enter(false)]);
        assert!(c.open);
        frame(&mut c, vec![egui::Event::Text("안녕".into())]);
        frame(&mut c, vec![egui::Event::Ime(egui::ImeEvent::Commit("하세요".into())), enter(true)]);
        assert_eq!((c.open, c.out.as_slice()), (false, &["안녕하세요".to_owned()][..]));
    }
    #[test]
    fn muting_is_between_you_and_your_ears() {
        let mut c = Chat::default();
        let type_in = |c: &mut Chat, t: &str| { c.text = t.into(); c.submit(1); };
        type_in(&mut c, "/mute Troll");
        c.take(said("troll"), 1, 1);
        assert_eq!((c.lines.len(), c.out.len()), (1, 0));
        type_in(&mut c, "/mute troll");
        c.take(said("Troll"), 1, 1);
        assert_eq!(c.lines.len(), 3);
        type_in(&mut c, "  hello ");
        type_in(&mut c, " ");
        assert_eq!(c.out, ["hello"]);
    }
}
