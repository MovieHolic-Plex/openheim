// Slot inventory. The first 8 slots are the hotbar. A slot is null or {id, n}.
import { ITEMS } from '../content/items.js';

export const HOTBAR = 8;

export class Inventory {
  constructor(size = 32, slots) { this.slots = Array.from({ length: size }, (_, i) => slots?.[i] ?? null); }

  count(id) { return this.slots.reduce((n, s) => n + (s?.id === id ? s.n : 0), 0); }

  /** Adds up to n items; returns how many did not fit. */
  add(id, n = 1) {
    const max = ITEMS[id].stack || 1;
    for (const s of this.slots) if (s?.id === id && s.n < max && n > 0) { const k = Math.min(max - s.n, n); s.n += k; n -= k; }
    for (let i = 0; i < this.slots.length && n > 0; i++) if (!this.slots[i]) { const k = Math.min(max, n); this.slots[i] = { id, n: k }; n -= k; }
    return n;
  }

  remove(id, n = 1) {
    if (this.count(id) < n) return false;
    for (let i = this.slots.length - 1; i >= 0 && n > 0; i--) {
      const s = this.slots[i];
      if (s?.id !== id) continue;
      const k = Math.min(s.n, n);
      s.n -= k; n -= k;
      if (!s.n) this.slots[i] = null;
    }
    return true;
  }

  has(cost) { return Object.entries(cost).every(([id, n]) => this.count(id) >= n); }
  pay(cost) { if (!this.has(cost)) return false; for (const [id, n] of Object.entries(cost)) this.remove(id, n); return true; }

  /** Move or merge a slot, possibly into another inventory. */
  move(from, to, target = this) {
    const a = this.slots[from], b = target.slots[to];
    if (!a || (target === this && from === to)) return;
    const max = ITEMS[a.id].stack || 1;
    if (b?.id === a.id && b.n < max) {
      const k = Math.min(max - b.n, a.n);
      b.n += k; a.n -= k;
      if (!a.n) this.slots[from] = null;
    } else { target.slots[to] = a; this.slots[from] = b; }
  }

  /** Craft one batch. Refuses when the result would not fit, leaving the inventory untouched. */
  craft(id) {
    const item = ITEMS[id];
    if (!item.recipe || !this.has(item.recipe)) return false;
    const before = this.slots.map((s) => s && { ...s });
    this.pay(item.recipe);
    if (this.add(id, item.yields || 1) > 0) { this.slots = before; return false; }
    return true;
  }
}
