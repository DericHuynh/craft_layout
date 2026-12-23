//! Async work beyond cells (`std` feature) includes tasks (a
//! future and what to do with its output), resources (an async cell asking
//! a question, reloaded on demand), boundaries (`loading`, `catch`), and
//! actions with optimistic writes undone when the action ends.
//!
//! Built from what is there: a task's future is woken through the async
//! cells' wake queue (an id outside every family) and polled by
//! `poll_ready`; a resource is an async cell reading a reload counter; an
//! optimistic cell is a writable cell reading an undo counter (an undo
//! makes it compute from its source again). Nothing on the cells' paths.

use super::*;
use crate::tasks::SlotWaker;
use core::future::Future;
use core::pin::Pin;
use core::task::{Context, Poll};
use alloc::sync::Arc;

/// The family number of tasks' wake ids (no family has it).
pub(crate) const TASKS: u32 = u32::MAX - 2;

/// A task's poll: whether it finished (its output delivered).
type Job<M, B> = Pin<Box<dyn PollJob<Cx<M, B>>>>;

trait PollJob<C> {
    fn poll(self: Pin<&mut Self>, cx: &mut C, ctx: &mut Context<'_>) -> bool;
}

// Pin the producer and callback together in the scheduler's one allocation.
struct Producer<P, F>(P, F);
impl<C, P, F: FnMut(Pin<&mut P>, &mut C, &mut Context<'_>) -> bool> PollJob<C> for Producer<P, F> {
    fn poll(self: Pin<&mut Self>, cx: &mut C, ctx: &mut Context<'_>) -> bool {
        // SAFETY: only the producer is structurally pinned. We never move
        // it out, expose an unpinned reference to it, or override Drop.
        unsafe {
            let this = self.get_unchecked_mut();
            (this.1)(Pin::new_unchecked(&mut this.0), cx, ctx)
        }
    }
}

struct JobRec<M: Mode, B: Brand> {
    generation: u32,
    owner: (u32, u32),
    action: Option<(u32, u32)>,
    /// Its producer, and what is around it.
    poll: Option<(Job<M, B>, B::Around)>,
    waker: Arc<SlotWaker>,
}

/// An optimistic write's undo: its entry taken off its cell's overlay.
type Undo<M, B> = Box<dyn FnOnce(&mut Cx<M, B>)>;

/// An action's record: what to undo when it ends, and what keeps it open
/// (its future, and work that joined it).
/// `affects`: the cells it declared it changes (pending until it ends).
struct ActRec<M: Mode, B: Brand> { generation: u32, live: bool, open: u32, undos: Vec<Undo<M, B>>, task: Option<(u32, u32)>, affects: Vec<Id> }

/// The graph's tasks and actions.
pub(crate) struct Acts<M: Mode, B: Brand> {
    jobs: Vec<JobRec<M, B>>,
    jobs_free: Vec<u32>,
    acts: Vec<ActRec<M, B>>,
    acts_free: Vec<u32>,
    /// The action whose `start` or `done` runs.
    current: Option<(u32, u32)>,
    /// Resources' reload counters (what `reset` looks for), each with its
    /// resource's cell.
    reloads: BTreeMap<Id, Id>,
    /// Resources reloaded in an action: their async cell, and the action
    /// (index, generation) they keep open until it answers.
    reload_waits: Vec<(Id, u32, u32)>,
    /// Async cells that answered while some action waited on one.
    pub(crate) landed: Vec<Id>,
    /// Actions whose reloaded cell went (disposed, or its fetch panicked):
    /// they wait for it no more.
    leaving: Vec<(u32, u32)>,
    /// How many cells live actions declared (`affects`).
    declared: usize,
}

impl<M: Mode, B: Brand> Acts<M, B> {
    // A callback may cancel its action and immediately reuse the slot.
    fn current(&self) -> Option<u32> {
        let (index, generation) = self.current?;
        let rec = &self.acts[index as usize];
        (rec.live && rec.generation == generation).then_some(index)
    }

    /// Whether a live action declared what it changes.
    pub(crate) fn acts_declared(&self) -> bool { self.declared != 0 }
    /// Whether an action waits on an answer.
    pub(crate) fn waits_on_answers(&self) -> bool { !self.reload_waits.is_empty() }
    pub(crate) fn new() -> Self { Acts { jobs: Vec::new(), jobs_free: Vec::new(), acts: Vec::new(), acts_free: Vec::new(), current: None, reloads: Default::default(), reload_waits: Vec::new(), landed: Vec::new(), leaving: Vec::new(), declared: 0 } }
    /// Cell `x` will not answer (disposed, or its fetch panicked): the
    /// actions waiting on it leave at the next flush.
    pub(crate) fn gone(&mut self, x: Id) {
        let leaving = &mut self.leaving;
        self.reload_waits.retain(|&(c, i, g)| { if c == x { leaving.push((i, g)); } c != x });
    }
    /// Cell `x` is disposed: its slot may be another cell next, not the
    /// one an action declared (`affects`), nor a resource's counter.
    pub(crate) fn forget(&mut self, x: Id) {
        self.reloads.remove(&x);
        self.undeclare(|y| y == x);
    }
    /// The cells `gone` tells of are not what an action declared any more
    /// (ended, or their places another key's).
    #[inline]
    pub(crate) fn undeclare(&mut self, gone: impl Fn(Id) -> bool) {
        if self.declared == 0 { return; }
        for r in self.acts.iter_mut().filter(|r| r.live) {
            let n = r.affects.len();
            r.affects.retain(|&y| !gone(y));
            self.declared -= n - r.affects.len();
        }
    }
    /// Whether task (`action`: action) `i` of `generation` is still under way.
    pub(crate) fn under_way(&self, action: bool, i: u32, generation: u32) -> bool {
        if action { self.acts[i as usize].live && self.acts[i as usize].generation == generation } else { self.jobs[i as usize].generation == generation }
    }
}

// Forgotten on successful return. During unwinding restore the enclosing
// action and retire only the generations still belonging to this frame.
struct AbortOnPanic<'a, M: Mode, B: Brand> {
    cx: &'a mut Cx<M, B>,
    outer: Option<(u32, u32)>,
    job: Option<(u32, u32)>,
    action: Option<(u32, u32)>,
}

impl<M: Mode, B: Brand> Drop for AbortOnPanic<'_, M, B> {
    fn drop(&mut self) {
        self.cx.g.get_mut().acts.current = self.outer;
        if let Some((i, generation)) = self.job {
            self.cx.drop_job(i, generation);
        }
        if let Some((i, generation)) = self.action {
            let rec = &self.cx.g.get_mut().acts.acts[i as usize];
            if rec.live && rec.generation == generation {
                self.cx.end_action(i, false);
            }
        }
    }
}

/// A task ([`Cx::task`]): to cancel it. A stale one does nothing.
pub struct Task<B: Brand = Dynamic> { index: u32, generation: u32, stamp: B::Stamp }
impl<B: Brand> Clone for Task<B> { fn clone(&self) -> Self { *self } }
impl<B: Brand> Copy for Task<B> {}

/// An action ([`Cx::action`]): to cancel it.
pub struct Action<B: Brand = Dynamic> { index: u32, generation: u32, stamp: B::Stamp }
impl<B: Brand> Clone for Action<B> { fn clone(&self) -> Self { *self } }
impl<B: Brand> Copy for Action<B> {}

/// Work that joined an action ([`Cx::join_action`]).
pub struct Joined { index: u32, generation: u32 }

/// A resource: an async cell answering a question, and its reload counter.
pub struct Resource<T, B: Brand = Dynamic, Stamp = <B as Brand>::Stamp> { cell: Async<T, B, Stamp>, reload: Input<u64, B, Stamp> }
impl<T, B: Brand> Clone for Resource<T, B> { fn clone(&self) -> Self { *self } }
impl<T, B: Brand> Copy for Resource<T, B> {}

impl<'r, 's, 'p, T, A: crate::Around> Resource<T, Fresh<'r, 's, 'p, A>> {
    /// This handle in a scope within its own (as [`Input::within`]).
    pub fn within<'t, 'q>(self) -> Resource<T, Fresh<'r, 't, 'q, A>> where 's: 't { Resource { cell: self.cell.within(), reload: self.reload.within() } }
}

impl<T, B: Brand> Resource<T, B> {
    /// Its async cell (for `latest`, `is_pending`, `depend_on`).
    pub fn cell(self) -> Async<T, B> { self.cell }
}

#[cfg(feature = "diagnostics")]
impl<T, B: Brand, C: Brand> DiagnosticTarget<C> for Resource<T, B> where B: Under<C> {
    fn diagnostic_id<M: Mode>(self, cx: &Cx<M, C>) -> u64 { self.cell.of(cx) }
}

impl<T, B: Brand, C: Brand> Lives<C> for Resource<T, B> where B: Under<C> {
    fn __place(self) -> (C::Stamp, u64) { self.cell.__place() }
}

impl<T, B: Brand, C: Brand> Handle<C> for Resource<T, B> where B: Under<C> {
    fn raw(self) -> u64 { self.cell.id }
    fn __check_root(self, root: u64) { C::check(<B as Under<C>>::restamp(self.cell.stamp), root); }
    fn __owner(self) -> Option<(u64, u32)> { B::generation(self.cell.stamp).map(|n| (self.cell.id, n)) }
}

crate::__lens_place!(write [T, H: Brand] Resource<T, H>);
crate::__lens_place!(write [T, H: Brand] Optimistic<T, H>);

impl<M: Mode, B: Brand, H: Under<B>, T> Index<Resource<T, H>> for Cx<M, B> {
    type Output = T;
    fn index(&self, r: Resource<T, H>) -> &T { &self[r.cell] }
}

/// An optimistic cell: its source, or the newest optimistic write over it
/// (an overlay of writes, each by its owner: an action, or a
/// transaction).
pub struct Optimistic<T, B: Brand = Dynamic, Stamp = <B as Brand>::Stamp> { cell: Derived<T, B, Stamp>, overlay: Input<Vec<(u64, T)>, B, Stamp>, owner: (u32, u32) }
impl<'r, 's, 'p, T, A: crate::Around> Optimistic<T, Fresh<'r, 's, 'p, A>> {
    /// This handle in a scope within its own (as [`Input::within`]).
    pub fn within<'t, 'q>(self) -> Optimistic<T, Fresh<'r, 't, 'q, A>> where 's: 't { Optimistic { cell: self.cell.within(), overlay: self.overlay.within(), owner: self.owner } }
}
impl<T, B: Brand> Clone for Optimistic<T, B> { fn clone(&self) -> Self { *self } }
impl<T, B: Brand> Copy for Optimistic<T, B> {}

impl<M: Mode, B: Brand, H: Under<B>, T> Index<Optimistic<T, H>> for Cx<M, B> {
    type Output = T;
    fn index(&self, o: Optimistic<T, H>) -> &T { &self[o.cell] }
}

#[cfg(feature = "diagnostics")]
impl<T, B: Brand, C: Brand> DiagnosticTarget<C> for Optimistic<T, B> where B: Under<C> {
    fn diagnostic_id<M: Mode>(self, cx: &Cx<M, C>) -> u64 { self.cell.of(cx) }
}

impl<T, B: Brand, C: Brand> Lives<C> for Optimistic<T, B> where B: Under<C> {
    fn __place(self) -> (C::Stamp, u64) { self.cell.__place() }
}

impl<T, B: Brand, C: Brand> Handle<C> for Optimistic<T, B> where B: Under<C> {
    fn raw(self) -> u64 { self.cell.id }
    fn __check_root(self, root: u64) { C::check(<B as Under<C>>::restamp(self.cell.stamp), root); }
    fn __owner(self) -> Option<(u64, u32)> { B::generation(self.cell.stamp).map(|n| (self.cell.id, n)) }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    // ------------------------------------------------------------ tasks

    /// Runs `future` (polled at once, then when woken, by
    /// [`poll_ready`](Self::poll_ready)) and delivers its output as
    /// `done(cx, output)`, in a transaction of its own. Streams, timers
    /// and fetches are compositions: a task whose `done` writes an input
    /// and starts the next task. Disposing its scope cancels a pending
    /// task without calling `done`.
    pub fn task<T, Fut: Future<Output = T> + Holds<M> + Outlives<B>>(&mut self, future: Fut, done: impl FnOnce(&mut Self, T) + Holds<M> + Outlives<B>) -> Task<B> {
        self.task_in(future, done, None)
    }

    /// `task`, its bounds checked by the caller.
    fn task_in<T, Fut: Future<Output = T>>(&mut self, future: Fut, done: impl FnOnce(&mut Self, T), action: Option<(u32, u32)>) -> Task<B> {
        let mut done = Some(done);
        let job = Box::pin(Producer(future, move |fut: Pin<&mut Fut>, cx: &mut Self, ctx: &mut Context<'_>| {
            match fut.poll(ctx) {
                Poll::Ready(v) => { if let Some(d) = done.take() { d(cx, v) } true }
                Poll::Pending => false,
            }
        }));
        // SAFETY: the future and callback satisfy the bounds of task_in.
        unsafe { self.schedule(job, action) }
    }

    /// Deliver every item, one per turn. Wake again after Ready(Some):
    /// streams need not wake between buffered items. Cancellation or
    /// scope disposal drops the producer without invoking completion.
    pub fn subscribe<S: Stream + Holds<M> + Outlives<B>>(
        &mut self, source: S,
        mut item: impl FnMut(&mut Self, S::Item) + Holds<M> + Outlives<B>,
        closed: impl FnOnce(&mut Self) + Holds<M> + Outlives<B>,
    ) -> Task<B> {
        let mut closed = Some(closed);
        let job = Box::pin(Producer(source, move |stream: Pin<&mut S>, cx: &mut Self, ctx: &mut Context<'_>| {
            match stream.poll_next(ctx) {
                Poll::Pending => false,
                Poll::Ready(Some(value)) => {
                    item(cx, value);
                    ctx.waker().wake_by_ref();
                    false
                }
                Poll::Ready(None) => {
                    if let Some(f) = closed.take() { f(cx); }
                    true
                }
            }
        }));
        // SAFETY: subscribe checks Holds and Outlives on all three captures.
        unsafe { self.schedule(job, None) }
    }

    // SAFETY: callers must check Holds and Outlives on every capture.
    unsafe fn schedule(&mut self, job: Pin<Box<dyn PollJob<Self> + '_>>, action: Option<(u32, u32)>) -> Task<B> {
        self.assert_building_live();
        let owner = self.building();
        // SAFETY: it outlives the brand (`Outlives<B>`); only the bound changes.
        let job: Job<M, B> = unsafe { core::mem::transmute::<Pin<Box<dyn PollJob<Self> + '_>>, Job<M, B>>(job) };
        let g = self.g.get_mut();
        let a = &mut g.acts;
        let index = match a.jobs_free.pop() {
            Some(i) => {
                let rec = &mut a.jobs[i as usize];
                // A producer may retain a Waker long after cancellation.
                // Only retag the allocation when we are its sole owner.
                Arc::make_mut(&mut rec.waker).run = rec.generation;
                rec.owner = owner;
                rec.action = action;
                rec.poll = Some((job, Around::here()));
                i
            }
            None => {
                let i = a.jobs.len() as u32;
                let waker = Arc::new(SlotWaker { wakes: g.tasks.wakes.clone(), x: id(TASKS, i), run: 0 });
                a.jobs.push(JobRec { generation: 0, owner, action, poll: Some((job, Around::here())), waker });
                i
            }
        };
        let generation = a.jobs[index as usize].generation;
        let t = Task { index, generation, stamp: B::stamp(self.root_id(), 0) };
        // The first poll can flush an effect that disposes this scope.
        // Register before polling. Actions own their own rollback cleanup.
        if let Some((i, _)) = action {
            self.g.get_mut().acts.acts[i as usize].task = Some((index, generation));
        } else if owner.0 != crate::scope::ROOT {
            self.cancel_with_scope(false, index, generation);
        }
        self.poll_job(index, generation);
        t
    }

    /// Stops a task: its future is dropped (cancelling it), `done` does not
    /// run. A finished task is left alone, as is whatever reuses its slot.
    pub fn cancel(&mut self, task: Task<B>) {
        B::check(task.stamp, self.root_id());
        self.drop_job(task.index, task.generation);
    }

    pub(crate) fn drop_job(&mut self, i: u32, generation: u32) -> bool {
        let a = &mut self.g.get_mut().acts;
        let Some(rec) = a.jobs.get_mut(i as usize) else { return false };
        if rec.generation != generation { return false; }
        rec.generation = rec.generation.wrapping_add(1);
        let job = rec.poll.take();
        a.jobs_free.push(i);
        drop(job);
        true
    }

    /// Polls task `i` of `generation` (a stale wake does nothing): in a
    /// transaction; finished, its slot goes.
    pub(crate) fn poll_job(&mut self, i: u32, generation: u32) -> bool {
        let Some(rec) = self.gr().acts.jobs.get(i as usize) else { return false };
        if rec.generation != generation || rec.poll.is_none() { return false; }
        let owner = rec.owner;
        if !self.owner_live(owner) {
            self.drop_job(i, generation);
            return false;
        }
        // The host may poll a child from the root, or a root from a child.
        // Keep both the callback and the producer's destructor in its owner
        // frame, even if delivery disposes the scope or unwinds.
        self.with_owner(owner, |cx| {
            let a = &mut cx.g.get_mut().acts;
            let rec = &mut a.jobs[i as usize];
            let action = rec.action;
            let outer = a.current;
            let waker = core::task::Waker::from(rec.waker.clone());
            let (mut job, around) = rec.poll.take().unwrap();
            let guard = AbortOnPanic { cx, outer, job: Some((i, generation)), action };
            let mut ctx = Context::from_waker(&waker);
            let finished = around.run(|| guard.cx.transaction(|cx| job.as_mut().poll(cx, &mut ctx)));
            let a = &mut guard.cx.g.get_mut().acts;
            let rec = &mut a.jobs[i as usize];
            if rec.generation == generation {
                if finished {
                    rec.generation = rec.generation.wrapping_add(1);
                    a.jobs_free.push(i);
                } else {
                    rec.poll = Some((job, around));
                }
            }
            core::mem::forget(guard);
        });
        true
    }

    // ------------------------------------------------------------ resources

    /// An async value fetched for the question `source` asks: a new
    /// question (a different value of `source`) fetches again, the newer
    /// fetch cancelling the older; the last answer stays readable while a
    /// new one is in flight ([`is_pending`](Self::is_pending)).
    /// [`reload`](Self::reload) asks the same question again.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn resource<S: PartialEq + Clone + Shares<M> + Outlives<B>, T: PartialEq + Shares<M> + Outlives<B>, Fut: Future<Output = T> + Holds<M> + Outlives<B>>(&mut self, source: impl Fn(&Cx<M, B>) -> S + Holds<M> + Outlives<B>, fetch: impl Fn(S) -> Fut + Holds<M> + Outlives<B>) -> Resource<T, B> {
        let question = self.derive_in(source);
        let reload = self.input_in(0u64);
        let (q, r) = (question.id, reload.id);
        let asked = core::cell::RefCell::new(None::<S>);
        let cell = self.derive_later_in(move |cx| {
            cx.read_counter(r);
            cx.fetch(q);
            let question = cx.derived_value::<S>(q);
            // A new question is held, though a reload of the last one was
            // still in flight.
            let last = asked.replace(Some(question.clone()));
            if last.is_some_and(|last| last != *question) {
                let g = cx.g();
                g.tasks.quiet.remove(&g.running);
                g.tasks.silent.remove(&g.running);
            }
            fetch(question.clone())
        });
        self.g.get_mut().acts.reloads.insert(reload.id, cell.id);
        // It asks at the end of each tick its question changed in: an
        // effect of its own starts the fetch (never held itself).
        let c = cell.id;
        let driver = self.effect_in(move |cx: &Cx<M, B>| { let _ = cx.attempt(|cx| cx.refresh(c)); cx.record(c); }, |_: &mut Cx<M, B>, ()| {});
        self.g.get_mut().tasks.drivers.insert(driver.id);
        // And now: its first question.
        let _ = self.try_read(|cx| cx.refresh(c));
        Resource { cell, reload }
    }

    /// Asks a resource's question again (its last answer stays while the
    /// new one is in flight), quietly: nothing is pending
    /// ([`affects`](Self::affects) says what is). Outside actions nothing
    /// is held: the answer shows as it lands. Inside an action the answer
    /// is held (what reads it shows the last one, effects wait) and the
    /// action stays open until it lands: its optimistic writes go as the
    /// answer shows.
    pub fn reload<T, H: Under<B>>(&mut self, r: Resource<T, H>) {
        self[r.reload] += 1;
        self.choices_first();
        // The new fetch starts now (nothing may read the cell for a while:
        // an optimistic write over it).
        match self.join_action() {
            Some(j) => {
                self.g.get_mut().acts.reload_waits.push((r.cell.id, j.index, j.generation));
                if !self.asked_anew(r.cell.id) { self.g.get_mut().tasks.silent.insert(r.cell.id); }
            }
            None => if !self.asked_anew(r.cell.id) { self.g.get_mut().tasks.quiet.insert(r.cell.id); }
        }
        let _ = self.try_read(|cx| cx.refresh(r.cell.id));
    }

    /// Async cells answered (or went): the actions that waited on them leave.
    pub(crate) fn landed(&mut self) {
        let landed = core::mem::take(&mut self.g.get_mut().acts.landed);
        for x in landed {
            let a = &mut self.g.get_mut().acts;
            let mut done = Vec::new();
            a.reload_waits.retain(|&(c, i, g)| if c == x { done.push((i, g)); false } else { true });
            for (i, g) in done { self.leave(i, g) }
        }
        for (i, g) in core::mem::take(&mut self.g.get_mut().acts.leaving) { self.leave(i, g) }
    }

    /// Reloads every resource cell `h` read, directly or through other
    /// cells: an error boundary's retry.
    pub fn reset<H: Handle<B>>(&mut self, h: H) {
        self.choices_first();
        let mut seen = alloc::collections::BTreeSet::new();
        let mut stack = alloc::vec![self.handle_id(h)];
        let mut found = Vec::new();
        {
            let g = self.gr();
            while let Some(x) = stack.pop() {
                if !seen.insert(x) { continue; }
                if let Some(&c) = g.acts.reloads.get(&x) { found.push((x, c)); continue; }
                let fam = &g.fams[fam_of(x) as usize];
                if (slot_of(x) as usize) < fam.sources.len() { stack.extend_from_slice(Self::sources_of(g, x)); }
            }
        }
        // Quiet: outside actions not held (an error boundary's retry);
        // inside one held, not pending (as `reload`).
        let inside = self.g.get_mut().acts.current().is_some();
        for &(_, c) in &found { if self.asked_anew(c) { continue; } let t = &mut self.g.get_mut().tasks; if inside { t.silent.insert(c); } else { t.quiet.insert(c); } }
        self.transaction(|cx| for &(x, _) in &found { cx.bump(x) });
        // The fetches start now.
        for (_, c) in found { let _ = self.try_read(|cx| cx.refresh(c)); }
    }

    /// The running rule reads input counter `x` (no brand check: the
    /// handle was made here).
    fn read_counter(&self, x: Id) { self.record(x) }

    /// Input counter `x` (a `u64`) plus one: its readers run again.
    fn bump(&mut self, x: Id) {
        let v = unsafe { self.input_mut::<u64>(x) };
        *v = v.wrapping_add(1);
        self.changed(x);
    }

    // ------------------------------------------------------------ boundaries

    /// `content`'s value, or `fallback(error)` when it is an error (a rule
    /// passes one up with `?`). [`reset`](Self::reset) on the boundary
    /// reloads the resources it read, to try again.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn catch<T: PartialEq + Shares<M> + Outlives<B>, E>(&mut self, content: impl Fn(&Cx<M, B>) -> Result<T, E> + Holds<M> + Outlives<B>, fallback: impl Fn(&Cx<M, B>, &E) -> T + Holds<M> + Outlives<B>) -> Derived<T, B> {
        self.derive_in(move |cx| match content(cx) { Ok(v) => v, Err(e) => fallback(cx, &e) })
    }

    /// Explicit readiness for all targets, including panic=abort. Compose
    /// with `latest(cell)?` for each unavailable dependency.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn when_ready<T: PartialEq + Shares<M> + Outlives<B>>(
        &mut self, content: impl Fn(&Self) -> Option<T> + Holds<M> + Outlives<B>,
        fallback: impl Fn(&Self) -> T + Holds<M> + Outlives<B>,
    ) -> Derived<T, B> {
        self.derive_in(move |cx| content(cx).unwrap_or_else(|| fallback(cx)))
    }

    /// A loading boundary: while `content` reads an async value with no
    /// answer yet, the cell shows `fallback` (and is not loading itself, so
    /// effects reading it apply); the answer's arrival shows the content.
    /// (Async cells keep their last answer while a new one is in flight:
    /// once shown, content stays, pending, unless it reads a cell that never
    /// answered.)
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn loading<T: PartialEq + Shares<M> + Outlives<B>>(&mut self, content: impl Fn(&Cx<M, B>) -> T + Holds<M> + Outlives<B>, fallback: impl Fn(&Cx<M, B>) -> T + Holds<M> + Outlives<B>) -> Derived<T, B> {
        self.derive_in(move |cx| match cx.attempt(&content) { Some(v) if !cx.reads_initial() => v, _ => fallback(cx) })
    }

    // ------------------------------------------------------------ actions

    /// A cell showing `source`, which a write in an action
    /// ([`set_optimistic`]) overrides until the action ends: a list
    /// showing an item the user just added before the server has it. Writes of several actions stack: the
    /// newest shows, and an action's end takes off its own.
    ///
    /// [`set_optimistic`]: Self::set_optimistic
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn optimistic<T: PartialEq + Clone + Shares<M> + Outlives<B>>(&mut self, source: impl Fn(&Cx<M, B>) -> T + Holds<M> + Outlives<B>) -> Optimistic<T, B> {
        let overlay = self.input_in(Vec::<(u64, T)>::new());
        let o = overlay.id;
        let cell = self.derive_in(move |cx| {
            cx.read_counter(o);
            // SAFETY: `o` is this cell's overlay, an input of `Vec<(u64, T)>`.
            let ov = unsafe { cx.input_ref::<Vec<(u64, T)>>(o) };
            match ov.last() { Some((_, v)) => v.clone(), None => source(cx) }
        });
        Optimistic { cell, overlay, owner: self.building() }
    }

    /// Shows `value` in `cell` until the running action ends. Only inside
    /// an action (its `start` or `done`): outside one nothing would end it.
    pub fn set_optimistic<T: PartialEq + 'static, H: Under<B>>(&mut self, cell: Optimistic<T, H>, value: T) {
        let o = cell.overlay.of(self);
        let target = cell.owner;
        assert!(self.owner_live(target), "optimistic target has ended");
        let a = &self.g.get_mut().acts;
        let Some(i) = a.current() else { panic!("`set_optimistic` outside an action: nothing would end it (write the source, or run it in `cx.action`)") };
        let owner = 1 + ((i as u64) << 32 | a.acts[i as usize].generation as u64);
        let ov = unsafe { self.input_mut::<Vec<(u64, T)>>(o) };
        ov.retain(|e| e.0 != owner);
        ov.push((owner, value));
        self.changed(o);
        let undo: Box<dyn FnOnce(&mut Self) + '_> = Box::new(move |cx: &mut Self| {
            // A longer-lived action can outlive a target from a child.
            // The overlay may already be retired or its slot reused.
            if !cx.owner_live(target) { return; }
            let ov = unsafe { cx.input_mut::<Vec<(u64, T)>>(o) };
            let n = ov.len();
            ov.retain(|e| e.0 != owner);
            if ov.len() != n { cx.changed(o); }
        });
        // SAFETY: `T: 'static`; only the bound changes (the brand's).
        let undo: Undo<M, B> = unsafe { core::mem::transmute::<Box<dyn FnOnce(&mut Self) + '_>, Undo<M, B>>(undo) };
        self.g.get_mut().acts.acts[i as usize].undos.push(undo);
    }


    /// Runs `start` as an action: optimistic writes in it ([`optimistic`])
    /// show until it ends. Its future runs as a task; when it finishes,
    /// `done` gets its output, and once work that joined it has left
    /// ([`join_action`]), the action ends: its optimistic writes are undone
    /// in the same transaction (the cells show their sources, which `done`
    /// may have written: never back to the old value in between).
    ///
    /// [`optimistic`]: Self::optimistic
    /// [`join_action`]: Self::join_action
    pub fn action<T, Fut: Future<Output = T> + Holds<M> + Outlives<B>>(&mut self, start: impl FnOnce(&mut Self) -> Fut, done: impl FnOnce(&mut Self, T) + Holds<M> + Outlives<B>) -> Action<B> {
        self.assert_building_live();
        let a = &mut self.g.get_mut().acts;
        let index = match a.acts_free.pop() {
            Some(i) => { let r = &mut a.acts[i as usize]; r.live = true; r.open = 1; i }
            None => { a.acts.push(ActRec { generation: 0, live: true, open: 1, undos: Vec::new(), task: None, affects: Vec::new() }); a.acts.len() as u32 - 1 }
        };
        let generation = a.acts[index as usize].generation;
        let action = Action { index, generation, stamp: B::stamp(self.root_id(), 0) };
        // A start callback or its flush may dispose the scope before the
        // producer is scheduled. Install rollback before either can run.
        if self.g.get_mut().sc.building != crate::scope::ROOT {
            self.cancel_with_scope(true, index, generation);
        }
        let key = (index, generation);
        let outer = self.g.get_mut().acts.current.replace(key);
        let guard = AbortOnPanic { cx: self, outer, job: None, action: Some(key) };
        let fut = guard.cx.transaction(start);
        let a = &mut guard.cx.g.get_mut().acts;
        a.current = outer;
        let rec = &a.acts[index as usize];
        let live = rec.live && rec.generation == generation;
        core::mem::forget(guard);
        if live {
            self.task_in(fut, move |cx, v| {
                let outer = cx.g.get_mut().acts.current.replace(key);
                done(cx, v);
                cx.g.get_mut().acts.current = outer;
                cx.leave(index, generation);
            }, Some(key));
        }
        action
    }

    /// Keeps the running action open while other async work it started
    /// runs (a fetch a host library starts): leave with
    /// [`leave_action`](Self::leave_action). Outside actions, `None`.
    pub fn join_action(&mut self) -> Option<Joined> {
        let a = &mut self.g.get_mut().acts;
        let index = a.current()?;
        let rec = &mut a.acts[index as usize];
        rec.open += 1;
        Some(Joined { index, generation: rec.generation })
    }

    /// Work that joined an action is over.
    pub fn leave_action(&mut self, joined: Joined) { self.leave(joined.index, joined.generation) }

    /// Stops an action: its future is dropped and `done` does not run; its
    /// optimistic writes are undone. An action that ended is left alone.
    pub fn cancel_action(&mut self, action: Action<B>) {
        B::check(action.stamp, self.root_id());
        self.cancel_action_at(action.index, action.generation);
    }

    pub(crate) fn cancel_action_at(&mut self, index: u32, generation: u32) {
        let a = &mut self.g.get_mut().acts;
        let Some(rec) = a.acts.get_mut(index as usize) else { return };
        if rec.generation != generation || !rec.live { return; }
        if let Some((i, g)) = rec.task.take() { self.drop_job(i, g); }
        self.end_action(index, true);
    }

    fn leave(&mut self, index: u32, generation: u32) {
        let a = &mut self.g.get_mut().acts;
        let rec = &mut a.acts[index as usize];
        if rec.generation != generation || !rec.live { return; }
        rec.open -= 1;
        if rec.open == 0 { self.end_action(index, true); }
    }

    fn end_action(&mut self, index: u32, deliver: bool) {
        let a = &mut self.g.get_mut().acts;
        let rec = &mut a.acts[index as usize];
        rec.live = false;
        let generation = rec.generation;
        rec.generation = rec.generation.wrapping_add(1);
        rec.task = None;
        let undos = core::mem::take(&mut rec.undos);
        let declared = !rec.affects.is_empty();
        a.declared -= rec.affects.len();
        rec.affects.clear();
        a.acts_free.push(index);
        // Cancelled, it waits on no answer.
        a.reload_waits.retain(|&(_, i, g)| (i, g) != (index, generation));
        // Its writes undone, and what it declared no longer pending, in one
        // transaction.
        let undo = |cx: &mut Self| {
            for u in undos { u(cx) }
            if declared { cx.wake_probes() }
        };
        // Never run user effects while unwinding. Their marks remain
        // pending for the next successful transaction or explicit flush.
        if deliver { self.transaction(undo); } else { undo(self); }
    }

    /// The cells live actions declared they change (`affects`).
    pub(crate) fn affected(&self) -> Vec<Id> { self.gr().acts.acts.iter().filter(|r| r.live).flat_map(|r| r.affects.iter().copied()).collect() }

    /// Declares that the running action changes what cell `h` shows: `h`,
    /// and what reads it, is pending ([`is_pending`](Self::is_pending))
    /// until the action ends (Solid 2.0's `affects`; a `reload` alone is
    /// quiet). Outside an action it panics: nothing would end it.
    pub fn affects<H: Handle<B>>(&mut self, h: H) {
        let x = self.handle_id(h);
        let a = &mut self.g.get_mut().acts;
        let Some(i) = a.current() else { panic!("`affects` outside an action: nothing would end it") };
        a.acts[i as usize].affects.push(x);
        a.declared += 1;
        self.transaction(|cx| cx.wake_probes());
    }
}
