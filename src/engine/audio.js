// All sound is synthesised, so the repo ships no audio files.
export class Audio {
  start() {
    if (this.ctx) { this.ctx.resume(); return; }
    const c = this.ctx = new AudioContext();
    this.out = c.createGain(); this.out.gain.value = 0.35; this.out.connect(c.destination);
    this.noiseBuf = c.createBuffer(1, c.sampleRate * 2, c.sampleRate);
    const d = this.noiseBuf.getChannelData(0);
    for (let i = 0; i < d.length; i++) d[i] = Math.random() * 2 - 1;
    // Wind bed with a slow swell.
    const wind = c.createBufferSource(), f = c.createBiquadFilter(), g = c.createGain(), lfo = c.createOscillator(), depth = c.createGain();
    wind.buffer = this.noiseBuf; wind.loop = true; f.type = 'lowpass'; f.frequency.value = 380;
    g.gain.value = 0.09; lfo.frequency.value = 0.09; depth.gain.value = 0.05;
    lfo.connect(depth).connect(g.gain); wind.connect(f).connect(g).connect(this.out);
    wind.start(); lfo.start();
    this.nextNote = c.currentTime + 4;
  }

  #env(t, vol, len) {
    const g = this.ctx.createGain();
    g.gain.setValueAtTime(vol, t); g.gain.exponentialRampToValueAtTime(0.0001, t + len);
    g.connect(this.out);
    return g;
  }
  tone(freq, len, { vol = 0.3, type = 'sine', to = freq, delay = 0 } = {}) {
    if (!this.ctx) return;
    const t = this.ctx.currentTime + delay, o = this.ctx.createOscillator();
    o.type = type; o.frequency.setValueAtTime(freq, t); o.frequency.exponentialRampToValueAtTime(Math.max(20, to), t + len);
    o.connect(this.#env(t, vol, len)); o.start(t); o.stop(t + len);
  }
  noise(len, freq, vol = 0.4) {
    if (!this.ctx) return;
    const t = this.ctx.currentTime, s = this.ctx.createBufferSource(), f = this.ctx.createBiquadFilter();
    s.buffer = this.noiseBuf; f.type = 'bandpass'; f.frequency.value = freq; f.Q.value = 0.8;
    s.connect(f).connect(this.#env(t, vol, len)); s.start(t, Math.random()); s.stop(t + len);
  }

  play(name) { if (this.ctx) SOUNDS[name]?.(this, 0.92 + Math.random() * 0.16); }

  /** Sparse generative music: a slow random walk over a pentatonic scale. */
  update(night) {
    if (!this.ctx || this.ctx.currentTime < this.nextNote) return;
    const notes = night ? [147, 175, 196, 220, 262, 294] : [196, 220, 262, 294, 330, 392, 440];
    this.step = Math.max(0, Math.min(notes.length - 1, (this.step ?? 2) + Math.floor(Math.random() * 5) - 2));
    this.tone(notes[this.step], 2.8, { vol: 0.07, type: 'triangle' });
    this.tone(notes[this.step] / 2, 3.6, { vol: 0.06 });
    this.nextNote = this.ctx.currentTime + (Math.random() < 0.2 ? 5 : 0.7 + Math.floor(Math.random() * 3) * 0.7);
  }
}

// name: (audio, random pitch factor) => void
const SOUNDS = {
  swing: (a, j) => a.noise(0.16, 900 * j, 0.25),
  chop: (a, j) => { a.noise(0.12, 700 * j, 0.7); a.tone(150 * j, 0.1, { vol: 0.4, to: 70 }); },
  mine: (a, j) => { a.noise(0.08, 3200 * j, 0.5); a.tone(900 * j, 0.12, { vol: 0.12, type: 'triangle' }); },
  hit: (a, j) => { a.noise(0.12, 420 * j, 0.8); a.tone(190 * j, 0.15, { vol: 0.35, to: 60 }); },
  hurt: (a, j) => a.tone(220 * j, 0.25, { vol: 0.3, type: 'sawtooth', to: 90 }),
  block: (a) => { a.noise(0.1, 1800, 0.5); a.tone(330, 0.15, { type: 'square', vol: 0.12 }); },
  parry: (a) => { a.tone(1250, 0.5, { vol: 0.25 }); a.tone(1880, 0.6, { vol: 0.15 }); },
  pick: (a, j) => a.tone(520 * j, 0.1, { vol: 0.16, to: 780 }),
  craft: (a) => [392, 494, 587].forEach((f, i) => a.tone(f, 0.25, { vol: 0.16, delay: i * 0.07, type: 'triangle' })),
  build: (a, j) => { a.noise(0.08, 500 * j, 0.7); a.tone(240 * j, 0.09, { vol: 0.3, to: 130 }); },
  fall: (a) => { a.noise(0.9, 240, 1); a.tone(80, 0.6, { vol: 0.6, to: 30 }); },
  eat: (a) => [0, 110, 220].forEach((ms) => setTimeout(() => a.noise(0.06, 1100, 0.35), ms)),
  step: (a, j) => a.noise(0.07, 320 * j, 0.12),
  bow: (a) => a.tone(300, 0.18, { type: 'triangle', vol: 0.3, to: 90 }),
  bell: (a) => [98, 196, 233, 294, 415].forEach((f, i) => a.tone(f, 3.5 - i * 0.4, { vol: 0.4 / (i + 1) })),
  win: (a) => [392, 494, 587, 784, 988].forEach((f, i) => a.tone(f, 1.6, { vol: 0.2, delay: i * 0.16 })),
};
