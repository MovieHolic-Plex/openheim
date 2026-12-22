struct Globals {
  view_proj: mat4x4f, shadow: mat4x4f, inv_view: mat4x4f,
  eye: vec4f,      // w = time
  light: vec4f,    // direction to sun or moon, w = night
  sun: vec4f,      // true sun direction, w = fog density
  sun_col: vec4f, ambient: vec4f,
  zenith: vec4f,   // w = tan(fov/2) * aspect
  horizon: vec4f,  // w = tan(fov/2)
  counts: vec4f,   // x = lights
  light_pos: array<vec4f, 12>, light_col: array<vec4f, 12>,
}
@group(0) @binding(0) var<uniform> g: Globals;
@group(1) @binding(0) var shadow_tex: texture_depth_2d;
@group(1) @binding(1) var shadow_smp: sampler_comparison;

struct VIn {
  @location(0) pos: vec3f, @location(1) normal: vec3f, @location(2) color: vec3f, @location(3) extra: vec3f,
  @location(4) m0: vec4f, @location(5) m1: vec4f, @location(6) m2: vec4f, @location(7) m3: vec4f, @location(8) tint: vec4f,
}
struct VOut { @builtin(position) clip: vec4f, @location(0) world: vec3f, @location(1) normal: vec3f, @location(2) color: vec3f, @location(3) glow: f32, @location(4) local: vec3f, @location(5) @interpolate(flat) surface: f32 }

fn hash(q: vec2f) -> f32 { var p = fract(q * vec2f(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
fn vnoise(p: vec2f) -> f32 {
  let i = floor(p); var f = fract(p); f = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2f(1.0, 0.0)), f.x), mix(hash(i + vec2f(0.0, 1.0)), hash(i + vec2f(1.0, 1.0)), f.x), f.y);
}
// Gradient noise in 0..1: rounder than vnoise, without its grid creases.
fn slope_at(i: vec2f, f: vec2f) -> f32 { let a = hash(i) * 6.2832; return dot(vec2f(cos(a), sin(a)), f); }
fn gnoise(p: vec2f) -> f32 {
  let i = floor(p); let f = fract(p); let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
  return 0.5 + 0.75 * mix(mix(slope_at(i, f), slope_at(i + vec2f(1.0, 0.0), f - vec2f(1.0, 0.0)), u.x), mix(slope_at(i + vec2f(0.0, 1.0), f - vec2f(0.0, 1.0)), slope_at(i + vec2f(1.0, 1.0), f - vec2f(1.0, 1.0)), u.x), u.y);
}
// Shared by sky, fog and water, so distant land melts into the horizon.
fn sky_base(d: vec3f) -> vec3f {
  let c = mix(g.horizon.rgb, g.zenith.rgb, 1.0 - exp(-max(d.y, 0.0) * 4.0));
  let s = max(dot(d, g.light.xyz), 0.0);
  return c + g.sun_col.rgb * (pow(s, 6.0) * 0.10 + pow(s, 60.0) * 0.22) * (1.0 - g.light.w * 0.8);
}
fn fog(c: vec3f, w: vec3f) -> vec3f {
  let v = w - g.eye.xyz; let d = length(v);
  let dir = v / max(d, 0.001);
  let thick = exp(-max(min(w.y, g.eye.y), 0.0) * 0.07) * (0.7 + 0.6 * vnoise(w.xz * 0.018 + g.eye.w * 0.03));
  let f = 1.0 - exp(-pow(d * g.sun.w, 1.5) - d * 0.0062 * thick);
  let toward = pow(max(dot(dir, g.light.xyz), 0.0), 5.0);
  let air = sky_base(normalize(vec3f(dir.x, max(dir.y, 0.0) * 0.4 + 0.02, dir.z))) + g.sun_col.rgb * toward * 0.16;
  return mix(c, air, clamp(f, 0.0, 1.0));
}
// Dry-brush texture projected along the dominant axis; no image files needed.
fn strokes(p: vec3f, n: vec3f) -> f32 {
  let a = abs(n); var q = p.xz; if (a.x > a.y && a.x > a.z) { q = p.zy; } else if (a.z > a.y) { q = p.xy; }
  let bend = vnoise(q * 0.7) * 2.4; let s = vnoise(vec2f(q.x * 1.0 + q.y * 0.5 + bend, (q.y - q.x * 0.5) * 3.2));
  return clamp(s * 0.65 + vnoise(q * 2.7 + 9.1) * 0.35, 0.0, 1.0);
}
fn shadow_at(w: vec3f, n: vec3f) -> f32 {
  let p = (g.shadow * vec4f(w + n * 0.12, 1.0)).xyz; let edge = max(abs(p.x), abs(p.y));
  let uv = clamp(vec2f(p.x, -p.y) * 0.5 + 0.5, vec2f(0.0), vec2f(1.0)); var s = 0.0;
  for (var x = -1; x <= 1; x++) { for (var y = -1; y <= 1; y++) { s += textureSampleCompareLevel(shadow_tex, shadow_smp, uv + vec2f(f32(x), f32(y)) / 2048.0, p.z - 0.0012); } }
  return mix(s / 9.0, 1.0, smoothstep(0.85, 1.0, edge));
}
fn points(w: vec3f, n: vec3f) -> vec3f {
  var sum = vec3f(0.0);
  for (var i = 0; i < i32(g.counts.w); i++) {
    let d = g.light_pos[i].xyz - w; let l = length(d); let a = clamp(1.0 - l / g.light_pos[i].w, 0.0, 1.0);
    sum += g.light_col[i].rgb * a * a * (0.35 + 0.65 * max(dot(n, d / l), 0.0));
  }
  return sum;
}
fn place(v: VIn) -> vec3f {
  var w = (mat4x4f(v.m0, v.m1, v.m2, v.m3) * vec4f(v.pos, 1.0)).xyz; let t = g.eye.w;
  if (v.extra.x <= 0.0) { return w; }
  // Gusts roll over the land as visible waves; every blade adds its own shiver.
  let gust = vnoise(w.xz * 0.075 - vec2f(t * 0.62, t * 0.3)); let push = gust * gust * 1.5 + 0.12;
  let sway = v.extra.x * 0.24 * (vec2f(1.0, 0.5) * push + vec2f(sin(t * 3.3 + w.x * 1.7 + w.z), cos(t * 2.7 + w.z * 1.9)) * (0.1 + 0.16 * gust));
  w.x += sway.x; w.z += sway.y; w.y -= dot(sway, sway) * 0.6;
  // Grass parts around the player.
  let away = w - g.counts.xyz; let d = length(away.xz);
  if (d < 0.75 && away.y > -0.4 && away.y < 1.2) { let k = (1.0 - d / 0.75) * min(v.extra.x, 1.0); w.x += away.x / max(d, 0.05) * k * 0.4; w.z += away.z / max(d, 0.05) * k * 0.4; w.y -= k * 0.28; }
  return w;
}

@vertex fn vs_main(v: VIn) -> VOut {
  let w = place(v);
  return VOut(g.view_proj * vec4f(w, 1.0), w, normalize((mat4x4f(v.m0, v.m1, v.m2, v.m3) * vec4f(v.normal, 0.0)).xyz), v.color * v.tint.rgb, v.extra.y, v.pos, select(v.tint.w, v.extra.z, v.extra.z > 0.5 && v.tint.w < 19.0));
}
// 0.02..0.98 in a fine, even pattern; compare with an opacity to fade without blending.
fn dither(p: vec2f) -> f32 { return 0.02 + 0.96 * fract(52.9829189 * fract(dot(floor(p), vec2f(0.06711056, 0.00583715)))); }
@fragment fn fs_main(v: VOut) -> @location(0) vec4f {
  if (v.surface > 20.5) { // a shock wave: hot at the foot, torn dust above
    let t = g.eye.w; let h = clamp(v.local.y, 0.0, 1.0); let q = v.world.xz;
    let torn = vnoise(q * 2.6 + vec2f(t * 1.7, 0.0)) * 0.6 + vnoise(q * 7.0 - vec2f(0.0, v.world.y * 5.0 - t * 6.0)) * 0.4;
    if (smoothstep(0.0, 0.5, torn * 1.3 + 0.22 - h * 0.95) < dither(v.clip.xy)) { discard; }
    let dust = vec3f(0.42, 0.33, 0.24) * (g.ambient.rgb * 1.3 + g.sun_col.rgb * 0.35);
    return vec4f(fog(mix(v.color * (0.7 + torn), dust, smoothstep(0.12, 0.75, h)), v.world), 1.0);
  }
  if (v.surface > 19.0) { // a piece that is not built yet
    if ((u32(v.clip.x) + u32(v.clip.y)) % 2u == 0u) { discard; }
    let rim = 1.0 - abs(dot(normalize(v.normal), normalize(g.eye.xyz - v.world)));
    return vec4f(v.color * (0.7 + 0.5 * normalize(v.normal).y) * (0.35 + max(g.ambient.g, 0.12)) + v.color * rim * 0.4, 1.0);
  }
  var n = normalize(v.normal); let view = normalize(g.eye.xyz - v.world); let sh = shadow_at(v.world, n); let up = n.y;
  var c = v.color; let p = v.local; let detail = 1.0 - smoothstep(18.0, 60.0, length(g.eye.xyz - v.world));
  var gloss = 0.0; let q = abs(n);
  // Grain runs along the longer side of whichever face we look at; models give planks their direction by how they are built.
  let lying = v.surface > 9.5; let surface = select(v.surface, 5.0, lying);
  if (surface > 8.5) { let w = vnoise(p.xy * 90.0 + p.z * 40.0); c *= 0.84 + 0.2 * strokes(p * 5.0, n) + (w - 0.5) * 0.16 * detail; }
  else if (surface > 7.5) { gloss = 0.9; c *= 0.8 + 0.4 * vnoise(p.xy * 5.0 + p.z * 3.0); }
  else if (surface > 6.5) { gloss = 0.75; c *= 0.66 + 0.5 * strokes(p * 7.0, n); n = normalize(n + (vec3f(vnoise(p.xy * 30.0), vnoise(p.yz * 30.0), 0.5) - 0.5) * 0.16 * detail); }
  else if (surface > 5.5) { // dressed stone: pitted faces, damp lower down, a little moss on ledges
    c = mix(vec3f(dot(c, vec3f(0.33))), c, 0.45); let s = strokes(p * 2.3, n); let pit = vnoise(p.xy * 21.0 + p.z * 17.0);
    c *= 0.6 + 0.6 * s - smoothstep(0.62, 0.9, pit) * 0.3 * detail; n = normalize(n + (vec3f(s, pit, 1.0 - s) - 0.5) * 0.34 * detail);
    c = mix(c, vec3f(0.07, 0.11, 0.04), smoothstep(0.6, 0.95, up * 0.7 + s * 0.4) * 0.6);
  } else if (surface > 4.5) { // sawn wood: grain, knots, nail-dark ends
    var gp2 = vec2f(p.x + p.z, p.y); if (lying) { gp2 = vec2f(p.y + p.z, p.x); } else if (q.y > 0.6) { gp2 = p.zx; } let wide = vnoise(vec2f(gp2.x * 13.0, gp2.y * 0.9)); let fine = vnoise(vec2f(gp2.x * 58.0 + wide * 4.0, gp2.y * 2.6));
    c *= 0.52 + 0.55 * wide + 0.34 * fine * detail;
    // Weather turns old timber silver in patches and darkens it near the ground.
    let worn = vnoise(p.xy * 1.7 + p.z * 1.3); c = mix(c, vec3f(dot(c, vec3f(0.36))) * vec3f(1.0, 0.98, 0.93), smoothstep(0.35, 0.8, worn) * 0.6);
    c *= mix(0.62, 1.0, smoothstep(0.0, 0.5, p.y + worn * 0.3)); n = normalize(n + vec3f(wide - 0.5, 0.0, fine - 0.5) * 0.3 * detail);
  } else if (surface > 3.5) { // rock: broken strokes, moss where rain settles
    c = mix(vec3f(dot(c, vec3f(0.33))), c, 0.3) * vec3f(1.04, 1.0, 0.93); let s = strokes(p * 1.7, n); let fine = strokes(p * 6.0, n);
    c *= 0.62 + 0.62 * s + (fine - 0.5) * 0.35 * detail; n = normalize(n + (vec3f(s, fine, 1.0 - s) - 0.5) * 0.5 * detail);
    c = mix(c, vec3f(0.07, 0.115, 0.035) * (0.7 + fine), smoothstep(0.42, 0.72, up * 0.75 + s * 0.45 - 0.1));
  } else if (surface > 2.5) { // bark: long vertical ridges
    let a = atan2(p.x, p.z) * 3.5; let ridge = vnoise(vec2f(a * 2.2 + vnoise(p.xy * 1.3) * 1.5, p.y * 0.85)); let crack = vnoise(vec2f(a * 6.0, p.y * 3.2));
    c *= 0.4 + 0.72 * ridge + (crack - 0.5) * 0.5 * detail; n = normalize(n + vec3f(ridge - 0.5, 0.0, crack - 0.5) * 0.6 * detail);
    c = mix(c, vec3f(0.06, 0.1, 0.035), smoothstep(1.5, 0.0, p.y + ridge * 0.8) * 0.65);
  } else if (surface > 1.5) { // ground: earth, litter and thatch in layered strokes
    let broad = vnoise(p.xz * 0.32); let mid = strokes(p * 1.4, n); let fine = strokes(p * 5.5, n);
    c *= 0.55 + 0.35 * broad + 0.4 * mid + (fine - 0.5) * 0.4 * detail; c = mix(c, c * vec3f(0.62, 0.5, 0.42), smoothstep(0.5, 0.78, mid * 0.6 + broad * 0.5) * 0.7);
    n = normalize(n + vec3f(mid - 0.5, 0.0, fine - 0.5) * 0.45 * detail);
  } else { c *= 0.84 + 0.32 * strokes(p * 4.0, n); }
  var l = g.ambient.rgb * mix(vec3f(0.55, 0.5, 0.55), vec3f(1.0), n.y * 0.5 + 0.5);
  l += g.sun_col.rgb * max(dot(n, g.light.xyz), 0.0) * sh + points(v.world, n);
  l += g.sun_col.rgb * 0.18 * pow(1.0 - max(dot(n, view), 0.0), 3.0) * sh;
  var out = c * (l + v.glow);
  if (gloss > 0.0) { let h = normalize(g.light.xyz + view); out += g.sun_col.rgb * pow(max(dot(n, h), 0.0), 60.0) * gloss * sh; let r = reflect(-view, n); out += sky_base(vec3f(r.x, abs(r.y), r.z)) * (0.06 + 0.5 * pow(1.0 - max(dot(n, view), 0.0), 4.0)) * gloss; }
  return vec4f(fog(out, v.world), 1.0);
}
// Leaves and blades: two-sided, and glowing when the sun stands behind them.
@fragment fn fs_thin(v: VOut, @builtin(front_facing) front: bool) -> @location(0) vec4f {
  // Leaves in front of the lens, or between it and the keeper, thin out instead of filling the picture.
  let off = v.world - g.eye.xyz; let axis = g.counts.xyz + vec3f(0.0, 1.3, 0.0) - g.eye.xyz; let reach = max(length(axis), 0.01); let along = dot(off, axis / reach);
  let beside = length(off - axis / reach * clamp(along, 0.0, reach)); let open = select(0.0, 1.0 - smoothstep(0.35, 0.95, beside), along < reach - 0.9);
  if (max(open, 1.0 - smoothstep(0.8, 1.5, length(off))) > dither(v.clip.xy)) { discard; }
  let n = normalize(v.normal); let view = normalize(g.eye.xyz - v.world); let sh = shadow_at(v.world, n);
  let through = pow(max(dot(-view, g.light.xyz), 0.0), 3.0); let ndl = dot(n, g.light.xyz);
  var l = g.ambient.rgb * (0.65 + 0.5 * n.y) + points(v.world, n);
  l += g.sun_col.rgb * max(ndl * 0.75 + 0.2, 0.0) * sh;
  let lit = v.color * l + v.color * vec3f(1.25, 1.1, 0.55) * g.sun_col.rgb * through * 0.95 * sh;
  return vec4f(fog(lit * (0.9 + 0.2 * vnoise(v.world.xz * 0.6)), v.world), 1.0);
}
@vertex fn vs_shadow(v: VIn) -> @builtin(position) vec4f { return g.shadow * vec4f(place(v), 1.0); }

// Water reuses the mesh layout; color.r carries depth in metres.
@vertex fn vs_water(v: VIn) -> VOut {
  var w = v.pos; let t = g.eye.w; w.y += (sin(w.x * 0.4 + t) + sin(w.z * 0.33 - t * 0.8)) * 0.05;
  return VOut(g.view_proj * vec4f(w, 1.0), w, vec3f(0.0, 1.0, 0.0), v.color, 0.0, v.pos, 1.0);
}
@fragment fn fs_water(i: VOut) -> @location(0) vec4f {
  let p = i.world.xz; let t = g.eye.w * 0.35; let d = max(i.color.r, 0.0);
  var s = vec2f(vnoise(p * 0.9 + t) - vnoise(p * 0.9 + t + vec2f(0.35, 0.0)), vnoise(p * 0.9 - t) - vnoise(p * 0.9 - t + vec2f(0.0, 0.35)));
  s += 0.6 * vec2f(vnoise(p * 2.3 - t * 2.0) - 0.5, vnoise(p * 2.1 + t * 2.0) - 0.5);
  s *= 0.32 * exp(-length(g.eye.xyz - i.world) * 0.012);
  let n = normalize(vec3f(s.x, 1.0, s.y)); let v = normalize(g.eye.xyz - i.world); var r = reflect(-v, n); r.y = abs(r.y);
  let fresnel = 0.04 + 0.96 * pow(1.0 - max(dot(n, v), 0.0), 5.0); let sh = shadow_at(i.world, vec3f(0.0, 1.0, 0.0));
  let lit = g.ambient.rgb + g.sun_col.rgb * 0.6 * sh + points(i.world, n);
  let body = mix(vec3f(0.05, 0.34, 0.36), vec3f(0.012, 0.075, 0.14), 1.0 - exp(-d * 0.35)) * lit;
  var c = mix(body, sky_base(r), fresnel * 0.85) + g.sun_col.rgb * pow(max(dot(r, g.light.xyz), 0.0), 220.0) * 3.0 * sh;
  let wave = sin(d * 5.0 - g.eye.w * 1.6 + vnoise(p * 0.7) * 4.0) * 0.5 + 0.5;
  let foam = (1.0 - smoothstep(0.0, 0.9, d)) * smoothstep(0.45, 0.75, wave * 0.6 + vnoise(p * 2.6 + t) * 0.5) * (0.12 + 0.6 * (1.0 - smoothstep(0.0, 0.5, d))) + 0.55 * (1.0 - smoothstep(0.02, 0.1, d));
  c = mix(c, lit * 0.8, clamp(foam, 0.0, 1.0) * 0.75);
  // Thin water fades out instead of ending in steps.
  return vec4f(fog(c, i.world), mix(0.55, 0.97, 1.0 - exp(-d * 0.9)) * smoothstep(-0.05, 0.05, i.color.r));
}

// ---- Characters: skinned, with cloth, leather, brass and paper surfaces
@group(2) @binding(0) var<storage, read> joints: array<mat4x4f>;
struct SkinIn { @location(0) pos: vec3f, @location(1) normal: vec3f, @location(2) color: vec3f, @location(3) surface: vec2f, @location(4) rest: vec3f, @location(5) joints: vec4u, @location(6) weights: vec4f, @location(7) tint: vec4f, @location(8) look: vec2f, @location(9) base: u32 }
struct SkinOut { @builtin(position) clip: vec4f, @location(0) world: vec3f, @location(1) normal: vec3f, @location(2) color: vec3f, @location(3) glow: f32, @location(4) rest: vec3f, @location(5) @interpolate(flat) material: f32, @location(6) @interpolate(flat) flash: f32, @location(7) @interpolate(flat) mud: f32 }
fn skin(v: SkinIn) -> mat4x4f { let j = v.joints + v.base; return joints[j.x] * v.weights.x + joints[j.y] * v.weights.y + joints[j.z] * v.weights.z + joints[j.w] * v.weights.w; }
@vertex fn vs_skin(v: SkinIn) -> SkinOut {
  let m = skin(v); let w = (m * vec4f(v.pos, 1.0)).xyz;
  return SkinOut(g.view_proj * vec4f(w, 1.0), w, normalize((m * vec4f(v.normal, 0.0)).xyz), v.color * v.tint.rgb, v.surface.y * select(1.0, v.look.x, v.surface.y > 0.0), v.rest, v.surface.x, v.tint.w, v.look.y);
}
@vertex fn vs_skin_shadow(v: SkinIn) -> @builtin(position) vec4f { return g.shadow * vec4f((skin(v) * vec4f(v.pos, 1.0)).xyz, 1.0); }
@fragment fn fs_skin(v: SkinOut) -> @location(0) vec4f {
  let view = normalize(g.eye.xyz - v.world); let near = 1.0 - smoothstep(3.0, 9.0, length(g.eye.xyz - v.world));
  var uv = vec2f(v.rest.x + v.rest.z * 0.7, v.rest.y); var n = normalize(v.normal); var c = v.color;
  var gloss = 12.0; var shine = 0.03; var glow = v.glow; let is_brass = v.material > 1.5 && v.material < 2.5; let is_paper = v.material > 2.5 && v.material < 3.5;
  if (glow < 0.0) { // cloak edges: rubbed pale, then dark with wet toward the bottom
    glow = 0.0; let edge = min(min(uv.x, 1.0 - uv.x) * 0.9, (1.0 - uv.y) * 0.95); let ragged = edge + (vnoise(uv * 42.0) - 0.5) * 0.02;
    c = mix(c * 1.35 + 0.012, c, smoothstep(0.004, 0.022, ragged)); c *= mix(1.0, 0.5, smoothstep(0.62, 1.0, uv.y + (vnoise(uv * 9.0) - 0.5) * 0.3)); uv = vec2f(uv.x * 0.9, 1.45 - uv.y * 0.95);
  }
  if (v.material < 0.5) { // cloth: weave, soft folds, worn patches
    let weave = sin(uv.x * 900.0) * sin(uv.y * 900.0); let fold = vnoise(vec2f(uv.x * 16.0 + vnoise(uv * 7.0) * 2.0, uv.y * 7.0)) - 0.5;
    n = normalize(n + vec3f(fold * 0.34, 0.0, fold * 0.22)); c *= 1.0 + weave * 0.05 * near + fold * 0.22 + (vnoise(uv * 48.0) - 0.5) * 0.12;
    // Years of weather: faded patches, dried salt in tide lines, mud climbing from the hem.
    let stain = vnoise(uv * 5.0 + 3.0) * 0.6 + vnoise(uv * 14.0) * 0.4; c = mix(c, vec3f(dot(c, vec3f(0.33))) * 1.25, smoothstep(0.5, 0.8, stain) * 0.4);
    let tide = 0.72 * v.mud + (vnoise(vec2f(uv.x * 11.0, 2.0)) - 0.5) * 0.16; let low = 1.0 - smoothstep(tide - 0.16, tide + 0.1, uv.y);
    c = mix(c, vec3f(0.04, 0.032, 0.022), low * (0.3 + 0.4 * vnoise(uv * 26.0)) * v.mud);
    c += vec3f(0.05, 0.052, 0.048) * smoothstep(0.03, 0.0, abs(uv.y - tide - 0.1)) * vnoise(uv * 60.0) * v.mud;
  } else if (v.material < 1.5) { // leather: grain and rubbed highlights
    let grain = vnoise(uv * 150.0) * 0.6 + vnoise(uv * 60.0) * 0.4 - 0.5;
    n = normalize(n + vec3f(grain, grain * 0.5, -grain) * 0.13 * near); c *= 1.0 + grain * 0.28; gloss = 26.0; shine = 0.16;
  } else if (is_brass) { c *= 0.82 + 0.36 * vnoise(uv * 34.0); gloss = 58.0; shine = 1.1; }
  else if (v.material > 5.5) { gloss = 140.0; shine = 0.7; } // wet eye
  else if (v.material > 4.5) { // hair: strands running down, a soft band of light
    let s = vnoise(vec2f(atan2(v.rest.x, v.rest.z) * 46.0, v.rest.y * 9.0)); c *= 0.55 + 0.8 * s; n = normalize(n + vec3f(s - 0.5, 0.0, 0.5 - s) * 0.55); gloss = 22.0; shine = 0.14;
  } else if (v.material > 3.5) { // skin: pores, wind-burn, blood close to the surface
    let pore = vnoise(uv * 420.0) - 0.5; let blotch = vnoise(uv * 38.0) - 0.5; c = mix(vec3f(dot(c, vec3f(0.4, 0.45, 0.15))), c, 0.76); c *= 1.0 + pore * 0.12 * near + blotch * vec3f(0.08, 0.12, 0.12);
    n = normalize(n + vec3f(pore, blotch * 0.4, -pore) * 0.1 * near); gloss = 12.0; shine = 0.03;
  }
  else { // paper: fibres, lit from inside, flickering a little
    c *= 0.72 + 0.14 * vnoise(vec2f(uv.x * 30.0, uv.y * 130.0)); glow *= (0.16 + g.light.w * 1.1) * (0.94 + 0.06 * sin(g.eye.w * 9.0) + 0.04 * sin(g.eye.w * 23.0));
    c = mix(c, vec3f(0.95, 0.42, 0.13), pow(1.0 - max(dot(n, view), 0.0), 2.0) * 0.55);
  }
  let sh = shadow_at(v.world, n); let ndl = dot(n, g.light.xyz); let half_v = normalize(g.light.xyz + view);
  var l = g.ambient.rgb * mix(vec3f(0.5, 0.45, 0.5), vec3f(1.05), n.y * 0.5 + 0.5) + points(v.world, n);
  l += g.sun_col.rgb * mix(max(ndl, 0.0), max((ndl + 0.35) / 1.35, 0.0), 0.35) * mix(sh, 1.0, 0.08);
  if (v.material > 3.5 && v.material < 4.5) { l += g.sun_col.rgb * vec3f(0.1, 0.035, 0.022) * smoothstep(-0.45, 0.25, ndl) * (1.0 - smoothstep(0.0, 0.6, ndl)) * (0.3 + 0.7 * sh); }
  var out = c * l;
  let spec = pow(max(dot(n, half_v), 0.0), gloss) * shine * sh; out += g.sun_col.rgb * spec * select(vec3f(1.0), c * 2.4, is_brass);
  if (is_brass) { let r = reflect(-view, n); out = out * 0.55 + c * mix(g.horizon.rgb * 0.35, sky_base(vec3f(r.x, abs(r.y), r.z)), smoothstep(-0.25, 0.3, r.y)) * 1.15; }
  let rim = pow(1.0 - max(dot(n, view), 0.0), 3.5); out += (g.sun_col.rgb * 0.1 * sh + g.zenith.rgb * 0.22) * rim * (0.04 + c * 1.6);
  out += c * glow; out += (out * 1.1 + vec3f(1.0, 0.6, 0.38) * (0.05 + 0.35 * g.ambient.g) * (0.4 + 0.6 * max(dot(n, view), 0.0))) * clamp(v.flash, 0.0, 1.0);
  return vec4f(fog(out, v.world), 1.0);
}
// Studio light for inventory icons.
@fragment fn fs_icon(v: VOut) -> @location(0) vec4f {
  let n = normalize(v.normal);
  let l = 0.42 + 1.25 * max(dot(n, normalize(vec3f(-0.5, 0.75, 0.6))), 0.0) + 0.3 * max(dot(n, normalize(vec3f(0.8, -0.1, 0.3))), 0.0);
  return vec4f(pow(clamp(v.color * (l + v.glow * 0.7), vec3f(0.0), vec3f(1.0)), vec3f(1.0 / 2.2)), 1.0);
}

struct Screen { @builtin(position) clip: vec4f, @location(0) uv: vec2f }
@vertex fn vs_screen(@builtin(vertex_index) i: u32) -> Screen {
  let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u)); return Screen(vec4f(p * 2.0 - 1.0, 1.0, 1.0), vec2f(p.x, 1.0 - p.y));
}
@fragment fn fs_sky(i: Screen) -> @location(0) vec4f {
  let ndc = vec2f(i.uv.x * 2.0 - 1.0, 1.0 - i.uv.y * 2.0); let night = g.light.w; let t = g.eye.w;
  let d = normalize((g.inv_view * vec4f(ndc.x * g.zenith.w, ndc.y * g.horizon.w, -1.0, 0.0)).xyz); var c = sky_base(d);
  c += vec3f(1.0, 0.72, 0.42) * smoothstep(0.9992, 0.9995, dot(d, g.sun.xyz)) * 7.0 * (1.0 - night);
  if (d.y > 0.0) {
    // Long banks of cloud with lit edges and shaded bellies.
    let q = d.xz / (d.y + 0.16) * vec2f(0.75, 1.25); let warp = vec2f(gnoise(q * 0.9 + t * 0.004), gnoise(q * 0.9 + 7.0)) * 1.1; let turn = mat2x2f(0.8, 0.6, -0.6, 0.8);
    let cl = gnoise(q * 0.8 + warp + t * 0.006) * 0.52 + gnoise(turn * q * 2.1 + warp * 1.7) * 0.27 + gnoise(turn * turn * q * 4.7 + warp * 2.0) * 0.14 + gnoise(q * 10.3) * 0.07;
    let body = smoothstep(0.42, 0.72, cl) * smoothstep(0.0, 0.16, d.y); let near_sun = pow(max(dot(d, g.light.xyz), 0.0), 3.0);
    let bank = mix(g.horizon.rgb * 0.95 + g.sun_col.rgb * (0.16 + 0.34 * near_sun), g.ambient.rgb * 1.1 + g.zenith.rgb * 0.5, smoothstep(0.55, 0.85, cl));
    c = mix(c, bank, body * 0.82);
    let sp = vec2f(atan2(d.x, d.z) * 40.0, asin(d.y) * 46.0); let st = hash(floor(sp));
    c += night * step(0.982, st) * (1.0 - smoothstep(0.0, 0.34, length(fract(sp) - 0.5))) * (0.5 + 0.5 * sin(t * 2.0 + st * 900.0)) * vec3f(0.8, 0.9, 1.2);
  }
  let m = dot(d, -g.sun.xyz);
  c += night * (smoothstep(0.9986, 0.999, m) * vec3f(1.3, 1.25, 1.1) + pow(max(m, 0.0), 80.0) * vec3f(0.12, 0.14, 0.2));
  return vec4f(c, 1.0);
}

@group(0) @binding(0) var tex_a: texture_2d<f32>;
@group(0) @binding(1) var tex_b: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;
@group(1) @binding(0) var<uniform> gp: Globals;
fn blur(uv: vec2f, dir: vec2f, cut: f32) -> vec4f {
  var s = vec3f(0.0); var total = 0.0;
  for (var i = -8; i <= 8; i++) { let w = exp(-f32(i * i) / 24.0); total += w; s += max(min(textureSampleLevel(tex_a, smp, uv + dir * f32(i), 0.0).rgb, vec3f(8.0)) - cut, vec3f(0.0)) * w; }
  return vec4f(s / total, 1.0);
}
@fragment fn fs_bright(i: Screen) -> @location(0) vec4f { return blur(i.uv, vec2f(4.0 / f32(textureDimensions(tex_a).x), 0.0), 0.95); }
@fragment fn fs_blur(i: Screen) -> @location(0) vec4f { return blur(i.uv, vec2f(0.0, 1.0 / f32(textureDimensions(tex_a).y)), 0.0); }
@fragment fn fs_final(i: Screen) -> @location(0) vec4f {
  var c = (textureSampleLevel(tex_a, smp, i.uv, 0.0).rgb + textureSampleLevel(tex_b, smp, i.uv, 0.0).rgb * 0.7);
  // Shafts of light: smear the bright sky away from the sun across whatever stands in front of it.
  let sun = gp.view_proj * vec4f(gp.eye.xyz + gp.light.xyz * 100.0, 1.0);
  if (sun.w > 0.0) {
    let at = vec2f(sun.x / sun.w, -sun.y / sun.w) * 0.5 + 0.5; let step_uv = (at - i.uv) / 26.0; var ray = vec3f(0.0); var uv = i.uv + step_uv * 0.5; var w = 1.0;
    for (var k = 0; k < 24; k++) { let inside = step(0.0, uv.x) * step(uv.x, 1.0) * step(0.0, uv.y) * step(uv.y, 1.0); ray += min(textureSampleLevel(tex_b, smp, uv, 0.0).rgb * 1.4, vec3f(2.4)) * w * inside; w *= 0.945; uv += step_uv; }
    c += ray / 24.0 * 0.6 * (1.0 - smoothstep(0.35, 1.25, length((at - i.uv) * vec2f(1.6, 1.0))));
  }
  c *= 1.08;
  c = (c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14); c = pow(clamp(c, vec3f(0.0), vec3f(1.0)), vec3f(1.0 / 2.2));
  let grey = dot(c, vec3f(0.3, 0.6, 0.1)); c = mix(vec3f(grey), c, 0.95);
  // Teal in the shade, lamplight in the highlights.
  c = mix(c * vec3f(0.9, 1.0, 1.07) , c * vec3f(1.05, 1.0, 0.92), smoothstep(0.15, 0.75, grey)); let q = i.uv - 0.5;
  return vec4f(c * (1.0 - dot(q, q) * 0.85), 1.0);
}
