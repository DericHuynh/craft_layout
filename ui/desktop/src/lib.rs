//! A craft_ui app in desktop windows, drawn on wgpu. The app opens more
//! windows with `craft_ui::window::open_window`; each has its own element
//! tree, state and focus (`craft_ui::window::Window`), and all share one
//! GPU device. Closing the last window ends the app.
//!
//! For development it also takes a script of steps (`--do`), run once the
//! window is up: `click:#id`, `type:text`, `key:Tab`, `hover:#id`,
//! `scroll:#id:120`, `wait:300`, `resize:900x600`, `shot:out.png`. A
//! screenshot is the frame the window shows, read back from the GPU.
//! `--quit` closes the window after the script.
//!
//! Screen readers and OS automation see each window's accessibility tree
//! through AccessKit (`accesskit_winit`). The tree is built only while one
//! is listening: after each frame, the changes since the last are sent
//! (`craft_ui::a11y::Retained`), and with no assistive technology running
//! nothing is computed.
//!
//! `--script ADDR` (`127.0.0.1:7878`) serves the script protocol
//! (`craft_ui::remote`, JSON-RPC 2.0) on a socket, one message per line, for
//! `craft_ui_script`; `--locale identity` (or `pseudo`) shows message keys
//! (or pseudo-text) from the first frame.
//!
//! ```text
//! cargo run --example gallery -- --do 'click:#Page::Tasks' --do shot:tasks.png --quit
//! ```

use craft_ui::events::{Key, Modifiers, MouseButton};
use craft_ui::rx::{Ui, View};
use craft_ui::web::WebApp;
use craft_ui_gpu::wgpu;
use craft_ui_gpu::{Gpu, Target};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key as WinitKey, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

/// One scripted step: an input (`craft_ui::input`'s text form, the same
/// the harness, the differential harness and scripts use), or a screenshot.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// An input's text form, checked when the step is parsed.
    Input(String),
    Shot(PathBuf),
}

impl Step {
    /// A step from its `--do` form: `shot:PATH`, or an input
    /// (`click:#Page::Tasks`, `key:shift-Tab`, `wait:200`, ...).
    pub fn parse(text: &str) -> Result<Self, String> {
        if let Some(path) = text.strip_prefix("shot:") {
            return Ok(Step::Shot(path.into()));
        }
        craft_ui::input::Input::parse(text)?;
        Ok(Step::Input(text.into()))
    }
}

/// How to run: the window's title and size, and a script.
#[derive(Clone, Debug)]
pub struct Options {
    pub title: String,
    pub size: (f32, f32),
    pub script: Vec<Step>,
    pub quit: bool,
    /// Where to serve the script protocol (`craft_ui::remote`).
    pub serve: Option<String>,
    /// A tool locale to start in.
    pub locale: Option<craft_ui::strings::Locale>,
}

impl Options {
    /// Defaults, then the command line: `--size WxH`, `--do STEP` (any
    /// number), `--quit`.
    pub fn from_args(title: &str) -> Result<Self, String> {
        let mut options = Options { title: title.into(), size: (1280.0, 820.0), script: Vec::new(), quit: false, serve: None, locale: None };
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--do" => options.script.push(Step::parse(&args.next().ok_or("--do takes a step")?)?),
                "--quit" => options.quit = true,
                "--script" => options.serve = Some(args.next().ok_or("--script takes an address")?),
                "--locale" => {
                    let name = args.next().ok_or("--locale takes identity, pseudo or translated")?;
                    options.locale = Some(craft_ui::remote::parse_locale(&name).ok_or_else(|| format!("unknown locale {name:?}"))?);
                }
                "--size" => {
                    let size = args.next().ok_or("--size takes WIDTHxHEIGHT")?;
                    let (w, h) = size.split_once('x').ok_or("--size takes WIDTHxHEIGHT")?;
                    options.size = (w.parse().map_err(|_| "bad width")?, h.parse().map_err(|_| "bad height")?);
                }
                other => return Err(format!("unknown argument {other:?}")),
            }
        }
        Ok(options)
    }
}

/// The desktop's services for the app: links open with the system's
/// opener. A scripted run (`--quit`) prints them instead of opening a
/// browser.
struct Desktop {
    scripted: bool,
}

thread_local! {
    /// What the app asked of the window it is handling an event for
    /// (`platform::window`): done after the event.
    static WINDOW_OPS: std::cell::RefCell<Vec<craft_ui::platform::WindowOp>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn selected_file(path: std::path::PathBuf) -> Result<craft_ui::rx::components::FileHandle, craft_ui::rx::components::FileError> {
    let mime = mime_guess::from_path(&path).first_raw().unwrap_or_default();
    craft_ui::rx::components::FileHandle::from_path(path, mime)
}

impl craft_ui::platform::Platform for Desktop {
    fn pick_files(&self, options: craft_ui::rx::components::FileOptions) -> craft_ui::rx::components::FileDialog {
        use craft_ui::rx::components::FileError;
        if self.scripted { return Box::pin(async { Err(FileError::Unavailable) }); }
        let mut dialog = rfd::AsyncFileDialog::new();
        let mut extensions = Vec::new();
        for rule in &options.accept {
            if let Some(extension) = rule.strip_prefix('.') { extensions.push(extension); }
            else if let Some(suffixes) = mime_guess::get_mime_extensions_str(rule) { extensions.extend_from_slice(suffixes); }
            else { extensions.clear(); break; }
        }
        if !extensions.is_empty() { dialog = dialog.add_filter(options.accept.join(", "), &extensions); }
        Box::pin(async move {
            let files = if options.multiple { dialog.pick_files().await }
                else { dialog.pick_file().await.map(|file| vec![file]) };
            files.ok_or(FileError::Cancelled)?.into_iter().map(|file| selected_file(file.path().to_owned())).collect()
        })
    }

    fn now(&self) -> Option<craft_ui::intl::ZonedDateTime> {
        Some(craft_ui::intl::ZonedDateTime::system_now())
    }
    fn window(&self, op: craft_ui::platform::WindowOp) {
        WINDOW_OPS.with(|ops| ops.borrow_mut().push(op));
    }

    fn open_url(&self, url: &craft_ui::url::Url<'_>) {
        let url = url.as_str();
        if self.scripted {
            eprintln!("open {url}");
            return;
        }
        let opener = if cfg!(target_os = "macos") {
            std::process::Command::new("open").arg(url).spawn()
        } else if cfg!(target_os = "windows") {
            std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn()
        } else {
            std::process::Command::new("xdg-open").arg(url).spawn()
        };
        if let Err(error) = opener {
            eprintln!("craft_ui: could not open {url}: {error}");
        }
    }
}

/// Run `app` in a window until it is closed (or the script ends, with
/// `quit`).
pub fn run(options: Options, app: impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b> + 'static) -> Result<(), String> {
    craft_ui::env::set(craft_ui::env::Platform, Some(std::rc::Rc::new(Desktop { scripted: options.quit })));
    // Stacks that name fonts the app did not bundle find them installed.
    craft_ui::env::set(craft_ui::env::FontSource, Some(craft_ui::text::system_font_source));
    // winit does not report the system's reduced-motion setting: take it from
    // the environment (`CRAFT_REDUCED_MOTION=1`).
    craft_ui::env::set(craft_ui::env::ReducedMotion, std::env::var("CRAFT_REDUCED_MOTION").is_ok_and(|value| value == "1"));
    if let Some(locale) = options.locale {
        craft_ui::env::set(craft_ui::env::Locale, locale);
    }
    let requests = match &options.serve {
        Some(address) => Some(serve(address)?),
        None => None,
    };
    let event_loop = EventLoop::<Wake>::with_user_event().build().map_err(|e| e.to_string())?;
    // A task woken on another thread (a worker's result) wakes the loop,
    // which sleeps while the app is idle.
    let _ = PROXY.set(std::sync::Mutex::new(event_loop.create_proxy()));
    craft_ui::rx::set_task_waker(wake_loop);
    let mut runner = Runner { clipboard: None, options, app: Some(Box::new(app)), windows: Vec::new(), shared: None, error: None, requests };
    event_loop.run_app(&mut runner).map_err(|e| e.to_string())?;
    match runner.error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

type AppFn = Box<dyn for<'b> FnOnce(&mut Ui<'b>) -> View<'b>>;

/// A script request and where its response goes.
type Request = (String, std::sync::mpsc::Sender<String>);

/// Listen on `address`; each connection's lines become requests for the
/// event loop, which answers them between frames.
fn serve(address: &str) -> Result<std::sync::mpsc::Receiver<Request>, String> {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind(address).map_err(|e| format!("{address}: {e}"))?;
    eprintln!("craft_ui: script protocol on {}", listener.local_addr().map_err(|e| e.to_string())?);
    let (to_loop, requests) = std::sync::mpsc::channel::<Request>();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let to_loop = to_loop.clone();
            std::thread::spawn(move || {
                let Ok(mut writer) = stream.try_clone() else { return };
                for line in BufReader::new(stream).lines() {
                    let Ok(line) = line else { return };
                    let (reply, response) = std::sync::mpsc::channel();
                    if to_loop.send((line, reply)).is_err() {
                        return;
                    }
                    let Ok(response) = response.recv() else { return };
                    // A notification is not answered.
                    if !response.is_empty() && writeln!(writer, "{response}").is_err() {
                        return;
                    }
                }
            });
        }
    });
    Ok(requests)
}

struct Runner {
    // Keep ownership of the system clipboard between key events (X11).
    clipboard: Option<arboard::Clipboard>,
    options: Options,
    /// The first window's app, until the window is made.
    app: Option<AppFn>,
    /// The open windows, the first (the one scripts and remote requests
    /// drive) first.
    windows: Vec<State>,
    shared: Option<Shared>,
    error: Option<String>,
    requests: Option<std::sync::mpsc::Receiver<Request>>,
}

/// What every window draws with: one adapter and device.
struct Shared {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
}

/// A window, its surface and the app it shows.
struct State {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    target: Target,
    blitter: wgpu::util::TextureBlitter,
    app: WebApp,
    started: Instant,
    trace_frames: bool,
    pointer: (f32, f32),
    modifiers: Modifiers,
    script: std::collections::VecDeque<Step>,
    resume_at: Option<Instant>,
    /// Where the focused field's caret was last told to the input method
    /// (`None`: no field has the caret, and input methods are off).
    ime: Option<craft_ui::view::Bounds>,
    password_ime: bool,
    /// The platform's accessibility adapter, the tree it was last sent,
    /// and whether the next update starts a tree.
    accessibility: accesskit_winit::Adapter,
    sent: craft_ui::a11y::Retained,
    first_update: bool,
}

impl State {
    /// Open a window of `size` titled `title` showing `app`; the first one
    /// also picks the adapter and makes the device the others share.
    fn new(event_loop: &ActiveEventLoop, shared: &mut Option<Shared>, title: &str, size: (f32, f32), script: Vec<Step>, app: AppFn) -> Result<Self, String> {
        let window = Arc::new(
            event_loop
                .create_window(Window::default_attributes().with_title(title).with_inner_size(LogicalSize::new(size.0, size.1)).with_visible(false))
                .map_err(|e| e.to_string())?,
        );
        // The adapter is made before the window shows, as AccessKit asks.
        let proxy = PROXY.get().and_then(|proxy| proxy.lock().ok()).map(|proxy| proxy.clone()).ok_or("no event loop proxy")?;
        let accessibility = accesskit_winit::Adapter::with_event_loop_proxy(event_loop, &window, proxy);
        window.set_visible(true);
        let (surface, shared) = match shared {
            Some(shared) => (shared.instance.create_surface(window.clone()).map_err(|e| e.to_string())?, shared),
            None => {
                let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(Box::new(event_loop.owned_display_handle())));
                let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
                let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { compatible_surface: Some(&surface), ..Default::default() })).map_err(|e| e.to_string())?;
                let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { label: Some("craft_ui desktop"), ..Default::default() })).map_err(|e| e.to_string())?;
                (surface, shared.insert(Shared { instance, adapter, device, queue }))
            }
        };
        let size = window.inner_size();
        let capabilities = surface.get_capabilities(&shared.adapter);
        let format = capabilities.formats.iter().copied().find(|format| !format.is_srgb()).unwrap_or(capabilities.formats[0]);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: capabilities.alpha_modes[0],
            view_formats: Vec::new(),
            desired_maximum_frame_latency: 2,
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&shared.device, &config);
        let blitter = wgpu::util::TextureBlitter::new(&shared.device, format);
        let gpu = Gpu::with_device(shared.device.clone(), shared.queue.clone()).ok_or("the renderer could not start")?;
        let target = Target::new(&gpu.device, config.width, config.height);
        let scale = window.scale_factor() as f32;
        let mut app = WebApp::rx(config.width as f32 / scale, config.height as f32 / scale, app);
        app.set_pixel_scale(scale);
        let mut state = Self {
            window,
            surface,
            config,
            gpu,
            target,
            blitter,
            app,
            started: Instant::now(),
            trace_frames: std::env::var_os("CRAFT_TRACE_FRAMES").is_some(),
            pointer: (0.0, 0.0),
            modifiers: Modifiers::default(),
            script: script.into(),
            resume_at: None,
            ime: None,
            password_ime: false,
            accessibility,
            sent: craft_ui::a11y::Retained::new(),
            first_update: true,
        };
        state.tick();
        Ok(state)
    }

    fn scale(&self) -> f32 {
        self.window.scale_factor() as f32
    }

    fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64() * 1000.0
    }

    /// Resize the surface and the app to the window's size.
    fn resize(&mut self, width: u32, height: u32) {
        self.config.width = width.max(1);
        self.config.height = height.max(1);
        self.surface.configure(&self.gpu.device, &self.config);
        self.target = Target::new(&self.gpu.device, self.config.width, self.config.height);
        let scale = self.scale();
        self.app.resize(self.config.width as f32 / scale, self.config.height as f32 / scale);
        self.app.set_pixel_scale(scale);
        // Draw the new size before the compositor shows the window again.
        self.tick();
    }

    fn tick(&mut self) {
        self.update(false);
    }

    // The target is retained. An expose only needs a copy, and an input
    // batch paints its damage directly without encoding a web frame first.
    fn update(&mut self, expose: bool) {
        let now = self.now();
        let damage = self.app.frame_passes(now);
        if damage.is_some() || expose {
            let painted = self.trace_frames.then(|| self.now());
            let surface = match self.surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(frame) | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => Some(frame),
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                    self.surface.configure(&self.gpu.device, &self.config);
                    self.window.request_redraw();
                    None
                }
                _ => None,
            };
            let view = surface.as_ref().map(|frame| frame.texture.create_view(&Default::default()));
            let device = self.gpu.device.clone();
            let copy = |encoder: &mut wgpu::CommandEncoder| {
                if let Some(view) = &view {
                    self.blitter.copy(&device, encoder, &self.target.view, view);
                }
            };
            if let Some((frame, background)) = damage {
                // Consume damage even if acquisition failed. The next expose
                // must see an up-to-date target, including any pixel moves.
                let scale = self.scale();
                let acquired = self.trace_frames.then(|| self.now());
                self.gpu.draw_then(&mut self.app, &frame, background, &self.target, scale, copy);
                if let (Some(painted), Some(acquired)) = (painted, acquired) {
                    // Deliberately serialize this profiling run so that GPU work
                    // is measured separately from waiting on the window system.
                    let submitted = self.now();
                    let _ = self.gpu.device.poll(wgpu::PollType::wait_indefinitely());
                    let completed = self.now();
                    let stats = self.gpu.stats();
                    let cache = self.gpu.glyph_cache_stats();
                    eprintln!("frame,{now:.3},{:.3},{:.3},{:.3},{:.3},{},{},{},{},{},{}",
                        painted - now, acquired - painted, submitted - acquired, completed - submitted,
                        stats.damage_pixels, stats.fragments, stats.draw_calls, cache.hits, cache.misses, cache.bypassed);
                }
                self.send_accessibility();
            } else if view.is_some() {
                let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("craft_ui expose") });
                copy(&mut encoder);
                self.gpu.queue.submit([encoder.finish()]);
            }
            if let Some(frame) = surface {
                self.window.pre_present_notify();
                let ready = self.trace_frames.then(|| self.now());
                self.gpu.queue.present(frame);
                if let Some(ready) = ready {
                    eprintln!("present,{ready:.3},{:.3}", self.now() - ready);
                }
            }
        }
        self.follow_ime();
        self.window.set_cursor(if self.app.pointer_cursor() { winit::window::CursorIcon::Pointer } else { winit::window::CursorIcon::Default });
    }

    /// What changed in the accessibility tree, to the platform's adapter:
    /// only while assistive technology listens (`update_if_active` runs
    /// the closure only then).
    fn send_accessibility(&mut self) {
        let scale = self.scale();
        let (app, sent, first) = (&mut self.app, &mut self.sent, &mut self.first_update);
        self.accessibility.update_if_active(|| {
            let update = craft_ui::a11y::to_accesskit(&sent.update(app.harness().accessibility()), scale, *first);
            *first = false;
            update
        });
    }

    /// The adapter asked for the tree (a screen reader started: the whole
    /// tree), asked a node to act, or stopped listening.
    fn accessibility_event(&mut self, event: accesskit_winit::WindowEvent) {
        match event {
            accesskit_winit::WindowEvent::InitialTreeRequested => {
                self.sent.reset();
                self.first_update = true;
                self.send_accessibility();
            }
            accesskit_winit::WindowEvent::ActionRequested(request) => {
                if let Some((id, action)) = craft_ui::a11y::accesskit_action(&request) {
                    self.app.a11y_action(id, action);
                    self.tick();
                }
            }
            accesskit_winit::WindowEvent::AccessibilityDeactivated => {}
        }
    }

    /// Input methods (dead keys, CJK, dictation) are on while a field has
    /// the caret, with their window placed at it.
    fn follow_ime(&mut self) {
        let caret = self.app.ime_rect();
        let secure = caret.is_some() && self.app.password_kind().is_some();
        if secure != self.password_ime {
            use winit::window::ImePurpose;
            self.window.set_ime_purpose(if secure { ImePurpose::Password } else { ImePurpose::Normal });
            self.password_ime = secure;
        }
        if caret == self.ime { return; }
        if caret.is_some() != self.ime.is_some() { self.window.set_ime_allowed(caret.is_some()); }
        if let Some(at) = caret {
            self.window.set_ime_cursor_area(winit::dpi::LogicalPosition::new(at.x, at.y), LogicalSize::new(at.width.max(1.0), at.height));
        }
        self.ime = caret;
    }

    /// Run script steps until one waits. Whether the script is finished.
    fn run_script(&mut self) -> Result<bool, String> {
        if self.resume_at.is_some_and(|at| Instant::now() < at) {
            return Ok(false);
        }
        self.resume_at = None;
        while let Some(step) = self.script.pop_front() {
            let harness = self.app.harness();
            match step {
                Step::Input(text) => {
                    use craft_ui::input::Input;
                    match Input::parse(&text)? {
                        // Real time passes, and the real window resizes.
                        Input::Wait(ms) => {
                            self.resume_at = Some(Instant::now() + Duration::from_millis(ms as u64));
                            return Ok(false);
                        }
                        Input::Resize(width, height) => {
                            let _ = self.window.request_inner_size(LogicalSize::new(width, height));
                            self.resume_at = Some(Instant::now() + Duration::from_millis(200));
                            return Ok(false);
                        }
                        input => {
                            if let Err(error) = craft_ui::input::Host::send(harness, input) { eprintln!("--do: {error}"); }
                        }
                    }
                }
                Step::Shot(path) => {
                    self.tick();
                    let pixels = self.gpu.read(&self.target);
                    craft_ui_gpu::save_png(&path, self.target.width, self.target.height, &pixels).map_err(|e| format!("{}: {e}", path.display()))?;
                    eprintln!("saved {} ({}x{})", path.display(), self.target.width, self.target.height);
                }
            }
            self.tick();
        }
        Ok(true)
    }
}

/// What wakes the event loop besides the window system: a task woken on
/// another thread, or the platform's accessibility adapter.
enum Wake {
    Task,
    Accessibility(accesskit_winit::Event),
}

impl From<accesskit_winit::Event> for Wake {
    fn from(event: accesskit_winit::Event) -> Self {
        Wake::Accessibility(event)
    }
}

static PROXY: std::sync::OnceLock<std::sync::Mutex<winit::event_loop::EventLoopProxy<Wake>>> = std::sync::OnceLock::new();

fn wake_loop() {
    if let Some(proxy) = PROXY.get() && let Ok(proxy) = proxy.lock() {
        let _ = proxy.send_event(Wake::Task);
    }
}

impl Runner {
    /// Open the windows the app asked for.
    fn open_requested(&mut self, event_loop: &ActiveEventLoop) {
        for request in craft_ui::window::take_window_requests() {
            match State::new(event_loop, &mut self.shared, &request.title, request.size, Vec::new(), request.app) {
                Ok(state) => {
                    // A scripted run says what it opened, as it says what it saved.
                    if self.options.quit { eprintln!("opened window {:?} ({} windows)", request.title, self.windows.len() + 1); }
                    self.windows.push(state);
                }
                Err(error) => eprintln!("craft_ui: could not open {:?}: {error}", request.title),
            }
        }
    }
}

impl ApplicationHandler<Wake> for Runner {
    fn user_event(&mut self, _: &ActiveEventLoop, wake: Wake) {
        match wake {
            Wake::Task => {} // about_to_wait drains the ready tasks.
            Wake::Accessibility(event) => {
                let Some(state) = self.windows.iter_mut().find(|state| state.window.id() == event.window_id) else { return };
                state.accessibility_event(event.window_event);
            }
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if !self.windows.is_empty() {
            return;
        }
        let Some(app) = self.app.take() else { return };
        let options = &self.options;
        match State::new(event_loop, &mut self.shared, &options.title, options.size, options.script.clone(), app) {
            Ok(state) => self.windows.push(state),
            Err(error) => {
                self.error = Some(error);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(index) = self.windows.iter().position(|state| state.window.id() == id) else { return };
        let state = &mut self.windows[index];
        let trace = state.trace_frames.then(|| match event {
            WindowEvent::MouseInput { state: ElementState::Pressed, .. } => "down",
            WindowEvent::MouseInput { .. } => "up",
            WindowEvent::KeyboardInput { .. } => "key",
            _ => "other",
        }).map(|kind| (kind, state.now()));
        state.accessibility.process_event(&state.window, &event);
        let scale = state.scale();
        match event {
            // The app may refuse (a document with unsaved changes asks to
            // save first); it closes the window itself later if it wants.
            // The last window closing ends the app.
            WindowEvent::CloseRequested => {
                if state.app.request_close() {
                    self.windows.remove(index);
                    if self.windows.is_empty() { event_loop.exit(); }
                    return;
                }
            }
            // A file dropped from the desktop goes to what is under the pointer.
            WindowEvent::DroppedFile(path) => {
                let (x, y) = state.pointer;
                let name = path.to_string_lossy().into_owned();
                match selected_file(path) {
                    Ok(handle) => { state.app.drop_file_handles(x, y, vec![(name, handle)]); }
                    Err(_) => { state.app.drop_files(x, y, vec![name]); }
                }
            }
            WindowEvent::Resized(size) => {
                state.resize(size.width, size.height);
                let maximized = state.window.is_maximized();
                state.app.set_maximized(maximized);
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                let size = state.window.inner_size();
                state.resize(size.width, size.height);
            }
            WindowEvent::RedrawRequested => state.update(true),
            WindowEvent::ModifiersChanged(modifiers) => {
                let m: ModifiersState = modifiers.state();
                state.modifiers = Modifiers { shift: m.shift_key(), control: m.control_key(), alt: m.alt_key(), platform: m.super_key() };
            }
            WindowEvent::CursorMoved { position: PhysicalPosition { x, y }, .. } => {
                state.pointer = (x as f32 / scale, y as f32 / scale);
                state.app.pointer_move(state.pointer.0, state.pointer.1, state.modifiers);
            }
            WindowEvent::CursorLeft { .. } => state.app.pointer_leave(),
            WindowEvent::MouseInput { state: pressed, button, .. } => {
                let button = match button {
                    winit::event::MouseButton::Right => MouseButton::Right,
                    winit::event::MouseButton::Middle => MouseButton::Middle,
                    _ => MouseButton::Left,
                };
                let (x, y) = state.pointer;
                match pressed {
                    ElementState::Pressed => state.app.pointer_down(x, y, button, state.modifiers),
                    ElementState::Released => state.app.pointer_up(x, y, button, state.modifiers),
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (-x * 40.0, -y * 40.0),
                    MouseScrollDelta::PixelDelta(p) => (-(p.x as f32) / scale, -(p.y as f32) / scale),
                };
                let (x, y) = state.pointer;
                state.app.wheel(x, y, dx, dy, state.modifiers);
            }
            // Composed text shows at the caret until the input method
            // commits it; a commit is typed text.
            WindowEvent::Ime(winit::event::Ime::Preedit(text, _)) => state.app.compose(&text),
            WindowEvent::Ime(winit::event::Ime::Commit(text)) => state.app.commit(&text),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let key = match &event.logical_key {
                    WinitKey::Named(named) => match named {
                        NamedKey::Enter => Some(Key::Enter),
                        NamedKey::Escape => Some(Key::Escape),
                        NamedKey::Tab => Some(Key::Tab),
                        NamedKey::Backspace => Some(Key::Backspace),
                        NamedKey::Delete => Some(Key::Delete),
                        NamedKey::Space => Some(Key::Space),
                        NamedKey::ArrowLeft => Some(Key::Left),
                        NamedKey::ArrowRight => Some(Key::Right),
                        NamedKey::ArrowUp => Some(Key::Up),
                        NamedKey::ArrowDown => Some(Key::Down),
                        NamedKey::Home => Some(Key::Home),
                        NamedKey::End => Some(Key::End),
                        NamedKey::PageUp => Some(Key::PageUp),
                        NamedKey::PageDown => Some(Key::PageDown),
                        NamedKey::ContextMenu => Some(Key::ContextMenu),
                        NamedKey::F1 => Some(Key::F(1)),
                        NamedKey::F2 => Some(Key::F(2)),
                        NamedKey::F3 => Some(Key::F(3)),
                        NamedKey::F4 => Some(Key::F(4)),
                        NamedKey::F5 => Some(Key::F(5)),
                        NamedKey::F6 => Some(Key::F(6)),
                        NamedKey::F7 => Some(Key::F(7)),
                        NamedKey::F8 => Some(Key::F(8)),
                        NamedKey::F9 => Some(Key::F(9)),
                        NamedKey::F10 => Some(Key::F(10)),
                        NamedKey::F11 => Some(Key::F(11)),
                        NamedKey::F12 => Some(Key::F(12)),
                        _ => None,
                    },
                    WinitKey::Character(text) => text.chars().next().map(Key::Char),
                    _ => None,
                };
                if let Some(key) = key {
                    let m = state.modifiers;
                    let primary = if cfg!(target_os = "macos") { m.platform } else { m.control };
                    let clipboard = match key {
                        Key::Char(c) if primary && !m.alt && !m.shift && matches!(c.to_ascii_lowercase(), 'c' | 'x' | 'v') => Some(c.to_ascii_lowercase()),
                        _ => None,
                    };
                    if let Some(shortcut) = clipboard {
                        if self.clipboard.is_none() { self.clipboard = arboard::Clipboard::new().ok(); }
                        if let Some(clipboard) = &mut self.clipboard {
                            match shortcut {
                                'v' => if let Ok(text) = clipboard.get_text() { state.app.paste(&text); },
                                'c' => if let Some(text) = state.app.copy_text() { let _ = clipboard.set_text(text); }
                                    else { state.app.key_down(key, m); },
                                'x' => if let Some(text) = state.app.copy_text() && clipboard.set_text(text).is_ok() { state.app.cut_text(); },
                                _ => unreachable!(),
                            }
                        }
                    } else if event.repeat {
                        state.app.key_repeat(key, m);
                    } else {
                        state.app.key_down(key, m);
                    }
                }
            }
            _ => {}
        }
        if let Some((kind, start)) = trace {
            eprintln!("input,{start:.3},{kind},{:.3}", state.now() - start);
        }
        // Input handlers run in order. Commit the batch once in about_to_wait.
        // The app's own title bar: its buttons and dragging.
        for op in WINDOW_OPS.with(|ops| std::mem::take(&mut *ops.borrow_mut())) {
            use craft_ui::platform::WindowOp;
            let state = &mut self.windows[index];
            match op {
                WindowOp::Minimize => state.window.set_minimized(true),
                WindowOp::ToggleMaximize => state.window.set_maximized(!state.window.is_maximized()),
                WindowOp::Move => { let _ = state.window.drag_window(); }
                // As the system's close button: the app may refuse.
                WindowOp::Close => if state.app.request_close() {
                    self.windows.remove(index);
                    if self.windows.is_empty() { event_loop.exit(); }
                    return;
                },
            }
        }
        self.open_requested(event_loop);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.windows.is_empty() { return; }
        // Scripts and remote requests drive the first window.
        let state = &mut self.windows[0];
        match state.run_script() {
            Ok(true) if self.options.quit => {
                event_loop.exit();
                return;
            }
            Ok(_) => {}
            Err(error) => {
                self.error = Some(error);
                event_loop.exit();
                return;
            }
        }
        if let Some(requests) = &self.requests {
            while let Ok((line, reply)) = requests.try_recv() {
                let response = craft_ui::remote::respond(state.app.harness(), &line);
                state.tick();
                let _ = reply.send(response);
            }
        }
        let polled = !state.script.is_empty() || state.resume_at.is_some() || self.requests.is_some();
        self.open_requested(event_loop);
        // Frames only while something moves; timers at their deadline; a
        // still window sleeps until input or a woken task (sheet rows 73
        // and 74). Scripts and remote requests are polled. The soonest
        // window wins.
        let mut wake: Option<Instant> = polled.then(|| Instant::now() + Duration::from_millis(16));
        for state in &mut self.windows {
            state.tick();
            let at = match state.app.next_wakeup() {
                craft_ui::app::Wakeup::Frame => Some(Instant::now() + Duration::from_millis(16)),
                craft_ui::app::Wakeup::At(deadline) => Some(Instant::now() + Duration::from_millis((deadline - craft_ui::tasks::now()).max(0.0) as u64)),
                craft_ui::app::Wakeup::Idle => None,
            };
            wake = match (wake, at) { (Some(a), Some(b)) => Some(a.min(b)), (a, b) => a.or(b) };
        }
        event_loop.set_control_flow(wake.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}
