//! Drawing apps on a native GPU (or software Vulkan): into a texture a
//! window shows, or read back as an image for screenshots and checks. The
//! desktop runner (`ui/desktop`) and the tests use it.

use crate::composite::Compositor;
use crate::renderer::{Renderer, frame_texture};
use craft_ui::render::damage::IRect;
use craft_ui::web::WebApp;

/// A device, a queue and a renderer.
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    renderer: Renderer,
    compositor: Compositor,
}

/// A texture frames are drawn into, and its view.
pub struct Target {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub width: u32,
    pub height: u32,
}

impl Target {
    pub fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let (width, height) = (width.max(1), height.max(1));
        let texture = frame_texture(device, width, height, "craft_ui frame");
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self { texture, view, width, height }
    }
}

impl Gpu {
    /// A renderer on `device`.
    pub fn with_device(device: wgpu::Device, queue: wgpu::Queue) -> Option<Self> {
        let renderer = Renderer::new(&device);
        let compositor = Compositor::new(&device);
        Some(Self { device, queue, renderer, compositor })
    }

    /// A renderer on the machine's preferred adapter, without a window.
    /// `None` when there is no usable adapter.
    pub fn headless() -> Option<Self> {
        pollster::block_on(async {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
            let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions::default()).await.ok()?;
            let (device, queue) = adapter.request_device(&wgpu::DeviceDescriptor { label: Some("craft_ui"), ..Default::default() }).await.ok()?;
            Self::with_device(device, queue)
        })
    }

    /// What the last draw sent the GPU.
    pub fn stats(&self) -> crate::Stats {
        self.renderer.stats
    }

    /// Enable or release the coverage cache (see [`Renderer::set_glyph_cache`]).
    pub fn set_glyph_cache(&mut self, enabled: bool) {
        self.renderer.set_glyph_cache(enabled);
    }

    /// Coverage activity in the last submission, including compositor tiles.
    pub fn glyph_cache_stats(&self) -> crate::GlyphCacheStats {
        self.renderer.glyph_cache_stats()
    }

    /// Draw external image `id` from `view` (see
    /// `Renderer::set_external_image`).
    pub fn set_external_image(&mut self, id: craft_ui::image::ImageId, view: &wgpu::TextureView) {
        self.renderer.set_external_image(&self.device, id.0, view);
    }

    /// What the last frame's compositing did (tiles rastered, composited).
    pub fn composite_stats(&self) -> crate::CompositeStats {
        self.compositor.stats
    }

    /// Draw `app`'s whole current scene into `target` at `scale` device
    /// pixels per logical pixel.
    pub fn draw(&mut self, app: &mut WebApp, target: &Target, scale: f32) {
        let scene = app.harness().paint_shifted();
        let background = app.harness().background();
        let whole = IRect { x0: 0, y0: 0, x1: target.width as i32, y1: target.height as i32 };
        self.renderer.render(&self.device, &self.queue, &target.texture, &[(whole, &scene)], background, scale, &mut |font, glyph| app.glyph_outline(font, glyph).to_vec());
    }

    /// Advance `app` to `now` and redraw only its damage into `target`, as
    /// the browser does. Whether anything changed.
    pub fn draw_frame(&mut self, app: &mut WebApp, now: f64, target: &Target, scale: f32) -> bool {
        let Some((frame, background)) = app.frame_passes(now) else { return false };
        self.draw_passes(app, &frame, background, target, scale);
        true
    }

    /// Draw `frame` (from `app.frame_passes`) into `target`.
    pub fn draw_passes(&mut self, app: &mut WebApp, frame: &craft_ui::render::Frame, background: craft_ui::style::Rgba, target: &Target, scale: f32) {
        self.draw_then(app, frame, background, target, scale, |_| {});
    }

    /// Record the host's presentation copy after painting, in the same submission.
    pub fn draw_then(&mut self, app: &mut WebApp, frame: &craft_ui::render::Frame, background: craft_ui::style::Rgba, target: &Target, scale: f32, then: impl FnOnce(&mut wgpu::CommandEncoder)) {
        let mut commands = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("craft_ui frame") });
        let mut glyph = |font, glyph| app.glyph_outline(font, glyph).to_vec();
        self.compositor.record(&mut self.renderer, &self.device, &mut commands, &target.texture, frame, background, scale, &mut glyph);
        if frame.composited && let Some(main) = self.renderer.job_stats.first() {
            self.renderer.stats = *main;
        }
        then(&mut commands);
        self.renderer.submit(&self.queue, commands);
    }

    /// Draw `passes` into `target` (a probe for tests).
    #[doc(hidden)]
    pub fn render_passes(&mut self, app: &mut WebApp, passes: &[(IRect, &craft_ui::render::Scene)], background: craft_ui::style::Rgba, target: &Target, scale: f32) {
        self.renderer.render(&self.device, &self.queue, &target.texture, passes, background, scale, &mut |font, glyph| app.glyph_outline(font, glyph).to_vec());
    }

    /// Draw `passes` into `target`, which holds device pixels from `origin`.
    #[doc(hidden)]
    pub fn render_passes_at(&mut self, app: &mut WebApp, passes: &[(IRect, &craft_ui::render::Scene)], background: craft_ui::style::Rgba, target: &Target, origin: (u32, u32), scale: f32) {
        self.renderer.render_at(&self.device, &self.queue, &target.texture, origin, passes, background, scale, &mut |font, glyph| app.glyph_outline(font, glyph).to_vec());
    }

    /// Draw `scene` (no glyphs) whole over `background` into `target`.
    pub fn draw_scene(&mut self, scene: &craft_ui::render::Scene, background: craft_ui::style::Rgba, target: &Target, scale: f32) {
        let whole = IRect { x0: 0, y0: 0, x1: target.width as i32, y1: target.height as i32 };
        self.renderer.render(&self.device, &self.queue, &target.texture, &[(whole, scene)], background, scale, &mut |_, _| Vec::new());
    }

    /// `target`'s pixels as RGBA rows.
    pub fn read(&self, target: &Target) -> Vec<u8> {
        let (width, height) = (target.width, target.height);
        let row = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("craft_ui capture"), size: u64::from(row * height), usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            target.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(height) } },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("the copy completes");
        let mapped = buffer.slice(..).get_mapped_range().expect("the copy is mapped");
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height as usize {
            pixels.extend_from_slice(&mapped[y * row as usize..][..(width * 4) as usize]);
        }
        pixels
    }

    /// `app`'s current frame as RGBA rows, `width` × `height` at `scale`.
    pub fn capture(&mut self, app: &mut WebApp, width: u32, height: u32, scale: f32) -> Vec<u8> {
        let target = Target::new(&self.device, width, height);
        self.draw(app, &target, scale);
        self.read(&target)
    }
}

/// Write RGBA rows as a PNG.
pub fn save_png(path: &std::path::Path, width: u32, height: u32, rgba: &[u8]) -> std::io::Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().and_then(|mut writer| writer.write_image_data(rgba)).map_err(std::io::Error::other)
}
