// DOM overlay: vitals, hotbar, crafting panel, build menu, map.
import { ITEMS, STATIONS } from '../content/items.js';
import { PIECES } from '../content/pieces.js';
import { CREATURES } from '../content/creatures.js';
import { GOALS } from '../content/goals.js';
import { HOTBAR, Inventory } from '../game/inventory.js';
import { mat } from '../engine/math.js';

export const lang = { i: (typeof navigator === 'undefined' || navigator.language.startsWith('ko')) ? 0 : 1 };
/** Pick the active language from a [ko, en] pair. */
export const L = (pair) => pair[lang.i];
const $ = (id) => document.getElementById(id);
const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
const setText = (node, text) => { if (node.textContent !== text) node.textContent = text; };

export class Hud {
  constructor() { this.panel = $('panel'); this.buildMenu = $('build'); this.map = $('map'); this.numbers = []; this.dirty = ''; }
  bind(game) {
    this.g = game;
    const bar = $('hotbar'); bar.replaceChildren();
    this.hotSlots = Array.from({ length: HOTBAR }, (_, i) => { const s = el('div', 'slot'); s.append(el('i', 'key', i + 1), el('span', 'icon'), el('b', 'n')); bar.append(s); return s; });
    this.#buildMenu();
  }

  get panelOpen() { return !this.panel.hidden || !this.buildMenu.hidden || !this.map.hidden; }
  closeAll() { this.panel.hidden = this.buildMenu.hidden = this.map.hidden = true; this.chest = null; $('tip').hidden = true; }
  #open(node) { this.closeAll(); node.hidden = false; this.g.input.unlock(); }
  openPanel(chest) { this.#open(this.panel); this.chest = chest ? { piece: chest, inv: new Inventory(16, chest.items) } : null; this.renderPanel(); }
  toggleBuildMenu() { this.#open(this.buildMenu); this.#buildMenu(); }
  openMap() { this.#open(this.map); this.#drawMap(); }

  toast(pair) { const t = $('toast'); setText(t, L(pair)); t.classList.remove('on'); void t.offsetWidth; t.classList.add('on'); }
  banner(title, sub) { const b = $('banner'); b.replaceChildren(el('h2', '', L(title)), el('p', '', L(sub))); b.classList.remove('on'); void b.offsetWidth; b.classList.add('on'); }
  gained(id, n) { const e = el('div', '', `${ITEMS[id].icon} ${L(ITEMS[id].name)} +${n}`); $('gains').append(e); setTimeout(() => e.remove(), 2600); }
  fade(mid) { const f = $('fade'); f.classList.add('on'); setTimeout(() => { mid(); f.classList.remove('on'); }, 900); }
  pulseStamina() { const s = $('stamina'); s.classList.remove('no'); void s.offsetWidth; s.classList.add('no'); }
  buildHint(pair) { this.hint = pair; }

  update() {
    const g = this.g, p = g.player, pct = (a, b) => `${Math.max(0, (a / b) * 100)}%`;
    $('hpFill').style.width = pct(p.hp, p.maxHp); $('hp').style.width = `${120 + p.maxHp * 1.3}px`; setText($('hpNum'), `${Math.ceil(p.hp)} / ${p.maxHp}`);
    $('stFill').style.width = pct(p.stamina, p.maxStamina); $('stamina').style.width = `${120 + p.maxStamina * 1.0}px`; $('stamina').classList.toggle('full', p.stamina >= p.maxStamina - 0.5);
    this.hotSlots.forEach((s, i) => this.#fill(s, g.inv.slots[i], i === g.selected));
    const food = $('food'); while (food.children.length < 3) food.append(el('div', 'meal'));
    [...food.children].forEach((e, i) => { const f = p.food[i]; setText(e, f ? ITEMS[f.id].icon : ''); e.style.setProperty('--left', f ? f.left / ITEMS[f.id].food.time : 0); });
    setText($('status'), [g.cozy ? L(['🏠 포근함', '🏠 Cozy']) : g.rested > 0 ? L(['✨ 휴식함', '✨ Rested']) : '', p.sneaking ? L(['🤫 웅크림', '🤫 Sneaking']) : '', p.food.length ? '' : L(['🍽️ 배고픔', '🍽️ Hungry'])].filter(Boolean).join('   '));
    const goal = $('goal'); setText(goal.lastElementChild, L(GOALS[Math.min(g.goal, GOALS.length - 1)].text));
    const prompt = $('prompt'); prompt.hidden = !g.interact; if (g.interact) setText(prompt.lastElementChild, L(g.interact.label));
    const hours = Math.floor(g.day * 24), mins = Math.floor((g.day * 24 * 60) % 60 / 10) * 10; setText($('clock'), `${g.night > 0.5 ? '🌙' : '☀️'} ${String(hours).padStart(2, '0')}:${String(mins).padStart(2, '0')}`);
    this.#compass();

    const b = $('buildbar'); b.hidden = !g.build.active;
    if (g.build.active) { const d = PIECES[g.build.type]; setText($('buildName'), L(d.name)); setText($('buildCost'), Object.entries(d.cost).map(([id, n]) => `${ITEMS[id].icon} ${g.inv.count(id)}/${n}`).join('  ')); setText($('buildHint'), this.hint ? L(this.hint) : ''); }
    const boss = g.creatures.list.find((c) => c.def.temper === 'boss'); $('boss').hidden = !boss;
    if (boss) { setText($('bossName'), L(boss.def.name)); $('bossFill').style.width = pct(boss.hp, boss.def.hp); }
    this.#world(); $('cross').hidden = this.panelOpen || !!p.dead;
    if (!this.panel.hidden) { const key = JSON.stringify([g.inv.slots, g.offhand, this.chest?.inv.slots, Object.keys(STATIONS).map((s) => g.nearStation(s))]); if (key !== this.dirty) this.renderPanel(); }
  }

  #fill(node, s, selected) {
    const [, icon, n] = node.children; setText(icon, s ? ITEMS[s.id].icon : ''); setText(n, s && s.n > 1 ? String(s.n) : '');
    node.classList.toggle('sel', !!selected); node.classList.toggle('on', !!s && this.g.offhand === s.id);
  }
  #compass() {
    const g = this.g, p = g.player, c = $('compass'), marks = [['N', 0], ['E', -Math.PI / 2], ['S', Math.PI], ['W', Math.PI / 2]], to = (q) => Math.atan2(q[0] - p.pos[0], q[2] - p.pos[2]);
    marks.push(['🔔', to(g.world.terrain.ring)]); g.graves.forEach((v) => marks.push(['🏮', to(v.pos)])); if (p.spawnPoint) marks.push(['🛏️', to(p.spawnPoint)]);
    while (c.children.length < marks.length) c.append(el('span')); while (c.children.length > marks.length) c.lastChild.remove();
    marks.forEach(([t, a], i) => { const d = ((p.camYaw - a + Math.PI) % (2 * Math.PI) + 2 * Math.PI) % (2 * Math.PI) - Math.PI, e = c.children[i]; setText(e, t); e.style.opacity = Math.max(0, 1 - Math.abs(d) / 1.1); e.style.left = `${50 + (d / 1.1) * 50}%`; });
  }
  /** Labels anchored to world positions: damage numbers and creature health. */
  #world() {
    const g = this.g, vp = g.renderer.viewProj, layer = $('world'), items = [];
    if (!vp) return;
    const place = (pos) => { const w = vp[3] * pos[0] + vp[7] * pos[1] + vp[11] * pos[2] + vp[15], q = mat.point(vp, pos); return w > 0.1 ? [(q[0] / w * 0.5 + 0.5) * innerWidth, (0.5 - q[1] / w * 0.5) * innerHeight] : null; };
    for (const n of g.fx.numbers) items.push([place(n.pos), n.mine ? 'dmg mine' : 'dmg', String(n.value), n.life]);
    for (const c of g.creatures.list) if (!c.dying && c.def.temper !== 'boss' && c.hp < c.def.hp) items.push([place([c.pos[0], c.pos[1] + c.def.height + 0.5, c.pos[2]]), 'mob', L(CREATURES[c.kind].name), 1, c.hp / c.def.hp]);
    while (layer.children.length < items.length) layer.append(el('div'));
    [...layer.children].forEach((e, i) => { const it = items[i]; if (!it?.[0]) { e.hidden = true; return; } e.hidden = false; e.className = it[1]; setText(e, it[2]); e.style.transform = `translate(${it[0][0]}px,${it[0][1]}px) translate(-50%,-50%)`; e.style.opacity = Math.min(1, it[3] * 2); e.style.setProperty('--hp', it[4] ?? 0); });
  }

  renderPanel() {
    const g = this.g; this.dirty = JSON.stringify([g.inv.slots, g.offhand, this.chest?.inv.slots, Object.keys(STATIONS).map((s) => g.nearStation(s))]);
    const grid = (node, inv, other) => {
      node.replaceChildren(...inv.slots.map((s, i) => {
        const e = el('div', 'slot' + (node.id === 'bag' && i < HOTBAR ? ' hot' : '')); e.append(el('i', 'key', node.id === 'bag' && i < HOTBAR ? i + 1 : ''), el('span', 'icon'), el('b', 'n')); this.#fill(e, s); e.draggable = !!s;
        e.ondragstart = (ev) => { this.drag = { inv, i }; ev.dataTransfer.setData('text/plain', ''); }; e.ondragover = (ev) => ev.preventDefault();
        e.ondrop = (ev) => { ev.preventDefault(); if (this.drag) { this.drag.inv.move(this.drag.i, i, inv); this.drag = null; this.#syncChest(); this.renderPanel(); } };
        e.onclick = () => { if (!s) return; if (other) { inv.slots[i] = null; const left = other.add(s.id, s.n); if (left) inv.slots[i] = { id: s.id, n: left }; this.#syncChest(); } else if (ITEMS[s.id].food || ITEMS[s.id].equip === 'off' || s.id === 'chime') g.useSlot(i); else inv.move(i, i < HOTBAR ? g.selected : g.selected); this.renderPanel(); };
        e.oncontextmenu = () => { if (!s || other) return; inv.slots[i] = null; g.drop(s.id, s.n, [g.player.pos[0] + Math.sin(g.player.yaw) * 3.4, g.player.pos[1] + 1, g.player.pos[2] + Math.cos(g.player.yaw) * 3.4]); this.renderPanel(); };
        if (s) this.#tip(e, ITEMS[s.id]); return e;
      }));
    };
    grid($('bag'), g.inv, this.chest?.inv); $('chestBox').hidden = !this.chest; if (this.chest) grid($('chest'), this.chest.inv, g.inv);
    const rows = Object.entries(ITEMS).filter(([, d]) => d.recipe).map(([id, d]) => { const near = !d.station || g.nearStation(d.station), ok = near && g.inv.has(d.recipe); return { id, d, near, ok }; }).sort((a, b) => b.ok - a.ok || b.near - a.near);
    $('recipes').replaceChildren(...rows.map(({ id, d, near, ok }) => {
      const e = el('button', 'recipe' + (ok ? '' : ' off')); e.append(el('span', 'icon', d.icon)); const m = el('div'); m.append(el('strong', '', L(d.name) + (d.yields ? ` ×${d.yields}` : '')));
      const cost = el('small'); Object.entries(d.recipe).forEach(([k, n]) => cost.append(el('em', g.inv.count(k) >= n ? '' : 'lack', `${ITEMS[k].icon}${g.inv.count(k)}/${n}`))); if (d.station) cost.append(el('em', near ? 'near' : 'lack', L(STATIONS[d.station]))); m.append(cost); e.append(m);
      e.onclick = () => { if (g.craft(id)) this.renderPanel(); }; this.#tip(e, d); return e;
    }));
  }
  #syncChest() { if (this.chest) this.chest.piece.items = this.chest.inv.slots; }
  #tip(node, d) {
    const lines = [], w = d.weapon, f = d.food;
    if (w) lines.push(L([`공격력 ${w.damage}`, `Damage ${w.damage}`]) + (w.reach ? L([` · 사거리 ${w.reach}m`, ` · Reach ${w.reach}m`]) : ''));
    if (f) lines.push(L([`체력 +${f.hp} · 기력 +${f.stamina} · ${f.time / 60}분`, `Health +${f.hp} · Stamina +${f.stamina} · ${f.time / 60} min`])); if (d.block) lines.push(L([`방어 ${d.block}`, `Block ${d.block}`])); if (d.desc) lines.push(L(d.desc));
    node.onmousemove = (e) => { const t = $('tip'); t.hidden = false; t.replaceChildren(el('strong', '', L(d.name)), ...lines.map((x) => el('div', '', x))); t.style.left = `${Math.min(e.clientX + 16, innerWidth - 230)}px`; t.style.top = `${Math.min(e.clientY + 16, innerHeight - 90)}px`; }; node.onmouseleave = () => { $('tip').hidden = true; };
  }

  #buildMenu() {
    const g = this.g;
    $('pieces').replaceChildren(...Object.entries(PIECES).map(([id, d]) => {
      const e = el('button', 'piece' + (g.build.type === id ? ' sel' : '') + (g.inv.has(d.cost) ? '' : ' off')); e.append(el('strong', '', L(d.name)), el('small', '', Object.entries(d.cost).map(([k, n]) => `${ITEMS[k].icon}${n}`).join(' ')));
      e.onclick = () => { g.selectPiece(id); this.closeAll(); g.input.lock(); }; return e;
    }));
  }
  #drawMap() {
    const g = this.g, c = $('mapCanvas'), ctx = c.getContext('2d'), size = c.width, range = 480, img = ctx.createImageData(size, size), t = g.world.terrain, p = g.player.pos;
    for (let j = 0; j < size; j++) for (let i = 0; i < size; i++) {
      const x = -(i / size - 0.5) * 2 * range, z = -(j / size - 0.5) * 2 * range, k = (j * size + i) * 4; // north (+Z) up, east (-X) right
      let col = [0.012, 0.012, 0.025];
      if (g.explored.has(`${Math.round(x / 48)},${Math.round(z / 48)}`)) { const h = t.height(x, z), s = h < 0 ? 0 : t.height(x + 4, z + 4) - h; col = h < 0 ? [0.05 + 0.1 / (1 - h * 0.3), 0.16 + 0.2 / (1 - h * 0.3), 0.24 + 0.16 / (1 - h * 0.3)] : t.color(x, z, h, 0).map((v) => v * (1 + s * 0.12)); }
      for (let q = 0; q < 3; q++) img.data[k + q] = 255 * Math.min(1, Math.max(0, col[q])) ** (1 / 2.2); img.data[k + 3] = 255;
    }
    ctx.putImageData(img, 0, 0); ctx.textAlign = 'center'; ctx.textBaseline = 'middle'; ctx.font = '20px sans-serif';
    const at = (q) => [(0.5 - q[0] / (2 * range)) * size, (0.5 - q[2] / (2 * range)) * size], mark = (icon, q) => ctx.fillText(icon, ...at(q));
    mark('🔔', t.ring); g.graves.forEach((v) => mark('🏮', v.pos)); if (g.player.spawnPoint) mark('🛏️', g.player.spawnPoint);
    const [x, y] = at(p); ctx.save(); ctx.translate(x, y); ctx.rotate(-g.player.yaw); ctx.fillStyle = '#ffcf86'; ctx.strokeStyle = '#2a1a20'; ctx.lineWidth = 2; ctx.beginPath(); ctx.moveTo(0, -11); ctx.lineTo(7, 8); ctx.lineTo(0, 4); ctx.lineTo(-7, 8); ctx.closePath(); ctx.fill(); ctx.stroke(); ctx.restore();
  }
}
