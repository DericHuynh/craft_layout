//! Data the whole app shares across windows ([`Shared`]).
//!
//! Each window has its own reactive root, so a cell or a collection made in
//! one window cannot be read in another. A [`Shared`] collection belongs to
//! the app instead: a value made once (in `main`, a setup function) and
//! cloned into each window's app. In a window, [`Ui::shared`] gives that
//! window's live view of it, an ordinary collection (`Keyed`): rows over it
//! (`for_each_in`), selections (`cx.select`) and entry writes
//! (`cx[item].done = true`) all work, and a reader of one key re-runs only
//! when that key changes, from any window.
//!
//! How it stays in step: a write in a window is copied to the store when
//! the window's rules have run; every window copies the keys changed since
//! its last look into its view at the start of its next settle pass
//! (`pipeline`). A write from outside any window (`Shared::insert`, a
//! network callback) reaches every window the same way.

#[allow(unused_imports)]
use super::*;
use alloc::collections::BTreeMap;
use core::cell::Cell;

struct Store<K, V> {
    id: u64,
    data: RefCell<BTreeMap<K, V>>,
    /// The change each key last had (its insert, update or removal).
    stamps: RefCell<BTreeMap<K, u64>>,
    /// The same, by change: a view catching up reads only what it missed.
    log: RefCell<BTreeMap<u64, K>>,
    /// The latest change.
    seq: Cell<u64>,
}

impl<K: Ord + Clone, V> Store<K, V> {
    fn stamp(&self, key: K) -> u64 {
        let seq = self.seq.get() + 1;
        self.seq.set(seq);
        if let Some(old) = self.stamps.borrow_mut().insert(key.clone(), seq) { self.log.borrow_mut().remove(&old); }
        self.log.borrow_mut().insert(seq, key);
        seq
    }
}

/// A collection the whole app shares: every window sees the same entries
/// ([`Ui::shared`]). Clone it into each window's app; it stays on the UI
/// thread.
pub struct Shared<K, V>(Rc<Store<K, V>>);

impl<K, V> Clone for Shared<K, V> {
    fn clone(&self) -> Self { Shared(self.0.clone()) }
}

crate::local::ui_local! {
    static NEXT_STORE: Cell<u64> = Cell::new(1);
}

impl<K: Ord + Clone + 'static, V: Clone + PartialEq + 'static> Default for Shared<K, V> {
    fn default() -> Self { Self::new() }
}

impl<K: Ord + Clone + 'static, V: Clone + PartialEq + 'static> Shared<K, V> {
    /// An empty collection.
    pub fn new() -> Self {
        let id = NEXT_STORE.with(|n| { let id = n.get(); n.set(id + 1); id });
        Shared(Rc::new(Store { id, data: RefCell::new(BTreeMap::new()), stamps: RefCell::new(BTreeMap::new()), log: RefCell::new(BTreeMap::new()), seq: Cell::new(0) }))
    }
    /// Sets `key`'s entry, for every window.
    pub fn insert(&self, key: K, value: V) {
        self.0.data.borrow_mut().insert(key.clone(), value);
        self.0.stamp(key);
    }
    /// Removes `key`'s entry, for every window.
    pub fn remove(&self, key: &K) {
        if self.0.data.borrow_mut().remove(key).is_some() { self.0.stamp(key.clone()); }
    }
    /// Changes `key`'s entry in place, for every window.
    pub fn update(&self, key: &K, f: impl FnOnce(&mut V)) {
        let changed = match self.0.data.borrow_mut().get_mut(key) { Some(value) => { f(value); true } None => false };
        if changed { self.0.stamp(key.clone()); }
    }
    /// `key`'s entry now (outside rules; in a window, read its view).
    pub fn get(&self, key: &K) -> Option<V> { self.0.data.borrow().get(key).cloned() }
    /// How many entries there are now.
    pub fn len(&self) -> usize { self.0.data.borrow().len() }
    /// Whether there are no entries now.
    pub fn is_empty(&self) -> bool { self.0.data.borrow().is_empty() }
}

/// A window's view of a store.
trait Mirror {
    /// Copy the store's changes since the last look into the view; whether
    /// any were copied.
    fn pull(&self, cx: &mut Ctx<'_>) -> bool;
}

struct View<K: 'static, V: 'static> {
    store: Rc<Store<K, V>>,
    keyed: Keyed<'static, K, V>,
    /// The store's change the view has caught up to.
    seen: Cell<u64>,
}

impl<K: Ord + Clone + 'static, V: Clone + PartialEq + 'static> Mirror for View<K, V> {
    fn pull(&self, cx: &mut Ctx<'_>) -> bool {
        let seen = self.seen.get();
        let now = self.store.seq.get();
        if seen == now { return false; }
        let changed: Vec<K> = self.store.log.borrow().range(seen + 1..).map(|(_, k)| k.clone()).collect();
        self.seen.set(now);
        cx.transaction(|cx| {
            for key in changed {
                let value = self.store.data.borrow().get(&key).cloned();
                match value {
                    Some(value) => if cx.get(self.keyed, &key) != Some(&value) { cx.insert(self.keyed, key, value); },
                    None => { cx.remove(self.keyed, &key); }
                }
            }
        });
        true
    }
}

crate::local::window_local! {
    /// This window's views of the stores it reads, by store id.
    static VIEWS: RefCell<Vec<(u64, Rc<dyn Mirror>, Rc<dyn core::any::Any>)>> = RefCell::new(Vec::new());
}

/// Bring this window's views of shared stores up to date (the reactive
/// phase of `pipeline::settle`); whether any changed.
pub(crate) fn pull() -> bool {
    let views: Vec<Rc<dyn Mirror>> = VIEWS.with(|v| v.borrow().iter().map(|(_, m, _)| m.clone()).collect());
    let mut any = false;
    for view in views {
        any |= with_root(|cx| view.pull(cx)).unwrap_or(false);
    }
    any
}

impl<'b> Ui<'b> {
    /// This window's live view of `store`: a collection like `cx.keyed()`'s,
    /// kept in step with every other window ([`Shared`]). The same view on
    /// every call in a window.
    pub fn shared<K: Ord + Clone + 'static, V: Clone + PartialEq + 'static>(&mut self, store: &Shared<K, V>) -> Keyed<'b, K, V> {
        let id = store.0.id;
        if let Some(view) = VIEWS.with(|v| v.borrow().iter().find(|(i, _, _)| *i == id).map(|(_, _, any)| any.clone())) {
            return view.downcast_ref::<View<K, V>>().expect("a store's view has its type").keyed.within();
        }
        // Made in the window's root: it lives as long as the window.
        let make = |root: &mut Ctx<'static>| {
        let keyed: Keyed<'static, K, V> = root.keyed();
        for (key, value) in store.0.data.borrow().iter() { root.insert(keyed, key.clone(), value.clone()); }
        let view = Rc::new(View { store: store.0.clone(), keyed, seen: Cell::new(store.0.seq.get()) });
        // A write in this window goes to the store: the keys that changed in
        // the view and differ from the store, after the window's rules run.
        // The rule reads the view alone (its change count); the store, which
        // is outside the graph, is read by the apply (`reactive/FAMILIES.md`
        // §3.9: a rule reads cells only).
        let watched = view.clone();
        let pushed = view.clone();
        let since = Cell::new(0u64);
        root.effect(
            move |cx| cx.changed_since(watched.keyed, 0).1,
            move |cx, _| {
                let (changed, now) = cx.changed_since(pushed.keyed, since.get());
                since.set(now);
                let diffs: Vec<(K, Option<V>)> = {
                    let data = pushed.store.data.borrow();
                    match changed {
                        Some(keys) => keys.into_iter().filter_map(|k| {
                            let value = cx.get(pushed.keyed, &k);
                            (data.get(&k) != value).then(|| { let value = value.cloned(); (k, value) })
                        }).collect(),
                        // The first look: the view was copied from the store.
                        None => {
                            let mut diffs: Vec<(K, Option<V>)> = cx.iter(pushed.keyed).filter(|(k, v)| data.get(k) != Some(v)).map(|(k, v)| (k.clone(), Some(v.clone()))).collect();
                            diffs.extend(data.keys().filter(|k| cx.get(pushed.keyed, k).is_none()).map(|k| (k.clone(), None)));
                            diffs
                        }
                    }
                };
                for (key, value) in diffs {
                    let caught_up = pushed.seen.get() == pushed.store.seq.get();
                    match value {
                        Some(value) => { pushed.store.data.borrow_mut().insert(key.clone(), value); }
                        None => { pushed.store.data.borrow_mut().remove(&key); }
                    }
                    let seq = pushed.store.stamp(key);
                    // This window has its own write already.
                    if caught_up { pushed.seen.set(seq); }
                }
            },
        );
        VIEWS.with(|v| v.borrow_mut().push((id, view.clone() as Rc<dyn Mirror>, view as Rc<dyn core::any::Any>)));
        keyed
        };
        // Under no values: it outlives the part that asked for it first.
        // SAFETY: the root is this window's, as is `VIEWS`.
        let keyed = with_none(|| unsafe { self.0.__at_root(make) });
        keyed.within()
    }
}
