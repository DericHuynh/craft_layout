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
    Close(craft_reactive::HandlerId<CloseQuestion>),
    Open(craft_reactive::HandlerId<OpenRequest>),
}

crate::local::ui_local! {
    static HOOKS: RefCell<Vec<(u64, Hook)>> = RefCell::new(Vec::new());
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

/// One window's state, while another window is current.
struct Saved {
    graph: crate::graph::Saved,
    rx: crate::rx::Saved,
    events: crate::events::Saved,
    tasks: crate::tasks::Saved,
    clock: f64,
    hooks: Vec<(u64, Hook)>,
}

fn save() -> Saved {
    Saved {
        graph: crate::graph::save(),
        rx: crate::rx::save(),
        events: crate::events::save(),
        tasks: crate::tasks::save(),
        clock: crate::app::save_clock(),
        hooks: HOOKS.with(|h| core::mem::take(&mut *h.borrow_mut())),
    }
}

fn restore(s: Saved) {
    crate::graph::restore(s.graph);
    crate::rx::restore(s.rx);
    crate::events::restore(s.events);
    crate::tasks::restore(s.tasks);
    crate::app::restore_clock(s.clock);
    HOOKS.with(|h| *h.borrow_mut() = s.hooks);
}

type Slot = Rc<RefCell<Option<Saved>>>;

crate::local::ui_local! {
    /// The current window, and where the state of the window it replaced
    /// goes.
    static CURRENT: RefCell<Option<(u64, Slot)>> = RefCell::new(None);
}

/// A window: its own element tree, reactive root, clock, timers, focus
/// and pointer state. Several can live on one thread (several OS windows,
/// several harnesses in a test); the one in use is current, and switching
/// saves the other's state and restores this one's. App-wide settings
/// (theme, keymap, preferences, images, fonts, locale) are shared.
pub struct Window {
    id: u64,
    slot: Slot,
}

impl Window {
    /// A new window, current from now on (its state starts empty).
    pub fn new() -> Self {
        let id = NEXT.with(|n| { let t = n.get(); n.set(t + 1); t });
        let window = Window { id: id | 1 << 63, slot: Rc::new(RefCell::new(None)) };
        window.enter();
        window
    }

    /// Make this window current: the calls that follow act on it.
    pub fn enter(&self) {
        let current = CURRENT.with(|c| c.borrow().as_ref().map(|(id, _)| *id));
        if current == Some(self.id) { return; }
        if let Some((_, slot)) = CURRENT.with(|c| c.borrow_mut().take()) {
            *slot.borrow_mut() = Some(save());
        } else {
            // State nobody owns (made before any window): set aside.
            drop(save());
        }
        if let Some(saved) = self.slot.borrow_mut().take() { restore(saved); }
        CURRENT.with(|c| *c.borrow_mut() = Some((self.id, self.slot.clone())));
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
        // Its state ends as the current window's, so its cleanups touch
        // nothing of another window's; then no window is current.
        self.enter();
        crate::graph::uninstall();
        crate::rx::drop_root();
        drop(save());
        CURRENT.with(|c| *c.borrow_mut() = None);
    }
}
