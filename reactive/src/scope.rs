//! Child scopes: what a component makes lives as long as the component.
//!
//! [`Cx::scope`] runs a build closure with a [`Scoped`] context that is
//! higher-ranked over the scope's lifetime `'b`. Its creators hand out `&'b`
//! handles, owned by the scope, and its closures may capture them. The
//! scope ends with [`Cx::dispose_scope`]: its child scopes first, then its
//! cleanups, effects and tasks stop at once, and its cells and memory are
//! freed when the outermost transaction ends, so a handler may dispose its
//! own scope and go on running.
//!
//! The brand stops a handle leaving its scope. A scope's handles are `&'b`,
//! and `'b` is a fresh lifetime of the build closure: storing one anywhere
//! that outlives the build, a parent's or a sibling's cell, does not
//! compile.
//!
//! ```compile_fail
//! craft_reactive::root(|cx| {
//!     let slot = cx.input(None);
//!     cx.scope(|cx| { let inner = cx.input(1); cx[slot] = Some(inner); });
//! });
//! ```
//!
//! nor can a handle leave through the build's result:
//!
//! ```compile_fail
//! craft_reactive::root(|cx| {
//!     let (_, inner) = cx.scope(|cx| cx.input(1));
//! });
//! ```
//!
//! A child scope may use its parents' handles, and a scope made later, from
//! an effect of its parent ([`Cx::scope_in`]), too:
//!
//! ```
//! craft_reactive::root(|cx| {
//!     let shown = cx.input(true);
//!     cx.scope(|cx| {
//!         let count = cx.input(0);
//!         let this = cx.this();
//!         cx.effect(|cx| cx[shown], move |cx, shown| if shown {
//!             cx.scope_in(this, |cx| { let label = cx.derive(|cx| cx[count] + 1); let _ = cx[label]; });
//!         });
//!     });
//! });
//! ```
//!
//! # Safety
//!
//! What a scope stores in the root (rules, sinks, cleanups, futures) has
//! `'b` erased to the root's `'s`. That is sound because none of it runs or
//! is reachable after the scope stops: effects and tasks are disposed and
//! cleanups run at [`Cx::dispose_scope`], and no handle of the root or of
//! another scope can name `'b`, so no rule outside the scope reads its
//! cells. Its cells and allocations are freed only when the outermost
//! transaction has ended and nothing is flushing, so no closure of the
//! scope is on the stack: a scope's own handler that disposes it keeps its
//! handles valid until it returns.

use super::*;

const NO_SCOPE: u32 = u32::MAX;

/// A scope's record in the root.
pub(crate) struct ScopeRec<'s, 'env> {
    parent: u32,
    generation: u32,
    live: bool,
    children: Vec<u32>,
    /// The cells it made: freed with it.
    nodes: Vec<u32>,
    effects: Vec<Effect<'s>>,
    tasks: Vec<Task<'s>>,
    cleanups: Vec<Cleanup<'s, 'env>>,
    /// Its values, rules and allocations, freed newest first.
    owned: crate::arena::Arena,
    /// Its handlers' slots: freed when it ends.
    handlers: Vec<u32>,
    /// Its collections ([`Scoped::keyed`], [`Scoped::family`]): the nodes
    /// each made, also after it was made (entries, members), are freed with
    /// the scope's own.
    collections: Vec<*const (dyn crate::OwnedNodes + 's)>,
}

/// A handler's closure, erased to the root's lifetime (module docs): it
/// gets the root re-entered in its scope, and the event as `Any`.
type HandlerFn<'s, 'env> = Box<dyn Fn(&mut Cx<'s, 'env>, &dyn core::any::Any) + 's>;

/// A handler's slot: its generation (bumped when its scope ends), its
/// scope, and its closure (taken out while it runs).
pub(crate) struct HandlerSlot<'s, 'env> {
    generation: u32,
    scope: u32,
    f: Option<HandlerFn<'s, 'env>>,
}

/// A handler a scope made ([`Scoped::handler`]), to run later with
/// [`Cx::call`]. Plain data with no lifetime: a host (an element graph)
/// keeps it anywhere; once its scope ends, calling it does nothing.
pub struct HandlerId<E> {
    slot: u32,
    generation: u32,
    _event: PhantomData<fn(&E)>,
}

impl<E> Clone for HandlerId<E> {
    fn clone(&self) -> Self { *self }
}

impl<E> Copy for HandlerId<E> {}

impl<E> PartialEq for HandlerId<E> {
    fn eq(&self, other: &Self) -> bool { (self.slot, self.generation) == (other.slot, other.generation) }
}

impl<E> Eq for HandlerId<E> {}

impl<E> core::fmt::Debug for HandlerId<E> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result { write!(f, "HandlerId({}#{})", self.slot, self.generation) }
}

/// A scope, as its own code sees it: to make scopes under it later, from
/// its effects or handlers ([`Cx::scope_in`]). `'b` is its lifetime.
#[derive(Clone, Copy)]
pub struct Scope<'b> {
    index: u32,
    generation: u32,
    _brand: Invariant<'b>,
}

/// A scope, as its maker keeps it: to end it with [`Cx::dispose_scope`].
/// A stale one (its scope already ended) does nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Child<'s> {
    index: u32,
    generation: u32,
    _brand: Invariant<'s>,
}

/// The context of a scope's build: [`Cx`] whose creators make cells the
/// scope owns, handed out as `&'b`. `'p` is the parent scope's lifetime
/// (the root's for a scope of the root), which outlives `'b`, so the
/// scope's closures may capture its parents' handles. Reads and writes are
/// [`Cx`]'s (`cx[h]`, [`Cx::set`], and every `&self` method through
/// `Deref`).
#[repr(transparent)]
pub struct Scoped<'b, 'p, 's, 'env> {
    cx: Cx<'s, 'env>,
    _scope: PhantomData<(Invariant<'b>, &'b &'p ())>,
}

/// `Box<dyn ..+'b>` as `Box<dyn ..+'s>`: a scope's closure stored in the
/// root. The caller ties it to the scope (module docs).
macro_rules! erase {
    ($value:expr, $from:ty => $to:ty) => {{
        let boxed: Box<$from> = Box::new($value);
        // SAFETY: the same trait object with a longer lifetime bound; the
        // scope stops it before `'b` can end (module docs).
        unsafe { core::mem::transmute::<Box<$from>, Box<$to>>(boxed) }
    }};
}

impl<'s, 'env> Cx<'s, 'env> {
    /// Runs `build` in a new scope of the root, which lives until
    /// [`Cx::dispose_scope`]. Returns the scope and what `build` returns,
    /// which cannot hold the scope's handles.
    pub fn scope<R>(&mut self, build: impl for<'b> FnOnce(&mut Scoped<'b, 's, 's, 'env>) -> R) -> (Child<'s>, R) {
        self.open_scope(NO_SCOPE, |cx| build(cx.scoped()))
    }

    /// Runs `build` in a new scope under `parent`, which ends with it: a
    /// parent makes its children here from its effects and handlers (a
    /// branch shown, a row added). Under a parent that has ended, the scope
    /// is ended at once.
    pub fn scope_in<'p, R>(&mut self, parent: Scope<'p>, build: impl for<'b> FnOnce(&mut Scoped<'b, 'p, 's, 'env>) -> R) -> (Child<'s>, R) {
        let live = self.scopes.get(parent.index as usize).is_some_and(|p| p.live && p.generation == parent.generation);
        let (child, out) = self.open_scope(if live { parent.index } else { NO_SCOPE }, |cx| build(cx.scoped()));
        if !live { self.dispose_scope(child); }
        (child, out)
    }

    /// Runs `f` inside `scope` again, from one of its handlers or effects
    /// (which get only `&mut Cx`), so that what `f` makes is owned by the
    /// scope: a fetch a refresh button starts is cancelled when its screen
    /// closes. `None`, without running `f`, if the scope has ended.
    pub fn enter<'b, R>(&mut self, scope: Scope<'b>, f: impl FnOnce(&mut Scoped<'b, 'b, 's, 'env>) -> R) -> Option<R> {
        let live = self.scopes.get(scope.index as usize).is_some_and(|rec| rec.live && rec.generation == scope.generation);
        if !live { return None; }
        self.building.push(scope.index);
        let out = self.transaction(|cx| f(cx.scoped()));
        self.building.pop();
        Some(out)
    }

    /// Ends a scope: its child scopes first, then its cleanups (newest
    /// first), effects and tasks stop now; its cells and memory are freed
    /// when the outermost transaction ends.
    pub fn dispose_scope(&mut self, child: Child<'s>) {
        let Some(rec) = self.scopes.get(child.index as usize) else { return };
        if !rec.live || rec.generation != child.generation { return; }
        self.transaction(|cx| cx.stop_scope(child.index));
    }

    /// Runs the handler `id` with `event`, inside its scope and a
    /// transaction. Whether it ran: a handler whose scope has ended (a stale
    /// id) does nothing, and neither does one already running further up
    /// the stack. Its scope may end while it runs: its memory is freed only
    /// after the transaction, and the handler with it.
    pub fn call<E: 'static>(&mut self, id: HandlerId<E>, event: &E) -> bool {
        self.transaction(|cx| {
            let Some(slot) = cx.handlers.get_mut(id.slot as usize) else { return false };
            if slot.generation != id.generation { return false; }
            let Some(f) = slot.f.take() else { return false };
            let scope = slot.scope;
            cx.building.push(scope);
            f(cx, event);
            cx.building.pop();
            // Back in its slot, unless its scope ended meanwhile: then it
            // goes now, before the scope's memory (freed at the end of the
            // outermost transaction).
            match cx.handlers.get_mut(id.slot as usize) {
                Some(slot) if slot.generation == id.generation => slot.f = Some(f),
                _ => drop(f),
            }
            true
        })
    }

    /// Whether the handler `id` is still callable (its scope has not
    /// ended).
    pub fn has_handler<E: 'static>(&self, id: HandlerId<E>) -> bool {
        self.handlers.get(id.slot as usize).is_some_and(|slot| slot.generation == id.generation)
    }

    /// Whether `child` has not ended.
    pub fn is_live(&self, child: Child<'s>) -> bool {
        self.scopes.get(child.index as usize).is_some_and(|rec| rec.live && rec.generation == child.generation)
    }

    fn open_scope<R>(&mut self, parent: u32, build: impl FnOnce(&mut Self) -> R) -> (Child<'s>, R) {
        let (index, generation) = self.push_scope(parent);
        // Built in a transaction: its effects deliver once it is complete.
        let out = self.transaction(|cx| build(cx));
        self.building.pop();
        (Child { index, generation, _brand: PhantomData }, out)
    }

    /// A new scope under `parent`, being built: one copy for every scope's
    /// (`open_scope` is made once per build closure).
    #[inline(never)]
    fn push_scope(&mut self, parent: u32) -> (u32, u32) {
        let rec = ScopeRec { parent, generation: 0, live: true, children: Vec::new(), nodes: Vec::new(), effects: Vec::new(), tasks: Vec::new(), cleanups: Vec::new(), owned: crate::arena::Arena::new(256), handlers: Vec::new(), collections: Vec::new() };
        let index = match self.free_scopes.pop() {
            Some(i) => {
                let generation = self.scopes[i as usize].generation;
                self.scopes[i as usize] = ScopeRec { generation, ..rec };
                i
            }
            None => {
                self.scopes.push(rec);
                self.scopes.len() as u32 - 1
            }
        };
        if parent != NO_SCOPE { self.scopes[parent as usize].children.push(index); }
        let generation = self.scopes[index as usize].generation;
        self.building.push(index);
        (index, generation)
    }

    fn scoped<'b, 'p>(&mut self) -> &mut Scoped<'b, 'p, 's, 'env> {
        // SAFETY: `Scoped` is a `repr(transparent)` wrapper of `Cx`.
        unsafe { &mut *(self as *mut Self as *mut Scoped<'b, 'p, 's, 'env>) }
    }

    fn stop_scope(&mut self, index: u32) {
        let i = index as usize;
        if !self.scopes[i].live { return; }
        for child in core::mem::take(&mut self.scopes[i].children).into_iter().rev() {
            self.stop_scope(child);
        }
        self.scopes[i].live = false;
        let parent = self.scopes[i].parent;
        if parent != NO_SCOPE { self.scopes[parent as usize].children.retain(|&c| c != index); }
        for cleanup in core::mem::take(&mut self.scopes[i].cleanups).into_iter().rev() { cleanup(self); }
        for effect in core::mem::take(&mut self.scopes[i].effects).into_iter().rev() { self.dispose(effect); }
        for task in core::mem::take(&mut self.scopes[i].tasks) { self.cancel(task); }
        // Its handlers: stale from now; a running one is dropped when it
        // returns (`call`).
        for slot in core::mem::take(&mut self.scopes[i].handlers) {
            let h = &mut self.handlers[slot as usize];
            drop(h.f.take());
            // A slot whose generation would wrap is retired, not reused: no
            // id is issued with `u32::MAX`, so a stale one never matches
            // again (`verus/slots.rs`).
            h.generation += 1;
            if h.generation != u32::MAX { self.free_handlers.push(slot); }
        }
        self.doomed.push(index);
    }

    /// Stops every live scope: at teardown, before the root's cleanups.
    pub(crate) fn stop_scopes(&mut self) {
        for i in 0..self.scopes.len() as u32 {
            if self.scopes[i as usize].live && self.scopes[i as usize].parent == NO_SCOPE { self.stop_scope(i); }
        }
    }

    /// Frees the cells and memory of the scopes that have ended, once no
    /// transaction or flush is running.
    pub(crate) fn free_ended(&mut self) {
        if self.depth != 0 || self.flushing { return; }
        while let Some(index) = self.doomed.pop() {
            let i = index as usize;
            let mut nodes = core::mem::take(&mut self.scopes[i].nodes);
            // Its collections' nodes, read before their memory goes.
            for collection in core::mem::take(&mut self.scopes[i].collections) {
                // SAFETY: the collection is in this scope's arena, freed below.
                unsafe { (*collection).detach() };
                nodes.extend(unsafe { (*collection).owned_nodes() });
                if let Some(slot) = unsafe { (*collection).map_slot() } {
                    let graph = self.graph.get_mut();
                    graph.maps[slot as usize].1.clear();
                    graph.free_maps.push(slot);
                }
            }
            let graph = self.graph.get_mut();
            for &id in &nodes {
                for (source, _) in graph.take_sources(id).iter().copied() {
                    let subs = &mut graph.nodes[source as usize].subscribers;
                    subs.retain(|&s| s != id);
                    if subs.is_empty() { graph.orphans.push(source); }
                }
                for reader in core::mem::take(&mut graph.nodes[id as usize].subscribers).iter().copied() {
                    graph.sources_mut(reader).retain(|&(s, _)| s != id);
                }
                graph.set_kind(id, Kind::Free);
                let node = &mut graph.nodes[id as usize];
                node.mark = Mark::Clean;
                node.hold = 0;
                node.bits = 0;
                graph.node_group.remove(&id);
                graph.free.push(id);
            }
            for &id in &nodes { self.release(id); }
            // Newest first: a rule is freed before the cell it writes.
            // The scope has ended and nothing it made runs or is reachable
            // (module docs).
            self.scopes[i].owned.clear();
            // Retired at the last generation, as a handler slot is.
            self.scopes[i].generation += 1;
            if self.scopes[i].generation != u32::MAX { self.free_scopes.push(index); }
        }
    }

    /// Frees every scope's memory: when the root ends.
    pub(crate) fn drop_scopes(&mut self) {
        // Handlers before the memory they borrow.
        self.handlers.clear();
        for rec in self.scopes.iter_mut().rev() {
            rec.cleanups.clear();
            // The root is ending; nothing runs any more.
            rec.owned.clear();
        }
    }
}

impl<'b, 'p, 's, 'env> Scoped<'b, 'p, 's, 'env> {
    fn index(&self) -> u32 { *self.cx.building.last().expect("a scope is being built") }

    fn rec(&mut self) -> &mut ScopeRec<'s, 'env> {
        let i = self.index() as usize;
        &mut self.cx.scopes[i]
    }

    fn keep<X: 'b>(&mut self, value: X) -> *mut X {
        self.rec().owned.alloc(value)
    }

    /// A handler this scope owns: `f` runs, inside this scope, each time
    /// the host calls the returned id ([`Cx::call`]) with an event. The id
    /// goes stale when the scope ends.
    pub fn handler<E: 'static>(&mut self, f: impl Fn(&mut Scoped<'b, 'b, 's, 'env>, &E) + 'b) -> HandlerId<E> {
        let wrapped = move |cx: &mut Cx<'s, 'env>, event: &dyn core::any::Any| {
            if let Some(event) = event.downcast_ref::<E>() { f(cx.scoped(), event) }
        };
        let f = erase!(wrapped, dyn Fn(&mut Cx<'s, 'env>, &dyn core::any::Any) + 'b => dyn Fn(&mut Cx<'s, 'env>, &dyn core::any::Any) + 's);
        let (slot, generation) = self.add_handler(f);
        HandlerId { slot, generation, _event: PhantomData }
    }

    /// A handler's slot, apart from its closure's type: one copy for every
    /// handler's (`handler` is made once per closure).
    #[inline(never)]
    fn add_handler(&mut self, f: HandlerFn<'s, 'env>) -> (u32, u32) {
        let scope = self.index();
        let slot = match self.cx.free_handlers.pop() {
            Some(slot) => {
                let h = &mut self.cx.handlers[slot as usize];
                h.scope = scope;
                h.f = Some(f);
                slot
            }
            None => {
                self.cx.handlers.push(HandlerSlot { generation: 0, scope, f: Some(f) });
                self.cx.handlers.len() as u32 - 1
            }
        };
        self.rec().handlers.push(slot);
        (slot, self.cx.handlers[slot as usize].generation)
    }

    /// This scope, to make scopes under it later ([`Cx::scope_in`]).
    pub fn this(&self) -> Scope<'b> {
        let index = self.index();
        Scope { index, generation: self.cx.scopes[index as usize].generation, _brand: PhantomData }
    }

    /// The root context, to make cells that outlive this scope. Rarely
    /// needed: what a component makes belongs in its scope.
    pub fn root(&mut self) -> &mut Cx<'s, 'env> { &mut self.cx }

    /// A state owned by this scope.
    pub fn input<T: 'b>(&mut self, value: T) -> &'b Input<'s, T> {
        let id = self.cx.add_node(Kind::Input);
        self.rec().nodes.push(id);
        let ptr = self.keep(Input { id, value: UnsafeCell::new(value), _brand: PhantomData });
        // SAFETY: freed when the scope ends, after every `'b` closure.
        unsafe { &*ptr }
    }

    /// A derived cell owned by this scope ([`Cx::derive`]).
    #[track_caller]
    pub fn derive<T: PartialEq + 'b>(&mut self, f: impl Fn(&Cx<'s, 'env>) -> T + 'b) -> &'b Derived<'s, T> {
        let id = self.cx.add_node(Kind::Input);
        self.cx.graph.get_mut().note_made(id, core::panic::Location::caller());
        self.rec().nodes.push(id);
        let value = self.cx.run_tracked(id, || f(&self.cx));
        let compute = self.keep(Compute { cell: Derived { id, value: UnsafeCell::new(value), _brand: PhantomData }, f });
        let rule: *const (dyn Recompute<'s, 'env> + 'b) = compute;
        // SAFETY: the rule lives in the scope and its node is freed with it
        // (module docs).
        let rule: *const (dyn Recompute<'s, 'env> + 's) = unsafe { core::mem::transmute(rule) };
        self.cx.graph.get_mut().set_kind(id, Kind::Derived(rule));
        // SAFETY: as in `input`; the cell lives inside its rule's allocation.
        unsafe { &(*compute).cell }
    }

    /// A derived cell edited in place, owned by this scope
    /// ([`Cx::derive_in_place`]).
    #[track_caller]
    pub fn derive_in_place<T: Clone + 'b>(&mut self, init: T, f: impl Fn(&Cx<'s, 'env>, &mut T) -> bool + 'b) -> &'b Derived<'s, T> {
        let id = self.cx.add_node(Kind::Input);
        self.cx.graph.get_mut().note_made(id, core::panic::Location::caller());
        self.rec().nodes.push(id);
        let mut value = init;
        self.cx.run_tracked(id, || f(&self.cx, &mut value));
        let compute = self.keep(crate::ComputeInPlace { cell: Derived { id, value: UnsafeCell::new(value), _brand: PhantomData }, f });
        let rule: *const (dyn Recompute<'s, 'env> + 'b) = compute;
        // SAFETY: as in `derive`.
        let rule: *const (dyn Recompute<'s, 'env> + 's) = unsafe { core::mem::transmute(rule) };
        self.cx.graph.get_mut().set_kind(id, Kind::Derived(rule));
        // SAFETY: as in `input`.
        unsafe { &(*compute).cell }
    }

    /// A derived cell you may also write, owned by this scope
    /// ([`Cx::writable`]).
    #[track_caller]
    pub fn writable<T: PartialEq + 'b>(&mut self, f: impl Fn(&Cx<'s, 'env>) -> T + 'b) -> &'b Writable<'s, T> {
        let cell = self.derive(f);
        // SAFETY: `Writable` is a `repr(transparent)` wrapper of `Derived`.
        unsafe { &*(cell as *const Derived<'s, T> as *const Writable<'s, T>) }
    }

    /// The key `source` chooses, read per key, owned by this scope
    /// ([`Cx::which`]).
    pub fn which<K: PartialEq + Clone + core::hash::Hash + 's>(&mut self, source: impl Fn(&Cx<'s, 'env>) -> K + 'b) -> crate::Which<'b, 's, K> {
        let first = source(&self.cx);
        let chosen = self.input(first);
        // Its key nodes go with this scope, as a collection's do.
        let keys = self.keep(crate::WhichKeys::new());
        let erased: *const (dyn crate::OwnedNodes + 's) = keys;
        self.rec().collections.push(erased);
        // SAFETY: as in `input`.
        let keys: &'b crate::WhichKeys = unsafe { &*keys };
        self.effect(source, move |cx, new| crate::choose(cx, chosen, keys, new));
        crate::Which { chosen, keys }
    }

    /// An effect that stops when this scope ends ([`Cx::effect`]).
    pub fn effect<T: PartialEq + Clone + 's>(&mut self, compute: impl Fn(&Cx<'s, 'env>) -> T + 'b, apply: impl FnMut(&mut Cx<'s, 'env>, T) + 'b) -> Effect<'s> {
        const { assert!(core::mem::size_of::<T>() != 0, "an effect's compute must return the values its apply depends on (it returned a zero-sized value, which never changes)") };
        let compute = erase!(compute, dyn Fn(&Cx<'s, 'env>) -> T + 'b => dyn Fn(&Cx<'s, 'env>) -> T + 's);
        let apply = erase!(apply, dyn FnMut(&mut Cx<'s, 'env>, T) + 'b => dyn FnMut(&mut Cx<'s, 'env>, T) + 's);
        let effect = self.cx.effect(compute, apply);
        self.rec().effects.push(effect);
        effect
    }

    /// Runs `cleanup` when this scope ends, newest first.
    pub fn on_cleanup(&mut self, cleanup: impl FnOnce(&mut Cx<'s, 'env>) + 'b) {
        let cleanup = erase!(cleanup, dyn FnOnce(&mut Cx<'s, 'env>) + 'b => dyn FnOnce(&mut Cx<'s, 'env>) + 's);
        self.rec().cleanups.push(cleanup);
    }

    /// A cell of a `#[derive(Model)]` struct owned by this scope
    /// ([`Cx::model`]): its fields are handles of their own.
    pub fn model<T: crate::Model + 'b>(&mut self, value: T) -> &'b T::Cells<'b, crate::Input<'s, T>> {
        let whole = self.input(value);
        let mut store = crate::Store::new(&mut self.rec().owned);
        let cells = T::cells(whole, &mut store);
        store.keep(cells)
    }

    /// A value owned by this scope, handed out as `&'b`: a closure or
    /// object its closures share.
    pub fn alloc<X: 'b>(&mut self, value: X) -> &'b X {
        let ptr = self.keep(value);
        // SAFETY: as in `input`.
        unsafe { &*ptr }
    }

    /// A future cancelled when this scope ends ([`Cx::task`]).
    pub fn task<T: 's>(&mut self, future: impl Future<Output = T> + 'b, done: impl FnOnce(&mut Cx<'s, 'env>, T) + 'b) -> Task<'s> {
        let future = core::pin::Pin::from(erase!(future, dyn Future<Output = T> + 'b => dyn Future<Output = T> + 's));
        let done = erase!(done, dyn FnOnce(&mut Cx<'s, 'env>, T) + 'b => dyn FnOnce(&mut Cx<'s, 'env>, T) + 's);
        let task = self.cx.task(future, done);
        self.rec().tasks.push(task);
        task
    }

    /// Runs `build` in a scope under this one, which ends with it.
    pub fn scope<R>(&mut self, build: impl for<'c> FnOnce(&mut Scoped<'c, 'b, 's, 'env>) -> R) -> (Child<'s>, R) {
        let parent = self.index();
        self.cx.open_scope(parent, |cx| build(cx.scoped()))
    }

    /// An empty collection owned by this scope ([`Cx::keyed`]): it, its
    /// entries' cells and every cell its reads made go when the scope ends.
    pub fn keyed<K: Ord + Clone + 's, V: 's>(&mut self) -> &'b crate::Keyed<'s, K, V> {
        let structure = self.cx.add_node(Kind::Input);
        let changes = self.cx.add_node(Kind::Input);
        let ptr = self.keep(crate::Keyed::empty(structure, changes));
        let erased: *const (dyn crate::OwnedNodes + 's) = ptr;
        self.rec().collections.push(erased);
        // SAFETY: as in `input`.
        unsafe { &*ptr }
    }

    /// A cell per key, made on first read, owned by this scope
    /// ([`Cx::family`]): the members and the rule go when the scope ends.
    pub fn family<K: Ord + Clone + 's, V: PartialEq + 's>(&mut self, rule: impl Fn(&Cx<'s, 'env>, &K) -> V + 'b) -> &'b crate::Family<'s, K, V> {
        let wrapped = move |cx: &Cx<'s, 'env>, _: &'s crate::Family<'s, K, V>, key: &K| rule(cx, key);
        let boxed = Box::into_raw(Box::new(crate::RuleFor::<'env, _>(wrapped, PhantomData)));
        fn owned<X>(ptr: *mut X) -> crate::Owned { crate::Owned { ptr: ptr as *mut u8, drop: crate::drop_box::<X> } }
        let rule_owned = owned(boxed);
        let rule: *const (dyn crate::MemberRule<'s, K, V> + 'b) = boxed;
        // SAFETY: the rule lives in the family, which this scope frees after
        // its members have left the graph (module docs).
        let rule: *const (dyn crate::MemberRule<'s, K, V> + 's) = unsafe { core::mem::transmute(rule) };
        let ptr = self.keep(crate::Family { members: core::cell::RefCell::new(BTreeMap::new()), rule, rule_owned, _brand: PhantomData });
        let erased: *const (dyn crate::OwnedNodes + 's) = ptr;
        self.rec().collections.push(erased);
        // SAFETY: as in `input`.
        unsafe { &*ptr }
    }

    /// A family whose rule reads its own members ([`Cx::recursive_family`]),
    /// owned by this scope: the members and the rule go when the scope ends.
    pub fn recursive_family<K: Ord + Clone + 's, V: PartialEq + 's, F: Fn(&Cx<'s, 'env>, &'s crate::Family<'s, K, V>, &K) -> V + 'b>(&mut self, rule: F) -> &'b crate::Family<'s, K, V> {
        let boxed = Box::into_raw(Box::new(crate::RuleFor::<'env, F>(rule, PhantomData)));
        let rule_owned = crate::Owned { ptr: boxed as *mut u8, drop: crate::drop_box::<crate::RuleFor<'env, F>> };
        let rule: *const (dyn crate::MemberRule<'s, K, V> + 'b) = boxed;
        // SAFETY: as in `family`.
        let rule: *const (dyn crate::MemberRule<'s, K, V> + 's) = unsafe { core::mem::transmute(rule) };
        let ptr = self.keep(crate::Family { members: core::cell::RefCell::new(BTreeMap::new()), rule, rule_owned, _brand: PhantomData });
        let erased: *const (dyn crate::OwnedNodes + 's) = ptr;
        self.rec().collections.push(erased);
        // SAFETY: as in `input`.
        unsafe { &*ptr }
    }

    /// A collection a rule keeps by editing its previous output
    /// ([`Cx::project`]), owned by this scope: its entries, flags and rule
    /// go when the scope ends.
    pub fn project<K: Ord + Clone + 's, V: PartialEq + 's>(&mut self, rule: impl Fn(&Cx<'s, 'env>, &mut crate::Draft<'_, K, V>) + 'b) -> &'b crate::Projection<'s, K, V> {
        let driver = self.cx.add_node(Kind::Input);
        let (structure, structure_flag) = self.cx.new_flag(driver);
        let (changes, changes_flag) = self.cx.new_flag(driver);
        let mut out = crate::Keyed::<'s, K, V>::empty(structure, changes);
        out.driver = Some(driver);
        *out.flags.get_mut() = alloc::vec![structure_flag, changes_flag];
        let out = self.keep(out);
        let erased: *const (dyn crate::OwnedNodes + 's) = out;
        self.rec().collections.push(erased);
        // SAFETY: as in `input`.
        let keyed: &'s crate::Keyed<'s, K, V> = unsafe { &*out };
        let rule = self.keep(crate::ProjectRule { keyed, rule, held: UnsafeCell::new(Vec::new()) });
        let compute: *const (dyn Recompute<'s, 'env> + 'b) = rule;
        // SAFETY: the rule lives in the scope and its driver is freed with
        // it (module docs).
        let compute: *const (dyn Recompute<'s, 'env> + 's) = unsafe { core::mem::transmute(compute) };
        self.cx.start(driver, compute);
        // SAFETY: `Projection` is `repr(transparent)`.
        unsafe { &*(keyed as *const crate::Keyed<'s, K, V> as *const crate::Projection<'s, K, V>) }
    }

    /// An aggregate over a collection, kept incrementally ([`Iter::sum`](crate::Iter::sum)),
    /// owned by this scope: its cell goes when the scope ends, and the
    /// collection, which outlives it, stops touching it.
    pub(crate) fn fold_in<K: 's, V: 's, A: crate::Group + 's, C: crate::Collection<'s, K, V> + ?Sized>(&mut self, collection: &'b C, map: impl Fn(&K, &V) -> A + 'b) -> &'b Derived<'s, A> {
        // SAFETY: the source outlives this scope's `'b`; the fold leaves
        // its list when the scope is freed (`OwnedNodes::detach`).
        let keyed: &'s crate::Keyed<'s, K, V> = unsafe { &*(collection.keyed() as *const crate::Keyed<'s, K, V>) };
        if let Some(driver) = keyed.driver { self.cx.refresh(driver); }
        let id = self.cx.add_node(Kind::Input);
        self.rec().nodes.push(id);
        let cell = self.keep(Derived { id, value: UnsafeCell::new(A::zero()), _brand: PhantomData });
        // SAFETY: `&mut self`: no shared reference into the collection is alive.
        let inner = unsafe { &mut *keyed.inner.get() };
        let live: Vec<u32> = (0..inner.slots.len() as u32).filter(|&s| inner.slots[s as usize].value.is_some()).collect();
        let queued = (0..inner.slots.len()).map(|s| inner.slots[s].value.is_some()).collect();
        let state = self.keep(crate::FoldState { cell, keyed, map, pending: UnsafeCell::new(live), queued: UnsafeCell::new(queued), contributions: UnsafeCell::new(Vec::new()) });
        let touch: *const (dyn crate::Touch + 'b) = state;
        let compute: *const (dyn Recompute<'s, 'env> + 'b) = state;
        let owned: *const (dyn crate::OwnedNodes + 'b) = state;
        // SAFETY: the state lives in the scope's arena; the collection
        // forgets it and its node goes before the arena is freed.
        let (touch, compute, owned): (*const (dyn crate::Touch + 's), *const (dyn Recompute<'s, 'env> + 's), *const (dyn crate::OwnedNodes + 's)) = unsafe { (core::mem::transmute(touch), core::mem::transmute(compute), core::mem::transmute(owned)) };
        unsafe { &mut *keyed.inner.get() }.folds.push(touch);
        self.rec().collections.push(owned);
        let graph = self.cx.graph.get_mut();
        graph.set_kind(id, Kind::Derived(compute));
        graph.nodes[id as usize].mark = crate::Mark::Dirty;
        self.cx.refresh(id);
        // SAFETY: as in `input`.
        unsafe { &*cell }
    }

    pub(crate) fn best_by<K: Ord + Clone + 's, V: 's, A: Ord + Clone + 's, F: Fn(&K, &V) -> A + 'b, const MAX: bool, C: crate::Collection<'s, K, V> + ?Sized>(&mut self, collection: &'b C, map: F) -> &'b Derived<'s, Option<(K, A)>> {
        // SAFETY: as in `fold`.
        let keyed: &'s crate::Keyed<'s, K, V> = unsafe { &*(collection.keyed() as *const crate::Keyed<'s, K, V>) };
        if let Some(driver) = keyed.driver { self.cx.refresh(driver); }
        let id = self.cx.add_node(Kind::Input);
        self.rec().nodes.push(id);
        let cell = self.keep(Derived { id, value: UnsafeCell::new(None), _brand: PhantomData });
        let state = self.keep(crate::BestState::<K, V, A, F, MAX>::new(cell, keyed, map));
        let touch: *const (dyn crate::Touch + 'b) = state;
        let compute: *const (dyn Recompute<'s, 'env> + 'b) = state;
        let owned: *const (dyn crate::OwnedNodes + 'b) = state;
        // SAFETY: as in `fold`.
        let (touch, compute, owned): (*const (dyn crate::Touch + 's), *const (dyn Recompute<'s, 'env> + 's), *const (dyn crate::OwnedNodes + 's)) = unsafe { (core::mem::transmute(touch), core::mem::transmute(compute), core::mem::transmute(owned)) };
        unsafe { &mut *keyed.inner.get() }.folds.push(touch);
        self.rec().collections.push(owned);
        let graph = self.cx.graph.get_mut();
        graph.set_kind(id, Kind::Derived(compute));
        graph.nodes[id as usize].mark = crate::Mark::Dirty;
        self.cx.refresh(id);
        // SAFETY: as in `input`.
        unsafe { &*cell }
    }

    /// A projection of `source`, entry by entry ([`Iter::collect`](crate::Iter::collect)), owned
    /// by this scope: its entries, flags and output go when the scope ends.
    /// `source` lives at least as long (its handle outlives `'b`).
    pub(crate) fn filter_map_in<K: Ord + Clone + 's, V: 's, W: PartialEq + 's, C: crate::Collection<'s, K, V> + ?Sized>(&mut self, source: &'b C, map: impl Fn(&Cx<'s, 'env>, &K, &V) -> Option<W> + 'b) -> &'b crate::Projection<'s, K, W> {
        // SAFETY: the rule keeps the source's address; the source outlives
        // this scope's `'b`, and the rule goes with the scope.
        let source: &'s crate::Keyed<'s, K, V> = unsafe { &*(source.keyed() as *const crate::Keyed<'s, K, V>) };
        let driver = self.cx.add_node(Kind::Input);
        let (structure, structure_flag) = self.cx.new_flag(driver);
        let (changes, changes_flag) = self.cx.new_flag(driver);
        let mut out = crate::Keyed::<'s, K, W>::empty(structure, changes);
        out.driver = Some(driver);
        *out.flags.get_mut() = alloc::vec![structure_flag, changes_flag];
        let out = self.keep(out);
        let erased: *const (dyn crate::OwnedNodes + 's) = out;
        self.rec().collections.push(erased);
        // SAFETY: as in `input`; the rule goes with the scope.
        let out_ref: &'s crate::Keyed<'s, K, W> = unsafe { &*out };
        let owner = self.cx.map_slot(driver);
        let map = erase!(map, dyn Fn(&Cx<'s, 'env>, &K, &V) -> Option<W> + 'b => dyn Fn(&Cx<'s, 'env>, &K, &V) -> Option<W> + 's);
        let rule = self.keep(crate::MapRule { source, out: out_ref, map, owner, entries: core::cell::Cell::new(0), _env: core::marker::PhantomData, any: core::cell::Cell::new(false), structural: core::cell::Cell::new(false), holds: core::cell::Cell::new([0; 3]), group: core::cell::Cell::new(0), adopted: core::cell::RefCell::new(BTreeMap::new()) });
        let erased: *const (dyn crate::OwnedNodes + 'b) = rule;
        // SAFETY: the rule lives in this scope's arena (module docs).
        let erased: *const (dyn crate::OwnedNodes + 's) = unsafe { core::mem::transmute(erased) };
        self.rec().collections.push(erased);
        let compute: *const (dyn Recompute<'s, 'env> + 'b) = rule;
        // SAFETY: as above.
        let compute: *const (dyn Recompute<'s, 'env> + 's) = unsafe { core::mem::transmute(compute) };
        self.cx.start(driver, compute);
        // SAFETY: `Projection` is `repr(transparent)`.
        unsafe { &*(out as *const crate::Keyed<'s, K, W> as *const crate::Projection<'s, K, W>) }
    }

    /// A resource owned by this scope ([`Cx::resource`]): when the scope
    /// ends, its fetch is cancelled and its hold released.
    pub fn resource<S: PartialEq + Clone + 's, T: 's, Fut: Future<Output = T> + 's>(&mut self, source: impl Fn(&Cx<'s, 'env>) -> S + 'b, fetch: impl FnMut(S) -> Fut + 'b) -> &'b crate::Resource<'s, T> {
        self.cx.graph.get_mut().log_writes = true;
        let key = self.derive(source);
        let question = self.derive(move |cx| cx[key].clone());
        let signal = self.input(0u64);
        let reloads = self.input(0u64);
        let node = self.cx.add_node(Kind::Input);
        self.rec().nodes.push(node);
        // SAFETY: the scope's cells, given the root's lifetime for the
        // resource's own fields; the resource goes with the scope, and its
        // fetch is cancelled first (the cleanup below).
        let (key, question, signal, reloads): (&'s Derived<'s, S>, &'s Derived<'s, S>, &'s Input<'s, u64>, &'s Input<'s, u64>) = unsafe { (&*(key as *const _), &*(question as *const _), &*(signal as *const _), &*(reloads as *const _)) };
        let res = self.keep(crate::Resource {
            node, committed: UnsafeCell::new(None), staged: UnsafeCell::new(None), staged_group: core::cell::Cell::new(0), signal, reloads,
            group: core::cell::Cell::new(0), in_flight: core::cell::Cell::new(false), counted: core::cell::Cell::new(false), landings: core::cell::Cell::new(0),
        });
        let state = self.keep(crate::ResourceState { resource: res, key });
        let compute: *const (dyn Recompute<'s, 'env> + 's) = state;
        self.cx.start(node, compute);
        self.cx.resources.push((node, reloads));
        let current = self.keep(core::cell::Cell::new(None));
        // SAFETY: as above.
        let (res_s, current_s): (&'s crate::Resource<'s, T>, &'s core::cell::Cell<Option<Task<'s>>>) = unsafe { (&*res, &*current) };
        let fetch = erase!(fetch, dyn FnMut(S) -> Fut + 'b => dyn FnMut(S) -> Fut + 's);
        let effect = self.cx.wire_resource(res_s, key, question, current_s, fetch);
        self.rec().effects.push(effect);
        self.on_cleanup(move |cx| cx.end_resource(res_s, current_s));
        // SAFETY: as in `input`.
        unsafe { &*res }
    }

    /// An optimistic cell owned by this scope ([`Cx::optimistic`]).
    pub fn optimistic<T: PartialEq + Clone + 'b>(&mut self, source: impl Fn(&Cx<'s, 'env>) -> T + 'b) -> &'b crate::Optimistic<'s, T> {
        let overlay = self.input(None::<T>);
        let view = self.derive(move |cx| match &cx[overlay] { Some(value) => value.clone(), None => source(cx) });
        // SAFETY: the scope's cells, given the root's lifetime for the
        // optimistic cell's fields; it goes with the scope, which first drops
        // its pending undos (the cleanup below).
        let (overlay, view): (&'s Input<'s, Option<T>>, &'s Derived<'s, T>) = unsafe { (&*(overlay as *const _), &*(view as *const _)) };
        let node = view.id;
        self.on_cleanup(move |cx| cx.forget_optimistic(node));
        self.alloc(crate::Optimistic { overlay, view, by: core::cell::Cell::new(0) })
    }

    /// An action owned by this scope ([`Cx::action`]): `start` runs in this
    /// scope, and when the scope ends the action stops, its optimistic
    /// writes undone.
    pub fn action<T: 's, Fut: Future<Output = T> + 'b>(&mut self, start: impl FnOnce(&mut Scoped<'b, 'b, 's, 'env>) -> Fut, done: impl FnOnce(&mut Cx<'s, 'env>, T) + 'b) -> crate::Action<'s> {
        let group = self.cx.open_action();
        let outer = core::mem::replace(&mut self.cx.action, group);
        let future = self.cx.transaction(|cx| start(cx.scoped()));
        self.cx.action = outer;
        let finished = self.alloc(core::cell::Cell::new(false));
        let task = self.task(future, move |cx, output| {
            finished.set(true);
            let outer = core::mem::replace(&mut cx.action, group);
            cx.transaction(|cx| done(cx, output));
            cx.action = outer;
            cx.end_action(group);
        });
        self.on_cleanup(move |cx| if !finished.replace(true) { cx.end_action(group) });
        crate::Action { task, group }
    }

    /// A loading boundary owned by this scope ([`Cx::loading`]).
    pub fn loading<T: PartialEq + 'b>(&mut self, content: impl Fn(&Cx<'s, 'env>) -> T + 'b, fallback: impl Fn(&Cx<'s, 'env>) -> T + 'b) -> &'b Derived<'s, T> {
        let armed = core::cell::Cell::new(true);
        self.derive(move |cx: &Cx<'s, 'env>| -> T {
            let new = content(cx);
            if !armed.get() { return new; }
            let (hold, group) = cx.take_hold();
            if hold & crate::Hold::LOADING != 0 { return fallback(cx); }
            armed.set(false);
            cx.mark(hold, group);
            new
        })
    }

    /// An error boundary owned by this scope ([`Cx::catch`]).
    pub fn catch<T: PartialEq + 'b, E: 'b>(&mut self, content: impl Fn(&Cx<'s, 'env>) -> Result<T, E> + 'b, fallback: impl Fn(&Cx<'s, 'env>, &E) -> T + 'b) -> &'b Derived<'s, T> {
        self.derive(move |cx| match content(cx) {
            Ok(value) => value,
            Err(error) => fallback(cx, &error),
        })
    }

    /// Shows `value` in an optimistic cell ([`Cx::set_optimistic`]).
    pub fn set_optimistic<T: PartialEq + 's>(&mut self, cell: &crate::Optimistic<'s, T>, value: T) { self.cx.set_optimistic(cell, value) }
    /// Asks a resource's question again ([`Cx::reload`]).
    pub fn reload<T>(&mut self, res: &crate::Resource<'s, T>) { self.cx.reload(res) }
    /// Writes `value` unless it equals the current one ([`Cx::set`]).
    pub fn set<H: Write<'s, Value = T> + ?Sized, T: PartialEq>(&mut self, place: &H, value: T) { self.cx.set(place, value) }
    /// Inserts or replaces a key's value ([`Cx::insert`]).
    pub fn insert<K: Ord + Clone, V>(&mut self, keyed: &crate::Keyed<'s, K, V>, key: K, value: V) -> Option<V> { self.cx.insert(keyed, key, value) }
    /// Removes a key ([`Cx::remove`]).
    pub fn remove<K: Ord, V>(&mut self, keyed: &crate::Keyed<'s, K, V>, key: &K) -> Option<V> { self.cx.remove(keyed, key) }
    /// A key's value, to change in place ([`Cx::get_mut`]).
    pub fn get_mut<'a, K: Ord, V>(&'a mut self, keyed: &'a crate::Keyed<'s, K, V>, key: &K) -> Option<&'a mut V> { self.cx.get_mut(keyed, key) }
}

impl<'s, 'env> core::ops::Deref for Scoped<'_, '_, 's, 'env> {
    type Target = Cx<'s, 'env>;
    fn deref(&self) -> &Cx<'s, 'env> { &self.cx }
}

/// Writes and the root's operations (`insert`, `reload`, `transaction`)
/// through the scope. Every creator of the root's (`input`, `derive`,
/// `keyed`, `family`, `project`, the chains' consumers, ...) has a scope-owned one of the
/// same name here, which method calls find first, so nothing made through
/// a scope outlives it by accident.
impl<'s, 'env> core::ops::DerefMut for Scoped<'_, '_, 's, 'env> {
    fn deref_mut(&mut self) -> &mut Cx<'s, 'env> { &mut self.cx }
}

impl<'a, 's, 'env, H: crate::Place<'s> + ?Sized> Index<&'a H> for Scoped<'_, '_, 's, 'env> {
    type Output = H::Value;
    fn index(&self, handle: &'a H) -> &H::Value { &self.cx[handle] }
}

impl<'a, 's, 'env, H: crate::PlaceMut<'s> + ?Sized> IndexMut<&'a H> for Scoped<'_, '_, 's, 'env> {
    fn index_mut(&mut self, handle: &'a H) -> &mut H::Value { &mut self.cx[handle] }
}

impl<'b, 'p, 's: 'b, 'env: 's> crate::Build<'b, 's, 'env> for Scoped<'b, 'p, 's, 'env> {
    fn __filter_map<K: Ord + Clone + 's, V: 's, W: PartialEq + 's>(&mut self, source: &'b crate::Keyed<'s, K, V>, map: impl Fn(&Cx<'s, 'env>, &K, &V) -> Option<W> + 'b) -> &'b crate::Projection<'s, K, W> { self.filter_map_in(source, map) }
    fn __fold<K: 's, V: 's, A: crate::Group + 's>(&mut self, source: &'b crate::Keyed<'s, K, V>, map: impl Fn(&K, &V) -> A + 'b) -> &'b Derived<'s, A> { self.fold_in(source, map) }
    fn __best<K: Ord + Clone + 's, V: 's, A: Ord + Clone + 's, const MAX: bool>(&mut self, source: &'b crate::Keyed<'s, K, V>, map: impl Fn(&K, &V) -> A + 'b) -> &'b Derived<'s, Option<(K, A)>> { self.best_by::<K, V, A, _, MAX, _>(source, map) }
    fn __index<K: Ord + Clone + 's, S: Ord + Clone + 's, W: Clone + 's>(&mut self, source: &'b crate::Keyed<'s, K, (S, W)>) -> &'b crate::Order<'s, K, S, W> {
        // SAFETY: the source outlives this scope's `'b`; the index leaves
        // its list when the scope is freed (`OwnedNodes::detach`).
        let source: &'s crate::Keyed<'s, K, (S, W)> = unsafe { &*(source as *const crate::Keyed<'s, K, (S, W)>) };
        let index = self.keep(crate::Order::new(source));
        let touch: *const (dyn crate::Touch + 'b) = index;
        let owned: *const (dyn crate::OwnedNodes + 'b) = index;
        // SAFETY: as in `fold_in`.
        let (touch, owned): (*const (dyn crate::Touch + 's), *const (dyn crate::OwnedNodes + 's)) = unsafe { (core::mem::transmute(touch), core::mem::transmute(owned)) };
        unsafe { &mut *source.inner.get() }.folds.push(touch);
        self.rec().collections.push(owned);
        // SAFETY: as in `input`.
        unsafe { &*index }
    }
    fn __derive<T: PartialEq + 's>(&mut self, rule: impl Fn(&Cx<'s, 'env>) -> T + 'b) -> &'b Derived<'s, T> { self.derive(rule) }
    fn __project<K: Ord + Clone + 's, V: PartialEq + 's>(&mut self, rule: impl Fn(&Cx<'s, 'env>, &mut crate::Draft<'_, K, V>) + 'b) -> &'b crate::Projection<'s, K, V> { self.project(rule) }
}
