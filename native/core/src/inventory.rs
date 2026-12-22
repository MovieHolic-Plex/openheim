//! Slot inventory. The first `HOTBAR` slots are the hotbar.
use crate::content::Content;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

pub const HOTBAR: usize = 8;
pub const SLOTS: usize = 32;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stack { pub item: String, pub n: u32 }
#[derive(Clone, Debug)]
pub struct Inventory { pub slots: Vec<Option<Stack>> }
impl Default for Inventory { fn default() -> Self { Self { slots: vec![None; SLOTS] } } }

impl Inventory {
    pub fn count(&self, item: &str) -> u32 { self.slots.iter().flatten().filter(|s| s.item == item).map(|s| s.n).sum() }

    /// Adds up to `n` items and returns how many did not fit.
    pub fn add(&mut self, content: &Content, item: &str, mut n: u32) -> u32 {
        let max = content.items.get(item).map_or(1, |d| d.stack);
        for s in self.slots.iter_mut().flatten().filter(|s| s.item == item && s.n < max) { let k = n.min(max - s.n); s.n += k; n -= k; }
        for s in self.slots.iter_mut().filter(|s| s.is_none()) { if n == 0 { break; } let k = n.min(max); *s = Some(Stack { item: item.into(), n: k }); n -= k; }
        n
    }

    /// Takes exactly `n`, or nothing.
    pub fn remove(&mut self, item: &str, mut n: u32) -> bool {
        if self.count(item) < n { return false; }
        for slot in self.slots.iter_mut().rev() {
            if let Some(s) = slot && s.item == item { let k = n.min(s.n); s.n -= k; n -= k; if s.n == 0 { *slot = None; } }
        }
        true
    }

    pub fn has(&self, cost: &IndexMap<String, u32>) -> bool { cost.iter().all(|(i, n)| self.count(i) >= *n) }

    /// Move, merge or swap two slots.
    pub fn shift(&mut self, content: &Content, from: usize, to: usize) {
        if from == to || from >= self.slots.len() || to >= self.slots.len() { return; }
        let Some(mut a) = self.slots[from].take() else { return };
        match &mut self.slots[to] {
            Some(b) if b.item == a.item => {
                let k = a.n.min(content.items.get(&a.item).map_or(1, |d| d.stack).saturating_sub(b.n));
                b.n += k; a.n -= k;
                if a.n > 0 { self.slots[from] = Some(a); }
            }
            _ => self.slots[from] = self.slots[to].replace(a),
        }
    }

    /// Crafts one batch. Leaves everything untouched when ingredients or room are missing.
    pub fn craft(&mut self, content: &Content, item: &str) -> bool {
        let Some(def) = content.items.get(item) else { return false };
        let Some(recipe) = def.recipe.as_ref().filter(|r| self.has(r)) else { return false };
        let mut next = self.clone();
        for (i, n) in recipe { next.remove(i, *n); }
        if next.add(content, item, def.yields) > 0 { return false; }
        *self = next;
        true
    }
}
