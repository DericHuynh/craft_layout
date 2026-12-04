//! What craft_ui asks of the host it runs on, inverted: components depend
//! on [`Platform`], and the host supplies it.
//!
//! A host installs its implementation with [`set_platform`]. Without one,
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

    /// Whether the primary modifier of shortcuts (`mod-s`) is Command, as on
    /// macOS, rather than Control. Key caps show it as ⌘ or ⌃. By default
    /// it follows the OS the app was built for; on the web, where only the
    /// page knows the browser's OS, it is Command unless the host says
    /// otherwise ([`set_primary_is_command`]).
    fn primary_is_command(&self) -> bool {
        PRIMARY_IS_COMMAND.with(|p| p.get()).unwrap_or(cfg!(any(target_os = "macos", target_os = "ios", target_arch = "wasm32")))
    }
    /// Put `text` on the system clipboard: the app copies something that
    /// is not in a text field (a file's path, a link).
    fn write_clipboard(&self, text: &str) {
        let _ = text;
    }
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
    System { inset: f32 },
    /// There are none (a browser tab).
    None,
}

/// The default platform: it queues what it is asked, for the host to read.
#[derive(Default)]
pub struct Requests {
    urls: RefCell<Vec<String>>,
    clipboard: RefCell<Vec<String>>,
    window: RefCell<Vec<WindowOp>>,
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
}

/// Do `op` to the window, through the host.
pub fn window(op: WindowOp) {
    platform().window(op);
}

/// Today's date, if the host says.
pub fn today() -> Option<crate::intl::Date> {
    platform().today()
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

enum Installed {
    Queue(Rc<Requests>),
    Host(Rc<dyn Platform>),
}

crate::local::ui_local! {
    static PLATFORM: RefCell<Option<Installed>> = RefCell::new(None);
    static PRIMARY_IS_COMMAND: core::cell::Cell<Option<bool>> = core::cell::Cell::new(None);
}

/// Whether the primary shortcut modifier (`Shortcut::primary`, `mod-`) is
/// Command here, rather than Control.
pub fn primary_is_command() -> bool {
    platform().primary_is_command()
}

/// Say which modifier is primary, for a host that knows better than the
/// build target (a web page from the browser's OS). Platforms that keep the
/// default ([`Platform::primary_is_command`]) follow it.
pub fn set_primary_is_command(command: bool) {
    PRIMARY_IS_COMMAND.with(|p| p.set(Some(command)));
}

/// Use `platform` from now on, in place of the request queue.
pub fn set_platform(platform: impl Platform) {
    PLATFORM.with(|slot| *slot.borrow_mut() = Some(Installed::Host(Rc::new(platform))));
}

/// Go back to queueing requests.
pub fn reset_platform() {
    PLATFORM.with(|slot| *slot.borrow_mut() = None);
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

/// The URLs asked to be opened since the last call, oldest first, while no
/// host platform is installed.
pub fn take_open_requests() -> Vec<String> {
    PLATFORM.with(|slot| match &*slot.borrow() {
        Some(Installed::Queue(queue)) => core::mem::take(&mut *queue.urls.borrow_mut()),
        _ => Vec::new(),
    })
}
