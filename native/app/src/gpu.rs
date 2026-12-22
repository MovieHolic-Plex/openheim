//! wgpu renderer: instanced meshes, sun shadow map, point lights, water, HDR + bloom.
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};
use openheim_core::{body::SkinVertex, shape::{Surface, Vertex}};
use std::{collections::HashMap, sync::Arc};
use wgpu::util::DeviceExt;

const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;
const SHADOW_SIZE: u32 = 2048;
const SHADOW_RANGE: f32 = 62.0;
const MAX_LIGHTS: usize = 12;
const MAX_JOINTS: usize = 768;
const MAX_BODIES: usize = 32;
const MAX_CLOTH: usize = 32768;
const ICON: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: Mat4, shadow: Mat4, inv_view: Mat4,
    eye: Vec4, light: Vec4, sun: Vec4, sun_col: Vec4, ambient: Vec4, zenith: Vec4, horizon: Vec4, counts: Vec4,
    light_pos: [Vec4; MAX_LIGHTS], light_col: [Vec4; MAX_LIGHTS],
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance { model: Mat4, tint: Vec4 }

/// How one body is lit. `tint` multiplies its colour; `flash` 0..1 whitens it after a hit; `glow` scales its lights; `mud` is how high the dirt climbs up its clothes.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Look { pub tint: Vec3, pub flash: f32, pub glow: f32, pub mud: f32 }
impl Default for Look { fn default() -> Self { Self { tint: Vec3::ONE, flash: 0.0, glow: 1.0, mud: 1.0 } } }
/// Per-body vertex data; `base` is where its joints start.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BodyData { look: Look, base: u32 }

/// A character mesh in rest pose.
pub struct Skin { buffer: wgpu::Buffer, count: u32 }
pub struct Mesh { id: u64, buffer: wgpu::Buffer, count: u32, center: Vec3, radius: f32, shadow: bool, thin: bool }


pub struct Camera { pub eye: Vec3, pub dir: Vec3, pub fov: f32 }
/// Lighting for one frame; see `scene::environment`.
pub struct Env { pub sun: Vec3, pub light: Vec3, pub sun_col: Vec3, pub ambient: Vec3, pub zenith: Vec3, pub horizon: Vec3, pub night: f32, pub time: f32, pub fog: f32, pub focus: Vec3 }

#[derive(Default)]
pub struct Frame {
    /// Skinning matrices of all bodies, one after the other.
    joints: Vec<Mat4>, bodies: Vec<(Arc<Skin>, BodyData)>, /// Already in world space.
    pub cloth: Vec<SkinVertex>, solid: HashMap<u64, (Arc<Mesh>, Vec<Instance>)>, water: Vec<Arc<Mesh>>, lights: Vec<(Vec3, f32, Vec3)> }
impl Frame {
    /// Draw a skinned body with its own joints.
    pub fn body(&mut self, skin: &Arc<Skin>, joints: impl IntoIterator<Item = Mat4>, look: Look) {
        let base = self.joints.len() as u32;
        self.joints.extend(joints);
        // One slot of each is kept for the cloth.
        if self.joints.len() >= MAX_JOINTS || self.bodies.len() + 1 >= MAX_BODIES { self.joints.truncate(base as usize); return; }
        self.bodies.push((skin.clone(), BodyData { look, base }));
    }
    /// A piece of a shock wave; the shader tears it into dust.
    pub fn dust(&mut self, mesh: &Arc<Mesh>, model: Mat4, color: Vec3) { self.solid.entry(mesh.id).or_insert_with(|| (mesh.clone(), vec![])).1.push(Instance { model, tint: color.extend(21.0) }); }
    pub fn draw(&mut self, mesh: &Arc<Mesh>, model: Mat4) { self.draw_as(mesh, model, Surface::Plain); }
    pub fn draw_as(&mut self, mesh: &Arc<Mesh>, model: Mat4, surface: Surface) { self.solid.entry(mesh.id).or_insert_with(|| (mesh.clone(), vec![])).1.push(Instance { model, tint: Vec3::ONE.extend(surface as u8 as f32) }); }
    /// Draw with a colour multiplier. `ghost` gives a see-through preview instead of a solid.
    pub fn draw_tinted(&mut self, mesh: &Arc<Mesh>, model: Mat4, tint: Vec3, ghost: bool) { self.solid.entry(mesh.id).or_insert_with(|| (mesh.clone(), vec![])).1.push(Instance { model, tint: tint.extend(if ghost { 20.0 } else { 1.0 }) }); }
    pub fn water(&mut self, mesh: &Arc<Mesh>) { self.water.push(mesh.clone()); }
    pub fn light(&mut self, pos: Vec3, radius: f32, color: Vec3) { self.lights.push((pos, radius, color)); }
}

struct Targets { size: (u32, u32), color: wgpu::TextureView, depth: wgpu::TextureView, scene: wgpu::TextureView, bloom: [wgpu::TextureView; 2], groups: [wgpu::BindGroup; 3] }

pub struct Gpu {
    pub device: wgpu::Device, pub queue: wgpu::Queue, pub adapter: String, format: wgpu::TextureFormat,
    joints: wgpu::Buffer, joints_group: wgpu::BindGroup, cloth: wgpu::Buffer, bodies: wgpu::Buffer, skin: wgpu::RenderPipeline, skin_shadow: wgpu::RenderPipeline, icon: wgpu::RenderPipeline, ui: egui_wgpu::Renderer,
    globals: wgpu::Buffer, globals_group: wgpu::BindGroup, shadow_view: wgpu::TextureView, shadow_group: wgpu::BindGroup,
    main: wgpu::RenderPipeline, thin: wgpu::RenderPipeline, shadow: wgpu::RenderPipeline, water: wgpu::RenderPipeline, sky: wgpu::RenderPipeline, post: [wgpu::RenderPipeline; 3],
    post_layout: wgpu::BindGroupLayout, sampler: wgpu::Sampler, instances: wgpu::Buffer, targets: Option<Targets>, next_id: u64, pub triangles: u64,
    /// Share of the screen's resolution the world is drawn at; the interface always stays sharp.
    pub scale: f32,
}

/// Opens Vulkan/DX12/Metal, and OpenGL only when none of those has a GPU. Opening Vulkan and OpenGL
/// together crashes inside some hybrid-GPU laptop drivers. WGPU_BACKEND=vulkan|dx12|gl overrides the choice.
#[cfg(not(target_arch = "wasm32"))]
pub fn instance() -> wgpu::Instance {
    let open = |backends| { let mut d = wgpu::InstanceDescriptor::new_without_display_handle(); d.backends = backends; wgpu::Instance::new(d) };
    if let Some(chosen) = wgpu::Backends::from_env() { return open(chosen); }
    let primary = open(wgpu::Backends::PRIMARY);
    if pollster::block_on(primary.enumerate_adapters(wgpu::Backends::PRIMARY)).is_empty() { open(wgpu::Backends::GL) } else { primary }
}

#[cfg(target_arch = "wasm32")]
pub fn instance() -> wgpu::Instance { let mut d = wgpu::InstanceDescriptor::new_without_display_handle(); d.backends = wgpu::Backends::BROWSER_WEBGPU; wgpu::Instance::new(d) }

impl Gpu {
    /// `surface` is None when rendering off screen.
    pub async fn new(instance: &wgpu::Instance, surface: Option<&wgpu::Surface<'_>>) -> Result<Self, String> {
        let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, compatible_surface: surface, ..Default::default() }).await.map_err(|e| format!("no usable GPU: {e}"))?;
        let (device, queue) = adapter.request_device(&wgpu::DeviceDescriptor::default()).await.map_err(|e| format!("GPU device: {e}"))?;
        // The shader applies gamma itself, so prefer a non-sRGB target.
        let format = match surface { Some(s) => { let f = s.get_capabilities(&adapter).formats; *f.iter().find(|f| !f.is_srgb()).unwrap_or(&f[0]) } None => wgpu::TextureFormat::Rgba8Unorm };
        let info = adapter.get_info();
        let module = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));

        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries });
        let texture = |sample_type| wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let float = texture(wgpu::TextureSampleType::Float { filterable: true });
        let frag = wgpu::ShaderStages::FRAGMENT;
        let globals_layout = layout(&[entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None })]);
        let shadow_layout = layout(&[entry(0, frag, texture(wgpu::TextureSampleType::Depth)), entry(1, frag, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison))]);
        let post_layout = layout(&[entry(0, frag, float), entry(1, frag, float), entry(2, frag, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering))]);

        let joints_layout = layout(&[entry(0, wgpu::ShaderStages::VERTEX, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None })]);
        let joints = device.create_buffer(&wgpu::BufferDescriptor { label: Some("joints"), size: (MAX_JOINTS * size_of::<Mat4>()) as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let joints_group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &joints_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: joints.as_entire_binding() }] });
        let cloth = device.create_buffer(&wgpu::BufferDescriptor { label: Some("cloth"), size: (MAX_CLOTH * size_of::<SkinVertex>()) as u64, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let bodies = device.create_buffer(&wgpu::BufferDescriptor { label: Some("bodies"), size: (MAX_BODIES * size_of::<BodyData>()) as u64, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let globals = device.create_buffer(&wgpu::BufferDescriptor { label: Some("globals"), size: size_of::<Globals>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let globals_group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &globals_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() }] });
        let linear = wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() };
        let sampler = device.create_sampler(&linear);
        let compare = device.create_sampler(&wgpu::SamplerDescriptor { compare: Some(wgpu::CompareFunction::LessEqual), ..linear });
        let shadow_view = texture_view(&device, (SHADOW_SIZE, SHADOW_SIZE), DEPTH, 1);
        let shadow_group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &shadow_layout, entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&shadow_view) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&compare) }] });

        let vertex = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x3];
        let inst = wgpu::vertex_attr_array![4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4];
        let buffers = [
            wgpu::VertexBufferLayout { array_stride: size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &vertex },
            wgpu::VertexBufferLayout { array_stride: size_of::<Instance>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &inst }];
        let skin_attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x2, 4 => Float32x3, 5 => Uint8x4, 6 => Float32x4];
        let body_attributes = wgpu::vertex_attr_array![7 => Float32x4, 8 => Float32x2, 9 => Uint32];
        let skin_buffers = [
            wgpu::VertexBufferLayout { array_stride: size_of::<SkinVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &skin_attributes },
            wgpu::VertexBufferLayout { array_stride: size_of::<BodyData>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &body_attributes }];
        struct P<'a> { vs: &'a str, fs: Option<&'a str>, groups: &'a [Option<&'a wgpu::BindGroupLayout>], format: wgpu::TextureFormat, blend: bool, depth: Option<(bool, wgpu::CompareFunction)>, samples: u32, cull: bool, bias: i32 }
        let pipeline = |p: P| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: p.groups, immediate_size: 0 });
            let targets = [Some(wgpu::ColorTargetState { format: p.format, blend: p.blend.then_some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(p.fs.unwrap_or(p.vs)), layout: Some(&layout),
                vertex: wgpu::VertexState { module: &module, entry_point: Some(p.vs), compilation_options: Default::default(), buffers: match p.vs { "vs_screen" => &[], "vs_skin" | "vs_skin_shadow" => &skin_buffers, _ => &buffers } },
                primitive: wgpu::PrimitiveState { cull_mode: p.cull.then_some(wgpu::Face::Back), ..Default::default() },
                depth_stencil: p.depth.map(|(write, cmp)| wgpu::DepthStencilState { format: DEPTH, depth_write_enabled: Some(write), depth_compare: Some(cmp), stencil: Default::default(), bias: wgpu::DepthBiasState { constant: p.bias, slope_scale: p.bias as f32, clamp: 0.0 } }),
                multisample: wgpu::MultisampleState { count: p.samples, ..Default::default() },
                fragment: p.fs.map(|fs| wgpu::FragmentState { module: &module, entry_point: Some(fs), compilation_options: Default::default(), targets: &targets }),
                multiview_mask: None, cache: None,
            })
        };
        use wgpu::CompareFunction::{Less, LessEqual};
        let (scene, post) = ([Some(&globals_layout), Some(&shadow_layout)], [Some(&post_layout), Some(&globals_layout)]);
        let world = |vs, fs, blend, depth, cull| pipeline(P { vs, fs: Some(fs), groups: &scene, format: HDR, blend, depth: Some(depth), samples: SAMPLES, cull, bias: 0 });
        let skin_groups = [Some(&globals_layout), Some(&shadow_layout), Some(&joints_layout)];
        let skin_shadow_groups = [Some(&globals_layout), None, Some(&joints_layout)];
        let screen = |fs, format| pipeline(P { vs: "vs_screen", fs: Some(fs), groups: &post, format, blend: false, depth: None, samples: 1, cull: false, bias: 0 });
        Ok(Self {
            main: world("vs_main", "fs_main", false, (true, Less), true), thin: world("vs_main", "fs_thin", false, (true, Less), false), water: world("vs_water", "fs_water", true, (true, Less), false), sky: world("vs_screen", "fs_sky", false, (false, LessEqual), false),
            shadow: pipeline(P { vs: "vs_shadow", fs: None, groups: &scene[..1], format: HDR, blend: false, depth: Some((true, Less)), samples: 1, cull: true, bias: 2 }),
            post: [screen("fs_bright", HDR), screen("fs_blur", HDR), screen("fs_final", format)],
            skin: pipeline(P { vs: "vs_skin", fs: Some("fs_skin"), groups: &skin_groups, format: HDR, blend: false, depth: Some((true, Less)), samples: SAMPLES, cull: true, bias: 0 }),
            skin_shadow: pipeline(P { vs: "vs_skin_shadow", fs: None, groups: &skin_shadow_groups, format: HDR, blend: false, depth: Some((true, Less)), samples: 1, cull: true, bias: 2 }),
            icon: pipeline(P { vs: "vs_main", fs: Some("fs_icon"), groups: &scene[..1], format: ICON, blend: false, depth: Some((true, Less)), samples: SAMPLES, cull: true, bias: 0 }),
            ui: egui_wgpu::Renderer::new(&device, format, egui_wgpu::RendererOptions::default()), joints, joints_group, cloth, bodies,
            instances: instance_buffer(&device, 4096), adapter: format!("{} ({})", info.name, info.backend),
            format, globals, globals_group, shadow_view, shadow_group, post_layout, sampler, targets: None, next_id: 0, triangles: 0, scale: 1.0, device, queue,
        })
    }

    pub fn configure(&self, surface: &wgpu::Surface<'_>, width: u32, height: u32, vsync: bool) {
        surface.configure(&self.device, &wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT, format: self.format, width: width.max(1), height: height.max(1), view_formats: vec![], alpha_mode: wgpu::CompositeAlphaMode::Auto, desired_maximum_frame_latency: 2,
            present_mode: if vsync { wgpu::PresentMode::AutoVsync } else { wgpu::PresentMode::AutoNoVsync },
        });
    }

    /// Leaves and grass: visible from both sides, lit through by the sun.
    pub fn thin_mesh(&mut self, verts: &[Vertex], shadow: bool) -> Option<Arc<Mesh>> { self.upload(verts, shadow, true) }
    pub fn mesh(&mut self, verts: &[Vertex], shadow: bool) -> Option<Arc<Mesh>> { self.upload(verts, shadow, false) }
    fn upload(&mut self, verts: &[Vertex], shadow: bool, thin: bool) -> Option<Arc<Mesh>> {
        if verts.is_empty() { return None; }
        let (lo, hi) = verts.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), v| (lo.min(v.pos), hi.max(v.pos)));
        let buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(verts), usage: wgpu::BufferUsages::VERTEX });
        self.next_id += 1;
        Some(Arc::new(Mesh { id: self.next_id, buffer, count: verts.len() as u32, center: (lo + hi) / 2.0, radius: hi.distance(lo) / 2.0, shadow, thin }))
    }

    pub fn skin(&self, verts: &[SkinVertex]) -> Arc<Skin> {
        Arc::new(Skin { buffer: self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("skin"), contents: bytemuck::cast_slice(verts), usage: wgpu::BufferUsages::VERTEX }), count: verts.len() as u32 })
    }

    /// Render one item to a small texture for the interface.
    pub fn icon(&mut self, mesh: &Mesh, turn: Mat4) -> egui::TextureId {
        const SIDE: u32 = 128;
        let make = |format, samples, usage| self.device.create_texture(&wgpu::TextureDescriptor { label: Some("icon"), size: wgpu::Extent3d { width: SIDE, height: SIDE, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: samples, dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[] }).create_view(&Default::default());
        let target = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let (color, depth, out) = (make(ICON, SAMPLES, target), make(DEPTH, SAMPLES, target), make(ICON, 1, target | wgpu::TextureUsages::TEXTURE_BINDING));
        let r = mesh.radius * 0.98;
        let center = turn.transform_point3(mesh.center);
        let mut globals = Globals::zeroed();
        globals.view_proj = Mat4::orthographic_rh(-r, r, -r, r, 0.0, r * 4.0) * Mat4::look_at_rh(center + Vec3::Z * r * 2.0, center, Vec3::Y);
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
        self.queue.write_buffer(&self.instances, 0, bytemuck::bytes_of(&Instance { model: turn, tint: Vec4::ONE }));
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("icon"), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &color, depth_slice: None, resolve_target: Some(&out), ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Discard } })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &depth, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }), stencil_ops: None }), ..Default::default()
            });
            pass.set_pipeline(&self.icon); pass.set_bind_group(0, &self.globals_group, &[]); pass.set_vertex_buffer(0, mesh.buffer.slice(..)); pass.set_vertex_buffer(1, self.instances.slice(..)); pass.draw(0..mesh.count, 0..1);
        }
        self.queue.submit([enc.finish()]);
        self.ui.register_native_texture(&self.device, &out, wgpu::FilterMode::Linear)
    }
    pub fn free_icon(&mut self, id: egui::TextureId) { self.ui.free_texture(&id); }

    /// Paint the interface over a finished frame.
    pub fn paint(&mut self, ctx: &egui::Context, output: egui::FullOutput, out: &wgpu::TextureView, size: (u32, u32)) {
        let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: size.into(), pixels_per_point: output.pixels_per_point };
        let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
        for (id, delta) in &output.textures_delta.set { self.ui.update_texture(&self.device, &self.queue, *id, delta); }
        let mut enc = self.device.create_command_encoder(&Default::default());
        let extra = self.ui.update_buffers(&self.device, &self.queue, &mut enc, &jobs, &screen);
        {
            let pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("ui"), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: out, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })], ..Default::default() });
            self.ui.render(&mut pass.forget_lifetime(), &jobs, &screen);
        }
        self.queue.submit(extra.into_iter().chain([enc.finish()]));
        for id in &output.textures_delta.free { self.ui.free_texture(id); }
    }

    fn resize(&mut self, size: (u32, u32)) {
        if self.targets.as_ref().is_some_and(|t| t.size == size) { return; }
        let view = |s, f, n| texture_view(&self.device, s, f, n);
        let small = ((size.0 / 4).max(1), (size.1 / 4).max(1));
        let (scene, bloom) = (view(size, HDR, 1), [view(small, HDR, 1), view(small, HDR, 1)]);
        let group = |a: &wgpu::TextureView, b: &wgpu::TextureView| self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.post_layout, entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(a) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(b) }, wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) }] });
        let groups = [group(&scene, &scene), group(&bloom[0], &scene), group(&scene, &bloom[1])];
        self.targets = Some(Targets { size, color: view(size, HDR, SAMPLES), depth: view(size, DEPTH, SAMPLES), scene, bloom, groups });
    }

    pub fn render(&mut self, frame: &mut Frame, cam: &Camera, env: &Env, out: &wgpu::TextureView, size: (u32, u32)) {
        self.resize(((size.0 as f32 * self.scale) as u32 & !1, (size.1 as f32 * self.scale) as u32 & !1).max((2, 2)));
        let aspect = size.0 as f32 / size.1 as f32;
        let view = Mat4::look_to_rh(cam.eye, cam.dir, Vec3::Y);
        let (ty, tx) = ((cam.fov / 2.0).tan(), (cam.fov / 2.0).tan() * aspect);

        // Shadow camera, snapped to texels so edges do not shimmer while walking.
        let (l, texel) = (env.light, 2.0 * SHADOW_RANGE / SHADOW_SIZE as f32);
        let sx = Vec3::Y.cross(l).normalize();
        let sy = l.cross(sx);
        let snap = |axis: Vec3| axis * (env.focus.dot(axis) / texel).round() * texel;
        let center = snap(sx) + snap(sy) + l * env.focus.dot(l);
        let shadow = Mat4::orthographic_rh(-SHADOW_RANGE, SHADOW_RANGE, -SHADOW_RANGE, SHADOW_RANGE, 1.0, 300.0) * Mat4::look_at_rh(center + l * 150.0, center, Vec3::Y);

        frame.lights.sort_by(|a, b| a.0.distance(env.focus).total_cmp(&b.0.distance(env.focus)));
        frame.lights.truncate(MAX_LIGHTS);
        let mut globals = Globals {
            view_proj: Mat4::perspective_rh(cam.fov, aspect, 0.1, 1600.0) * view, shadow, inv_view: view.inverse(), eye: cam.eye.extend(env.time), light: l.extend(env.night), sun: env.sun.extend(env.fog), sun_col: env.sun_col.extend(0.0), ambient: env.ambient.extend(0.0),
            zenith: env.zenith.extend(tx), horizon: env.horizon.extend(ty), counts: env.focus.extend(frame.lights.len() as f32), light_pos: [Vec4::ZERO; MAX_LIGHTS], light_col: [Vec4::ZERO; MAX_LIGHTS],
        };
        for (i, (pos, radius, color)) in frame.lights.iter().enumerate() { globals.light_pos[i] = pos.extend(*radius); globals.light_col[i] = color.extend(0.0); }
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));

        let cloth = frame.bodies.len() as u32;
        let mut bodies: Vec<BodyData> = frame.bodies.iter().map(|b| b.1).collect();
        bodies.push(BodyData { look: Look::default(), base: frame.joints.len() as u32 });
        frame.joints.push(Mat4::IDENTITY);
        self.queue.write_buffer(&self.bodies, 0, bytemuck::cast_slice(&bodies));
        frame.cloth.truncate(MAX_CLOTH);
        self.queue.write_buffer(&self.joints, 0, bytemuck::cast_slice(&frame.joints));
        self.queue.write_buffer(&self.cloth, 0, bytemuck::cast_slice(&frame.cloth));

        // Cull per pass into one shared instance buffer.
        let (kx, ky) = (1f32.hypot(tx), 1f32.hypot(ty));
        let in_view = |p: Vec3, r: f32| { let v = view.transform_point3(p); let z = -v.z; z > -r && v.x.abs() - z * tx < r * kx && v.y.abs() - z * ty < r * ky };
        let in_shadow = |p: Vec3, r: f32| { let d = p - center; d.dot(sx).abs() < SHADOW_RANGE + r && d.dot(sy).abs() < SHADOW_RANGE + r };
        let mut data: Vec<Instance> = vec![Instance { model: Mat4::IDENTITY, tint: Vec4::ONE }];
        let mut cull = |visible: &dyn Fn(Vec3, f32) -> bool, shadow_pass: bool| {
            let mut calls = Vec::with_capacity(frame.solid.len());
            for (mesh, list) in frame.solid.values().filter(|(m, _)| m.shadow || !shadow_pass) {
                let start = data.len() as u32;
                data.extend(list.iter().filter(|i| { if shadow_pass && i.tint.w > 19.0 { return false; } let scale = i.model.x_axis.length().max(i.model.y_axis.length()).max(i.model.z_axis.length()); visible(i.model.transform_point3(mesh.center), mesh.radius * scale) }));
                if data.len() as u32 > start { calls.push((mesh.clone(), start..data.len() as u32)); }
            }
            calls
        };
        let shadow_calls = cull(&in_shadow, true);
        let (thin_calls, main_calls): (Vec<_>, Vec<_>) = cull(&in_view, false).into_iter().partition(|(m, _)| m.thin);
        let water_calls: Vec<_> = frame.water.iter().filter(|m| in_view(m.center, m.radius)).map(|m| (m.clone(), 0..1)).collect();
        if (data.len() * size_of::<Instance>()) as u64 > self.instances.size() { self.instances = instance_buffer(&self.device, data.len().next_power_of_two()); }
        self.queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&data));
        self.triangles = shadow_calls.iter().chain(&main_calls).chain(&thin_calls).chain(&water_calls).map(|(m, r)| u64::from(m.count / 3) * u64::from(r.end - r.start)).sum();

        let t = self.targets.as_ref().unwrap();
        let mut enc = self.device.create_command_encoder(&Default::default());
        let draw = |pass: &mut wgpu::RenderPass, calls: &[(Arc<Mesh>, std::ops::Range<u32>)]| { for (m, r) in calls { pass.set_vertex_buffer(0, m.buffer.slice(..)); pass.draw(0..m.count, r.clone()); } };
        let skins = |pass: &mut wgpu::RenderPass| {
            pass.set_vertex_buffer(1, self.bodies.slice(..));
            for (i, (s, _)) in (0..).zip(&frame.bodies) { pass.set_vertex_buffer(0, s.buffer.slice(..)); pass.draw(0..s.count, i..i + 1); }
            if !frame.cloth.is_empty() { pass.set_vertex_buffer(0, self.cloth.slice(..)); pass.draw(0..frame.cloth.len() as u32, cloth..cloth + 1); }
        };
        let depth = |view| Some(wgpu::RenderPassDepthStencilAttachment { view, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("shadow"), depth_stencil_attachment: depth(&self.shadow_view), ..Default::default() });
            pass.set_pipeline(&self.shadow); pass.set_bind_group(0, &self.globals_group, &[]); pass.set_vertex_buffer(1, self.instances.slice(..));
            draw(&mut pass, &shadow_calls);
            pass.set_pipeline(&self.skin_shadow); pass.set_bind_group(2, &self.joints_group, &[]); skins(&mut pass);
        }
        let color = |view, resolve_target, store| [Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store } })];
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("scene"), color_attachments: &color(&t.color, Some(&t.scene), wgpu::StoreOp::Discard), depth_stencil_attachment: depth(&t.depth), ..Default::default() });
            pass.set_bind_group(0, &self.globals_group, &[]); pass.set_bind_group(1, &self.shadow_group, &[]); pass.set_vertex_buffer(1, self.instances.slice(..));
            pass.set_pipeline(&self.main); draw(&mut pass, &main_calls);
            pass.set_pipeline(&self.thin); draw(&mut pass, &thin_calls);
            pass.set_pipeline(&self.skin); pass.set_bind_group(2, &self.joints_group, &[]); skins(&mut pass);
            pass.set_pipeline(&self.sky); pass.draw(0..3, 0..1);
            pass.set_vertex_buffer(1, self.instances.slice(..)); pass.set_pipeline(&self.water); draw(&mut pass, &water_calls);
        }
        for (i, target) in [&t.bloom[0], &t.bloom[1], out].into_iter().enumerate() {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("post"), color_attachments: &color(target, None, wgpu::StoreOp::Store), ..Default::default() });
            pass.set_pipeline(&self.post[i]); pass.set_bind_group(0, &t.groups[i], &[]); pass.set_bind_group(1, &self.globals_group, &[]); pass.draw(0..3, 0..1);
        }
        self.queue.submit([enc.finish()]);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn wait(&self) { let _ = self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }); }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn offscreen(&self, (width, height): (u32, u32)) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor { label: None, size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: self.format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[] })
    }
    #[cfg(not(target_arch = "wasm32"))]
    /// Read an offscreen RGBA texture back. Width must be a multiple of 64.
    pub fn read(&self, tex: &wgpu::Texture) -> Vec<u8> {
        let size = tex.size();
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: u64::from(size.width * size.height * 4), usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(tex.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size.width * 4), rows_per_image: None } }, size);
        self.queue.submit([enc.finish()]);
        buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map screenshot"));
        self.wait();
        buf.slice(..).get_mapped_range().to_vec()
    }
}

fn instance_buffer(device: &wgpu::Device, count: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor { label: Some("instances"), size: (count * size_of::<Instance>()) as u64, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
}
fn texture_view(device: &wgpu::Device, (width, height): (u32, u32), format: wgpu::TextureFormat, sample_count: u32) -> wgpu::TextureView {
    let usage = if sample_count > 1 { wgpu::TextureUsages::RENDER_ATTACHMENT } else { wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING };
    device.create_texture(&wgpu::TextureDescriptor { label: None, size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count, dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[] }).create_view(&Default::default())
}
