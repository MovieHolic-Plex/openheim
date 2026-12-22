// Particles and floating damage numbers.
export class Fx {
  constructor(game) { this.g = game; this.parts = []; this.numbers = []; }

  /** Glowing sparks. */
  burst(pos, n, color, speed = 4) {
    for (let i = 0; i < n; i++) this.parts.push({ pos: [...pos], vel: [(Math.random() - 0.5) * speed, Math.random() * speed * 0.9, (Math.random() - 0.5) * speed], color, size: 0.05 + Math.random() * 0.09, life: 0.4 + Math.random() * 0.4, g: 9, a: 0 });
  }
  dust(pos, amount) {
    for (let i = 0; i < 5 + amount * 7; i++) { const a = Math.random() * 6.28, s = amount * (1 + Math.random()); this.parts.push({ pos: [pos[0] + Math.sin(a) * 0.2, pos[1] + 0.12, pos[2] + Math.cos(a) * 0.2], vel: [Math.sin(a) * s, 0.4 + Math.random() * 0.5, Math.cos(a) * s], color: [0.3, 0.27, 0.24], size: 0.14 + amount * 0.13, life: 0.6 + Math.random() * 0.4, g: 0.6, a: 0.45 }); }
  }
  leaves(pos, color) {
    for (let i = 0; i < 7; i++) this.parts.push({ pos: [pos[0] + (Math.random() - 0.5) * 3, pos[1] + 4 + Math.random() * 2, pos[2] + (Math.random() - 0.5) * 3], vel: [Math.random() - 0.5, -0.5, Math.random() - 0.5], color, size: 0.07, life: 2 + Math.random(), g: 0.5, a: 1 });
  }
  flame(pos, size = 1) {
    if (Math.random() < 0.55) this.parts.push({ pos: [pos[0] + (Math.random() - 0.5) * 0.35 * size, pos[1], pos[2] + (Math.random() - 0.5) * 0.35 * size], vel: [0, 1.1 + Math.random(), 0], color: [1.6, 0.55 + Math.random() * 0.3, 0.12], size: 0.2 * size, life: 0.55, g: -1, a: 0 });
    if (Math.random() < 0.06) this.parts.push({ pos: [pos[0], pos[1] + 0.8, pos[2]], vel: [(Math.random() - 0.5) * 0.4, 1.2, 0.25], color: [0.16, 0.15, 0.17], size: 0.38 * size, life: 2.4, g: -0.1, a: 0.35 });
  }
  number(pos, height, value, mine) { this.numbers.push({ pos: [pos[0], pos[1] + height, pos[2]], value, mine, life: 0.9 }); }

  update(dt) {
    for (const p of this.parts) { p.life -= dt; p.t = (p.t || 0) + dt; p.vel[1] -= p.g * dt; for (let i = 0; i < 3; i++) p.pos[i] += p.vel[i] * dt; }
    this.parts = this.parts.filter((p) => p.life > 0);
    for (const n of this.numbers) { n.life -= dt; n.pos[1] += dt * 1.1; }
    this.numbers = this.numbers.filter((n) => n.life > 0);
    // Night fireflies and daytime pollen drifting near the player.
    const c = this.g.player.pos;
    if (Math.random() < dt * 9) {
      const a = Math.random() * 6.28, r = 3 + Math.random() * 13, x = c[0] + Math.sin(a) * r, z = c[2] + Math.cos(a) * r, night = this.g.night > 0.5;
      this.parts.push({ pos: [x, this.g.world.groundAt(x, z) + 0.4 + Math.random() * 2, z], vel: [(Math.random() - 0.5) * 0.5, 0.1, (Math.random() - 0.5) * 0.5], color: night ? [0.7, 1.3, 0.5] : [0.5, 0.42, 0.25], size: night ? 0.06 : 0.035, life: 3.5, g: 0, a: 0, soft: true });
    }
  }
  draw(renderer) { for (const p of this.parts) { const k = p.soft ? Math.min(1, p.life, p.t) : Math.min(1, p.life * 2.5); renderer.particle(p.pos, p.size * (p.a > 0 && p.a < 1 ? 1 + p.t : 1), p.color[0] * k, p.color[1] * k, p.color[2] * k, p.a * k); } }
}
