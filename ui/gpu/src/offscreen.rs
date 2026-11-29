//! Drawing apps with Vello on a native GPU (or software Vulkan): into a
//! texture a window shows, or read back as an image for screenshots and
//! checks. The desktop runner (`ui/desktop`) and the tests use it.

use crate::Painter;
use craft_ui::web::WebApp;
use vello::peniko::Color;
use vello::wgpu;
use vello::{AaConfig, AaSupport, RenderParams, Renderer, RendererOptions};

/// A device, a Vello renderer and a painter.
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    renderer: Renderer,
    painter: Painter,
    scene: vello::Scene,
}

/// A texture Vello can draw into, and its view.
pub struct Target {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub width: u32,
    pub height: u32,
}

impl Target {
    pub fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let (width, height) = (width.max(1), height.max(1));
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("craft_ui frame"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self { texture, view, width, height }
    }
}

impl Gpu {
    /// A Vello renderer on `device`.
    pub fn with_device(device: wgpu::Device, queue: wgpu::Queue) -> Option<Self> {
        let renderer = Renderer::new(&device, RendererOptions { use_cpu: false, antialiasing_support: AaSupport::area_only(), num_init_threads: None, pipeline_cache: None }).ok()?;
        Some(Self { device, queue, renderer, painter: Painter::default(), scene: vello::Scene::new() })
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

    /// Draw `app`'s current frame into `target` at `scale` device pixels
    /// per logical pixel.
    pub fn draw(&mut self, app: &mut WebApp, target: &Target, scale: f32) {
        let scene = app.harness().paint();
        let background = app.harness().background();
        self.scene.reset();
        self.painter.paint(&mut self.scene, &scene, background, (target.width, target.height), scale, |font, glyph| app.glyph_outline(font, glyph).to_vec());
        let params = RenderParams { base_color: Color::new([background.r, background.g, background.b, 1.0]), width: target.width, height: target.height, antialiasing_method: AaConfig::Area };
        self.renderer.render_to_texture(&self.device, &self.queue, &self.scene, &target.view, &params).expect("the scene renders");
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
