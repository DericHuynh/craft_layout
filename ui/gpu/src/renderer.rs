//! The renderer: draws a frame's passes (`encode`) into a texture that keeps
//! its pixels between frames. A frame is one render pass over that texture,
//! each run of instances under its damage rectangle's scissor, so pixels
//! outside the damage are never touched; it loads the texture, or clears it
//! when the damage is all of it. Before it, each layer is a render pass over
//! a texture holding just the layer's pixels, cleared as it begins, in the
//! order the layers closed. A tiled GPU (every phone's) loads and stores a
//! pass's whole attachment whatever the scissor, so the number of passes,
//! not of draws, is what a frame costs in memory traffic. Coverage is
//! analytic, so no pass needs multisampling.

use crate::encode::{self, Frame, STRIDE};
use crate::outlines::Outlines;
use craft_ui::damage::IRect;
use craft_ui::paint::Scene;
use craft_ui::style::Rgba;
use craft_ui::text::FontKey;

/// The format of the frame texture and of layers: 8-bit RGBA, blended as
/// the 2D canvas blends, in the colors' own encoding.
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// A texture the renderer can draw a frame into, read back and copy from.
pub fn frame_texture(device: &wgpu::Device, width: u32, height: u32, label: &str) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

struct Buffer {
    buffer: wgpu::Buffer,
    capacity: u64,
    usage: wgpu::BufferUsages,
    label: &'static str,
}

impl Buffer {
    fn new(device: &wgpu::Device, label: &'static str, usage: wgpu::BufferUsages, capacity: u64) -> Self {
        let capacity = capacity.max(256).next_power_of_two();
        let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: capacity, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        Self { buffer, capacity, usage, label }
    }

    /// Room for `bytes`; whether the buffer was replaced.
    fn reserve(&mut self, device: &wgpu::Device, bytes: u64) -> bool {
        if bytes <= self.capacity {
            return false;
        }
        *self = Self::new(device, self.label, self.usage, bytes);
        true
    }
}

/// What the last [`Renderer::render`] sent the GPU.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    /// Damage rectangles drawn.
    pub damage: u32,
    /// Pixels in them.
    pub damage_pixels: u64,
    pub render_passes: u32,
    pub draw_calls: u32,
    pub instances: u32,
    /// Instances, clips, stops and new outline words written.
    pub upload_bytes: u64,
    /// Fragments shaded: each instance's box inside its scissor.
    pub fragments: u64,
    /// Pixels of the attachments the render passes load and store: a tiled
    /// GPU moves a whole attachment per pass, whatever the scissor.
    pub attachment_pixels: u64,
    /// Fragments by instance kind (fill, gradient, shadow, inset, border,
    /// fill path, stroke path, composite).
    pub fragments_by_kind: [u64; 8],
    /// Render passes into the frame's texture.
    pub main_passes: u32,
    /// Layer textures kept for reuse, and their pixels.
    pub layer_textures: u32,
    pub layer_texture_pixels: u64,
}

/// The view uniforms: one per target, at offsets a dynamic binding takes.
const VIEW_STRIDE: u64 = 256;

/// A texture layers are drawn into, reused across frames.
struct LayerTexture {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    bind: wgpu::BindGroup,
    size: (u32, u32),
    /// The frame it last held a layer in.
    used: u64,
}

/// Draws craft_ui frames on a wgpu device.
pub struct Renderer {
    /// Boxes blended, glyphs and paths blended, and clears.
    blend: wgpu::RenderPipeline,
    blend_path: wgpu::RenderPipeline,
    replace: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    layer_layout: wgpu::BindGroupLayout,
    uniforms: Buffer,
    instances: Buffer,
    clips: Buffer,
    stops: Buffer,
    data: Buffer,
    bind: Option<wgpu::BindGroup>,
    /// What the outline buffer holds (a prefix of `outlines.words`).
    uploaded: usize,
    outlines: Outlines,
    /// A 1 × 1 texture to bind when no layer is sampled.
    empty: (wgpu::Texture, wgpu::BindGroup),
    layers: Vec<LayerTexture>,
    frames: u64,
    pub stats: Stats,
}

impl Renderer {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("craft_ui shader"), source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()) });
        let storage = |binding: u32, visibility: wgpu::ShaderStages| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let both = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("craft_ui data"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: both, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: wgpu::BufferSize::new(16) }, count: None },
                storage(1, both),
                storage(2, wgpu::ShaderStages::FRAGMENT),
                storage(3, wgpu::ShaderStages::FRAGMENT),
                storage(4, wgpu::ShaderStages::FRAGMENT),
            ],
        });
        let layer_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("craft_ui layer"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("craft_ui"), bind_group_layouts: &[Some(&layout), Some(&layer_layout)], immediate_size: 0 });
        let pipeline = |blend: Option<wgpu::BlendState>, entry: &str, label: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format: FORMAT, blend, write_mask: wgpu::ColorWrites::ALL })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let blend = pipeline(Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), "fs_box", "craft_ui boxes");
        let blend_path = pipeline(Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), "fs_path", "craft_ui paths");
        let replace = pipeline(None, "fs_box", "craft_ui replace");
        let storage_usage = wgpu::BufferUsages::STORAGE;
        let empty_texture = frame_texture(device, 1, 1, "craft_ui empty layer");
        let empty_bind = layer_bind(device, &layer_layout, &empty_texture.create_view(&Default::default()));
        Self {
            blend,
            blend_path,
            replace,
            layout,
            layer_layout,
            uniforms: Buffer::new(device, "craft_ui views", wgpu::BufferUsages::UNIFORM, VIEW_STRIDE * 8),
            instances: Buffer::new(device, "craft_ui instances", storage_usage, 1 << 16),
            clips: Buffer::new(device, "craft_ui clips", storage_usage, 1 << 12),
            stops: Buffer::new(device, "craft_ui stops", storage_usage, 1 << 12),
            data: Buffer::new(device, "craft_ui outlines", storage_usage, 1 << 20),
            bind: None,
            uploaded: 0,
            outlines: Outlines::default(),
            empty: (empty_texture, empty_bind),
            layers: Vec::new(),
            frames: 0,
            stats: Stats::default(),
        }
    }

    /// Draw `passes` (device rectangles and the operations meeting each)
    /// into `target`, a `size` texture made by [`frame_texture`], at `dpr`
    /// device pixels per logical pixel. Pixels outside the passes keep
    /// what they hold. `glyph(font, id)` gives a glyph's outline (ems, y
    /// up) the first time it is drawn.
    pub fn render(
        &mut self, device: &wgpu::Device, queue: &wgpu::Queue, target: &wgpu::Texture, passes: &[(IRect, &Scene)], background: Rgba, dpr: f32,
        glyph: &mut dyn FnMut(FontKey, u32) -> Vec<f32>,
    ) {
        let size = (target.width(), target.height());
        let before = self.uploaded;
        let frame = encode::encode(passes, background, size, dpr, &mut self.outlines, glyph);
        self.stats = Stats {
            damage: passes.len() as u32,
            damage_pixels: passes.iter().map(|(r, _)| (r.x1 - r.x0).max(0) as u64 * (r.y1 - r.y0).max(0) as u64).sum(),
            draw_calls: frame.draws.len() as u32,
            instances: (frame.instances.len() / STRIDE) as u32,
            upload_bytes: 4 * (frame.instances.len() + frame.clips.len() + frame.stops.len() + self.outlines.words.len().saturating_sub(before)) as u64,
            fragments: frame.draws.iter().map(|d| {
                let [sx0, sy0, sx1, sy1] = d.scissor.map(|v| v as f32);
                frame.instances[d.first as usize * STRIDE..(d.first + d.count) as usize * STRIDE].chunks(STRIDE).map(|b| ((b[2].min(sx1) - b[0].max(sx0)).max(0.0) * (b[3].min(sy1) - b[1].max(sy0)).max(0.0)) as u64).sum::<u64>()
            }).sum(),
            ..Stats::default()
        };
        for d in &frame.draws {
            let [sx0, sy0, sx1, sy1] = d.scissor.map(|v| v as f32);
            for b in frame.instances[d.first as usize * STRIDE..(d.first + d.count) as usize * STRIDE].chunks(STRIDE) {
                let area = ((b[2].min(sx1) - b[0].max(sx0)).max(0.0) * (b[3].min(sy1) - b[1].max(sy0)).max(0.0)) as u64;
                if let Some(slot) = self.stats.fragments_by_kind.get_mut(b[10].to_bits() as usize) {
                    *slot += area;
                }
            }
        }
        if frame.draws.is_empty() && frame.clear.is_none() {
            return;
        }
        self.frames += 1;
        // A texture for each layer that drew, and the views: the target's
        // size and origin in device pixels, the frame's first.
        let mut views = vec![[size.0 as f32, size.1 as f32, 0.0, 0.0]];
        let mut slots = Vec::with_capacity(frame.layers.len());
        for rect in &frame.layers {
            let need = (rect[2].saturating_sub(rect[0]), rect[3].saturating_sub(rect[1]));
            let slot = (need.0 > 0 && need.1 > 0).then(|| self.layer_texture(device, need));
            // The texture's own size, which is the pass's viewport (it may
            // be larger than the layer): device pixel `origin + q` is
            // texel `q` in both the draws and the composite.
            let texture = slot.map_or((1, 1), |slot| self.layers[slot].size);
            slots.push(slot);
            views.push([texture.0 as f32, texture.1 as f32, rect[0] as f32, rect[1] as f32]);
        }
        self.upload(device, queue, &frame, &views);
        let target_view = target.create_view(&Default::default());
        let Some(bind) = &self.bind else { return };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("craft_ui frame") });
        // Each layer once it is complete (the layers inside it drawn and
        // composited), the frame's texture last.
        let passes = frame.order.iter().map(|&id| id + 1).chain([0]);
        for target_id in passes {
            let (view, size, origin, load) = if target_id == 0 {
                let load = match frame.clear {
                    Some([r, g, b, a]) => wgpu::LoadOp::Clear(wgpu::Color { r: f64::from(r * a), g: f64::from(g * a), b: f64::from(b * a), a: f64::from(a) }),
                    None => wgpu::LoadOp::Load,
                };
                (&target_view, size, (0, 0), load)
            } else {
                let Some(slot) = slots[target_id as usize - 1] else { continue };
                let rect = frame.layers[target_id as usize - 1];
                let layer = &self.layers[slot];
                (&layer.view, layer.size, (rect[0], rect[1]), wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT))
            };
            self.stats.render_passes += 1;
            self.stats.main_passes += u32::from(target_id == 0);
            self.stats.attachment_pixels += u64::from(size.0) * u64::from(size.1);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(if target_id == 0 { "craft_ui frame" } else { "craft_ui layer" }),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, bind, &[(u64::from(target_id) * VIEW_STRIDE) as u32]);
            let mut scissor = None;
            for draw in frame.draws.iter().filter(|d| d.target == target_id) {
                // The run's damage rectangle, in the target's own pixels.
                let [x0, y0, x1, y1] = draw.scissor;
                let (x0, y0) = (x0.max(origin.0) - origin.0, y0.max(origin.1) - origin.1);
                let (x1, y1) = ((x1.saturating_sub(origin.0)).min(size.0), (y1.saturating_sub(origin.1)).min(size.1));
                if x1 <= x0 || y1 <= y0 {
                    continue;
                }
                if scissor != Some([x0, y0, x1, y1]) {
                    pass.set_scissor_rect(x0, y0, x1 - x0, y1 - y0);
                    scissor = Some([x0, y0, x1, y1]);
                }
                pass.set_pipeline(if draw.replace { &self.replace } else if draw.path { &self.blend_path } else { &self.blend });
                let layer = match draw.source {
                    encode::NONE => &self.empty.1,
                    source => match slots.get(source as usize - 1).copied().flatten() {
                        Some(slot) => &self.layers[slot].bind,
                        None => continue,
                    },
                };
                pass.set_bind_group(1, layer, &[]);
                pass.draw(0..6, draw.first..draw.first + draw.count);
            }
        }
        queue.submit([encoder.finish()]);
        // Textures no layer has used for a while go.
        let frames = self.frames;
        self.layers.retain(|layer| frames - layer.used < 120);
        self.stats.layer_textures = self.layers.len() as u32;
        self.stats.layer_texture_pixels = self.layers.iter().map(|l| u64::from(l.size.0) * u64::from(l.size.1)).sum();
    }

    /// A layer texture of at least `need` pixels not yet holding a layer
    /// this frame: the smallest kept one, or a new one a little larger than
    /// asked, so a growing layer does not make one every frame.
    fn layer_texture(&mut self, device: &wgpu::Device, need: (u32, u32)) -> usize {
        let frames = self.frames;
        let free = self.layers.iter().enumerate().filter(|(_, l)| l.used != frames && l.size.0 >= need.0 && l.size.1 >= need.1).min_by_key(|(_, l)| u64::from(l.size.0) * u64::from(l.size.1)).map(|(i, _)| i);
        let index = free.unwrap_or_else(|| {
            let limit = device.limits().max_texture_dimension_2d;
            let size = (need.0.next_multiple_of(128).min(limit), need.1.next_multiple_of(128).min(limit));
            let texture = frame_texture(device, size.0, size.1, "craft_ui layer");
            let view = texture.create_view(&Default::default());
            let bind = layer_bind(device, &self.layer_layout, &view);
            self.layers.push(LayerTexture { _texture: texture, view, bind, size, used: 0 });
            self.layers.len() - 1
        });
        self.layers[index].used = frames;
        index
    }

    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, frame: &Frame, views: &[[f32; 4]]) {
        let bytes = |words: usize| (words.max(1) * 4) as u64;
        let mut rebind = self.bind.is_none();
        rebind |= self.uniforms.reserve(device, views.len() as u64 * VIEW_STRIDE);
        rebind |= self.instances.reserve(device, bytes(frame.instances.len()));
        rebind |= self.clips.reserve(device, bytes(frame.clips.len()));
        rebind |= self.stops.reserve(device, bytes(frame.stops.len()));
        let outline_words = self.outlines.words.len();
        if self.data.reserve(device, bytes(outline_words)) {
            rebind = true;
            self.uploaded = 0;
        }
        let mut padded = vec![0.0f32; views.len() * (VIEW_STRIDE as usize / 4)];
        for (i, view) in views.iter().enumerate() {
            padded[i * (VIEW_STRIDE as usize / 4)..][..4].copy_from_slice(view);
        }
        queue.write_buffer(&self.uniforms.buffer, 0, bytemuck::cast_slice(&padded));
        if !frame.instances.is_empty() {
            queue.write_buffer(&self.instances.buffer, 0, bytemuck::cast_slice(&frame.instances));
        }
        if !frame.clips.is_empty() {
            queue.write_buffer(&self.clips.buffer, 0, bytemuck::cast_slice(&frame.clips));
        }
        if !frame.stops.is_empty() {
            queue.write_buffer(&self.stops.buffer, 0, bytemuck::cast_slice(&frame.stops));
        }
        if outline_words > self.uploaded {
            // Only what was added since: records are appended, never changed.
            let from = self.uploaded;
            queue.write_buffer(&self.data.buffer, (from * 4) as u64, bytemuck::cast_slice(&self.outlines.words[from..]));
            self.uploaded = outline_words;
        }
        if rebind {
            fn entry(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
                wgpu::BindGroupEntry { binding, resource: buffer.as_entire_binding() }
            }
            self.bind = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("craft_ui data"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.uniforms.buffer, offset: 0, size: wgpu::BufferSize::new(16) }) },
                    entry(1, &self.instances.buffer), entry(2, &self.clips.buffer), entry(3, &self.data.buffer), entry(4, &self.stops.buffer)],
            }));
        }
        debug_assert_eq!(frame.instances.len() % STRIDE, 0);
    }
}

fn layer_bind(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, view: &wgpu::TextureView) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("craft_ui layer"), layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }] })
}
