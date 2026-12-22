// Every item and its recipe. Adding an entry here is enough for it to exist in game.
//   recipe + station: how it is crafted (no station = by hand); yields = amount per craft
//   food:   {hp, stamina, heal, time}      weapon: {damage, speed, reach, stamina, kind}
//   tool:   {kind:'axe'|'pick', tier}      damage dealt to props = weapon.damage
import { Shape } from '../engine/mesh.js';

const WOOD = 0xa87c55, STONE = 0x8b87a0, GLASS = 0x62ece2, CORD = 0xe5d6a0, BRASS = 0xe3a548;
// Held items are modelled along +Y with the grip at the origin.
const haft = (len) => new Shape().cyl(0.035, 0.03, len, 6, WOOD, { at: [0, -0.25, 0] });
const lump = (color, o = {}) => new Shape().ball(0.16, color, { at: [0, 0.16, 0], ...o });

export const ITEMS = {
  wood: { name: ['나무', 'Wood'], icon: '🪵', stack: 50, build: () => new Shape().cyl(0.1, 0.1, 0.6, 7, WOOD, { at: [-0.3, 0.12, 0], rot: [0, 0, -1.57], cap: 0xe6c79a }) },
  stone: { name: ['돌', 'Stone'], icon: '🪨', stack: 50, build: () => lump(STONE) },
  flint: { name: ['부싯돌', 'Flint'], icon: '🔪', stack: 50, build: () => lump(0x3d4250, { size: [1.3, 0.6, 0.9], jitter: 0.3 }) },
  fibre: { name: ['밧줄풀 섬유', 'Rope fibre'], icon: '🌾', stack: 50, build: () => lump(CORD, { size: [1, 0.6, 1] }) },
  resin: { name: ['호박 수지', 'Amber resin'], icon: '🟠', stack: 50, build: () => lump(0xffa030, { glow: 0.5 }) },
  tuft: { name: ['솜방울 털', 'Wooldrop tuft'], icon: '☁️', stack: 50, build: () => lump(0xf4e6da) },
  skyglass: { name: ['하늘유리 조각', 'Skyglass shard'], icon: '💎', stack: 50, build: () => new Shape().cyl(0.1, 0, 0.4, 5, GLASS, { glow: 0.8 }) },
  skysteel: { name: ['하늘강철', 'Skysteel'], icon: '🧊', stack: 30, recipe: { skyglass: 2, resin: 1 }, station: 'kiln', build: () => new Shape().box(0.4, 0.12, 0.2, GLASS, { at: [0, 0.1, 0], taper: 0.8, glow: 0.25 }) },

  berry: { name: ['불씨열매', 'Emberberry'], icon: '🍒', stack: 20, food: { hp: 12, stamina: 22, heal: 1, time: 420 }, build: () => lump(0xff5a3c, { glow: 0.3 }) },
  mooncap: { name: ['달갓버섯', 'Mooncap'], icon: '🍄', stack: 20, food: { hp: 16, stamina: 16, heal: 1, time: 480 }, build: () => new Shape().cyl(0.05, 0.04, 0.2, 5, 0xe9e4f5).cyl(0.17, 0.02, 0.13, 7, 0x8ea2ff, { at: [0, 0.18, 0], glow: 0.6 }) },
  meat: { name: ['생고기', 'Raw meat'], icon: '🥩', stack: 20, build: () => lump(0xd9565a, { size: [1.2, 0.6, 0.9] }) },
  roast: { name: ['구운 고기', 'Roast'], icon: '🍖', stack: 20, recipe: { meat: 1 }, station: 'hearth', food: { hp: 36, stamina: 14, heal: 2, time: 720 }, build: () => lump(0x9b5a34, { size: [1.2, 0.7, 0.9] }) },
  stew: { name: ['등지기 스튜', "Keeper's stew"], icon: '🍲', stack: 10, recipe: { meat: 1, mooncap: 2, berry: 2 }, station: 'hearth', food: { hp: 48, stamina: 40, heal: 3, time: 900 }, build: () => new Shape().cyl(0.12, 0.2, 0.16, 8, WOOD, { cap: 0xd97a3a }) },

  hammer: { name: ['건축 망치', 'Builder hammer'], icon: '🔨', recipe: { wood: 3, stone: 2 }, equip: 'hand', builder: true, build: () => haft(0.75).box(0.17, 0.17, 0.36, STONE, { at: [0, 0.45, 0] }) },
  club: { name: ['몽둥이', 'Club'], icon: '🏏', recipe: { wood: 5 }, equip: 'hand', weapon: { damage: 12, speed: 1, reach: 2.3, stamina: 9, knock: 1.4 }, build: () => new Shape().cyl(0.035, 0.1, 0.95, 7, WOOD, { at: [0, -0.2, 0] }) },
  axe: { name: ['돌도끼', 'Stone axe'], icon: '🪓', recipe: { wood: 4, stone: 3 }, equip: 'hand', tool: { kind: 'axe', tier: 0 }, weapon: { damage: 14, speed: 0.95, reach: 2.3, stamina: 10 }, build: () => {
    const s = new Shape().cyl(0.024, 0.019, 1.0, 10, 0x8f6544, { at: [0, -0.28, 0], vary: 0.08 }).ball(0.032, 0x7a5238, { at: [0, -0.28, 0], rings: 6, seg: 10, jitter: 0 });
    for (let i = 0; i < 5; i++) s.cyl(0.027, 0.027, 0.03, 10, i % 2 ? 0x4a3029 : 0x5b3a2c, { at: [0, -0.2 + i * 0.034, 0], vary: 0 }); // leather grip
    s.ball(0.075, 0x85829a, { at: [0, 0.6, 0.02], size: [0.62, 0.85, 1.15], rings: 6, seg: 9, jitter: 0.1, seed: 4, vary: 0.2 }); // knapped head
    const back = [0.03, 0.555, 0.06], top = [0.03, 0.645, 0.06], tip = [0, 0.685, 0.185], heel = [0, 0.505, 0.17], flip = ([x, y, z]) => [-x, y, z], FACE = 0x9b98ae;
    s.quad(back, top, tip, heel, FACE).quad(flip(top), flip(back), heel, tip, FACE).quad(top, flip(top), tip, tip, FACE).quad(flip(back), back, heel, heel, FACE);
    for (let i = 0; i < 4; i++) s.cyl(0.04, 0.04, 0.014, 9, CORD, { at: [0, 0.535 + i * 0.038, 0.006], rot: [i % 2 ? 0.25 : -0.25, 0, 0], vary: 0.1 }); // lashing
    return s;
  } },
  pick: { name: ['부싯돌 곡괭이', 'Flint pick'], icon: '⛏️', recipe: { wood: 5, flint: 4, fibre: 2 }, station: 'bench', equip: 'hand', tool: { kind: 'pick', tier: 1 }, weapon: { damage: 15, speed: 0.85, reach: 2.4, stamina: 12 }, build: () => haft(1).cyl(0.07, 0, 0.42, 5, 0x3d4250, { at: [0, 0.65, 0], rot: [1.75, 0, 0] }).cyl(0.07, 0, 0.42, 5, 0x3d4250, { at: [0, 0.65, 0], rot: [-1.75, 0, 0] }) },
  spear: { name: ['부싯돌 창', 'Flint spear'], icon: '🔱', recipe: { wood: 5, flint: 4, fibre: 3 }, station: 'bench', equip: 'hand', weapon: { damage: 20, speed: 1.15, reach: 3.1, stamina: 9, thrust: true }, build: () => new Shape().cyl(0.03, 0.03, 1.8, 6, WOOD, { at: [0, -0.7, 0] }).cyl(0.07, 0, 0.36, 4, 0x3d4250, { at: [0, 1.08, 0] }) },
  bow: { name: ['버들활', 'Willow bow'], icon: '🏹', recipe: { wood: 8, fibre: 6, resin: 2 }, station: 'bench', equip: 'hand', weapon: { damage: 22, speed: 1, stamina: 8, ranged: 'arrow' }, build: () => new Shape().cyl(0.03, 0.02, 0.75, 5, WOOD, { rot: [-0.35, 0, 0] }).cyl(0.02, 0.03, 0.75, 5, WOOD, { at: [0, -0.7, -0.26], rot: [0.35, 0, 0] }).cyl(0.008, 0.008, 1.4, 3, CORD, { at: [0, -0.7, -0.26] }) },
  arrow: { name: ['화살', 'Arrow'], icon: '➶', stack: 100, recipe: { wood: 4, flint: 1 }, yields: 12, build: () => new Shape().cyl(0.015, 0.015, 0.7, 4, WOOD).cyl(0.035, 0, 0.12, 4, 0x3d4250, { at: [0, 0.7, 0] }).box(0.09, 0.14, 0.01, 0xff7a5a, { at: [0, 0.07, 0] }) },
  buckler: { name: ['우산나무 방패', 'Umbrella buckler'], icon: '🛡️', recipe: { wood: 8, resin: 3, fibre: 2 }, station: 'bench', equip: 'off', block: 24, build: () => new Shape().cyl(0.42, 0.36, 0.08, 9, 0xd9643c, { rot: [1.57, 0, 0], cap: 0xf0954a }).ball(0.12, BRASS, { at: [0, 0, 0.1] }) },
  skyaxe: { name: ['하늘강철 도끼', 'Skysteel axe'], icon: '🪓', recipe: { wood: 5, skysteel: 4, tuft: 2 }, station: 'bench', equip: 'hand', tool: { kind: 'axe', tier: 1 }, weapon: { damage: 32, speed: 1, reach: 2.5, stamina: 10 }, build: () => haft(1.05).box(0.06, 0.3, 0.44, GLASS, { at: [0, 0.62, 0.16], rot: [1.57, 0, 0], taper: 1.7, glow: 0.35 }) },
  skyblade: { name: ['하늘강철 검', 'Skysteel blade'], icon: '🗡️', recipe: { wood: 2, skysteel: 5, tuft: 2 }, station: 'bench', equip: 'hand', weapon: { damage: 38, speed: 1.3, reach: 2.7, stamina: 9 }, build: () => new Shape().cyl(0.035, 0.035, 0.28, 6, 0x5a3f38, { at: [0, -0.14, 0] }).box(0.3, 0.06, 0.09, BRASS, { at: [0, 0.16, 0] }).box(0.12, 0.95, 0.035, GLASS, { at: [0, 0.66, 0], taper: 0.45, glow: 0.4 }) },
  chime: { name: ['부름의 풍경', 'Calling chime'], icon: '🎐', stack: 5, recipe: { skysteel: 2, resin: 3, tuft: 2 }, station: 'bench', desc: ['울림의 고리 중앙에서 울리면 무언가 깨어난다.', 'Ring it at the Tolling Ring. Something will wake.'], build: () => new Shape().cyl(0.16, 0.04, 0.2, 7, BRASS, { at: [0, 0.15, 0] }).box(0.03, 0.2, 0.08, GLASS, { glow: 0.6 }) },
  glider: { name: ['종지기의 날개천', "Toller's sail"], icon: '🪁', desc: ['공중에서 스페이스를 누르고 있으면 활공한다.', 'Hold Space in the air to glide.'], stack: 1, build: () => {
    // Two swept cloth wings over a brass spar, drawn from both sides.
    const s = new Shape().cyl(0.012, 0.012, 0.7, 5, BRASS, { at: [0, 0.3, -0.3], rot: [1.57, 0, 0] });
    for (const x of [-1, 1]) for (let i = 0; i < 3; i++) {
      const a = [0, 0.3, 0.3], n = (k) => [x * (0.22 + k * 0.14), 0.24 - k * 0.05, 0.3 - k * 0.24], b = n(i), c = n(i + 1), color = i % 2 ? 0xfbead0 : 0xee6b45;
      const tail = [0, 0.27, -0.3], [p, q, r] = i === 2 ? [a, c, tail] : [a, b, c];
      s.tri(p, q, r, color).tri(p, r, q, color);
      if (i === 2) s.tri(a, b, c, color).tri(a, c, b, color);
    }
    return s;
  } },
};

export const STATIONS = { bench: ['작업대', 'Workbench'], kiln: ['가마', 'Kiln'], hearth: ['화덕', 'Hearth'] };
