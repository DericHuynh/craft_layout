//! What craft_ui asks of the host it runs on, inverted: components depend
//! on [`Platform`], and the host supplies it.
//!
//! A host installs its implementation with `env::set(env::Platform, Some(..))`
//! ([`env::Platform`](crate::env::Platform)). Without one,
//! requests queue in [`Requests`], the default, which a host that cannot
//! be called into reads instead: the web host has no imports, so its
//! JavaScript drains [`take_open_requests`] right after it hands the app an
//! input event (browsers open windows only inside the user's gesture). The
//! test harness reads the queue too.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;
use crate::url::Url;

/// The host's services.
pub trait Platform: 'static {
    /// Open `url` with the system: a browser tab, the desktop's opener. Its
    /// scheme was checked when it was made (see [`Url`]).
    fn open_url(&self, url: &Url<'_>);

    /// Open a file chooser. Only trusted host selections grant read access.
    fn pick_files(&self, _options: crate::rx::components::FileOptions) -> crate::rx::components::FileDialog {
        #[cfg(target_arch = "wasm32")]
        { crate::web::host::pick_files(_options) }
        #[cfg(not(target_arch = "wasm32"))]
        { alloc::boxed::Box::pin(async { Err(crate::rx::components::FileError::Unavailable) }) }
    }

    /// Whether the primary modifier of shortcuts (`mod-s`) is Command, as on
    /// macOS, rather than Control. Key caps show it as ⌘ or ⌃. By default
    /// it follows the OS the app was built for; on the web, where only the
    /// page knows the browser's OS, it is Command unless the host says
    /// otherwise (`env::set(env::PrimaryIsCommand, Some(..))`).
    fn primary_is_command(&self) -> bool {
        PRIMARY_IS_COMMAND.with(|p| p.get()).unwrap_or(cfg!(any(target_os = "macos", target_os = "ios", target_arch = "wasm32")))
    }
    /// Put `text` on the system clipboard: the app copies something that
    /// is not in a text field (a file's path, a link).
    fn write_clipboard(&self, text: &str) {
        let _ = text;
    }
    /// Read the system clipboard and paste its text into the focused field
    /// (`Input::Paste`), when the host can: a text field's touch bar asks.
    fn request_paste(&self) {}
    /// Give tactile feedback when a touch long press is accepted.
    fn long_press_feedback(&self) {}
    /// Do `op` to the window the app is handling an event for: its own
    /// title bar's buttons and dragging ([`TitleBar`](crate::rx::components::TitleBar)).
    fn window(&self, op: WindowOp) {
        let _ = op;
    }
    /// Today's date where the user is, if the host knows it (a calendar
    /// opens on it).
    fn today(&self) -> Option<crate::intl::Date> {
        None
    }
    /// The current instant in the user's local zone, if the host supplies a clock.
    fn now(&self) -> Option<crate::intl::ZonedDateTime> { None }
    /// Who draws the window's buttons. By default it follows the OS the
    /// app was built for: the system's on macOS (at the title bar's
    /// start), none on the web, the app's elsewhere.
    fn window_controls(&self) -> WindowControls {
        if cfg!(target_arch = "wasm32") { WindowControls::None }
        else if cfg!(any(target_os = "macos", target_os = "ios")) { WindowControls::System { inset: 80.0 } }
        else { WindowControls::Drawn }
    }
}

/// What the app asks of its window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WindowOp {
    /// Minimize it.
    Minimize,
    /// Maximize it, or restore it when it is maximized.
    ToggleMaximize,
    /// Close it, as its close button would: the app's close hooks may
    /// refuse (`window::request_close`).
    Close,
    /// Move it with the pointer, which is down on the title bar.
    Move,
}

/// Who draws a window's minimize, maximize and close buttons.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowControls {
    /// The app does, at the title bar's end.
    Drawn,
    /// The system does, at the title bar's start, taking `inset` pixels.
    System {
        /// The width the system's buttons take, in logical pixels.
        inset: f32,
    },
    /// There are none (a browser tab).
    None,
}

/// The default platform: it queues what it is asked, for the host to read.
#[derive(Default)]
pub struct Requests {
    urls: RefCell<Vec<String>>,
    clipboard: RefCell<Vec<String>>,
    window: RefCell<Vec<WindowOp>>,
    paste: core::cell::Cell<bool>,
    long_press: core::cell::Cell<bool>,
}

impl Platform for Requests {
    fn open_url(&self, url: &Url<'_>) {
        self.urls.borrow_mut().push(String::from(url.as_str()));
    }
    fn write_clipboard(&self, text: &str) {
        self.clipboard.borrow_mut().push(String::from(text));
    }
    fn window(&self, op: WindowOp) {
        self.window.borrow_mut().push(op);
    }
    fn request_paste(&self) {
        self.paste.set(true);
    }
    fn long_press_feedback(&self) {
        self.long_press.set(true);
    }
}

pub(crate) fn long_press_feedback() {
    platform().long_press_feedback();
}

pub(crate) fn take_long_press_feedback() -> bool {
    PLATFORM.with(|slot| match &*slot.borrow() {
        Some(Installed::Queue(queue)) => queue.long_press.replace(false),
        _ => false,
    })
}

/// Do `op` to the window, through the host.
pub fn window(op: WindowOp) {
    platform().window(op);
}

/// Today's date, if the host says.
pub fn today() -> Option<crate::intl::Date> {
    platform().today().or_else(|| now().map(|now| now.date()))
}

/// The current instant in the user's local zone, if the host supplies it.
pub fn now() -> Option<crate::intl::ZonedDateTime> {
    platform().now().or_else(|| {
        let millis = BROWSER_TIME.with(core::cell::Cell::get)?;
        BROWSER_ZONE.with(|zone| {
            let zone = zone.borrow();
            crate::intl::ZonedDateTime::from_unix_milliseconds(millis, &zone)
        })
    })
}

pub(crate) fn set_browser_time(millis: i64) {
    BROWSER_TIME.with(|time| time.set(Some(millis)));
}

pub(crate) fn set_browser_zone(name: &str) {
    let Some(zone) = crate::intl::TimeZone::parse(name) else { return; };
    BROWSER_ZONE.with(|current| *current.borrow_mut() = zone);
}

/// Who draws the window's buttons here.
pub fn window_controls() -> WindowControls {
    platform().window_controls()
}

/// The window operations asked since the last call, oldest first, while
/// no host platform is installed (tests).
pub fn take_window_ops() -> Vec<WindowOp> {
    PLATFORM.with(|slot| match &*slot.borrow() {
        Some(Installed::Queue(queue)) => core::mem::take(&mut *queue.window.borrow_mut()),
        _ => Vec::new(),
    })
}

/// Put `text` on the system clipboard, through the host.
pub fn copy(text: &str) {
    platform().write_clipboard(text);
}

/// The texts asked to be put on the clipboard since the last call, oldest
/// first, while no host platform is installed (the web host and tests).
pub fn take_clipboard_requests() -> Vec<String> {
    PLATFORM.with(|slot| match &*slot.borrow() {
        Some(Installed::Queue(queue)) => core::mem::take(&mut *queue.clipboard.borrow_mut()),
        _ => Vec::new(),
    })
}

/// Ask the host to paste the clipboard's text into the focused field.
pub fn request_paste() {
    platform().request_paste();
}

/// Whether a paste was asked for since the last call, while no host
/// platform is installed (the web host reads it after each input and
/// reads the clipboard; tests).
pub fn take_paste_request() -> bool {
    PLATFORM.with(|slot| match &*slot.borrow() {
        Some(Installed::Queue(queue)) => queue.paste.replace(false),
        _ => false,
    })
}

enum Installed {
    Queue(Rc<Requests>),
    Host(Rc<dyn Platform>),
}

crate::local::ui_local! {
    static PLATFORM: RefCell<Option<Installed>> = RefCell::new(None);
    static PRIMARY_IS_COMMAND: core::cell::Cell<Option<bool>> = core::cell::Cell::new(None);
    static BROWSER_TIME: core::cell::Cell<Option<i64>> = core::cell::Cell::new(None);
    static BROWSER_ZONE: RefCell<crate::intl::TimeZone> = RefCell::new(crate::intl::TimeZone::utc());
}

/// Whether the primary shortcut modifier (`Shortcut::primary`, `mod-`) is
/// Command here, rather than Control.
pub fn primary_is_command() -> bool {
    platform().primary_is_command()
}

/// Which modifier a host says is primary ([`env::PrimaryIsCommand`](crate::env::PrimaryIsCommand)).
pub(crate) fn primary_override() -> Option<bool> { PRIMARY_IS_COMMAND.with(|p| p.get()) }

/// Says which modifier is primary, or (`None`) leaves it to the platform.
pub(crate) fn set_primary_override(command: Option<bool>) { PRIMARY_IS_COMMAND.with(|p| p.set(command)) }

/// The host's platform, when one is installed ([`env::Platform`](crate::env::Platform)).
pub(crate) fn host() -> Option<Rc<dyn Platform>> {
    PLATFORM.with(|slot| match &*slot.borrow() { Some(Installed::Host(host)) => Some(host.clone()), _ => None })
}

/// Installs `host`, or (`None`) goes back to queueing requests.
pub(crate) fn set_host(host: Option<Rc<dyn Platform>>) {
    PLATFORM.with(|slot| *slot.borrow_mut() = host.map(Installed::Host));
}

/// The installed platform.
pub(crate) fn platform() -> Rc<dyn Platform> {
    PLATFORM.with(|slot| {
        let mut slot = slot.borrow_mut();
        match slot.get_or_insert_with(|| Installed::Queue(Rc::default())) {
            Installed::Queue(queue) => queue.clone() as Rc<dyn Platform>,
            Installed::Host(host) => host.clone(),
        }
    })
}

/// The URLs asked to be opened and not yet taken, oldest first, while no
/// host platform is installed (a test's look).
pub(crate) fn open_requests() -> Vec<String> {
    open_requests_from(0)
}

pub(crate) fn open_request_count() -> usize {
    PLATFORM.with(|slot| match &*slot.borrow() {
        Some(Installed::Queue(queue)) => queue.urls.borrow().len(),
        _ => 0,
    })
}

pub(crate) fn open_requests_from(index: usize) -> Vec<String> {
    PLATFORM.with(|slot| match &*slot.borrow() {
        Some(Installed::Queue(queue)) => {
            let urls = queue.urls.borrow();
            urls[index.min(urls.len())..].to_vec()
        }
        _ => Vec::new(),
    })
}

/// The URLs asked to be opened since the last call, oldest first, while no
/// host platform is installed.
pub fn take_open_requests() -> Vec<String> {
    PLATFORM.with(|slot| match &*slot.borrow() {
        Some(Installed::Queue(queue)) => core::mem::take(&mut *queue.urls.borrow_mut()),
        _ => Vec::new(),
    })
}
