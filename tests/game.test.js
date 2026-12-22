import assert from 'node:assert/strict';
import { test } from 'node:test';
import { ITEMS, STATIONS } from '../src/content/items.js';
import { PIECES } from '../src/content/pieces.js';
import { PROPS, SPAWNS } from '../src/content/props.js';
import { CREATURES } from '../src/content/creatures.js';
import { Building } from '../src/game/building.js';
import { Inventory } from '../src/game/inventory.js';
import { Terrain } from '../src/world/terrain.js';

const flat = () => new Building(() => 0);
const pair = (n, where) => assert.ok(Array.isArray(n) && n.length === 2 && n.every((s) => s), `${where}: name must be [ko, en]`);
const knownItems = (table, where) => { for (const id of Object.keys(table || {})) assert.ok(ITEMS[id], `${where}: unknown item "${id}"`); };

test('content: every reference resolves and every model builds', () => {
  for (const [id, d] of Object.entries(ITEMS)) {
    pair(d.name, id); assert.ok(d.icon, id); knownItems(d.recipe, id);
    if (d.station) assert.ok(STATIONS[d.station], id);
    assert.ok(d.build().build().every(Number.isFinite), id);
  }
  for (const [id, d] of Object.entries(PIECES)) { pair(d.name, id); knownItems(d.cost, id); assert.ok(d.boxes.length, id); assert.ok(d.build().build().every(Number.isFinite), id); }
  for (const [id, d] of Object.entries(PROPS)) { pair(d.name, id); knownItems(d.drops, id); knownItems(d.gather, id); assert.ok(d.build().build().every(Number.isFinite), id); }
  for (const [id, d] of Object.entries(CREATURES)) { pair(d.name, id); knownItems(d.drops, id); const parts = d.build((s) => s.build()); for (const k of Object.keys(d.pose({ move: 1, gait: 1, wind: 0.5, strike: 0, seed: 1 }, 1))) assert.ok(parts[k], `${id}: pose names unknown part ${k}`); }
  for (const list of Object.values(SPAWNS)) for (const [type] of list) assert.ok(PROPS[type], type);
});

test('progression: every recipe and the boss chime are reachable from bare hands', () => {
  const have = new Set(), stations = new Set(), tools = {};
  for (let pass = 0; pass < 12; pass++) {
    for (const list of Object.values(SPAWNS)) for (const [type] of list) {
      const d = PROPS[type];
      if (d.gather) Object.keys(d.gather).forEach((i) => have.add(i));
      if (d.drops && (tools[d.tool] ?? -1) >= d.tier) Object.keys(d.drops).forEach((i) => have.add(i));
    }
    if (have.has('club')) Object.values(CREATURES).filter((c) => c.spawn).forEach((c) => Object.keys(c.drops).forEach((i) => have.add(i)));
    for (const [id, d] of Object.entries(ITEMS)) if (d.recipe && Object.keys(d.recipe).every((i) => have.has(i)) && (!d.station || stations.has(d.station))) { have.add(id); if (d.tool) tools[d.tool.kind] = Math.max(tools[d.tool.kind] ?? -1, d.tool.tier); }
    if (have.has('hammer')) for (const d of Object.values(PIECES)) if (d.station && Object.keys(d.cost).every((i) => have.has(i))) stations.add(d.station);
  }
  for (const [id, d] of Object.entries(ITEMS)) if (d.recipe) assert.ok(have.has(id), `cannot obtain ${id}`);
});

test('inventory: stacks, pays exactly, and refuses crafts that do not fit', () => {
  const inv = new Inventory(3);
  assert.equal(inv.add('wood', 60), 0);
  assert.deepEqual(inv.slots.map((s) => s?.n), [50, 10, undefined]);
  assert.equal(inv.craft('club'), true);
  assert.equal(inv.count('wood'), 55);
  assert.equal(inv.craft('club'), true); // paying empties a slot, which makes room
  assert.equal(inv.craft('club'), false);
  assert.equal(inv.count('wood'), 50);
});

test('building: floating pieces are rejected, unsupported pieces collapse', () => {
  const b = flat();
  assert.ok(b.place('floor', [0, 6, 0], 0).fell);
  const wall = b.place('wall', [0, 0, 0], 0).piece, floor = b.place('floor', [0, 2, 1], 0).piece;
  assert.ok(floor.support < wall.support);
  assert.deepEqual(b.remove(wall), [floor]);
  assert.equal(b.list.length, 0);
});

test('building: overhangs run out of support', () => {
  const b = flat();
  b.place('wall', [0, 0, 0], 0);
  let n = 0;
  while (n < 50 && b.place('floor', [0, 2, 1 + n * 2], 0).piece) n++;
  assert.ok(n >= 3 && n < 12, `overhang ${n}`);
});

test('building: snapping lines a wall up with a floor edge', () => {
  const b = flat();
  b.place('floor', [0, 0, 0], 0);
  const p = b.snap('wall', [0.3, 0.1, 1.2], 0);
  assert.ok(Math.abs(p[0]) < 1e-6 && Math.abs(p[1]) < 1e-6 && Math.abs(p[2] - 1) < 1e-6, String(p));
});

test('building: walls block, floors carry, stairs climb, open doors let you through', () => {
  const b = flat(); b.place('wall', [0, 0, 0], 0);
  const pos = [0, 0, 0.2]; b.collide(pos, 0.35, 1.75);
  assert.ok(pos[2] >= 0.43);
  const f = flat(); f.place('floor', [0, 0.1, 0], 0);
  assert.ok(Math.abs(f.collide([0, 0.1, 0], 0.35, 1.75).floor - 0.1) < 1e-6);
  const s = flat(); s.place('stairs', [0, 0, 0], 0);
  assert.ok(s.collide([0, 1, 0], 0.35, 1.75).floor > 1);
  const d = flat(), door = d.place('door', [0, 0, 0], 0).piece, walk = () => { const q = [0, 0, 0.1]; d.collide(q, 0.35, 1.75); return Math.hypot(q[0], q[2] - 0.1); };
  assert.ok(walk() > 0.1); door.open = true; assert.ok(walk() < 1e-6);
});

test('terrain: deterministic, dry spawn, reachable ring, all biomes, mesh matches heights', () => {
  for (const seed of [20261, 7, 1234]) {
    const a = new Terrain(seed), b = new Terrain(seed);
    assert.equal(a.height(123, -45), b.height(123, -45));
    assert.ok(a.groundAt(0, 0) > 1.5); assert.ok(a.ring[1] >= 4);
    assert.ok(Math.abs(a.groundAt(10, 20) - a.height(10, 20)) < 1e-4);
  }
  const t = new Terrain(20261), seen = {};
  for (let x = -400; x <= 400; x += 16) for (let z = -400; z <= 400; z += 16) seen[t.biome(x, z)] = (seen[t.biome(x, z)] || 0) + 1;
  for (const k of ['shore', 'meadow', 'amberwood', 'highland']) assert.ok(seen[k] > 20, `${k}: ${seen[k]}`);
});
