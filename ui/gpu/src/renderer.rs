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
//!
//! A frame may draw several targets (the canvas and a compositor's tiles):
//! they are jobs of one batch (`record`), encoded together, uploaded once
//! through a staging belt into shared buffers (each job's instances, clips
//! and stops at their own offsets, bound with dynamic offsets), recorded
//! into one command encoder and submitted once.

use crate::atlas;
use crate::encode::{self, Frame, STRIDE};
use crate::outlines::Outlines;
use craft_ui::render::damage::IRect;
use craft_ui::render::Scene;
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

/// What `frame` (encoded from `passes`) sends the GPU, before its passes.
fn stats_of(frame: &Frame, passes: &[(IRect, &Scene)]) -> Stats {
    let mut stats = Stats {
        damage: passes.len() as u32,
        damage_pixels: passes.iter().map(|(r, _)| (r.x1 - r.x0).max(0) as u64 * (r.y1 - r.y0).max(0) as u64).sum(),
        draw_calls: frame.draws.len() as u32,
        instances: (frame.instances.len() / STRIDE) as u32,
        upload_bytes: 4 * (frame.instances.len() + frame.clips.len() + frame.stops.len()) as u64,
        ..Stats::default()
    };
    for d in &frame.draws {
        let [sx0, sy0, sx1, sy1] = d.scissor.map(|v| v as f32);
        for b in frame.instances[d.first as usize * STRIDE..(d.first + d.count) as usize * STRIDE].chunks(STRIDE) {
            let area = ((b[2].min(sx1) - b[0].max(sx0)).max(0.0) * (b[3].min(sy1) - b[1].max(sy0)).max(0.0)) as u64;
            stats.fragments += area;
            if let Some(slot) = stats.fragments_by_kind.get_mut(b[10].to_bits() as usize) {
                *slot += area;
            }
        }
    }
    stats
}

impl Stats {
    fn plus(self, o: &Stats) -> Stats {
        let mut kinds = self.fragments_by_kind;
        for (a, b) in kinds.iter_mut().zip(o.fragments_by_kind) {
            *a += b;
        }
        Stats {
            damage: self.damage + o.damage,
            damage_pixels: self.damage_pixels + o.damage_pixels,
            render_passes: self.render_passes + o.render_passes,
            draw_calls: self.draw_calls + o.draw_calls,
            instances: self.instances + o.instances,
            upload_bytes: self.upload_bytes + o.upload_bytes,
            fragments: self.fragments + o.fragments,
            attachment_pixels: self.attachment_pixels + o.attachment_pixels,
            fragments_by_kind: kinds,
            main_passes: self.main_passes + o.main_passes,
            layer_textures: o.layer_textures,
            layer_texture_pixels: o.layer_texture_pixels,
        }
    }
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
    /// Boxes, direct paths, coverage rasterization, cached glyphs and clears.
    blend: wgpu::RenderPipeline,
    blend_path: wgpu::RenderPipeline,
    mask: wgpu::RenderPipeline,
    glyph: wgpu::RenderPipeline,
    glyph_cache: Option<atlas::Atlas>,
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
    /// Images (`craft_ui::image`) by id: the version uploaded (`None` for
    /// an external surface the host registered), and their bindings.
    images: std::collections::HashMap<u32, (Option<u32>, Option<wgpu::Texture>, wgpu::BindGroup)>,
    layers: Vec<LayerTexture>,
    frames: u64,
    /// Uploads, through mapped staging buffers reused across frames.
    belt: wgpu::util::StagingBelt,
    /// The binding sizes the bind group was made with (instances, clips,
    /// stops), in bytes.
    bound: (u64, u64, u64),
    /// Storage offsets must be multiples of this.
    align: u64,
    pub stats: Stats,
    /// Each job's stats in the last batch.
    pub job_stats: Vec<Stats>,
    /// What pixel moves copy through (`move_pixels`), as large as the
    /// largest target moved in.
    scratch: Option<wgpu::Texture>,
}

/// One target a batch draws: `passes` (device rectangles in its space and
/// the operations meeting each) into `target`, which holds device pixels
/// from `origin`.
pub struct Job<'a> {
    pub target: &'a wgpu::Texture,
    pub origin: (u32, u32),
    pub passes: Vec<(IRect, &'a Scene)>,
    pub background: Rgba,
    /// Each pass clears its rectangle to `background` first (else it draws
    /// over what is there).
    pub clear: bool,
}

impl Renderer {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("craft_ui shader"), source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()) });
        let storage = |binding: u32, visibility: wgpu::ShaderStages, dynamic: bool| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: dynamic, min_binding_size: None },
            count: None,
        };
        let both = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("craft_ui data"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: both, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: wgpu::BufferSize::new(16) }, count: None },
                // Each job's instances, clips and stops: dynamic offsets.
                storage(1, both, true),
                storage(2, wgpu::ShaderStages::FRAGMENT, true),
                // Outlines: appended once, shared by every job.
                storage(3, wgpu::ShaderStages::FRAGMENT, false),
                storage(4, wgpu::ShaderStages::FRAGMENT, true),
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
        let pipeline = |blend: Option<wgpu::BlendState>, entry: &str, label: &str, format| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some(if entry == "fs_solid" { "vs_solid" } else { "vs" }), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let blend = pipeline(Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), "fs_box", "craft_ui boxes", FORMAT);
        let blend_path = pipeline(Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), "fs_path", "craft_ui paths", FORMAT);
        let replace = pipeline(None, "fs_solid", "craft_ui replace", FORMAT);
        let storage_usage = wgpu::BufferUsages::STORAGE;
        let empty_texture = frame_texture(device, 1, 1, "craft_ui empty layer");
        let empty_bind = layer_bind(device, &layer_layout, &empty_texture.create_view(&Default::default()));
        Self {
            blend,
            blend_path,
            mask: pipeline(None, "fs_glyph_mask", "craft_ui glyph raster", wgpu::TextureFormat::R32Float),
            glyph: pipeline(Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), "fs_glyph", "craft_ui cached glyphs", FORMAT),
            glyph_cache: Some(atlas::Atlas::default()),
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
            images: std::collections::HashMap::new(),
            layers: Vec::new(),
            frames: 0,
            belt: wgpu::util::StagingBelt::new(device.clone(), 1 << 20),
            bound: (0, 0, 0),
            align: u64::from(device.limits().min_storage_buffer_offset_alignment).max(16),
            stats: Stats::default(),
            job_stats: Vec::new(),
            scratch: None,
        }
    }

    /// Disable the coverage cache to release its texture and rasterize
    /// directly. The append-only outline records remain valid in either mode.
    pub fn set_glyph_cache(&mut self, enabled: bool) {
        if enabled {
            self.glyph_cache.get_or_insert_default();
        } else {
            self.glyph_cache = None;
        }
    }

    /// Reuse and capacity counters for the most recent submission.
    pub fn glyph_cache_stats(&self) -> crate::GlyphCacheStats {
        self.glyph_cache.as_ref().map_or(Default::default(), |cache| cache.stats)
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
        self.render_at(device, queue, target, (0, 0), passes, background, dpr, glyph);
    }

    /// A frame of the canvas: its pixel moves (`Frame::moves`), then its
    /// passes, in one submission.
    #[allow(clippy::too_many_arguments)]
    pub fn render_frame(
        &mut self, device: &wgpu::Device, queue: &wgpu::Queue, target: &wgpu::Texture, moves: &[craft_ui::render::PixelMove], passes: &[(IRect, &Scene)], background: Rgba, dpr: f32,
        glyph: &mut dyn FnMut(FontKey, u32) -> Vec<f32>,
    ) {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("craft_ui frame") });
        self.move_pixels(device, &mut encoder, target, moves);
        let jobs = [Job { target, origin: (0, 0), passes: passes.to_vec(), background, clear: true }];
        self.record(device, &mut encoder, &jobs, dpr, glyph);
        self.submit(queue, encoder);
    }

    /// Copy each move's source to its destination in `target`. Every move
    /// reads `target` as it was: the sources go into a scratch texture
    /// first, then each comes back `by` on. Whole texels, so exact.
    pub fn move_pixels(&mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, target: &wgpu::Texture, moves: &[craft_ui::render::PixelMove]) {
        let (width, height) = (target.width() as i32, target.height() as i32);
        let whole = IRect { x0: 0, y0: 0, x1: width, y1: height };
        // Inside the target at both ends (the engine keeps them so).
        let moves: Vec<(IRect, (i32, i32))> = moves
            .iter()
            .filter_map(|m| {
                let back = IRect { x0: whole.x0 - m.by.0, y0: whole.y0 - m.by.1, x1: whole.x1 - m.by.0, y1: whole.y1 - m.by.1 };
                let src = craft_ui::render::damage::intersection(&craft_ui::render::damage::intersection(&m.src, &whole), &back);
                (!craft_ui::render::damage::is_empty(&src)).then_some((src, m.by))
            })
            .collect();
        if moves.is_empty() {
            return;
        }
        if self.scratch.as_ref().is_none_or(|t| t.width() < target.width() || t.height() < target.height()) {
            let (w, h) = self.scratch.as_ref().map_or((0, 0), |t| (t.width(), t.height()));
            self.scratch = Some(frame_texture(device, w.max(target.width()), h.max(target.height()), "craft_ui pixel moves"));
        }
        let scratch = self.scratch.as_ref().expect("made above");
        let copy = |encoder: &mut wgpu::CommandEncoder, from: &wgpu::Texture, to: &wgpu::Texture, r: IRect, (dx, dy): (i32, i32)| {
            encoder.copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo { texture: from, mip_level: 0, origin: wgpu::Origin3d { x: r.x0 as u32, y: r.y0 as u32, z: 0 }, aspect: wgpu::TextureAspect::All },
                wgpu::TexelCopyTextureInfo { texture: to, mip_level: 0, origin: wgpu::Origin3d { x: (r.x0 + dx) as u32, y: (r.y0 + dy) as u32, z: 0 }, aspect: wgpu::TextureAspect::All },
                wgpu::Extent3d { width: (r.x1 - r.x0) as u32, height: (r.y1 - r.y0) as u32, depth_or_array_layers: 1 },
            );
        };
        for &(src, _) in &moves {
            copy(encoder, target, scratch, src, (0, 0));
        }
        for &(src, by) in &moves {
            copy(encoder, scratch, target, src, by);
        }
    }

    /// `render` into a target holding device pixels `origin` to `origin +
    /// size`: a layer's tile, whose passes are in the layer's space.
    #[allow(clippy::too_many_arguments)]
    pub fn render_at(
        &mut self, device: &wgpu::Device, queue: &wgpu::Queue, target: &wgpu::Texture, origin: (u32, u32), passes: &[(IRect, &Scene)], background: Rgba, dpr: f32,
        glyph: &mut dyn FnMut(FontKey, u32) -> Vec<f32>,
    ) {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("craft_ui frame") });
        let jobs = [Job { target, origin, passes: passes.to_vec(), background, clear: true }];
        self.record(device, &mut encoder, &jobs, dpr, glyph);
        self.submit(queue, encoder);
    }

    /// Use `view` for external image `id` (`craft_ui::image::external`): a
    /// texture the host renders into (a video decoder's, another
    /// renderer's). It is sampled where the image is drawn, with no copy.
    pub fn set_external_image(&mut self, device: &wgpu::Device, id: u32, view: &wgpu::TextureView) {
        let bind = layer_bind(device, &self.layer_layout, view);
        self.images.insert(id, (None, None, bind));
    }

    /// Image `id`'s texture, uploaded if new or changed since.
    fn ensure_image(&mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, id: u32) {
        use wgpu::util::DeviceExt;
        let image = craft_ui::image::ImageId(id);
        if craft_ui::image::is_external(image) { return; }
        let version = craft_ui::image::version(image);
        if self.images.get(&id).is_some_and(|(v, _, _)| *v == Some(version)) { return; }
        let (Some((w, h)), Some(pixels)) = (craft_ui::image::size(image), craft_ui::image::pixels(image)) else { return };
        if w == 0 || h == 0 { return; }
        // Rows padded to the copy alignment.
        let row = w as usize * 4;
        let padded = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize);
        let mut bytes = vec![0u8; padded * h as usize];
        for y in 0..h as usize { bytes[y * padded..y * padded + row].copy_from_slice(&pixels[y * row..(y + 1) * row]); }
        let staging = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("craft_ui image upload"), contents: &bytes, usage: wgpu::BufferUsages::COPY_SRC });
        let texture = match self.images.remove(&id) {
            Some((_, Some(texture), _)) if texture.width() == w && texture.height() == h => texture,
            _ => frame_texture(device, w, h, "craft_ui image"),
        };
        encoder.copy_buffer_to_texture(
            wgpu::TexelCopyBufferInfo { buffer: &staging, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded as u32), rows_per_image: Some(h) } },
            texture.as_image_copy(),
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.stats.upload_bytes += (row * h as usize) as u64;
        let bind = layer_bind(device, &self.layer_layout, &texture.create_view(&Default::default()));
        self.images.insert(id, (Some(version), Some(texture), bind));
    }

    /// Write `bytes` into `target` at `offset` through the staging belt,
    /// as a copy recorded in `encoder` (before what it records next).
    pub fn upload(&mut self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::Buffer, offset: u64, bytes: &[u8]) {
        let Some(size) = wgpu::BufferSize::new((bytes.len() as u64).next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT)) else { return };
        let mut view = self.belt.write_buffer(encoder, target, offset, size);
        view.slice(..bytes.len()).copy_from_slice(bytes);
    }

    /// Finish `encoder` and submit it: the batch's one submission.
    pub fn submit(&mut self, queue: &wgpu::Queue, encoder: wgpu::CommandEncoder) {
        self.belt.finish();
        queue.submit([encoder.finish()]);
        self.belt.recall();
        if let Some(cache) = &mut self.glyph_cache {
            cache.submitted();
        }
    }

    /// Encode `jobs`, upload them, and record their passes into `encoder`,
    /// in order (each job's layers first, then its target). Submit with
    /// [`Renderer::submit`] after anything else the frame records.
    pub fn record(
        &mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, jobs: &[Job<'_>], dpr: f32,
        glyph: &mut dyn FnMut(FontKey, u32) -> Vec<f32>,
    ) {
        let before = self.uploaded;
        let mut frames: Vec<Frame> = jobs.iter().map(|job| encode::encode_at(&job.passes, job.background, (job.target.width(), job.target.height()), job.origin, dpr, job.clear, &mut self.outlines, glyph)).collect();
        let masks = self.glyph_cache.as_mut().map(|c| c.prepare(&mut frames)).unwrap_or_default();
        self.job_stats = frames.iter().zip(jobs).map(|(frame, job)| stats_of(frame, &job.passes)).collect();
        self.stats = self.job_stats.iter().fold(Stats::default(), |a, b| a.plus(b));
        self.stats.upload_bytes += 4 * self.outlines.words.len().saturating_sub(before) as u64;
        // Misses share a single extra view of the instance buffer. They
        // are all rasterized before the first job samples a cached glyph.
        let mask_bytes = std::mem::size_of_val(masks.as_slice()) as u64;
        self.stats.upload_bytes += mask_bytes;
        // Each job's views (its target, then its layers' textures) and
        // where its data goes in the shared buffers.
        let align = self.align;
        let mut views: Vec<[f32; 4]> = Vec::new();
        let mut plans = Vec::with_capacity(jobs.len());
        let (mut at_inst, mut at_clip, mut at_stop) = (0u64, 0u64, 0u64);
        let _ = &mut at_inst;
        let (mut max_inst, mut max_clip, mut max_stop) = (16u64, 16u64, 16u64);
        // The images the frames draw: uploaded once per version; an
        // external one is the texture its host registered, never copied.
        for frame in &frames {
            for draw in &frame.draws {
                if draw.source != encode::NONE && draw.source & encode::IMAGE_SOURCE != 0 {
                    self.ensure_image(device, encoder, draw.source & !encode::IMAGE_SOURCE);
                }
            }
        }
        for (frame, job) in frames.iter().zip(jobs) {
            self.frames += 1;
            let size = (job.target.width(), job.target.height());
            let view = views.len();
            views.push([size.0 as f32, size.1 as f32, job.origin.0 as f32, job.origin.1 as f32]);
            let mut slots = Vec::with_capacity(frame.layers.len());
            for rect in &frame.layers {
                let need = (rect[2].saturating_sub(rect[0]), rect[3].saturating_sub(rect[1]));
                let slot = (need.0 > 0 && need.1 > 0).then(|| self.layer_texture(device, need));
                // The texture's own size, which is the pass's viewport (it
                // may be larger than the layer): device pixel `origin + q`
                // is texel `q` in both the draws and the composite.
                let texture = slot.map_or((1, 1), |slot| self.layers[slot].size);
                slots.push(slot);
                views.push([texture.0 as f32, texture.1 as f32, rect[0] as f32, rect[1] as f32]);
            }
            let bytes = |words: usize| (words.max(4) * 4) as u64;
            let (bi, bc, bs) = (bytes(frame.instances.len()), bytes(frame.clips.len()), bytes(frame.stops.len()));
            plans.push((view, slots, at_inst, at_clip, at_stop));
            max_inst = max_inst.max(bi);
            max_clip = max_clip.max(bc);
            max_stop = max_stop.max(bs);
            at_inst += bi.next_multiple_of(align);
            at_clip += bc.next_multiple_of(align);
            at_stop += bs.next_multiple_of(align);
        }
        let mask_view = views.len();
        if !masks.is_empty() {
            views.push([atlas::SIDE as f32, atlas::SIDE as f32, 0.0, 0.0]);
            max_inst = max_inst.max(mask_bytes);
        }
        // Binding sizes grow in powers of two, so a batch rarely makes a
        // new bind group; each buffer holds the last job's offset plus its
        // binding size.
        let sizes = (max_inst.next_power_of_two(), max_clip.next_power_of_two(), max_stop.next_power_of_two());
        let lasts = plans.last().map_or((0, 0, 0), |p| (p.2, p.3, p.4));
        let mut rebind = self.bind.is_none() || sizes != self.bound;
        rebind |= self.uniforms.reserve(device, views.len() as u64 * VIEW_STRIDE);
        rebind |= self.instances.reserve(device, (if masks.is_empty() { lasts.0 } else { at_inst }) + sizes.0);
        rebind |= self.clips.reserve(device, lasts.1 + sizes.1);
        rebind |= self.stops.reserve(device, lasts.2 + sizes.2);
        let outline_words = self.outlines.words.len();
        if self.data.reserve(device, (outline_words.max(4) * 4) as u64) {
            rebind = true;
            self.uploaded = 0;
        }
        if rebind {
            let (si, sc, ss) = sizes;

            self.bind = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("craft_ui data"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: binding(&self.uniforms.buffer, 16) },
                    wgpu::BindGroupEntry { binding: 1, resource: binding(&self.instances.buffer, si) },
                    wgpu::BindGroupEntry { binding: 2, resource: binding(&self.clips.buffer, sc) },
                    wgpu::BindGroupEntry { binding: 3, resource: self.data.buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 4, resource: binding(&self.stops.buffer, ss) },
                ],
            }));
            self.bound = sizes;
        }
        // Uploads, recorded before the passes that read them.
        let mut padded = vec![0.0f32; views.len() * (VIEW_STRIDE as usize / 4)];
        for (i, view) in views.iter().enumerate() {
            padded[i * (VIEW_STRIDE as usize / 4)..][..4].copy_from_slice(view);
        }
        let uniforms = self.uniforms.buffer.clone();
        self.upload(encoder, &uniforms, 0, bytemuck::cast_slice(&padded));
        let (instances, clips, stops) = (self.instances.buffer.clone(), self.clips.buffer.clone(), self.stops.buffer.clone());
        for (frame, plan) in frames.iter().zip(&plans) {
            self.upload(encoder, &instances, plan.2, bytemuck::cast_slice(&frame.instances));
            self.upload(encoder, &clips, plan.3, bytemuck::cast_slice(&frame.clips));
            self.upload(encoder, &stops, plan.4, bytemuck::cast_slice(&frame.stops));
        }
        if outline_words > self.uploaded {
            // Only what was added since: records are appended, never changed.
            let from = self.uploaded;
            let data = self.data.buffer.clone();
            let words = self.outlines.words[from..].to_vec();
            self.upload(encoder, &data, (from * 4) as u64, bytemuck::cast_slice(&words));
            self.uploaded = outline_words;
        }
        let Some(bind) = self.bind.clone() else { return };
        if !masks.is_empty() {
            self.upload(encoder, &instances, at_inst, bytemuck::cast_slice(&masks));
            let cache = self.glyph_cache.as_mut().expect("glyph masks need an atlas");
            let (view, _) = cache.coverage.get_or_insert_with(|| {
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("craft_ui glyph coverage"),
                    size: wgpu::Extent3d { width: atlas::SIDE, height: atlas::SIDE, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::R32Float,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                });
                let view = texture.create_view(&Default::default());
                let bind = layer_bind(device, &self.layer_layout, &view);
                (view, bind)
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("craft_ui glyph misses"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view, depth_slice: None, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.mask);
            pass.set_bind_group(0, &bind, &[(mask_view as u64 * VIEW_STRIDE) as u32, at_inst as u32, 0, 0]);
            pass.set_bind_group(1, &self.empty.1, &[]);
            pass.draw(0..6, 0..(masks.len() / STRIDE) as u32);
            self.stats.render_passes += 1;
            self.stats.draw_calls += 1;
            self.stats.attachment_pixels += u64::from(atlas::SIDE).pow(2);
            // Include the mask pass in GPU work totals. Destination damage
            // and per-job counters still cover only the requested targets.
            let pixels: u64 = masks.chunks_exact(STRIDE).map(|m| (m[18] * m[19]) as u64).sum();
            self.stats.instances += (masks.len() / STRIDE) as u32;
            self.stats.fragments += pixels;
            self.stats.fragments_by_kind[encode::FILL_PATH as usize] += pixels;
        }
        for ((frame, job), (view_base, slots, inst_at, clip_at, stop_at)) in frames.iter().zip(jobs).zip(&plans) {
            if frame.draws.is_empty() && frame.clear.is_none() {
                continue;
            }
            let size = (job.target.width(), job.target.height());
            let target_view = job.target.create_view(&Default::default());
            // Each layer once it is complete (the layers inside it drawn
            // and composited), the job's target last.
            let targets = frame.order.iter().map(|&id| id + 1).chain([0]);
            for target_id in targets {
                let (view, tsize, origin, load) = if target_id == 0 {
                    let load = match frame.clear {
                        Some([r, g, b, a]) => wgpu::LoadOp::Clear(wgpu::Color { r: f64::from(r * a), g: f64::from(g * a), b: f64::from(b * a), a: f64::from(a) }),
                        None => wgpu::LoadOp::Load,
                    };
                    (&target_view, size, job.origin, load)
                } else {
                    let Some(slot) = slots[target_id as usize - 1] else { continue };
                    let rect = frame.layers[target_id as usize - 1];
                    let layer = &self.layers[slot];
                    (&layer.view, layer.size, (rect[0], rect[1]), wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT))
                };
                self.stats.render_passes += 1;
                self.stats.main_passes += u32::from(target_id == 0);
                self.stats.attachment_pixels += u64::from(tsize.0) * u64::from(tsize.1);
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(if target_id == 0 { "craft_ui frame" } else { "craft_ui layer" }),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                let view_offset = ((*view_base as u64 + u64::from(target_id)) * VIEW_STRIDE) as u32;
                pass.set_bind_group(0, &bind, &[view_offset, *inst_at as u32, *clip_at as u32, *stop_at as u32]);
                let mut scissor = None;
                for draw in frame.draws.iter().filter(|d| d.target == target_id) {
                    // The run's damage rectangle, in the target's own pixels.
                    let [x0, y0, x1, y1] = draw.scissor;
                    let (x0, y0) = (x0.max(origin.0) - origin.0, y0.max(origin.1) - origin.1);
                    let (x1, y1) = ((x1.saturating_sub(origin.0)).min(tsize.0), (y1.saturating_sub(origin.1)).min(tsize.1));
                    if x1 <= x0 || y1 <= y0 {
                        continue;
                    }
                    if scissor != Some([x0, y0, x1, y1]) {
                        pass.set_scissor_rect(x0, y0, x1 - x0, y1 - y0);
                        scissor = Some([x0, y0, x1, y1]);
                    }
                    pass.set_pipeline(match draw.source {
                        atlas::SOURCE => &self.glyph,
                        _ if draw.replace => &self.replace,
                        _ if draw.path => &self.blend_path,
                        _ => &self.blend,
                    });
                    let layer = match draw.source {
                        encode::NONE => &self.empty.1,
                        atlas::SOURCE => &self.glyph_cache.as_ref().and_then(|c| c.coverage.as_ref()).expect("resident glyph").1,
                        source if source & encode::IMAGE_SOURCE != 0 => match self.images.get(&(source & !encode::IMAGE_SOURCE)) {
                            Some((_, _, bind)) => bind,
                            None => continue,
                        },
                        source => match slots.get(source as usize - 1).copied().flatten() {
                            Some(slot) => &self.layers[slot].bind,
                            None => continue,
                        },
                    };
                    pass.set_bind_group(1, layer, &[]);
                    pass.draw(0..6, draw.first..draw.first + draw.count);
                }
            }
        }
        // Textures no layer has used for a while go.
        let frames_now = self.frames;
        self.layers.retain(|layer| frames_now - layer.used < 120);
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
}

fn binding(buffer: &wgpu::Buffer, size: u64) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer, offset: 0, size: wgpu::BufferSize::new(size) })
}

fn layer_bind(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, view: &wgpu::TextureView) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("craft_ui layer"), layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }] })
}
