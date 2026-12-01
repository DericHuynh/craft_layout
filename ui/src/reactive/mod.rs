//! Fine-grained reactivity with SolidJS 2.0 semantics, scoped by lifetimes.
//!
//! Every component runs in a [`Scope`]. What it creates — signals, memos,
//! effects, values — lives exactly as long as the scope and is handed out
//! as a plain `&'a` reference: `Copy`, captured by `move` closures for free,
//! never cloned. A handle cannot outlive its scope: that is a borrow error,
//! not a run-time panic.
//!
//! ```ignore
//! fn counter<'a>(cx: Cx<'a>) -> View<'a> {
//!     let count = cx.signal(0);
//!     let double = cx.memo(move || count.get() * 2);
//!     button().on_click(move |_| count.set_with(|n| n + 1))
//!         .child(text(move || format!("{} × 2 = {}", count.get(), double.get())))
//!         .into_view()
//! }
//! ```
//!
//! - Writes are batched. A write is not visible to any read until the next
//!   [`flush`], which the app runs after every event, task wake-up and frame.
//! - Signals and memos skip a write or a result equal to the latest value,
//!   by `PartialEq` (Solid's default `===`); [`Equals`] changes that,
//!   `Equals::Never` notifies on every write (`equals: false`).
//! - [`Scope::effect`] takes two functions: `compute` tracks and returns a
//!   value, `apply` runs untracked with it after every compute of the flush,
//!   and may return a cleanup that runs before the next apply.
//! - Child scopes (`show`, `for_each` rows, ...) are disposed with their
//!   content: their nodes stop, their cleanups run, then their memory goes.
//!
//! Solid throws to signal "not ready" and errors. This runtime does not
//! unwind (wasm aborts on panic): a read of an async value that has not
//! resolved returns a placeholder and marks the running computation not
//! ready, and [`throw`] marks it failed. A binding marked not ready holds the
//! nearest `loading` boundary; a failed one goes to the nearest `errored`
//! boundary. Memos pass both marks on to their readers.
//!
//! A handle cannot outlive its scope, so reading a disposed value does not
//! compile:
//!
//! ```compile_fail
//! use craft_ui::prelude::*;
//! let mut escaped = None;
//! let (_root, ()) = root(|cx| escaped = Some(cx.signal(0)));
//! escaped.unwrap().get();
//! ```
//!
//! nor can a child scope's handle be kept in its parent:
//!
//! ```compile_fail
//! use craft_ui::prelude::*;
//! fn leak<'a>(cx: Cx<'a>) -> View<'a> {
//!     let slot: &std::cell::Cell<Option<&Signal<i32>>> = cx.alloc(std::cell::Cell::new(None));
//!     show(|| true, move |cx| {
//!         slot.set(Some(cx.signal(1)));
//!         column().into_view()
//!     })
//!     .into_view()
//! }
//! ```
//!
//! and the same code with the handle kept where it belongs compiles:
//!
//! ```
//! use craft_ui::prelude::*;
//! fn fine<'a>(cx: Cx<'a>) -> View<'a> {
//!     let outer = cx.signal(0);
//!     show(|| true, move |cx| {
//!         let inner = cx.signal(1);
//!         text(move || (outer.get() + inner.get()).to_string()).into_view()
//!     })
//!     .into_view()
//! }
//! ```
//!
//! ## Memory and the one unsafe boundary
//!
//! The runtime is thread-local, so what a scope stores in it (node code,
//! cleanups, element handlers, tasks) has its lifetime erased. Soundness
//! rests on one order, kept in this module: a scope's nodes are unlinked,
//! its cleanups run (removing its elements and tasks), and only then is its
//! memory freed — after the flush, event dispatch or task poll that is
//! running ends (`Runtime::hold`), and after the element graph has applied
//! every queued command.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
pub(crate) mod attach;
mod async_value;
mod sched;
mod store;
mod task;

pub use async_value::{Action, Optimistic, is_pending, latest, refresh};
pub use store::Store;
pub use task::{now, sleep};
pub(crate) use task::{advance_time, next_timer, poll_tasks, spawn_raw};

use alloc::borrow::Cow;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::any::{Any, TypeId};
use core::cell::{Cell, RefCell};
use core::marker::PhantomData;
use core::ptr::NonNull;
use slotmap::{SecondaryMap, new_key_type};

new_key_type! {
    /// A reactive node: a signal, memo, effect, async value or scope.
    pub struct NodeId;
}

pub(crate) use sched::{Kind, State};

// ---------------------------------------------------------------------------
// Lifetime erasure: the only unsafe code of the runtime.

/// Anything a scope keeps until it is freed.
pub(crate) trait Erased {}
impl<T: ?Sized> Erased for T {}

/// A scope's allocation, freed when this is dropped. Held as the raw
/// pointer `Box::into_raw` gave, never as a `Box`: moving a `Box` asserts
/// it is unique, which would invalidate the references the scope handed
/// out; a raw pointer moves freely.
pub(crate) struct Owned<T: ?Sized>(NonNull<T>);

impl<T: ?Sized> Drop for Owned<T> {
    fn drop(&mut self) {
        // SAFETY: from `Box::into_raw`, freed once, here.
        drop(unsafe { Box::from_raw(self.0.as_ptr()) });
    }
}

/// Keep `value` in an allocation the runtime frees later, and a pointer to
/// it. The caller ties it to a scope: it is dropped before that scope's
/// borrows end (see the module docs).
#[inline]
pub(crate) unsafe fn keep<'a, T: 'a>(value: T) -> (NonNull<T>, Owned<dyn Erased>) {
    let raw: *mut T = Box::into_raw(Box::new(value));
    let erased: *mut (dyn Erased + 'a) = raw;
    // SAFETY: only the trait object's lifetime changes; the caller drops it
    // while the data it borrows is alive.
    let erased = unsafe { core::mem::transmute::<*mut (dyn Erased + 'a), *mut dyn Erased>(erased) };
    // SAFETY: `Box::into_raw` never returns null.
    unsafe { (NonNull::new_unchecked(raw), Owned(NonNull::new_unchecked(erased))) }
}

#[inline]
pub(crate) unsafe fn erase_once<'a>(f: Box<dyn FnOnce() + 'a>) -> Box<dyn FnOnce()> {
    // SAFETY: as `erase`.
    unsafe { core::mem::transmute::<Box<dyn FnOnce() + 'a>, Box<dyn FnOnce()>>(f) }
}

#[inline]
unsafe fn erase_node<'a>(node: NonNull<dyn Node + 'a>) -> NonNull<dyn Node> {
    // SAFETY: as `erase`; the pointer is dereferenced only while the node's
    // record exists, which ends before its scope's memory is freed.
    unsafe { core::mem::transmute::<NonNull<dyn Node + 'a>, NonNull<dyn Node>>(node) }
}

/// A node's code and value, as the runtime calls it.
pub(crate) trait Node {
    /// A signal: move the queued write into the value; whether it changed.
    fn commit(&self) -> bool {
        false
    }
    /// A computation: run it; whether its value changed.
    fn run(&self, _id: NodeId) -> bool {
        false
    }
    /// An effect: the apply phase.
    fn apply(&self, _id: NodeId) {}
    /// The node is disposed: release what its code holds (an effect's last
    /// cleanup).
    fn dispose(&self) {}
    /// The node itself, for internal signals of `'static` types.
    fn as_any(&self) -> Option<&dyn Any> {
        None
    }
}

// ---------------------------------------------------------------------------
// The runtime.

/// How a computation's last run went: whether it read a value that is not
/// ready, and the error it threw or read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub not_ready: bool,
    pub error: Option<String>,
}

impl Outcome {
    pub fn is_ok(&self) -> bool {
        !self.not_ready && self.error.is_none()
    }
}

/// What the runtime keeps beside a node's scheduling record. Taken out of
/// the table before it is dropped, so no user destructor runs under a
/// runtime borrow.
#[derive(Default)]
pub(crate) struct Data {
    /// The node's code and value: in its scope's arena, or in `owned`.
    pub node: Option<NonNull<dyn Node>>,
    /// A node the runtime owns (internal signals): `node` points into it.
    pub owned: Option<Owned<dyn Node>>,
    /// A scope's allocations, freed (last first) after the scope is gone.
    pub arena: Vec<Owned<dyn Erased>>,
    pub cleanups: Vec<Box<dyn FnOnce()>>,
    /// A scope's provided contexts: a type and the value in its arena.
    pub contexts: Vec<(TypeId, NonNull<()>)>,
    /// A scope's tasks, dropped when it is disposed.
    pub tasks: Vec<task::TaskKey>,
    pub fresh: bool,
    // Async values: the request version and the last version that landed.
    pub version: u64,
    pub resolved: u64,
    // The value is a placeholder: an async value before its first landing,
    // or a memo computed from one.
    pub not_ready: bool,
    pub error: Option<String>,
}

/// What a disposed node leaves until it can be freed.
struct Husk {
    arena: Vec<Owned<dyn Erased>>,
    /// Dropped with the husk.
    _owned: Option<Owned<dyn Node>>,
}

impl Drop for Husk {
    fn drop(&mut self) {
        // Later allocations may borrow earlier ones: drop last first.
        while let Some(last) = self.arena.pop() {
            drop(last);
        }
    }
}

/// How often one binding may run in one flush before the rest waits for the
/// next flush, and one effect.
const RENDER_RUNS_PER_FLUSH: u8 = 4;
const EFFECT_RUNS_PER_FLUSH: u8 = 1;
/// How often a computation may be taken from a queue in one flush.
const TAKES_PER_FLUSH: u8 = 8;

type Settled = (NodeId, NonNull<dyn SettledFn>);

/// A callback for the end of the batch, kept in its scope's arena.
trait SettledFn {
    fn call(&self);
}

impl<F: FnOnce()> SettledFn for Cell<Option<F>> {
    fn call(&self) {
        if let Some(f) = self.take() {
            f();
        }
    }
}

#[derive(Default)]
pub(crate) struct Runtime {
    /// The scheduler: ids, states, edges, owners and queues.
    pub(crate) core: RefCell<sched::RuntimeCore>,
    /// Code and values, by node.
    pub(crate) data: RefCell<SecondaryMap<NodeId, Data>>,
    /// Memory of disposed nodes, freed when nothing that may use it runs.
    husks: RefCell<Vec<Husk>>,
    observer: Cell<Option<NodeId>>,
    /// The computation that is running: what a child scope belongs to.
    owner: Cell<Option<NodeId>>,
    settled: RefCell<Vec<Settled>>,
    flushing: Cell<bool>,
    /// Event dispatches, task polls and runtime calls that may use scope
    /// memory: while any runs, freeing waits.
    hold: Cell<u32>,
    /// `with` borrows of values that are open: a flush waits for them.
    reading: Cell<u32>,
    // A flush or scheduler call asked for while the graph was borrowed (or
    // a value was being read), to make once it is free.
    deferred_flush: Cell<bool>,
    deferred_schedule: Cell<bool>,
    // Whether a self-waking computation was reported.
    warned_loop: Cell<bool>,
    /// Computations put off to the next flush, for tests.
    #[cfg(test)]
    deferrals: Cell<u32>,
    scheduler: RefCell<Option<Box<dyn Fn()>>>,
    pub(crate) probes: RefCell<Vec<Vec<NodeId>>>,
    // The outcome of the computation that is running.
    pub(crate) status: RefCell<Outcome>,
}

ui_local! {
    static RT: Runtime = Runtime::default();
}

#[inline]
pub(crate) fn rt<R>(f: impl FnOnce(&Runtime) -> R) -> R {
    RT.with(f)
}

/// Keeps scope memory alive while it lives: freeing waits until the last
/// guard is dropped.
pub(crate) struct Hold(());

impl Hold {
    pub(crate) fn new() -> Self {
        rt(|rt| rt.hold.set(rt.hold.get() + 1));
        Hold(())
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        let free = rt(|rt| {
            rt.hold.set(rt.hold.get() - 1);
            rt.hold.get() == 0
        });
        if free {
            free_husks();
        }
    }
}

/// An open `with` borrow: a flush asked for meanwhile waits for it.
pub(crate) struct Reading(());

impl Reading {
    pub(crate) fn new() -> Self {
        rt(|rt| rt.reading.set(rt.reading.get() + 1));
        Reading(())
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        let flush_now = rt(|rt| {
            rt.reading.set(rt.reading.get() - 1);
            rt.reading.get() == 0 && rt.deferred_flush.get() && !crate::graph::busy()
        });
        if flush_now {
            rt(|rt| rt.deferred_flush.set(false));
            flush();
        }
    }
}

/// Free the memory of disposed nodes, once nothing that may use it runs and
/// the element graph has applied what it was told (its commands may hold
/// borrowed text).
pub(crate) fn free_husks() {
    let ready = rt(|rt| rt.hold.get() == 0 && !rt.flushing.get()) && !crate::graph::busy();
    if !ready {
        return;
    }
    crate::graph::apply_pending();
    let husks = rt(|rt| core::mem::take(&mut *rt.husks.borrow_mut()));
    drop(husks);
}

impl Runtime {
    /// A node in `owner` (a scope or computation), with no code yet.
    pub(crate) fn create(&self, kind: Kind, state: State, owner: Option<NodeId>, aux: Option<NodeId>) -> NodeId {
        let id = self.core.borrow_mut().create(kind, state, owner, aux);
        let replaced = self.data.borrow_mut().insert(id, Data::default());
        drop(replaced);
        id
    }

    pub(crate) fn kind(&self, id: NodeId) -> Option<Kind> {
        self.core.borrow().kind(id)
    }

    pub(crate) fn alive(&self, id: NodeId) -> bool {
        self.core.borrow().contains(id)
    }

    pub(crate) fn set_state(&self, id: NodeId, state: State) {
        self.core.borrow_mut().set_state(id, state);
    }

    /// Run `f` on `id`'s data, if it has any.
    pub(crate) fn with_data<R>(&self, id: NodeId, f: impl FnOnce(&mut Data) -> R) -> Option<R> {
        self.data.borrow_mut().get_mut(id).map(f)
    }

    fn node(&self, id: NodeId) -> Option<NonNull<dyn Node>> {
        self.data.borrow().get(id).and_then(|data| data.node)
    }

    pub(crate) fn track(&self, id: NodeId) {
        if let Some(observer) = self.observer.get() {
            self.core.borrow_mut().track(observer, id);
        }
    }

    pub(crate) fn note_probe(&self, id: NodeId) {
        if let Some(probe) = self.probes.borrow_mut().last_mut()
            && !probe.contains(&id)
        {
            probe.push(id);
        }
    }

    pub(crate) fn mark_not_ready(&self) {
        self.status.borrow_mut().not_ready = true;
    }

    pub(crate) fn mark_error(&self, message: String) {
        let mut status = self.status.borrow_mut();
        if status.error.is_none() {
            status.error = Some(message);
        }
    }

    /// A read of `id`: bring a memo up to date, subscribe the running
    /// computation, and pass on a placeholder's or failure's marks.
    pub(crate) fn read(&self, id: NodeId) {
        // Bring a memo up to date before subscribing, so its recompute does
        // not mark the reader that is running now.
        if matches!(self.kind(id), Some(Kind::Memo | Kind::Async)) {
            self.update_if_necessary(id);
        }
        self.track(id);
        self.note_probe(id);
        let marks = self.with_data(id, |data| (data.not_ready, data.error.clone()));
        if let Some((not_ready, error)) = marks {
            if not_ready {
                self.mark_not_ready();
            }
            if let Some(message) = error {
                self.mark_error(message);
            }
        }
    }

    /// Bring `id` up to date: the core's pull (`sched::Core::step`), running
    /// each computation it hands out with no runtime borrow held.
    /// Whether `id`, taken from a queue, must wait for the next flush: it
    /// has run `limit` times this flush and is sure to run again (a
    /// direct source changed), or it has been taken too often. A node only
    /// asked to check its sources is let through: that rarely runs it.
    fn over_budget(&self, id: NodeId, runs: &alloc::collections::BTreeMap<NodeId, u8>, takes: &mut alloc::collections::BTreeMap<NodeId, u8>, limit: u8) -> bool {
        let taken = takes.entry(id).or_insert(0);
        *taken = taken.saturating_add(1);
        if *taken > TAKES_PER_FLUSH {
            return true;
        }
        runs.get(&id).is_some_and(|&count| count >= limit) && self.core.borrow().state(id) == sched::State::Dirty
    }

    /// Bring `id` up to date, recomputing what it depends on first.
    /// Whether `id` itself ran.
    pub(crate) fn update_if_necessary(&self, id: NodeId) -> bool {
        let mut frames = self.core.borrow().begin(id);
        let mut ran = false;
        loop {
            let next = self.core.borrow_mut().step(&mut frames);
            let Some(next) = next else { break };
            ran |= next == id;
            self.recompute(next);
        }
        ran
    }

    pub(crate) fn recompute(&self, id: NodeId) {
        let Some(node) = self.node(id) else { return };
        // SAFETY: the record exists, so the node's memory is alive.
        if unsafe { node.as_ref() }.run(id) {
            self.changed(id);
        }
    }

    /// `id`'s value changed: its observers are dirty.
    pub(crate) fn changed(&self, id: NodeId) {
        let grew = self.core.borrow_mut().changed(id);
        if grew {
            self.request_flush();
        }
    }

    pub(crate) fn enqueue(&self, id: NodeId, queue: sched::Queue) {
        let grew = self.core.borrow_mut().enqueue(id, queue);
        if grew {
            self.request_flush();
        }
    }

    /// A signal has a queued write: commit it at the next flush.
    pub(crate) fn queue_write(&self, id: NodeId, first: bool) {
        if first && self.alive(id) {
            self.core.borrow_mut().writes.push(id);
        }
        self.request_flush();
    }

    /// Ask the scheduler for a flush. Never while the graph is borrowed:
    /// the scheduler is user code, and may flush at once, which runs
    /// bindings that need the graph. The call waits for `resume_scheduler`.
    pub(crate) fn request_flush(&self) {
        if self.flushing.get() {
            return;
        }
        if crate::graph::busy() {
            self.deferred_schedule.set(true);
            return;
        }
        let scheduler = self.scheduler.borrow();
        if let Some(scheduler) = scheduler.as_ref() {
            scheduler();
        }
    }

    fn commit(&self, id: NodeId) {
        let Some(node) = self.node(id) else { return };
        // SAFETY: as `recompute`.
        if unsafe { node.as_ref() }.commit() {
            self.changed(id);
        }
    }

    /// Run `f` as computation `id`: it re-subscribes to what it reads and
    /// owns the scopes made while it runs. Its previous subscriptions, owned
    /// nodes and cleanups are released first. Returns how the run went.
    pub(crate) fn run_scope<R>(&self, id: NodeId, f: impl FnOnce() -> R) -> (R, Outcome) {
        self.clean(id);
        let observer = self.observer.replace(Some(id));
        let owner = self.owner.replace(Some(id));
        let outer = self.status.replace(Outcome::default());
        let result = f();
        let outcome = self.status.replace(outer);
        self.observer.set(observer);
        self.owner.set(owner);
        (result, outcome)
    }

    /// Release what `id`'s last run made: its subscriptions, everything it
    /// owns (each disposed after what it owns, as the core's post-order
    /// lists them), then its cleanups, last first.
    fn clean(&self, id: NodeId) {
        let order = {
            let mut core = self.core.borrow_mut();
            core.unlink_sources(id);
            core.owned_post_order(id)
        };
        for node in order {
            self.finish(node);
        }
        self.run_cleanups(id);
    }

    fn run_cleanups(&self, id: NodeId) {
        let cleanups = self.with_data(id, |data| core::mem::take(&mut data.cleanups)).unwrap_or_default();
        for cleanup in cleanups.into_iter().rev() {
            cleanup();
        }
    }

    /// Dispose one node whose owned nodes are gone: its cleanups and its
    /// code's own release, then its record. Its memory waits as a husk.
    /// Then its aux node.
    fn finish(&self, id: NodeId) {
        if !self.alive(id) {
            return;
        }
        self.core.borrow_mut().unlink_sources(id);
        self.run_cleanups(id);
        let tasks = self.with_data(id, |data| core::mem::take(&mut data.tasks)).unwrap_or_default();
        task::cancel(tasks);
        if let Some(node) = self.node(id) {
            // SAFETY: as `recompute`.
            unsafe { node.as_ref() }.dispose();
        }
        let aux = self.core.borrow_mut().remove(id);
        let data = self.data.borrow_mut().remove(id);
        if let Some(mut data) = data {
            data.node = None;
            let husk = Husk { arena: core::mem::take(&mut data.arena), _owned: data.owned.take() };
            self.husks.borrow_mut().push(husk);
            drop(data);
        }
        if let Some(aux) = aux {
            self.finish(aux);
        }
    }

    pub(crate) fn dispose(&self, id: NodeId) {
        if !self.alive(id) {
            return;
        }
        self.clean(id);
        self.finish(id);
    }

    pub(crate) fn flush(&self) {
        if self.flushing.replace(true) {
            return;
        }
        // Each computation runs a bounded number of times per flush: one that
        // keeps waking itself (an effect writing what it reads) waits for the
        // next flush instead of hanging this one.
        let mut runs: alloc::collections::BTreeMap<NodeId, u8> = alloc::collections::BTreeMap::new();
        // Times each was taken from a queue: bounds a loop through checks
        // that keep finding work for others but not for it.
        let mut takes: alloc::collections::BTreeMap<NodeId, u8> = alloc::collections::BTreeMap::new();
        let mut deferred: Vec<(NodeId, sched::Queue)> = Vec::new();
        loop {
            let writes = core::mem::take(&mut self.core.borrow_mut().writes);
            for id in &writes {
                self.commit(*id);
            }
            // Bindings run first, in the order they were queued: each runs its
            // compute and applies it at once.
            let render = core::mem::take(&mut self.core.borrow_mut().render);
            for &id in &render {
                self.core.borrow_mut().dequeue(id);
                // Only runs count: a binding queued because a source might
                // have changed, which then finds nothing to do, has not run.
                if self.over_budget(id, &runs, &mut takes, RENDER_RUNS_PER_FLUSH) {
                    deferred.push((id, sched::Queue::Render));
                    continue;
                }
                if self.update_if_necessary(id) {
                    *runs.entry(id).or_insert(0) += 1;
                }
            }
            if !writes.is_empty() || !render.is_empty() {
                continue;
            }
            // User effects: every compute of the batch, then every apply.
            let mut effects = core::mem::take(&mut self.core.borrow_mut().effects);
            effects.retain(|&id| {
                self.core.borrow_mut().dequeue(id);
                if self.over_budget(id, &runs, &mut takes, EFFECT_RUNS_PER_FLUSH) {
                    deferred.push((id, sched::Queue::Effect));
                    false
                } else {
                    true
                }
            });
            if !effects.is_empty() {
                for &id in &effects {
                    if self.update_if_necessary(id) {
                        *runs.entry(id).or_insert(0) += 1;
                    }
                }
                for &id in &effects {
                    self.apply(id);
                }
                continue;
            }
            let settled = core::mem::take(&mut *self.settled.borrow_mut());
            if settled.is_empty() {
                break;
            }
            for (owner, callback) in settled {
                // A disposed scope's callbacks do not run (their memory is
                // freed with the scope).
                if !self.alive(owner) {
                    continue;
                }
                let observer = self.observer.replace(None);
                // SAFETY: the scope is alive, so its arena is.
                unsafe { callback.as_ref() }.call();
                self.observer.set(observer);
            }
        }
        self.flushing.set(false);
        if !deferred.is_empty() {
            #[cfg(test)]
            self.deferrals.set(self.deferrals.get() + deferred.len() as u32);
            if !self.warned_loop.replace(true) {
                crate::log::warn("a computation kept waking itself (an effect writing what it reads?); it continues next frame".into());
            }
            for (id, queue) in deferred {
                self.enqueue(id, queue);
            }
        }
    }

    fn apply(&self, id: NodeId) {
        let fresh = self.with_data(id, |data| core::mem::take(&mut data.fresh)).unwrap_or(false);
        if !fresh {
            return;
        }
        let Some(node) = self.node(id) else { return };
        let observer = self.observer.replace(None);
        let owner = self.owner.replace(Some(id));
        // SAFETY: as `recompute`.
        unsafe { node.as_ref() }.apply(id);
        self.observer.set(observer);
        self.owner.set(owner);
    }

    pub(crate) fn has_work(&self) -> bool {
        let core = self.core.borrow();
        !core.writes.is_empty() || !core.render.is_empty() || !core.effects.is_empty() || !self.settled.borrow().is_empty()
    }

    /// Put `node` in `id`'s record: the node lives in a scope's arena.
    fn attach<'a>(&self, id: NodeId, node: &'a (dyn Node + 'a)) {
        // SAFETY: the node lives in the arena of `id`'s scope, which is
        // freed only after `id`'s record is removed.
        let ptr = unsafe { erase_node(NonNull::from(node)) };
        self.with_data(id, |data| data.node = Some(ptr));
    }
}

/// Apply every queued write and run the computations and effects they
/// reach, until nothing is left. The app calls this after every event; call
/// it directly in tests or wherever code needs a settled point.
pub fn flush() {
    // A flush asked for while the graph is borrowed (by a destructor run
    // under it), or while a value is borrowed by `with`, runs once that ends.
    if crate::graph::busy() || rt(|rt| rt.reading.get() > 0) {
        rt(|rt| rt.deferred_flush.set(true));
        return;
    }
    {
        let _hold = Hold::new();
        rt(|rt| rt.flush());
    }
    free_husks();
}

/// Make the flush and scheduler calls deferred while the graph was
/// borrowed. The graph calls this whenever a borrow ends.
pub(crate) fn resume_scheduler() {
    if crate::graph::busy() {
        return;
    }
    let (flush_now, schedule) = rt(|rt| (rt.reading.get() == 0 && rt.deferred_flush.replace(false), rt.deferred_schedule.replace(false)));
    if flush_now {
        flush();
    }
    if schedule {
        rt(|rt| rt.request_flush());
    }
    free_husks();
}

/// Install the function the runtime calls when a write needs a flush. A
/// windowed backend uses it to schedule one before the next frame. It is
/// the host's, for the program's life.
pub fn set_scheduler(scheduler: Option<Box<dyn Fn()>>) {
    // The old scheduler is dropped after the borrow ends: its destructor is
    // user code.
    let old = rt(|rt| rt.scheduler.replace(scheduler));
    drop(old);
}

pub(crate) fn has_work() -> bool {
    rt(|rt| rt.has_work())
}

/// Mark the running computation failed with `message`, as a JavaScript
/// `throw` does in Solid, and return a placeholder to finish it with. The
/// nearest `errored` boundary shows its fallback.
pub fn throw<T: Default>(message: impl Into<String>) -> T {
    rt(|rt| rt.mark_error(message.into()));
    T::default()
}

/// Run `f` with a fresh outcome and return it with the result, without
/// changing tracking or ownership: whether `f` read a value that is not
/// ready, and what it threw.
pub fn capture<R>(f: impl FnOnce() -> R) -> (R, Outcome) {
    let outer = rt(|rt| rt.status.replace(Outcome::default()));
    let result = f();
    let outcome = rt(|rt| rt.status.replace(outer));
    (result, outcome)
}

/// Read without subscribing the current computation.
pub fn untrack<R>(f: impl FnOnce() -> R) -> R {
    let observer = rt(|rt| rt.observer.replace(None));
    let result = f();
    rt(|rt| rt.observer.set(observer));
    result
}

// ---------------------------------------------------------------------------
// Scopes.

/// Where reactive things live: a component's scope. `'a` is how long it
/// lives; everything made in it is handed out as `&'a`.
///
/// Components take [`Cx<'a>`]. The second lifetime is the parent's: a
/// child scope (`show`, `for_each` rows) is a `Scope<'b, 'a>`, which says
/// `'a` outlives `'b` so the parent's handles can be used inside, and turns
/// into a `Cx<'b>` wherever one is expected. Write `Cx<'a>`; the compiler
/// fills in the rest.
pub struct Scope<'a, 'p> {
    pub(crate) id: NodeId,
    // Invariant in 'a, so a scope's lifetime cannot be stretched or
    // shrunk; covariant in 'p, with 'p: 'a implied by its type.
    _scope: PhantomData<fn(&'a ()) -> &'a ()>,
    _parent: PhantomData<&'a &'p ()>,
}

/// The scope a component receives: `fn row<'a>(cx: Cx<'a>) -> View<'a>`.
pub type Cx<'a> = Scope<'a, 'a>;

impl<'a, 'p> Clone for Scope<'a, 'p> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<'a, 'p> Copy for Scope<'a, 'p> {}

impl<'a, 'p> core::fmt::Debug for Scope<'a, 'p> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Scope({:?})", self.id)
    }
}

/// How a signal or memo decides that a new value is the same as the old,
/// which notifies nobody. Signals and memos compare with `PartialEq` by
/// default, as Solid compares with `===`.
pub enum Equals<T: ?Sized> {
    /// Every write notifies (Solid's `equals: false`).
    Never,
    /// Equal when this says so.
    By(fn(&T, &T) -> bool),
}

impl<T: ?Sized> Clone for Equals<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: ?Sized> Copy for Equals<T> {}

impl<T: PartialEq + ?Sized> Equals<T> {
    /// `PartialEq`, the default.
    pub fn partial_eq() -> Self {
        Equals::By(|a, b| a == b)
    }
}

impl<T: ?Sized> Equals<T> {
    fn same(&self, a: &T, b: &T) -> bool {
        match self {
            Equals::Never => false,
            Equals::By(eq) => eq(a, b),
        }
    }
}

/// A scope's id for the runtime, to make child scopes and put things in.
/// Crate code that mounts views uses it where a typed scope cannot be named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RawScope(pub(crate) NodeId);

impl RawScope {
    /// A new scope under the running computation (or `parent`).
    pub(crate) fn new(parent: Option<NodeId>) -> Self {
        RawScope(rt(|rt| {
            let parent = parent.or_else(|| rt.owner.get());
            rt.create(Kind::Owner, State::Clean, parent, None)
        }))
    }

    /// A new scope under the computation that is running now.
    pub(crate) fn child() -> Self {
        Self::new(None)
    }

    /// A root scope, owned by nothing.
    pub(crate) fn root() -> Self {
        RawScope(rt(|rt| rt.create(Kind::Owner, State::Clean, None, None)))
    }

    /// A new root scope, built by `make`, disposed through the returned
    /// handle. `make` is generic over the scope's lifetime, so nothing it
    /// builds in the scope escapes it.
    pub(crate) fn root_with(make: impl for<'r> FnOnce(Cx<'r>)) -> Self {
        let raw = RawScope::root();
        // SAFETY: `make` can keep nothing of the scope past the call, and
        // the scope's memory lasts until it is disposed.
        make(unsafe { raw.typed() });
        raw
    }

    /// Dispose the scope and everything in it, then free its memory once
    /// nothing that may use it runs.
    pub(crate) fn dispose(self) {
        rt(|rt| rt.dispose(self.0));
        free_husks();
    }

    pub(crate) fn alive(self) -> bool {
        rt(|rt| rt.alive(self.0))
    }

    /// Run `f` with this scope as a typed one.
    ///
    /// # Safety
    /// What `f` makes lives in this scope: the caller makes sure every
    /// borrow captured in it outlives the scope (the scope is a child of
    /// where that borrowed data lives).
    pub(crate) unsafe fn typed<'a>(self) -> Cx<'a> {
        Scope { id: self.0, _scope: PhantomData, _parent: PhantomData }
    }

    /// This scope as a child scope of a `'p`-lived parent.
    ///
    /// # Safety
    /// As [`RawScope::typed`], and the scope lives no longer than `'p`.
    pub(crate) unsafe fn typed_child<'a, 'p>(self) -> Scope<'a, 'p> {
        Scope { id: self.0, _scope: PhantomData, _parent: PhantomData }
    }

    /// Keep `value` until the scope is freed; `None` when the scope is gone
    /// (the value is dropped at once).
    ///
    /// # Safety
    /// As [`RawScope::typed`]: `value`'s borrows outlive the scope.
    pub(crate) unsafe fn alloc_raw<T>(self, value: T) -> NonNull<T> {
        // SAFETY: the caller's contract.
        let (ptr, erased) = unsafe { keep(value) };
        let kept = rt(|rt| {
            let mut erased = Some(erased);
            rt.with_data(self.0, |data| data.arena.extend(erased.take()));
            erased
        });
        if let Some(orphan) = kept {
            // The scope is gone: keep the value for the program's life
            // instead of leaving a dangling reference.
            core::mem::forget(orphan);
        }
        ptr
    }

    /// Run `f` when the scope is disposed.
    ///
    /// # Safety
    /// As [`RawScope::typed`].
    pub(crate) unsafe fn on_cleanup(self, f: impl FnOnce()) {
        let boxed: Box<dyn FnOnce() + '_> = Box::new(f);
        // SAFETY: the caller's contract: run (and dropped) at disposal,
        // before the scope's borrows end.
        let erased = unsafe { erase_once(boxed) };
        let unowned = rt(|rt| {
            let mut erased = Some(erased);
            rt.with_data(self.0, |data| data.cleanups.extend(erased.take()));
            erased
        });
        // The scope is already gone: run it now.
        if let Some(cleanup) = unowned {
            cleanup();
        }
    }
}

impl<'a, 'p> Scope<'a, 'p> {
    pub(crate) fn raw(self) -> RawScope {
        RawScope(self.id)
    }

    /// This scope as a child of `outer`'s parent: for a component that hands
    /// its own child scope (from `show`, `for_each`, ..) to content built for
    /// the component's caller. The types prove `'q: 'p: 'a`.
    pub fn nest<'q>(self, _outer: Scope<'p, 'q>) -> Scope<'a, 'q> {
        Scope { id: self.id, _scope: PhantomData, _parent: PhantomData }
    }

    /// A child scope disposed through the returned handle (or with this
    /// scope), built by `make`. `make` is generic over the child's
    /// lifetime, so nothing it builds in the child escapes the child.
    pub(crate) fn detached(self, make: impl for<'r> FnOnce(Scope<'r, 'a>)) -> RawScope {
        let raw = RawScope::new(Some(self.id));
        // SAFETY: as `Scope::child`: `raw` is this scope's child, so within
        // 'a, and `make` can keep nothing of it.
        make(unsafe { raw.typed_child() });
        raw
    }

    /// A child scope that lives exactly as long as this one: it is
    /// disposed only with it (disposal finishes owned scopes first). For
    /// giving part of a subtree its own context.
    pub(crate) fn sub(self) -> Scope<'a, 'p> {
        let child = RawScope::new(Some(self.id));
        Scope { id: child.0, _scope: PhantomData, _parent: PhantomData }
    }

    /// A child scope disposed on demand (or with this scope), built by
    /// `make`, which returns a value kept in the child (`V`, which borrows
    /// only what outlives this scope) and anything else that borrows nothing
    /// of the child. The handle reaches the value with [`Child::with`] while
    /// the child lives.
    pub(crate) fn child<V: 'a, R>(self, make: impl for<'r> FnOnce(Scope<'r, 'a>) -> (&'r V, R)) -> (Child<'a, V>, R) {
        let raw = RawScope::new(Some(self.id));
        // SAFETY: `raw` is this scope's child, freed no later than it, so
        // within 'a. `make` is generic over the child's lifetime: what it
        // builds in the child stays in the child, except the value, which
        // only `Child::with` hands out, for one call, while the child lives.
        let (value, rest) = with_owner(raw, || make(unsafe { raw.typed_child() }));
        (Child { raw, value: NonNull::from(value), _scope: PhantomData }, rest)
    }

    /// Two read-only signals made together in this scope (as one
    /// allocation): what a list row receives as its item and index.
    pub(crate) fn read_signals<T: PartialEq + 'a, U: PartialEq + 'a>(self, a: T, b: U) -> &'a (ReadSignal<T>, ReadSignal<U>) {
        let first = rt(|rt| rt.create(Kind::Signal, State::Clean, Some(self.id), None));
        let second = rt(|rt| rt.create(Kind::Signal, State::Clean, Some(self.id), None));
        let pair = self.alloc((ReadSignal(Signal::new(first, a, Equals::partial_eq())), ReadSignal(Signal::new(second, b, Equals::partial_eq()))));
        rt(|rt| {
            rt.attach(first, &pair.0);
            rt.attach(second, &pair.1);
        });
        pair
    }

    /// This scope with a longer-lived parent: any `'q` that outlives the
    /// scope. The parent lifetime is only that bound, so widening it changes
    /// nothing the scope promises.
    pub(crate) fn reparent<'q>(self) -> Scope<'a, 'q>
    where
        'q: 'a,
    {
        Scope { id: self.id, _scope: PhantomData, _parent: PhantomData }
    }

    /// `text` for the graph, which keeps it while the element showing it
    /// lives. The element belongs to this scope and is removed before the
    /// scope ends, so text that outlives the scope can be kept borrowed.
    pub(crate) fn text(self, text: Cow<'a, str>) -> crate::graph::ElementText {
        attach::ElementText::erase(text)
    }

    /// An element's handlers, kept in this scope and attached to an
    /// element it mounts (see the `attach` module).
    pub(crate) fn attach_handlers(self, handlers: crate::events::Handlers<'a>) -> attach::Attached<crate::events::Handlers<'static>> {
        // Only the lifetime changes.
        attach::Attached::new(NonNull::from(self.alloc(handlers)).cast())
    }

    /// An overlay's dismiss callback, kept in this scope and attached to an
    /// element it mounts.
    pub(crate) fn attach_dismiss(self, dismiss: Box<dyn Fn() + 'a>) -> attach::Attached<Box<dyn Fn()>> {
        // Only the lifetime changes.
        attach::Attached::new(NonNull::from(self.alloc(dismiss)).cast())
    }

    /// Keep `value` for as long as the scope lives, by reference: any value
    /// (a callback, a buffer, a component's props) shared by several
    /// closures without `Rc` or cloning.
    pub fn alloc<T: 'a>(self, value: T) -> &'a T {
        // SAFETY: `T: 'a`, and the scope lives for exactly 'a.
        unsafe { self.raw().alloc_raw(value).as_ref() }
    }

    pub(crate) fn make_node<N: Node + 'a>(self, id: NodeId, node: N) -> &'a N {
        let node = self.alloc(node);
        rt(|rt| rt.attach(id, node));
        node
    }

    /// A signal holding `value`. A write of a value equal to the latest one
    /// notifies nobody.
    pub fn signal<T: PartialEq + 'a>(self, value: T) -> &'a Signal<T> {
        self.signal_with(value, Equals::partial_eq())
    }

    /// A signal with its own equality: `Equals::Never` for values that are
    /// not `PartialEq`, or to notify on every write.
    pub fn signal_with<T: 'a>(self, value: T, equals: Equals<T>) -> &'a Signal<T> {
        let id = rt(|rt| rt.create(Kind::Signal, State::Clean, Some(self.id), None));
        self.make_node(id, Signal::new(id, value, equals))
    }

    /// A signal made already inside a wrapper (`ReadSignal`, `NodeRef`), so
    /// no reference has to be cast to the wrapper's type.
    pub(crate) fn signal_as<T: 'a, W: Node + 'a>(self, value: T, equals: Equals<T>, wrap: impl FnOnce(Signal<T>) -> W) -> &'a W {
        let id = rt(|rt| rt.create(Kind::Signal, State::Clean, Some(self.id), None));
        self.make_node(id, wrap(Signal::new(id, value, equals)))
    }

    /// A binding in this scope: `run` writes to the tree now and whenever
    /// what it reads changes; `outcome` hears how each run went.
    pub(crate) fn render_effect(self, run: impl Fn() + 'a, outcome: impl Fn(Outcome) + 'a) -> NodeId {
        let id = rt(|rt| rt.create(Kind::Render, State::Dirty, Some(self.id), None));
        self.make_node(id, BindNode { run, outcome });
        rt(|rt| rt.update_if_necessary(id));
        id
    }

    /// A binding whose every run gets a fresh child scope, disposed (with
    /// all it holds) before the next run and when the binding goes: what a
    /// dynamic region builds its content in.
    pub(crate) fn render_effect_scoped(self, run: impl for<'r> Fn(Scope<'r, 'a>) + 'a, outcome: impl Fn(Outcome) + 'a) -> NodeId {
        self.render_effect(
            move || {
                let child = RawScope::child();
                // SAFETY: a binding runs with itself as the owner, so `child`
                // is the binding's child: disposed before the binding re-runs
                // or is disposed, so within this scope's 'a. `run` is generic
                // over the child's lifetime, so nothing it builds in the child
                // can be kept outside the child.
                run(unsafe { child.typed_child() })
            },
            outcome,
        )
    }

    /// A derived value. It recomputes when its inputs change, and its readers
    /// update only when the result differs.
    pub fn memo<T: PartialEq + 'a>(self, compute: impl Fn() -> T + 'a) -> &'a Memo<T> {
        self.memo_with(move |_: Option<&T>| compute(), Equals::partial_eq())
    }

    /// A derived value whose compute receives the previous value, with its
    /// own equality.
    pub fn memo_with<T: 'a>(self, compute: impl Fn(Option<&T>) -> T + 'a, equals: Equals<T>) -> &'a Memo<T> {
        let id = rt(|rt| rt.create(Kind::Memo, State::Dirty, Some(self.id), None));
        let node = self.make_node(id, MemoNode { memo: Memo::new(id, equals), compute });
        rt(|rt| rt.update_if_necessary(id));
        &node.memo
    }

    /// A side effect, split as in Solid 2.0. `compute` runs tracked and
    /// returns the value the effect reacts to. `apply(value, previous)` runs
    /// untracked after the flush's computations and may return a cleanup
    /// that runs before the next apply and on disposal. The first run happens
    /// at the next flush. Effects do not compare values: apply runs whenever
    /// compute re-runs. A compute that read a value that is not ready waits
    /// for it.
    pub fn effect<C: 'a, R: IntoCleanup<'a> + 'a>(self, compute: impl Fn() -> C + 'a, apply: impl Fn(&C, Option<&C>) -> R + 'a) {
        let id = rt(|rt| rt.create(Kind::Effect, State::Dirty, Some(self.id), None));
        self.make_node(id, EffectNode { compute, apply, values: RefCell::new((None, None)), cleanup: Cell::new(None), _cleanup: PhantomData });
        rt(|rt| rt.enqueue(id, sched::Queue::Effect));
    }

    /// Run `f` when the scope is disposed.
    pub fn on_cleanup(self, f: impl FnOnce() + 'a) {
        // SAFETY: `f: 'a`.
        unsafe { self.raw().on_cleanup(f) }
    }

    /// Run `f` once the current batch settles: after the next flush has run
    /// every computation and effect. In a component this is the moment its
    /// UI is mounted and laid out. `f` may return a cleanup, which runs when
    /// the scope is disposed.
    pub fn on_settled<R: IntoCleanup<'a>>(self, f: impl FnOnce() -> R + 'a) {
        let callback = self.alloc(Cell::new(Some(move || {
            if let Some(cleanup) = f().into_cleanup() {
                self.on_cleanup(cleanup);
            }
        })));
        let callback: &'a (dyn SettledFn + 'a) = callback;
        // SAFETY: called only while the scope is alive (`Runtime::flush`).
        let callback = unsafe { core::mem::transmute::<NonNull<dyn SettledFn + 'a>, NonNull<dyn SettledFn>>(NonNull::from(callback)) };
        rt(|rt| {
            rt.settled.borrow_mut().push((self.id, callback));
            rt.request_flush();
        });
    }

    /// Provide `value` to this scope and every scope made inside it, as
    /// Solid's `<Context value={..}>`. A type is its key, so the type is
    /// `'static`; the value lives in the scope.
    pub fn provide<T: 'static>(self, value: T) {
        let value = NonNull::from(self.alloc(value)).cast::<()>();
        rt(|rt| {
            rt.with_data(self.id, |data| {
                data.contexts.retain(|(id, _)| *id != TypeId::of::<T>());
                data.contexts.push((TypeId::of::<T>(), value));
            })
        });
    }

    /// Provide something this scope already holds — a signal, a store, a
    /// value from `alloc` — to every scope made inside it, by reference:
    /// `cx.provide_ref(density)` with `density: &Signal<Density>`, read with
    /// `cx.use_context::<Signal<Density>>()`.
    pub fn provide_ref<T: 'static>(self, value: &'a T) {
        let value = NonNull::from(value).cast::<()>();
        rt(|rt| {
            rt.with_data(self.id, |data| {
                data.contexts.retain(|(id, _)| *id != TypeId::of::<T>());
                data.contexts.push((TypeId::of::<T>(), value));
            })
        });
    }

    /// The nearest provided value of type `T`, walking up the scopes
    /// (`scope::nearest`, verified), borrowed: never cloned.
    pub fn use_context<T: 'static>(self) -> Option<&'a T> {
        let found = rt(|rt| {
            let chain = ContextChain { rt, ty: TypeId::of::<T>() };
            let holder = crate::scope::nearest(&chain, Some(self.id))?;
            rt.with_data(holder, |data| data.contexts.iter().find(|(id, _)| *id == TypeId::of::<T>()).map(|(_, value)| *value)).flatten()
        })?;
        // SAFETY: the value is a `T` in this scope or an ancestor, which
        // outlives this scope.
        Some(unsafe { found.cast::<T>().as_ref() })
    }

    /// Provide `value`, which may borrow this scope, under the marker `K`:
    /// for handles that are not `'static`, such as `Notifications<'a>`.
    /// Read it in any scope inside with [`with_scoped`](Self::with_scoped).
    pub fn provide_scoped<K: ScopedKey>(self, value: &'a K::Value<'a>) {
        let value = NonNull::from(value).cast::<()>();
        rt(|rt| {
            rt.with_data(self.id, |data| {
                data.contexts.retain(|(id, _)| *id != TypeId::of::<K>());
                data.contexts.push((TypeId::of::<K>(), value));
            })
        });
    }

    /// Call `f` with the nearest value provided under `K`, or return `None`
    /// when no scope provides one.
    ///
    /// The value borrows the scope that provided it, whose lifetime this
    /// scope can't name. So `f` takes it for *any* provider lifetime `'x`:
    /// it may use the value, and keep it in handlers that live as long as
    /// this scope (the provider, an ancestor, outlives it), but it can't
    /// return the value or store it anywhere that outlives the call.
    ///
    /// ```
    /// # use craft_ui::prelude::*;
    /// # use craft_ui::components::*;
    /// # use craft_ui::reactive::ScopedKey;
    /// struct Toasts;
    /// impl ScopedKey for Toasts {
    ///     type Value<'a> = Notifications<'a>;
    /// }
    ///
    /// let (_root, ()) = root(|cx| {
    ///     cx.provide_scoped::<Toasts>(cx.notifications());
    ///     let view = scoped(|cx| {
    ///         cx.with_scoped::<Toasts, _>(|list| {
    ///             Button::new().label("Save").on_click(move |_| list.push(Notification::success("Saved"))).into_view()
    ///         })
    ///         .unwrap_or_else(View::empty)
    ///     });
    ///     let _ = view;
    /// });
    /// ```
    ///
    /// The value can't be returned out of the call:
    ///
    /// ```compile_fail
    /// # use craft_ui::prelude::*;
    /// # use craft_ui::components::*;
    /// # use craft_ui::reactive::ScopedKey;
    /// # struct Toasts;
    /// # impl ScopedKey for Toasts { type Value<'a> = Notifications<'a>; }
    /// let (_root, ()) = root(|cx| {
    ///     cx.provide_scoped::<Toasts>(cx.notifications());
    ///     let leaked = cx.with_scoped::<Toasts, _>(|list| list);
    /// });
    /// ```
    ///
    /// Nor stored somewhere that outlives it:
    ///
    /// ```compile_fail
    /// # use craft_ui::prelude::*;
    /// # use craft_ui::components::*;
    /// # use craft_ui::reactive::ScopedKey;
    /// # use core::cell::Cell;
    /// # struct Toasts;
    /// # impl ScopedKey for Toasts { type Value<'a> = Notifications<'a>; }
    /// let (_root, ()) = root(|cx| {
    ///     cx.provide_scoped::<Toasts>(cx.notifications());
    ///     let slot: Cell<Option<&Notifications<'_>>> = Cell::new(None);
    ///     cx.with_scoped::<Toasts, _>(|list| slot.set(Some(list)));
    /// });
    /// ```
    pub fn with_scoped<K: ScopedKey, R>(self, f: impl for<'x> FnOnce(&'a K::Value<'x>) -> R) -> Option<R> {
        let found = rt(|rt| {
            let chain = ContextChain { rt, ty: TypeId::of::<K>() };
            let holder = crate::scope::nearest(&chain, Some(self.id))?;
            rt.with_data(holder, |data| data.contexts.iter().find(|(id, _)| *id == TypeId::of::<K>()).map(|(_, value)| *value)).flatten()
        })?;
        // SAFETY: the value is a `K::Value<'p>` held by this scope or an
        // ancestor, for the provider's lifetime `'p`, which outlives this
        // scope ('a). `f` is generic over the lifetime, so the one chosen
        // here ('a) can't be relied on: whatever `f` does with the value
        // must hold for every lifetime at least 'a, the real one included.
        // Lifetimes don't change layout, so the cast reads the value as it is.
        let value: &'a K::Value<'a> = unsafe { found.cast::<K::Value<'a>>().as_ref() };
        Some(f(value))
    }

    /// The nearest provided value of type `T`. Panics when no scope provides
    /// it, as Solid 2.0's default-less contexts throw `ContextNotFoundError`.
    pub fn expect_context<T: 'static>(self) -> &'a T {
        self.use_context::<T>().unwrap_or_else(|| panic!("no context of type {} is provided", core::any::type_name::<T>()))
    }

    /// Run `future` on the UI thread. It belongs to the scope: when the scope
    /// goes, it is dropped unfinished, so it may borrow anything the scope
    /// can.
    pub fn spawn(self, future: impl core::future::Future<Output = ()> + 'a) {
        // SAFETY: the task is removed at the scope's disposal.
        unsafe { spawn_raw(Some(self.raw()), future) }
    }
}

/// A family of `Copy` types indexed by a scope lifetime: `Of<'r>` is the
/// member that borrows from a scope living for `'r` (see [`Parked`]).
pub(crate) trait Family: 'static {
    type Of<'r>: Copy + 'r;
}

/// A value that borrows from a scope, kept where its lifetime can't be
/// named (a thread-local slot): it is handed back only while the scope
/// lives.
pub(crate) struct Parked<F: Family> {
    scope: RawScope,
    value: F::Of<'static>,
}

impl<F: Family> Clone for Parked<F> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<F: Family> Copy for Parked<F> {}

impl<F: Family> Parked<F> {
    /// Park `value`, which borrows from `scope` (for its lifetime `'a`).
    pub(crate) fn new<'a>(scope: Scope<'a, '_>, value: F::Of<'a>) -> Self {
        // SAFETY: only the lifetime changes (the same type, so the same
        // layout); `value` is `Copy`, so nothing is dropped twice. It is read
        // back only through `with`, while `scope` (which outlives what it
        // borrows) is alive.
        let value = unsafe { core::mem::transmute_copy::<F::Of<'a>, F::Of<'static>>(&value) };
        Parked { scope: scope.raw(), value }
    }

    /// Call `f` with the value while its scope lives; `None` after.
    pub(crate) fn with<R>(&self, f: impl for<'x> FnOnce(&F::Of<'x>) -> R) -> Option<R> {
        if !self.scope.alive() {
            return None;
        }
        // Freeing waits while this is held, even if `f` disposes the scope.
        let _hold = Hold::new();
        // `f` is generic over the lifetime, so it keeps nothing past the
        // call; the scope's memory lasts until it returns.
        Some(f(&self.value))
    }
}

/// A child scope made by [`Scope::child`], disposed on demand, with a value
/// kept in it.
pub(crate) struct Child<'a, V> {
    raw: RawScope,
    value: NonNull<V>,
    _scope: PhantomData<fn(&'a ()) -> &'a ()>,
}

impl<'a, V: 'a> Child<'a, V> {
    /// Call `f` with the child's value, for the call: `None` once the
    /// child has been disposed.
    pub(crate) fn with<R>(&self, f: impl FnOnce(&V) -> R) -> Option<R> {
        if !self.raw.alive() {
            return None;
        }
        // Freeing waits while this is held: even if `f` disposes the child,
        // its memory outlives the call.
        let _hold = Hold::new();
        // SAFETY: the child is alive, so its arena (which holds the value)
        // is, and `_hold` keeps it until the call returns; the value borrows
        // only what outlives 'a.
        Some(f(unsafe { self.value.as_ref() }))
    }

    /// Dispose the child and everything it holds.
    pub(crate) fn dispose(self) {
        self.raw.dispose();
    }
}

/// A context key for a value that borrows the scope providing it: a
/// `'static` marker type naming the value's type for any scope lifetime.
///
/// `provide_ref` and `use_context` need `'static` types; this is how a
/// handle such as `Notifications<'a>` is provided instead.
pub trait ScopedKey: 'static {
    type Value<'a>: 'a;
}

/// Run `f` with `scope` as the current owner: what mounts a view does, so
/// ambient lookups made while mounting start from the scope.
pub(crate) fn with_owner<R>(scope: RawScope, f: impl FnOnce() -> R) -> R {
    let previous = rt(|rt| rt.owner.replace(Some(scope.0)));
    let result = f();
    rt(|rt| rt.owner.set(previous));
    result
}

/// The nearest context of type `T` above the computation that is running,
/// for crate code with no scope at hand (the theme, read by bindings).
/// The value lives while that computation does.
/// Call `f` with the nearest provided `T` above the running computation.
pub(crate) fn ambient_context_value<T: 'static, R>(f: impl FnOnce(&T) -> R) -> Option<R> {
    let found = rt(|rt| {
        let chain = ContextChain { rt, ty: TypeId::of::<T>() };
        let holder = crate::scope::nearest(&chain, rt.owner.get())?;
        rt.with_data(holder, |data| data.contexts.iter().find(|(id, _)| *id == TypeId::of::<T>()).map(|(_, value)| *value)).flatten()
    })?;
    // Freeing waits while this is held, even if `f` disposes the provider.
    let _hold = Hold::new();
    // SAFETY: a `T` held by a scope enclosing the running computation, so
    // alive, and `_hold` keeps its memory for the call; `f` borrows it only
    // for the call.
    Some(f(unsafe { found.cast::<T>().as_ref() }))
}

pub(crate) fn ambient_scoped<K: ScopedKey, R>(f: impl for<'x> FnOnce(&K::Value<'x>) -> R) -> Option<R> {
    let found = rt(|rt| {
        let chain = ContextChain { rt, ty: TypeId::of::<K>() };
        let holder = crate::scope::nearest(&chain, rt.owner.get())?;
        rt.with_data(holder, |data| data.contexts.iter().find(|(id, _)| *id == TypeId::of::<K>()).map(|(_, value)| *value)).flatten()
    })?;
    // Freeing waits while this is held, even if `f` disposes the provider.
    let _hold = Hold::new();
    // SAFETY: as `Scope::with_scoped`: the value is a `K::Value<'p>` held
    // by a scope enclosing the running computation, so alive; `f` is
    // generic over the lifetime, so it keeps nothing past the call, which
    // `_hold` covers.
    let value: &K::Value<'_> = unsafe { found.cast::<K::Value<'_>>().as_ref() };
    Some(f(value))
}

/// The scopes from a node up, for `scope::nearest` (verified): which hold
/// a context of one type.
struct ContextChain<'a> {
    rt: &'a Runtime,
    ty: TypeId,
}

impl crate::scope::Chain for ContextChain<'_> {
    type Id = NodeId;
    fn up_of(&self, n: NodeId) -> Option<NodeId> {
        self.rt.core.borrow().parent(n)
    }
    fn has(&self, n: NodeId) -> bool {
        self.rt.data.borrow().get(n).is_some_and(|data| data.contexts.iter().any(|(id, _)| *id == self.ty))
    }
}

/// Run `f` in a new root scope. For hosts and tests: `f` receives the
/// scope, and the returned `RootScope` disposes it when dropped.
pub fn root<R>(f: impl for<'a> FnOnce(Cx<'a>) -> R) -> (RootScope, R) {
    let raw = RawScope::root();
    let observer = rt(|rt| rt.observer.replace(None));
    // SAFETY: the scope lives until `RootScope` is dropped, and `f` can
    // only keep its handles inside the scope (`'a` is chosen by `f`'s
    // caller-independent signature).
    let result = f(unsafe { raw.typed() });
    rt(|rt| rt.observer.set(observer));
    (RootScope(raw), result)
}

/// A root scope; dropping it disposes everything in it.
pub struct RootScope(pub(crate) RawScope);

impl RootScope {
    /// Dispose now (the same as dropping).
    pub fn dispose(self) {}
}

impl Drop for RootScope {
    fn drop(&mut self) {
        self.0.dispose();
    }
}

// ---------------------------------------------------------------------------
// Signals.

/// A reactive value. Created with [`Scope::signal`] and handed out as
/// `&'a Signal<T>`. Reads inside a computation subscribe it; writes are
/// queued and become visible at the next [`flush`].
pub struct Signal<T> {
    id: NodeId,
    value: RefCell<T>,
    /// The latest write, until it is committed.
    pending: RefCell<Option<T>>,
    equals: Equals<T>,
}

impl<T> Signal<T> {
    pub(crate) fn new(id: NodeId, value: T, equals: Equals<T>) -> Self {
        Signal { id, value: RefCell::new(value), pending: RefCell::new(None), equals }
    }

    /// Read the value in place. Tracked.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        rt(|rt| rt.read(self.id));
        self.with_untracked(f)
    }

    /// Read the value in place without subscribing.
    pub fn with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let _reading = Reading::new();
        f(&self.value.borrow())
    }

    /// Replace the value. Equal to the latest write (or the value), it
    /// notifies nobody.
    pub fn set(&self, value: T) {
        let latest_same = {
            let pending = self.pending.borrow();
            match &*pending {
                Some(latest) => self.equals.same(latest, &value),
                None => self.equals.same(&self.value.borrow(), &value),
            }
        };
        if latest_same {
            return;
        }
        self.queue(value);
    }

    /// Set the value from the latest one, as Solid's `set(prev => next)`:
    /// `f` sees the latest write if there is one.
    pub fn set_with(&self, f: impl FnOnce(&T) -> T) {
        let pending = self.pending.borrow_mut().take();
        let next = match &pending {
            Some(latest) => f(latest),
            None => f(&self.value.borrow()),
        };
        let same = match &pending {
            Some(latest) => self.equals.same(latest, &next),
            None => self.equals.same(&self.value.borrow(), &next),
        };
        if same {
            // Keep the latest write as it was.
            if let Some(latest) = pending {
                *self.pending.borrow_mut() = Some(latest);
            }
            return;
        }
        drop(pending);
        self.queue(next);
    }

    fn queue(&self, value: T) {
        let previous = self.pending.borrow_mut().replace(value);
        let first = previous.is_none();
        // A replaced write is user data: dropped with no borrow held.
        drop(previous);
        rt(|rt| rt.queue_write(self.id, first));
    }

    /// The latest write if there is one, else the value; untracked. For
    /// editing code that writes several times in one batch.
    pub(crate) fn with_latest<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let pending = self.pending.borrow();
        match &*pending {
            Some(latest) => f(latest),
            None => {
                drop(pending);
                self.with_untracked(f)
            }
        }
    }
}

impl<T: Clone> Signal<T> {
    /// A copy of the value. Tracked.
    pub fn get(&self) -> T {
        self.with(T::clone)
    }

    /// A copy of the value, without subscribing.
    pub fn get_untracked(&self) -> T {
        self.with_untracked(T::clone)
    }

    /// Edit the latest value in place: the latest write if there is one,
    /// otherwise a copy of the value. Always notifies.
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        let pending = self.pending.borrow_mut().take();
        let mut draft = match pending {
            Some(latest) => latest,
            None => self.value.borrow().clone(),
        };
        f(&mut draft);
        self.queue(draft);
    }
}

impl<T> Node for Signal<T> {
    fn commit(&self) -> bool {
        let Some(next) = self.pending.borrow_mut().take() else { return false };
        let old = match self.value.try_borrow_mut() {
            Ok(mut value) => core::mem::replace(&mut *value, next),
            // Unreachable: a flush waits for open reads (`Reading`).
            Err(_) => {
                *self.pending.borrow_mut() = Some(next);
                return false;
            }
        };
        // The replaced value is dropped with no borrow held.
        drop(old);
        true
    }
}

impl<T> core::fmt::Debug for Signal<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Signal({:?})", self.id)
    }
}

/// A signal that can only be read: what `for_each` hands its rows.
pub struct ReadSignal<T>(pub(crate) Signal<T>);

impl<T> ReadSignal<T> {
    /// The signal inside, for the code that made it (`for_each` writes rows
    /// through it).
    pub(crate) fn writer(&self) -> &Signal<T> {
        &self.0
    }
}

impl<T> Node for ReadSignal<T> {
    fn commit(&self) -> bool {
        self.0.commit()
    }
}

impl<T> ReadSignal<T> {
    /// Read the value in place. Tracked.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        self.0.with(f)
    }

    pub fn with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        self.0.with_untracked(f)
    }
}

impl<T: Clone> ReadSignal<T> {
    /// A copy of the value. Tracked.
    pub fn get(&self) -> T {
        self.0.get()
    }

    pub fn get_untracked(&self) -> T {
        self.0.get_untracked()
    }
}

// ---------------------------------------------------------------------------
// Memos.

/// A derived value. Created with [`Scope::memo`] and handed out as
/// `&'a Memo<T>`.
pub struct Memo<T> {
    id: NodeId,
    value: RefCell<Option<T>>,
    equals: Equals<T>,
}

impl<T> Memo<T> {
    pub(crate) fn new(id: NodeId, equals: Equals<T>) -> Self {
        Memo { id, value: RefCell::new(None), equals }
    }

    pub(crate) fn id(&self) -> NodeId {
        self.id
    }

    /// Read the value in place. Tracked.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        rt(|rt| rt.read(self.id));
        self.with_untracked(f)
    }

    /// Read the value in place without subscribing (it is brought up to
    /// date first).
    pub fn with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        if matches!(rt(|rt| rt.kind(self.id)), Some(Kind::Memo | Kind::Async)) {
            rt(|rt| rt.update_if_necessary(self.id));
        }
        let _reading = Reading::new();
        let value = self.value.borrow();
        match value.as_ref() {
            Some(value) => f(value),
            // A memo computes when it is made, so it has a value.
            None => unreachable!("a memo read before its first computation"),
        }
    }

    /// Set the value a computation produced: whether it changed.
    pub(crate) fn store(&self, next: T) -> bool {
        let same = self.value.borrow().as_ref().is_some_and(|old| self.equals.same(old, &next));
        if same {
            return false;
        }
        let old = self.value.borrow_mut().replace(next);
        drop(old);
        true
    }
}

impl<T: Clone> Memo<T> {
    /// A copy of the value. Tracked.
    pub fn get(&self) -> T {
        self.with(T::clone)
    }

    pub fn get_untracked(&self) -> T {
        self.with_untracked(T::clone)
    }
}

impl<T> core::fmt::Debug for Memo<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Memo({:?})", self.id)
    }
}

struct MemoNode<T, F> {
    memo: Memo<T>,
    compute: F,
}

impl<T, F: Fn(Option<&T>) -> T> Node for MemoNode<T, F> {
    fn run(&self, id: NodeId) -> bool {
        let (next, outcome) = rt(|rt| {
            rt.run_scope(id, || {
                let previous = self.memo.value.borrow();
                (self.compute)(previous.as_ref())
            })
        });
        let changed = self.memo.store(next);
        // A memo computed from a placeholder is a placeholder; readers see
        // its marks.
        let status_changed = rt(|rt| {
            rt.with_data(id, |data| {
                let status_changed = data.not_ready != outcome.not_ready || data.error != outcome.error;
                data.not_ready = outcome.not_ready;
                data.error = outcome.error;
                status_changed
            })
        });
        changed || status_changed.unwrap_or(false)
    }
}

// ---------------------------------------------------------------------------
// Effects and bindings.

/// What an effect's apply phase may return: nothing, or a cleanup.
pub trait IntoCleanup<'a> {
    fn into_cleanup(self) -> Option<Box<dyn FnOnce() + 'a>>;
}

impl<'a> IntoCleanup<'a> for () {
    fn into_cleanup(self) -> Option<Box<dyn FnOnce() + 'a>> {
        None
    }
}

impl<'a, F: FnOnce() + 'a> IntoCleanup<'a> for F {
    fn into_cleanup(self) -> Option<Box<dyn FnOnce() + 'a>> {
        Some(Box::new(self))
    }
}

struct EffectNode<'a, C, R, Fc, Fa> {
    compute: Fc,
    apply: Fa,
    /// The latest value and the one before it.
    values: RefCell<(Option<C>, Option<C>)>,
    cleanup: Cell<Option<Box<dyn FnOnce() + 'a>>>,
    _cleanup: PhantomData<fn() -> R>,
}

impl<'a, C, R: IntoCleanup<'a>, Fc: Fn() -> C, Fa: Fn(&C, Option<&C>) -> R> Node for EffectNode<'a, C, R, Fc, Fa> {
    fn run(&self, id: NodeId) -> bool {
        let (value, outcome) = rt(|rt| rt.run_scope(id, &self.compute));
        if let Some(error) = outcome.error {
            crate::log::warn(alloc::format!("an effect failed: {error}"));
        } else if !outcome.not_ready {
            let replaced = {
                let mut values = self.values.borrow_mut();
                let current = values.0.take();
                let replaced = core::mem::replace(&mut values.1, current);
                values.0 = Some(value);
                replaced
            };
            drop(replaced);
            rt(|rt| rt.with_data(id, |data| data.fresh = true));
        }
        false
    }

    fn apply(&self, _id: NodeId) {
        if let Some(cleanup) = self.cleanup.take() {
            cleanup();
        }
        let next = {
            let values = self.values.borrow();
            match &values.0 {
                Some(value) => (self.apply)(value, values.1.as_ref()).into_cleanup(),
                None => None,
            }
        };
        let replaced = self.cleanup.replace(next);
        drop(replaced);
    }

    fn dispose(&self) {
        if let Some(cleanup) = self.cleanup.take() {
            cleanup();
        }
    }
}

struct BindNode<F, O> {
    run: F,
    outcome: O,
}

impl<F: Fn(), O: Fn(Outcome)> Node for BindNode<F, O> {
    fn run(&self, id: NodeId) -> bool {
        let ((), result) = rt(|rt| rt.run_scope(id, &self.run));
        (self.outcome)(result);
        false
    }
}

// ---------------------------------------------------------------------------
// Internal signals: owned by the runtime, for `'static` values the crate
// keeps beside elements (interaction state, bounds, scroll offsets) or
// for the program's life (the clock, the theme).

/// A signal the runtime owns, by id. Reading one that is gone gives `None`.
pub(crate) struct RawSignal<T> {
    id: NodeId,
    _value: PhantomData<fn() -> T>,
}

impl<T> Clone for RawSignal<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for RawSignal<T> {}

impl<T> PartialEq for RawSignal<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<T> core::fmt::Debug for RawSignal<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "RawSignal({:?})", self.id)
    }
}

struct OwnedSignal<T>(Signal<T>);

impl<T: 'static> Node for OwnedSignal<T> {
    fn commit(&self) -> bool {
        self.0.commit()
    }
    fn as_any(&self) -> Option<&dyn Any> {
        Some(&self.0)
    }
}

impl<T: PartialEq + 'static> RawSignal<T> {
    /// A signal owned by the runtime until [`RawSignal::dispose`].
    pub(crate) fn new(value: T) -> Self {
        Self::new_with(value, Equals::partial_eq())
    }
}

impl<T: 'static> RawSignal<T> {
    pub(crate) fn from_id(id: NodeId) -> Self {
        RawSignal { id, _value: PhantomData }
    }

    pub(crate) fn new_with(value: T, equals: Equals<T>) -> Self {
        let id = rt(|rt| {
            let id = rt.create(Kind::Signal, State::Clean, None, None);
            let raw: *mut dyn Node = Box::into_raw(Box::new(OwnedSignal(Signal::new(id, value, equals))) as Box<dyn Node>);
            // SAFETY: `Box::into_raw` never returns null.
            let ptr = unsafe { NonNull::new_unchecked(raw) };
            rt.with_data(id, |data| {
                data.node = Some(ptr);
                data.owned = Some(Owned(ptr));
            });
            id
        });
        RawSignal { id, _value: PhantomData }
    }

    /// Run `f` on the signal, if it lives.
    fn signal<R>(&self, f: impl FnOnce(&Signal<T>) -> R) -> Option<R> {
        let _hold = Hold::new();
        let node = rt(|rt| rt.node(self.id))?;
        // SAFETY: the record exists and `_hold` keeps the memory until `f`
        // returns.
        let signal = unsafe { node.as_ref() }.as_any()?.downcast_ref::<Signal<T>>()?;
        Some(f(signal))
    }

    pub(crate) fn with<R>(&self, f: impl FnOnce(&T) -> R) -> Option<R> {
        self.signal(|signal| signal.with(f))
    }

    pub(crate) fn set(&self, value: T) {
        self.signal(|signal| signal.set(value));
    }

    pub(crate) fn set_with(&self, f: impl FnOnce(&T) -> T) {
        self.signal(|signal| signal.set_with(f));
    }

    pub(crate) fn dispose(&self) {
        rt(|rt| rt.dispose(self.id));
        free_husks();
    }
}

impl<T: Clone + 'static> RawSignal<T> {
    pub(crate) fn get(&self) -> Option<T> {
        self.with(T::clone)
    }

}

impl<T: Clone + 'static> RawSignal<T> {
    pub(crate) fn update(&self, f: impl FnOnce(&mut T)) {
        self.signal(|signal| signal.update(f));
    }
}

// ---------------------------------------------------------------------------
// The host bridge.

/// State the host owns and the UI reads: what a host's event loop, a socket
/// handler, an exported `extern "C"` function or a test driver writes from
/// outside any scope. The host owns it (it is neither `Copy` nor `Clone`)
/// and dropping it disposes it.
///
/// Views read it through a [`HostReader`]. Unlike scope handles, which the
/// borrow checker keeps valid, a reader is checked when it is used: after
/// the `HostSignal` is dropped its reads give `None`. Keep component state
/// in scopes; use this only at the boundary with the host.
pub struct HostSignal<T: 'static> {
    raw: RawSignal<T>,
}

/// Reads a [`HostSignal`] from views: `Copy`, tracked like any read, and
/// `None` once the host has dropped the signal.
pub struct HostReader<T: 'static> {
    raw: RawSignal<T>,
}

impl<T> Clone for HostReader<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for HostReader<T> {}

impl<T: PartialEq + 'static> HostSignal<T> {
    pub fn new(value: T) -> Self {
        HostSignal { raw: RawSignal::new(value) }
    }
}

impl<T: 'static> HostSignal<T> {
    pub fn with_equals(value: T, equals: Equals<T>) -> Self {
        HostSignal { raw: RawSignal::new_with(value, equals) }
    }

    /// A reader for views.
    pub fn reader(&self) -> HostReader<T> {
        HostReader { raw: self.raw }
    }

    pub fn set(&self, value: T) {
        self.raw.set(value);
    }

    /// Set the value from the latest one, as [`Signal::set_with`].
    pub fn set_with(&self, f: impl FnOnce(&T) -> T) {
        self.raw.set_with(f);
    }

    /// Read the value in place, untracked: the host is not a computation.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        // The signal lives while `self` does.
        untrack(|| self.raw.with(f)).unwrap_or_else(|| unreachable!("a host signal is alive while it is owned"))
    }
}

impl<T: Clone + 'static> HostSignal<T> {
    pub fn get(&self) -> T {
        self.with(T::clone)
    }

    /// Edit the latest value in place, as [`Signal::update`].
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        self.raw.update(f);
    }
}

impl<T: 'static> Drop for HostSignal<T> {
    fn drop(&mut self) {
        self.raw.dispose();
    }
}

impl<T: 'static> HostReader<T> {
    /// Read the value in place. Tracked. `None` once the host dropped it.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> Option<R> {
        self.raw.with(f)
    }
}

impl<T: Clone + 'static> HostReader<T> {
    /// The value. Tracked. `None` once the host dropped it.
    pub fn get(&self) -> Option<T> {
        self.raw.get()
    }
}

/// Open holds, waiting husks and live node records, for tests.
#[cfg(test)]
pub(crate) fn debug_counts() -> (u32, usize, usize) {
    rt(|rt| (rt.hold.get(), rt.husks.borrow().len(), rt.data.borrow().len()))
}

/// Computations put off to a later flush so far, for tests.
#[cfg(test)]
pub(crate) fn debug_deferrals() -> u32 {
    rt(|rt| rt.deferrals.get())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;
    use std::vec;

    #[test]
    fn a_recheck_that_finds_nothing_is_not_a_loop() {
        let (_root, ()) = root(|cx| {
            let a = cx.signal(0);
            let x = cx.signal(0);
            let positive = cx.memo(move || a.get() > 0);
            let applied = cx.alloc(Cell::new(0));
            // Runs when `positive` changes.
            cx.effect(move || positive.get(), move |_, _| applied.set(applied.get() + 1));
            // Writes `a` after the first effect has run, in the same flush:
            // `positive` must be checked again but stays true.
            cx.effect(move || x.get(), move |&x, _| if x > 0 { a.set(x + 1) });
            flush();
            let before = debug_deferrals();
            applied.set(0);
            a.set(1);
            x.set(5);
            flush();
            assert_eq!(applied.get(), 1);
            assert_eq!(debug_deferrals(), before, "nothing was put off");
        });
    }

    #[test]
    fn an_effect_writing_what_it_reads_is_put_off() {
        let (_root, ()) = root(|cx| {
            let n = cx.signal(0u32);
            cx.effect(move || n.get(), move |&value, _| if value < 1000 { n.set(value + 1) });
            flush();
            let first = n.get();
            assert!(first < 1000, "one flush does not run the loop out");
            assert!(debug_deferrals() > 0);
            flush();
            assert!(n.get() > first, "and it continues on the next");
        });
    }

    #[test]
    fn writes_are_visible_after_flush() {
        let (_root, ()) = root(|cx| {
            let count = cx.signal(0);
            count.set(1);
            assert_eq!(count.get(), 0);
            flush();
            assert_eq!(count.get(), 1);
        });
    }

    #[test]
    fn equality_is_solid_style() {
        let (_root, ()) = root(|cx| {
            let n = cx.signal(1);
            let always = cx.signal_with(1, Equals::Never);
            let (seen, seen_always) = (cx.alloc(Cell::new(0)), cx.alloc(Cell::new(0)));
            cx.effect(move || n.get(), move |_, _| seen.set(seen.get() + 1));
            cx.effect(move || always.get(), move |_, _| seen_always.set(seen_always.get() + 1));
            flush();
            n.set(1);
            always.set(1);
            flush();
            assert_eq!((seen.get(), seen_always.get()), (1, 2), "an equal write notifies only with Equals::Never");
            // The function form sees the latest write.
            n.set(5);
            n.set_with(|latest| latest + 1);
            flush();
            assert_eq!(n.get(), 6);
        });
    }

    #[test]
    fn memos_skip_equal_values_and_effects_split() {
        let (_root, ()) = root(|cx| {
            let count = cx.signal(1);
            let parity = cx.memo(move || count.get() % 2);
            let runs = cx.alloc(Cell::new(0));
            let applied = cx.alloc(RefCell::new(Vec::new()));
            cx.effect(
                move || {
                    runs.set(runs.get() + 1);
                    parity.get()
                },
                move |value, previous| applied.borrow_mut().push((*value, previous.copied())),
            );
            flush();
            count.set(3);
            flush();
            assert_eq!(runs.get(), 1, "an equal memo value does not re-run the effect");
            count.set(4);
            flush();
            assert_eq!(*applied.borrow(), vec![(1, None), (0, Some(1))]);
        });
    }

    #[test]
    fn cleanups_run_on_rerun_and_dispose() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let log2 = log.clone();
        let (root, ()) = root(move |cx| {
            let count = cx.signal(0);
            cx.effect(move || count.get(), move |value, _| {
                let log = log2.clone();
                let value = *value;
                move || log.borrow_mut().push(value)
            });
            flush();
            count.set(1);
            flush();
        });
        assert_eq!(*log.borrow(), vec![0]);
        drop(root);
        assert_eq!(*log.borrow(), vec![0, 1]);
    }

    #[test]
    fn contexts_are_borrowed_from_ancestors() {
        let (_root, ()) = root(|cx| {
            cx.provide(7u32);
            let child = RawScope::new(Some(cx.id));
            // SAFETY: a child of `cx`.
            let child: Cx<'_> = unsafe { child.typed() };
            assert_eq!(child.use_context::<u32>(), Some(&7));
            assert_eq!(child.use_context::<i64>(), None);
        });
    }

    #[test]
    fn signals_are_provided_by_reference() {
        let (_root, ()) = root(|cx| {
            let density = cx.signal(1u8);
            cx.provide_ref(density);
            // SAFETY: a child of `cx`.
            let child: Cx<'_> = unsafe { RawScope::new(Some(cx.id)).typed() };
            let found = child.expect_context::<Signal<u8>>();
            assert!(core::ptr::eq(found, density), "the same signal, not a copy");
            found.set(2);
            flush();
            assert_eq!(density.get(), 2);
        });
    }

    #[test]
    fn diamond_is_glitch_free() {
        let (_root, ()) = root(|cx| {
            let a = cx.signal(1);
            let b = cx.memo(move || a.get() * 2);
            let c = cx.memo(move || a.get() + 1);
            let seen = cx.alloc(RefCell::new(Vec::new()));
            cx.effect(move || (b.get(), c.get()), move |pair, _| seen.borrow_mut().push(*pair));
            flush();
            a.set(5);
            flush();
            assert_eq!(*seen.borrow(), vec![(2, 2), (10, 6)]);
        });
    }

    #[test]
    fn thrown_errors_mark_their_computation() {
        let (_root, ()) = root(|cx| {
            let fail = cx.signal(false);
            let checked = cx.memo(move || if fail.get() { throw::<i32>("bad") } else { 1 });
            let (value, outcome) = capture(|| checked.get());
            assert_eq!((value, outcome.is_ok()), (1, true));
            fail.set(true);
            flush();
            let (_, outcome) = capture(|| checked.get());
            assert_eq!(outcome.error.as_deref(), Some("bad"), "memos pass errors to readers");
        });
    }

    #[test]
    fn host_signals_are_read_until_dropped() {
        let host = HostSignal::new(1);
        let reader = host.reader();
        let (_root, ()) = root(|cx| {
            let doubled = cx.memo(move || reader.get().map(|v| v * 2));
            assert_eq!(doubled.get(), Some(2));
            host.set(5);
            flush();
            assert_eq!(doubled.get(), Some(10), "the UI follows the host");
            assert_eq!(host.get(), 5);
        });
        drop(host);
        assert_eq!(reader.get(), None, "a read after the host dropped it is checked");
    }

    #[test]
    fn values_are_dropped_with_their_scope() {
        struct Noisy(Rc<Cell<u32>>);
        impl Drop for Noisy {
            fn drop(&mut self) {
                self.0.set(self.0.get() + 1);
            }
        }
        let dropped = Rc::new(Cell::new(0));
        let d = dropped.clone();
        let (root, ()) = root(move |cx| {
            let _ = cx.alloc(Noisy(d.clone()));
            let _ = cx.signal_with(Noisy(d.clone()), Equals::Never);
        });
        assert_eq!(dropped.get(), 0);
        drop(root);
        assert_eq!(dropped.get(), 2);
    }
}
