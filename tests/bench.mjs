// Same measurement as `openheim --bench`: node tools/drive.mjs tests/bench.mjs
export default async function bench({ eval: ev }) {
  console.log(await ev(async () => {
    const g = window.openheim, gl = g.renderer.gl, ext = gl.getExtension('WEBGL_debug_renderer_info'), px = new Uint8Array(4), times = [];
    window.requestAnimationFrame = () => 0; // stop the normal loop
    await new Promise((r) => setTimeout(r, 200));
    const t0 = performance.now(); g.world.chunks.clear(); g.world.grass.clear(); g.world.terrain.cache.clear(); g.world.terrain.propCache.clear();
    while (g.world.update(0, g.player.pos, 50) > 0); const load = performance.now() - t0;
    g.day = 0.36; g.input.down.add('KeyW'); g.creatures.update = () => {};
    for (let i = 0; i < 660; i++) { const t = performance.now(); g.update(1 / 60); g.draw(); const cpu = performance.now() - t; gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px); if (i >= 60) times.push([performance.now() - t, cpu]); }
    const mean = (k) => (times.reduce((s, t) => s + t[k], 0) / times.length).toFixed(2); times.sort((a, b) => a[0] - b[0]);
    return `${gl.getParameter(ext.UNMASKED_RENDERER_WEBGL)} load=${load.toFixed(0)}ms frame=${mean(0)}ms p99=${times[594][0].toFixed(2)}ms cpu=${mean(1)}ms tris=${(g.renderer.stats.tris / 1000) | 0}k`;
  }));
}
