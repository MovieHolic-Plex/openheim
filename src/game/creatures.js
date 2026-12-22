// Spawning, AI and drawing for everything in content/creatures.js.
import { Rig } from '../engine/rig.js';
import { TAU, angleDiff, clamp, dist, distXZ, forward, mat, turn } from '../engine/math.js';
import { CREATURES } from '../content/creatures.js';

const MAX = 14, FAR = 95;

export class Creatures {
  constructor(game) {
    this.g = game; this.list = []; this.rings = []; this.timer = 0;
    const mesh = (shape) => game.renderer.mesh(shape.build());
    this.rigs = Object.fromEntries(Object.entries(CREATURES).map(([k, d]) => [k, new Rig(d.build(mesh))]));
  }

  spawn(kind, pos) {
    const c = { kind, def: CREATURES[kind], pos: [pos[0], this.g.world.groundAt(pos[0], pos[2]), pos[2]], yaw: Math.random() * TAU, hp: CREATURES[kind].hp, vel: [0, 0], move: 0, gait: 0, wind: 0, strike: 0, flash: 0, stun: 0, dying: 0, seed: Math.random() * 10, state: 'idle', t: Math.random() * 3, cool: 0, cooldowns: {}, vy: 0 };
    this.list.push(c);
    return c;
  }

  #trySpawn() {
    const { world, player, night } = this.g;
    if (this.list.length >= MAX) return;
    const a = Math.random() * TAU, r = 38 + Math.random() * 30, x = player.pos[0] + Math.sin(a) * r, z = player.pos[2] + Math.cos(a) * r;
    const h = world.groundAt(x, z), biome = world.terrain.biome(x, z);
    if (h < 1 || Math.hypot(x, z) < 30 || distXZ([x, 0, z], world.terrain.ring) < 30 || this.g.building.near([x, h, z], 18).length) return;
    const options = Object.entries(CREATURES).filter(([, d]) => d.spawn?.biomes.includes(biome));
    const [kind, def] = options[Math.floor(Math.random() * options.length)] || [];
    if (!kind) return;
    const s = def.spawn, chance = night > 0.5 ? s.night : (biome === 'highland' && s.highlandDay) || s.day;
    if (Math.random() > chance || this.list.filter((c) => c.kind === kind).length >= 5) return;
    for (let i = 0; i < s.group; i++) this.spawn(kind, [x + i * 1.7, h, z + i]);
  }

  /** Returns true if the creature died. */
  damage(c, amount, from, knock = 1) {
    if (c.dying) return false;
    const boss = c.def.temper === 'boss';
    if (c.stun > 0 || (c.def.temper !== 'timid' && c.state === 'idle')) amount *= 1.8; // staggered or unaware
    amount = Math.round(amount * (0.9 + Math.random() * 0.2));
    c.hp -= amount; c.flash = 1;
    const d = distXZ(c.pos, from) || 1, k = (boss ? 0 : 5) * knock;
    c.vel = [((c.pos[0] - from[0]) / d) * k, ((c.pos[2] - from[2]) / d) * k];
    c.state = c.def.temper === 'timid' ? 'flee' : 'chase'; c.t = 6;
    this.g.fx.number(c.pos, c.def.height, amount);
    this.g.fx.burst([c.pos[0], c.pos[1] + c.def.height * 0.6, c.pos[2]], 8, c.def.light ? [0.4, 1.4, 1.4] : [1, 0.75, 0.5]);
    if (c.hp > 0) return false;
    c.dying = 0.001; this.g.onKill(c);
    return true;
  }

  stagger(c, time) { if (c.def.temper === 'boss') time *= 0.6; c.stun = time; c.attack = null; c.wind = c.strike = 0; }

  update(dt) {
    const g = this.g, p = g.player;
    if ((this.timer -= dt) < 0) { this.timer = 1.6; this.#trySpawn(); }
    for (const c of this.list) {
      if (c.dying) { c.dying += dt * (c.def.temper === 'boss' ? 0.35 : 1.3); continue; }
      c.flash = Math.max(0, c.flash - dt * 6); c.cool -= dt; c.t -= dt;
      for (const k in c.cooldowns) c.cooldowns[k] -= dt;
      let speed = 0, face = c.yaw;
      const d = distXZ(c.pos, p.pos), toPlayer = Math.atan2(p.pos[0] - c.pos[0], p.pos[2] - c.pos[2]), alive = !p.dead;
      if (c.stun > 0) c.stun -= dt;
      else if (c.attack) speed = this.#attack(c, dt, d, toPlayer);
      else if (c.def.temper === 'timid') {
        if (alive && d < (p.sneaking ? 3 : 7)) { c.state = 'flee'; c.t = 3; }
        if (c.state === 'flee') { face = toPlayer + Math.PI + Math.sin(c.seed + g.time * 1.5) * 0.7; speed = c.def.speed; if (c.t < 0) c.state = 'idle'; } else ({ speed, face } = this.#wander(c));
      } else if (c.state === 'chase') {
        face = toPlayer;
        if (!alive || d > c.def.sight * 2.2) c.state = 'idle';
        const ready = c.cool < 0 && Math.abs(angleDiff(c.yaw, toPlayer)) < 0.5;
        const choice = ready && c.def.attacks.filter((a, i) => d < a.range + p.radius && !(c.cooldowns[i] > 0) && (a.kind !== 'ring' || d > 5 || Math.random() < 0.02));
        if (choice?.length) this.#begin(c, choice[Math.floor(Math.random() * choice.length)]);
        else if (d > c.def.radius + 1.1) speed = c.def.speed * (c.def.temper === 'boss' && c.hp < c.def.hp / 2 ? 1.45 : 1);
      } else {
        ({ speed, face } = this.#wander(c));
        const sees = c.def.sight * (p.sneaking ? 0.45 : 1) * (Math.abs(angleDiff(c.yaw, toPlayer)) < 1.3 ? 1 : 0.5);
        if (alive && d < sees) c.state = 'chase';
      }
      c.yaw = turn(c.yaw, face, dt * (c.def.temper === 'boss' ? 1.6 : 6));
      const f = forward(c.yaw), nx = c.pos[0] + (f[0] * speed + c.vel[0]) * dt, nz = c.pos[2] + (f[2] * speed + c.vel[1]) * dt;
      c.vel = c.vel.map((v) => v * Math.exp(-dt * 5));
      const h = g.world.groundAt(nx, nz);
      if (h > -0.6 && h - c.pos[1] < 1.6) { c.pos[0] = nx; c.pos[2] = nz; } else if (c.state === 'idle') c.heading = c.yaw + 2;
      const floor = g.building.collide(c.pos, Math.min(c.def.radius, 0.9), c.def.height).floor;
      if (c.def.temper !== 'boss') for (const q of g.world.propsNear(c.pos, 2)) { const r = g.propRadius(q); const e = distXZ(q.pos, c.pos); if (r && e < r + 0.4) { c.pos[0] += ((c.pos[0] - q.pos[0]) / (e || 1)) * (r + 0.4 - e); c.pos[2] += ((c.pos[2] - q.pos[2]) / (e || 1)) * (r + 0.4 - e); } }
      for (const o of this.list) { if (o === c || o.dying) continue; const e = distXZ(o.pos, c.pos), r = o.def.radius + c.def.radius; if (e < r && e > 0.01) { c.pos[0] += ((c.pos[0] - o.pos[0]) / e) * (r - e) * 0.5; c.pos[2] += ((c.pos[2] - o.pos[2]) / e) * (r - e) * 0.5; } }
      const gy = Math.max(g.world.groundAt(c.pos[0], c.pos[2]), floor);
      c.pos[1] += (gy - c.pos[1]) * clamp(dt * 12, 0, 1);
      c.move += ((speed > 0 ? Math.min(1, speed / c.def.speed) : 0) - c.move) * clamp(dt * 8, 0, 1);
      c.gait += speed * dt * (c.def.temper === 'boss' ? 1.1 : 2.4);
      if (c.def.temper === 'boss' && speed > 0) { const step = Math.floor(c.gait / Math.PI); if (step !== c.step) { c.step = step; g.shake(clamp(0.25 - d * 0.005, 0, 0.25)); g.audio.noise(0.3, 90, clamp(1 - d / 50, 0, 1)); } }
    }
    this.list = this.list.filter((c) => c.dying < 1 && (c.def.temper === 'boss' || distXZ(c.pos, p.pos) < FAR));
    for (const r of this.rings) {
      r.r += dt * 11;
      const d = distXZ(r.pos, p.pos), hit = Math.abs(d - r.r) < 0.7 && p.pos[1] - g.world.groundAt(p.pos[0], p.pos[2]) < 0.55;
      if (hit && !r.done) { r.done = true; p.hurt(r.damage, r.pos, null); }
      for (let i = 0; i < 36; i++) { const a = (i / 36) * TAU + r.r, x = r.pos[0] + Math.sin(a) * r.r, z = r.pos[2] + Math.cos(a) * r.r; g.renderer.particle([x, g.world.groundAt(x, z) + 0.3, z], 0.55, 1.6, 0.7, 0.2, 0); }
    }
    this.rings = this.rings.filter((r) => r.r < 26);
  }

  #wander(c) {
    if (c.t < 0) { c.t = 2 + Math.random() * 4; c.heading = c.yaw + (Math.random() - 0.5) * 3; c.walking = Math.random() < 0.55; }
    return { speed: c.walking ? c.def.speed * 0.28 : 0, face: c.heading ?? c.yaw };
  }

  #begin(c, attack) {
    c.attack = attack; c.at = 0; c.hit = false;
    if (attack.cooldown) c.cooldowns[c.def.attacks.indexOf(attack)] = attack.cooldown;
    if (attack.kind === 'ring' || attack.kind === 'summon') this.g.audio.play('bell');
  }

  #attack(c, dt, d, toPlayer) {
    const a = c.attack, g = this.g, p = g.player;
    c.at += dt;
    if (c.at < a.windup) { c.wind = c.at / a.windup; c.yaw = turn(c.yaw, toPlayer, dt * (c.wind < 0.75 ? 5 : 0.5)); return 0; }
    const t = c.at - a.windup;
    if (t < a.active) {
      c.wind = 0; c.strike = t / a.active;
      if (!c.hit) {
        const reach = a.kind === 'lunge' ? c.def.radius + 0.8 : a.reach;
        if (a.kind === 'ring') { c.hit = true; this.rings.push({ pos: [...c.pos], r: 2, damage: a.damage }); g.shake(0.4); }
        else if (a.kind === 'summon') { c.hit = true; for (let i = 0; i < a.count; i++) { const s = this.spawn(a.what, [c.pos[0] + Math.sin(i * 3 + c.yaw) * 5, 0, c.pos[2] + Math.cos(i * 3 + c.yaw) * 5]); s.state = 'chase'; g.fx.burst(s.pos, 20, [0.4, 1.5, 1.5]); } }
        else if ((!a.stomp || c.strike > 0.5) && d < reach + p.radius && dist(c.pos, p.pos) < reach + 2 && Math.abs(angleDiff(c.yaw, toPlayer)) < 1.1) { c.hit = true; p.hurt(a.damage, c.pos, c); }
      }
      if (a.stomp && c.strike > 0.5 && !c.stomped) { c.stomped = true; g.shake(0.5); g.audio.play('fall'); g.fx.dust(c.pos, 3); }
      return a.kind === 'lunge' ? a.speed : 0;
    }
    c.strike = Math.max(0, 1 - (t - a.active) * 4);
    if (t > a.active + a.recover) { c.attack = null; c.strike = 0; c.stomped = false; c.cool = 0.3 + Math.random() * 0.7; }
    return 0;
  }

  draw(time) {
    for (const c of this.list) {
      const fade = c.dying ? Math.max(0.01, 1 - c.dying) : 1, wobble = c.stun > 0 ? Math.sin(time * 18) * 0.12 : 0;
      const root = mat.trs(c.pos, [0, c.yaw, wobble + (c.dying ? Math.min(1.3, c.dying * 3) * (c.def.temper === 'boss' ? 0.3 : 1) : 0)], fade), k = 1 + c.flash * 2.5;
      this.rigs[c.kind].draw(this.g.renderer, root, c.def.pose(c, time), [k, k, k, 1]);
      if (c.def.light) this.g.renderer.light([c.pos[0], c.pos[1] + c.def.height * 0.6, c.pos[2]], c.def.temper === 'boss' ? 16 : 6, c.def.light);
    }
  }
}
