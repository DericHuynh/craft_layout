//! The browser binding: the renderer on WebGPU, drawing the app
//! `export_app!` runs into a canvas. `web/craft-canvas.js` calls these when
//! the browser has WebGPU, and keeps its 2D renderer otherwise.
//!
//! Frames are drawn into a texture that keeps its pixels between frames:
//! an incremental frame redraws only its damage there, each rectangle a
//! scissored pass (`craft_ui::Frame`, the same verified damage the 2D canvas
//! replays), so a frame costs what changed, not the whole canvas (a phone's
//! canvas is millions of pixels). The texture is then copied to the
//! canvas's current texture and presented, so what is on screen is always a
//! finished frame. A resize redraws in the same task that resizes the
//! canvas (`craft-canvas.js` calls [`craft_gpu_frame`] from its resize
//! observer), so a cleared canvas is never shown.

use crate::renderer::{Renderer, frame_texture};
use craft_ui::damage::IRect;
use craft_ui::paint::Scene;
use craft_ui::web::host;
use std::cell::RefCell;
use std::rc::Rc;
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
    /// The frame, kept between frames; in the browser, dropping a texture
    /// handle destroys the texture.
    target: wgpu::Texture,
    view: wgpu::TextureView,
    blitter: wgpu::util::TextureBlitter,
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
        .request_device(&wgpu::DeviceDescriptor { label: Some("craft_ui"), ..Default::default() })
        .await
        .map_err(|e| error("no WebGPU device", e))?;
    let surface = instance.create_surface(wgpu::SurfaceTarget::Canvas(canvas)).map_err(|e| error("no WebGPU surface", e))?;
    // WebGPU reports validation failures here, not where they happen.
    device.on_uncaptured_error(std::sync::Arc::new(|error| web_sys::console::error_1(&format!("craft_ui_gpu: {error}").into())));
    device.set_device_lost_callback(|reason, message| web_sys::console::error_1(&format!("craft_ui_gpu: the GPU device was lost ({reason:?}): {message}").into()));
    let capabilities = surface.get_capabilities(&adapter);
    // The browser's preferred canvas format (listed first: BGRA on desktops,
    // RGBA on Android), which it can always back; another may have no shared
    // image for the swap chain, and then the device is destroyed. A plain
    // (not sRGB) view of it: colors are written as the 2D canvas writes them.
    let format = capabilities.formats[0].remove_srgb_suffix();
    // Render attachment only: Chromium may have no shared-image backing for
    // a canvas texture that is also copied from (`COPY_SRC`), and then
    // destroys the device. Frames are captured inside the render loop instead
    // (`craft-canvas.js`, `capture`).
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
    let renderer = Renderer::new(&device);
    let blitter = wgpu::util::TextureBlitter::new(&device, format);
    let target = frame_texture(&device, width, height, "craft_ui frame");
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let gpu = Gpu { _instance: instance, _adapter: adapter, device, queue, surface, config, renderer, target, view, blitter };
    GPU.with(|slot| *slot.borrow_mut() = Some(Rc::new(RefCell::new(gpu))));
    Ok(())
}

/// Advance the app to `now` and, if anything changed (or `force`, as after
/// a resize), draw the frame's damage into the `width` × `height` canvas at
/// `scale` device pixels per logical pixel. Whether a frame was presented.
#[wasm_bindgen]
pub fn craft_gpu_frame(now: f64, width: u32, height: u32, scale: f32, force: bool) -> bool {
    if force {
        host::repaint_all();
    }
    let Some((frame, background)) = host::app(|app| app.frame_passes(now)).flatten() else { return false };
    gpu().is_some_and(|gpu| gpu.borrow_mut().draw(&frame, background, width.max(1), height.max(1), scale))
}

impl Gpu {
    /// Draw `frame`'s damage into the kept texture (all of it after a
    /// resize), then present it.
    fn draw(&mut self, frame: &craft_ui::Frame, background: craft_ui::style::Rgba, width: u32, height: u32, scale: f32) -> bool {
        let resized = (width, height) != (self.config.width, self.config.height);
        if resized {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
            self.target = frame_texture(&self.device, width, height, "craft_ui frame");
            self.view = self.target.create_view(&wgpu::TextureViewDescriptor::default());
        }
        let mut outline = |font, glyph| host::app(|app: &mut craft_ui::web::WebApp| app.glyph_outline(font, glyph).to_vec()).unwrap_or_default();
        if resized && !frame.full {
            // A new texture holds nothing yet: draw everything.
            let scene = host::app(|app| app.harness().paint()).unwrap_or_default();
            let whole = IRect { x0: 0, y0: 0, x1: width as i32, y1: height as i32 };
            self.renderer.render(&self.device, &self.queue, &self.target, &[(whole, &scene)], background, scale, &mut outline);
        } else {
            let passes: Vec<(IRect, &Scene)> = frame.damage.iter().copied().zip(frame.passes.iter()).collect();
            self.renderer.render(&self.device, &self.queue, &self.target, &passes, background, scale, &mut outline);
        }
        let surface_texture = match self.surface.get_current_texture() {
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
        let view = surface_texture.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("craft_ui present") });
        self.blitter.copy(&self.device, &mut encoder, &self.view, &view);
        self.queue.submit([encoder.finish()]);
        self.queue.present(surface_texture);
        true
    }
}
