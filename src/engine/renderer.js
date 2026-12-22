// WebGL2 renderer: instanced meshes, one sun shadow map, point lights, water, particles, HDR + bloom.
import { STRIDE } from './mesh.js';
import { add, cross, dist, dot, mat, norm, scale, sub } from './math.js';
import { shaders } from './shaders.js';

const WHITE = [1, 1, 1, 1];
const SHADOW_SIZE = 2048, SHADOW_RANGE = 62, MAX_LIGHTS = 12, INSTANCE_FLOATS = 20;

export class Renderer {
  constructor(canvas) {
    const gl = canvas.getContext('webgl2', { antialias: false, powerPreference: 'high-performance' });
    if (!gl) throw new Error('WebGL2 is not available in this browser.');
    this.gl = gl; this.canvas = canvas; this.quality = 1;
    this.hdr = !!gl.getExtension('EXT_color_buffer_float');
    this.programs = Object.fromEntries(Object.entries(shaders).map(([k, [v, f]]) => [k, this.#program(k, v, f)]));
    this.emptyVao = gl.createVertexArray();
    this.queue = new Map(); this.ghosts = new Map(); this.water = new Map(); this.particles = []; this.lights = [];
    this.stats = { draws: 0, tris: 0 };
    this.#initShadow(); this.#initParticles();
  }

  #program(name, vs, fs) {
    const gl = this.gl, p = gl.createProgram();
    for (const [type, src] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) {
      const s = gl.createShader(type); gl.shaderSource(s, src); gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(`shader ${name}: ${gl.getShaderInfoLog(s)}`);
      gl.attachShader(p, s);
    }
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(`link ${name}: ${gl.getProgramInfoLog(p)}`);
    const uniforms = {};
    for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i++) {
      const { name: n, type } = gl.getActiveUniform(p, i);
      uniforms[n.replace('[0]', '')] = { loc: gl.getUniformLocation(p, n), type };
    }
    return { p, uniforms };
  }

  #use(name, values) {
    const gl = this.gl, { p, uniforms } = this.programs[name];
    gl.useProgram(p);
    for (const [k, v] of Object.entries(values)) {
      const u = uniforms[k];
      if (!u) continue;
      if (u.type === gl.FLOAT_MAT4) gl.uniformMatrix4fv(u.loc, false, v);
      else if (u.type === gl.FLOAT_VEC4) gl.uniform4fv(u.loc, v);
      else if (u.type === gl.FLOAT_VEC3) gl.uniform3fv(u.loc, v);
      else if (u.type === gl.FLOAT_VEC2) gl.uniform2fv(u.loc, v);
      else if (u.type === gl.FLOAT) gl.uniform1f(u.loc, v);
      else gl.uniform1i(u.loc, v);
    }
  }

  /** Upload vertices from Shape.build(). Pass castShadow=false for things like grass. */
  mesh(data, { castShadow = true } = {}) {
    const gl = this.gl, vao = gl.createVertexArray(), vbo = gl.createBuffer(), ibo = gl.createBuffer();
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, vbo); gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    for (const [loc, n, off] of [[0, 3, 0], [1, 3, 3], [2, 3, 6], [3, 2, 9]]) {
      gl.enableVertexAttribArray(loc); gl.vertexAttribPointer(loc, n, gl.FLOAT, false, STRIDE * 4, off * 4);
    }
    gl.bindBuffer(gl.ARRAY_BUFFER, ibo);
    for (let i = 0; i < 5; i++) {
      gl.enableVertexAttribArray(4 + i); gl.vertexAttribPointer(4 + i, 4, gl.FLOAT, false, INSTANCE_FLOATS * 4, i * 16);
      gl.vertexAttribDivisor(4 + i, 1);
    }
    gl.bindVertexArray(null);
    const lo = [1e9, 1e9, 1e9], hi = [-1e9, -1e9, -1e9];
    for (let i = 0; i < data.length; i += STRIDE) for (let k = 0; k < 3; k++) {
      lo[k] = Math.min(lo[k], data[i + k]); hi[k] = Math.max(hi[k], data[i + k]);
    }
    const center = scale(add(lo, hi), 0.5);
    return { vao, vbo, ibo, count: data.length / STRIDE, center, radius: dist(hi, center), castShadow };
  }
  free(m) { const gl = this.gl; gl.deleteVertexArray(m.vao); gl.deleteBuffer(m.vbo); gl.deleteBuffer(m.ibo); }

  #push(map, mesh, matrix, tint) {
    let q = map.get(mesh);
    if (!q) map.set(mesh, q = []);
    q.push(matrix, tint);
  }
  draw(mesh, matrix, tint = WHITE) { this.#push(this.queue, mesh, matrix, tint); }
  /** Translucent draw, used for build previews. */
  drawGhost(mesh, matrix, tint) { this.#push(this.ghosts, mesh, matrix, tint); }
  drawWater(mesh, matrix) { this.#push(this.water, mesh, matrix, WHITE); }
  light(pos, radius, color) { this.lights.push({ pos, radius, color }); }
  /** Additive when a = 0, regular blending when a = 1. */
  particle(pos, size, r, g, b, a) { this.particles.push(pos[0], pos[1], pos[2], size, r, g, b, a); }

  #initShadow() {
    const gl = this.gl;
    this.shadowTex = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, this.shadowTex);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.DEPTH_COMPONENT24, SHADOW_SIZE, SHADOW_SIZE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE);
    this.#linearClamp();
    this.shadowFbo = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, this.shadowFbo);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, this.shadowTex, 0);
    gl.drawBuffers([gl.NONE]);
  }
  #linearClamp() {
    const gl = this.gl;
    for (const k of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, k, gl.LINEAR);
    for (const k of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, k, gl.CLAMP_TO_EDGE);
  }
  #initParticles() {
    const gl = this.gl;
    this.pVao = gl.createVertexArray(); gl.bindVertexArray(this.pVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    this.pBuf = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, this.pBuf);
    for (const [loc, off] of [[1, 0], [2, 16]]) {
      gl.enableVertexAttribArray(loc); gl.vertexAttribPointer(loc, 4, gl.FLOAT, false, 32, off); gl.vertexAttribDivisor(loc, 1);
    }
    gl.bindVertexArray(null);
  }
  #colorTarget(w, h) {
    const gl = this.gl, tex = gl.createTexture(), fbo = gl.createFramebuffer();
    gl.bindTexture(gl.TEXTURE_2D, tex); gl.texStorage2D(gl.TEXTURE_2D, 1, this.hdr ? gl.RGBA16F : gl.RGBA8, w, h);
    this.#linearClamp();
    gl.bindFramebuffer(gl.FRAMEBUFFER, fbo); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
    return { tex, fbo, w, h };
  }
  resize() {
    const gl = this.gl, dpr = Math.min(devicePixelRatio || 1, 1.5) * this.quality;
    const w = Math.max(8, Math.round(innerWidth * dpr)), h = Math.max(8, Math.round(innerHeight * dpr));
    if (this.w === w && this.h === h) return;
    this.canvas.width = this.w = w; this.canvas.height = this.h = h;
    for (const t of [this.scene, this.bloomA, this.bloomB]) if (t) { gl.deleteTexture(t.tex); gl.deleteFramebuffer(t.fbo); }
    if (this.ms) { gl.deleteFramebuffer(this.ms.fbo); gl.deleteRenderbuffer(this.ms.color); gl.deleteRenderbuffer(this.ms.depth); }
    this.scene = this.#colorTarget(w, h);
    this.bloomA = this.#colorTarget(w >> 2, h >> 2); this.bloomB = this.#colorTarget(w >> 2, h >> 2);
    const fbo = gl.createFramebuffer(), color = gl.createRenderbuffer(), depth = gl.createRenderbuffer();
    const samples = Math.min(4, gl.getParameter(gl.MAX_SAMPLES));
    gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
    for (const [rb, format, slot] of [[color, this.hdr ? gl.RGBA16F : gl.RGBA8, gl.COLOR_ATTACHMENT0], [depth, gl.DEPTH_COMPONENT24, gl.DEPTH_ATTACHMENT]]) {
      gl.bindRenderbuffer(gl.RENDERBUFFER, rb); gl.renderbufferStorageMultisample(gl.RENDERBUFFER, samples, format, w, h);
      gl.framebufferRenderbuffer(gl.FRAMEBUFFER, slot, gl.RENDERBUFFER, rb);
    }
    this.ms = { fbo, color, depth };
  }

  /** Draw every queued instance whose bounding sphere passes `visible`. */
  #flush(map, visible, shadowPass) {
    const gl = this.gl;
    for (const [mesh, q] of map) {
      if (shadowPass && !mesh.castShadow) continue;
      const out = new Float32Array((q.length / 2) * INSTANCE_FLOATS);
      let n = 0;
      for (let i = 0; i < q.length; i += 2) {
        const m = q[i], s = Math.max(Math.hypot(m[0], m[1], m[2]), Math.hypot(m[4], m[5], m[6]), Math.hypot(m[8], m[9], m[10]));
        if (!visible(mat.point(m, mesh.center), mesh.radius * s)) continue;
        out.set(m, n * INSTANCE_FLOATS); out.set(q[i + 1], n * INSTANCE_FLOATS + 16); n++;
      }
      if (!n) continue;
      gl.bindVertexArray(mesh.vao); gl.bindBuffer(gl.ARRAY_BUFFER, mesh.ibo);
      gl.bufferData(gl.ARRAY_BUFFER, out.subarray(0, n * INSTANCE_FLOATS), gl.STREAM_DRAW);
      gl.drawArraysInstanced(gl.TRIANGLES, 0, mesh.count, n);
      this.stats.draws++; this.stats.tris += (mesh.count / 3) * n;
    }
  }

  /**
   * @param cam {eye, target, fov}
   * @param env {sun, lightDir, sunCol, ambient, zenith, horizon, night, time, fog, hurt, focus}
   */
  render(cam, env) {
    const gl = this.gl;
    this.resize(); this.stats = { draws: 0, tris: 0 };
    const view = mat.lookAt(cam.eye, cam.target), aspect = this.w / this.h;
    const viewProj = this.viewProj = mat.mul(mat.perspective(cam.fov, aspect, 0.1, 900), view);

    // Shadow camera, snapped to texels so edges do not shimmer while walking.
    const L = env.lightDir, sx = norm(cross([0, 1, 0], L)), sy = cross(L, sx), texel = (2 * SHADOW_RANGE) / SHADOW_SIZE;
    const snap = (axis) => scale(axis, Math.round(dot(env.focus, axis) / texel) * texel);
    const center = add(add(snap(sx), snap(sy)), scale(L, dot(env.focus, L)));
    const shadowMat = mat.mul(mat.ortho(SHADOW_RANGE, 1, 300), mat.lookAt(add(center, scale(L, 150)), center));

    const lights = this.lights.sort((a, b) => dist(a.pos, env.focus) - dist(b.pos, env.focus)).slice(0, MAX_LIGHTS);
    const lightPos = new Float32Array(MAX_LIGHTS * 4), lightCol = new Float32Array(MAX_LIGHTS * 3);
    lights.forEach((l, i) => { lightPos.set([...l.pos, l.radius], i * 4); lightCol.set(l.color, i * 3); });
    const common = {
      uViewProj: viewProj, uShadowMat: shadowMat, uShadow: 0, uEye: cam.eye, uTime: env.time, uFog: env.fog,
      uSunDir: L, uTrueSun: env.sun, uSunCol: env.sunCol, uAmbient: env.ambient, uZenith: env.zenith, uHorizon: env.horizon, uNight: env.night,
      uLightCount: lights.length, uLightPos: lightPos, uLightCol: lightCol,
    };

    // 1. Sun shadows
    gl.enable(gl.DEPTH_TEST); gl.enable(gl.CULL_FACE); gl.disable(gl.BLEND); gl.depthMask(true); gl.depthFunc(gl.LESS);
    gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, null);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.shadowFbo); gl.viewport(0, 0, SHADOW_SIZE, SHADOW_SIZE); gl.clear(gl.DEPTH_BUFFER_BIT);
    gl.enable(gl.POLYGON_OFFSET_FILL); gl.polygonOffset(1.5, 2);
    this.#use('shadow', common);
    this.#flush(this.queue, (p, r) => {
      const d = sub(p, center);
      return Math.abs(dot(d, sx)) < SHADOW_RANGE + r && Math.abs(dot(d, sy)) < SHADOW_RANGE + r;
    }, true);
    gl.disable(gl.POLYGON_OFFSET_FILL);

    // 2. Opaque scene, then sky behind it
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.ms.fbo); gl.viewport(0, 0, this.w, this.h); gl.clear(gl.DEPTH_BUFFER_BIT | gl.COLOR_BUFFER_BIT);
    gl.bindTexture(gl.TEXTURE_2D, this.shadowTex);
    const ty = Math.tan(cam.fov / 2), tx = ty * aspect, kx = Math.hypot(1, tx), ky = Math.hypot(1, ty);
    const inView = (p, r) => {
      const [x, y, back] = mat.point(view, p), z = -back;
      return z > -r && Math.abs(x) - z * tx < r * kx && Math.abs(y) - z * ty < r * ky;
    };
    this.#use('main', common); this.#flush(this.queue, inView);
    gl.depthFunc(gl.LEQUAL); gl.disable(gl.CULL_FACE); gl.bindVertexArray(this.emptyVao);
    const invView = new Float32Array([view[0], view[4], view[8], 0, view[1], view[5], view[9], 0, view[2], view[6], view[10], 0, 0, 0, 0, 1]);
    this.#use('sky', { ...common, uInvView: invView, uProj: [tx, ty] }); gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.depthFunc(gl.LESS);

    // 3. Translucent things
    gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    this.#use('water', common); this.#flush(this.water, inView);
    gl.enable(gl.CULL_FACE); this.#use('main', common); this.#flush(this.ghosts, inView); gl.disable(gl.CULL_FACE);
    if (this.particles.length) {
      gl.depthMask(false); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      this.#use('particle', { uViewProj: viewProj, uRight: [view[0], view[4], view[8]], uUp: [view[1], view[5], view[9]] });
      gl.bindVertexArray(this.pVao); gl.bindBuffer(gl.ARRAY_BUFFER, this.pBuf);
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(this.particles), gl.STREAM_DRAW);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, this.particles.length / 8);
      gl.depthMask(true);
    }

    // 4. Resolve MSAA, bloom, tonemap
    gl.disable(gl.BLEND); gl.disable(gl.DEPTH_TEST);
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, this.ms.fbo); gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, this.scene.fbo);
    gl.blitFramebuffer(0, 0, this.w, this.h, 0, 0, this.w, this.h, gl.COLOR_BUFFER_BIT, gl.NEAREST);
    gl.bindVertexArray(this.emptyVao); gl.viewport(0, 0, this.bloomA.w, this.bloomA.h);
    const blur = (src, dst, dir, cut) => {
      gl.bindFramebuffer(gl.FRAMEBUFFER, dst.fbo); gl.bindTexture(gl.TEXTURE_2D, src.tex);
      this.#use('blur', { uTex: 0, uDir: dir, uCut: cut }); gl.drawArrays(gl.TRIANGLES, 0, 3);
    };
    const px = 1 / this.bloomA.w, py = 1 / this.bloomA.h;
    blur(this.scene, this.bloomA, [px, 0], 0.95); blur(this.bloomA, this.bloomB, [0, py], 0);
    blur(this.bloomB, this.bloomA, [px * 2, 0], 0); blur(this.bloomA, this.bloomB, [0, py * 2], 0);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.viewport(0, 0, this.w, this.h);
    gl.bindTexture(gl.TEXTURE_2D, this.scene.tex);
    gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, this.bloomB.tex); gl.activeTexture(gl.TEXTURE0);
    this.#use('final', { uTex: 0, uBloom: 1, uHurt: env.hurt || 0 }); gl.drawArrays(gl.TRIANGLES, 0, 3);

    this.queue.clear(); this.ghosts.clear(); this.water.clear(); this.particles.length = 0; this.lights.length = 0;
  }
}
