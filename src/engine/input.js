// Keyboard + mouse state. `held` is continuous, `hit` is true only on the frame of the press.
export class Input {
  constructor(canvas) {
    this.canvas = canvas; this.down = new Set(); this.pressed = new Set(); this.dx = this.dy = this.wheel = 0;
    addEventListener('keydown', (e) => {
      if (['Tab', 'Space', 'AltLeft'].includes(e.code)) e.preventDefault();
      if (!e.repeat) this.pressed.add(e.code);
      this.down.add(e.code);
    });
    addEventListener('keyup', (e) => this.down.delete(e.code));
    addEventListener('blur', () => this.down.clear());
    canvas.addEventListener('mousedown', (e) => {
      if (!this.locked) return;
      this.down.add('Mouse' + e.button); this.pressed.add('Mouse' + e.button);
    });
    addEventListener('mouseup', (e) => this.down.delete('Mouse' + e.button));
    addEventListener('mousemove', (e) => { if (this.locked) { this.dx += e.movementX; this.dy += e.movementY; } });
    addEventListener('wheel', (e) => { if (this.locked) this.wheel += Math.sign(e.deltaY); }, { passive: true });
    addEventListener('contextmenu', (e) => e.preventDefault());
  }
  get locked() { return document.pointerLockElement === this.canvas; }
  lock() {
    // Browsers refuse a re-lock right after Escape; the next click simply tries again.
    this.canvas.requestPointerLock()?.catch?.(() => {});
  }
  unlock() { if (document.pointerLockElement) document.exitPointerLock(); }
  held(code) { return this.down.has(code); }
  hit(code) { return this.pressed.has(code); }
  endFrame() { this.pressed.clear(); this.dx = this.dy = this.wheel = 0; }
}
