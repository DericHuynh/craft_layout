//! The browser binding: the renderer on WebGPU, drawing the app
//! `export_app!` runs into a canvas. `web/craft-canvas.js` calls these when
//! the browser has WebGPU, and keeps its 2D renderer otherwise.
//!
//! Frames are drawn into a texture that keeps its pixels between frames:
//! an incremental frame redraws only its damage there, each rectangle a
//! scissored pass (`craft_ui::render::Frame`, the same verified damage the 2D canvas
//! replays), so a frame costs what changed, not the whole canvas (a phone's
//! canvas is millions of pixels). The texture is then copied to the
//! canvas's current texture and presented, so what is on screen is always a
//! finished frame. A resize redraws in the same task that resizes the
//! canvas (`craft-canvas.js` calls [`craft_gpu_frame`] from its resize
//! observer), so a cleared canvas is never shown.

use crate::composite::Compositor;
use crate::renderer::{Renderer, frame_texture};
use craft_ui::render::damage::IRect;
use craft_ui::render::Scene;
use craft_ui::web::host;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;

/// Sends panics to the browser's console (`console.error`, with where they
/// happened) instead of only trapping: a page's failure says what failed.
/// Once is enough; later calls do nothing.
pub fn log_panics() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| std::panic::set_hook(Box::new(|info| web_sys::console::error_1(&format!("craft_ui panicked: {info}").into()))));
}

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
    compositor: Compositor,
    /// The frame, kept between frames; in the browser, dropping a texture
    /// handle destroys the texture.
    target: wgpu::Texture,
    view: wgpu::TextureView,
    blitter: wgpu::util::TextureBlitter,
}

/// Totals since the benchmark last read them (`craft_gpu_stats`).
#[derive(Default)]
struct Totals {
    frames: f64,
    engine_ms: f64,
    render_ms: f64,
    damage_pixels: f64,
    fragments: f64,
    instances: f64,
    draw_calls: f64,
    render_passes: f64,
    upload_bytes: f64,
    tiles_rastered: f64,
    composited_pixels: f64,
    /// Submit to the GPU's "work done", summed over the frames that
    /// reported it, and how many did.
    gpu_ms: f64,
    gpu_frames: f64,
}

fn now_ms() -> f64 {
    web_sys::window().and_then(|w| w.performance()).map_or(0.0, |p| p.now())
}

thread_local! {
    static TOTALS: Rc<RefCell<Totals>> = Rc::new(RefCell::new(Totals::default()));
    static PHASES: RefCell<Phases> = RefCell::new(Phases::default());
}

/// Each drawn frame's phases, for finding where a slow frame went: when it
/// started, then milliseconds of engine (layout, paint, damage), record
/// (encode and submit), acquire (the canvas's texture), present (copy and
/// present). The last 128 frames.
#[derive(Default)]
struct Phases {
    pending: [f64; 3],
    frames: alloc_ring::Ring,
}

mod alloc_ring {
    #[derive(Default)]
    pub struct Ring(pub Vec<[f64; 5]>);
    impl Ring {
        pub fn push(&mut self, row: [f64; 5]) {
            if self.0.len() >= 128 {
                self.0.remove(0);
            }
            self.0.push(row);
        }
    }
}

/// The last drawn frames' phases, five numbers each (see `Phases`).
#[wasm_bindgen]
pub fn craft_gpu_frames() -> Vec<f64> {
    PHASES.with(|p| p.borrow().frames.0.iter().flatten().copied().collect())
}

/// The benchmark's switches: composite layers, and cull hidden pixels.
/// The next frame repaints everything.
#[wasm_bindgen]
pub fn craft_gpu_options(compositing: bool, culling: bool) {
    craft_ui::debug::set_compositing(compositing);
    crate::set_culling(culling);
    host::repaint_all();
}

/// Totals since the last call, then reset: frames drawn, engine and render
/// CPU milliseconds, damaged and shaded pixels, instances, draws, passes,
/// uploaded bytes, tiles rastered, composited pixels, GPU milliseconds
/// (submit to done) and how many frames reported them.
#[wasm_bindgen]
pub fn craft_gpu_stats() -> Vec<f64> {
    TOTALS.with(|t| {
        let t = core::mem::take(&mut *t.borrow_mut());
        vec![t.frames, t.engine_ms, t.render_ms, t.damage_pixels, t.fragments, t.instances, t.draw_calls, t.render_passes, t.upload_bytes, t.tiles_rastered, t.composited_pixels, t.gpu_ms, t.gpu_frames]
    })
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
    let compositor = Compositor::new(&device);
    // This renderer composites layers (scrolling and fades move layers
    // instead of repainting).
    craft_ui::debug::set_compositing(true);
    let blitter = wgpu::util::TextureBlitter::new(&device, format);
    let target = frame_texture(&device, width, height, "craft_ui frame");
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let gpu = Gpu { _instance: instance, _adapter: adapter, device, queue, surface, config, renderer, compositor, target, view, blitter };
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
    let t0 = now_ms();
    let Some((frame, background)) = host::app(|app| app.frame_passes(now)).flatten() else { return false };
    let t1 = now_ms();
    let drew = gpu().is_some_and(|gpu| {
        let mut gpu = gpu.borrow_mut();
        let drew = gpu.draw(&frame, background, width.max(1), height.max(1), scale);
        if drew {
            // When the GPU finishes this frame's work.
            let submitted = now_ms();
            gpu.queue.on_submitted_work_done(move || {
                TOTALS.with(|t| {
                    let mut t = t.borrow_mut();
                    t.gpu_ms += now_ms() - submitted;
                    t.gpu_frames += 1.0;
                });
            });
            let (s, c) = (gpu.renderer.stats, gpu.compositor.stats);
            TOTALS.with(|t| {
                let mut t = t.borrow_mut();
                t.damage_pixels += s.damage_pixels as f64;
                t.fragments += s.fragments as f64;
                t.instances += f64::from(s.instances);
                t.draw_calls += f64::from(s.draw_calls);
                t.render_passes += f64::from(s.render_passes);
                t.upload_bytes += s.upload_bytes as f64;
                t.tiles_rastered += f64::from(c.tiles_rastered);
                t.composited_pixels += c.composited_pixels as f64;
            });
        }
        drew
    });
    let t2 = now_ms();
    if drew {
        PHASES.with(|p| {
            let mut p = p.borrow_mut();
            let [record, acquire, present] = p.pending;
            p.frames.push([t0, t1 - t0, record, acquire, present]);
        });
    }
    TOTALS.with(|t| {
        let mut t = t.borrow_mut();
        t.frames += 1.0;
        t.engine_ms += t1 - t0;
        t.render_ms += t2 - t1;
    });
    drew
}

impl Gpu {
    /// Draw `frame`'s damage into the kept texture (all of it after a
    /// resize), then present it.
    fn draw(&mut self, frame: &craft_ui::render::Frame, background: craft_ui::style::Rgba, width: u32, height: u32, scale: f32) -> bool {
        let resized = (width, height) != (self.config.width, self.config.height);
        if resized {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
            self.target = frame_texture(&self.device, width, height, "craft_ui frame");
            self.view = self.target.create_view(&wgpu::TextureViewDescriptor::default());
        }
        let mut outline = |font, glyph| host::app(|app: &mut craft_ui::web::WebApp| app.glyph_outline(font, glyph).to_vec()).unwrap_or_default();
        let t_record = now_ms();
        if frame.composited {
            // One submission: the canvas into the root layer, the tiles,
            // the composite.
            self.compositor.draw(&mut self.renderer, &self.device, &self.queue, &self.target, frame, background, scale, &mut outline);
        } else if resized && !frame.full {
            self.compositor.stats = Default::default();
            // A new texture holds nothing yet: draw everything.
            let scene = host::app(|app| app.harness().paint_shifted()).unwrap_or_default();
            let whole = IRect { x0: 0, y0: 0, x1: width as i32, y1: height as i32 };
            self.renderer.render(&self.device, &self.queue, &self.target, &[(whole, &scene)], background, scale, &mut outline);
        } else {
            self.compositor.stats = Default::default();
            let passes: Vec<(IRect, &Scene)> = frame.damage.iter().copied().zip(frame.passes.iter()).collect();
            self.renderer.render_frame(&self.device, &self.queue, &self.target, &frame.moves, &passes, background, scale, &mut outline);
        }
        let t_acquire = now_ms();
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
        let t_present = now_ms();
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("craft_ui present") });
        self.blitter.copy(&self.device, &mut encoder, &self.view, &view);
        self.queue.submit([encoder.finish()]);
        self.queue.present(surface_texture);
        let t_end = now_ms();
        PHASES.with(|p| {
            let mut p = p.borrow_mut();
            p.pending = [t_acquire - t_record, t_present - t_acquire, t_end - t_present];
        });
        true
    }
}
