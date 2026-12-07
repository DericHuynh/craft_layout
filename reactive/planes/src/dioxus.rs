//! A store Dioxus components read like signals: a component (or memo)
//! reading a cell through the [`Store`] is subscribed to it, and reruns
//! when, and only when, the cell's value changes (its equality cutoff: a
//! derived value recomputed to the same result reruns nothing).
//!
//! Each cell a component reads gets one watcher (`Cx::on_change`) holding
//! Dioxus' subscriber list; a write flushes, and a changed cell's watcher
//! marks its subscribers dirty. Cells no component reads pay nothing.

use crate::{Cx, Handle, Local};
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use core::cell::RefCell;
use core::ops::Index;
use dioxus_core::{ReactiveContext, Subscribers};

struct Inner {
    cx: RefCell<Cx<Local>>,
    /// The subscriber list of each cell a component has read.
    watched: RefCell<BTreeMap<u64, Subscribers>>,
}

/// A reactive context shared by a Dioxus app's components (`use_store`).
#[derive(Clone)]
pub struct Store(Rc<Inner>);

impl Default for Store {
    fn default() -> Self { Self::new() }
}

impl Store {
    pub fn new() -> Self {
        Store(Rc::new(Inner { cx: RefCell::new(Cx::new()), watched: RefCell::new(BTreeMap::new()) }))
    }

    /// Makes cells or changes them; effects and watchers run after (so the
    /// components that read a changed cell rerun).
    pub fn write<R>(&self, f: impl FnOnce(&mut Cx) -> R) -> R {
        let mut cx = self.0.cx.borrow_mut();
        let r = f(&mut cx);
        cx.flush();
        r
    }

    /// Subscribes the running component or memo, if any, to cell `h`.
    fn subscribe<H: Handle>(&self, h: H) {
        let Some(rc) = ReactiveContext::current() else { return };
        let key = h.raw();
        let existing = self.0.watched.borrow().get(&key).cloned();
        let subscribers = match existing {
            Some(subscribers) => subscribers,
            None => {
                let subscribers = Subscribers::new();
                let notify = subscribers.clone();
                let mut cx = self.0.cx.borrow_mut();
                cx.on_change(h, move |_| notify.visit(|rc| { rc.mark_dirty(); }));
                // The watcher's first run: it reads the cell, so its changes
                // reach it from now on.
                cx.flush();
                drop(cx);
                self.0.watched.borrow_mut().insert(key, subscribers.clone());
                subscribers
            }
        };
        rc.subscribe(subscribers);
    }

    /// Reads cell `h` with `f`, subscribing the running component.
    pub fn read<H: Handle, T, R>(&self, h: H, f: impl FnOnce(&T) -> R) -> R where Cx: Index<H, Output = T> {
        self.subscribe(h);
        let cx = self.0.cx.borrow();
        f(&cx[h])
    }

    /// Cell `h`'s value, subscribing the running component.
    pub fn get<H: Handle, T: Clone>(&self, h: H) -> T where Cx: Index<H, Output = T> {
        self.read(h, T::clone)
    }
}

/// The app's store: the nearest one provided above, or a new one provided
/// here.
pub fn use_store() -> Store {
    dioxus_core::use_hook(|| dioxus_core::try_consume_context::<Store>().unwrap_or_else(|| dioxus_core::provide_context(Store::new())))
}
