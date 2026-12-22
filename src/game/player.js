// The Lamplighter: movement, stamina, food, combat stance and character model.
import { Rig } from '../engine/rig.js';
import { Shape } from '../engine/mesh.js';
import { angleDiff, clamp, distXZ, forward, lerp, mat, turn } from '../engine/math.js';
import { ITEMS } from '../content/items.js';

const BASE_HP = 45, BASE_STAMINA = 70, GRAVITY = 21;

export class Player {
  constructor(game, saved = {}) {
    this.g = game; this.radius = 0.35; this.height = 1.75;
    this.pos = saved.pos || [0, game.world.groundAt(0, 0) + 0.2, 0];
    this.yaw = this.camYaw = saved.yaw ?? 0; this.camPitch = 0.22; this.camDist = 5.2;
    this.food = saved.food || []; this.hp = saved.hp ?? BASE_HP; this.stamina = this.maxStamina; this.regen = 0;
    this.vel = [0, 0, 0]; this.grounded = true; this.gait = 0; this.move = 0; this.swing = null; this.combo = 0;
    this.dodge = 0; this.block = 0; this.flash = 0; this.invuln = 0; this.draw_ = 0; this.fallFrom = this.pos[1]; this.eatT = 0;
    this.spawnPoint = saved.spawnPoint || null;
    this.rig = new Rig(model((s) => game.renderer.mesh(s.build())));
  }

  #foodBonus(key) { return this.food.reduce((n, f) => n + ITEMS[f.id].food[key] * clamp(0.35 + f.left / ITEMS[f.id].food.time, 0, 1), 0); }
  get maxHp() { return Math.round(BASE_HP + this.#foodBonus('hp')); }
  get maxStamina() { return Math.round(BASE_STAMINA + this.#foodBonus('stamina')); }
  get sneaking() { return this.crouch && this.grounded; }

  eat(id) {
    const same = this.food.find((f) => f.id === id), time = ITEMS[id].food.time;
    if (same && same.left > time * 0.6) return this.g.hud.toast(['아직 배부르다', 'Still full of that']);
    if (!same && this.food.length >= 3) return this.g.hud.toast(['배가 가득 찼다', 'Too full to eat more']);
    if (!this.g.inv.remove(id)) return undefined;
    if (same) same.left = time; else this.food.push({ id, left: time });
    this.hp = Math.min(this.maxHp, this.hp + ITEMS[id].food.hp * 0.4); this.eatT = 0.5; this.g.audio.play('eat');
    return true;
  }

  spend(n) {
    if (this.stamina < Math.min(n, 4)) { this.g.hud.pulseStamina(); return false; }
    this.stamina = Math.max(0, this.stamina - n); this.staminaWait = 0.9;
    return true;
  }

  /** @param source the attacking creature, if any - it can be blocked and parried */
  hurt(damage, from, source) {
    if (this.dead || this.invuln > 0) return;
    const facing = Math.abs(angleDiff(this.yaw, Math.atan2(from[0] - this.pos[0], from[2] - this.pos[2]))) < 1.2, shield = this.g.offhand;
    if (source && this.blocking && facing) {
      if (this.block < 0.24) { this.g.creatures.stagger(source, 2); this.g.audio.play('parry'); this.g.fx.burst([(this.pos[0] + from[0]) / 2, this.pos[1] + 1.2, (this.pos[2] + from[2]) / 2], 18, [2, 1.6, 0.8]); this.g.hud.toast(['받아치기!', 'Parry!']); this.g.hitStop = 0.09; return; }
      damage = Math.max(0, damage - (shield ? ITEMS[shield].block : 7)); this.spend(12); this.g.audio.play('block');
      if (damage < 1) return;
    }
    damage = Math.round(damage); this.hp -= damage; this.flash = 1; this.invuln = 0.35; this.g.shake(0.25); this.g.audio.play('hurt'); this.g.fx.number(this.pos, 1.9, damage, true);
    const d = distXZ(from, this.pos) || 1;
    this.vel[0] += ((this.pos[0] - from[0]) / d) * 5; this.vel[2] += ((this.pos[2] - from[2]) / d) * 5;
    if (this.hp <= 0) { this.hp = 0; this.dead = 0.001; this.g.onDeath(); }
  }

  update(dt, input) {
    const g = this.g;
    this.flash = Math.max(0, this.flash - dt * 3); this.invuln -= dt; this.eatT -= dt;
    for (const f of this.food) f.left -= dt;
    this.food = this.food.filter((f) => f.left > 0);
    if (this.dead) { this.dead += dt; return; }
    this.hp = Math.min(this.maxHp, this.hp + dt * (0.25 + this.food.reduce((n, f) => n + ITEMS[f.id].food.heal, 0) * 0.18) * (g.cozy ? 2.5 : 1));

    if (input.locked) {
      this.camYaw -= input.dx * 0.0024; this.camPitch = clamp(this.camPitch + input.dy * 0.002, -0.95, 1.35);
      if (!g.build.active || input.held('ControlLeft')) this.camDist = clamp(this.camDist + input.wheel * 0.5, 2.2, 9);
    }
    const weapon = ITEMS[g.held]?.weapon, bow = weapon?.ranged;
    const swim = this.pos[1] < -1.05 && g.world.groundAt(this.pos[0], this.pos[2]) < -1.05;
    this.swimming = swim;
    if (input.hit('KeyC')) this.crouch = !this.crouch;
    const f = forward(this.camYaw), x = (input.held('KeyD') ? 1 : 0) - (input.held('KeyA') ? 1 : 0), z = (input.held('KeyW') ? 1 : 0) - (input.held('KeyS') ? 1 : 0);
    let dx = f[0] * z - f[2] * x, dz = f[2] * z + f[0] * x;
    const len = Math.hypot(dx, dz), moving = len > 0;
    if (moving) { dx /= len; dz /= len; }

    // Block (hold RMB) and bow draw (hold LMB)
    const wantsBlock = input.held('Mouse2') && !g.build.active && !this.swing && !bow && this.dodge <= 0;
    this.block = wantsBlock ? (this.blocking ? this.block + dt : 0) : 0; this.blocking = wantsBlock;
    if (bow && input.held('Mouse0') && this.dodge <= 0 && g.inv.count(bow) > 0) {
      if (this.draw_ === 0) this.drawOk = this.spend(weapon.stamina);
      if (this.drawOk) this.draw_ = Math.min(1, this.draw_ + dt * 1.25);
    } else if (this.draw_ > 0) { if (this.draw_ > 0.2 && bow && g.inv.remove(bow)) g.shoot(this.draw_, weapon); this.draw_ = 0; }

    // Dodge
    if (input.hit('AltLeft') || input.hit('KeyF')) if (this.grounded && this.dodge <= 0 && !swim && this.spend(16)) {
      this.dodge = 0.5; this.invuln = 0.36; this.swing = null; this.crouch = false;
      this.dodgeDir = moving ? [dx, dz] : [-f[0], -f[2]]; this.yaw = Math.atan2(this.dodgeDir[0], this.dodgeDir[1]);
    }
    const sprint = input.held('ShiftLeft') && moving && !this.blocking && !this.draw_ && this.stamina > 1 && !swim;
    if (sprint) { this.stamina -= dt * 7; this.staminaWait = 0.6; this.crouch = false; }
    if (swim && moving) { this.stamina = Math.max(0, this.stamina - dt * 4); this.staminaWait = 0.5; if (this.stamina <= 0) { this.drown = (this.drown || 0) + dt; if (this.drown > 1) { this.drown = 0; this.hurt(5, this.pos, null); } } }
    let speed = swim ? 2.3 : sprint ? 6.8 : this.crouch ? 1.9 : 4.3;
    if (this.blocking || this.draw_) speed *= 0.5;
    if (this.swing) speed *= 0.35;
    let tx = dx * speed * (moving ? 1 : 0), tz = dz * speed * (moving ? 1 : 0);
    if (this.dodge > 0) { this.dodge -= dt; tx = this.dodgeDir[0] * 8.5; tz = this.dodgeDir[1] * 8.5; }
    const grip = this.grounded || swim ? 12 : this.gliding ? 2.5 : 3;
    this.vel[0] = lerp(this.vel[0], tx, 1 - Math.exp(-dt * grip)); this.vel[2] = lerp(this.vel[2], tz, 1 - Math.exp(-dt * grip));

    // Jump, glide, gravity
    if (input.hit('Space') && this.grounded && this.dodge <= 0 && this.spend(8)) { this.vel[1] = 7.6; this.grounded = false; this.crouch = false; }
    this.gliding = !this.grounded && this.vel[1] < 0 && input.held('Space') && g.inv.count('glider') > 0 && !swim;
    if (this.gliding) { const gf = forward(this.yaw); this.vel[1] = Math.max(this.vel[1] - GRAVITY * dt, -1.7); this.vel[0] = lerp(this.vel[0], gf[0] * 9, dt * 2); this.vel[2] = lerp(this.vel[2], gf[2] * 9, dt * 2); this.fallFrom = this.pos[1]; }
    else if (swim) { this.vel[1] = lerp(this.vel[1], (-1.15 - this.pos[1]) * 4, dt * 6); this.fallFrom = this.pos[1]; } else this.vel[1] -= GRAVITY * dt;

    // Steep ground cannot be climbed.
    const ox = this.pos[0], oz = this.pos[2], nx = ox + this.vel[0] * dt, nz = oz + this.vel[2] * dt;
    const rise = g.world.groundAt(nx, nz) - g.world.groundAt(ox, oz), run = Math.hypot(nx - ox, nz - oz);
    const onTerrain = this.pos[1] - g.world.groundAt(ox, oz) < 0.25;
    if (!(onTerrain && run > 1e-4 && rise / run > 1.35)) { this.pos[0] = nx; this.pos[2] = nz; }
    this.pos[1] += this.vel[1] * dt;
    for (const p of g.world.propsNear(this.pos, 3)) {
      const r = g.propRadius(p), d = distXZ(p.pos, this.pos);
      if (r && d < r + this.radius && this.pos[1] < p.pos[1] + 3) { const k = (r + this.radius - d) / (d || 1); this.pos[0] += (this.pos[0] - p.pos[0]) * k; this.pos[2] += (this.pos[2] - p.pos[2]) * k; }
    }
    for (const c of g.creatures.list) { if (c.dying) continue; const r = c.def.radius * 0.8 + this.radius, d = distXZ(c.pos, this.pos); if (d < r && d > 0.01) { const k = (r - d) / d; this.pos[0] += (this.pos[0] - c.pos[0]) * k; this.pos[2] += (this.pos[2] - c.pos[2]) * k; } }
    const { floor, ceiling } = g.building.collide(this.pos, this.radius, this.height);
    if (this.vel[1] > 0 && this.pos[1] + this.height > ceiling) { this.pos[1] = ceiling - this.height; this.vel[1] = 0; }
    const ground = Math.max(g.world.groundAt(this.pos[0], this.pos[2]), floor);
    const stick = this.grounded && this.vel[1] <= 0 && this.pos[1] - ground < 0.45; // keep feet on slopes and stairs
    if (this.pos[1] <= ground || stick) {
      if (!this.grounded) { const drop = this.fallFrom - ground; if (drop > 6) this.hurt((drop - 5) * 6, this.pos, null); if (drop > 0.8) { g.audio.play('step'); g.fx.dust(this.pos, 0.5); } }
      this.pos[1] = ground; this.vel[1] = 0; this.grounded = true; this.fallFrom = ground;
    } else { if (this.grounded) this.fallFrom = this.pos[1]; this.grounded = false; this.fallFrom = Math.max(this.fallFrom, this.pos[1]); }

    // Facing and gait
    if (this.blocking || this.draw_ || this.swing) this.yaw = turn(this.yaw, this.camYaw, dt * 16);
    else if (moving && this.dodge <= 0) this.yaw = turn(this.yaw, Math.atan2(dx, dz), dt * 11);
    const real = Math.hypot(this.vel[0], this.vel[2]);
    this.move = lerp(this.move, clamp(real / 4.3, 0, 1.5), clamp(dt * 10, 0, 1));
    const before = Math.floor(this.gait / Math.PI);
    this.gait += real * dt * 2.1;
    if (this.grounded && real > 1 && Math.floor(this.gait / Math.PI) !== before) { g.audio.play('step'); if (sprint) g.fx.dust(this.pos, 0.25); }

    // Swing
    if (this.swing) {
      const s = this.swing; s.t += dt;
      if (!s.done && s.t > s.len * 0.42) { s.done = true; g.strike(s.weapon, s.combo); }
      if (s.t > s.len) { this.swing = null; this.comboWait = 0.5; }
    } else this.comboWait -= dt;
    if (input.held('Mouse0') && !bow && !g.build.active && !this.swing && this.dodge <= 0 && !swim && !this.blocking) {
      const w = weapon || { damage: 5, speed: 1.3, reach: 1.9, stamina: 5 };
      if (this.spend(w.stamina)) { this.combo = this.comboWait > 0 ? (this.combo + 1) % 3 : 0; this.swing = { t: 0, len: (this.combo === 2 ? 0.72 : 0.52) / w.speed, weapon: w, combo: this.combo }; g.audio.play('swing'); }
    }
    this.staminaWait = (this.staminaWait || 0) - dt;
    if (this.staminaWait < 0) this.stamina = Math.min(this.maxStamina, this.stamina + dt * (g.cozy || g.rested > 0 ? 24 : 15) * (this.blocking ? 0.3 : 1));
    this.stamina = Math.min(this.stamina, this.maxStamina);
  }

  /** Draw the character; returns part matrices so held items can be attached. */
  draw(time) {
    const m = Math.min(this.move, 1), run = clamp(this.move - 1, 0, 0.5) * 2, s = Math.sin(this.gait), c = Math.cos(this.gait), air = !this.grounded && !this.swimming, breathe = Math.sin(time * 2) * 0.012;
    const crouch = this.crouch ? 0.22 : 0;
    const pose = {
      hips: { move: [0, Math.abs(c) * 0.05 * m - crouch + breathe, 0], rot: [0.1 * m + run * 0.18 + crouch * 1.6, s * 0.08 * m, 0] },
      head: { rot: [-run * 0.12 - crouch * 1.4 + clamp(this.camPitch - 0.2, -0.4, 0.5) * 0.5, clamp(angleDiff(this.yaw, this.camYaw), -0.8, 0.8) * 0.6, 0] },
      cloak: { rot: [0.12 + m * 0.35 + run * 0.35 + (air ? 0.5 : 0) + Math.sin(time * 5 + this.gait) * 0.04 * (1 + m), 0, s * 0.06 * m] },
      legL: { rot: [s * 0.75 * m - crouch * 2.6, 0, 0] }, legR: { rot: [-s * 0.75 * m - crouch * 2.6, 0, 0] },
      shinL: { rot: [Math.max(0, -c) * 1.1 * m + crouch * 4, 0, 0] }, shinR: { rot: [Math.max(0, c) * 1.1 * m + crouch * 4, 0, 0] },
      armL: { rot: [-s * 0.65 * m, 0, 0.1] }, armR: { rot: [s * 0.65 * m, 0, -0.1] }, foreL: { rot: [-0.3 - run * 0.7, 0, 0] }, foreR: { rot: [-0.3 - run * 0.7, 0, 0] },
    };
    if (air) { pose.legL.rot = [-0.6, 0, 0]; pose.legR.rot = [0.35, 0, 0]; pose.shinL.rot = [0.9, 0, 0]; pose.armL.rot = [-0.5, 0, 0.8]; pose.armR.rot = [-0.5, 0, -0.8]; }
    if (this.gliding) { pose.armL.rot = [-2.9, 0, 0.45]; pose.armR.rot = [-2.9, 0, -0.45]; pose.hips.rot = [0.5, 0, 0]; pose.foreL.rot = pose.foreR.rot = [0, 0, 0]; }
    if (this.swimming) { pose.hips.rot = [1.1, 0, 0]; pose.armL.rot = [-2.2 + Math.sin(time * 5), 0, 0.5]; pose.armR.rot = [-2.2 - Math.sin(time * 5), 0, -0.5]; pose.head.rot = [-0.9, 0, 0]; pose.legL.rot = [Math.sin(time * 7) * 0.4, 0, 0]; pose.legR.rot = [-Math.sin(time * 7) * 0.4, 0, 0]; }
    if (this.blocking) { pose.armL.rot = [-1.35, -0.5, 0]; pose.foreL.rot = [-0.6, 0, 0]; if (!this.g.offhand) { pose.armR.rot = [-1.4, 0.6, 0]; pose.foreR.rot = [-0.7, 0, 0]; } }
    if (this.draw_) { pose.hips.rot = [0, -0.7, 0]; pose.armL.rot = [-1.5 + this.camPitch * 0.6, 0.7, 0]; pose.foreL.rot = [0, 0, 0]; pose.armR.rot = [-1.4, 0.3 + this.draw_ * 0.2, 0]; pose.foreR.rot = [-1.3 * this.draw_, 0, 0]; }
    if (this.eatT > 0) { pose.armL.rot = [-1.6, -0.4, 0]; pose.foreL.rot = [-1.5, 0, 0]; }
    if (this.swing) {
      const w = this.swing, t = w.t / w.len, up = clamp(t / 0.36, 0, 1), hit = clamp((t - 0.36) / 0.2, 0, 1), e = hit * hit * (3 - 2 * hit), back = clamp((t - 0.72) / 0.28, 0, 1);
      if (w.weapon.thrust) { pose.armR.rot = [lerp(0.7 * up, -1.5, e) * (1 - back), 0, 0]; pose.foreR.rot = [lerp(-1.6 * up, 0, e) * (1 - back) - 0.3 * back, 0, 0]; pose.hips.rot = [0.2 * e, lerp(-0.6 * up, 0.5, e) * (1 - back), 0]; this.itemRot = [lerp(1.6, 3.0, Math.max(up * 0.4, e)), 0, 0]; }
      else if (w.combo === 1) { pose.armR.rot = [-1.45, lerp(0.9 * up, -1.1, e) * (1 - back), 0]; pose.foreR.rot = [-0.15, 0, 0]; pose.hips.rot = [0.12, lerp(0.7 * up, -0.6, e) * (1 - back), 0]; }
      else { pose.armR.rot = [lerp(-2.75 * up, -0.55, e) * (1 - back), 0, -0.15]; pose.foreR.rot = [lerp(-0.7 * up, -0.1, e) - 0.2 * back, 0, 0]; pose.hips.rot = [lerp(-0.16 * up, 0.4, e) * (1 - back), lerp(-0.4 * up, 0.35, e) * (1 - back), 0]; }
    }
    let rot = [0, this.yaw, 0], pos = this.pos, size = 1;
    if (this.dodge > 0) { const a = (1 - this.dodge / 0.5) * Math.PI * 2; rot = [a, this.yaw, 0]; const f = forward(this.yaw), y = 0.7; pos = [pos[0] - f[0] * Math.sin(a) * y, pos[1] + y - Math.cos(a) * y, pos[2] - f[2] * Math.sin(a) * y]; pose.hips.rot = [0.9, 0, 0]; pose.legL.rot = pose.legR.rot = [-1.5, 0, 0]; pose.shinL.rot = pose.shinR.rot = [1.8, 0, 0]; }
    if (this.dead) { const k = Math.min(1, this.dead * 1.6); rot = [-1.5 * k, this.yaw, 0]; pos = [pos[0], pos[1] + 0.15 * k, pos[2]]; size = this.dead > 1.6 ? Math.max(0.01, 1 - (this.dead - 1.6) * 2) : 1; }
    const k = 1 + this.flash * 1.5;
    return this.rig.draw(this.g.renderer, mat.trs(pos, rot, size), pose, [k, 1 + this.flash * 0.2, 1, 1]);
  }
}

/** A traveller with a paper-lantern head, brass collar and a teal oilcloth cloak. */
function model(mesh) {
  const COAT = 0x2f7f86, DARK = 0x2b3550, SKIN = 0x3c4668, BRASS = 0xe3a548, PAPER = 0xf2b566;
  const limb = (r0, r1, len, color) => new Shape().cyl(r1, r0, len, 6, color, { at: [0, -len, 0] });
  const head = new Shape().cyl(0.15, 0.27, 0.17, 8, PAPER, { glow: 0.1 }).cyl(0.27, 0.27, 0.1, 8, PAPER, { at: [0, 0.17, 0], glow: 0.2 }).cyl(0.27, 0.13, 0.17, 8, PAPER, { at: [0, 0.27, 0], glow: 0.1 })
    .cyl(0.17, 0.17, 0.05, 8, BRASS, { at: [0, -0.04, 0] }).cyl(0.18, 0.07, 0.09, 8, BRASS, { at: [0, 0.43, 0] }).cyl(0.05, 0.02, 0.1, 6, BRASS, { at: [0, 0.51, 0] })
    .box(0.055, 0.1, 0.04, 0x2a1a20, { at: [0.09, 0.23, 0.255] }).box(0.055, 0.1, 0.04, 0x2a1a20, { at: [-0.09, 0.23, 0.255] });
  const torso = new Shape().cyl(0.22, 0.27, 0.34, 7, COAT, { at: [0, 0.2, 0], size: [1, 1, 0.75] }).cyl(0.3, 0.21, 0.34, 7, COAT, { at: [0, -0.12, 0], size: [1, 1, 0.8] }).cyl(0.235, 0.235, 0.07, 7, BRASS, { at: [0, 0.17, 0], size: [1, 1, 0.8] }).box(0.12, 0.13, 0.08, 0x8c6044, { at: [0.2, 0.12, 0.14] }).box(0.09, 0.6, 0.03, 0xe8703a, { at: [0.02, 0.3, 0.215], rot: [0.03, 0, 0.6] });
  const cloak = new Shape();
  for (let i = -2; i <= 2; i++) cloak.box(0.15, 0.82 - Math.abs(i) * 0.06, 0.03, i % 2 ? 0x276a72 : COAT, { at: [i * 0.13, -0.4, -0.02 + Math.abs(i) * 0.025], rot: [0, i * -0.18, i * 0.05] });
  cloak.cyl(0.3, 0.2, 0.12, 8, 0xe8703a, { at: [0, -0.02, 0.13], size: [1, 1, 0.8] });
  const arm = () => limb(0.085, 0.07, 0.29, COAT).ball(0.1, COAT, { size: [1.1, 1, 1] }), fore = () => limb(0.068, 0.055, 0.25, SKIN).cyl(0.075, 0.075, 0.07, 6, BRASS, { at: [0, -0.2, 0] }).ball(0.075, DARK, { at: [0, -0.29, 0] });
  const shin = () => limb(0.085, 0.065, 0.36, DARK).box(0.14, 0.1, 0.27, 0x8c6044, { at: [0, -0.37, 0.05] });
  return {
    hips: { at: [0, 0.86, 0], mesh: mesh(torso) }, head: { parent: 'hips', at: [0, 0.64, 0], mesh: mesh(head) }, cloak: { parent: 'hips', at: [0, 0.54, -0.19], mesh: mesh(cloak) },
    armL: { parent: 'hips', at: [0.31, 0.47, 0], mesh: mesh(arm()) }, foreL: { parent: 'armL', at: [0, -0.27, 0], mesh: mesh(fore()) }, armR: { parent: 'hips', at: [-0.31, 0.47, 0], mesh: mesh(arm()) }, foreR: { parent: 'armR', at: [0, -0.27, 0], mesh: mesh(fore()) },
    legL: { at: [0.13, 0.84, 0], mesh: mesh(limb(0.12, 0.09, 0.42, DARK)) }, shinL: { parent: 'legL', at: [0, -0.4, 0], mesh: mesh(shin()) }, legR: { at: [-0.13, 0.84, 0], mesh: mesh(limb(0.12, 0.09, 0.42, DARK)) }, shinR: { parent: 'legR', at: [0, -0.4, 0], mesh: mesh(shin()) },
  };
}
