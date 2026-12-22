// Golden values from the JS prototype, proving that both versions generate the same world.
//   node native/tools/export-golden.mjs
import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { Terrain } from '../../src/world/terrain.js';

const golden = [20261, 7].map((seed) => {
  const t = new Terrain(seed), points = [];
  for (let i = 0; i < 120; i++) { const x = Math.round(Math.sin(i * 2.4) * i * 4) + 0.5, z = Math.round(Math.cos(i * 2.4) * i * 4) + 0.25; points.push([x, z, t.groundAt(x, z), t.biome(x, z)]); }
  return { seed, ring: t.ring, points, props: [[0, 0], [1, 0], [-2, 1], [3, -3]].map(([cx, cz]) => ({ cx, cz, list: t.props(cx, cz).map((p) => [p.type, p.pos[0], p.pos[2], p.scale]) })) };
});
writeFileSync(fileURLToPath(new URL('../core/tests/golden.json', import.meta.url)), JSON.stringify(golden));
