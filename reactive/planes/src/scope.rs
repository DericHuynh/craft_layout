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
//!   dropped); it works on, empty, for a handle that outlives it.
//!
//! Nothing is dropped while a flush runs: an effect's apply may dispose its
//! own scope and go on running; its closures go when the flush ends.
//!
//! A handle outlives its cell (handles are plain ids): reading a disposed
//! derived cell panics; once the slot is reused, the handle reads the new
//! cell, of the same type (a stale handle is a bug in the program, never
//! undefined behaviour). An input keeps its value until its slot is reused.

use super::*;

/// No scope: the root.
pub(crate) const ROOT: u32 = u32::MAX;

/// A cleanup ([`Cx::on_cleanup`]).
pub(crate) type Cleanup<M, B> = Box<dyn FnOnce(&mut Cx<M, B>)>;

/// A scope's record.
struct Rec<M: Mode, B: Brand> {
    parent: u32,
    generation: u32,
    live: bool,
    children: Vec<u32>,
    /// Its cells (slots of shared families) and its own families.
    cells: Vec<Id>,
    fams: Vec<u32>,
    cleanups: Vec<Cleanup<M, B>>,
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
    /// Disposed cells (with whether they held a value) and families (with
    /// their present slots), dropped when no flush runs.
    graveyard: Vec<(Id, bool)>,
    graveyard_fams: Vec<(u32, Plane)>,
    /// Handlers ([`Cx::handler`]): each its scope, generation and closure
    /// (taken out while it runs).
    handlers: Vec<HandlerRec<M, B>>,
    handlers_free: Vec<u32>,
}

/// A handler's closure, its event type erased (its id carries it).
type HandlerFn<M, B> = Box<dyn Fn(&mut Cx<M, B>, *const ())>;

struct HandlerRec<M: Mode, B: Brand> { scope: u32, generation: u32, f: Option<HandlerFn<M, B>> }

impl<M: Mode, B: Brand> Scopes<M, B> {
    pub(crate) fn new() -> Self {
        Scopes { recs: Vec::new(), free: Vec::new(), building: ROOT, root_cleanups: Vec::new(), flushing: 0, graveyard: Vec::new(), graveyard_fams: Vec::new(), handlers: Vec::new(), handlers_free: Vec::new() }
    }
}

/// A scope: to end it ([`Cx::dispose`]), or to make scopes under it later,
/// from its effects ([`Cx::scope_in`]). A stale one (its scope ended) does
/// nothing.
pub struct Scope<B: Brand = Dynamic> { index: u32, generation: u32, stamp: B::Stamp }

impl<B: Brand> Clone for Scope<B> { fn clone(&self) -> Self { *self } }
impl<B: Brand> Copy for Scope<B> {}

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
        let outer = core::mem::replace(&mut self.g.get_mut().sc.building, scope.index);
        let out = f(self);
        self.g.get_mut().sc.building = outer;
        Some(out)
    }

    /// A handler the scope being built owns: `f` runs, inside that scope
    /// and a transaction, each time the host calls the returned id
    /// ([`Cx::call`]) with an event. The id goes stale when the scope ends.
    pub fn handler<E: 'static>(&mut self, f: impl Fn(&mut Self, &E) + Holds<M> + Outlives<B>) -> Handler<E, B> {
        let f: Box<dyn Fn(&mut Self, *const ()) + '_> = Box::new(move |cx, e| f(cx, unsafe { &*(e as *const E) }));
        // SAFETY: it outlives the brand (`Outlives<B>`); only the bound
        // changes.
        let f: HandlerFn<M, B> = unsafe { core::mem::transmute::<Box<dyn Fn(&mut Self, *const ()) + '_>, HandlerFn<M, B>>(f) };
        let (index, generation, stamp) = self.add_handler(f);
        Handler { index, generation, stamp, _e: PhantomData }
    }

    /// `handler`'s record of `f` in the scope being built, shared by every
    /// handler type: its index, generation and stamp.
    fn add_handler(&mut self, f: HandlerFn<M, B>) -> (u32, u32, B::Stamp) {
        let stamp = B::stamp(self.root_id());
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
            sc.recs[scope as usize].cleanups.push(free);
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
        let Some(f) = rec.f.take() else { return false };
        let scope = rec.scope;
        let outer = core::mem::replace(&mut sc.building, scope);
        self.transaction(|cx| f(cx, event as *const E as *const ()));
        let sc = &mut self.g.get_mut().sc;
        sc.building = outer;
        // Back, unless it was freed meanwhile (then it goes now).
        let rec = &mut sc.handlers[h.index as usize];
        if rec.generation == h.generation { rec.f = Some(f); }
        true
    }

    /// Whether handler `h` can still be called (its scope has not ended).
    pub fn has_handler<E: 'static>(&self, h: Handler<E, B>) -> bool {
        self.gr().sc.handlers.get(h.index as usize).is_some_and(|r| r.generation == h.generation)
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
impl<E, B: Brand> PartialEq for Handler<E, B> { fn eq(&self, other: &Self) -> bool { (self.index, self.generation) == (other.index, other.generation) } }
impl<E, B: Brand> Eq for Handler<E, B> {}
impl<'r, 's, 'p, E> Handler<E, Fresh<'r, 's, 'p>> {
    /// This handler's id in a scope within its own (as [`Input::within`]).
    pub fn within<'t, 'q>(self) -> Handler<E, Fresh<'r, 't, 'q>> where 's: 't { self.unscoped() }
    /// This handler's id, typed for any scope of the same context: an id
    /// is checked when called (a stale one does nothing, its closure gone
    /// with its scope), so it may be kept beyond its scope's lifetime (a
    /// UI's element graph keeps every element's, called from the root).
    #[inline(always)]
    pub fn unscoped<'t, 'q>(self) -> Handler<E, Fresh<'r, 't, 'q>> { Handler { index: self.index, generation: self.generation, stamp: (), _e: PhantomData } }
}
impl<E, B: Brand> Clone for Handler<E, B> { fn clone(&self) -> Self { *self } }
impl<E, B: Brand> Copy for Handler<E, B> {}

impl<'r, 's, 'p, M: Mode> Cx<M, Fresh<'r, 's, 'p>> {
    /// Runs `build` in a new scope (under the scope being built, if any),
    /// which lives until [`dispose`](Cx::dispose). `build` sees the scope's
    /// own brand, `Fresh<'r, 'c, 's>`: its handles cannot leave it (nor be
    /// kept by its parent's cells), so none is used after the scope ends;
    /// its parents' handles work in it ([`Under`]).
    pub fn scope<R>(&mut self, build: impl for<'c> FnOnce(&mut Cx<M, Fresh<'r, 'c, 's>>) -> R) -> (Child<Fresh<'r, 's, 'p>>, R) {
        let parent = self.g.get_mut().sc.building;
        let (child, out) = self.open(parent, |cx| build(cx.child()));
        (Child(child), out)
    }

    /// [`scope`](Self::scope) under `parent`, ending with it (from an
    /// effect: a branch shown, a row added). Under a parent that has ended,
    /// the new scope is ended at once.
    pub fn scope_in<R>(&mut self, parent: impl Parent<Fresh<'r, 's, 'p>>, build: impl for<'c> FnOnce(&mut Cx<M, Fresh<'r, 'c, 's>>) -> R) -> (Child<Fresh<'r, 's, 'p>>, R) {
        let (live, p) = self.parent_of(parent.scope());
        let (child, out) = self.open(p, |cx| build(cx.child()));
        if !live { self.dispose(child); }
        (Child(child), out)
    }

    /// A value owned by the scope being built (at the root: by the
    /// context), handed out for the scope's lifetime: a closure or object
    /// its closures share. It is dropped when the scope ends (after its
    /// cleanups; its cells, which may hold the reference, run no more).
    pub fn alloc<X: Holds<M> + 's>(&mut self, value: X) -> &'s X {
        let p = alloc::boxed::Box::into_raw(alloc::boxed::Box::new(value));
        let free: alloc::boxed::Box<dyn FnOnce(&mut Self) + '_> = alloc::boxed::Box::new(move |_: &mut Self| drop(unsafe { alloc::boxed::Box::from_raw(p) }));
        // SAFETY: the value outlives the scope (`'s`); only the bound changes.
        let free: Cleanup<M, Fresh<'r, 's, 'p>> = unsafe { core::mem::transmute::<alloc::boxed::Box<dyn FnOnce(&mut Self) + '_>, Cleanup<M, Fresh<'r, 's, 'p>>>(free) };
        let sc = &mut self.g.get_mut().sc;
        if sc.building == ROOT { sc.root_cleanups.push(free) } else { sc.recs[sc.building as usize].cleanups.push(free) }
        // SAFETY: freed only when the scope ends; the scope's brand keeps
        // the reference within it.
        unsafe { &*p }
    }

    /// This context with its parent's lifetime taken as its own scope's
    /// (`Fresh<'r, 's, 's>`): one lifetime to name a scope's context by (a
    /// UI's `Ui<'b>`). What it makes and allows is the same: the parent's
    /// lifetime only bounds the scope's (`'p: 's`), and nothing it makes
    /// names it.
    #[inline(always)]
    pub fn flat(&mut self) -> &mut Cx<M, Fresh<'r, 's, 's>> { self.child() }

    /// [`flat`](Self::flat), shared.
    #[inline(always)]
    pub fn flat_ref(&self) -> &Cx<M, Fresh<'r, 's, 's>> {
        // SAFETY: as `child`: the same type up to lifetimes.
        unsafe { &*(self as *const Self as *const Cx<M, Fresh<'r, 's, 's>>) }
    }

    /// Runs `f` inside `scope`, one of the scopes this context's scope is
    /// within (`'t: 's`), typed by its brand ([`enter`](Self::enter) from
    /// a handler of an inner scope): what `f` makes is that scope's and
    /// holds only what outlives it. `None` if the scope has ended.
    pub fn enter_outer<'t, 'q, R>(&mut self, scope: Scope<Fresh<'r, 't, 'q>>, f: impl FnOnce(&mut Cx<M, Fresh<'r, 't, 'q>>) -> R) -> Option<R> where 't: 's {
        // SAFETY: the same type up to lifetimes; the outer brand only lets
        // `f` keep what outlives the outer scope, whose handles hold here.
        let outer = unsafe { &mut *(self as *mut Self as *mut Cx<M, Fresh<'r, 't, 'q>>) };
        outer.enter(scope, f)
    }

    /// Runs `f` at the context's root, whatever scope is being built: what
    /// it makes lives as long as the context (a window's view of a store
    /// shared across windows), typed by the root's brand, so it may be kept
    /// anywhere in the context and holds only what outlives it (`'r`).
    pub fn at_root<R>(&mut self, f: impl FnOnce(&mut Cx<M, Fresh<'r, 'r, 'r>>) -> R) -> R {
        let outer = core::mem::replace(&mut self.g.get_mut().sc.building, ROOT);
        // SAFETY: the same type up to lifetimes; the root's scope lifetime is
        // the context's own, which every scope's lies within.
        let root = unsafe { &mut *(self as *mut Self as *mut Cx<M, Fresh<'r, 'r, 'r>>) };
        let out = f(root);
        self.g.get_mut().sc.building = outer;
        out
    }

    /// This context seen by a child scope's build.
    fn child(&mut self) -> &mut Cx<M, Fresh<'r, 's, 's>> {
        // SAFETY: the same type up to lifetimes (the child's scope lifetime
        // taken as this one's): the same layout. What the build makes is
        // the graph's, its lifetimes erased as any column's: the scope's
        // cells are its own, freed when it ends, and no handle outside the
        // scope names them (its brand).
        unsafe { &mut *(self as *mut Self as *mut Cx<M, Fresh<'r, 's, 's>>) }
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// Cell `x`, just made, belongs to the scope being built.
    #[inline(always)]
    pub(crate) fn own(&mut self, x: Id) {
        let sc = &mut self.g.get_mut().sc;
        if sc.building != ROOT { sc.recs[sc.building as usize].cells.push(x); }
    }

    /// Family `f`, just made, belongs to the scope being built.
    pub(crate) fn own_fam(&mut self, f: u32) {
        let sc = &mut self.g.get_mut().sc;
        if sc.building != ROOT { sc.recs[sc.building as usize].fams.push(f); }
    }

    /// The scope being built (in a build closure), to make children under
    /// it later; `None` at the root.
    pub fn this(&self) -> Option<Scope<B>> {
        let sc = &self.gr().sc;
        (sc.building != ROOT).then(|| Scope { index: sc.building, generation: sc.recs[sc.building as usize].generation, stamp: B::stamp(self.root_id()) })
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
        let index = match sc.free.pop() {
            Some(i) => {
                let r = &mut sc.recs[i as usize];
                r.parent = parent;
                r.live = true;
                i
            }
            None => {
                sc.recs.push(Rec { parent, generation: 0, live: true, children: Vec::new(), cells: Vec::new(), fams: Vec::new(), cleanups: Vec::new() });
                sc.recs.len() as u32 - 1
            }
        };
        if parent != ROOT { sc.recs[parent as usize].children.push(index); }
        let outer = core::mem::replace(&mut sc.building, index);
        let scope = Scope { index, generation: sc.recs[index as usize].generation, stamp: B::stamp(self.root_id()) };
        let out = build(self);
        self.g.get_mut().sc.building = outer;
        (scope, out)
    }

    /// Runs `cleanup` when the scope being built ends (at the root: when
    /// the context ends): what the scope started, a task to cancel, a
    /// listener to remove.
    pub fn on_cleanup<'a>(&mut self, cleanup: impl FnOnce(&mut Self) + Holds<M> + Outlives<B> + 'a) {
        let sc = &mut self.g.get_mut().sc;
        let cleanup: Box<dyn FnOnce(&mut Self) + 'a> = Box::new(cleanup);
        // SAFETY: it outlives the brand (`Outlives<B>`), so the graph that
        // keeps it; only the bound changes.
        let cleanup: Cleanup<M, B> = unsafe { core::mem::transmute::<Box<dyn FnOnce(&mut Self) + 'a>, Cleanup<M, B>>(cleanup) };
        if sc.building == ROOT { sc.root_cleanups.push(cleanup) } else { sc.recs[sc.building as usize].cleanups.push(cleanup) }
    }

    /// Ends a scope: its children first, then its cleanups (newest first),
    /// then its cells, families and collections (module docs). A stale
    /// scope does nothing.
    pub fn dispose<D: Dispose<B>>(&mut self, d: D) { d.dispose_in(self) }


    fn dispose_scope_in(&mut self, scope: Scope<B>) {
        if !self.live(scope) { return; }
        self.end_scope(scope.index);
        let sc = &mut self.g.get_mut().sc;
        let parent = sc.recs[scope.index as usize].parent;
        if parent != ROOT { sc.recs[parent as usize].children.retain(|&c| c != scope.index); }
        if sc.flushing == 0 { self.bury(); }
    }

    /// Stops effect `e`: it never runs again, and what it alone read may
    /// go. A stale handle (the effect gone, its slot reused) does nothing.
    fn dispose_effect(&mut self, e: Effect<B>) {
        B::check(e.stamp, self.root_id());
        let (f, s) = (fam_of(e.id), slot_of(e.id));
        let g = self.g.get_mut();
        let fam = &g.fams[f as usize];
        if fam.marks.get(DEAD, s) || fam.made.0.get(s as usize) != Some(&e.made) { return; }
        // Off its scope's list (a scope that ended has retired it already).
        let sc = &mut g.sc;
        if e.scope != ROOT && let Some(rec) = sc.recs.get_mut(e.scope as usize) && rec.live && rec.generation == e.generation { rec.cells.retain(|&x| x != e.id); }
        self.retire(e.id);
        if self.g.get_mut().sc.flushing == 0 { self.bury(); }
    }

    /// Runs `f` when the scope being built ends (at the root: never, the
    /// context's end drops it).
    pub(crate) fn cleanup_in_scope(&mut self, f: Cleanup<M, B>) {
        let sc = &mut self.g.get_mut().sc;
        if sc.building != ROOT { sc.recs[sc.building as usize].cleanups.push(f); }
    }

    /// The scope being built, for a handle made now: its index and
    /// generation.
    pub(crate) fn building(&self) -> (u32, u32) {
        let sc = &self.gr().sc;
        if sc.building == ROOT { (ROOT, 0) } else { (sc.building, sc.recs[sc.building as usize].generation) }
    }

    /// Ends scope `i` and its children (not taken off its parent's list).
    fn end_scope(&mut self, i: u32) {
        let children = core::mem::take(&mut self.g.get_mut().sc.recs[i as usize].children);
        for &c in children.iter().rev() { self.end_scope(c); }
        let sc = &mut self.g.get_mut().sc;
        let rec = &mut sc.recs[i as usize];
        rec.live = false;
        rec.generation = rec.generation.wrapping_add(1);
        let cleanups = core::mem::take(&mut rec.cleanups);
        // The cleanups run as a transaction whose effects are delivered
        // once the scope's cells are retired: none of its own rules or
        // effects runs after its cleanups (which free what it allocated).
        let ran = !cleanups.is_empty();
        if ran {
            self.before_write();
            self.g.get_mut().depth += 1;
            for c in cleanups.into_iter().rev() { c(self) }
            self.g.get_mut().depth -= 1;
        }
        let sc = &mut self.g.get_mut().sc;
        let rec = &mut sc.recs[i as usize];
        let (mut cells, mut fams) = (core::mem::take(&mut rec.cells), core::mem::take(&mut rec.fams));
        for &x in &cells { self.retire(x); }
        for &f in &fams { self.retire_family(f); }
        // The lists' memory stays with the record, for its next scope.
        cells.clear();
        fams.clear();
        let sc = &mut self.g.get_mut().sc;
        let rec = &mut sc.recs[i as usize];
        (rec.cells, rec.fams, rec.children) = (cells, fams, children);
        rec.children.clear();
        sc.free.push(i);
        if ran && self.g.get_mut().depth == 0 && self.g.get_mut().sc.flushing == 0 { self.flush(); }
    }

    /// `retire`, for a cell disposed by other means (a model's slots).
    pub(crate) fn retire_cell(&mut self, x: Id) { self.retire(x) }

    /// Cuts cell `x` from the graph and marks it dead; its value and rule
    /// go at the next `bury`.
    fn retire(&mut self, x: Id) {
        let g = self.g.get_mut();
        let (f, s) = (fam_of(x), slot_of(x));
        // An async cell: off the async lists (a held answer of its never
        // commits into the slot's next cell).
        #[cfg(feature = "std")]
        if g.fams[f as usize].kind == Kind::Async { let loading = g.fams[f as usize].marks.get(crate::tasks::LOADING, s); g.tasks.forget(x, loading); }
        // Its sources no longer reach it (inputs and state have none).
        let mut k = 0;
        while (s as usize) < g.fams[f as usize].sources.len() && let Some(&src) = Self::sources_in(&g.fams, x).get(k) {
            Self::unsubscribe(&mut g.fams, src, x);
            k += 1;
        }
        let fam = &mut g.fams[f as usize];
        if let Some(w) = fam.sources.0.get_mut(s as usize) {
            if *w != NONE && *w & OVER != 0 {
                let i = (*w & !OVER) as usize;
                fam.sources_over[i].clear();
                fam.sources_free.push(i as u32);
            }
            *w = NONE;
        }
        // Its readers (they keep it among their sources: they drop it when
        // they run again, or panic if they read it).
        let w = &mut fam.readers[s as usize];
        if *w != NONE && *w & OVER != 0 {
            let i = (*w & !OVER) as usize;
            fam.readers_over[i].clear();
            fam.readers_free.push(i as u32);
        }
        *w = NONE;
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
        g.sc.graveyard.push((x, present));
    }

    /// Cuts family `f` (a `family`, a `keyed`, a sum) from the graph; it is
    /// emptied at the next `bury`.
    fn retire_family(&mut self, f: u32) {
        let g = self.g.get_mut();
        let slots = g.fams[f as usize].readers.len() as u32;
        if g.fams[f as usize].kind != Kind::Keyed {
            for s in 0..slots {
                let x = id(f, s);
                let mut k = 0;
                while let Some(&src) = Self::sources_in(&g.fams, x).get(k) {
                    Self::unsubscribe(&mut g.fams, src, x);
                    k += 1;
                }
            }
        }
        // Sinks folding a collection: off its list.
        for fam in g.fams.0.iter_mut() { fam.notify.retain(|&x| fam_of(x) != f); }
        g.whiches.retain(|&w| w != f);
        // Its proxy reads no member now (their slots go).
        let p = g.fams[f as usize].proxy;
        if p != crate::NO_PROXY {
            let p = id(g.whole, p);
            let pf = &mut g.fams[fam_of(p) as usize];
            let w = &mut pf.sources[slot_of(p) as usize];
            if *w != NONE && *w & OVER != 0 {
                let i = (*w & !OVER) as usize;
                pf.sources_over[i].clear();
                pf.sources_free.push(i as u32);
            }
            *w = NONE;
        }
        let fam = &mut g.fams[f as usize];
        let present = fam.marks.plane(PRESENT);
        fam.marks.blocks.clear();
        fam.marks.pending_blocks.clear();
        fam.readers.0.clear();
        fam.readers_over.clear();
        fam.readers_free.clear();
        fam.sources.0.clear();
        fam.sources_over.clear();
        fam.sources_free.clear();
        g.sc.graveyard_fams.push((f, present));
        // Emptied: its proxy's readers run again.
        self.family_changed(f);
    }

    /// Drops what disposed cells and families held, once no flush runs (no
    /// closure of theirs is on the stack); their slots are free to reuse.
    pub(crate) fn bury(&mut self) {
        let g = self.g.get_mut();
        let cells = core::mem::take(&mut g.sc.graveyard);
        for &(x, present) in &cells {
            let fam = &mut g.fams[fam_of(x) as usize];
            // SAFETY: the column lives with the graph; the slot is dead.
            unsafe { (*fam.ops).free(slot_of(x), present) };
            // A site family's slots are its row table's to place.
            if !fam.placed { fam.free.push(slot_of(x)); }
        }
        let fams = core::mem::take(&mut g.sc.graveyard_fams);
        for (f, present) in &fams {
            let fam = &mut g.fams[*f as usize];
            // SAFETY: as above; the family is cut from the graph.
            unsafe { (*fam.ops).clear(present) };
            // A sum's one slot, a family's members, a collection's entries:
            // made again as the emptied family is used.
            if matches!(fam.kind, Kind::Sum | Kind::Project) { fam.slot(); fam.marks.set(DIRTY, 0); }
        }
        g.sc.graveyard = cells;
        g.sc.graveyard.clear();
    }

    /// A flush ended: once the outermost has, what was disposed goes.
    pub(crate) fn flushed(&mut self) {
        let sc = &mut self.g.get_mut().sc;
        sc.flushing -= 1;
        if sc.flushing == 0 && !(sc.graveyard.is_empty() && sc.graveyard_fams.is_empty()) { self.bury(); }
    }

    /// The context ends: the root's cleanups run (newest first). Scopes not
    /// disposed run theirs too.
    pub(crate) fn end_root(&mut self) {
        let roots: Vec<u32> = {
            let sc = &self.g.get_mut().sc;
            (0..sc.recs.len() as u32).filter(|&i| sc.recs[i as usize].live && sc.recs[i as usize].parent == ROOT).collect()
        };
        for i in roots.into_iter().rev() { self.end_scope(i); }
        let cleanups = core::mem::take(&mut self.g.get_mut().sc.root_cleanups);
        for c in cleanups.into_iter().rev() { c(self); }
        let sc = &mut self.g.get_mut().sc;
        if sc.flushing == 0 { self.bury(); }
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
pub trait Parent<B: Brand>: Copy {
    #[doc(hidden)]
    fn scope(self) -> Scope<B>;
}
impl<B: Brand> Parent<B> for Scope<B> { fn scope(self) -> Scope<B> { self } }
impl<B: Brand> Parent<B> for Child<B> { fn scope(self) -> Scope<B> { self.0 } }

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
