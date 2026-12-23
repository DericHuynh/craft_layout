//! Async cells: a `derive` whose rule returns a future.
//!
//! ```ignore
//! let user = cx.derive(move |cx| {
//!     let id = cx[user_id];               // tracked, as in any rule
//!     async move {
//!         let u = fetch(id).await;
//!         let p = prefs.get();            // tracked too: read while polled
//!         (u, p)
//!     }
//! });
//! ```
//!
//! - **One `derive`.** What the rule returns picks the cell ([`Value`]): a
//!   value makes a derived cell (no future, no poll: today's code), a
//!   future an async one ([`Async`]). Decided by the compiler.
//! - **Runs.** The rule runs as any (its reads tracked) and makes a future,
//!   polled at once, in place: a future that does not wait answers within
//!   the run. One that waits is kept (in its slot, never moved, so never
//!   boxed) and the cell is loading; its waker queues it, and
//!   [`Cx::poll_ready`] polls the woken ones. A new run drops the future
//!   in flight (cancelling it); a stale waker (of a dropped future) is
//!   ignored.
//! - **Reads in a future.** While the context polls a future, handles read
//!   themselves: `h.get()` (a clone), `h.with(|v| …)` (a look). Each read is
//!   tracked, after an `await` too: the cell's sources are what its rule and
//!   every poll of its future read. If one changes while the future is in
//!   flight, the future is dropped and the rule runs again. Reads return no
//!   reference, so none spans an `await`. A read checks the handle's family,
//!   kind, type and slot against the polling context: a foreign handle
//!   panics or reads a cell of its type, never memory of another type.
//! - **Answers** are kept with the equality cutoff: an equal answer wakes
//!   nothing. The previous answer stays while a new future is in flight
//!   (`cx[h]` reads it, [`Cx::is_pending`] says a newer one is coming).
//! - **No answer yet.** A rule reading an async cell that has never
//!   answered stops (unwinding, as `settle`'s conflicts; the payload is
//!   [`NotReady`]) and stays dirty: it reads it again when next pulled.
//!   An effect whose compute stops waits until an answer lands or a source
//!   changes. A changed source can start a replacement request even if the
//!   first one would never wake. Effects apply only with an answer. Read
//!   at the top level, such a cell panics; [`Cx::latest`] and
//!   [`Cx::try_read`] do not.
//!
//! Every read and write path of code without async cells is unchanged; a
//! run catches unwinding only once the context has an async cell.

use crate::*;
use alloc::sync::Arc;

#[cfg(feature = "std")]
use std::panic::{AssertUnwindSafe, catch_unwind};

// ---------------------------------------------------------------- stops

// Legacy indexing can suspend a rule by unwinding on std. Portable
// computations use explicit readiness via latest()/when_ready().

/// What a run that unwound threw.
#[cfg(feature = "std")]
pub(crate) type Caught = Box<dyn core::any::Any + Send>;
/// What a run that unwound threw: without `std`, nothing unwinds.
#[cfg(not(feature = "std"))]
pub(crate) enum Caught {}

/// Runs `f`, catching an unwind.
#[inline(always)]
pub(crate) fn catch<R>(f: impl FnOnce() -> R) -> Result<R, Caught> {
    #[cfg(feature = "std")]
    {
        let r = catch_unwind(AssertUnwindSafe(f));
        if r.is_err() { crate::trace::caught() }
        r
    }
    #[cfg(not(feature = "std"))]
    { Ok(f()) }
}

/// Unwinds on with what was caught.
pub(crate) fn rethrow(p: Caught) -> ! {
    #[cfg(feature = "std")]
    { crate::trace::rethrow(p) }
    #[cfg(not(feature = "std"))]
    match p {}
}

/// Whether what was caught is a stop ([`NotReady`]).
pub(crate) fn stopped(p: &Caught) -> bool {
    #[cfg(feature = "std")]
    { p.is::<NotReady>() }
    #[cfg(not(feature = "std"))]
    match *p {}
}

/// The payload a rule stops with when it reads an async cell that has not
/// answered yet: caught by its run (which stays dirty), the effect that
/// pulled it (which waits) or [`Cx::try_read`].
pub struct NotReady;

/// A loading async cell: its future is in flight. (The plane only sums use;
/// an async family is never a sum.)
pub(crate) const LOADING: usize = GENERAL;

/// An interrupted pull stays dirty, but a new invalidation must traverse
/// this slot once more to reach a waiting effect. Reuse a spare plane in
/// each family's existing block. Only effects deliver, and they never fold
/// differences or hold a future.
#[inline(always)]
pub(crate) fn suspended(kind: Kind) -> usize {
    if kind == Kind::Effect { GENERAL } else { DELIVER }
}

#[inline(always)]
pub(crate) fn take_suspended(kind: Kind, block: &mut [u64; 8], readers: u64) -> u64 {
    #[cfg(feature = "std")]
    {
        let plane = &mut block[suspended(kind)];
        let retry = *plane & readers;
        *plane &= !retry;
        retry
    }
    #[cfg(not(feature = "std"))]
    { let _ = (kind, block, readers); 0 }
}

// ---------------------------------------------------------------- wakers

/// Coalesce repeated wakes of the same run. FIFO keeps a perpetually ready
/// stream behind other work. Remove membership before polling so that a
/// future waking itself during poll never loses its next turn.
#[derive(Default)]
struct Queue {
    ready: alloc::collections::VecDeque<(Id, u32)>,
    queued: alloc::collections::BTreeSet<(Id, u32)>,
    notify: Option<Arc<dyn Fn() + Send + Sync>>,
}

#[derive(Default)]
pub(crate) struct Wakes(spin::Mutex<Queue>);

impl Wakes {
    fn push(&self, x: Id, run: u32) {
        let notify = {
            let mut q = self.0.lock();
            if !q.queued.insert((x, run)) { return; }
            q.ready.push_back((x, run));
            q.notify.clone()
        };
        if let Some(f) = notify { f(); }
    }

    fn take(&self, into: &mut Vec<(Id, u32)>, limit: usize) {
        let mut q = self.0.lock();
        for _ in 0..limit.min(q.ready.len()) {
            let key = q.ready.pop_front().unwrap();
            q.queued.remove(&key);
            into.push(key);
        }
    }
}

/// One future's waker: queues its cell and run.
#[derive(Clone)]
pub(crate) struct SlotWaker { pub(crate) wakes: Arc<Wakes>, pub(crate) x: Id, pub(crate) run: u32 }

impl alloc::task::Wake for SlotWaker {
    fn wake(self: Arc<Self>) { self.wakes.push(self.x, self.run) }
    fn wake_by_ref(self: &Arc<Self>) { self.wakes.push(self.x, self.run) }
}

/// Lifecycle of an externally driven optional result.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum RequestPhase {
    /// No committed result is available.
    Initial,
    /// Keep existing readers together until the replacement arrives.
    Replacing,
    /// Show the last result while allowing dependent views to update.
    Deferred,
    /// Revalidation of the same key, without a pending transition.
    Refreshing,
    /// The result shown is the one asked for.
    Ready,
}

/// What a held effect waits for (`Tasks::waiting_effects`): no cell.
const HELD: Id = NONE;

pub(crate) struct Tasks {
    requests: BTreeMap<Id, RequestPhase>,
    replacing: BTreeMap<Id,Id>,

    pub(crate) wakes: Arc<Wakes>,
    /// Reuse the wake batch between turns. Taken while polling so that
    /// nested poll_ready calls cannot invalidate the outer batch.
    wake_batch: Vec<(Id, u32)>,
    /// Effects whose compute stopped on a cell with no answer, each with
    /// that cell: looked at again when it answers. With `HELD`: those a
    /// hold keeps, looked at again when one ends.
    waiting_effects: Vec<(Id, Id)>,
    /// Async cells whose future stopped likewise (it read a cell with no
    /// answer): run again when that lands.
    waiting_cells: Vec<(Id, Id)>,
    /// Those an answer reached since: `poll_ready` runs them again.
    retry_cells: Vec<Id>,
    /// A fetch ended, or a cell of a hold went: the next flush commits the
    /// holds with nothing left in flight (`let_go`).
    pub(crate) released: bool,
    /// The held set, for the effects a round finds held one after another
    /// (`waits_held`): nothing runs in between.
    pub(crate) held_now: Option<alloc::collections::BTreeSet<Id>>,
    /// Rules that caught a stop and showed something else (`loading`):
    /// raised when an answer lands (what they wait on stays dirty, so its
    /// answer does not reach them through their sources).
    waiting_rules: Vec<(Id, Id)>,
    /// The async cell with no answer the last stop was for.
    stopped_on: Id,
    /// Places that catch a stop (`try_read`, a flush's effects, polls):
    /// while any, a run passes a stop on; at the top level it panics.
    pub(crate) catching: u32,
    /// Inside `poll_ready`: an answer that lands is the cell's latest (what
    /// rules read), committed (what reads outside rules and effects see)
    /// when its hold has nothing left in flight.
    pub(crate) deferring: u32,
    /// Async cells holding a landed answer not committed yet.
    pub(crate) stashed: Vec<Id>,
    /// Async cells asked again quietly (`reload` outside actions): not
    /// pending, not held; their answer commits as it lands.
    pub(crate) quiet: alloc::collections::BTreeSet<Id>,
    /// Async cells asked again in an action (`reload`, `reset`): held, not
    /// pending (Solid's `refresh` in an action, with no `affects`).
    pub(crate) silent: alloc::collections::BTreeSet<Id>,
    /// Rules running for the first time while a hold is open, and what
    /// they pull (nested): they read committed answers, not landed ones
    /// (no last value of their own, they show the committed state, as
    /// Solid's memos first read in a transition).
    pub(crate) first_runs: u32,
    /// Cells under an open hold whose last value a read outside rules gave
    /// out: it stays in place (a borrow of it may), and so what a rule read
    /// meanwhile finds, until the context is next borrowed mutably to flush
    /// or poll. Each with whether such a rule did.
    pub(crate) lent: BTreeMap<Id, bool>,
    /// Effects that drive resources (start their fetches): never held.
    #[cfg_attr(not(feature = "std"), allow(dead_code))]
    pub(crate) drivers: alloc::collections::BTreeSet<Id>,
    /// Async cells loading (a future in flight).
    pub(crate) loading: u32,
    /// Rules that asked `is_pending` of a cell (reader, cell): such a read
    /// does not hold its reader, and a change of the cell's loading runs it
    /// again.
    pub(crate) probes: alloc::collections::BTreeSet<(Id, Id)>,
}

impl Tasks {
    /// Cell `x` is disposed (its slot will be reused): off every list, and
    /// no longer loading (`was_loading`: it was). A held answer of its is
    /// never committed (its slot may hold another cell by then).
    pub(crate) fn forget(&mut self, x: Id, was_loading: bool) {
        self.requests.remove(&x);
        if self.replacing.remove(&x).is_some() { self.released = true; }
        if was_loading { self.loading -= 1; }
        self.regroup();
        let (stashed, replacing) = (self.stashed.len(), self.replacing.len());
        self.stashed.retain(|&y| y != x);
        self.replacing.retain(|_, k| *k != x);
        // What it held waits for nothing more.
        if was_loading || (self.stashed.len(), self.replacing.len()) != (stashed, replacing) { self.released = true; }
        self.quiet.remove(&x);
        self.silent.remove(&x);
        self.drivers.remove(&x);
        self.lent.remove(&x);
        for list in [&mut self.waiting_effects, &mut self.waiting_cells, &mut self.waiting_rules] {
            list.retain(|w| w.0 != x);
            // Its slot may hold another cell next: what waited for it looks
            // again when a hold ends, or an answer lands.
            for w in list.iter_mut() { if w.1 == x { w.1 = HELD; self.released = true; } }
        }
        self.retry_cells.retain(|&y| y != x);
        self.probes.retain(|p| p.0 != x && p.1 != x);
    }
    /// A cell reads something no more (or ended): what waits on a hold may
    /// be joined to it no longer, and is looked at in the next flush.
    #[inline]
    pub(crate) fn regroup(&mut self) { if !self.stashed.is_empty() || !self.waiting_effects.is_empty() { self.released = true; } }
    /// Cell `x` runs again: what its last run probed is a read as any,
    /// unless this one probes it too.
    #[cold]
    pub(crate) fn forget_probes(&mut self, x: Id) {
        while let Some(&p) = self.probes.range((x, 0)..=(x, Id::MAX)).next() { self.probes.remove(&p); }
    }
    /// Family `f` ends: none of its slots waits or probes (a wake would
    /// look for marks it no longer has).
    pub(crate) fn forget_family(&mut self, f: u32) {
        self.waiting_effects.retain(|w| fam_of(w.0) != f);
        self.waiting_rules.retain(|w| fam_of(w.0) != f);
        self.drivers.retain(|&y| fam_of(y) != f);
        self.lent.retain(|&y, _| fam_of(y) != f);
        self.probes.retain(|p| fam_of(p.0) != f && fam_of(p.1) != f);
    }
    pub(crate) fn new() -> Self { Tasks { requests: BTreeMap::new(), replacing: BTreeMap::new(), wakes: Arc::new(Wakes::default()), wake_batch: Vec::new(), waiting_effects: Vec::new(), waiting_cells: Vec::new(), retry_cells: Vec::new(), released: false, held_now: None, waiting_rules: Vec::new(), stopped_on: NONE, catching: 0, deferring: 0, stashed: Vec::new(), quiet: Default::default(), silent: Default::default(), first_runs: 0, lent: BTreeMap::new(), drivers: Default::default(), loading: 0, probes: Default::default() } }
}

// Async cells are portable. Only thread-local reads during polls need std.
mod cells {
use super::*;
use core::cell::Cell;
use core::future::Future;
use core::pin::Pin;
use core::task::{Context, Poll, Waker};

#[cfg(feature = "std")]
mod tracking {
use super::*;

/// What handles read through while a future is polled.
pub(crate) trait AnyCx {
    fn root(&self) -> u64;
    fn generation(&self, x: Id) -> u32;
    /// Cell `x`, checked to be of `kind` and value type `value`, brought up
    /// to date and read (tracked): its family's column (`Fam::vals`), for
    /// the handle (which knows the type) to find the value in.
    fn read(&self, x: Id, kind: Kind, value: TypeId) -> *const ();
    /// `Cx::depend_on` of cell `x` (checked as `read`).
    fn depend(&self, x: Id, kind: Kind, value: TypeId);
    /// Async cell `x`'s landed answer, if that is what a rule reads (null:
    /// the committed one, in the column).
    fn landed(&self, x: Id) -> *const ();
    /// `Cx::untrack` / `Cx::track` around `f`, for the free functions.
    fn untrack_in(&self, f: &mut dyn FnMut());
    fn track_in(&self, f: &mut dyn FnMut());
}

/// [`Cx::untrack`] in a future: what `f` reads is not a source of the cell
/// polling it. Elsewhere, `f`.
pub fn untrack<R>(f: impl FnOnce() -> R) -> R {
    if POLLING.get().is_none() { return f(); }
    let (mut f, mut r) = (Some(f), None);
    current().untrack_in(&mut || r = Some((f.take().unwrap())()));
    r.unwrap()
}

/// [`Cx::track`] in a future: inside an [`untrack`] block, what `f` reads
/// is a source again. Elsewhere, `f`.
pub fn track<R>(f: impl FnOnce() -> R) -> R {
    if POLLING.get().is_none() { return f(); }
    let (mut f, mut r) = (Some(f), None);
    current().track_in(&mut || r = Some((f.take().unwrap())()));
    r.unwrap()
}

std::thread_local! {
    /// The context polling a future on this thread, if any.
    static POLLING: Cell<Option<core::ptr::NonNull<dyn AnyCx>>> = const { Cell::new(None) };
}

/// Runs `f` with `cx` as the polling context (restoring the outer one).
pub(super) fn polling<R>(cx: &dyn AnyCx, f: impl FnOnce() -> R) -> R {
    // SAFETY: only the lifetime bound changes; the pointer is used only
    // while `f` runs, within `cx`'s borrow.
    let p: core::ptr::NonNull<dyn AnyCx> = unsafe { core::mem::transmute(core::ptr::NonNull::from(cx)) };
    let outer = POLLING.replace(Some(p));
    struct Back(Option<core::ptr::NonNull<dyn AnyCx>>);
    impl Drop for Back { fn drop(&mut self) { POLLING.set(self.0) } }
    let _back = Back(outer);
    f()
}

/// The context polling on this thread.
fn current() -> &'static dyn AnyCx {
    match POLLING.get() {
        // SAFETY: set only while its context polls (`polling`), which
        // outlives the read.
        Some(p) => unsafe { &*p.as_ptr() },
        None => panic!("`get` / `with` read a cell outside a future polled by its context (in a rule, use `cx[h]`)"),
    }
}

impl<M: Mode, B: Brand> AnyCx for Cx<M, B> {
    fn root(&self) -> u64 { self.root_id() }
    fn generation(&self, x: Id) -> u32 { if (fam_of(x) as usize) < self.gr().fams.len() { self.gr().generation(x) } else { u32::MAX } }
    fn landed(&self, x: Id) -> *const () { self.landed_ptr(x) }
    fn untrack_in(&self, f: &mut dyn FnMut()) { self.untrack(|_| f()) }
    fn depend(&self, x: Id, kind: Kind, value: TypeId) {
        let (f, s) = (fam_of(x), slot_of(x));
        // SAFETY: a family's column lives with the graph.
        let ok = self.gr().fams.0.get(f as usize).is_some_and(|fam| fam.kind == kind && unsafe { (*fam.ops).value() } == value && (s as usize) < fam.readers.len());
        if !ok { panic!("a handle read in a future of another context") }
        match kind {
            Kind::Derived => self.refresh(x),
            Kind::Async => { let _ = self.try_read(|cx| cx.refresh(x)); }
            _ => {}
        }
        self.record(x)
    }
    fn track_in(&self, f: &mut dyn FnMut()) { self.track(|_| f()) }
    fn read(&self, x: Id, kind: Kind, value: TypeId) -> *const () {
        let (f, s) = (fam_of(x), slot_of(x));
        let g = self.gr();
        // SAFETY: a family's column lives with the graph.
        let ok = g.fams.0.get(f as usize).is_some_and(|fam| fam.kind == kind && unsafe { (*fam.ops).value() } == value && (s as usize) < fam.readers.len());
        if !ok { panic!("a handle read in a future of another context") }
        if B::SCOPED && kind == Kind::Input && !g.fams[f as usize].marks.get(PRESENT, s) { disposed(); }
        match kind {
            Kind::Input | Kind::State => self.record(x),
            Kind::Derived => self.fetch(x),
            Kind::Async => self.read_async(x),
            _ => unreachable!(),
        }
        self.gr().fams[f as usize].vals
    }
}

macro_rules! reads {
    ($name:ident, $kind:expr, |$cx:ident, $x:ident, $col:ident, $s:ident| $at:expr) => {
        impl<T, B: Brand> $name<T, B> {
            /// A clone of the cell's value, read by a future while its
            /// context polls it (tracked). Elsewhere it panics.
            pub fn get(self) -> T where T: Clone { self.with(T::clone) }
            /// A dependency on the cell, not read (`Cx::depend_on`), by a
            /// future while its context polls it. Elsewhere it panics.
            pub fn depend_on(self) {
                let cx = current();
                B::check(self.stamp, cx.root());
                if let Some(n) = B::generation(self.stamp) && cx.generation(self.id) != n { disposed(); }
                cx.depend(self.id, $kind, type_key::<T>())
            }
            /// `f` of the cell's value, read by a future while its context
            /// polls it (tracked): a look, no clone, nothing kept.
            pub fn with<R>(self, f: impl FnOnce(&T) -> R) -> R {
                let ($cx, $x) = (current(), self.id);
                B::check(self.stamp, $cx.root());
                if let Some(n) = B::generation(self.stamp) && $cx.generation($x) != n { disposed(); }
                let $col = $cx.read($x, $kind, type_key::<T>());
                let $s = slot_of($x);
                // SAFETY: `read` checked the family's kind, value type (`T`'s)
                // and slot; the value lives while `f` runs (no write can).
                f(unsafe { $at })
            }
        }
    };
}
reads!(Input, Kind::Input, |_cx, _x, col, s| (&*(*(col as *const UnsafeCell<Vec<MaybeUninit<T>>>)).get()).get_unchecked(s as usize).assume_init_ref());
reads!(State, Kind::State, |_cx, _x, col, s| (*(*(col as *const UnsafeCell<Packed<T>>)).get()).get(s));
reads!(Derived, Kind::Derived, |_cx, _x, col, s| (*(*(col as *const Chunks<MaybeUninit<T>>)).at(s)).assume_init_ref());
// Its latest answer, as a rule reads it: one landed and not committed (the
// cell's own slot may hold none yet), else the committed.
reads!(Async, Kind::Async, |cx, x, col, s| match cx.landed(x) {
    p if !p.is_null() => &*(p as *const T),
    _ => (*(*(col as *const Chunks<MaybeUninit<T>>)).at(s)).assume_init_ref(),
});

}
#[cfg(feature = "std")]
pub use tracking::{track, untrack};

// ---------------------------------------------------------------- the column

/// An async family: each slot's rule (with what is around it), its future in flight (never moved:
/// the chunks do not move, so polled in place), its run number (to ignore
/// stale wakers), and its last answer.
pub(crate) struct AsyncCol<F, Fut, T, A> { fam: Cell<u32>, rules: Chunks<(F, A)>, futs: Chunks<Option<Fut>>, runs: Chunks<u32>, vals: Chunks<MaybeUninit<T>>, stash: Chunks<Option<T>> }

impl<F, Fut, T, A: Around> AsyncCol<F, Fut, T, A> {
    /// Whether a future is in flight at `at`. Its tag alone is read, by the
    /// place: a `&` to a future that borrows from itself, polled again
    /// after, is an alias it may not have.
    #[inline(always)]
    fn in_flight(&self, at: (usize, usize)) -> bool {
        // SAFETY: the slot was pushed.
        unsafe { matches!(*self.futs.at_in(at), Some(_)) }
    }
    /// Polls the future at `at` of slot `s` (`had`: it holds an answer);
    /// whether the answer changed. A stop unwinds through it, the future
    /// dropped.
    fn poll_at<M: Mode, B: Brand<Around = A>>(&self, cx: &Cx<M, B>, s: u32, at: (usize, usize), had: bool) -> bool where Fut: Future<Output = T>, T: PartialEq {
        let x = id(self.fam.get(), s);
        // SAFETY: slot `s` was made; only the graph's thread touches it.
        let slot = unsafe { &mut *self.futs.at_in(at) };
        let Some(fut) = slot.as_mut() else { return false };
        let run = unsafe { *self.runs.at_in(at) };
        let waker = Waker::from(Arc::new(SlotWaker { wakes: cx.gr().tasks.wakes.clone(), x, run }));
        let mut tcx = Context::from_waker(&waker);
        // SAFETY: the future lives in its slot, which never moves, until it
        // is dropped there (a new run, its answer, a stop, disposal).
        let fut = unsafe { Pin::new_unchecked(fut) };
        let around = unsafe { &(*self.rules.at_in(at)).1 };
        #[cfg(feature = "std")]
        let polled = tracking::polling(cx, || catch(|| B::rule(around, cx, || fut.poll(&mut tcx))));
        #[cfg(not(feature = "std"))]
        let polled = catch(|| B::rule(around, cx, || fut.poll(&mut tcx)));
        match polled {
            Err(p) => {
                *slot = None;
                cx.set_loading(x, false);
                // It never answers what it was asked: nothing waits on it.
                if !stopped(&p) { cx.failed(x); }
                rethrow(p)
            }
            Ok(Poll::Pending) => {
                cx.set_loading(x, true);
                // No answer yet: no value (the run marked it present).
                if had { return false; }
                cx.g().fams[self.fam.get() as usize].marks.clear(PRESENT, s);
                // An answer that landed in the first load, to a question
                // asked no more: never shown (with no answer committed,
                // nothing would hold it).
                let stale = unsafe { &mut *self.stash.at_in(at) }.take().is_some();
                if stale { cx.g().tasks.stashed.retain(|&y| y != x); }
                stale
            }
            Ok(Poll::Ready(v)) => {
                // (Its destructor may panic.)
                let dropped = catch(|| *slot = None);
                cx.set_loading(x, false);
                if let Err(p) = dropped { cx.failed(x); rethrow(p) }
                if cx.defers(x) {
                    // Its hold decides when it shows: latest for now (rules
                    // read it; its readers run again).
                    unsafe { *self.stash.at_in(at) = Some(v) };
                    if !had { cx.g().fams[self.fam.get() as usize].marks.clear(PRESENT, s); }
                    cx.stashed_now(x);
                    return true;
                }
                cx.g().tasks.quiet.remove(&x);
                cx.g().tasks.silent.remove(&x);
                // Rules read the landed answer this replaces: they run
                // again even if the committed one was equal.
                let stale = unsafe { &mut *self.stash.at_in(at) }.take().is_some();
                cx.answered(x);
                keep(cx, unsafe { &mut *self.vals.at_in(at) }, v, had) || stale
            }
        }
    }
}

impl<M: Mode, B: Brand, F: Fn(&Cx<M, B>) -> Fut, Fut: Future<Output = T>, T: PartialEq> Ops<M, B> for AsyncCol<F, Fut, T, B::Around> {
    fn vals(&self) -> *const () { &self.vals as *const _ as *const () }
    #[cfg(feature = "std")]
    fn value(&self) -> TypeId { type_key::<T>() }
    fn run(&self, cx: &Cx<M, B>, s: u32, at: (usize, usize), had: bool, _: bool) -> bool {
        let (rule, around) = unsafe { &*self.rules.at_in(at) };
        let fut = B::rule(around, cx, || rule(cx));
        // The future in flight goes (cancelled); the new one has a new run
        // number, so the old one's waker is stale.
        unsafe {
            *self.futs.at_in(at) = Some(fut);
            *self.runs.at_in(at) = (*self.runs.at_in(at)).wrapping_add(1);
        }
        self.poll_at(cx, s, at, had)
    }
    fn stashed(&self, s: u32) -> *const () {
        match unsafe { &*self.stash.at(s) } { Some(v) => v as *const T as *const (), None => core::ptr::null() }
    }
    fn commit(&self, cx: &Cx<M, B>, s: u32) -> bool {
        let Some(v) = (unsafe { &mut *self.stash.at(s) }).take() else { return false };
        let marks = &mut cx.g().fams[self.fam.get() as usize].marks;
        let had = marks.get(PRESENT, s);
        marks.set(PRESENT, s);
        keep(cx, unsafe { &mut *self.vals.at(s) }, v, had)
    }
    fn current_run(&self, s: u32, run: u32) -> bool {
        // SAFETY: poll_one verified that the slot is live and in bounds.
        let run_is = unsafe { *self.runs.at(s) } == run;
        run_is && self.in_flight(locate(s))
    }
    fn poll(&self, cx: &Cx<M, B>, s: u32, run: u32) -> Option<bool> {
        let at = locate(s);
        if unsafe { *self.runs.at_in(at) } != run || !self.in_flight(at) { return None; }
        let had = cx.gr().fams[self.fam.get() as usize].marks.get(PRESENT, s);
        Some(self.poll_at(cx, s, at, had))
    }
    fn release(&mut self, present: &Plane, dead: &Plane) {
        for s in 0..self.vals.len.get() {
            if present.contains(s) { unsafe { (*self.vals.at(s)).assume_init_drop() } }
            if !dead.contains(s) { unsafe { core::ptr::drop_in_place(self.rules.at(s)); core::ptr::drop_in_place(self.futs.at(s)); core::ptr::drop_in_place(self.stash.at(s)) } }
        }
    }
    fn free(&self, s: u32, present: bool) {
        // SAFETY: slot `s` holds its rule and future slot (its answer when
        // `present`); nothing polls it now.
        unsafe {
            if present { (*self.vals.at(s)).assume_init_drop() }
            core::ptr::drop_in_place(self.rules.at(s));
            core::ptr::drop_in_place(self.futs.at(s));
            *self.stash.at(s) = None;
        }
    }
}

/// A rule's return that is a future: the cell is async.
impl<Fut: Future> Value<Later> for Fut where Fut::Output: PartialEq {
    type Out = Fut::Output;
    type Cell<B: Brand> = Async<Fut::Output, B>;
    fn derive_in<M: Mode, B: Brand, F: Fn(&Cx<M, B>) -> Self + Holds<M> + Outlives<B>>(cx: &mut Cx<M, B>, f: F) -> Async<Fut::Output, B> where Self::Out: Shares<M> + Outlives<B>, Self: Holds<M> + Outlives<B> {
        cx.derive_later(f)
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// An async cell (`derive` of a rule returning a future).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    fn derive_later<Fut: Future<Output = T> + Holds<M> + Outlives<B>, T: PartialEq + Shares<M> + Outlives<B>, F: Fn(&Cx<M, B>) -> Fut + Holds<M> + Outlives<B>>(&mut self, f: F) -> Async<T, B> { self.derive_later_in(f) }

    /// `derive_later`, its bounds checked by the caller.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub(crate) fn derive_later_in<Fut: Future<Output = T>, T: PartialEq, F: Fn(&Cx<M, B>) -> Fut>(&mut self, f: F) -> Async<T, B> {
        self.before_write();
        let fam_id = self.fam_for(Kind::Async, type_key::<F>(), || Box::new(AsyncCol::<F, Fut, T, B::Around> { fam: Cell::new(0), rules: Chunks::new(), futs: Chunks::new(), runs: Chunks::new(), vals: Chunks::new(), stash: Chunks::new() }));
        let g = self.g.get_mut();
        g.has_async = true;
        #[cfg(feature = "std")]
        if g.running == NONE { g.running = OUTA; }
        let fam = &mut g.fams[fam_id as usize];
        // SAFETY: the family's column is `AsyncCol<F, Fut, T, _>` (its key is
        // `F`'s type, which determines `Fut` and `T`).
        let col = unsafe { &*(fam.ops as *const dyn Ops<M, B> as *const AsyncCol<F, Fut, T, B::Around>) };
        col.fam.set(fam_id);
        let s = match fam.free.pop() {
            Some(s) => { col.rules.put(s, (f, Around::here())); col.futs.put(s, None); col.stash.put(s, None); fam.marks.revive(s); s }
            None => { let s = col.rules.push((f, Around::here())); col.futs.push(None); col.runs.push(0); col.vals.push(MaybeUninit::uninit()); col.stash.push(None); fam.slot(); s }
        };
        fam.marks.set(DIRTY, s);
        self.own(id(fam_id, s));
        Async::at(id(fam_id, s), self)
    }
}

} // mod cells
#[cfg(feature = "std")]
pub use cells::{track, untrack};

impl<M: Mode, B: Brand> Cx<M, B> {
    /// Marks async cell `x` loading or not.
    fn set_loading(&self, x: Id, on: bool) {
        let g = self.g();
        let marks = &mut g.fams[fam_of(x) as usize].marks;
        let was = marks.get(LOADING, slot_of(x));
        if on { marks.set(LOADING, slot_of(x)); } else { marks.clear(LOADING, slot_of(x)); }
        if on && !was { g.tasks.loading += 1; } else if !on && was { g.tasks.loading -= 1; g.tasks.released = true; }
        // Its verdict changed: rules that probe it run again.
        if on != was && !g.tasks.probes.is_empty() {
            g.stirred = g.stirred.wrapping_add(1);
            let rs: Vec<Id> = g.tasks.probes.iter().filter(|p| p.1 == x).map(|p| p.0).collect();
            for r in rs {
                let g = self.g();
                if Self::raise(g, fam_of(r), slot_of(r), true) && g.fams[fam_of(r) as usize].readers[slot_of(r) as usize] != NONE { g.work.push(r); }
            }
            self.propagate();
        }
    }

    /// Async cell `x`'s future panicked: no answer comes, so its next one
    /// is asked afresh, and an action does not wait for it.
    #[cold]
    fn failed(&self, x: Id) {
        let g = self.g();
        g.tasks.quiet.remove(&x);
        g.tasks.silent.remove(&x);
        g.acts.gone(x);
        g.tasks.released = true;
    }

    /// Whether async cell `x`'s answer to a new question is under way (in
    /// flight, or landed in an open hold): asking again leaves it held.
    pub(crate) fn asked_anew(&self, x: Id) -> bool {
        let g = self.gr();
        let marks = &g.fams[fam_of(x) as usize].marks;
        marks.get(PRESENT, slot_of(x)) && (marks.get(LOADING, slot_of(x)) && !g.tasks.quiet.contains(&x) || g.tasks.stashed.contains(&x))
    }

    /// Once the effects are delivered: what waited on a fetch that ended
    /// goes on. Holds with nothing in flight commit, the actions waiting on
    /// their answers end (together: what shows an answer never shows it
    /// under the write it replaces), and held effects look again. Whether
    /// there may be more to deliver.
    pub(crate) fn let_go(&mut self) -> bool {
        let g = self.g.get_mut();
        if !g.tasks.released { return false; }
        g.tasks.released = false;
        // (An apply may have read a held cell from outside.)
        self.unlend();
        let g = self.g.get_mut();
        if !g.tasks.stashed.is_empty() { self.commit_ready(); }
        self.landed();
        self.wake_waiting(HELD);
        true
    }

    /// Async cell `x` answered: it holds a value; what waited looks again.
    fn answered(&self, x: Id) {
        let g = self.g();
        g.fams[fam_of(x) as usize].marks.set(PRESENT, slot_of(x));
        // An action waits on it (a reload in it): let go after the poll.
        if g.acts.waits_on_answers() { g.acts.landed.push(x); g.tasks.released = true; }
        // Effects that waited are looked at in the flush; cells that waited
        // run again in `poll_ready`.
        self.wake_waiting(x);
    }

    /// Reads async cell `x` (tracked): brought up to date (a run makes and
    /// polls its future), then its answer, or a stop if it has none.
    pub(crate) fn read_async(&self, x: Id) {
        self.refresh(x);
        self.record(x);
        if !self.gr().fams[fam_of(x) as usize].marks.get(PRESENT, slot_of(x)) && self.latest_ptr(x, true).is_null() { self.not_ready(x) }
    }

    /// Async cell `x`'s landed answer not committed yet, if any (`rules`:
    /// only for a read in a rule: outside rules reads show the committed).
    pub(crate) fn latest_ptr(&self, x: Id, rules: bool) -> *const () {
        let g = self.gr();
        if g.tasks.stashed.is_empty() || (rules && g.running >= OUTA) { return core::ptr::null(); }
        // SAFETY: the column lives with the graph.
        unsafe { (*g.fams[fam_of(x) as usize].ops).stashed(slot_of(x)) }
    }

    /// The landed answer a rule reading async cell `x` sees, if any: none in
    /// a first run under a hold, where there is a committed one.
    pub(crate) fn landed_ptr(&self, x: Id) -> *const () {
        let p = self.latest_ptr(x, true);
        if !p.is_null() && self.gr().tasks.first_runs > 0 && self.gr().fams[fam_of(x) as usize].marks.get(PRESENT, slot_of(x)) { return core::ptr::null(); }
        p
    }

    /// A read of a cell with no answer: in a rule (or under a catch), a stop;
    /// at the top level, a panic.
    #[cold]
    #[cfg_attr(not(feature = "std"), allow(unused_variables))]
    pub(crate) fn not_ready(&self, x: Id) -> ! {
        let g = self.gr();
        if outside(g.running) && g.tasks.catching == 0 {
            panic!("an async cell read before it answered (read it in a rule or an effect, or use `latest`, `is_pending`, `try_read`)")
        }
        #[cfg(feature = "std")]
        if g.running != PAR { self.g().tasks.stopped_on = x; }
        #[cfg(feature = "std")]
        crate::trace::stop(Box::new(NotReady));
        #[cfg(not(feature = "std"))]
        panic!("use latest() or when_ready() before the first async answer")
    }

    /// A run of `x` stopped (unwinding): its frame is taken down, its reads
    /// so far kept (so what it waits for reaches it), and it stays dirty.
    /// At the top level, a stop becomes a panic with a message.
    #[cfg(feature = "std")]
    #[cold]
    pub(crate) fn unwound(&self, x: Id, outer: (Id, usize), start: usize, had: bool, frame: *const crate::cycle::Frame, p: Caught) -> ! {
        let g = self.g();
        (g.running, g.running_from) = outer;
        g.frame = frame;
        let fam = &mut g.fams[fam_of(x) as usize];
        let marks = &mut fam.marks;
        marks.set(suspended(fam.kind), slot_of(x));
        marks.clear(COMPUTING, slot_of(x));
        if !had { marks.clear(PRESENT, slot_of(x)); }
        // A sink folding by differences: those it had taken are gone, some
        // folded. It folds everything again.
        if fam.kind == Kind::Sum { marks.set(GENERAL, slot_of(x)); }
        // (A sink's run by differences read some of what it reads.)
        if self.gr().fams[fam_of(x) as usize].kind == Kind::Sum { self.add_sources(x, start) } else { self.reconcile(x, start) }
        // A stop: the frame that pulled `x` (if a rule) depends on it, so a
        // boundary that catches the stop (`loading`) runs again when `x`
        // can answer.
        if self.gr().running <= crate::inspect::TRACE { self.record(x) }
        let g = self.gr();
        if outside(g.running) && g.tasks.catching == 0 && g.sc.flushing == 0 {
            panic!("an async cell read before it answered (read it in a rule or an effect, or use `latest`, `is_pending`, `try_read`)")
        }
        crate::trace::rethrow(p)
    }

    /// A check may stop inside a previously settled chain. No rule ran
    /// for the ancestors still on the check stack. Arm them as well as
    /// the actual interrupted frames, retaining their equality cutoffs.
    fn stop_checks(g: &mut Graph<M, B>, base: usize) {
        for (x, _) in g.checks.drain(base..) {
            let fam = &mut g.fams[fam_of(x) as usize];
            fam.marks.set(suspended(fam.kind), slot_of(x));
        }
    }

    /// What follows writes the graph (a catch's count, a probe), which
    /// `settle`'s threads only share: a rule on one stops here, to run
    /// alone.
    #[inline(always)]
    fn alone(&self) {
        #[cfg(feature = "std")]
        if self.gr().running == PAR { par::conflict() }
    }

    /// Runs `f`, a stop caught: `None` if what it read has no answer yet.
    pub fn try_read<R>(&self, f: impl FnOnce(&Self) -> R) -> Option<R> {
        self.alone();
        let (checks, reads) = (self.gr().checks.len(), self.gr().reads.len());
        self.g().tasks.catching += 1;
        let r = catch(|| f(self));
        let g = self.g();
        g.tasks.catching -= 1;
        match r {
            Ok(v) => Some(v),
            Err(p) if stopped(&p) => { Self::stop_checks(g, checks); g.reads.truncate(reads); None }
            Err(p) => rethrow(p),
        }
    }

    /// Runs `f`, a stop caught, keeping what it read (a running rule then
    /// depends on the cell with no answer, and runs again when it lands):
    /// `None` if it stopped.
    pub(crate) fn attempt<R>(&self, f: impl FnOnce(&Self) -> R) -> Option<R> {
        self.alone();
        let checks = self.gr().checks.len();
        self.g().tasks.catching += 1;
        let r = catch(|| f(self));
        let g = self.g();
        g.tasks.catching -= 1;
        match r {
            Ok(v) => Some(v),
            Err(p) if stopped(&p) => {
                Self::stop_checks(g, checks);
                let wait = (g.running, g.tasks.stopped_on);
                if g.running < crate::inspect::TRACE && !g.tasks.waiting_rules.contains(&wait) { g.tasks.waiting_rules.push(wait); }
                None
            }
            Err(p) => rethrow(p),
        }
    }

    /// Async cell `h`'s answer, if it has one (its future is started if it
    /// has none in flight; tracked in a rule): never stops.
    pub fn latest<T, H: Under<B>>(&self, h: Async<T, H>) -> Option<&T> {
        let x = h.of(self);
        self.choices_first();
        let _ = self.try_read(|cx| cx.refresh(x));
        self.record(x);
        let p = self.latest_ptr(x, false);
        // SAFETY: a stashed answer is a `T` (the cell's).
        if !p.is_null() { return Some(unsafe { &*(p as *const T) }) }
        self.gr().fams[fam_of(x) as usize].marks.get(PRESENT, slot_of(x)).then(|| self.derived_value(x))
    }

    /// Hold the question's sources, so a previous result can still be
    /// displayed with a live activity indicator while its key stays coherent.
    #[doc(hidden)]
    pub fn replace_request<T,K,H: Under<B>>(&mut self, value: Input<Option<T>,H>, key: Derived<K,H>) {
        let (v,k) = (value.of(self), key.of(self));
        self.g.get_mut().tasks.replacing.insert(v,k);
        self.request_phase(value, RequestPhase::Replacing);
    }

    /// Associate a portable, optional resource input with the same hold
    /// and probe machinery as tracked async cells. Ready needs no entry.
    #[doc(hidden)]
    pub fn request_phase<T, H: Under<B>>(&mut self, value: Input<Option<T>,H>, phase: RequestPhase) {
        let x = value.of(self);
        let t = &mut self.g.get_mut().tasks;
        let old = t.requests.get(&x).copied().unwrap_or(RequestPhase::Ready);
        if old == phase { return; }
        if phase == RequestPhase::Ready { t.requests.remove(&x); }
        else { t.requests.insert(x, phase); }
        if old == RequestPhase::Replacing { t.replacing.remove(&x); }
        if old == RequestPhase::Replacing { self.g.get_mut().tasks.released = true; }
        self.wake_probes();
    }

    fn request_status(&self, x: Id, first: bool) -> bool {
        let g = self.gr();
        let mut seen = alloc::collections::BTreeSet::new();
        let mut stack = alloc::vec![x];
        while let Some(y) = stack.pop() {
            if !seen.insert(y) { continue; }
            if let Some(phase) = g.tasks.requests.get(&y) {
                if !first || *phase == RequestPhase::Initial { return true; }
            }
            let fam = &g.fams[fam_of(y) as usize];
            if fam.kind == Kind::Async && fam.marks.get(LOADING, slot_of(y))
                && (!first || !fam.marks.get(PRESENT,slot_of(y))) { return true; }
            if (slot_of(y) as usize) < fam.sources.len() {
                for &src in Self::sources_of(g, y) {
                    if !g.tasks.probes.contains(&(y, src)) { stack.push(src); }
                }
            }
        }
        false
    }

    /// True while there is no first answer. A same-key reload is fetching only.
    pub fn is_loading<H: Handle<B>>(&self, h: H) -> bool {
        let x = self.handle_id(h);
        self.probe_request(x);
        self.request_status(x, true)
    }

    /// True for any in-flight fetch, including a quiet refresh.
    pub fn is_fetching<H: Handle<B>>(&self, h: H) -> bool {
        let x = self.handle_id(h);
        self.probe_request(x);
        self.request_status(x, false)
    }

    pub(crate) fn reads_initial(&self) -> bool {
        let g = self.gr();
        !g.tasks.requests.is_empty() && g.reads[g.running_from..].iter().any(|&x| self.request_status(x,true))
    }

    fn probe_request(&self, x: Id) {
        self.probe(x);
        if self.gr().fams[fam_of(x) as usize].kind == Kind::Async {
            self.choices_first();
            let _ = self.try_read(|cx| cx.refresh(x));
        }
    }

    fn probe(&self, x: Id) {
        self.alone();
        let r = self.gr().running;
        if r < crate::inspect::TRACE {
            self.record(x);
            let p = &mut self.g().tasks.probes;
            p.insert((r,x));
        }
    }

    /// Whether cell `h` waits on a future: an async cell loading or with no
    /// answer, or a cell whose sources (last read) do, at any depth. A cell's
    /// handle only:
    ///
    /// ```compile_fail
    /// craft_planes::root(|cx| {
    ///     let x = cx.input(1u64);
    ///     let f = cx.family(move |cx, &k: &u64| cx[x] + k);
    ///     let _ = cx.is_pending(f);
    /// });
    /// ```
    pub fn is_pending<H: Handle<B>>(&self, h: H) -> bool {
        let x = self.handle_id(h);
        // In a rule: a probe (it runs again when the verdict may change, and
        // is not held by what it probes).
        self.probe(x);
        // A cell never computed: computed now, for its sources (one with a
        // value keeps it: its last sources tell, and a hold is not broken).
        let fam = &self.gr().fams[fam_of(x) as usize];
        if matches!(fam.kind, Kind::Derived | Kind::Member | Kind::Async) && (slot_of(x) as usize) < fam.readers.len() && !fam.marks.get(PRESENT, slot_of(x)) { let _ = self.attempt(|cx| cx.refresh(x)); }
        // An async cell with no answer at all (not even landed) is loading,
        // which counts as waiting here.
        // Waiting on a first load (an async cell with no answer, at any depth).
        let g = self.gr();
        let mut seen = alloc::collections::BTreeSet::new();
        let mut stack = alloc::vec![x];
        while let Some(y) = stack.pop() {
            if !seen.insert(y) { continue; }
            let fam = &g.fams[fam_of(y) as usize];
            if fam.kind == Kind::Async && !fam.marks.get(PRESENT, slot_of(y)) && self.latest_ptr(y, false).is_null() && !g.tasks.quiet.contains(&y) { return true; }
            if (slot_of(y) as usize) < fam.sources.len() {
                for &src in Self::sources_of(g, y) { if !g.tasks.probes.contains(&(y, src)) { stack.push(src); } }
            }
        }
        self.under(x, true, false)
    }

    /// Raises every rule that probes (`is_pending`): what is pending
    /// changed other than by a cell's loading (`affects`, an action's end).
    pub(crate) fn wake_probes(&self) {
        let rs: Vec<Id> = self.gr().tasks.probes.iter().map(|p| p.0).collect();
        for r in rs {
            let g = self.g();
            if g.fams[fam_of(r) as usize].marks.get(DEAD, slot_of(r)) { continue; }
            if Self::raise(g, fam_of(r), slot_of(r), true) && g.fams[fam_of(r) as usize].readers[slot_of(r) as usize] != NONE { g.work.push(r); }
        }
        self.propagate();
    }

    /// Runs `f`, its reads not held (Solid's `latest` of a plain value): a
    /// rule reading through it renders ahead of a hold (a selection
    /// highlight before the selected item's data lands); it still runs
    /// again when what it read changes.
    pub fn unheld<R>(&self, f: impl FnOnce(&Self) -> R) -> R {
        self.alone();
        let r = self.gr().running;
        let start = self.gr().reads.len();
        let out = f(self);
        if r < crate::inspect::TRACE {
            let g = self.g();
            let new: Vec<Id> = g.reads[start.max(g.running_from)..].to_vec();
            for x in new { g.tasks.probes.insert((r, x)); }
        }
        out
    }

    /// Whether any hold is open: a non-quiet fetch in flight, or an answer
    /// landed and not committed.
    #[inline(always)]
    pub(crate) fn holds_open(&self) -> bool {
        // (Asked for each effect delivered.)
        let g = self.gr();
        // A host's request holds without an async cell (`replace_request`).
        (g.has_async || !g.tasks.replacing.is_empty()) && self.any_hold()
    }

    #[inline(never)]
    fn any_hold(&self) -> bool {
        let g = self.gr();
        let t = &g.tasks;
        if !t.replacing.is_empty() || !t.stashed.is_empty() { return true; }
        // A quiet cell need not be loading (its rule may have stopped).
        let loading = t.loading as usize;
        loading > t.quiet.len() || loading > 0 && loading > t.quiet.iter().filter(|&&x| g.fams[fam_of(x) as usize].marks.get(LOADING, slot_of(x))).count()
    }

    /// The cells a hold covers: async cells in flight (not quiet) or with a
    /// landed answer, and the inputs those read (their writes are held).
    /// `pending`: what is pending instead: the same but for cells asked
    /// silently, and with what actions declared (`affects`).
    fn held_set(&self, pending: bool) -> alloc::collections::BTreeSet<Id> {
        let g = self.gr();
        // A first load (no answer yet) is loading, not a hold: boundaries
        // show it, and what stops on it waits.
        let answered = |x: Id| g.fams[fam_of(x) as usize].marks.get(PRESENT, slot_of(x));
        let mut roots: Vec<Id> = g.tasks.stashed.iter().copied().filter(|&x| answered(x)).collect();
        for (f, fam) in g.fams.0.iter().enumerate() {
            if fam.kind != Kind::Async { continue; }
            for (w, b) in fam.marks.blocks.iter().enumerate() {
                let mut l = b[LOADING] & b[PRESENT];
                while l != 0 { let x = id(f as u32, (w as u32) << 6 | l.trailing_zeros()); l &= l - 1; if !g.tasks.quiet.contains(&x) { roots.push(x); } }
            }
        }
        roots.extend(g.tasks.replacing.values().copied());
        if pending {
            roots.extend(g.tasks.requests.iter().filter_map(|(&x, phase)| {
                matches!(phase, RequestPhase::Replacing | RequestPhase::Deferred).then_some(x)
            }));
        }
        if pending { roots.retain(|x| !g.tasks.silent.contains(x)); }
        let mut set = alloc::collections::BTreeSet::new();
        if pending { set.extend(self.affected()); }
        let mut stack = roots.clone();
        set.extend(roots);
        while let Some(x) = stack.pop() {
            let fam = &g.fams[fam_of(x) as usize];
            if (slot_of(x) as usize) >= fam.sources.len() { continue; }
            for &s in Self::sources_of(g, x) {
                let k = g.fams[fam_of(s) as usize].kind;
                if matches!(k, Kind::Input | Kind::State | Kind::Keyed) { set.insert(s); }
                else if !set.contains(&s) { stack.push(s); }
            }
        }
        set
    }

    /// Every cell [`held`](Self::held) now, found from what is held.
    #[cfg(feature = "std")]
    pub(crate) fn under_holds(&self) -> alloc::collections::BTreeSet<Id> {
        let mut set = self.held_set(false);
        let mut stack: Vec<Id> = set.iter().copied().collect();
        while let Some(x) = stack.pop() {
            for y in self.readers_list(x) {
                if !self.gr().tasks.probes.contains(&(y, x)) && set.insert(y) { stack.push(y); }
            }
        }
        set
    }

    /// Whether cell `x` waits on a hold: what it read (at any depth) is in
    /// flight, landed and not committed, or an input whose write asked a
    /// question still in flight.
    #[cfg_attr(not(feature = "std"), allow(dead_code))]
    pub(crate) fn held(&self, x: Id) -> bool { self.under(x, false, false) }

    /// Whether cell `x` read an input whose write asked a question still
    /// open: with the answer it has, it would show a mix.
    pub(crate) fn mixed(&self, x: Id) -> bool { self.under(x, false, true) }

    /// Whether `x`, about to run, stays as it is (`Tasks::lent`).
    #[cfg(feature = "std")]
    #[cold]
    pub(crate) fn stays(&self, x: Id) -> bool {
        if !self.gr().tasks.lent.contains_key(&x) || !self.held(x) { return false; }
        self.g().tasks.lent.insert(x, true);
        true
    }

    /// No borrow of a lent value is left: the rules that read one are to
    /// look again.
    #[inline]
    pub(crate) fn unlend(&self) {
        if self.gr().tasks.lent.is_empty() { return; }
        for (x, read) in core::mem::take(&mut self.g().tasks.lent) { if read { self.changed(x); } }
    }

    /// Whether cell `x` is held (`pending`: pending): what it read, at any
    /// depth, is in [`held_set`](Self::held_set) (`written`: an input there).
    fn under(&self, x: Id, pending: bool, written: bool) -> bool {
        if !self.holds_open() && !(pending && (self.gr().acts.acts_declared() || !self.gr().tasks.requests.is_empty())) { return false; }
        self.reaches(x, &self.held_set(pending), written)
    }

    /// Whether effect `x`, about to deliver, is held. A round looks at all
    /// that wait: they share one held set, until one runs.
    pub(crate) fn waits_held(&self, x: Id) -> bool {
        if !self.holds_open() { return false; }
        if self.gr().tasks.held_now.is_none() { let held = self.held_set(false); self.g().tasks.held_now = Some(held); }
        self.gr().tasks.held_now.as_ref().is_some_and(|held| self.reaches(x, held, false))
    }

    /// Whether what cell `x` read, at any depth, is in `held` (`written`:
    /// as an input there).
    fn reaches(&self, x: Id, held: &alloc::collections::BTreeSet<Id>, written: bool) -> bool {
        let g = self.gr();
        let mut seen = alloc::collections::BTreeSet::new();
        let mut stack = alloc::vec![x];
        while let Some(y) = stack.pop() {
            if !seen.insert(y) { continue; }
            let fam = &g.fams[fam_of(y) as usize];
            if held.contains(&y) && (!written || matches!(fam.kind, Kind::Input | Kind::State | Kind::Keyed)) { return true; }
            if (slot_of(y) as usize) < fam.sources.len() {
                for &src in Self::sources_of(g, y) { if !g.tasks.probes.contains(&(y, src)) { stack.push(src); } }
            }
        }
        false
    }

    /// An answer landing for async cell `x` waits for its hold (inside
    /// `poll_ready`, and not a quiet ask).
    pub(crate) fn defers(&self, x: Id) -> bool { let t = &self.gr().tasks; t.deferring > 0 && !t.quiet.contains(&x) }

    pub(crate) fn stashed_now(&self, x: Id) {
        let st = &mut self.g().tasks.stashed;
        if !st.contains(&x) { st.push(x); }
        self.g().tasks.released = true;
        // Rules that stopped for want of an answer look again (a question
        // that depends on it asks now, joining its hold).
        self.wake_waiting(x);
    }

    /// What waits for async cell `x`'s answer looks again: the rules that
    /// caught a stop (boundaries, resource drivers), the effects and the
    /// futures that stopped. (`HELD`: the effects a hold keeps.)
    fn wake_waiting(&self, x: Id) {
        fn take(list: &mut Vec<(Id, Id)>, x: Id) -> Vec<Id> {
            let mut out = Vec::new();
            list.retain(|&(y, on)| { if on == x { out.push(y); } on != x });
            out
        }
        let g = self.g();
        for e in take(&mut g.tasks.waiting_effects, x) {
            let fam = &mut g.fams[fam_of(e) as usize];
            if fam.marks.get(DEAD, slot_of(e)) { continue; }
            fam.marks.pend(slot_of(e));
            effect_bits::enqueue_family(&mut fam.queued, &mut g.pending, fam_of(e));
        }
        // Futures run again at the next `poll_ready`.
        let mut cells = take(&mut g.tasks.waiting_cells, x);
        if !cells.is_empty() {
            g.tasks.retry_cells.append(&mut cells);
            // Outside a poll the host is to be told.
            if g.tasks.deferring == 0 {
                let notify = g.tasks.wakes.0.lock().notify.clone();
                if let Some(f) = notify { f(); }
            }
        }
        let rules = take(&mut self.g().tasks.waiting_rules, x);
        if rules.is_empty() { return; }
        for r in rules {
            let g = self.g();
            if g.fams[fam_of(r) as usize].marks.get(DEAD, slot_of(r)) { continue; }
            if Self::raise(g, fam_of(r), slot_of(r), true) && g.fams[fam_of(r) as usize].readers[slot_of(r) as usize] != NONE { g.work.push(r); }
        }
        self.propagate();
    }

    /// Everything downstream of `x` (and `x`).
    fn downstream(&self, x: Id) -> alloc::collections::BTreeSet<Id> {
        let mut set = alloc::collections::BTreeSet::new();
        let mut stack = alloc::vec![x];
        while let Some(y) = stack.pop() { if set.insert(y) { stack.extend(self.readers_list(y)); } }
        set
    }

    /// For each open cell, the next one of its group: those joined by a
    /// chain of meeting downstreams (`usize::MAX`: the last).
    fn groups(open: &[(Id, bool, alloc::collections::BTreeSet<Id>)]) -> Vec<usize> {
        fn root(up: &mut [usize], mut i: usize) -> usize { while up[i] != i { up[i] = up[up[i]]; i = up[i]; } i }
        let mut up: Vec<usize> = (0..open.len()).collect();
        let mut reached = BTreeMap::new();
        for (i, o) in open.iter().enumerate() {
            for &x in &o.2 {
                if let Some(j) = reached.insert(x, i) { let (a, b) = (root(&mut up, i), root(&mut up, j)); up[a] = b; }
            }
        }
        let (mut next, mut last) = (alloc::vec![usize::MAX; open.len()], alloc::vec![usize::MAX; open.len()]);
        for i in 0..open.len() {
            let r = root(&mut up, i);
            if last[r] != usize::MAX { next[last[r]] = i; }
            last[r] = i;
        }
        next
    }

    /// Commits the landed answers whose holds have nothing in flight: holds
    /// read together (a cell downstream of both) merge and reveal as one.
    pub(crate) fn commit_ready(&mut self) {
        loop {
            let stashed = self.gr().tasks.stashed.clone();
            if stashed.is_empty() { return; }
            // The cells of open holds, each with what is downstream of it.
            let mut open: Vec<(Id, bool, alloc::collections::BTreeSet<Id>)> = stashed.iter().map(|&x| (x, false, self.downstream(x))).collect();
            {
                let g = self.gr();
                for (f, fam) in g.fams.0.iter().enumerate() {
                    if fam.kind != Kind::Async { continue; }
                    for (w, b) in fam.marks.blocks.iter().enumerate() {
                        let mut l = b[LOADING];
                        while l != 0 { let x = id(f as u32, (w as u32) << 6 | l.trailing_zeros()); l &= l - 1; if !g.tasks.quiet.contains(&x) { open.push((x, true, alloc::collections::BTreeSet::new())); } }
                    }
                }
            }
            for i in 0..open.len() { if open[i].1 { let d = self.downstream(open[i].0); open[i].2 = d; } }
            // Groups: cells whose downstreams meet; a group with a fetch in
            // flight waits (`src/hold_groups.rs`, verified as shipped).
            let n = open.len();
            // Only the next of each cell's group is paired with it: the same
            // groups as every meeting pair gives, for a table of fetches too.
            let next = Self::groups(&open);
            let pairs = crate::hold_groups::meetings(n, |i, j| next[i] == j);
            let flight: Vec<bool> = open.iter().map(|o| o.1).collect();
            let commits = crate::hold_groups::commits(n, &pairs, &flight);
            let mut done = false;
            for i in 0..n {
                if !commits[i] { continue; }
                let x = open[i].0;
                self.g.get_mut().tasks.stashed.retain(|&y| y != x);
                self.g.get_mut().tasks.silent.remove(&x);
                let ops: *const dyn Ops<M, B> = self.g.get_mut().fams[fam_of(x) as usize].ops;
                // An answer committed: the cell holds a value. (None held: a
                // quiet answer kept it already.)
                // SAFETY: the column lives with the graph.
                if unsafe { (*ops).stashed(slot_of(x)) }.is_null() { continue; }
                let changed = unsafe { (*ops).commit(self, slot_of(x)) };
                self.answered(x);
                if changed { self.changed(x); }
                done = true;
            }
            if !done { return; }
        }
    }
    /// Calls `notify` (from any thread) when a future is woken: to have the
    /// context's thread call [`poll_ready`](Self::poll_ready) (schedule a
    /// frame, a Dioxus update). Set once.
    pub fn on_wake(&mut self, notify: impl Fn() + Send + Sync + 'static) {
        let mut q = self.g.get_mut().tasks.wakes.0.lock();
        assert!(q.notify.is_none(), "a context's on_wake is set once");
        q.notify = Some(Arc::new(notify));
        #[cfg(all(
            debug_assertions,
            any(
                all(feature = "hot-reload", not(target_family = "wasm")),
                all(feature = "auto-reload", target_os = "linux"),
            )
        ))]
        hot::listen(q.notify.as_ref().unwrap());
    }

    /// Whether a bounded drain left work for the next frame.
    pub fn has_ready_tasks(&self) -> bool {
        let t = &self.gr().tasks;
        !t.retry_cells.is_empty() || !t.wakes.0.lock().ready.is_empty()
    }

    /// Polls the futures woken since, then delivers the effects (one
    /// transaction); how many futures were polled. A cell whose sources
    /// changed while its future was in flight runs again (a new future)
    /// instead.
    pub fn poll_ready(&mut self) -> usize { self.poll_ready_budget(1024) }

    /// Poll at most this many queued entries, including stale wakes. The
    /// host is notified again if the budget expires with work remaining.
    pub fn poll_ready_budget(&mut self, mut budget: usize) -> usize {
        self.unlend();
        let mut woken = core::mem::take(&mut self.g.get_mut().tasks.wake_batch);
        let mut polled = 0;
        while budget > 0 {
            woken.clear();
            let t = &mut self.g.get_mut().tasks;
            t.wakes.take(&mut woken, budget);
            budget -= woken.len();
            let n = t.retry_cells.len().min(budget);
            let waiting = t.retry_cells.drain(..n).collect::<Vec<_>>();
            budget -= n;
            if woken.is_empty() && waiting.is_empty() { break; }
            let woken = &woken;
            self.transaction(|cx| {
                // Polling can recursively poll or unwind through user code.
                // Restore the enclosing batch before delivering any answers.
                struct PollFrame<'a, M: Mode, B: Brand> {
                    cx: &'a mut Cx<M, B>,
                    deferring: u32,
                    catching: u32,
                    ready: &'a [(Id, u32)],
                    waiting: &'a [Id],
                }
                impl<M: Mode, B: Brand> Drop for PollFrame<'_, M, B> {
                    fn drop(&mut self) {
                        let t = &mut self.cx.g.get_mut().tasks;
                        t.deferring = self.deferring;
                        t.catching = self.catching;
                        // A panic consumes only the current callback. Retain
                        // subsequent wakes, including any queued concurrently.
                        if !self.ready.is_empty() {
                            let mut q = t.wakes.0.lock();
                            for &key in self.ready.iter().rev() {
                                if q.queued.insert(key) { q.ready.push_front(key); }
                            }
                        }
                        if !self.waiting.is_empty() {
                            t.retry_cells.splice(..0, self.waiting.iter().copied());
                        }
                    }
                }
                let t = &mut cx.g.get_mut().tasks;
                let (deferring, catching) = (t.deferring, t.catching);
                t.deferring += 1;
                t.catching += 1;
                let mut frame = PollFrame { cx, deferring, catching, ready: woken, waiting: &waiting };
                while let Some(&(x, run)) = frame.ready.split_off_first() {
                    if frame.cx.poll_one(x, Some(run)) { polled += 1; }
                }
                while let Some(&x) = frame.waiting.split_off_first() {
                    if frame.cx.poll_one(x, None) { polled += 1; }
                }
            });
            // The flush at its end committed the holds with nothing in
            // flight (`let_go`), and delivered what waited on them.
            // A woken future that answered may have woken others (or made
            // cells that waited run): round again until none.
            if !self.has_ready_tasks() { break; }
        }
        woken.clear();
        self.g.get_mut().tasks.wake_batch = woken;
        if budget == 0 && self.has_ready_tasks() {
            let notify = self.gr().tasks.wakes.0.lock().notify.clone();
            if let Some(f) = notify { f(); }
        }
        polled
    }

    /// Polls async cell `x`'s future of run `run` (`None`: runs the cell
    /// again, it waited); whether anything was done.
    fn poll_one(&mut self, x: Id, run: Option<u32>) -> bool {
        // A task's wake.
        if fam_of(x) == crate::actions::TASKS { return run.is_some_and(|r| self.poll_job(slot_of(x), r)); }
        let (f, s) = (fam_of(x), slot_of(x));
        let g = self.g.get_mut();
        let Some(fam) = g.fams.0.get(f as usize) else { return false };
        if fam.kind != Kind::Async || s as usize >= fam.readers.len() { return false; }
        let (b, bit) = (&fam.marks.blocks[(s >> 6) as usize], 1u64 << (s & 63));
        if b[DEAD] & bit != 0 { return false; }
        let stale = b[DIRTY] & bit != 0 || b[CHECK] & bit != 0;
        // It waited, and a read ran it since: its new future is not to be
        // asked again.
        if run.is_none() && !stale { return false; }
        if run.is_none() || stale {
            // A stale wake must not restart the current request, even when
            // a later edit has already marked that request dirty.
            if let Some(r) = run {
                // SAFETY: a live async family owns these operations.
                if !unsafe { &*fam.ops }.current_run(s, r) { return false; }
            }
            // Its sources changed (or it waited): run it again, a new
            // future (the one in flight dropped).
            g.fams[f as usize].marks.dirty(s);
            let r = self.try_read(|cx| cx.refresh(x));
            if r.is_none() { self.cell_waits(x); }
            return true;
        }
        // A poll is a frame of the cell's: what it reads joins its sources.
        let g = self.g.get_mut();
        let start = g.reads.len();
        let old = Self::sources_of(g, x).to_vec();
        g.reads.extend_from_slice(&old);
        let outer = (core::mem::replace(&mut g.running, x), core::mem::replace(&mut g.running_from, start));
        let ops: *const dyn Ops<M, B> = g.fams[f as usize].ops;
        let checks = g.checks.len();
        // SAFETY: the column lives with the graph.
        let r = catch(|| unsafe { (*ops).poll(self, s, run.unwrap()) });
        let g = self.g.get_mut();
        (g.running, g.running_from) = outer;
        if matches!(&r, Err(p) if stopped(p)) { Self::stop_checks(g, checks); }
        else { g.checks.truncate(checks); }
        self.reconcile(x, start);
        match r {
            Ok(None) => false,
            Ok(Some(changed)) => {
                if changed { self.changed(x); }
                true
            }
            Err(p) if stopped(&p) => {
                // Its future read a cell with no answer: dropped; the cell
                // runs again when an answer lands.
                self.g.get_mut().fams[f as usize].marks.dirty(s);
                self.cell_waits(x);
                true
            }
            Err(p) => rethrow(p),
        }
    }

    /// Async cell `x`'s future stopped on a cell with no answer: it waits.
    fn cell_waits(&mut self, x: Id) {
        let t = &mut self.g.get_mut().tasks;
        let wait = (x, t.stopped_on);
        if !t.waiting_cells.contains(&wait) && !t.retry_cells.contains(&x) { t.waiting_cells.push(wait); }
    }

    /// The flush met effect `x`, held (`held`) or whose compute stopped: it
    /// waits.
    pub(crate) fn effect_waits(&self, x: Id, held: bool) {
        let t = &mut self.g().tasks;
        let wait = (x, if held { HELD } else { t.stopped_on });
        if !t.waiting_effects.contains(&wait) { t.waiting_effects.push(wait); }
    }
}

impl<M: Mode, B: Brand, H: Under<B>, T> Index<Async<T, H>> for Cx<M, B> {
    type Output = T;
    /// The cell's answer (the last, while a newer one is in flight). A rule
    /// reading a cell with no answer stops; at the top level it panics.
    #[inline]
    fn index(&self, h: Async<T, H>) -> &T {
        let x = h.of(self);
        self.read_async(x);
        // In a rule: the latest answer (landed, not yet committed), but in
        // a first run under a hold, the committed one if there is one.
        let p = self.landed_ptr(x);
        // SAFETY: a stashed answer is a `T` (the cell's).
        if !p.is_null() { return unsafe { &*(p as *const T) } }
        self.derived_value(x)
    }
}
