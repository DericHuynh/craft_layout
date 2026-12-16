//! The window as its host sees it: a request to close it, which the app
//! may refuse (an unsaved document), and documents and links handed to the
//! app while it runs (a file opened from the desktop, a deep link). The
//! host calls [`request_close`] and [`open`]; the app answers through
//! `Ui::on_close_request` and `Ui::on_open`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};

/// Something the system hands the running app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenRequest {
    /// A document: its path.
    File(String),
    /// A link to a place in the app (`myapp://doc/42`).
    Url(String),
}

/// A request to close the window; a hook answers it with `refuse`.
#[derive(Clone)]
pub(crate) struct CloseQuestion(pub(crate) Rc<Cell<bool>>);

pub(crate) enum Hook {
    Close(crate::rx::HandlerId<CloseQuestion>),
    Open(crate::rx::HandlerId<OpenRequest>),
}

crate::local::window_local! {
    static HOOKS: RefCell<Vec<(u64, Hook)>> = RefCell::new(Vec::new());
}

crate::local::ui_local! {
    static NEXT: Cell<u64> = Cell::new(1);
}

pub(crate) fn add(hook: Hook) -> u64 {
    let token = NEXT.with(|n| { let t = n.get(); n.set(t + 1); t });
    HOOKS.with(|h| h.borrow_mut().push((token, hook)));
    token
}

pub(crate) fn remove(token: u64) {
    HOOKS.with(|h| h.borrow_mut().retain(|(t, _)| *t != token));
}

/// The user (or the system) asks to close the window. Every close hook is
/// asked, newest first; whether it may close: `false` when one refused,
/// typically after opening a dialog asking to save. The host closes the
/// window only on `true`.
pub fn request_close() -> bool {
    crate::app::settle();
    let ids: Vec<_> = HOOKS.with(|h| h.borrow().iter().rev().filter_map(|(_, hook)| if let Hook::Close(id) = hook { Some(*id) } else { None }).collect());
    let answer = CloseQuestion(Rc::new(Cell::new(true)));
    for id in ids {
        crate::rx::call_handler(id, &answer);
        if !answer.0.get() { break; }
    }
    crate::app::settle();
    answer.0.get()
}

/// The system hands the running app a document or a link: the newest open
/// hook takes it. Whether one did.
pub fn open(request: OpenRequest) -> bool {
    crate::app::settle();
    let id = HOOKS.with(|h| h.borrow().iter().rev().find_map(|(_, hook)| if let Hook::Open(id) = hook { Some(*id) } else { None }));
    let Some(id) = id else { return false };
    crate::rx::call_handler(id, &request);
    crate::app::settle();
    true
}

/// A window the app asked the host to open ([`open_window`]).
pub struct WindowRequest {
    /// The window's title.
    pub title: String,
    /// Its size in logical pixels.
    pub size: (f32, f32),
    /// The app it shows: its own reactive root, so it shares state with
    /// other windows through app-wide values (`HostCell`, preferences,
    /// the theme), not through another window's cells.
    pub app: Box<dyn for<'b> FnOnce(&mut crate::rx::Ui<'b>) -> crate::rx::View<'b>>,
}

impl core::fmt::Debug for WindowRequest {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("WindowRequest").field("title", &self.title).field("size", &self.size).finish_non_exhaustive()
    }
}

crate::local::ui_local! {
    static REQUESTS: RefCell<Vec<WindowRequest>> = RefCell::new(Vec::new());
}

/// Ask the host to open another window showing `app` (an inspector, a
/// second document). The host opens it after the current event
/// ([`take_window_requests`]); a host without windows ignores it.
pub fn open_window(title: &str, size: (f32, f32), app: impl for<'b> FnOnce(&mut crate::rx::Ui<'b>) -> crate::rx::View<'b> + 'static) {
    REQUESTS.with(|r| r.borrow_mut().push(WindowRequest { title: String::from(title), size, app: Box::new(app) }));
}

/// The windows the app asked for since the last call, oldest first: the
/// host opens one for each (`WebApp::rx` with its `app`).
pub fn take_window_requests() -> Vec<WindowRequest> {
    REQUESTS.with(|r| core::mem::take(&mut *r.borrow_mut()))
}

/// What a window not current holds: its window-local values, by their
/// place on the slot list (`None`: never set; the initial value).
type Table = Rc<RefCell<Vec<Option<Box<dyn core::any::Any>>>>>;

crate::local::ui_local! {
    /// Every window-local static used so far on this thread.
    static SLOTS: RefCell<Vec<&'static dyn crate::local::Slot>> = RefCell::new(Vec::new());
    /// Every app-wide setting (`app_local!`) used so far on this thread.
    static APP_SLOTS: RefCell<Vec<&'static dyn crate::local::Slot>> = RefCell::new(Vec::new());
    /// The current window, and the table its values go to when another
    /// becomes current.
    static CURRENT: RefCell<Option<(u64, Table)>> = RefCell::new(None);
}

/// Put a window-local static on the list (its first use).
pub(crate) fn register(slot: &'static dyn crate::local::Slot) {
    SLOTS.with(|slots| slots.borrow_mut().push(slot));
}

/// Put an app-wide setting on the list (its first use).
pub(crate) fn register_app(slot: &'static dyn crate::local::Slot) {
    APP_SLOTS.with(|slots| slots.borrow_mut().push(slot));
}

/// Runs `f` as a new app on this thread would: the app-wide settings
/// (theme, keymap, locale, reduced motion, the renderer's switches) at
/// their defaults, whatever the app around it set, and put back after,
/// whatever `f` set. Windows are `f`'s own to open; enter the caller's
/// again after. What a gallery runs a component's test in.
pub fn apart<R>(f: impl FnOnce() -> R) -> R {
    let app_slots = || APP_SLOTS.with(|slots| slots.borrow().clone());
    let saved: Vec<Box<dyn core::any::Any>> = app_slots().into_iter().map(|slot| slot.swap(None)).collect();
    let out = f();
    // Settings first used inside `f` go back to their defaults.
    let mut saved = saved.into_iter();
    for slot in app_slots() { drop(slot.swap(saved.next())); }
    out
}

fn slots() -> Vec<&'static dyn crate::local::Slot> {
    SLOTS.with(|slots| slots.borrow().clone())
}

/// Take every window-local value out, leaving initial values.
fn take_all() -> Vec<Option<Box<dyn core::any::Any>>> {
    slots().into_iter().map(|slot| Some(slot.swap(None))).collect()
}

/// A window: its own element tree, reactive root, clock, timers, focus
/// and pointer state (every `window_local!` static). Several can live on
/// one thread (several OS windows, several harnesses in a test); the one in
/// use is current, and switching moves the other's values out and this
/// one's in. App-wide settings (theme, keymap, preferences, images, fonts,
/// locale) are shared.
pub struct Window {
    id: u64,
    table: Table,
}

impl Window {
    /// A new window, current from now on (its state starts empty).
    pub fn new() -> Self {
        let id = NEXT.with(|n| { let t = n.get(); n.set(t + 1); t });
        let window = Window { id: id | 1 << 63, table: Rc::new(RefCell::new(Vec::new())) };
        window.enter();
        window
    }

    /// Make this window current: the calls that follow act on it.
    pub fn enter(&self) {
        let current = CURRENT.with(|c| c.borrow().as_ref().map(|(id, _)| *id));
        if current == Some(self.id) { return; }
        // Out first, so nothing dropped here sees this window's values.
        let outgoing = take_all();
        match CURRENT.with(|c| c.borrow_mut().take()) {
            Some((_, table)) => *table.borrow_mut() = outgoing,
            // State nobody owns (made before any window): dropped.
            None => drop(outgoing),
        }
        let incoming = core::mem::take(&mut *self.table.borrow_mut());
        for (slot, value) in slots().into_iter().zip(incoming) {
            if let Some(value) = value { drop(slot.swap(Some(value))); }
        }
        CURRENT.with(|c| *c.borrow_mut() = Some((self.id, self.table.clone())));
    }

    /// Whether this window is current.
    pub fn is_current(&self) -> bool {
        CURRENT.with(|c| c.borrow().as_ref().is_some_and(|(id, _)| *id == self.id))
    }
}

impl Default for Window {
    fn default() -> Self { Self::new() }
}

impl Drop for Window {
    fn drop(&mut self) {
        // Its values end while it is current, so their cleanups touch
        // nothing of another window's: the graph first, then the reactive
        // root (its cleanups run with the graph gone), then the rest.
        self.enter();
        crate::graph::uninstall();
        crate::rx::drop_root();
        drop(take_all());
        CURRENT.with(|c| *c.borrow_mut() = None);
    }
}
