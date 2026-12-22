// Ties the systems together: time of day, interaction, combat resolution, build mode, saving.
import { add, angleDiff, clamp, dist, distXZ, forward, lerp, mat, mix3, norm, scale, smooth, sub } from '../engine/math.js';
import { ITEMS } from '../content/items.js';
import { PIECES } from '../content/pieces.js';
import { PROPS } from '../content/props.js';
import { GOALS } from '../content/goals.js';
import { World } from '../world/world.js';
import { Building, pieceMatrix } from './building.js';
import { Creatures } from './creatures.js';
import { Fx } from './fx.js';
import { HOTBAR, Inventory } from './inventory.js';
import { Player } from './player.js';

const SAVE_KEY = 'openheim-save-1', DAY = 1080;
const PIECE_IDS = Object.keys(PIECES);

export class Game {
  constructor(renderer, input, audio, hud, saved) {
    Object.assign(this, { renderer, input, audio, hud });
    this.seed = saved?.seed ?? 20261; this.time = saved?.time ?? 0; this.day = saved?.day ?? 0.31; // fraction of a day, 0.5 = noon
    this.world = new World(this.seed, renderer); this.world.time = this.time;
    for (const [id, t] of saved?.gone || []) this.world.gone.set(id, t ?? Infinity);
    this.building = new Building((x, z) => this.world.groundAt(x, z), saved?.building);
    this.inv = new Inventory(32, saved?.inv); this.selected = 0; this.offhand = saved?.offhand ?? null;
    this.made = saved?.made || {}; this.stats = { trees: 0, kills: 0, bosses: 0, rung: 0, ...saved?.stats }; this.goal = saved?.goal || 0;
    this.drops = saved?.drops || []; this.graves = saved?.graves || []; this.arrows = []; this.explored = new Set(saved?.explored);
    this.creatures = new Creatures(this); this.player = new Player(this, saved?.player); this.fx = new Fx(this);
    this.build = { active: false, type: 'floor', yaw: 0 };
    this.itemMeshes = Object.fromEntries(Object.entries(ITEMS).map(([k, d]) => [k, renderer.mesh(d.build().build())]));
    this.pieceMeshes = Object.fromEntries(PIECE_IDS.map((k) => [k, renderer.mesh(PIECES[k].build().build())]));
    this.leafMesh = renderer.mesh(PIECES.door.leaf.build().build());
    this.shakeAmt = 0; this.hitStop = 0; this.rested = 0; this.saveTimer = 0; this.cam = { eye: [0, 10, -10], target: [0, 0, 0], fov: 1.05 };
  }

  static load() { try { return JSON.parse(localStorage.getItem(SAVE_KEY)); } catch { return null; } }
  static clear() { localStorage.removeItem(SAVE_KEY); }
  save() {
    const p = this.player;
    localStorage.setItem(SAVE_KEY, JSON.stringify({
      seed: this.seed, time: this.world.time, day: this.day, inv: this.inv.slots, offhand: this.offhand, made: this.made, stats: this.stats, goal: this.goal, drops: this.drops.slice(-150), graves: this.graves, explored: [...this.explored],
      gone: [...this.world.gone].filter(([, t]) => t > this.world.time).map(([id, t]) => [id, t === Infinity ? null : t]), building: this.building.save(),
      player: p.dead ? { spawnPoint: p.spawnPoint } : { pos: p.pos, yaw: p.yaw, hp: p.hp, food: p.food, spawnPoint: p.spawnPoint },
    }));
  }

  get held() { return this.inv.slots[this.selected]?.id; }
  propRadius(p) { return (PROPS[p.type].radius || 0) * p.scale; }
  shake(n) { this.shakeAmt = Math.max(this.shakeAmt, n); }
  drop(id, n, pos) { if (n > 0) this.drops.push({ id, n, pos: [...pos], vy: 4, vx: (Math.random() - 0.5) * 3, vz: (Math.random() - 0.5) * 3, age: 0 }); }
  #dropTable(table, pos) { for (const [id, [a, b]] of Object.entries(table)) this.drop(id, a + Math.floor(Math.random() * (b - a + 1)), pos); }
  give(id, n) { const left = this.inv.add(id, n); if (n - left > 0) { this.hud.gained(id, n - left); this.audio.play('pick'); } if (left) this.drop(id, left, add(this.player.pos, [0, 1, 0])); }

  nearStation(kind) { return this.building.list.some((p) => PIECES[p.type].station === kind && dist(p.pos, this.player.pos) < (kind === 'bench' ? 14 : 5)); }
  craft(id) {
    const { station } = ITEMS[id];
    if (station && !this.nearStation(station)) return false;
    if (!this.inv.craft(id)) return false;
    this.made[id] = true; this.audio.play('craft'); this.hud.gained(id, ITEMS[id].yields || 1);
    return true;
  }

  useSlot(i) {
    const s = this.inv.slots[i];
    if (!s) return;
    const d = ITEMS[s.id];
    if (d.food) this.player.eat(s.id);
    else if (d.equip === 'off') this.offhand = this.offhand === s.id ? null : s.id;
    else if (s.id === 'chime') this.#ring();
  }
  #ring() {
    const ring = this.world.terrain.ring;
    if (distXZ(this.player.pos, ring) > 6) return this.hud.toast(['울림의 고리 중앙에서만 울린다', 'It only sounds at the centre of the Tolling Ring']);
    if (this.creatures.list.some((c) => c.kind === 'toller')) return undefined;
    this.inv.remove('chime'); this.stats.rung++; this.audio.play('bell'); this.shake(0.6);
    const boss = this.creatures.spawn('toller', [ring[0], 0, ring[2] + 11]); boss.yaw = Math.PI; boss.state = 'chase'; boss.cool = 3;
    this.fx.dust(boss.pos, 5); this.hud.banner(['늙은 종지기', 'The Old Toller'], ['오래 잠든 종이 걸어 나온다', 'The long-silent bell walks again']);
    return true;
  }

  onKill(c) {
    this.stats.kills++; this.#dropTable(c.def.drops, add(c.pos, [0, 1, 0]));
    if (c.def.temper === 'boss') { this.stats.bosses++; this.audio.play('win'); this.hud.banner(['종이 멎었다', 'The bell falls silent'], ['군도에 다시 불이 켜진다', 'Lights return to the isles']); this.save(); }
  }
  onDeath() {
    const items = this.inv.slots.filter(Boolean);
    if (items.length) this.graves.push({ pos: [...this.player.pos], items });
    this.inv = new Inventory(32); this.offhand = null; this.build.active = false; this.save();
    this.hud.banner(['등불이 꺼졌다', 'Your light went out'], ['남긴 등불에서 짐을 되찾을 수 있다', 'Your belongings wait where you fell']);
  }
  #respawn() {
    const p = this.player, s = p.spawnPoint && this.building.list.some((b) => b.type === 'bed' && dist(b.pos, p.spawnPoint) < 0.5) ? add(p.spawnPoint, [0, 0.5, 0]) : [0, this.world.groundAt(0, 0), 0];
    p.dead = 0; p.food = []; p.hp = p.maxHp; p.stamina = p.maxStamina; p.pos = [...s]; p.vel = [0, 0, 0]; p.fallFrom = s[1]; p.invuln = 3;
    this.creatures.list = this.creatures.list.filter((c) => c.def.temper !== 'boss');
  }

  /** Resolve a melee swing: creatures first, otherwise the nearest harvestable prop. */
  strike(weapon, combo) {
    const p = this.player, power = weapon.damage * (combo === 2 ? 1.6 : 1);
    let hit = false;
    for (const c of this.creatures.list) {
      if (c.dying || dist(c.pos, p.pos) > weapon.reach + c.def.radius + (c.def.height > 3 ? 1 : 0)) continue;
      if (Math.abs(angleDiff(p.yaw, Math.atan2(c.pos[0] - p.pos[0], c.pos[2] - p.pos[2]))) > (weapon.thrust ? 0.55 : 1.05)) continue;
      this.creatures.damage(c, power, p.pos, (weapon.knock || 1) * (combo === 2 ? 1.7 : 1)); hit = true;
    }
    if (hit) { this.audio.play('hit'); this.hitStop = combo === 2 ? 0.08 : 0.045; this.shake(0.1); return; }
    const target = this.world.propsNear(p.pos, 3.6).filter((q) => PROPS[q.type].hp && distXZ(q.pos, p.pos) < weapon.reach + this.propRadius(q) && Math.abs(angleDiff(p.yaw, Math.atan2(q.pos[0] - p.pos[0], q.pos[2] - p.pos[2]))) < 0.9).sort((a, b) => distXZ(a.pos, p.pos) - distXZ(b.pos, p.pos))[0];
    if (!target) return;
    const def = PROPS[target.type], tool = ITEMS[this.held]?.tool, at = add(target.pos, [(p.pos[0] - target.pos[0]) * 0.3, 1.1, (p.pos[2] - target.pos[2]) * 0.3]);
    target.shake = 0.3; this.shake(0.06);
    if (tool?.kind !== def.tool || tool.tier < def.tier) {
      this.audio.play('block'); this.fx.burst(at, 3, [0.8, 0.7, 0.5]);
      this.hud.toast(def.tool === 'axe' ? ['도끼가 필요하다', 'You need an axe'] : ['곡괭이가 필요하다', 'You need a pick']);
      return;
    }
    target.hp -= power; this.hitStop = 0.03; this.audio.play(def.tool === 'axe' ? 'chop' : 'mine');
    this.fx.burst(at, 9, def.light ? [0.4, 1.4, 1.4] : def.tool === 'axe' ? [0.75, 0.5, 0.28] : [0.6, 0.58, 0.68]);
    if (def.tree) this.fx.leaves(target.pos, target.type === 'bellwillow' ? [0.1, 0.36, 0.2] : [0.75, 0.25, 0.07]);
    if (target.hp > 0) return;
    if (!def.tree) { this.world.remove(target); this.#dropTable(def.drops, add(target.pos, [0, 1, 0])); this.fx.dust(target.pos, 1.5); return; }
    this.stats.trees++;
    this.world.fell(target, p.yaw + (Math.random() - 0.5) * 0.3, (tree, yaw, len) => this.#treeLands(tree, yaw, len));
  }

  /** A falling tree hurts whatever is under it - and can knock over the next one. */
  #treeLands(tree, yaw, len) {
    const f = forward(yaw), near = (pos, w) => { const d = sub(pos, tree.pos), along = d[0] * f[0] + d[2] * f[2]; return along > 0.8 && along < len && Math.abs(d[0] * f[2] - d[2] * f[0]) < w; };
    this.audio.play('fall'); this.shake(0.35);
    for (let i = 1; i < 5; i++) this.fx.dust(add(tree.pos, scale(f, (len * i) / 5)), 1.2);
    for (const c of this.creatures.list) if (near(c.pos, 1 + c.def.radius)) this.creatures.damage(c, 70, tree.pos, 1);
    if (near(this.player.pos, 0.9)) this.player.hurt(30, tree.pos, null);
    for (const q of this.world.propsNear(tree.pos, len)) if (PROPS[q.type].tree && near(q.pos, 0.8) && (q.hp -= 35) <= 0) this.world.fell(q, yaw, (t, y, l) => this.#treeLands(t, y, l));
    for (const [id, [a, b]] of Object.entries(PROPS[tree.type].drops)) { const n = a + Math.floor(Math.random() * (b - a + 1)); for (let i = 0; i < n; i += 2) this.drop(id, Math.min(2, n - i), add(tree.pos, add(scale(f, 1 + Math.random() * (len - 2)), [0, 0.8, 0]))); }
  }

  shoot(draw, weapon) {
    const p = this.player, from = add(p.pos, [0, 1.45, 0]), dir = norm(sub(this.#aim(60).point, from));
    this.arrows.push({ pos: add(from, scale(dir, 0.6)), vel: scale(dir, 14 + 32 * draw), damage: weapon.damage * (0.4 + draw * 0.8), life: 6 }); this.audio.play('bow');
  }
  #updateArrows(dt) {
    for (const a of this.arrows) {
      a.life -= dt;
      if (a.stuck) continue;
      for (let i = 0; i < 4 && !a.stuck; i++) {
        a.vel[1] -= 9 * (dt / 4); a.pos = add(a.pos, scale(a.vel, dt / 4));
        const c = this.creatures.list.find((q) => !q.dying && distXZ(q.pos, a.pos) < q.def.radius + 0.25 && a.pos[1] > q.pos[1] - 0.2 && a.pos[1] < q.pos[1] + q.def.height + 0.2);
        if (c) { this.creatures.damage(c, a.damage, sub(a.pos, a.vel), 0.7); this.audio.play('hit'); a.life = 0; break; }
        if (a.pos[1] < this.world.groundAt(a.pos[0], a.pos[2]) || this.building.hitPoint(a.pos)) { a.stuck = true; this.audio.play('chop'); if (Math.random() < 0.6) this.drop('arrow', 1, a.pos); }
      }
    }
    this.arrows = this.arrows.filter((a) => a.life > 0);
  }

  /** March the view ray. Returns {point, piece?}. */
  #aim(max) {
    const dir = norm(sub(this.cam.target, this.cam.eye));
    const start = dist(this.cam.eye, add(this.player.pos, [0, 1.5, 0]));
    let point = this.cam.eye;
    for (let t = start * 0.8; t < max; t += t < 14 ? 0.08 : 0.5) {
      point = add(this.cam.eye, scale(dir, t));
      const piece = this.building.hitPoint(point);
      if (piece) return { point, piece };
      if (point[1] < this.world.groundAt(point[0], point[2])) return { point };
    }
    return { point };
  }

  /** What pressing E would do: {label, act}. */
  #interaction() {
    const p = this.player, facing = (pos) => 1 - Math.abs(angleDiff(p.camYaw, Math.atan2(pos[0] - p.pos[0], pos[2] - p.pos[2]))) * 0.3, options = [];
    const offer = (pos, r, label, act) => { const d = dist(pos, p.pos); if (d < r) options.push({ score: facing(pos) - d * 0.35, label, act }); };
    for (const q of this.world.propsNear(p.pos, 2.4)) {
      const def = PROPS[q.type];
      if (def.gather) offer(q.pos, 2.4, def.name, () => { this.world.remove(q, def.regrow); for (const [id, n] of Object.entries(def.gather)) this.give(id, n); });
    }
    for (const g of this.graves) offer(g.pos, 2.6, ['짐 되찾기', 'Recover belongings'], () => { this.graves.splice(this.graves.indexOf(g), 1); for (const s of g.items) this.give(s.id, s.n); });
    for (const b of this.building.near(p.pos, 3)) {
      const def = PIECES[b.type];
      if (def.use === 'door') offer(b.pos, 2.4, b.open ? ['문 닫기', 'Close door'] : ['문 열기', 'Open door'], () => { b.open = !b.open; this.audio.play('build'); });
      if (def.use === 'chest') offer(b.pos, 2.4, ['궤짝 열기', 'Open chest'], () => { b.items ||= Array(16).fill(null); this.hud.openPanel(b); });
      if (def.use === 'bed') offer(b.pos, 2.4, this.night > 0.4 ? ['자기', 'Sleep'] : ['여기서 깨어나기', 'Set spawn here'], () => this.#sleep(b));
      if (def.station) offer(b.pos, 2.6, def.name, () => this.hud.openPanel());
    }
    if (distXZ(p.pos, this.world.terrain.ring) < 4 && this.inv.count('chime')) offer(this.world.terrain.ring, 5, ['풍경 울리기', 'Ring the chime'], () => this.#ring());
    return options.sort((a, b) => b.score - a.score)[0] || null;
  }
  #sleep(bed) {
    this.player.spawnPoint = [...bed.pos];
    if (this.night < 0.4) return this.hud.toast(['이제 이곳에서 깨어난다', 'You will wake here now']);
    if (!this.building.covered(bed.pos)) return this.hud.toast(['지붕이 있어야 잘 수 있다', 'You need a roof to sleep']);
    if (this.creatures.list.some((c) => c.state === 'chase' && dist(c.pos, bed.pos) < 25)) return this.hud.toast(['적이 가까이 있다', 'Enemies are near']);
    this.hud.fade(() => { this.day = 0.27; this.rested = 480; this.player.hp = this.player.maxHp; this.creatures.list = []; this.save(); });
    return undefined;
  }

  selectPiece(type) { this.build.type = type; }
  #updateBuild() {
    const b = this.build, input = this.input;
    b.active = !!ITEMS[this.held]?.builder && !this.player.dead; b.ghost = null;
    if (!b.active) return;
    if (input.hit('KeyQ') || input.hit('Mouse2')) { this.hud.toggleBuildMenu(); return; }
    if (!input.held('ControlLeft') && input.wheel) b.yaw += (input.wheel * Math.PI) / 8;
    const { point, piece } = this.#aim(this.player.camDist + 8);
    if (input.hit('KeyX') || input.hit('Mouse1')) { if (piece) this.#dismantle(piece); return; }
    const def = PIECES[b.type], snapped = input.held('ShiftLeft') ? null : this.building.snap(b.type, point, b.yaw), pos = snapped || [point[0], point[1] + (def.grounded ? 0 : 0.05), point[2]];
    const reachable = dist(pos, this.player.pos) < 9, afford = this.inv.has(def.cost), station = !def.near || this.nearStation(def.near), benchOk = b.type === 'bench' || b.type === 'hearth' || this.nearStation('bench');
    const inside = !snapped && def.grounded && this.building.list.some((q) => PIECES[q.type].grounded && dist(q.pos, pos) < 0.9);
    b.ghost = { pos, ok: reachable && afford && station && benchOk && !inside };
    this.hud.buildHint(!benchOk ? ['작업대가 가까이 있어야 한다', 'Needs a workbench nearby'] : !afford ? ['재료가 부족하다', 'Not enough materials'] : null);
    if (!input.hit('Mouse0') || !b.ghost.ok) return;
    const { piece: placed, fell } = this.building.place(b.type, pos, b.yaw);
    if (fell) { this.hud.toast(['지지대가 없어 무너진다', 'Nothing supports that']); this.audio.play('block'); return; }
    this.inv.pay(def.cost); this.audio.play('build'); this.fx.dust(placed.pos, 0.6); this.player.swing = { t: 0.15, len: 0.42, weapon: {}, combo: 0, done: true };
  }
  #dismantle(piece) {
    const refund = (p) => { for (const [id, n] of Object.entries(PIECES[p.type].cost)) this.drop(id, n, add(p.pos, [0, 0.6, 0])); for (const s of p.items || []) if (s) this.drop(s.id, s.n, add(p.pos, [0, 0.6, 0])); this.fx.dust(p.pos, 1); };
    refund(piece); const lost = this.building.remove(piece); lost.forEach(refund); this.audio.play(lost.length ? 'fall' : 'build');
    if (lost.length) this.shake(0.3);
  }

  update(dt) {
    const p = this.player, input = this.input;
    if (this.hitStop > 0) { this.hitStop -= dt; dt *= 0.08; }
    this.time += dt; this.day = (this.day + dt / DAY) % 1; this.rested -= dt;
    this.world.update(dt, p.pos);
    const ui = this.hud.panelOpen;
    if (!ui && !p.dead) {
      for (let i = 0; i < HOTBAR; i++) if (input.hit('Digit' + (i + 1))) { const s = this.inv.slots[i]; if (s && (ITEMS[s.id].food || ITEMS[s.id].equip === 'off' || s.id === 'chime')) this.useSlot(i); else { this.selected = i; p.draw_ = 0; } }
      this.#updateBuild();
      this.interact = this.#interaction();
      if (this.interact && input.hit('KeyE')) this.interact.act();
    } else { this.interact = null; this.build.active = false; this.build.ghost = null; }
    p.update(dt, ui ? IDLE : input);
    if (p.dead > 4) this.#respawn();
    this.creatures.update(dt); this.#updateArrows(dt); this.fx.update(dt); this.#updateDrops(dt);
    this.fireNear = this.building.list.some((b) => PIECES[b.type].fire && dist(b.pos, p.pos) < 6);
    this.cozy = this.fireNear && this.building.covered(p.pos);
    if (this.cozy) this.rested = Math.max(this.rested, 240);
    while (GOALS[this.goal]?.done(this)) { this.goal++; this.audio.play('craft'); }
    const mx = Math.round(p.pos[0] / 48), mz = Math.round(p.pos[2] / 48);
    if (this.mapCell !== `${mx},${mz}`) { this.mapCell = `${mx},${mz}`; for (let i = -2; i <= 2; i++) for (let k = -2; k <= 2; k++) if (i * i + k * k < 7) this.explored.add(`${mx + i},${mz + k}`); }
    if ((this.saveTimer += dt) > 20 && !p.dead) { this.saveTimer = 0; this.save(); }
    this.shakeAmt *= Math.exp(-dt * 6);
    this.#camera(); this.audio.update(this.night > 0.5);
  }

  /** Slow orbit behind the title screen. */
  idle(dt) {
    this.time += dt; this.titleT = (this.titleT || 0) + dt;
    this.world.update(0, this.player.pos, 6); this.fx.update(dt);
    const a = this.titleT * 0.03 + 0.6, c = this.player.pos, eye = [c[0] + Math.sin(a) * 15, 0, c[2] + Math.cos(a) * 15];
    eye[1] = Math.max(this.world.groundAt(eye[0], eye[2]) + 2.5, c[1] + 4.5);
    this.cam = { eye, target: add(c, [0, 2.6, 0]), fov: 0.95 };
  }

  #updateDrops(dt) {
    const p = this.player;
    for (const d of this.drops) {
      d.age += dt;
      const ground = Math.max(this.world.groundAt(d.pos[0], d.pos[2]), -0.2), dd = dist(add(p.pos, [0, 0.8, 0]), d.pos);
      if (d.age > 0.7 && dd < 2.6 && !p.dead) { const k = Math.min(1, (dt * 9) / dd); d.pos = d.pos.map((v, i) => lerp(v, p.pos[i] + (i === 1 ? 0.8 : 0), k)); if (dd < 0.6) { d.taken = true; const left = this.inv.add(d.id, d.n); if (left < d.n) { this.hud.gained(d.id, d.n - left); this.audio.play('pick'); } if (left) { d.taken = false; d.n = left; d.age = -3; } } continue; }
      if (d.pos[1] > ground + 0.02 || d.vy > 0) { d.vy -= 14 * dt; d.pos[0] += d.vx * dt; d.pos[2] += d.vz * dt; d.pos[1] = Math.max(ground, d.pos[1] + d.vy * dt); }
    }
    this.drops = this.drops.filter((d) => !d.taken && d.age < 900);
  }

  #camera() {
    const p = this.player, cp = Math.cos(p.camPitch), f = forward(p.camYaw), aiming = p.draw_ > 0, dir = [f[0] * cp, -Math.sin(p.camPitch), f[2] * cp];
    this.zoom = lerp(this.zoom ?? 0, aiming ? 1 : 0, 0.12);
    const side = 0.35 + this.zoom * 0.35, look = add(p.pos, [-f[2] * side, 1.65 - (p.crouch ? 0.3 : 0), f[0] * side]);
    this.camLook = this.camLook ? [look[0], lerp(this.camLook[1], look[1], 0.3), look[2]] : look;
    const boss = this.creatures.list.some((c) => c.def.temper === 'boss') ? 2 : 0, want = lerp(p.camDist + boss, 2.4, this.zoom);
    let d = 0.4;
    while (d < want) { const q = add(this.camLook, scale(dir, -(d + 0.2))); if (q[1] < this.world.groundAt(q[0], q[2]) + 0.25 || this.building.hitPoint(q)) break; d += 0.15; }
    this.camD = d < (this.camD ?? d) ? d : lerp(this.camD ?? d, d, 0.12);
    const s = this.shakeAmt, j = () => (Math.random() - 0.5) * s;
    const eye = add(add(this.camLook, scale(dir, -this.camD)), [j(), j(), j()]);
    eye[1] = Math.max(eye[1], 0.25);
    this.cam = { eye, target: add(eye, dir), fov: lerp(1.05, 0.8, this.zoom) + clamp(p.move - 1, 0, 0.5) * 0.12 };
  }

  get night() { return smooth(0.06, -0.16, this.sun[1]); }
  get sun() { const a = (this.day - 0.25) * Math.PI * 2; return norm([Math.cos(a), Math.sin(a), 0.42]); }

  #environment() {
    const sun = this.sun, y = sun[1], night = this.night, dusk = smooth(0.42, 0.04, Math.abs(y)), up = y > -0.05, k = up ? smooth(-0.05, 0.12, y) : smooth(0.05, 0.25, -y);
    const day = (a, b, c) => mix3(mix3(a, b, dusk), c, night);
    return {
      sun, night, time: this.time, focus: this.player.pos, lightDir: up ? norm([sun[0], Math.max(sun[1], 0.12), sun[2]]) : norm([-sun[0], Math.max(-sun[1], 0.12), -sun[2]]),
      sunCol: scale(up ? mix3([2.05, 1.8, 1.42], [2.3, 1.05, 0.5], dusk) : [0.2, 0.27, 0.46], k),
      ambient: day([0.42, 0.5, 0.62], [0.46, 0.36, 0.5], [0.075, 0.1, 0.2]), zenith: day([0.13, 0.33, 0.55], [0.17, 0.18, 0.42], [0.008, 0.016, 0.05]), horizon: day([0.66, 0.78, 0.76], [1.0, 0.5, 0.33], [0.035, 0.062, 0.13]),
      fog: 0.0042 + dusk * 0.0008, hurt: clamp(this.player.flash * 0.6 + (this.player.hp < 15 ? 0.35 : 0), 0, 1),
    };
  }

  draw() {
    const r = this.renderer, t = this.time, p = this.player, env = this.#environment();
    this.world.draw(this.cam.eye);
    for (const b of this.building.list) {
      const def = PIECES[b.type], m = pieceMatrix(b), s = b.support;
      const tint = this.build.active ? (s > 0.8 ? [0.75, 1.05, 1.25, 1] : s > 0.5 ? [0.85, 1.2, 0.75, 1] : s > 0.35 ? [1.4, 1.05, 0.5, 1] : [1.6, 0.6, 0.45, 1]) : undefined;
      r.draw(this.pieceMeshes[b.type], m, tint);
      if (b.type === 'door') { b.swing = lerp(b.swing ?? 0, b.open ? 1.75 : 0, 0.15); r.draw(this.leafMesh, mat.mul(m, mat.trs(def.leaf.at, [0, b.swing, 0])), tint); }
      const flick = 1 + Math.sin(t * 11 + b.id) * 0.06 + Math.sin(t * 17.3 + b.id * 2) * 0.05;
      if (def.fire) { const kiln = b.type === 'kiln', at = add(b.pos, kiln ? [0, 2.2, 0] : [0, 0.35, 0]); this.fx.flame(at, kiln ? 0.5 : 1); r.light(add(b.pos, [0, 1, 0]), 11, [1.5 * flick, 0.66 * flick, 0.22]); }
      if (def.lamp) r.light(mat.point(m, [0.45, 1.8, 0]), 13, [0.95 * flick, 0.56 * flick, 0.22]);
    }
    if (this.build.ghost) { const g = this.build.ghost, pulse = 0.5 + Math.sin(t * 5) * 0.08; r.drawGhost(this.pieceMeshes[this.build.type], mat.trs(g.pos, [0, this.build.yaw, 0], 1.003), g.ok ? [0.7, 1.6, 1.5, pulse] : [2, 0.45, 0.4, pulse]); }
    this.creatures.draw(t);
    if (!(p.dead > 2.1)) {
      const parts = p.draw(t), held = this.held, bow = ITEMS[held]?.weapon?.ranged;
      if (held && ITEMS[held].equip && !p.swimming && !p.gliding) r.draw(this.itemMeshes[held], mat.mul(bow ? parts.foreL : parts.foreR, mat.trs([0, -0.28, 0.02], bow ? [1.57 + 0.0, 0, 0] : p.swing?.weapon.thrust ? p.itemRot : [1.35, 0, 0])));
      if (this.offhand) r.draw(this.itemMeshes[this.offhand], mat.mul(p.blocking ? parts.foreL : parts.hips, p.blocking ? mat.trs([0.05, -0.25, 0.08], [1.4, 0, 0]) : mat.trs([0, 0.3, -0.33], [0, Math.PI, 0])));
      if (p.gliding) r.draw(this.itemMeshes.glider, mat.mul(parts.hips, mat.trs([0, 1.25, 0], [-0.5, 0, 0], [3.6, 3, 2.4])));
      const lamp = 0.1 + env.night * 0.55; r.light(add(p.pos, [Math.sin(p.yaw) * 0.5, 1.9, Math.cos(p.yaw) * 0.5]), 11, [1.25 * lamp, 0.82 * lamp, 0.42 * lamp]);
    }
    for (const d of this.drops) if (distXZ(d.pos, p.pos) < 60) r.draw(this.itemMeshes[d.id], mat.trs([d.pos[0], d.pos[1] + 0.14 + Math.sin(t * 2.5 + d.pos[0]) * 0.05, d.pos[2]], [0, t + d.pos[2], 0], 0.85));
    for (const a of this.arrows) r.draw(this.itemMeshes.arrow, mat.trs(a.pos, [Math.PI / 2 - Math.asin(clamp(a.vel[1] / Math.hypot(...a.vel), -1, 1)), Math.atan2(a.vel[0], a.vel[2]), 0]));
    for (const g of this.graves) { for (let i = 0; i < 2; i++) r.particle(add(g.pos, [0, 0.8 + Math.sin(t * 2 + i) * 0.15, 0]), 0.5 - i * 0.25, 1.2, 0.7, 0.25, 0); r.light(add(g.pos, [0, 1, 0]), 7, [1.6, 0.9, 0.35]); }
    this.fx.draw(r); r.render(this.cam, env);
  }
}

const IDLE = { locked: false, dx: 0, dy: 0, wheel: 0, held: () => false, hit: () => false };
