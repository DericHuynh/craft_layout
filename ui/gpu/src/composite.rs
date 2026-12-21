//! The compositor's side of a frame (`craft_ui::render::Frame::layers`): the
//! canvas's own pixels in a texture of their own (the root layer); each
//! layer's tiles, kept between frames as textures of `TILE` device pixels a
//! side; their raster passes; and the composite, which draws the root and
//! then each layer's tiles at its opacity onto the frame's texture, within
//! the frame's composite rectangles, in one render pass.
//!
//! A tile is rastered by the same renderer as the canvas, into a target
//! that holds the tile's device pixels of the layer's space (`render_at`):
//! every pixel is computed from its own position, so a tile holds exactly
//! what that part of the layer paints. The root copies; a scroll layer is
//! opaque (cleared to its backdrop), so blending it at opacity 1 copies it
//! too, and composited scrolling gives the flat frame's pixels.

use crate::renderer::{FORMAT, Renderer, frame_texture};
use craft_ui::render::damage::IRect;
use craft_ui::render::Scene;
use craft_ui::text::FontKey;
use craft_ui::render::{Composite, Frame};
use craft_ui::render::tiles::{TILE, tile_rect};
use std::collections::HashMap;

struct Tile {
    texture: wgpu::Texture,
    bind: wgpu::BindGroup,
}

/// What the last composite did.
#[derive(Clone, Copy, Debug, Default)]
pub struct CompositeStats {
    /// Tiles rastered (render passes into tiles) and their pixels.
    pub tiles_rastered: u32,
    pub tile_pixels: u64,
    /// Tiles held, and tile quads composited.
    pub tiles_held: u32,
    pub quads: u32,
    /// Pixels composited.
    pub composited_pixels: u64,
}

pub struct Compositor {
    /// Copies (the root), and tiles blended over what is below.
    copy: wgpu::RenderPipeline,
    pipeline: wgpu::RenderPipeline,
    /// The canvas's own pixels: the root layer.
    root: Option<Tile>,
    layout: wgpu::BindGroupLayout,
    tile_layout: wgpu::BindGroupLayout,
    quads: wgpu::Buffer,
    quad_capacity: u64,
    view: wgpu::Buffer,
    bind: Option<wgpu::BindGroup>,
    tiles: HashMap<(u32, i32, i32), Tile>,
    pub stats: CompositeStats,
}

const SHADER: &str = r"
const TILE: f32 = 256.0;
struct View { size: vec2<f32>, pad: vec2<f32> };
@group(0) @binding(0) var<uniform> view: View;
// Per quad: the tile's place on the canvas (x0, y0, x1, y1).
@group(0) @binding(1) var<storage, read> quads: array<vec4<f32>>;
@group(1) @binding(0) var tile: texture_2d<f32>;

struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) origin: vec2<f32>,
    @location(1) @interpolate(flat) alpha: f32,
    @location(2) @interpolate(flat) solid: f32,
    @location(3) @interpolate(flat) color: vec4<f32>,
    @location(4) uv: vec2<f32>,
    @location(5) @interpolate(flat) warped: f32,
};

@vertex
fn vs(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Out {
    // Per quad: where on the canvas (x0, y0, x1, y1); its opacity, whether
    // it is one color and whether it is a transformed tile; that color (a
    // transformed tile's matrix).
    let q = quads[3u * i];
    let corner = array<vec2<f32>, 6>(vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, 1.0), vec2(1.0, 0.0), vec2(1.0, 1.0))[v];
    var p = mix(q.xy, q.zw, corner);
    var out: Out;
    out.warped = quads[3u * i + 1u].z;
    out.uv = corner * TILE;
    if out.warped > 0.5 {
        // A transformed tile: q.xy is where its corner lands, the third
        // entry its matrix (a, b, c, d).
        let m = quads[3u * i + 2u];
        p = q.xy + vec2(m.x * out.uv.x + m.z * out.uv.y, m.y * out.uv.x + m.w * out.uv.y);
    }
    out.pos = vec4(p.x / view.size.x * 2.0 - 1.0, 1.0 - p.y / view.size.y * 2.0, 0.0, 1.0);
    out.origin = q.xy;
    out.alpha = quads[3u * i + 1u].x;
    out.solid = quads[3u * i + 1u].y;
    out.color = quads[3u * i + 2u];
    return out;
}

// Texels are premultiplied, as the renderer blends.
@fragment
fn fs(input: Out) -> @location(0) vec4<f32> {
    if input.solid > 0.5 {
        // As the renderer fills: premultiplied, at the layer's opacity.
        let a = input.color.a * input.alpha;
        return vec4(input.color.rgb * a, a);
    }
    var texel: vec4<f32>;
    if input.warped < 0.5 {
        // Moved by whole pixels: the texel itself, exactly.
        texel = textureLoad(tile, vec2<i32>(floor(input.pos.xy - input.origin)), 0);
    } else {
        // Transformed: filtered between the four nearest texels (clamped
        // to the tile's edge).
        let at = input.uv - vec2(0.5, 0.5);
        let base = floor(at);
        let f = at - base;
        let top = vec2<i32>(i32(TILE) - 1, i32(TILE) - 1);
        let a = clamp(vec2<i32>(base), vec2(0, 0), top);
        let b = clamp(vec2<i32>(base) + vec2(1, 1), vec2(0, 0), top);
        let t00 = textureLoad(tile, a, 0);
        let t10 = textureLoad(tile, vec2(b.x, a.y), 0);
        let t01 = textureLoad(tile, vec2(a.x, b.y), 0);
        let t11 = textureLoad(tile, b, 0);
        texel = mix(mix(t00, t10, f.x), mix(t01, t11, f.x), f.y);
    }
    if input.alpha >= 1.0 {
        return texel;
    }
    return texel * input.alpha;
}
";

impl Compositor {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("craft_ui composite"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("craft_ui composite"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::VERTEX, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None }, count: None },
            ],
        });
        let tile_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("craft_ui tile"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("craft_ui composite"), bind_group_layouts: &[Some(&layout), Some(&tile_layout)], immediate_size: 0 });
        let make = |blend: Option<wgpu::BlendState>, label: &str| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: FORMAT, blend, write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let copy = make(None, "craft_ui composite root");
        let pipeline = make(Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), "craft_ui composite");
        let view = device.create_buffer(&wgpu::BufferDescriptor { label: Some("craft_ui composite view"), size: 16, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let quad_capacity = 4096;
        let quads = device.create_buffer(&wgpu::BufferDescriptor { label: Some("craft_ui quads"), size: quad_capacity, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        Self { copy, pipeline, root: None, layout, tile_layout, quads, quad_capacity, view, bind: None, tiles: HashMap::new(), stats: CompositeStats::default() }
    }

    fn tile(&self, device: &wgpu::Device, width: u32, height: u32, label: &str) -> Tile {
        let texture = frame_texture(device, width, height, label);
        let view = texture.create_view(&Default::default());
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(label), layout: &self.tile_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) }] });
        Tile { texture, bind }
    }

    /// The root layer's texture, the size of a `width` × `height` frame:
    /// the canvas's passes draw into it when the frame is composited.
    pub fn root(&mut self, device: &wgpu::Device, width: u32, height: u32) -> wgpu::Texture {
        if self.root.as_ref().is_none_or(|root| (root.texture.width(), root.texture.height()) != (width, height)) {
            self.root = Some(self.tile(device, width, height, "craft_ui root layer"));
        }
        self.root.as_ref().expect("made above").texture.clone()
    }

    /// Draw a composited frame in one submission: the canvas's passes into
    /// the root layer, the layers' tiles, then the composite onto `target`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self, renderer: &mut Renderer, device: &wgpu::Device, queue: &wgpu::Queue, target: &wgpu::Texture, frame: &Frame, background: craft_ui::style::Rgba, dpr: f32,
        glyph: &mut dyn FnMut(FontKey, u32) -> Vec<f32>,
    ) {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("craft_ui frame") });
        self.record(renderer, device, &mut encoder, target, frame, background, dpr, glyph);
        renderer.submit(queue, encoder);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record(
        &mut self, renderer: &mut Renderer, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, target: &wgpu::Texture, frame: &Frame, background: craft_ui::style::Rgba, dpr: f32,
        glyph: &mut dyn FnMut(FontKey, u32) -> Vec<f32>,
    ) {
        let canvas: Vec<(IRect, &Scene)> = frame.damage.iter().copied().zip(frame.passes.iter()).collect();
        if !frame.composited {
            self.stats = Default::default();
            renderer.move_pixels(device, encoder, target, &frame.moves);
            let jobs = [crate::renderer::Job { target, origin: (0, 0), passes: canvas, background, clear: true }];
            renderer.record(device, encoder, &jobs, dpr, glyph);
            return;
        }
        let root = self.root(device, target.width(), target.height());
        self.prepare(device, frame);
        {
            let mut jobs = vec![crate::renderer::Job { target: &root, origin: (0, 0), passes: canvas, background, clear: true }];
            jobs.extend(self.jobs(frame));
            renderer.record(device, encoder, &jobs, dpr, glyph);
        }
        // The canvas's own numbers stay what callers read.
        let (stats, job_stats) = (renderer.stats, renderer.job_stats.clone());
        self.record_composite(renderer, device, encoder, target, frame, dpr, glyph);
        renderer.stats = stats;
        renderer.job_stats = job_stats;
    }

    /// Drop retired layers' and evicted tiles, and make new ones.
    fn prepare(&mut self, device: &wgpu::Device, frame: &Frame) {
        self.stats = CompositeStats::default();
        for id in &frame.retired {
            self.tiles.retain(|key, _| key.0 != *id);
        }
        for layer in &frame.layers {
            for &(tx, ty) in &layer.evict {
                self.tiles.remove(&(layer.id, tx, ty));
            }
            for &t in &layer.tiles {
                let key = (layer.id, t.0, t.1);
                if tile_rect(t).x0 >= 0 && tile_rect(t).y0 >= 0 && !self.tiles.contains_key(&key) {
                    let tile = self.tile(device, TILE as u32, TILE as u32, "craft_ui tile");
                    self.tiles.insert(key, tile);
                }
            }
        }
        self.stats.tiles_held = self.tiles.len() as u32;
        let (count, pixels) = self.raster_count(frame);
        self.stats.tiles_rastered = count;
        self.stats.tile_pixels = pixels;
    }

    /// Each tile with damage, with every damage rectangle meeting it.
    fn raster<'a>(&'a self, frame: &'a Frame) -> impl Iterator<Item = (&'a Tile, (u32, u32), Vec<(IRect, &'a Scene)>, craft_ui::style::Rgba)> + 'a {
        frame.layers.iter().flat_map(move |layer| {
            layer.tiles.iter().filter_map(move |&t| {
                let rect = tile_rect(t);
                let tile = self.tiles.get(&(layer.id, t.0, t.1))?;
                let passes: Vec<(IRect, &Scene)> = layer.damage.iter().zip(&layer.passes)
                    .filter_map(|(r, scene)| {
                        let r = craft_ui::render::damage::intersection(r, &rect);
                        (!craft_ui::render::damage::is_empty(&r)).then_some((r, scene))
                    })
                    .collect();
                (!passes.is_empty()).then_some((tile, (rect.x0 as u32, rect.y0 as u32), passes, layer.clear))
            })
        })
    }

    fn raster_count(&self, frame: &Frame) -> (u32, u64) {
        self.raster(frame).fold((0, 0), |(n, px), (_, _, passes, _)| (n + 1, px + passes.iter().map(|(r, _)| ((r.x1 - r.x0) * (r.y1 - r.y0)) as u64).sum::<u64>()))
    }

    /// The tiles' raster jobs, for the frame's batch.
    fn jobs<'a>(&'a self, frame: &'a Frame) -> Vec<crate::renderer::Job<'a>> {
        self.raster(frame).map(|(tile, origin, passes, clear)| crate::renderer::Job { target: &tile.texture, origin, passes, background: clear, clear: true }).collect()
    }

    /// Record the composite onto `target` into `encoder`.
    #[allow(clippy::too_many_arguments)]
    fn record_composite(
        &mut self, renderer: &mut Renderer, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, target: &wgpu::Texture, frame: &Frame, dpr: f32,
        glyph: &mut dyn FnMut(FontKey, u32) -> Vec<f32>,
    ) {
        // Composite in paint order, a phase at a time: the root over every
        // composite rectangle, then each layer over the rectangles it shows
        // in. A settled overlay copies its tiles only inside its interior;
        // its rim is drawn after its phase, straight onto the canvas, and
        // the layers above it come after that.
        let size = (target.width(), target.height());
        let canvas = IRect { x0: 0, y0: 0, x1: size.0 as i32, y1: size.1 as i32 };
        let mut quads: Vec<[f32; 4]> = Vec::new();
        // `None`: the root.
        let mut draws: Vec<(Option<(u32, i32, i32)>, [u32; 4])> = Vec::new();
        // Runs of draws, each followed by a layer's rim (or nothing).
        let mut runs: Vec<(usize, usize, Option<usize>)> = Vec::new();
        let scissor = |r: &IRect| [r.x0, r.y0, r.x1, r.y1].map(|v| v as u32);
        let rects: Vec<IRect> = frame.composite.iter().map(|r| craft_ui::render::damage::intersection(r, &canvas)).filter(|r| !craft_ui::render::damage::is_empty(r)).collect();
        for rect in &rects {
            self.stats.composited_pixels += ((rect.x1 - rect.x0) * (rect.y1 - rect.y0)) as u64;
            quads.push([0.0, 0.0, size.0 as f32, size.1 as f32]);
            quads.push([1.0, 0.0, 0.0, 0.0]);
            quads.push([0.0; 4]);
            draws.push((None, scissor(rect)));
        }
        let mut start = 0;
        for (index, layer) in frame.layers.iter().enumerate() {
            let alpha = layer.composite.alpha();
            for rect in &rects {
                let shows = craft_ui::render::damage::intersection(rect, &layer.clip);
                if craft_ui::render::damage::is_empty(&shows) || alpha <= 0.0 {
                    continue;
                }
                let interior = match &layer.composite {
                    Composite::Solid { color, rect: at, .. } => {
                        let meet = craft_ui::render::damage::intersection(&shows, at);
                        if !craft_ui::render::damage::is_empty(&meet) {
                            quads.push([at.x0, at.y0, at.x1, at.y1].map(|v| v as f32));
                            quads.push([alpha.min(1.0), 1.0, 0.0, 0.0]);
                            quads.push([color.r, color.g, color.b, color.a]);
                            draws.push((Some((u32::MAX, 0, 0)), scissor(&meet)));
                        }
                        continue;
                    }
                    Composite::Split { interior, .. } => Some(interior),
                    Composite::Blend { .. } => None,
                };
                let transform = match &layer.composite {
                    Composite::Blend { transform, .. } => *transform,
                    _ => None,
                };
                let local = IRect { x0: shows.x0 - layer.offset.0, y0: shows.y0 - layer.offset.1, x1: shows.x1 - layer.offset.0, y1: shows.y1 - layer.offset.1 };
                for &t in &layer.tiles {
                    let tr = tile_rect(t);
                    if !self.tiles.contains_key(&(layer.id, t.0, t.1)) {
                        continue;
                    }
                    // Where the tile lands: moved by whole pixels, or through
                    // the layer's transform (the quad then holds where its
                    // corner lands, the matrix goes with it, and the shader
                    // filters).
                    let (dest, on_canvas) = match &transform {
                        Some(transform) => {
                            let (x, y) = transform.point(tr.x0 as f32, tr.y0 as f32, layer.offset);
                            ([x, y, 0.0, 0.0], craft_ui::render::damage::intersection(&transform.covering(&tr, layer.offset), &shows))
                        }
                        None => {
                            let meet = craft_ui::render::damage::intersection(&tr, &local);
                            let moved = [tr.x0 + layer.offset.0, tr.y0 + layer.offset.1, tr.x1 + layer.offset.0, tr.y1 + layer.offset.1].map(|v| v as f32);
                            (moved, IRect { x0: meet.x0 + layer.offset.0, y0: meet.y0 + layer.offset.1, x1: meet.x1 + layer.offset.0, y1: meet.y1 + layer.offset.1 })
                        }
                    };
                    if craft_ui::render::damage::is_empty(&on_canvas) {
                        continue;
                    }
                    // Settled: only inside the interior, where a texel is the
                    // final color.
                    let pieces: Vec<IRect> = if let Some(interior) = interior {
                        interior.iter().map(|ir| craft_ui::render::damage::intersection(&on_canvas, ir)).filter(|r| !craft_ui::render::damage::is_empty(r)).collect()
                    } else {
                        vec![on_canvas]
                    };
                    for piece in pieces {
                        quads.push(dest);
                        quads.push([alpha.min(1.0), 0.0, if transform.is_some() { 1.0 } else { 0.0 }, 0.0]);
                        quads.push(transform.map_or([0.0; 4], |t| t.matrix));
                        draws.push((Some((layer.id, t.0, t.1)), scissor(&piece)));
                    }
                }
            }
            if !layer.composite.rim().is_empty() {
                runs.push((start, draws.len(), Some(index)));
                start = draws.len();
            }
        }
        runs.push((start, draws.len(), None));
        self.stats.quads = draws.len() as u32;
        if draws.is_empty() && runs.iter().all(|r| r.2.is_none()) {
            return;
        }
        let bytes = (quads.len() * 16) as u64;
        let _ = TILE;
        if bytes > self.quad_capacity || self.bind.is_none() {
            if bytes > self.quad_capacity {
                self.quad_capacity = bytes.next_power_of_two();
                self.quads = device.create_buffer(&wgpu::BufferDescriptor { label: Some("craft_ui quads"), size: self.quad_capacity, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            }
            self.bind = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("craft_ui composite"),
                layout: &self.layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: self.view.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: self.quads.as_entire_binding() }],
            }));
        }
        renderer.upload(encoder, &self.view, 0, bytemuck::cast_slice(&[size.0 as f32, size.1 as f32, 0.0, 0.0]));
        renderer.upload(encoder, &self.quads, 0, bytemuck::cast_slice(&quads));
        let view = target.create_view(&Default::default());
        for (from, to, rim) in runs {
            if from < to {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("craft_ui composite"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                if let Some(bind) = &self.bind {
                    pass.set_bind_group(0, bind, &[]);
                }
                for i in from..to {
                    let (key, [x0, y0, x1, y1]) = &draws[i];
                    let source = match key {
                        None => {
                            pass.set_pipeline(&self.copy);
                            match &self.root { Some(root) => root, None => continue }
                        }
                        // One color: any texture binds; the shader reads none.
                        Some((u32::MAX, _, _)) => {
                            pass.set_pipeline(&self.pipeline);
                            match &self.root { Some(root) => root, None => continue }
                        }
                        Some(key) => {
                            pass.set_pipeline(&self.pipeline);
                            &self.tiles[key]
                        }
                    };
                    pass.set_scissor_rect(*x0, *y0, x1 - x0, y1 - y0);
                    pass.set_bind_group(1, &source.bind, &[]);
                    pass.draw(0..6, i as u32..i as u32 + 1);
                }
            }
            // A settled overlay's rim: its operations, drawn over the canvas
            // as they would be painted there, with one blend.
            if let Some(index) = rim
                && let Composite::Split { rim, rim_passes, .. } = &frame.layers[index].composite
            {
                let passes: Vec<(IRect, &Scene)> = rim.iter().copied().zip(rim_passes.iter()).collect();
                let job = crate::renderer::Job { target, origin: (0, 0), passes, background: craft_ui::style::Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }, clear: false };
                renderer.record(device, encoder, &[job], dpr, glyph);
            }
        }
    }
}
