// Creatures: stats, attacks, model and animation live together, one entry per creature.
//   build(mesh) -> rig parts      pose(c, t) -> rig pose; c = {move 0..1, gait, wind 0..1, strike 0..1, dying 0..1, attack}
//   attacks: {kind:'melee'|'lunge'|'ring'|'summon', range, windup, active, recover, damage, reach?}
import { Shape } from '../engine/mesh.js';

const GLASS = 0x62ece2;

export const CREATURES = {
  wooldrop: {
    name: ['솜방울', 'Wooldrop'], hp: 24, speed: 5.2, radius: 0.5, height: 1.1, temper: 'timid', drops: { meat: [1, 2], tuft: [1, 3] },
    spawn: { biomes: ['meadow', 'amberwood'], day: 1, night: 0.4, group: 2 },
    build: (mesh) => ({
      body: { at: [0, 0.75, 0], mesh: mesh(new Shape().ball(0.55, 0xf6e9de, { jitter: 0.16, seg: 9, rings: 6, size: [1, 0.95, 1.15] }).cyl(0.34, 0.0, 0.62, 7, 0xf6e9de, { at: [0, 0.32, -0.25], rot: [-0.5, 0, 0] })) },
      head: { parent: 'body', at: [0, 0.08, 0.58], mesh: mesh(new Shape().ball(0.24, 0x4c3a48, { size: [1, 0.9, 1.1] }).ball(0.05, 0xffffff, { at: [0.15, 0.07, 0.17], glow: 0.5, rings: 3 }).ball(0.05, 0xffffff, { at: [-0.15, 0.07, 0.17], glow: 0.5, rings: 3 })) },
      earL: { parent: 'head', at: [0.17, 0.12, -0.02], mesh: mesh(new Shape().box(0.13, 0.5, 0.05, 0xe89a86, { at: [0, -0.22, 0], taper: 0.5 })) },
      earR: { parent: 'head', at: [-0.17, 0.12, -0.02], mesh: mesh(new Shape().box(0.13, 0.5, 0.05, 0xe89a86, { at: [0, -0.22, 0], taper: 0.5 })) },
      legA: { at: [0.25, 0.4, 0.2], mesh: mesh(new Shape().cyl(0.05, 0.08, 0.42, 5, 0x4c3a48, { at: [0, -0.42, 0] })) },
      legB: { at: [-0.25, 0.4, 0.2], mesh: mesh(new Shape().cyl(0.05, 0.08, 0.42, 5, 0x4c3a48, { at: [0, -0.42, 0] })) },
      legC: { at: [0, 0.4, -0.32], mesh: mesh(new Shape().cyl(0.05, 0.08, 0.42, 5, 0x4c3a48, { at: [0, -0.42, 0] })) },
    }),
    pose: (c, t) => {
      const hop = Math.abs(Math.sin(c.gait)) * c.move, sw = Math.sin(c.gait) * 0.8 * c.move;
      return {
        body: { move: [0, hop * 0.28 + Math.sin(t * 2) * 0.015, 0], rot: [hop * -0.12, 0, 0] }, head: { rot: [c.move ? 0 : Math.max(0, Math.sin(t * 0.5 + c.seed)) * 0.5, Math.sin(t * 0.7 + c.seed) * 0.4, 0] },
        earL: { rot: [0, 0, 0.5 + hop * 0.9] }, earR: { rot: [0, 0, -0.5 - hop * 0.9] }, legA: { rot: [sw, 0, 0], move: [0, hop * 0.2, 0] }, legB: { rot: [sw, 0, 0], move: [0, hop * 0.2, 0] }, legC: { rot: [-sw, 0, 0], move: [0, hop * 0.2, 0] },
      };
    },
  },

  bramble: {
    name: ['가시구르미', 'Brambleroll'], hp: 38, speed: 3.4, radius: 0.55, height: 1.1, temper: 'hostile', sight: 15, drops: { resin: [1, 3], fibre: [1, 2] },
    spawn: { biomes: ['amberwood'], day: 0.5, night: 0.8, group: 1 },
    attacks: [{ kind: 'lunge', range: 6.5, windup: 0.75, active: 0.6, recover: 1.1, damage: 13, speed: 12 }],
    build: (mesh) => {
      const s = new Shape().ball(0.48, 0x6d4a34, { jitter: 0.3, seg: 8, rings: 5, vary: 0.4 });
      for (let i = 0; i < 20; i++) s.cyl(0.055, 0, 0.42, 4, i % 3 ? 0x8a5233 : 0xe8703a, { rot: [Math.acos(1 - (2 * (i + 0.5)) / 20), i * 2.4, 0], at: [Math.sin(Math.acos(1 - (2 * (i + 0.5)) / 20)) * Math.sin(i * 2.4) * 0.38, (1 - (2 * (i + 0.5)) / 20) * 0.38, Math.sin(Math.acos(1 - (2 * (i + 0.5)) / 20)) * Math.cos(i * 2.4) * 0.38] });
      return {
        ball: { at: [0, 0.58, 0], mesh: mesh(s) },
        eye: { at: [0, 0.68, 0.42], mesh: mesh(new Shape().ball(0.16, 0xffa030, { glow: 2, jitter: 0 }).box(0.05, 0.2, 0.06, 0x2a1a14, { at: [0, 0, 0.14] })) },
      };
    },
    pose: (c, t) => ({
      ball: { rot: [c.gait * 1.2 + c.strike * 14, 0, 0], move: [0, Math.sin(t * 40) * 0.04 * c.wind, 0], size: 1 + c.wind * 0.15 },
      eye: { size: 1 + c.wind * 0.6, hidden: c.strike > 0 },
    }),
  },

  shardling: {
    name: ['유리게', 'Shardling'], hp: 58, speed: 4.1, radius: 0.6, height: 1.1, temper: 'hostile', sight: 19, drops: { skyglass: [1, 2] }, light: [0.1, 0.5, 0.5],
    spawn: { biomes: ['meadow', 'amberwood', 'highland'], day: 0, night: 1, group: 1, highlandDay: 0.7 },
    attacks: [{ kind: 'melee', range: 2.3, windup: 0.55, active: 0.18, recover: 0.8, damage: 17, reach: 2.7 }, { kind: 'lunge', range: 7, windup: 0.8, active: 0.35, recover: 1.2, damage: 22, speed: 14 }],
    build: (mesh) => {
      const parts = {
        body: { at: [0, 0.75, 0], mesh: mesh(new Shape().cyl(0.0, 0.5, 0.3, 6, 0x3a4a6a, { at: [0, -0.28, 0] }).cyl(0.5, 0.12, 0.42, 6, 0x4d6a8c).cyl(0.17, 0, 0.75, 5, GLASS, { at: [0, 0.25, -0.12], rot: [-0.4, 0, 0], glow: 0.9 }).cyl(0.12, 0, 0.5, 5, GLASS, { at: [0.22, 0.2, -0.1], rot: [-0.3, 0, -0.6], glow: 0.9 }).cyl(0.12, 0, 0.5, 5, GLASS, { at: [-0.22, 0.2, -0.1], rot: [-0.3, 0, 0.6], glow: 0.9 }).box(0.42, 0.06, 0.05, 0xff5a7a, { at: [0, 0.08, 0.45], glow: 2.5 })) },
        clawL: { parent: 'body', at: [0.42, 0, 0.32], mesh: mesh(new Shape().cyl(0.07, 0.05, 0.4, 5, 0x3a4a6a, { rot: [1.2, 0.4, 0] }).cyl(0.13, 0, 0.75, 4, GLASS, { at: [0.12, 0.1, 0.35], rot: [1.3, -0.25, 0], glow: 0.7 })) },
        clawR: { parent: 'body', at: [-0.42, 0, 0.32], mesh: mesh(new Shape().cyl(0.07, 0.05, 0.4, 5, 0x3a4a6a, { rot: [1.2, -0.4, 0] }).cyl(0.13, 0, 0.75, 4, GLASS, { at: [-0.12, 0.1, 0.35], rot: [1.3, 0.25, 0], glow: 0.7 })) },
      };
      [[1, 1], [-1, 1], [1, -1], [-1, -1]].forEach(([x, z], i) => { parts['leg' + i] = { at: [x * 0.38, 0.7, z * 0.28], mesh: mesh(new Shape().cyl(0.07, 0.05, 0.5, 4, 0x4d6a8c, { rot: [z * 0.5, 0, -x * 1.1] }).cyl(0.07, 0, 0.98, 4, 0x3a4a6a, { at: [x * 0.42, 0.22, z * 0.2], rot: [Math.PI, 0, -x * 0.1] })) }; });
      return parts;
    },
    pose: (c, t) => {
      const p = { body: { move: [0, Math.sin(t * 3 + c.seed) * 0.03 - c.wind * 0.18, 0], rot: [-c.wind * 0.35 + c.strike * 0.5, 0, 0] }, clawL: { rot: [-c.wind * 1.1 + c.strike * 0.9, c.wind * 0.6 - c.strike * 0.9, 0] }, clawR: { rot: [-c.wind * 1.1 + c.strike * 0.9, -c.wind * 0.6 + c.strike * 0.9, 0] } };
      for (let i = 0; i < 4; i++) { const f = c.gait * 1.6 + (i === 0 || i === 3 ? 0 : Math.PI); p['leg' + i] = { rot: [Math.sin(f) * 0.45 * c.move, 0, 0], move: [0, Math.max(0, Math.cos(f)) * 0.18 * c.move, 0] }; }
      return p;
    },
  },

  toller: {
    name: ['늙은 종지기', 'The Old Toller'], hp: 900, speed: 2.9, radius: 2.1, height: 6, temper: 'boss', sight: 90, drops: { glider: [1, 1], skyglass: [10, 14], resin: [8, 12] }, light: [1.4, 0.6, 0.2],
    attacks: [
      { kind: 'melee', range: 4.6, windup: 0.95, active: 0.25, recover: 1.1, damage: 34, reach: 5.6, stomp: true },
      { kind: 'ring', range: 22, windup: 1.4, active: 0.3, recover: 1.5, damage: 26 },
      { kind: 'summon', range: 40, windup: 1.6, active: 0.3, recover: 1.2, what: 'shardling', count: 2, cooldown: 26 },
    ],
    build: (mesh) => {
      const bell = new Shape().cyl(1.95, 1.7, 0.5, 12, 0xc88a3c, { vary: 0.25, open: true }).cyl(1.7, 1.25, 1.5, 12, 0x9a6a3c, { at: [0, 0.5, 0], vary: 0.3, open: true }).cyl(1.25, 0.45, 0.8, 12, 0x7a5a44, { at: [0, 2, 0], vary: 0.25 }).cyl(0.35, 0.35, 0.5, 8, 0x5f5b74, { at: [0, 2.75, 0] })
        .cyl(1.6, 0.4, 0.05, 12, 0x2a1a20, { at: [0, 0.35, 0], rot: [Math.PI, 0, 0] });
      for (let i = 0; i < 7; i++) bell.box(0.1, 0.9 + (i % 2) * 0.5, 0.08, 0xff7a2a, { at: [Math.sin(i * 0.9) * 1.5, 1.15, Math.cos(i * 0.9) * 1.5], rot: [-0.28, i * 0.9, 0.3 * (i % 2 ? 1 : -1)], glow: 2.5 });
      for (let i = 0; i < 6; i++) bell.ball(0.36, 0x5f8a5a, { at: [Math.sin(i * 1.1) * 0.85, 2.4, Math.cos(i * 1.1) * 0.85], size: [1.2, 0.5, 1.2], seed: i });
      const parts = {
        bell: { at: [0, 2.4, 0], mesh: mesh(bell) },
        clapper: { parent: 'bell', at: [0, 1, 0], mesh: mesh(new Shape().cyl(0.08, 0.08, 1.3, 6, 0x5f5b74, { at: [0, -1.3, 0] }).ball(0.5, 0x3a3046, { at: [0, -1.5, 0], jitter: 0.05 }).ball(0.27, 0xffd27a, { at: [0, -1.5, 0.34], glow: 3, jitter: 0 })) },
      };
      [[1, 1], [-1, 1], [1, -1], [-1, -1]].forEach(([x, z], i) => { parts['leg' + i] = { at: [x * 1.45, 2.7, z * 1.45], mesh: mesh(new Shape().cyl(0.42, 0.34, 1.4, 6, 0x6f6b86, { at: [0, -1.3, 0], vary: 0.25 }).cyl(0.62, 0.42, 1.5, 6, 0x5f5b74, { at: [0, -2.7, 0], cap: 0x8f8ba6, vary: 0.25 })) }; });
      return parts;
    },
    pose: (c, t) => {
      const ring = c.attack && c.attack.kind !== 'melee', stomp = c.attack?.stomp;
      const p = { bell: { move: [0, Math.sin(t * 1.4) * 0.08 + (stomp ? c.wind * 0.7 - c.strike * 1.1 : 0), 0], rot: [stomp ? -c.wind * 0.25 + c.strike * 0.3 : 0, 0, ring ? Math.sin(t * 9) * 0.25 * (c.wind + c.strike) : Math.sin(c.gait) * 0.08 * c.move] }, clapper: { rot: [Math.sin(t * 1.7) * 0.12, 0, ring ? Math.sin(t * 9 + 2) * 0.9 * (c.wind + c.strike) : Math.sin(c.gait + 1) * 0.25] } };
      for (let i = 0; i < 4; i++) { const f = c.gait + (i === 0 || i === 3 ? 0 : Math.PI); p['leg' + i] = { rot: [Math.sin(f) * 0.3 * c.move - (stomp && i < 2 ? c.wind * 0.7 - c.strike * 0.3 : 0), 0, 0], move: [0, Math.max(0, Math.cos(f)) * 0.5 * c.move + (stomp && i < 2 ? c.wind * 1.1 : 0), 0] }; }
      return p;
    },
  },
};
