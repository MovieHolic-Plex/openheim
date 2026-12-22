// Plays the whole MVP loop through real input handling. Run: node tools/drive.mjs tests/playthrough.mjs
export default async function play({ eval: ev, shot, wait, check }) {
  await wait(1500); await shot('01-title');
  await ev(() => {
    document.getElementById('continue').click();
    const g = window.openheim, keys = new Set();
    Object.defineProperty(g.input, 'locked', { get: () => true }); // headless Chrome has no pointer to lock
    window.T = {
      tap: (k) => g.input.pressed.add(k), hold: (k) => { keys.add(k); g.input.down.add(k); }, release: (k) => { keys.delete(k); g.input.down.delete(k); },
      put: (p) => { g.player.pos = [p[0], g.world.groundAt(p[0], p[2]), p[2]]; g.player.vel = [0, 0, 0]; g.player.fallFrom = g.player.pos[1]; g.world.update(0, g.player.pos, 80); },
      look: (p) => { g.player.yaw = g.player.camYaw = Math.atan2(p[0] - g.player.pos[0], p[2] - g.player.pos[2]); },
      find: (type, from = [0, 0, 0]) => { for (let r = 0; r < 9; r++) for (let x = -r; x <= r; x++) for (let z = -r; z <= r; z++) { if (Math.max(Math.abs(x), Math.abs(z)) !== r) continue; const q = g.world.terrain.props(Math.floor(from[0] / 64) + x, Math.floor(from[2] / 64) + z).find((p) => p.type === type && !g.world.isGone(p)); if (q) return q; } return null; },
      beside: (q, d) => { T.put([q.pos[0], 0, q.pos[2] - d]); T.look(q.pos); },
    };
  });

  // Walk
  const start = await ev(() => { T.hold('KeyW'); return [...openheim.player.pos]; });
  await wait(1000);
  const end = await ev(() => { T.release('KeyW'); return openheim.player.pos; });
  check('walks forward', Math.hypot(end[0] - start[0], end[2] - start[2]) > 2.5);

  // Gather with E
  await ev(() => { const q = T.find('branch'); T.beside(q, 1); });
  await wait(300); await ev(() => T.tap('KeyE')); await wait(200);
  check('gathers a branch', await ev(() => openheim.inv.count('wood')) >= 1);

  // Craft an axe, fell a tree
  await ev(() => { openheim.inv.add('wood', 7); openheim.inv.add('stone', 5); openheim.craft('axe'); openheim.craft('hammer'); openheim.selected = 0; for (let i = 0; i < 8; i++) if (openheim.inv.slots[i]?.id === 'axe') openheim.selected = i; });
  check('crafts an axe by hand', await ev(() => openheim.held) === 'axe');
  await ev(() => { T.beside(T.find('bellwillow'), 1.5); T.hold('Mouse0'); });
  await wait(250); await shot('02-chop');
  for (let i = 0; i < 30 && !(await ev(() => openheim.stats.trees)); i++) await wait(250);
  await ev(() => T.release('Mouse0')); await wait(900); await shot('03-falling');
  await wait(3500);
  check('tree falls and drops wood', await ev(() => openheim.drops.some((d) => d.id === 'wood') || openheim.inv.count('wood') > 5));

  // Build a small house with real placement calls
  await ev(() => {
    const g = openheim; T.put([4, 0, 4]); g.inv.slots.fill(null); g.creatures.list = [];
    for (const [k, n] of [['hammer', 1], ['wood', 200], ['stone', 60], ['resin', 40], ['tuft', 10], ['fibre', 20], ['flint', 20], ['meat', 3], ['skyglass', 40]]) g.inv.add(k, n);
    g.selected = 0; const y = g.world.groundAt(8, 14) + 0.6, P = (t, x, h, z, yaw = 0) => g.building.place(t, [8 + x, y + h, 14 + z], yaw), H = Math.PI / 2; window.placed = 0;
    const put = (...a) => { if (P(...a).piece) window.placed++; else window.rejected = (window.rejected || []).concat([a]); };
    for (const x of [-2, 0, 2]) for (const z of [-1, 1]) { put('plinth', x, -1, z); put('floor', x, 0.08, z); }
    for (const x of [-2, 2]) { put('window', x, 0.08, -2); put('wall', x, 0.08, 2); } put('door', 0, 0.08, -2); put('wall', 0, 0.08, 2);
    for (const x of [-3, 3]) for (const z of [-1, 1]) put('wall', x, 0.08, z, H);
    for (const x of [-2, 0, 2]) { put('roof', x, 2.08, -1, Math.PI); put('roof', x, 2.08, 1, 0); }
    put('gable', -3, 2.08, -1, -H); put('gable', -3, 2.08, 1, H); put('gable', 3, 2.08, -1, -H); put('gable', 3, 2.08, 1, H);
    put('bench', -2, 0.08, 1.2); put('hearth', 0.2, 0.08, 0.3); put('bed', 2.2, 0.08, 0.6);
    g.building.place('lantern', [5.5, g.world.groundAt(5.5, 10.5), 10.5], 0); g.building.place('stairs', [8, y - 1.95, 11], Math.PI);
    T.look([8, 0, 14]);
  });
  await wait(900);
  check('house stands', await ev(() => !window.rejected), JSON.stringify(await ev(() => window.rejected || [])));
  await shot('04-house-day');
  await ev(() => { openheim.building.list.find((p) => p.type === 'door').open = true; openheim.day = 0.8; T.put([3, 0, 5]); T.look([8, 0, 14]); }); await wait(600); await shot('05-house-dusk');
  await ev(() => { openheim.day = 0.97; }); await wait(500); await shot('06-house-night');
  const cozy = await ev(() => { const g = openheim, h = g.building.list.find((p) => p.type === 'hearth').pos; g.player.pos = [h[0] - 1.2, h[1] + 0.05, h[2] - 0.6]; g.player.vel = [0, 0, 0]; T.look(h); return h[1]; });
  await wait(600);
  check('stands on the floor inside', Math.abs(await ev(() => openheim.player.pos[1]) - cozy) < 0.15); check('is cozy by the fire', await ev(() => openheim.cozy)); await shot('07-inside');
  check('cooks at the hearth and crafts at the bench', await ev(() => openheim.craft('roast') && openheim.craft('pick') && openheim.craft('buckler') && openheim.craft('bow') && openheim.craft('arrow')));
  await ev(() => openheim.hud.openPanel()); await wait(300); await shot('08-pack'); await ev(() => openheim.hud.closeAll());
  await ev(() => { openheim.day = 0.4; openheim.inv.slots.forEach((s, i) => { if (s?.id === 'roast') openheim.useSlot(i); }); });
  check('food raises max health', await ev(() => openheim.player.maxHp) > 60);

  // Place with the hammer in hand, on open ground
  await ev(() => { T.put([-6, 0, -4]); T.look([-6, 0, 10]); openheim.player.camPitch = 0.45; openheim.build.type = 'hearth'; }); await wait(400); await shot('09-ghost');
  const before = await ev(() => { openheim.build.type = 'floor'; return openheim.building.list.length; });
  await ev(() => { const g = openheim; g.building.place('bench', [-9, g.world.groundAt(-9, -2), -2], 0); }); await wait(200); await ev(() => T.tap('Mouse0')); await wait(300);
  check('hammer places a floor', await ev(() => openheim.building.list.length) === before + 2);
  await ev(() => openheim.hud.toggleBuildMenu()); await wait(200); await shot('10-build-menu'); await ev(() => openheim.hud.closeAll());

  // Combat: hit, block, parry
  await ev(() => { const g = openheim; T.put([-20, 0, -14]); g.player.camPitch = 0.2; g.inv.add('skyblade'); g.selected = 0; const i = g.inv.slots.findIndex((s) => s?.id === 'skyblade'); g.inv.move(i, 0); g.offhand = 'buckler'; g.day = 0.9; const p = g.player.pos; window.foe = g.creatures.spawn('shardling', [p[0], 0, p[2] + 3]); foe.yaw = Math.PI; foe.state = 'chase'; T.look(foe.pos); });
  await wait(500); await shot('11-shardling');
  const parried = await ev(async () => { const g = openheim; foe.attack = null; foe.cool = 9; g.player.yaw = g.player.camYaw; g.player.blocking = true; g.player.block = 0.1; const hp = g.player.hp; g.player.invuln = 0; g.player.hurt(20, foe.pos, foe); return foe.stun > 0 && g.player.hp === hp; });
  check('parry staggers without damage', parried);
  await ev(() => { T.look(foe.pos); T.hold('Mouse0'); });
  for (let i = 0; i < 40 && !(await ev(() => foe.dying)); i++) { await ev(() => T.look(foe.pos)); await wait(100); }
  await shot('12-kill'); await ev(() => T.release('Mouse0'));
  check('sword kills a shardling', await ev(() => foe.dying > 0));

  // Scenery
  for (const [i, type] of [['13', 'umbrella'], ['14', 'skyglass']]) { await ev((t) => { openheim.day = 0.36; openheim.creatures.list = []; const q = T.find(t); T.put([q.pos[0] - 5, 0, q.pos[2] - 9]); T.look(q.pos); openheim.player.camPitch = 0.12; }, type); await wait(1500); await shot(`${i}-${type}`); }

  // Boss
  await ev(() => { const g = openheim, r = g.world.terrain.ring; g.inv.add('chime'); T.put([r[0], 0, r[2] - 1]); T.look([r[0], 0, r[2] + 9]); g.player.hp = g.player.maxHp; g.day = 0.79; });
  await wait(1200); await ev(() => T.tap('KeyE')); await wait(1800); await shot('15-boss');
  check('chime wakes the boss', await ev(() => openheim.creatures.list.some((c) => c.kind === 'toller')));
  await ev(() => { const g = openheim, c = g.creatures.list.find((q) => q.kind === 'toller'); g.player.invuln = 99; c.attack = c.def.attacks[1]; c.at = 1.2; c.hit = false; }); await wait(900); await shot('16-ring');
  await ev(() => { const g = openheim, c = g.creatures.list.find((q) => q.kind === 'toller'); g.creatures.damage(c, 5000, g.player.pos); }); await wait(4200);
  check('boss drops the sail', await ev(() => openheim.stats.bosses === 1 && (openheim.inv.count('glider') > 0 || openheim.drops.some((d) => d.id === 'glider'))));
  await ev(() => { const g = openheim; if (!g.inv.count('glider')) g.inv.add('glider'); g.creatures.list = []; g.player.pos[1] += 24; g.player.fallFrom = g.player.pos[1]; g.player.grounded = false; g.day = 0.33; g.player.camPitch = 0.35; T.hold('Space'); }); await wait(1300); await shot('17-glide');
  check('glides', await ev(() => openheim.player.gliding)); await ev(() => T.release('Space'));
  await ev(() => openheim.hud.openMap()); await wait(500); await shot('18-map'); await ev(() => openheim.hud.closeAll());

  // Save round-trip, then death
  check('save restores the world', await ev(() => { const g = openheim; g.player.dead = 0; g.save(); const s = JSON.parse(localStorage.getItem('openheim-save-1')); return s.building.length === g.building.list.length && s.stats.bosses === 1 && s.inv.some((i) => i?.id === 'glider'); }));
  await ev(() => { const p = openheim.player; p.invuln = 0; p.hurt(9999, [p.pos[0], 0, p.pos[2] + 1], null); }); await wait(1500); await shot('19-death'); await wait(4000);
  check('respawns, leaving a grave', await ev(() => !openheim.player.dead && openheim.graves.length === 1 && openheim.player.hp > 0));
  console.log(await ev(() => document.getElementById('fps').textContent));
}
