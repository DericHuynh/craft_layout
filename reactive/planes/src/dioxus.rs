//! Stores Dioxus components read like signals: a component (or memo)
//! reading a cell through a store is subscribed to it, and reruns when,
//! and only when, the cell's value changes (its equality cutoff: a derived
//! value recomputed to the same result reruns nothing).
//!
//! [`Store`] stays on the UI thread (a `Cx<Local>`, which may hold `Rc`s).
//! [`SyncStore`] is the counterpart of Dioxus' `SyncSignal`: a `SharedCx`
//! any thread may write, its readers woken wherever the write happens.
//!
//! Each cell a component reads gets one watcher (`Cx::on_change`) holding
//! Dioxus' subscriber list; a write flushes, and a changed cell's watcher
//! marks its subscribers dirty. Cells no component reads pay nothing.

use crate::{Cx, Dynamic, Handle, Local, Mode, Shared, SharedCx};
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use core::cell::RefCell;
use core::ops::Index;
use dioxus_core::{ReactiveContext, Subscribers};
use std::sync::{Arc, Mutex};

/// Where a store's context lives.
trait Backend: Clone + 'static {
    type M: Mode;
    fn write<R>(&self, f: impl FnOnce(&mut Cx<Self::M>) -> R) -> R;
    fn read<R>(&self, f: impl FnOnce(&Cx<Self::M>) -> R) -> R;
    fn watched(&self, key: u64) -> Option<Subscribers>;
    fn watch(&self, key: u64, subscribers: Subscribers);
    /// A watcher of cell `h` marking `notify`'s contexts dirty when it
    /// changes. Its first run (in the flush) reads the cell, so its changes
    /// reach it from then on.
    fn add_watcher<H: Handle<Dynamic>>(&self, h: H, notify: Subscribers);
}

/// Marks every context in `notify` dirty.
fn wake(notify: &Subscribers) { notify.visit(|rc| { rc.mark_dirty(); }); }

/// A store's way of reading and writing its context, and watching cells.
#[allow(private_bounds)]
#[derive(Clone)]
pub struct StoreOf<B: Backend>(B);

/// A store on the UI thread.
pub type Store = StoreOf<LocalBackend>;
/// A store any thread may write (`Send + Sync`).
pub type SyncStore = StoreOf<SyncBackend>;

#[doc(hidden)]
#[derive(Clone)]
pub struct LocalBackend(Rc<(RefCell<Cx<Local>>, RefCell<BTreeMap<u64, Subscribers>>)>);

impl Backend for LocalBackend {
    type M = Local;
    fn write<R>(&self, f: impl FnOnce(&mut Cx<Local>) -> R) -> R {
        let mut cx = self.0.0.borrow_mut();
        let r = f(&mut cx);
        cx.flush();
        r
    }
    fn read<R>(&self, f: impl FnOnce(&Cx<Local>) -> R) -> R { f(&self.0.0.borrow()) }
    fn watched(&self, key: u64) -> Option<Subscribers> { self.0.1.borrow().get(&key).cloned() }
    fn watch(&self, key: u64, subscribers: Subscribers) { self.0.1.borrow_mut().insert(key, subscribers); }
    fn add_watcher<H: Handle<Dynamic>>(&self, h: H, notify: Subscribers) { self.write(|cx| cx.on_change(h, move |_| wake(&notify))); }
}

#[doc(hidden)]
#[derive(Clone)]
pub struct SyncBackend(SharedCx, Arc<Mutex<BTreeMap<u64, Subscribers>>>);

impl Backend for SyncBackend {
    type M = Shared;
    fn write<R>(&self, f: impl FnOnce(&mut Cx<Shared>) -> R) -> R { self.0.write(f) }
    fn read<R>(&self, f: impl FnOnce(&Cx<Shared>) -> R) -> R { self.0.read(f) }
    fn watched(&self, key: u64) -> Option<Subscribers> { self.1.lock().unwrap().get(&key).cloned() }
    fn watch(&self, key: u64, subscribers: Subscribers) { self.1.lock().unwrap().insert(key, subscribers); }
    fn add_watcher<H: Handle<Dynamic>>(&self, h: H, notify: Subscribers) { self.write(|cx| cx.on_change(h, move |_| wake(&notify))); }
}

impl Store {
    pub fn new() -> Self { StoreOf(LocalBackend(Rc::new((RefCell::new(Cx::new()), RefCell::new(BTreeMap::new()))))) }
}

impl Default for Store {
    fn default() -> Self { Self::new() }
}

impl SyncStore {
    pub fn new() -> Self { StoreOf(SyncBackend(SharedCx::new(), Arc::new(Mutex::new(BTreeMap::new())))) }
}

impl Default for SyncStore {
    fn default() -> Self { Self::new() }
}

#[allow(private_bounds)]
impl<B: Backend> StoreOf<B> {
    /// Makes cells or changes them; effects and watchers run after (so the
    /// components that read a changed cell rerun).
    pub fn write<R>(&self, f: impl FnOnce(&mut Cx<B::M>) -> R) -> R { self.0.write(f) }

    /// Subscribes the running component or memo, if any, to cell `h`.
    fn subscribe<H: Handle<Dynamic>>(&self, h: H) {
        let Some(rc) = ReactiveContext::current() else { return };
        let key = h.raw();
        let subscribers = match self.0.watched(key) {
            Some(subscribers) => subscribers,
            None => {
                let subscribers = Subscribers::new();
                self.0.add_watcher(h, subscribers.clone());
                self.0.watch(key, subscribers.clone());
                subscribers
            }
        };
        rc.subscribe(subscribers);
    }

    /// Reads cell `h` with `f`, subscribing the running component.
    pub fn read<H: Handle<Dynamic>, T, R>(&self, h: H, f: impl FnOnce(&T) -> R) -> R where Cx<B::M>: Index<H, Output = T> {
        self.subscribe(h);
        self.0.read(|cx| f(&cx[h]))
    }

    /// Cell `h`'s value, subscribing the running component.
    pub fn get<H: Handle<Dynamic>, T: Clone>(&self, h: H) -> T where Cx<B::M>: Index<H, Output = T> {
        self.read(h, T::clone)
    }
}

/// The app's store: the nearest one provided above, or a new one provided
/// here.
pub fn use_store() -> Store {
    dioxus_core::use_hook(|| dioxus_core::try_consume_context::<Store>().unwrap_or_else(|| dioxus_core::provide_context(Store::new())))
}

/// [`use_store`] for a [`SyncStore`].
pub fn use_sync_store() -> SyncStore {
    dioxus_core::use_hook(|| dioxus_core::try_consume_context::<SyncStore>().unwrap_or_else(|| dioxus_core::provide_context(SyncStore::new())))
}
