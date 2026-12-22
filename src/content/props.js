// Things that grow or lie in the world. To add one: write a `build`, then give it a chance in SPAWNS.
//   tool+tier: what is needed to harvest it (tier 0 = the first tool of that kind)
//   gather:    can be taken by hand; regrow = seconds until it returns
import { Shape } from '../engine/mesh.js';

const BARK = 0xd9c7b2, BARK_DARK = 0x6d5148;

/** Flat, layered canopy: the signature silhouette of the amberwood. */
function umbrella(colors, h, layers) {
  const s = new Shape();
  s.cyl(0.34, 0.2, h * 0.55, 7, BARK, { vary: 0.25 }).cyl(0.21, 0.09, h * 0.5, 6, BARK, { at: [0, h * 0.53, 0], rot: [0.08, 0, 0.06] });
  for (let i = 0; i < 4; i++) s.cyl(0.13, 0.03, 0.9, 4, BARK_DARK, { at: [0, 0.12, 0], rot: [1.25, i * 1.57 + 0.5, 0] });
  for (let i = 0; i < 3; i++) s.cyl(0.08, 0.03, h * 0.3, 4, BARK, { at: [0, h * 0.56, 0], rot: [0.85, i * 2.1, 0] });
  layers.forEach(([y, r, x, z], i) => {
    s.ball(r, colors[i % colors.length], { at: [x, h * y, z], size: [1, 0.34, 1], rings: 5, seg: 10, jitter: 0.2, seed: i + 3, sway: 0.5, vary: 0.3 });
  });
  return s;
}

export const PROPS = {
  umbrella: {
    name: ['우산나무', 'Umbrella tree'], hp: 60, tool: 'axe', tier: 0, radius: 0.4, clump: true, tree: 8,
    drops: { wood: [6, 9], resin: [0, 2] },
    build: () => umbrella([0xe8703a, 0xf0954a, 0xd9543c], 8, [[0.72, 2.7, 0.7, 0.3], [0.86, 2.2, -0.8, -0.3], [1.0, 1.6, 0.1, 0.1]]),
  },
  goldcap: {
    name: ['금빛우산나무', 'Goldcap tree'], hp: 60, tool: 'axe', tier: 0, radius: 0.38, clump: true, tree: 6.5,
    drops: { wood: [5, 8], resin: [1, 2] },
    build: () => umbrella([0xf2b84b, 0xf6cd6a, 0xe59a3a], 6.5, [[0.74, 2.3, -0.5, 0.4], [0.92, 1.8, 0.5, -0.2]]),
  },
  bellwillow: {
    name: ['방울버들', 'Bellwillow'], hp: 45, tool: 'axe', tier: 0, radius: 0.35, clump: true, tree: 5.5,
    drops: { wood: [4, 6], fibre: [1, 3] },
    build: () => {
      const s = umbrella([0x4f9c7c, 0x6cb88a], 5.6, [[0.88, 2.1, 0, 0], [1.02, 1.4, 0.2, 0.1]]);
      for (let i = 0; i < 14; i++) {
        const a = i * 2.4, r = 1.1 + (i % 3) * 0.42, len = 1.1 + (i % 4) * 0.35;
        s.cyl(0.02, 0.17, len, 4, i % 2 ? 0x7cc795 : 0x4f9c7c, { at: [Math.sin(a) * r, 4.9 - len, Math.cos(a) * r], sway: 0.9, vary: 0.3 });
      }
      return s;
    },
  },
  boulder: {
    name: ['바위', 'Boulder'], hp: 60, tool: 'pick', tier: 0, radius: 1.0, drops: { stone: [6, 9], flint: [0, 2] },
    build: () => new Shape().ball(1.15, 0x8b87a0, { at: [0, 0.4, 0], jitter: 0.22, seg: 7, size: [1.1, 0.85, 0.95] }).ball(0.55, 0x77738d, { at: [0.95, 0.1, 0.4], jitter: 0.25, seed: 5 }),
  },
  column: {
    name: ['현무암 기둥', 'Basalt column'], hp: 90, tool: 'pick', tier: 0, radius: 1.1, drops: { stone: [8, 12], flint: [1, 3] },
    build: () => {
      const s = new Shape();
      [[0, 0, 3.6], [0.82, 0.1, 2.5], [-0.42, 0.72, 2.9], [-0.44, -0.7, 1.7], [0.4, -0.75, 1.1], [0.42, 0.82, 1.3]].forEach(([x, z, h]) => s.cyl(0.47, 0.47, h + 0.6, 6, 0x5f5b74, { at: [x, -0.6, z], cap: 0x8f8ba6, vary: 0.2 }));
      return s;
    },
  },
  skyglass: {
    name: ['하늘유리 광맥', 'Skyglass vein'], hp: 90, tool: 'pick', tier: 1, radius: 0.9, drops: { skyglass: [3, 5], stone: [1, 3] }, light: [0.12, 0.5, 0.55],
    build: () => {
      const s = new Shape().ball(0.85, 0x5f5b74, { jitter: 0.25, size: [1.2, 0.6, 1.1] });
      for (let i = 0; i < 7; i++) s.cyl(0.17, 0.0, 0.9 + (i % 3) * 0.45, 5, i % 2 ? 0x4fe0dc : 0x7ff0e0, { at: [Math.sin(i * 2.4) * 0.4, 0.1, Math.cos(i * 2.4) * 0.4], rot: [Math.cos(i * 2.4) * 0.5, 0, -Math.sin(i * 2.4) * 0.5], glow: 0.9 });
      return s;
    },
  },
  branch: {
    name: ['나뭇가지', 'Branch'], gather: { wood: 1 }, regrow: 420,
    build: () => new Shape().cyl(0.06, 0.03, 1, 5, 0xb89a80, { at: [-0.45, 0.08, 0], rot: [0, 0, -1.5] }).cyl(0.035, 0.015, 0.4, 4, 0xb89a80, { at: [0, 0.1, 0], rot: [1.2, 0.6, 0] }),
  },
  pebble: {
    name: ['돌멩이', 'Loose stone'], gather: { stone: 1 }, regrow: 420,
    build: () => new Shape().ball(0.2, 0x9b97ae, { at: [0, 0.1, 0], size: [1.2, 0.7, 1] }).ball(0.11, 0x85819a, { at: [0.24, 0.05, 0.1] }),
  },
  flintstone: {
    name: ['부싯돌', 'Flint'], gather: { flint: 1 }, regrow: 600,
    build: () => new Shape().ball(0.17, 0x3d4250, { at: [0, 0.1, 0], size: [1.5, 0.6, 0.9], jitter: 0.3, seg: 5 }).ball(0.08, 0xe8e2d0, { at: [0.12, 0.14, 0.05] }),
  },
  ropegrass: {
    name: ['밧줄풀', 'Ropegrass'], gather: { fibre: 2 }, regrow: 300,
    build: () => {
      const s = new Shape();
      for (let i = 0; i < 9; i++) s.cyl(0.05, 0.0, 0.8 + (i % 3) * 0.25, 3, i % 2 ? 0xe9dc9a : 0xc7c070, { at: [Math.sin(i * 2.4) * 0.12, 0, Math.cos(i * 2.4) * 0.12], rot: [Math.cos(i * 2.4) * 0.4, 0, -Math.sin(i * 2.4) * 0.4], sway: 0.35 });
      return s;
    },
  },
  berrybush: {
    name: ['불씨열매 덤불', 'Emberberry bush'], gather: { berry: 3 }, regrow: 480,
    build: () => {
      const s = new Shape().ball(0.55, 0x3f7f63, { at: [0, 0.4, 0], jitter: 0.25, seg: 8, sway: 0.15 }).ball(0.38, 0x569a72, { at: [0.4, 0.3, 0.2], jitter: 0.25, seed: 4, sway: 0.15 });
      for (let i = 0; i < 9; i++) s.ball(0.075, 0xff5a3c, { at: [Math.sin(i * 2.4) * 0.5, 0.25 + (i % 4) * 0.15, Math.cos(i * 2.4) * 0.5], rings: 3, seg: 5, glow: 0.5 });
      return s;
    },
  },
  glowcap: {
    name: ['달갓버섯', 'Mooncap'], gather: { mooncap: 1 }, regrow: 600, light: [0.16, 0.2, 0.5],
    build: () => {
      const s = new Shape();
      [[0, 0, 0.42, 0.24], [0.24, 0.1, 0.27, 0.16], [-0.12, 0.2, 0.2, 0.12]].forEach(([x, z, h, r]) => s.cyl(0.05, 0.04, h, 5, 0xe9e4f5, { at: [x, 0, z] }).cyl(r, 0.02, r * 0.75, 7, 0x8ea2ff, { at: [x, h - 0.03, z], glow: 0.8 }));
      return s;
    },
  },
};

// Chance per 4x4 m cell.
export const SPAWNS = {
  shore: [['flintstone', 0.05], ['pebble', 0.05], ['ropegrass', 0.03], ['boulder', 0.01]],
  meadow: [['bellwillow', 0.05], ['branch', 0.05], ['pebble', 0.045], ['ropegrass', 0.05], ['berrybush', 0.022], ['boulder', 0.016], ['flintstone', 0.012]],
  amberwood: [['umbrella', 0.15], ['goldcap', 0.075], ['branch', 0.05], ['glowcap', 0.035], ['berrybush', 0.012], ['pebble', 0.025], ['boulder', 0.016]],
  highland: [['column', 0.055], ['skyglass', 0.022], ['boulder', 0.03], ['goldcap', 0.022], ['pebble', 0.04], ['flintstone', 0.02]],
};
