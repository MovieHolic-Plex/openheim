//! What only a browser needs: starting from a page, typing with an input method, and a mouse that can escape.
use egui::{Event, ImeEvent, Key, Modifiers};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::{JsCast, JsValue, prelude::Closure};
use web_sys::{CompositionEvent, Document, HtmlCanvasElement, HtmlInputElement, KeyboardEvent};

pub fn log(text: &str) { web_sys::console::log_1(&JsValue::from_str(text)); }
fn document() -> Document { web_sys::window().and_then(|w| w.document()).expect("a page") }
pub fn canvas() -> HtmlCanvasElement { document().get_element_by_id("game").and_then(|e| e.dyn_into().ok()).expect("the page has a canvas called game") }
/// Names this build, so that a browser never mixes files of two.
pub fn build() -> String { document().document_element().and_then(|e| e.get_attribute("data-build")).unwrap_or_default() }
pub fn locked() -> bool { document().pointer_lock_element().is_some() }

/// The page covers the canvas until the game can be seen; it also shows what went wrong.
pub fn uncover() { if let Some(e) = document().get_element_by_id("cover") { e.remove(); } }
pub fn fail(why: &str) { log(why); if let Some(e) = document().get_element_by_id("state") { e.set_text_content(Some(why)); } }

pub async fn fetch(url: &str) -> Result<Vec<u8>, String> {
    let odd = |e: JsValue| format!("{url}: {e:?}");
    let window = web_sys::window().ok_or("no window")?;
    let answer: web_sys::Response = wasm_bindgen_futures::JsFuture::from(window.fetch_with_str(url)).await.map_err(odd)?.dyn_into().map_err(odd)?;
    if !answer.ok() { return Err(format!("{url}: {}", answer.status())); }
    let buffer = wasm_bindgen_futures::JsFuture::from(answer.array_buffer().map_err(odd)?).await.map_err(odd)?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

/// A canvas cannot take text from an input method. This unseen field does, while the interface has something to type into.
pub struct Typist { field: HtmlInputElement, events: Rc<RefCell<Vec<Event>>> }
impl Typist {
    pub fn new() -> Self {
        let field: HtmlInputElement = document().create_element("input").ok().and_then(|e| e.dyn_into().ok()).expect("an input field");
        for (k, v) in [("type", "text"), ("autocomplete", "off"), ("autocapitalize", "off"), ("spellcheck", "false"), ("aria-label", "chat"), ("style", "position:absolute;left:24px;bottom:150px;width:1px;height:1px;opacity:0;border:0;padding:0")] { let _ = field.set_attribute(k, v); }
        if let Some(b) = document().body() { let _ = b.append_child(&field); }
        let events: Rc<RefCell<Vec<Event>>> = Rc::default();
        let composing = Rc::new(RefCell::new(false));
        let on = |name: &str, f: Box<dyn FnMut(web_sys::Event)>| { let c = Closure::<dyn FnMut(web_sys::Event)>::wrap(f); let _ = field.add_event_listener_with_callback(name, c.as_ref().unchecked_ref()); c.forget(); };
        let (f, e, c) = (field.clone(), events.clone(), composing.clone());
        on("input", Box::new(move |_| if !*c.borrow() { let text = f.value(); f.set_value(""); if !text.is_empty() { e.borrow_mut().push(Event::Text(text)); } }));
        let c = composing.clone();
        on("compositionstart", Box::new(move |_| { *c.borrow_mut() = true; }));
        let e = events.clone();
        on("compositionupdate", Box::new(move |ev| if let Some(text) = ev.dyn_ref::<CompositionEvent>().and_then(CompositionEvent::data) { e.borrow_mut().push(Event::Ime(ImeEvent::Preedit { text, active_range_chars: None })); }));
        let (f, e, c) = (field.clone(), events.clone(), composing);
        on("compositionend", Box::new(move |ev| {
            *c.borrow_mut() = false;
            f.set_value("");
            let mut e = e.borrow_mut();
            if let Some(text) = ev.dyn_ref::<CompositionEvent>().and_then(CompositionEvent::data) { e.push(Event::Ime(ImeEvent::Commit(text))); }
        }));
        let e = events.clone();
        on("keydown", Box::new(move |ev| {
            let Some(k) = ev.dyn_ref::<KeyboardEvent>().filter(|k| !k.is_composing()) else { return };
            let key = match k.key().as_str() { "Enter" => Key::Enter, "Escape" => Key::Escape, "Backspace" => Key::Backspace, "Delete" => Key::Delete, "Tab" => Key::Tab, "ArrowLeft" => Key::ArrowLeft, "ArrowRight" => Key::ArrowRight, "Home" => Key::Home, "End" => Key::End, _ => return };
            k.prevent_default();
            let modifiers = Modifiers { shift: k.shift_key(), ctrl: k.ctrl_key(), command: k.ctrl_key() || k.meta_key(), ..Modifiers::NONE };
            for pressed in [true, false] { e.borrow_mut().push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }); }
        }));
        Self { field, events }
    }
    /// Hold the keyboard while somebody types; give it back to the game afterwards.
    pub fn attend(&self, typing: bool) {
        let here = document().active_element().is_some_and(|e| e.is_same_node(Some(&self.field)));
        if typing && !here { let _ = self.field.focus(); }
        if !typing && here { let _ = self.field.blur(); let _ = canvas().focus(); }
    }
    pub fn take(&self) -> Vec<Event> { std::mem::take(&mut self.events.borrow_mut()) }
}
