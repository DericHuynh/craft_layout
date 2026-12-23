//! Scopes: what a component makes lives as long as the component.
//!
//! [`Cx::scope`] runs a build closure; every cell, effect, watcher, family
//! and collection made while it runs belongs to the scope (and so do
//! scopes made in it, its children). [`Cx::dispose`] ends a scope: its
//! children first, then its cleanups (newest first), then its cells:
//!
//! - a cell is cut from its sources (writes to them no longer reach it), its
//!   marks cleared and marked dead; its value and rule are dropped, and its
//!   slot goes to its family's free list, to be reused by the next cell of
//!   the family (one type, one closure type: the same types);
//! - a family, a collection or a sum is emptied (its values and keys
//!   dropped), and its place too goes to a later one of the same type.
//!
//! What outlives the scope and read any of it (a cell given a handle)
//! reads it no more: it runs again if the collection it read is emptied,
//! and otherwise as its other sources change.
//!
//! Nothing is dropped while a flush runs: an effect's apply may dispose its
//! own scope and go on running; its closures go when the flush ends.
//!
//! A handle outlives what it names (handles are plain ids). With the
//! default brand it carries which of its place's owners it is of, so using
//! it once the scope's memory has gone (at once, outside a flush) panics,
//! whoever has the place since; [`Cx::is_alive`] asks. A named brand's
//! handles carry nothing: one used after its scope panics (a derived
//! cell's), reads the last value (an input's) or finds nothing (a
//! collection's) until its place goes to another of the same type, and
//! then reads that: a bug in the program, never undefined behaviour. A
//! fresh context's cannot leave their scope. Fresh scopes may own borrowed
//! data and retire their allocations only after all borrowers, including
//! callbacks, exit.

use super::*;

/// No scope: the root.
pub(crate) const ROOT: u32 = u32::MAX;

/// A cleanup ([`Cx::on_cleanup`]).
pub(crate) type Cleanup<M, B> = Box<dyn FnOnce(&mut Cx<M, B>)>;

/// What a scope does as it ends, the last first: a cleanup, or a task (or
/// action) of its to cancel, if it is still under way.
enum AtEnd<M: Mode, B: Brand> { Run(Cleanup<M, B>), Cancel { action: bool, index: u32, generation: u32 } }

// Cx::alloc at the root must survive not only the root's cleanups but
// also pending jobs and the graph's columns.
#[derive(Default)]
pub(crate) struct RootAllocations(Allocations);

/// A scope's values ([`Cx::alloc`]), each with its destructor. `first`:
/// those whose destructors may read the others (`__alloc_first`).
#[derive(Default)]
struct Allocations { first: Vec<Allocation>, rest: Vec<Allocation> }

type Allocation = (*mut (), unsafe fn(*mut ()));

fn free_allocations(values: &mut Allocations) {
    while let Some((ptr, free)) = values.first.pop().or_else(|| values.rest.pop()) {
        // SAFETY: alloc pairs each Box with its matching destructor once.
        unsafe { free(ptr) };
    }
}

impl Drop for RootAllocations {
    fn drop(&mut self) {
        free_allocations(&mut self.0);
    }
}

/// What becomes of a dead cell's slot when it is buried.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    /// Another cell's to take.
    Free,
    /// Its scope's list still names it.
    Kept,
    /// Free, the cell buried before.
    Left,
}

/// A scope's record.
struct Rec<M: Mode, B: Brand> {
    parent: u32,
    generation: u32,
    live: bool,
    /// The scope has finished cleanup and retirement. Each executing owner
    /// frame and each unreclaimed child pins this record until it exits.
    retired: bool,
    pins: usize,
    /// Released explicitly, after consumers in the graph and on the stack.
    allocations: Allocations,
    /// Its children, each with its generation; and how many of those have
    /// ended apart from it (off the list once they are half of it).
    children: Vec<(u32, u32)>,
    left: usize,
    /// Its cells (slots of shared families) and its own families; and how
    /// many of the cells were disposed before it (dead, their slots held by
    /// the list; off it, once they are half of it).
    cells: Vec<Id>,
    stopped: usize,
    fams: Vec<u32>,
    cleanups: Vec<AtEnd<M, B>>,
    /// How long `cleanups` gets before the tasks over since leave it.
    sweep: usize,
}

/// The graph's scopes.
pub(crate) struct Scopes<M: Mode, B: Brand> {
    recs: Vec<Rec<M, B>>,
    free: Vec<u32>,
    /// The scope being built (`ROOT`: none).
    pub(crate) building: u32,
    /// The root's cleanups: run when the context ends.
    root_cleanups: Vec<Cleanup<M, B>>,
    /// Flushes running: while any, nothing is dropped.
    pub(crate) flushing: u32,
    /// Scopes being ended: a cleanup of one may end another, whose places
    /// are not to be anyone's while the first still names them.
    ending: u32,
    /// Disposed cells (with whether they held a value) and families (with
    /// their present slots), dropped when no flush runs.
    graveyard: Vec<(Id, bool, Slot)>,
    graveyard_fams: Vec<Buried>,
    /// Emptied families whose last user has ended since: to look at again.
    unused: Vec<u32>,
    /// The places of families that ended, by their column's type (a
    /// projection's two by its producer's, the first of them).
    places: BTreeMap<TypeId, Vec<u32>>,
    graveyard_scopes: Vec<u32>,
    /// The families told to forget what nothing reads (`idle.rs`).
    pub(crate) idle: Vec<u32>,
    /// Handlers ([`Cx::handler`]): each its scope, generation and closure
    /// (taken out while it runs).
    handlers: Vec<HandlerRec<M, B>>,
    handlers_free: Vec<u32>,
}

/// A family that ended, to empty: its kind (a fresh context marks it
/// retired), its slots that held a value then, and those freed already.
struct Buried { f: u32, kind: Kind, present: Plane, dead: Plane }

/// A handler's closure: whether it ran, which it does given an event of its
/// type (a host's id of another window's may name it with another).
type HandlerFn<M, B> = Box<dyn Fn(&mut Cx<M, B>, &dyn core::any::Any) -> bool>;

struct HandlerRec<M: Mode, B: Brand> { scope: u32, generation: u32, f: Option<HandlerFn<M, B>> }

impl<M: Mode, B: Brand> Scopes<M, B> {
    #[inline]
    pub(crate) fn needs_burial(&self) -> bool {
        !self.graveyard.is_empty() || !self.graveyard_fams.is_empty() || !self.graveyard_scopes.is_empty() || !self.unused.is_empty() || !self.idle.is_empty()
    }

    /// Takes the ended ones off scope `i`'s children, once they are half.
    fn trim_children(&mut self, i: u32) {
        let rec = &mut self.recs[i as usize];
        if rec.left * 2 <= rec.children.len() { return; }
        let mut children = core::mem::take(&mut rec.children);
        rec.left = 0;
        children.retain(|&(c, generation)| self.recs[c as usize].generation == generation);
        self.recs[i as usize].children = children;
    }

    pub(crate) fn new() -> Self {
        Scopes { recs: Vec::new(), free: Vec::new(), building: ROOT, root_cleanups: Vec::new(), flushing: 0, ending: 0, graveyard: Vec::new(), graveyard_fams: Vec::new(), unused: Vec::new(), places: BTreeMap::new(), graveyard_scopes: Vec::new(), idle: Vec::new(), handlers: Vec::new(), handlers_free: Vec::new() }
    }
}

/// Restore the ambient owner even when a callback unwinds. Captures moved
/// into the callback are dropped before this guard releases its pin.
struct OwnerFrame<'a, M: Mode, B: Brand> {
    cx: &'a mut Cx<M, B>,
    outer: u32,
    owner: u32,
}

impl<M: Mode, B: Brand> Drop for OwnerFrame<'_, M, B> {
    fn drop(&mut self) {
        let sc = &mut self.cx.g.get_mut().sc;
        sc.building = self.outer;
        if self.owner != ROOT {
            let rec = &mut sc.recs[self.owner as usize];
            rec.pins -= 1;
            if rec.retired && rec.pins == 0 {
                sc.graveyard_scopes.push(self.owner);
                if sc.flushing == 0 { self.cx.bury(); }
            }
        }
    }
}

/// A scope: to end it ([`Cx::dispose`]), or to make scopes under it later,
/// from its effects ([`Cx::scope_in`]). A stale one (its scope ended) does
/// nothing.
pub struct Scope<B: Brand = Dynamic> { index: u32, generation: u32, stamp: B::Stamp }

impl<B: Brand> Clone for Scope<B> { fn clone(&self) -> Self { *self } }
impl<B: Brand> Copy for Scope<B> {}
impl<B: Brand> PartialEq for Scope<B> { fn eq(&self, other: &Self) -> bool { (self.index, self.generation) == (other.index, other.generation) && self.stamp == other.stamp } }
impl<B: Brand> Eq for Scope<B> {}
impl<B: Brand> Scope<B> {
    /// Its place among its context's scopes, another's once it has ended.
    #[doc(hidden)]
    pub fn __place(self) -> u32 { self.index }
}

impl<M: Mode, B: Persistent> Cx<M, B> {
    /// Runs `build` in a new scope (under the scope being built, if any),
    /// which lives until [`dispose`](Cx::dispose). (A fresh context's
    /// scopes have brands of their own: [`Fresh`].)
    pub fn scope<R>(&mut self, build: impl FnOnce(&mut Self) -> R) -> (Scope<B>, R) {
        let parent = self.g.get_mut().sc.building;
        self.open(parent, build)
    }

    /// Runs `build` in a new scope under `parent`, ending with it: a scope
    /// makes its children here from its effects (a branch shown, a row
    /// added). Under a parent that has ended, the new scope is ended at once.
    pub fn scope_in<R>(&mut self, parent: Scope<B>, build: impl FnOnce(&mut Self) -> R) -> (Scope<B>, R) {
        let (live, p) = self.parent_of(parent);
        let (child, out) = self.open(p, build);
        if !live { self.dispose(child); }
        (child, out)
    }

    /// Runs `f` at the context's root, whatever scope is being built: what
    /// it makes lives as long as the context (a store made by the first row
    /// that needs it, and kept for the others).
    ///
    /// ```
    /// craft_planes::root(|cx| {
    ///     let (scope, kept) = cx.scope(|cx| cx.at_root(|cx| cx.input(1)));
    ///     cx.dispose(scope);
    ///     assert_eq!(cx[kept], 1);
    /// });
    /// ```
    pub fn at_root<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R { self.in_owner(ROOT, f) }

    /// The scope being built (in a build closure), to make children under
    /// it later; `None` at the root.
    pub fn this(&self) -> Option<Scope<B>> { self.this_scope() }
}

// For every brand: a scope's id is of its scope's brand (never widened), so
// what `f` makes inside it is typed by that scope's lifetime.
impl<M: Mode, B: Brand> Cx<M, B> {
    /// Runs `f` inside `scope` again (from one of its handlers or effects),
    /// so that what `f` makes is the scope's: a fetch a refresh button
    /// starts goes when its screen closes. `None`, without running `f`, if
    /// the scope has ended.
    pub fn enter<R>(&mut self, scope: Scope<B>, f: impl FnOnce(&mut Self) -> R) -> Option<R> {
        if !self.live(scope) { return None; }
        Some(self.in_owner(scope.index, f))
    }

    #[inline]
    pub(crate) fn owner_live(&self, owner: (u32, u32)) -> bool {
        owner == (ROOT, 0) || self.gr().sc.recs.get(owner.0 as usize)
            .is_some_and(|r| r.live && r.generation == owner.1)
    }

    /// Run a saved callback in the scope whose lifetime its captures use.
    /// Move any removed callback into `f` so it drops within the owner pin.
    #[inline]
    pub(crate) fn with_owner<R>(&mut self, owner: (u32, u32), f: impl FnOnce(&mut Self) -> R) -> R {
        assert!(self.owner_live(owner), "callback owner has ended");
        self.in_owner(owner.0, f)
    }

    #[inline]
    fn in_owner<R>(&mut self, owner: u32, f: impl FnOnce(&mut Self) -> R) -> R {
        let sc = &mut self.g.get_mut().sc;
        if owner != ROOT { sc.recs[owner as usize].pins += 1; }
        let outer = core::mem::replace(&mut sc.building, owner);
        let frame = OwnerFrame { cx: self, outer, owner };
        f(frame.cx)
    }

    #[inline]
    pub(crate) fn assert_building_live(&self) {
        let sc = &self.gr().sc;
        assert!(sc.building == ROOT || sc.recs[sc.building as usize].live, "scope has ended");
    }

    /// A handler the scope being built owns: `f` runs, inside that scope
    /// and a transaction, each time the host calls the returned id
    /// ([`Cx::call`]) with an event. The id goes stale when the scope ends.
    pub fn handler<E: 'static>(&mut self, f: impl Fn(&mut Self, &E) + Holds<M> + Outlives<B>) -> Handler<E, B> {
        let around = B::Around::here();
        let f: Box<dyn Fn(&mut Self, &dyn core::any::Any) -> bool + '_> = Box::new(move |cx, e| e.downcast_ref::<E>().map(|e| around.run(|| hot::call(|| f(cx, e)))).is_some());
        // SAFETY: it outlives the brand (`Outlives<B>`); only the bound
        // changes.
        let f: HandlerFn<M, B> = unsafe { core::mem::transmute::<Box<dyn Fn(&mut Self, &dyn core::any::Any) -> bool + '_>, HandlerFn<M, B>>(f) };
        let (index, generation, stamp) = self.add_handler(f);
        Handler { index, generation, stamp, _e: PhantomData }
    }

    /// `handler`'s record of `f` in the scope being built, shared by every
    /// handler type: its index, generation and stamp.
    fn add_handler(&mut self, f: HandlerFn<M, B>) -> (u32, u32, B::Stamp) {
        self.assert_building_live();
        let stamp = B::stamp(self.root_id(), 0);
        let sc = &mut self.g.get_mut().sc;
        let scope = sc.building;
        let index = match sc.handlers_free.pop() {
            Some(i) => { let h = &mut sc.handlers[i as usize]; h.scope = scope; h.f = Some(f); i }
            None => { sc.handlers.push(HandlerRec { scope, generation: 0, f: Some(f) }); sc.handlers.len() as u32 - 1 }
        };
        let generation = sc.handlers[index as usize].generation;
        // Freed with its scope.
        if scope != ROOT {
            let free: Cleanup<M, B> = Box::new(move |cx: &mut Self| cx.free_handler(index));
            sc.recs[scope as usize].cleanups.push(AtEnd::Run(free));
        }
        (index, generation, stamp)
    }

    /// Runs handler `h` with `event`, inside its scope and a transaction:
    /// whether it ran. A stale id (its scope ended) does nothing, and so
    /// does a handler already running further up the stack. Its scope may
    /// end while it runs: the closure goes after.
    pub fn call<E: 'static>(&mut self, h: Handler<E, B>, event: &E) -> bool {
        B::check(h.stamp, self.root_id());
        let sc = &mut self.g.get_mut().sc;
        let Some(rec) = sc.handlers.get_mut(h.index as usize) else { return false };
        if rec.generation != h.generation { return false; }
        let scope = rec.scope;
        if scope != ROOT && !sc.recs[scope as usize].live { return false; }
        let Some(f) = rec.f.take() else { return false };
        self.in_owner(scope, move |cx| {
            // Back unless freed meanwhile, one that panics too. (Freed, the
            // callback drops while its owner is still pinned.)
            struct Running<'a, M: Mode, B: Brand> { cx: &'a mut Cx<M, B>, f: Option<HandlerFn<M, B>>, index: u32, generation: u32 }
            impl<M: Mode, B: Brand> Drop for Running<'_, M, B> {
                fn drop(&mut self) {
                    let rec = &mut self.cx.g.get_mut().sc.handlers[self.index as usize];
                    if rec.generation == self.generation { rec.f = self.f.take(); }
                }
            }
            let mut run = Running { cx, f: Some(f), index: h.index, generation: h.generation };
            let Running { cx, f, .. } = &mut run;
            let f = f.as_ref().expect("taken as it ends");
            cx.transaction(|cx| f(cx, event))
        })
    }

    /// Whether handler `h` can still be called (its scope has not ended).
    pub fn has_handler<E: 'static>(&self, h: Handler<E, B>) -> bool {
        B::check(h.stamp, self.root_id());
        let sc = &self.gr().sc;
        sc.handlers.get(h.index as usize).is_some_and(|r| {
            r.generation == h.generation && (r.scope == ROOT || sc.recs[r.scope as usize].live)
        })
    }

    fn free_handler(&mut self, i: u32) {
        let sc = &mut self.g.get_mut().sc;
        let rec = &mut sc.handlers[i as usize];
        rec.generation = rec.generation.wrapping_add(1);
        rec.f = None;
        sc.handlers_free.push(i);
    }
}

/// A handler's id ([`Cx::handler`]): `Copy`, stale once its scope ends.
pub struct Handler<E, B: Brand = Dynamic> { index: u32, generation: u32, stamp: B::Stamp, _e: PhantomData<fn(&E)> }
impl<E, B: Brand> PartialEq for Handler<E, B> { fn eq(&self, other: &Self) -> bool { (self.index, self.generation) == (other.index, other.generation) && self.stamp == other.stamp } }
impl<E, B: Brand> Eq for Handler<E, B> {}
impl<'r, 's, 'p, E, A: crate::Around> Handler<E, Fresh<'r, 's, 'p, A>> {
    /// This handler's id in a scope within its own (as [`Input::within`]).
    pub fn within<'t, 'q>(self) -> Handler<E, Fresh<'r, 't, 'q, A>> where 's: 't { self.unscoped() }
    /// This handler's id, typed for any scope of the same context: an id
    /// is checked when called (a stale one does nothing, its closure gone
    /// with its scope), so it may be kept beyond its scope's lifetime (a
    /// UI's element graph keeps every element's, called from the root).
    #[inline(always)]
    pub fn unscoped<'t, 'q>(self) -> Handler<E, Fresh<'r, 't, 'q, A>> { Handler { index: self.index, generation: self.generation, stamp: (), _e: PhantomData } }
}
impl<E, B: Brand> Clone for Handler<E, B> { fn clone(&self) -> Self { *self } }
impl<E, B: Brand> Copy for Handler<E, B> {}

impl<'r, 's, 'p, M: Mode, A: crate::Around> Cx<M, Fresh<'r, 's, 'p, A>> {
    /// Runs `build` in a new scope (under the scope being built, if any),
    /// which lives until [`dispose`](Cx::dispose). `build` sees the scope's
    /// own brand, `Fresh<'r, 'c, 's>`: its handles cannot leave it (nor be
    /// kept by its parent's cells), so none is used after the scope ends;
    /// its parents' handles work in it ([`Under`]).
    pub fn scope<R>(&mut self, build: impl for<'c> FnOnce(&mut Cx<M, Fresh<'r, 'c, 's, A>>) -> R) -> (Child<Fresh<'r, 's, 'p, A>>, R) {
        let parent = self.g.get_mut().sc.building;
        let (child, out) = self.open(parent, |cx| build(cx.child()));
        (Child(child), out)
    }

    /// [`scope`](Self::scope) under `parent`, ending with it (from an
    /// effect: a branch shown, a row added). Under a parent that has ended,
    /// the new scope is ended at once.
    pub fn scope_in<R>(&mut self, parent: impl Parent<Fresh<'r, 's, 'p, A>>, build: impl for<'c> FnOnce(&mut Cx<M, Fresh<'r, 'c, 's, A>>) -> R) -> (Child<Fresh<'r, 's, 'p, A>>, R) {
        let (live, p) = self.parent_of(parent.parent_id().0);
        let (child, out) = self.open(p, |cx| build(cx.child()));
        if !live { self.dispose(child); }
        (Child(child), out)
    }

    /// The scope being built (in a build closure), to make children under
    /// it later; `None` at the root. By `&mut`, which only the scope's own
    /// code has: a rule is run from the scopes inside its own too, with one
    /// of them being built, whose name is not to be had as its own's.
    ///
    /// ```compile_fail
    /// craft_planes::fresh(|cx| {
    ///     cx.derive(|cx| cx.this().is_some());
    /// });
    /// ```
    pub fn this(&mut self) -> Option<Scope<Fresh<'r, 's, 'p, A>>> { self.this_scope() }

    /// A value owned by the scope being built (at the root: by the
    /// context), handed out for the scope's lifetime: a closure or object
    /// its closures share. It goes when the scope ends (after its
    /// cleanups; its cells, which may hold the reference, run no more).
    ///
    /// It has no destructor: one would run among the scope's other values,
    /// some of them gone, and could read those through a cell. A value with
    /// one goes by [`alloc_owned`](Self::alloc_owned) if it borrows nothing
    /// of the scope (a `String`, a `RefCell<Vec<u32>>`), a list of handles by
    /// [`alloc_slice`](Self::alloc_slice), another in a cell
    /// ([`input`](Self::input)), dropped before any of these.
    ///
    /// ```compile_fail
    /// use core::cell::Cell;
    /// struct Reader<'s>(Cell<Option<&'s String>>);
    /// impl Drop for Reader<'_> { fn drop(&mut self) { println!("{:?}", self.0.get()); } }
    /// craft_planes::fresh(|cx| {
    ///     let reader = cx.alloc(Reader(Cell::new(None)));
    ///     reader.0.set(Some(cx.alloc_owned(String::from("freed before it"))));
    /// });
    /// ```
    pub fn alloc<X: Holds<M> + 's>(&mut self, value: X) -> &'s X {
        const { assert!(!core::mem::needs_drop::<X>(), "a value with a destructor: `alloc_owned` takes one that borrows nothing of the scope, `alloc_slice` a list, `input` any other") };
        // SAFETY: no destructor.
        unsafe { self.allocate(value, false) }
    }

    /// [`alloc`](Self::alloc) for a value with a destructor, which borrows
    /// nothing of the scope: so nothing its destructor could read of it.
    ///
    /// ```
    /// craft_planes::fresh(|cx| {
    ///     let log = cx.alloc_owned(core::cell::RefCell::new(Vec::new()));
    ///     cx.on_cleanup(move |_| log.borrow_mut().push("ended"));
    /// });
    /// ```
    pub fn alloc_owned<X: Holds<M> + 'static>(&mut self, value: X) -> &'s X {
        // SAFETY: `'static`: its destructor holds no reference of the scope.
        unsafe { self.allocate(value, false) }
    }

    /// [`alloc`](Self::alloc) for a list, freed with the scope: of handles
    /// the scope made, say.
    ///
    /// ```
    /// craft_planes::fresh(|cx| {
    ///     let made = (0..3).map(|n| cx.input(n)).collect();
    ///     let cells = cx.alloc_slice(made);
    ///     let sum = cx.derive(move |cx| cells.iter().map(|&c| cx[c]).sum::<i32>());
    ///     assert_eq!(cx[sum], 3);
    /// });
    /// ```
    pub fn alloc_slice<X: 's>(&mut self, values: Vec<X>) -> &'s [X] where Vec<X>: Holds<M> {
        const { assert!(!core::mem::needs_drop::<X>(), "items with a destructor: `alloc_owned` takes a `Vec` that borrows nothing of the scope, `input` any other") };
        // SAFETY: its destructor frees the list, and reads no item.
        unsafe { self.allocate(values, false) }
    }

    /// [`alloc`](Self::alloc) for a host's own value with a destructor that
    /// may borrow of the scope (a user's closure kept). Dropped before the
    /// scope's others, the last made first.
    ///
    /// # Safety
    ///
    /// Its destructor reads none of these made after it, and no other's
    /// made before it can come to read this one.
    #[doc(hidden)]
    pub unsafe fn __alloc_first<X: Holds<M> + 's>(&mut self, value: X) -> &'s X {
        // SAFETY: the caller's.
        unsafe { self.allocate(value, core::mem::needs_drop::<X>()) }
    }

    /// [`alloc_owned`](Self::alloc_owned) for a host's own value that
    /// borrows of the scope (its state, with handles in it).
    ///
    /// # Safety
    ///
    /// Its destructor reads nothing it borrows.
    #[doc(hidden)]
    pub unsafe fn __alloc_state<X: Holds<M> + 's>(&mut self, value: X) -> &'s X {
        // SAFETY: the caller's.
        unsafe { self.allocate(value, false) }
    }

    /// # Safety
    /// `value`'s destructor reads nothing of the scope gone before it:
    /// nothing of it at all, or, for a `first`, no `first` made after it.
    unsafe fn allocate<X: 's>(&mut self, value: X, first: bool) -> &'s X {
        self.assert_building_live();
        let p = Box::into_raw(Box::new(value));
        let g = self.g.get_mut();
        let values = if g.sc.building == ROOT {
            &mut g.root_allocations.0
        } else {
            &mut g.sc.recs[g.sc.building as usize].allocations
        };
        // SAFETY: each erasure retains its matching destructor. The root
        // outlives the graph; a child outlives its cells and owner frames.
        let value: Allocation = (p.cast(), |ptr| drop(unsafe { Box::from_raw(ptr.cast::<X>()) }));
        if first { values.first.push(value) } else { values.rest.push(value) }
        // SAFETY: the brand keeps references inside that owner.
        unsafe { &*p }
    }

    /// This context with its parent's lifetime taken as its own scope's
    /// (`Fresh<'r, 's, 's>`): one lifetime to name a scope's context by (a
    /// UI's `Ui<'b>`). What it makes and allows is the same: the parent's
    /// lifetime only bounds the scope's (`'p: 's`), and nothing it makes
    /// names it.
    #[inline(always)]
    #[doc(hidden)]
    pub fn flat(&mut self) -> &mut Cx<M, Fresh<'r, 's, 's, A>> { self.child() }

    /// [`flat`](Self::flat), shared.
    #[inline(always)]
    #[doc(hidden)]
    pub fn flat_ref(&self) -> &Cx<M, Fresh<'r, 's, 's, A>> {
        // SAFETY: as `child`: the same type up to lifetimes.
        unsafe { &*(self as *const Self as *const Cx<M, Fresh<'r, 's, 's, A>>) }
    }

    /// Runs `f` inside `scope`, one of the scopes this context's scope is
    /// within (`'t: 's`), typed by its brand ([`enter`](Self::enter) from
    /// a handler of an inner scope): what `f` makes is that scope's and
    /// holds only what outlives it. `None` if the scope has ended.
    #[doc(hidden)]
    pub fn enter_outer<'t, 'q, R>(&mut self, scope: Scope<Fresh<'r, 't, 'q, A>>, f: impl FnOnce(&mut Cx<M, Fresh<'r, 't, 'q, A>>) -> R) -> Option<R> where 't: 's {
        // SAFETY: the same type up to lifetimes; the outer brand only lets
        // `f` keep what outlives the outer scope, whose handles hold here.
        let outer = unsafe { &mut *(self as *mut Self as *mut Cx<M, Fresh<'r, 't, 'q, A>>) };
        A::outside(|| outer.enter(scope, f))
    }

    /// [`at_root`](Self::at_root), for the host that made the context
    /// (`__fresh_root`).
    ///
    /// # Safety
    ///
    /// What `f` makes is typed by the root's lifetime, which every root of
    /// `__fresh_root`'s shares: no handle of it reaches another root.
    #[doc(hidden)]
    pub unsafe fn __at_root<R>(&mut self, f: impl FnOnce(&mut Cx<M, Fresh<'r, 'r, 'r, A>>) -> R) -> R {
        self.in_owner(ROOT, |cx| {
            // SAFETY: the same layout, with the context's own lifetime.
            f(unsafe { &mut *(cx as *mut Self as *mut Cx<M, Fresh<'r, 'r, 'r, A>>) })
        })
    }

    /// This context seen by a child scope's build.
    fn child(&mut self) -> &mut Cx<M, Fresh<'r, 's, 's, A>> {
        // SAFETY: the same type up to lifetimes (the child's scope lifetime
        // taken as this one's): the same layout. What the build makes is
        // the graph's, its lifetimes erased as any column's: the scope's
        // cells are its own, freed when it ends, and no handle outside the
        // scope names them (its brand).
        unsafe { &mut *(self as *mut Self as *mut Cx<M, Fresh<'r, 's, 's, A>>) }
    }
}

// Not for a host's roots (`__fresh_root`), whose `'r` is `'static` for all.
impl<'r, 's, 'p, M: Mode> Cx<M, Fresh<'r, 's, 'p>> {
    /// Runs `f` at the context's root, whatever scope is being built: what
    /// it makes lives as long as the context (a window's view of a store
    /// shared across windows), typed by the root's brand, so it may be kept
    /// anywhere in the context and holds only what outlives it (`'r`).
    pub fn at_root<R>(&mut self, f: impl FnOnce(&mut Cx<M, Fresh<'r, 'r, 'r>>) -> R) -> R {
        // SAFETY: `'r` is this context's alone (`fresh` gives each its own).
        unsafe { self.__at_root(f) }
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// Cell `x`, just made, belongs to the scope being built.
    #[inline(always)]
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub(crate) fn own(&mut self, x: Id) {
        #[cfg(feature = "diagnostics")]
        self.g.get_mut().diagnostics.created(x, None);
        let sc = &mut self.g.get_mut().sc;
        if sc.building != ROOT {
            let rec = &mut sc.recs[sc.building as usize];
            if !rec.live {
                // Constructors have already installed this slot. Never leave
                // a borrowed value in the graph on a rejected registration.
                self.retire(x);
                panic!("scope has ended");
            }
            rec.cells.push(x);
        }
    }

    /// Family `f`, just made, belongs to the scope being built.
    pub(crate) fn own_fam(&mut self, f: u32) {
        let sc = &mut self.g.get_mut().sc;
        if sc.building != ROOT { sc.recs[sc.building as usize].fams.push(f); }
    }

    /// The scope being built, typed by this context's brand; `None` at the
    /// root.
    fn this_scope(&self) -> Option<Scope<B>> {
        let sc = &self.gr().sc;
        (sc.building != ROOT).then(|| Scope { index: sc.building, generation: sc.recs[sc.building as usize].generation, stamp: B::stamp(self.root_id(), 0) })
    }

    /// Whether `scope` has not ended.
    pub fn is_live(&self, scope: Scope<B>) -> bool { self.live(scope) }

    fn live(&self, s: Scope<B>) -> bool {
        B::check(s.stamp, self.root_id());
        self.gr().sc.recs.get(s.index as usize).is_some_and(|r| r.live && r.generation == s.generation)
    }

    /// The scope being built for a new scope's `build` (whose own view of
    /// the context, a child brand's, `build` makes).
    fn open<R>(&mut self, parent: u32, build: impl FnOnce(&mut Self) -> R) -> (Scope<B>, R) {
        let sc = &mut self.g.get_mut().sc;
        if parent != ROOT {
            let rec = &mut sc.recs[parent as usize];
            assert!(rec.live, "scope has ended");
            rec.pins += 1;
        }
        let index = match sc.free.pop() {
            Some(i) => {
                let r = &mut sc.recs[i as usize];
                r.parent = parent;
                r.live = true;
                r.retired = false;
                i
            }
            None => {
                sc.recs.push(Rec { parent, generation: 0, live: true, retired: false, pins: 0, allocations: Allocations::default(), children: Vec::new(), left: 0, cells: Vec::new(), stopped: 0, fams: Vec::new(), cleanups: Vec::new(), sweep: 0 });
                sc.recs.len() as u32 - 1
            }
        };
        let generation = sc.recs[index as usize].generation;
        if parent != ROOT { sc.recs[parent as usize].children.push((index, generation)); }
        let scope = Scope { index, generation, stamp: B::stamp(self.root_id(), 0) };
        // A build that panics leaves no one the scope to end: it ends now.
        match crate::tasks::catch(|| self.in_owner(index, build)) {
            Ok(out) => (scope, out),
            Err(p) => {
                // (The first panic goes on, whatever its cleanups do.)
                let _ = crate::tasks::catch(|| self.dispose_scope_in(scope));
                crate::tasks::rethrow(p)
            }
        }
    }

    /// Runs `cleanup` when the scope being built ends (at the root: when
    /// the context ends): what the scope started, a task to cancel, a
    /// listener to remove.
    pub fn on_cleanup<'a>(&mut self, cleanup: impl FnOnce(&mut Self) + Holds<M> + Outlives<B> + 'a) {
        self.assert_building_live();
        let sc = &mut self.g.get_mut().sc;
        let around = B::Around::here();
        let cleanup: Box<dyn FnOnce(&mut Self) + 'a> = Box::new(move |cx| around.run(|| cleanup(cx)));
        // SAFETY: it outlives the brand (`Outlives<B>`), so the graph that
        // keeps it; only the bound changes.
        let cleanup: Cleanup<M, B> = unsafe { core::mem::transmute::<Box<dyn FnOnce(&mut Self) + 'a>, Cleanup<M, B>>(cleanup) };
        if sc.building == ROOT { sc.root_cleanups.push(cleanup) } else { sc.recs[sc.building as usize].cleanups.push(AtEnd::Run(cleanup)) }
    }

    /// Ends a scope: its children first, then its cleanups (newest first),
    /// then its cells, families and collections (module docs). A stale
    /// scope does nothing.
    pub fn dispose<D: Dispose<B>>(&mut self, d: D) { d.dispose_in(self) }


    fn dispose_scope_in(&mut self, scope: Scope<B>) {
        if !self.live(scope) { return; }
        let sc = &mut self.g.get_mut().sc;
        let parent = sc.recs[scope.index as usize].parent;
        if parent != ROOT { sc.recs[parent as usize].left += 1; }
        self.end_scope(scope.index);
        if parent != ROOT { self.g.get_mut().sc.trim_children(parent); }
        if self.g.get_mut().sc.flushing == 0 { self.bury(); }
    }

    /// Stops effect `e`: it never runs again, and what it alone read may
    /// go. A stale handle (the effect gone, its slot reused) does nothing.
    fn dispose_effect(&mut self, e: Effect<B>) {
        B::check(e.stamp, self.root_id());
        let (f, s) = (fam_of(e.id), slot_of(e.id));
        let g = self.g.get_mut();
        let fam = &g.fams[f as usize];
        if fam.made.0.get(s as usize) != Some(&e.made) || fam.marks.get(DEAD, s) { return; }
        // Off its scope's list (a scope that ended has retired it already).
        let sc = &mut g.sc;
        if e.scope != ROOT && let Some(rec) = sc.recs.get_mut(e.scope as usize) && rec.live && rec.generation == e.generation {
            // (Those before it are buried once nothing waits to be.)
            if rec.stopped * 2 > rec.cells.len() && sc.graveyard.is_empty() {
                rec.stopped = 0;
                rec.cells.retain(|&x| {
                    let fam = &mut g.fams[fam_of(x) as usize];
                    let dead = fam.ended == Ended::No && fam.marks.get(DEAD, slot_of(x));
                    if dead { fam.vacate_slot(slot_of(x)); }
                    !dead
                });
                g.first = u64::MAX;
            }
            rec.stopped += 1;
            let mut left = Vec::new();
            self.retire_slot(e.id, Slot::Kept, &mut left);
            self.drop_dead(&mut left);
        } else { self.retire(e.id); }
        if self.g.get_mut().sc.flushing == 0 { self.bury(); }
    }

    /// Whether effect `e` is a watcher (`on_change`) still on cell `x`.
    #[cfg(feature = "dioxus")]
    pub(crate) fn watches(&self, e: Effect<B>, x: Id) -> bool {
        let fam = &self.gr().fams[fam_of(e.id) as usize];
        let s = slot_of(e.id);
        // SAFETY: the column lives with the graph.
        fam.made.0.get(s as usize) == Some(&e.made) && !fam.marks.get(DEAD, s) && unsafe { (*fam.ops).watched(s) } == x
    }

    /// Runs `f` when the scope being built ends (at the root: never, the
    /// context's end drops it).
    pub(crate) fn cleanup_in_scope(&mut self, f: Cleanup<M, B>) {
        let sc = &mut self.g.get_mut().sc;
        if sc.building != ROOT {
            let rec = &mut sc.recs[sc.building as usize];
            if rec.live { rec.cleanups.push(AtEnd::Run(f)); } else { f(self); }
        }
    }

    /// Task (`action`: action) `index` ends with the scope being built, if
    /// it is still under way.
    pub(crate) fn cancel_with_scope(&mut self, action: bool, index: u32, generation: u32) {
        let Graph { sc, acts, .. } = self.g.get_mut();
        if sc.building == ROOT { return; }
        let rec = &mut sc.recs[sc.building as usize];
        if !rec.live { return self.cancel_at_end(action, index, generation); }
        // A scope may outlive any number of tasks.
        if rec.cleanups.len() >= rec.sweep {
            rec.cleanups.retain(|c| match c { AtEnd::Run(_) => true, &AtEnd::Cancel { action, index, generation } => acts.under_way(action, index, generation) });
            rec.sweep = 2 * rec.cleanups.len() + 8;
        }
        rec.cleanups.push(AtEnd::Cancel { action, index, generation });
    }

    fn cancel_at_end(&mut self, action: bool, index: u32, generation: u32) {
        if action { self.cancel_action_at(index, generation) } else { self.drop_job(index, generation); }
    }

    /// The scope being built, for a handle made now: its index and
    /// generation.
    pub(crate) fn building(&self) -> (u32, u32) {
        let sc = &self.gr().sc;
        if sc.building == ROOT { (ROOT, 0) } else { (sc.building, sc.recs[sc.building as usize].generation) }
    }

    /// Ends scope `i` and its children (not taken off its parent's list).
    fn end_scope(&mut self, i: u32) {
        // A child's cleanup can write an input of the closing parent.
        // Retire the whole subtree before delivering to surviving readers.
        let mut thrown = None;
        self.g.get_mut().sc.ending += 1;
        let ran = self.end_subtree(i, &mut thrown);
        self.g.get_mut().sc.ending -= 1;
        // Every cleanup has run and the scope is gone: the first panic of
        // one goes on.
        if let Some(p) = thrown {
            if self.g.get_mut().sc.flushing == 0 { self.bury(); }
            crate::tasks::rethrow(p);
        }
        if ran && self.g.get_mut().depth == 0 && self.g.get_mut().sc.flushing == 0 { self.flush(); }
    }

    /// Whether a cleanup ran. One that panics is caught, to end the rest
    /// (`thrown`: the first such panic).
    fn end_subtree(&mut self, i: u32, thrown: &mut Option<crate::tasks::Caught>) -> bool {
        let rec = &mut self.g.get_mut().sc.recs[i as usize];
        if !rec.live { return false; }
        // Invalidate first: a nested cleanup may dispose an ancestor.
        rec.live = false;
        rec.generation = rec.generation.wrapping_add(1);
        // A cleanup can dispose a sibling and reuse its index. Pop the
        // live list so a detached sibling is never visited a second time.
        let mut ran = false;
        while let Some((c, generation)) = self.g.get_mut().sc.recs[i as usize].children.pop() {
            if self.g.get_mut().sc.recs[c as usize].generation == generation { ran |= self.end_subtree(c, thrown); }
        }
        self.g.get_mut().sc.recs[i as usize].left = 0;
        let rec = &mut self.g.get_mut().sc.recs[i as usize];
        rec.sweep = 0;
        let cleanups = core::mem::take(&mut rec.cleanups);
        // Cleanups run under their own closing owner. They can still use
        // its values but cannot transfer borrowed captures into the caller.
        if !cleanups.is_empty() {
            ran = true;
            self.in_owner(i, |cx| cx.without_delivery(|cx| {
                for c in cleanups.into_iter().rev() {
                    let end = || match c { AtEnd::Run(f) => f(cx), AtEnd::Cancel { action, index, generation } => cx.cancel_at_end(action, index, generation) };
                    if let Err(p) = crate::tasks::catch(end) { thrown.get_or_insert(p); }
                }
            }));
        }
        let sc = &mut self.g.get_mut().sc;
        let rec = &mut sc.recs[i as usize];
        let (mut cells, mut fams) = (core::mem::take(&mut rec.cells), core::mem::take(&mut rec.fams));
        let stopped = core::mem::take(&mut rec.stopped) != 0;
        // A self-disposing callback can still have its own handles on
        // the stack, even after a nested transaction has flushed. Keep
        // these ids off the free lists until the last such frame exits.
        let pinned = B::SCOPED && rec.pins != 0;
        // Off their sources first, all of them: none is then left among
        // the readers of another that ends with it.
        let g = self.g.get_mut();
        // One of a family that ended meanwhile (a binding, its family's
        // scope ended by a cleanup above) went with it.
        cells.retain(|&x| g.fams[fam_of(x) as usize].ended == Ended::No);
        // Those disposed before it: their slots alone are left (with the
        // list, while it is pinned).
        let dead = |g: &Graph<M, B>, x: Id| stopped && g.fams[fam_of(x) as usize].marks.get(DEAD, slot_of(x));
        if stopped && !pinned {
            cells.retain(|&x| { let dead = dead(g, x); if dead { g.sc.graveyard.push((x, false, Slot::Left)); } !dead });
        }
        for &x in &cells { if (slot_of(x) as usize) < g.fams[fam_of(x) as usize].sources.len() { Self::cut(&mut g.fams, x); } }
        for &f in &fams { Self::cut_family(g, f); }
        let mut left = Vec::new();
        for &x in &cells { if !dead(self.gr(), x) { self.retire_slot(x, if pinned { Slot::Kept } else { Slot::Free }, &mut left); } }
        self.drop_dead(&mut left);
        // The latest first: a sum before the collection it is over. (A
        // collection's log and hook, made by its use, end with it and
        // join the list.)
        for i in (0..fams.len()).rev() { self.retire_family(fams[i], &mut fams); }
        // The lists' memory stays with the record, for its next scope.
        if !pinned { cells.clear(); }
        if !B::SCOPED { fams.clear(); }
        let sc = &mut self.g.get_mut().sc;
        let rec = &mut sc.recs[i as usize];
        (rec.cells, rec.fams) = (cells, fams);
        rec.retired = true;
        if rec.pins == 0 { sc.graveyard_scopes.push(i); }
        ran
    }

    /// `retire`, for a cell disposed by other means (a model's slots).
    pub(crate) fn retire_cell(&mut self, x: Id) { self.retire(x) }

    /// Cuts cell `x` from the graph and marks it dead; its value and rule
    /// go at the next `bury`.
    fn retire(&mut self, x: Id) {
        let mut left = Vec::new();
        self.retire_slot(x, Slot::Free, &mut left);
        self.drop_dead(&mut left);
    }

    /// `readers` read cells retired just now.
    fn drop_dead(&self, readers: &mut Vec<Id>) {
        self.drop_sources(readers, |g, x| {
            let fam = &g.fams[fam_of(x) as usize];
            (slot_of(x) as usize) < fam.readers.len() && fam.marks.get(DEAD, slot_of(x))
        });
    }

    /// `retire`, but for the source lists of `x`'s readers, which join
    /// `left` (`drop_dead`).
    fn retire_slot(&mut self, x: Id, slot: Slot, left: &mut Vec<Id>) {
        let g = self.g.get_mut();
        #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
        g.code_sites.remove(x);
        #[cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]
        g.automatic.remove(x);
        #[cfg(feature = "diagnostics")]
        g.diagnostics.forget(x);
        let (f, s) = (fam_of(x), slot_of(x));
        // An async cell: off the async lists (a held answer of its never
        // commits into the slot's next cell).
        let loading = g.fams[f as usize].kind == Kind::Async && g.fams[f as usize].marks.get(crate::tasks::LOADING, s);
        g.tasks.forget(x, loading);
        // A resource's: its counter is no more to be reloaded, and an
        // action does not wait for its answer.
        g.acts.forget(x);
        if g.fams[f as usize].kind == Kind::Async && g.acts.waits_on_answers() { g.acts.gone(x); g.tasks.released = true; }
        // Its sources no longer reach it (inputs and state have none).
        if (s as usize) < g.fams[f as usize].sources.len() { Self::cut(&mut g.fams, x); }
        // Its readers drop it: the slot's next cell has the same id, and
        // one that still listed it would not subscribe to that.
        self.leave_readers(x, left);
        let fam = &mut self.g.get_mut().fams[f as usize];
        let (b, bit) = fam.marks.block(s);
        let present = b[PRESENT] & bit != 0;
        let pending = b[PENDING] & bit;
        for p in b.iter_mut() { *p &= !bit; }
        // Leave the word queued until it drains, even if its last effect was disposed.
        b[PENDING] |= pending;
        b[DEAD] |= bit;
        // Read through a handle, a dead cell is dirty and check at once. An
        // effect or watcher (never read) looks fresh, with nothing to
        // deliver: a flush round that listed it passes over it.
        if fam.kind != Kind::Effect {
            b[DIRTY] |= bit;
            b[CHECK] |= bit;
        }
        self.g.get_mut().sc.graveyard.push((x, present, slot));
    }

    /// Nothing reads slot `x` any more. Its readers join `left`, to take it
    /// off their source lists (`drop_sources`): once for all that ended
    /// together, as one reader may have read them all.
    fn leave_readers(&self, x: Id, left: &mut Vec<Id>) {
        let fam = &mut self.g().fams[fam_of(x) as usize];
        let w = core::mem::replace(&mut fam.readers[slot_of(x) as usize], NONE);
        if w == NONE { return; }
        if w & OVER == 0 { return left.push(w); }
        let i = (w & !OVER) as usize;
        fam.readers_over[i].for_each(|r| left.push(r));
        fam.readers_over[i].clear();
        fam.readers_free.push(i as u32);
    }

    /// The cells `gone` tells of ended: off the source lists of `readers`,
    /// theirs until now. One being checked runs again rather than trust
    /// what is left of them; a sink folds everything again when it next
    /// runs.
    fn drop_sources(&self, readers: &mut Vec<Id>, gone: impl Fn(&Graph<M, B>, Id) -> bool) {
        readers.sort_unstable();
        readers.dedup();
        for r in readers.drain(..) {
            let (f, s) = (fam_of(r) as usize, slot_of(r));
            let Some(&w) = self.gr().fams[f].sources.0.get(s as usize) else { continue };
            if w != NONE && w & OVER != 0 {
                let i = (w & !OVER) as usize;
                let mut list = core::mem::take(&mut self.g().fams[f].sources_over[i]);
                list.retain(|&y| !gone(self.gr(), y));
                self.g().fams[f].sources_over[i] = list;
            }
            else if w != NONE && gone(self.gr(), w) { self.g().fams[f].sources[s as usize] = NONE; }
            let fam = &mut self.g().fams[f];
            if fam.marks.get(CHECK, s) && !fam.marks.get(DIRTY, s) { fam.marks.dirty(s); }
            if matches!(fam.kind, Kind::Sum | Kind::MapFold) { fam.marks.set(GENERAL, s); }
            // SAFETY: the column lives with the graph.
            let watched = if fam.kind == Kind::Effect { unsafe { (*fam.ops).watched(s) } } else { NONE };
            if watched != NONE && gone(self.gr(), watched) { unsafe { (*self.gr().fams[f].ops).unwatch(s) } }
        }
    }

    /// Family `f`'s slots read nothing any more.
    fn cut_family(g: &mut Graph<M, B>, f: u32) {
        for s in 0..g.fams[f as usize].sources.len() as u32 { Self::cut(&mut g.fams, id(f, s)); }
    }

    /// Cuts family `f` (a `family`, a `keyed`, a sum) from the graph; it is
    /// emptied at the next `bury`. Until then its slots stand: a rule or an
    /// apply on the stack may hold its values, and what outlives it may
    /// still look. The families that end with it join `ending`.
    fn retire_family(&mut self, f: u32, ending: &mut Vec<u32>) {
        let g = self.g.get_mut();
        debug_assert_eq!(g.fams[f as usize].ended, Ended::No);
        #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
        g.code_sites.remove_family(f);
        #[cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]
        g.automatic.remove_family(f);
        #[cfg(feature = "diagnostics")]
        g.diagnostics.forget(id(f, 0));
        Self::cut_family(g, f);
        g.tasks.regroup();
        g.acts.undeclare(|y| fam_of(y) == f);
        // Off the lists of the families it is over.
        for u in core::mem::take(&mut g.fams[f as usize].uses) {
            let under = &mut g.fams[u as usize];
            under.notify.retain(|&x| fam_of(x) != f);
            under.fan_to.retain(|&t| t != f);
            under.users -= 1;
            if under.users == 0 && under.ended == Ended::Emptied { g.sc.unused.push(u); }
        }
        if g.fams[f as usize].transient {
            g.whiches.retain(|&w| w != f);
            if g.fams[f as usize].idle.take().is_some() { g.sc.idle.retain(|&w| w != f); }
        }
        g.missed.retain(|&(sink, x)| fam_of(sink) != f && fam_of(x) != f);
        g.unseen.retain(|&x| fam_of(x) != f);
        let kind = g.fams[f as usize].kind;
        let marks = &g.fams[f as usize].marks;
        let (present, dead) = (marks.plane(PRESENT), marks.plane(DEAD));
        match kind {
            Kind::Keyed => {
                for own in [self.end_entries(f), self.end_log(f)].into_iter().flatten() {
                    ending.push(own);
                    self.retire_family(own, ending);
                }
                self.empty_collection(f, &present);
            }
            // None runs again. (The family stays queued until it drains.)
            Kind::Effect => {
                g.tasks.forget_family(f);
                for b in &mut g.fams[f as usize].marks.blocks {
                    let pending = b[PENDING];
                    *b = Block::default();
                    b[PENDING] = pending;
                    b[DEAD] = !0;
                }
            }
            _ => {}
        }
        // Its proxy's readers run again.
        self.family_changed(f);
        let g = self.g.get_mut();
        g.fams[f as usize].ended = Ended::Retired;
        if B::SCOPED { g.fams[f as usize].kind = Kind::Retired; }
        g.sc.graveyard_fams.push(Buried { f, kind, present, dead });
    }

    /// Every entry of collection `f` goes, as if removed, but for its
    /// value, which `bury` drops: what outlives the collection is told.
    fn empty_collection(&mut self, f: u32, present: &Plane) {
        for (w, &word) in present.words.iter().enumerate() {
            visit_bits(w as u32, word, |s| {
                // SAFETY: the column lives with the graph.
                let old = unsafe { (*self.gr().fams[f as usize].ops).entry(s) };
                self.note_whole(f, s, Some(old));
                self.entry_leaves(f, s);
                self.changed(id(f, s));
            });
        }
        if present.words.iter().any(|&w| w != 0) { self.members_changed(f); }
    }

    /// Whether slot `s` of collection `f` holds a value `bury` is still to
    /// drop (the collection ended in the flush running): now the caller's,
    /// who writes another there.
    #[inline(always)]
    pub(crate) fn unbury_entry(&self, f: u32, s: u32) -> bool { self.gr().fams[f as usize].ended == Ended::Retired && self.unbury(f, s) }
    #[cold]
    fn unbury(&self, f: u32, s: u32) -> bool { self.g().sc.graveyard_fams.iter_mut().find(|b| b.f == f).is_some_and(|b| b.present.remove(s)) }

    /// Forgets family `f`'s slots, its column's emptied: nothing names them
    /// after.
    fn strip(&self, f: u32) {
        let mut left = Vec::new();
        for s in 0..self.gr().fams[f as usize].readers.len() as u32 { self.leave_readers(id(f, s), &mut left); }
        let fam = &mut self.g().fams[f as usize];
        let whole = [core::mem::replace(&mut fam.proxy, NO_PROXY), core::mem::replace(&mut fam.members, NO_PROXY)]
            .map(|p| if p == NO_PROXY { NONE } else { id(self.gr().whole, p) });
        for &p in &whole { if p != NONE { self.leave_readers(p, &mut left); } }
        self.drop_sources(&mut left, |_, x| fam_of(x) == f || whole.contains(&x));
        Self::cut_family(self.g(), f);
        for p in whole.into_iter().filter(|&p| p != NONE) {
            let g = self.g();
            Self::cut(&mut g.fams, p);
            g.fams[f as usize].notify.retain(|&x| x != p);
            let fam = &mut g.fams[fam_of(p) as usize];
            let (b, bit) = fam.marks.block(slot_of(p));
            for plane in b.iter_mut() { *plane &= !bit; }
            fam.free.push(slot_of(p));
        }
        self.g().tasks.forget_family(f);
        let fam = &mut self.g().fams[f as usize];
        fam.marks.blocks.clear();
        fam.marks.pending_blocks.clear();
        fam.made.0.clear();
        fam.free.clear();
        fam.readers.0.clear();
        fam.readers_over.clear();
        fam.readers_free.clear();
        fam.sources.0.clear();
        fam.sources_over.clear();
        fam.sources_free.clear();
    }

    /// Family `f`, emptied, leaves its place to the next of its type, once
    /// no family is over it (one that outlives it still names it). A
    /// projection's two leave theirs together.
    fn leave_place(&mut self, f: u32) {
        let g = self.g.get_mut();
        let fam = &g.fams[f as usize];
        let (first, last) = if fam.produced { (f, f + 1) } else if fam.produces { (f - 1, f) } else { (f, f) };
        if (first..=last).any(|f| { let fam = &g.fams[f as usize]; fam.ended != Ended::Emptied || fam.users != 0 || fam.generation == LAST_GENERATION }) { return; }
        for f in first..=last { g.fams[f as usize].ended = Ended::Free; }
        g.sc.places.entry(g.fams[last as usize].column).or_default().push(first);
    }

    /// The place of a family (a projection's two) that ended, whose column
    /// (the producer's) was of type `column`.
    pub(crate) fn free_place(&self, column: TypeId) -> Option<u32> {
        let g = self.g();
        let places = g.sc.places.get_mut(&column)?;
        while let Some(f) = places.pop() {
            let last = f + g.fams[f as usize].produced as u32;
            if (f..=last).all(|f| g.fams[f as usize].users == 0) { return Some(f); }
            // A sink made since over a stale handle: looked at again when
            // it ends.
            for f in f..=last { g.fams[f as usize].ended = Ended::Emptied; }
        }
        None
    }

    /// Puts `new` at the place of family `f`, which ended.
    pub(crate) fn replace_fam(&self, f: u32, mut new: Fam<M, B>) {
        debug_assert_eq!(self.gr().fams[f as usize].ended, Ended::Free);
        // Used since through a stale handle: cut again. (Nothing runs or
        // holds a value of a family that ended and was emptied.)
        let kind = self.gr().fams[f as usize].kind;
        let marks = &self.gr().fams[f as usize].marks;
        let (present, dead) = (marks.plane(PRESENT), marks.plane(DEAD));
        if kind != Kind::Retired { self.strip(f); }
        let fam = &mut self.g().fams[f as usize];
        // Still queued: it is on the graph's list.
        new.queued = fam.queued;
        new.generation = fam.generation;
        let old = core::mem::replace(fam, new);
        // SAFETY: the graph owned the column.
        unsafe { (*old.ops).release(&present, &dead); drop(Box::from_raw(old.ops)); }
    }

    /// Drops what disposed cells and families held, once no flush runs (no
    /// closure of theirs is on the stack); their slots are free to reuse.
    pub(crate) fn bury(&mut self) {
        if !self.g.get_mut().sc.idle.is_empty() { self.forget_all_idle(); }
        let g = self.g.get_mut();
        if g.sc.ending != 0 { return; }
        let cells = core::mem::take(&mut g.sc.graveyard);
        if !cells.is_empty() { g.first = u64::MAX; }
        for &(x, present, slot) in &cells {
            let fam = &mut g.fams[fam_of(x) as usize];
            // SAFETY: the column lives with the graph; the slot is dead.
            if slot != Slot::Left { unsafe { (*fam.ops).free(slot_of(x), present) }; }
            #[cfg(feature = "std")]
            if !g.catchers.is_empty() { g.catchers.remove(&x); }
            // A site family's slots are its row table's to place.
            if slot != Slot::Kept && !fam.placed { fam.vacate_slot(slot_of(x)); }
        }
        g.sc.graveyard = cells;
        g.sc.graveyard.clear();
        // A value's destructor cannot reach the graph: nothing more ends.
        let mut fams = core::mem::take(&mut g.sc.graveyard_fams);
        #[cfg(feature = "std")]
        if !g.catchers.is_empty() && !fams.is_empty() { g.catchers.retain(|&x| !fams.iter().any(|b| b.f == fam_of(x))); }
        for Buried { f, kind, mut present, dead } in fams.drain(..) {
            let fam = &mut self.g.get_mut().fams[f as usize];
            let now = fam.marks.plane(PRESENT);
            let ops = fam.ops;
            if kind == Kind::Keyed && fam.users != 0 {
                // Its slots stay, for the maps and sinks that outlive it:
                // their entries go as removed ones do.
                for (w, &word) in present.words.iter().enumerate() {
                    visit_bits(w as u32, word & !now.words[w], |s| {
                        // SAFETY: taken out by `empty_collection`.
                        unsafe { (*ops).free(s, true) }
                        self.g().fams[f as usize].marks.clear(PINNED, s);
                        self.entry_gone(f, s);
                    });
                }
            } else {
                // What it holds: a collection's entries, those that went as
                // it ended too; an effect's values, unmarked then; else
                // what it holds now.
                match kind {
                    Kind::Keyed => {
                        if present.words.len() < now.words.len() { present.words.resize(now.words.len(), 0); }
                        for (w, now) in present.words.iter_mut().zip(&now.words) { *w |= now; }
                    }
                    Kind::Effect => {}
                    _ => present = now,
                }
                self.strip(f);
                // SAFETY: the family is cut from the graph, and no closure
                // of its scope is on the stack.
                unsafe { (*ops).clear(&present, &dead); }
                // A sum's one slot, a producer's (a family's members and a
                // collection's entries are made as they are used).
                let fam = &mut self.g.get_mut().fams[f as usize];
                // Taken again: `clear` had the whole column to itself.
                // SAFETY: the column lives with the graph.
                fam.vals = unsafe { (*ops).vals() };
                if matches!(kind, Kind::Sum | Kind::MapFold | Kind::Project) { fam.slot(); fam.marks.set(DIRTY, 0); }
            }
            let fam = &mut self.g.get_mut().fams[f as usize];
            fam.ended = Ended::Emptied;
            // Past its slots' counts too: the next family's start from it.
            fam.generation = fam.generations.iter().copied().max().unwrap_or(0).max(fam.generation).saturating_add(1).min(LAST_GENERATION);
            self.g.get_mut().first = u64::MAX;
            // A fresh context's goes once its scope's frames have.
            if !B::SCOPED { self.leave_place(f); }
        }
        let g = self.g.get_mut();
        if g.sc.graveyard_fams.is_empty() { g.sc.graveyard_fams = fams; }
        while let Some(f) = self.g.get_mut().sc.unused.pop() { self.leave_place(f); }

        // All consumers in the graph are gone. A child can still be
        // executing after self-disposal, pinning its ancestors as well.
        // Queue each parent only when its last child and frame have gone.
        while let Some(i) = self.g.get_mut().sc.graveyard_scopes.pop() {
            let g = self.g.get_mut();
            let rec = &mut g.sc.recs[i as usize];
            debug_assert!(rec.retired && rec.pins == 0);
            for x in rec.cells.drain(..) {
                let fam = &mut g.fams[fam_of(x) as usize];
                if !fam.placed { fam.free.push(slot_of(x)); }
            }
            // Fresh family handles cannot outlive this scope. Clearing
            // values alone leaves the family's rule (and its captures)
            // alive. Drop it before the allocation those captures use.
            // Its place goes to a later family of the same type.
            // Persistent handles retain their empty family until then.
            let fams = core::mem::take(&mut rec.fams);
            for &f in &fams {
                struct Retired;
                impl<M: Mode, B: Brand> Ops<M, B> for Retired {
                    fn vals(&self) -> *const () { core::ptr::null() }
                }
                let mut left = Fam::new(Kind::Retired, Box::new(Retired));
                let old = &mut g.fams[f as usize];
                (left.column, left.produced, left.produces) = (old.column, old.produced, old.produces);
                (left.users, left.ended, left.queued, left.generation) = (old.users, old.ended, old.queued, 0);
                let old = core::mem::replace(old, left);
                // SAFETY: the unique family has been cleared and no frame
                // can still be using it. The graph now owns the empty column.
                unsafe { drop(Box::from_raw(old.ops)); }
            }
            for &f in &fams { self.leave_place(f); }
            let g = self.g.get_mut();
            let rec = &mut g.sc.recs[i as usize];
            rec.fams = fams;
            rec.fams.clear();
            free_allocations(&mut rec.allocations);
            g.sc.free.push(i);
            if rec.parent != ROOT {
                let parent = rec.parent;
                let rec = &mut g.sc.recs[parent as usize];
                rec.pins -= 1;
                if rec.retired && rec.pins == 0 { g.sc.graveyard_scopes.push(parent); }
            }
        }
    }

    /// A flush ended: once the outermost has, what was disposed goes.
    pub(crate) fn flushed(&mut self) {
        let sc = &mut self.g.get_mut().sc;
        sc.flushing -= 1;
        if sc.flushing == 0 && sc.needs_burial() { self.bury(); }
    }

    /// The context ends: the root's cleanups run (newest first). Scopes not
    /// disposed run theirs too. One that panics stops no other: the first
    /// such panic, for the caller to go on with.
    pub(crate) fn end_root(&mut self) -> Option<crate::tasks::Caught> {
        let mut thrown = None;
        let roots: Vec<u32> = {
            let sc = &self.g.get_mut().sc;
            (0..sc.recs.len() as u32).filter(|&i| sc.recs[i as usize].live && sc.recs[i as usize].parent == ROOT).collect()
        };
        for i in roots.into_iter().rev() { if let Err(p) = crate::tasks::catch(|| self.end_scope(i)) { thrown.get_or_insert(p); } }
        let cleanups = core::mem::take(&mut self.g.get_mut().sc.root_cleanups);
        for c in cleanups.into_iter().rev() { if let Err(p) = crate::tasks::catch(|| c(self)) { thrown.get_or_insert(p); } }
        let sc = &mut self.g.get_mut().sc;
        if sc.flushing == 0 { self.bury(); }
        thrown
    }

    /// Whether scope `parent` lives, and where a scope made under it goes.
    fn parent_of(&self, parent: Scope<B>) -> (bool, u32) {
        let live = self.live(parent);
        (live, if live { parent.index } else { ROOT })
    }

    /// For tests: the slots made in all families, and those free.
    #[doc(hidden)]
    pub fn __slots(&self) -> (usize, usize) {
        let g = self.gr();
        (g.fams.0.iter().map(|f| f.readers.len()).sum(), g.fams.0.iter().map(|f| f.free.len()).sum())
    }
}

/// What [`Cx::dispose`] ends: a scope, or one effect.
pub trait Dispose<B: Brand> {
    #[doc(hidden)]
    fn dispose_in<M: Mode>(self, cx: &mut Cx<M, B>);
}

/// A child scope of a fresh context, as [`Cx::scope`] and
/// [`Cx::scope_in`] return it: to end it, or to make scopes under it. Not
/// to [`enter`](Cx::enter): it is typed by its parent's brand, which would
/// brand what is made inside it by a lifetime longer than its own. (Inside
/// its build, [`Cx::this`] gives its own, of its own brand.)
///
/// ```compile_fail
/// craft_planes::fresh(|cx| {
///     let (child, ()) = cx.scope(|_| {});
///     let _ = cx.enter(child, |cx| cx.input(1u64));
/// });
/// ```
pub struct Child<B: Brand = Dynamic>(Scope<B>);
impl<B: Brand> Clone for Child<B> { fn clone(&self) -> Self { *self } }
impl<B: Brand> Copy for Child<B> {}

impl<B: Brand> Dispose<B> for Child<B> {
    fn dispose_in<M: Mode>(self, cx: &mut Cx<M, B>) { cx.dispose_scope_in(self.0) }
}

/// What a scope can be made under ([`Cx::scope_in`]): a scope, or a child.
///
/// ```compile_fail
/// use craft_planes::Parent;
/// craft_planes::fresh(|cx| {
///     let (child, ()) = cx.scope(|_| {});
///     let parent_brand = Parent::scope(child);
///     let _ = cx.enter(parent_brand, |cx| cx.alloc(42));
/// });
/// ```
pub trait Parent<B: Brand>: Copy + sealed::Parent<B> {}
impl<B: Brand> Parent<B> for Scope<B> {}
impl<B: Brand> Parent<B> for Child<B> {}

// Even generic callers of the sealed supertrait must not be able to
// recover a child's Scope with its parent's (longer) lifetime.
mod sealed {
    use super::{Brand, Child, Scope};
    pub struct ParentId<B: Brand>(pub(super) Scope<B>);
    pub trait Parent<B: Brand> {
        fn parent_id(self) -> ParentId<B>;
    }
    impl<B: Brand> Parent<B> for Scope<B> { fn parent_id(self) -> ParentId<B> { ParentId(self) } }
    impl<B: Brand> Parent<B> for Child<B> { fn parent_id(self) -> ParentId<B> { ParentId(self.0) } }
}

impl<B: Brand> Dispose<B> for Scope<B> {
    fn dispose_in<M: Mode>(self, cx: &mut Cx<M, B>) { cx.dispose_scope_in(self) }
}

impl<B: Brand> Dispose<B> for Effect<B> {
    fn dispose_in<M: Mode>(self, cx: &mut Cx<M, B>) { cx.dispose_effect(self) }
}

/// An effect, to stop it alone ([`Cx::dispose`]): its slot, creation
/// number (a reused slot has another) and scope.
pub struct Effect<B: Brand = Dynamic> { pub(crate) id: Id, pub(crate) made: u64, pub(crate) scope: u32, pub(crate) generation: u32, pub(crate) stamp: B::Stamp }
impl<B: Brand> Clone for Effect<B> { fn clone(&self) -> Self { *self } }
impl<B: Brand> Copy for Effect<B> {}

impl<B: Persistent> Cx<Local, B> {
    /// A child with a replayable builder. Keep durable state in the parent.
    /// Native debug hot patches unwind changed scopes child-first and
    /// replay the outermost changed builder at flush. One-shot `scope`
    /// remains appropriate for work that must never be replayed.
    pub fn live_scope(&mut self, build: impl Fn(&mut Self) + Outlives<B>) -> Scope<B> {
        self.replayable(build)
    }
}

impl<'r, 's, 'p, A: crate::Around> Cx<Local, Fresh<'r, 's, 'p, A>> {
    /// A replayable child, with a new borrow lifetime on each build. A
    /// borrowed child handle cannot escape its particular generation.
    pub fn live_scope(&mut self, build: impl for<'c> Fn(&mut Cx<Local, Fresh<'r, 'c, 's, A>>) + 's) -> Child<Fresh<'r, 's, 'p, A>> {
        Child(self.replayable(move |cx| build(cx.child())))
    }
}

impl<B: Brand> Cx<Local, B> {
    // The public entry points check that build lives as long as the
    // enclosing scope. As in effect_in, only the graph owns this closure.
    fn replayable(&mut self, build: impl Fn(&mut Self)) -> Scope<B> {
        let parent = self.g.get_mut().sc.building;
        #[cfg(not(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm"))))]
        return self.open(parent, build).0;
        #[cfg(all(feature = "hot-reload", debug_assertions, not(target_family = "wasm")))]
        self.open(parent, |cx| {
            let owner = cx.this_scope().unwrap();
            let site = hot::Boundary::default();
            let probe = site.clone();
            let active = core::cell::Cell::new(None);
            let rebuild = alloc::rc::Rc::new(move |cx: &mut Self| {
                if let Some(previous) = active.take() { cx.dispose(previous); }
                let next = cx.open(owner.index, |cx| site.build(|| build(cx))).0;
                active.set(Some(next));
            });
            // Subscribe before building any descendants so the flush's
            // creation order retires them before stale rebuilds can run.
            let refresh = rebuild.clone();
            let mut seen = probe.key();
            cx.effect_in(move |_| probe.key(), move |cx, version| {
                if version != seen {
                    seen = version;
                    cx.enter(owner, |cx| refresh(cx));
                }
            });
            rebuild(cx);
        }).0
    }
}
