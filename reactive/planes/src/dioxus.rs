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

use crate::{Cx, Dynamic, Effect, Handle, Local, Mode, Shared, SharedCx};
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::ops::Index;
use dioxus_core::{ReactiveContext, Subscribers};
use std::sync::{Arc, Mutex};

/// Where a store's context lives.
trait Backend: Clone + 'static {
    type M: Mode;
    fn write<R>(&self, f: impl FnOnce(&mut Cx<Self::M>) -> R) -> R;
    fn read<R>(&self, f: impl FnOnce(&Cx<Self::M>) -> R) -> R;
    /// Subscribes `rc` to the cell whose handle is `key`.
    fn subscribe(&self, key: u64, rc: ReactiveContext);
}

/// Marks every context in `notify` dirty.
fn wake(notify: &Subscribers) { notify.visit(|rc| { rc.mark_dirty(); }); }

/// A cell by its handle's number.
#[derive(Clone, Copy)]
struct Raw(u64);
impl Handle<Dynamic> for Raw {
    fn raw(self) -> u64 { self.0 }
}

/// A cell components read: those subscribed, and its watcher (`None`: it
/// could not be made yet, `LocalBackend::waiting`).
struct Watched { subscribers: Subscribers, watcher: Option<Effect> }

/// The cells components read. A cell's place may be another's once it is
/// disposed: an entry counts while its watcher is on the cell.
#[derive(Default)]
struct Watchers {
    cells: BTreeMap<u64, Watched>,
    /// The entries at which those of cells gone, or read by none now, are
    /// looked for (twice as many as were left: a constant time each).
    sweep: usize,
}

impl Watchers {
    /// The readers of cell `key`, if it is watched.
    fn get<M: Mode>(&self, cx: &Cx<M>, key: u64) -> Option<Subscribers> {
        let cell = self.cells.get(&key)?;
        cell.watcher.is_none_or(|w| cx.watches(w, key)).then(|| cell.subscribers.clone())
    }

    /// Watches cell `key` from now on, by the effect `watch` makes. Its
    /// first run (in the flush) reads the cell, so its changes reach it.
    fn add<M: Mode>(&mut self, cx: &mut Cx<M>, key: u64, subscribers: Subscribers, watch: fn(&mut Cx<M>, Raw, Subscribers) -> Effect) {
        if self.cells.len() >= self.sweep.max(64) {
            self.cells.retain(|&key, cell| {
                let Some(w) = cell.watcher else { return true };
                let mut read = false;
                cell.subscribers.visit(|_| read = true);
                let keep = read && cx.watches(w, key);
                if !keep { cx.dispose(w); }
                keep
            });
            self.sweep = 2 * self.cells.len();
        }
        let watcher = watch(cx, Raw(key), subscribers.clone());
        if let Some(Watched { watcher: Some(old), .. }) = self.cells.insert(key, Watched { subscribers, watcher: Some(watcher) }) { cx.dispose(old); }
        cx.flush();
    }
}

/// A store's way of reading and writing its context, and watching cells.
#[allow(private_bounds)]
#[derive(Clone)]
pub struct StoreOf<B: Backend>(B);

/// A store on the UI thread.
pub type Store = StoreOf<LocalBackend>;
/// A store any thread may write (`Send + Sync`).
pub type SyncStore = StoreOf<SyncBackend>;

struct LocalStore {
    cx: RefCell<Cx<Local>>,
    watchers: RefCell<Watchers>,
    /// Cells first read inside another cell's [`StoreOf::read`], which
    /// borrows the context: watched before the next write. With each, the
    /// watcher of the cell last in its place.
    waiting: RefCell<Vec<(u64, Option<Effect>)>>,
}

#[doc(hidden)]
#[derive(Clone)]
pub struct LocalBackend(Rc<LocalStore>);

fn watch_local(cx: &mut Cx<Local>, h: Raw, notify: Subscribers) -> Effect { cx.on_change(h, move |_| wake(&notify)) }

impl Backend for LocalBackend {
    type M = Local;
    fn write<R>(&self, f: impl FnOnce(&mut Cx<Local>) -> R) -> R {
        let mut cx = self.0.cx.borrow_mut();
        loop {
            // Not borrowed as `add` runs the effects pending.
            let Some((key, old)) = self.0.waiting.borrow_mut().pop() else { break };
            if let Some(old) = old { cx.dispose(old); }
            let mut watchers = self.0.watchers.borrow_mut();
            let subscribers = watchers.cells[&key].subscribers.clone();
            watchers.add(&mut cx, key, subscribers, watch_local);
        }
        let r = f(&mut cx);
        cx.flush();
        r
    }
    fn read<R>(&self, f: impl FnOnce(&Cx<Local>) -> R) -> R { f(&self.0.cx.borrow()) }
    fn subscribe(&self, key: u64, rc: ReactiveContext) {
        let mut watchers = self.0.watchers.borrow_mut();
        let known = watchers.get(&self.0.cx.borrow(), key);
        rc.subscribe(known.unwrap_or_else(|| {
            let subscribers = Subscribers::new();
            if let Ok(mut cx) = self.0.cx.try_borrow_mut() {
                watchers.add(&mut cx, key, subscribers.clone(), watch_local);
            } else {
                let old = watchers.cells.insert(key, Watched { subscribers: subscribers.clone(), watcher: None });
                self.0.waiting.borrow_mut().push((key, old.and_then(|cell| cell.watcher)));
            }
            subscribers
        }));
    }
}

#[doc(hidden)]
#[derive(Clone)]
pub struct SyncBackend(SharedCx, Arc<Mutex<Watchers>>);

fn watch_shared(cx: &mut Cx<Shared>, h: Raw, notify: Subscribers) -> Effect { cx.on_change(h, move |_| wake(&notify)) }

impl Backend for SyncBackend {
    type M = Shared;
    fn write<R>(&self, f: impl FnOnce(&mut Cx<Shared>) -> R) -> R { self.0.write(f) }
    fn read<R>(&self, f: impl FnOnce(&Cx<Shared>) -> R) -> R { self.0.read(f) }
    fn subscribe(&self, key: u64, rc: ReactiveContext) {
        // The watchers' lock, then the context's, until `rc` is on the list
        // (a sweep takes a list no context is on). Nothing takes them the
        // other way round: a use of the store inside its `write` or `read`
        // would wait for itself.
        let mut watchers = self.1.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let known = self.0.read(|cx| watchers.get(cx, key));
        rc.subscribe(known.unwrap_or_else(|| {
            let subscribers = Subscribers::new();
            self.0.write(|cx| watchers.add(cx, key, subscribers.clone(), watch_shared));
            subscribers
        }));
    }
}

impl Store {
    /// A store with an empty context.
    pub fn new() -> Self { StoreOf(LocalBackend(Rc::new(LocalStore { cx: RefCell::new(Cx::new()), watchers: RefCell::default(), waiting: RefCell::default() }))) }
}

impl Default for Store {
    fn default() -> Self { Self::new() }
}

impl SyncStore {
    /// A store with an empty context.
    pub fn new() -> Self { StoreOf(SyncBackend(SharedCx::new(), Arc::new(Mutex::new(Watchers::default())))) }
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
        self.0.read(|cx| h.__check_root(cx.root_id()));
        self.0.subscribe(h.raw(), rc);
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
