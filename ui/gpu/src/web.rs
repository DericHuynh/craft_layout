//! The browser binding: Vello on WebGPU, drawing the app `export_app!` runs
//! into a canvas. `web/craft-canvas.js` calls these when the browser has
//! WebGPU, and keeps its 2D renderer otherwise.
//!
//! A frame is drawn whole into a texture, then copied to the canvas's
//! current texture and presented, so what is on screen is always a finished
//! frame: the canvas keeps showing the last one until the next is
//! presented. A resize redraws in the same task that resizes the canvas
//! (`craft-canvas.js` calls [`craft_gpu_frame`] from its resize observer),
//! so a cleared canvas is never shown.

use crate::Painter;
use craft_ui::web::host;
use std::cell::RefCell;
use std::rc::Rc;
use vello::peniko::Color;
use vello::wgpu;
use vello::{AaConfig, AaSupport, RenderParams, Renderer, RendererOptions};
use wasm_bindgen::prelude::*;

/// What draws into the canvas.
struct Gpu {
    // Kept alive with the device it made.
    _instance: wgpu::Instance,
    _adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
    /// Kept with its view: in the browser, dropping a texture handle
    /// destroys the texture.
    _target_texture: wgpu::Texture,
    /// Vello draws here (it needs a storage texture, which a canvas's
    /// texture is not); the blitter copies it to the canvas.
    target: wgpu::TextureView,
    blitter: wgpu::util::TextureBlitter,
    painter: Painter,
    scene: vello::Scene,
}

thread_local! {
    // Shared, never cloned: in the browser, dropping a clone of a device
    // handle destroys the device.
    static GPU: RefCell<Option<Rc<RefCell<Gpu>>>> = const { RefCell::new(None) };
}

fn gpu() -> Option<Rc<RefCell<Gpu>>> {
    GPU.with(|gpu| gpu.borrow().clone())
}

fn error(context: &str, error: impl core::fmt::Display) -> JsValue {
    JsValue::from_str(&format!("{context}: {error}"))
}

fn target(device: &wgpu::Device, width: u32, height: u32) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("craft_ui frame"),
            size: wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

/// Draw with WebGPU into `canvas` from now on. Fails, and changes nothing,
/// when the browser has no WebGPU adapter.
#[wasm_bindgen]
pub async fn craft_gpu_attach(canvas: web_sys::HtmlCanvasElement) -> Result<(), JsValue> {
    let (width, height) = (canvas.width().max(1), canvas.height().max(1));
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::BROWSER_WEBGPU, ..wgpu::InstanceDescriptor::new_without_display_handle() });
    // The adapter and device first: the canvas gets a WebGPU context only
    // once WebGPU is sure to draw, so a failure leaves it free for the 2D
    // renderer (a canvas keeps the first kind of context it gives).
    let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions::default()).await.map_err(|e| error("no WebGPU adapter", e))?;
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor { label: Some("craft_ui"), required_limits: adapter.limits(), ..Default::default() })
        .await
        .map_err(|e| error("no WebGPU device", e))?;
    let surface = instance.create_surface(wgpu::SurfaceTarget::Canvas(canvas)).map_err(|e| error("no WebGPU surface", e))?;
    // WebGPU reports validation failures here, not where they happen.
    device.on_uncaptured_error(std::sync::Arc::new(|error| web_sys::console::error_1(&format!("craft_ui_gpu: {error}").into())));
    device.set_device_lost_callback(|reason, message| web_sys::console::error_1(&format!("craft_ui_gpu: the GPU device was lost ({reason:?}): {message}").into()));
    let capabilities = surface.get_capabilities(&adapter);
    // A plain (not sRGB) format: colors are written as the 2D canvas
    // writes them.
    let format = capabilities.formats.iter().copied().find(|format| !format.is_srgb()).unwrap_or(capabilities.formats[0]);
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width,
        height,
        present_mode: wgpu::PresentMode::Fifo,
        alpha_mode: capabilities.alpha_modes[0],
        view_formats: Vec::new(),
        desired_maximum_frame_latency: 2,
        color_space: wgpu::SurfaceColorSpace::Auto,
    };
    surface.configure(&device, &config);
    let renderer = Renderer::new(&device, RendererOptions { use_cpu: false, antialiasing_support: AaSupport::area_only(), num_init_threads: None, pipeline_cache: None })
        .map_err(|e| error("the renderer could not start", e))?;
    let blitter = wgpu::util::TextureBlitter::new(&device, format);
    let (target_texture, target) = target(&device, width, height);
    let gpu = Gpu { _instance: instance, _adapter: adapter, device, queue, surface, config, renderer, _target_texture: target_texture, target, blitter, painter: Painter::default(), scene: vello::Scene::new() };
    GPU.with(|slot| *slot.borrow_mut() = Some(Rc::new(RefCell::new(gpu))));
    Ok(())
}

/// Advance the app to `now` and, if anything changed (or `force`, as after
/// a resize), draw the whole frame into the `width` × `height` canvas at
/// `scale` device pixels per logical pixel. Whether a frame was presented.
#[wasm_bindgen]
pub fn craft_gpu_frame(now: f64, width: u32, height: u32, scale: f32, force: bool) -> bool {
    let changed = host::frame(now) > 0;
    if !changed && !force {
        return false;
    }
    gpu().is_some_and(|gpu| gpu.borrow_mut().draw(width.max(1), height.max(1), scale))
}

impl Gpu {
    /// Draw the app's current scene into the target texture.
    fn render(&mut self, width: u32, height: u32, scale: f32) -> bool {
        if (width, height) != (self.config.width, self.config.height) {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
            (self._target_texture, self.target) = target(&self.device, width, height);
        }
        let Some((scene, background)) = host::app(|app| (app.harness().paint(), app.harness().background())) else { return false };
        self.scene.reset();
        self.painter.paint(&mut self.scene, &scene, background, (width, height), scale, |font, glyph| host::app(|app| app.glyph_outline(font, glyph).to_vec()).unwrap_or_default());
        let params = RenderParams { base_color: Color::new([background.r, background.g, background.b, 1.0]), width, height, antialiasing_method: AaConfig::Area };
        if let Err(error) = self.renderer.render_to_texture(&self.device, &self.queue, &self.scene, &self.target, &params) {
            web_sys::console::error_1(&format!("craft_ui_gpu: a frame failed: {error}").into());
            return false;
        }
        true
    }

    /// Draw the frame and present it on the canvas.
    fn draw(&mut self, width: u32, height: u32, scale: f32) -> bool {
        if !self.render(width, height, scale) {
            return false;
        }
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return false;
            }
            other => {
                web_sys::console::warn_1(&format!("craft_ui_gpu: no canvas texture this frame: {other:?}").into());
                return false;
            }
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("craft_ui present") });
        self.blitter.copy(&self.device, &mut encoder, &self.target, &view);
        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
        true
    }
}
