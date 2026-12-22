// Building pieces. Origin = bottom centre, +Z = front. The grid unit is 2 m.
//   snaps:    points that click onto the snaps of other pieces
//   boxes:    collision [cx,cy,cz, w,h,d]; ramp:[y0,y1] is a walkable slope from +Z (low) to -Z (high)
//   span:     share of support kept when passed on from another piece (0..1)
//   grounded: must stand on terrain or on another piece; does not need snaps
import { Shape } from '../engine/mesh.js';

const PLANK = 0xc79a6b, PLANK_DARK = 0x8c6044, STONE = 0x8b87a0, TILE = 0xc9573a, BRASS = 0xe3a548;

const planks = (s, w, h, d, at, n, vertical) => {
  for (let i = 0; i < n; i++) {
    const t = (i + 0.5) / n - 0.5;
    if (vertical) s.box(w / n - 0.02, h, d, PLANK, { at: [at[0] + t * w, at[1], at[2]], vary: 0.3 });
    else s.box(w, h, d / n - 0.02, PLANK, { at: [at[0], at[1], at[2] + t * d], vary: 0.3 });
  }
  return s;
};
const corners = (y) => [[-1, y, -1], [1, y, -1], [-1, y, 1], [1, y, 1]];
const wallSnaps = [[-1, 0, 0], [1, 0, 0], [-1, 2, 0], [1, 2, 0]];

export const PIECES = {
  floor: {
    name: ['마루', 'Floor'], cost: { wood: 2 }, hp: 120, span: 0.8, snaps: corners(0), boxes: [[0, -0.08, 0, 2, 0.16, 2]],
    build: () => planks(new Shape(), 2, 0.1, 2, [0, -0.05, 0], 5).box(1.96, 0.1, 0.14, PLANK_DARK, { at: [0, -0.13, 0.8] }).box(1.96, 0.1, 0.14, PLANK_DARK, { at: [0, -0.13, -0.8] }),
  },
  wall: {
    name: ['벽', 'Wall'], cost: { wood: 2 }, hp: 140, span: 0.88, snaps: wallSnaps, boxes: [[0, 1, 0, 2, 2, 0.18]],
    build: () => planks(new Shape(), 2, 1.96, 0.1, [0, 1, 0], 6, true).box(2, 0.13, 0.18, PLANK_DARK, { at: [0, 0.2, 0] }).box(2, 0.13, 0.18, PLANK_DARK, { at: [0, 1.8, 0] }),
  },
  window: {
    name: ['창문 벽', 'Window wall'], cost: { wood: 2, resin: 1 }, hp: 110, span: 0.88, snaps: wallSnaps, boxes: [[0, 1, 0, 2, 2, 0.18]],
    build: () => {
      const s = planks(new Shape(), 2, 0.72, 0.1, [0, 0.36, 0], 6, true);
      planks(s, 2, 0.4, 0.1, [0, 1.8, 0], 6, true);
      return s.box(0.5, 0.9, 0.12, PLANK, { at: [-0.75, 1.15, 0] }).box(0.5, 0.9, 0.12, PLANK, { at: [0.75, 1.15, 0] }).cyl(0.5, 0.5, 0.04, 8, 0xffc267, { at: [0, 1.15, -0.02], rot: [1.57, 0, 0], glow: 0.35 }).box(1.05, 0.07, 0.16, PLANK_DARK, { at: [0, 1.15, 0] }).box(0.07, 0.95, 0.16, PLANK_DARK, { at: [0, 1.15, 0] });
    },
  },
  door: {
    name: ['문', 'Door'], cost: { wood: 5 }, hp: 120, span: 0.88, snaps: wallSnaps, use: 'door',
    boxes: [[-0.8, 1, 0, 0.4, 2, 0.18], [0.8, 1, 0, 0.4, 2, 0.18]], doorBox: [0, 0.95, 0, 1.2, 1.9, 0.14],
    build: () => new Shape().box(0.4, 2, 0.18, PLANK_DARK, { at: [-0.8, 1, 0] }).box(0.4, 2, 0.18, PLANK_DARK, { at: [0.8, 1, 0] }).box(1.24, 0.12, 0.18, PLANK_DARK, { at: [0, 1.94, 0] }),
    // Hinged leaf, origin on the hinge.
    leaf: { at: [-0.6, 0, 0], build: () => planks(new Shape(), 1.2, 1.86, 0.08, [0.6, 0.94, 0], 4, true).box(1.1, 0.1, 0.12, BRASS, { at: [0.6, 0.45, 0] }).box(1.1, 0.1, 0.12, BRASS, { at: [0.6, 1.45, 0] }).ball(0.06, BRASS, { at: [1.05, 0.95, 0.08] }) },
  },
  roof: {
    name: ['지붕', 'Roof'], cost: { wood: 2 }, hp: 100, span: 0.8, cover: true, ramp: [0, 2],
    snaps: [[-1, 0, 1], [1, 0, 1], [-1, 2, -1], [1, 2, -1]], boxes: [[0, 1, 0, 2, 2, 2]],
    build: () => {
      const s = new Shape();
      for (let i = 0; i < 5; i++) s.box(2.04, 0.1, 0.66, i % 2 ? 0xb84a34 : TILE, { at: [0, 0.24 + i * 0.4, 0.84 - i * 0.4], rot: [0.66, 0, 0], vary: 0.25 });
      return s.box(0.12, 0.12, 2.8, PLANK_DARK, { at: [-0.85, 0.93, 0], rot: [0.785, 0, 0] }).box(0.12, 0.12, 2.8, PLANK_DARK, { at: [0.85, 0.93, 0], rot: [0.785, 0, 0] });
    },
  },
  gable: {
    name: ['박공벽', 'Gable wall'], cost: { wood: 1 }, hp: 90, span: 0.88, snaps: [[-1, 0, 0], [1, 0, 0], [1, 2, 0]], boxes: [[0.5, 0.5, 0, 1, 1, 0.18], [0.75, 1.1, 0, 0.5, 0.8, 0.18], [-0.4, 0.2, 0, 0.8, 0.4, 0.18]],
    build: () => {
      const s = new Shape();
      for (let i = 0; i < 6; i++) {
        const x0 = -1 + i / 3, x1 = x0 + 0.32, a = x0 + 1, b = x1 + 1;
        for (const z of [-0.05, 0.05]) { const p = [[x0, 0, z], [x1, 0, z], [x1, b, z], [x0, a, z]]; if (z > 0) s.quad(...p, PLANK, { vary: 0.3 }); else s.quad(p[1], p[0], p[3], p[2], PLANK, { vary: 0.3 }); }
      }
      return s.box(2, 0.13, 0.18, PLANK_DARK, { at: [0, 0.07, 0] }).box(0.12, 2, 0.14, PLANK_DARK, { at: [0.94, 1, 0] });
    },
  },
  stairs: {
    name: ['계단', 'Stairs'], cost: { wood: 3 }, hp: 110, span: 0.8, ramp: [0, 2],
    snaps: [[-1, 0, 1], [1, 0, 1], [-1, 2, -1], [1, 2, -1]], boxes: [[0, 1, 0, 2, 2, 2]],
    build: () => {
      const s = new Shape();
      for (let i = 0; i < 6; i++) s.box(1.9, 0.09, 0.4, PLANK, { at: [0, 0.29 + i * 0.333, 0.83 - i * 0.333], vary: 0.3 });
      return s.box(0.12, 0.26, 2.75, PLANK_DARK, { at: [-0.9, 0.95, 0], rot: [0.785, 0, 0] }).box(0.12, 0.26, 2.75, PLANK_DARK, { at: [0.9, 0.95, 0], rot: [0.785, 0, 0] });
    },
  },
  post: {
    name: ['기둥', 'Post'], cost: { wood: 1 }, hp: 150, span: 0.94, snaps: [[0, 0, 0], [0, 2, 0]], boxes: [[0, 1, 0, 0.3, 2, 0.3]],
    build: () => new Shape().box(0.26, 2, 0.26, PLANK_DARK, { at: [0, 1, 0] }).box(0.32, 0.12, 0.32, BRASS, { at: [0, 1.9, 0] }),
  },
  beam: {
    name: ['들보', 'Beam'], cost: { wood: 1 }, hp: 130, span: 0.9, snaps: [[-1, 0, 0], [1, 0, 0]], boxes: [[0, 0, 0, 2, 0.26, 0.26]],
    build: () => new Shape().box(2, 0.24, 0.24, PLANK_DARK),
  },
  plinth: {
    name: ['돌 기단', 'Stone plinth'], cost: { stone: 4 }, hp: 320, span: 0.97, snaps: [...corners(0), ...corners(1)], boxes: [[0, 0.5, 0, 2, 1, 2]],
    build: () => {
      const s = new Shape();
      for (let y = 0; y < 2; y++) for (let i = 0; i < 2; i++) for (let k = 0; k < 2; k++) s.box(0.98, 0.48, 0.98, STONE, { at: [i - 0.5, 0.25 + y * 0.5, k - 0.5], vary: 0.3, taper: 0.97 });
      return s;
    },
  },
  bench: {
    name: ['작업대', 'Workbench'], cost: { wood: 8, stone: 2 }, hp: 100, grounded: true, station: 'bench', boxes: [[0, 0.45, 0, 1.7, 0.9, 0.8]],
    build: () => new Shape().box(1.7, 0.12, 0.8, PLANK, { at: [0, 0.86, 0] }).box(0.14, 0.8, 0.7, PLANK_DARK, { at: [-0.7, 0.4, 0] }).box(0.14, 0.8, 0.7, PLANK_DARK, { at: [0.7, 0.4, 0] }).box(1.3, 0.1, 0.1, PLANK_DARK, { at: [0, 0.3, 0] }).box(0.2, 0.16, 0.24, STONE, { at: [-0.5, 1, 0.05] }).cyl(0.03, 0.03, 0.5, 5, PLANK_DARK, { at: [0.1, 0.96, 0.15], rot: [0, 0, -1.5] }).cyl(0.1, 0.08, 0.18, 7, BRASS, { at: [0.6, 0.92, -0.15] }),
  },
  hearth: {
    name: ['화덕', 'Hearth'], cost: { stone: 5, wood: 3 }, hp: 100, grounded: true, station: 'hearth', fire: true, boxes: [[0, 0.15, 0, 1.1, 0.3, 1.1]],
    build: () => {
      const s = new Shape();
      for (let i = 0; i < 9; i++) s.ball(0.2, STONE, { at: [Math.sin(i * 0.698) * 0.56, 0.1, Math.cos(i * 0.698) * 0.56], seed: i, jitter: 0.2 });
      for (let i = 0; i < 4; i++) s.cyl(0.07, 0.05, 0.7, 5, 0x4a332c, { at: [Math.sin(i * 1.57) * 0.3, 0.08, Math.cos(i * 1.57) * 0.3], rot: [-0.9 * Math.cos(i * 1.57), 0, 0.9 * Math.sin(i * 1.57)] });
      return s.ball(0.24, 0xff7a2a, { at: [0, 0.1, 0], size: [1, 0.5, 1], glow: 3 });
    },
  },
  kiln: {
    name: ['가마', 'Kiln'], cost: { stone: 15, resin: 5 }, hp: 200, grounded: true, station: 'kiln', near: 'bench', fire: true, boxes: [[0, 0.9, 0, 1.6, 1.8, 1.6]],
    build: () => new Shape().ball(1, 0xa8644a, { at: [0, 0.6, 0], size: [0.95, 1, 0.95], jitter: 0.08, seg: 10, rings: 6 }).cyl(0.34, 0.24, 0.8, 8, 0x8b4f3d, { at: [0, 1.35, 0], cap: 0xff7a2a }).box(0.62, 0.55, 0.3, STONE, { at: [0, 0.32, 0.86] }).box(0.4, 0.36, 0.06, 0xff7a2a, { at: [0, 0.3, 1.02], glow: 3 }),
  },
  bed: {
    name: ['침상', 'Bed'], cost: { wood: 6, tuft: 3 }, hp: 80, grounded: true, use: 'bed', boxes: [[0, 0.2, 0, 1, 0.4, 2]],
    build: () => new Shape().box(1, 0.24, 2, PLANK_DARK, { at: [0, 0.15, 0] }).box(0.9, 0.16, 1.9, 0xf4e6da, { at: [0, 0.33, 0] }).box(0.94, 0.1, 1.25, 0x2f7f86, { at: [0, 0.42, 0.32] }).box(0.6, 0.12, 0.3, 0xffffff, { at: [0, 0.46, -0.7] }).box(1, 0.7, 0.1, PLANK_DARK, { at: [0, 0.4, -1] }),
  },
  chest: {
    name: ['궤짝', 'Chest'], cost: { wood: 8 }, hp: 100, grounded: true, use: 'chest', boxes: [[0, 0.35, 0, 1.1, 0.7, 0.65]],
    build: () => new Shape().box(1.1, 0.46, 0.65, PLANK, { at: [0, 0.23, 0] }).cyl(0.33, 0.33, 1.1, 8, 0x2f7f86, { at: [0.55, 0.44, 0], rot: [0, 0, 1.57] }).box(0.18, 0.2, 0.06, BRASS, { at: [0, 0.44, 0.34] }),
  },
  lantern: {
    name: ['등대 등롱', 'Lantern post'], cost: { wood: 3, resin: 3 }, hp: 80, grounded: true, lamp: true, boxes: [[0, 1.2, 0, 0.25, 2.4, 0.25]],
    build: () => new Shape().cyl(0.09, 0.06, 2.3, 6, PLANK_DARK).box(0.6, 0.07, 0.07, PLANK_DARK, { at: [0.25, 2.25, 0] }).cyl(0.13, 0.2, 0.2, 7, 0xffc267, { at: [0.45, 1.75, 0], glow: 2.4 }).cyl(0.2, 0.12, 0.18, 7, 0xffc267, { at: [0.45, 1.95, 0], glow: 2.4 }).cyl(0.17, 0.04, 0.1, 7, BRASS, { at: [0.45, 2.12, 0] }),
  },
};
