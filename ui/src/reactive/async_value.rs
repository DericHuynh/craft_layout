//! Async values and transitions, after Solid 2.0's async model.
//!
//! - [`Scope::async_memo`] tracks the synchronous part of its fetch closure and
//!   awaits the future it returns. Until the first value arrives it holds a
//!   placeholder and marks its readers not ready, which holds the nearest
//!   `loading` boundary. Later refetches keep the last value on screen while
//!   [`is_pending`] reports them.
//! - [`refresh`] re-runs the fetches an expression reads, quietly, and
//!   returns a future that completes when they land.
//! - [`Scope::action`] runs a mutation as a transition. Writes to an [`Scope::optimistic`]
//!   value made inside it revert when the transition completes.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::{Cx, Equals, Kind, Memo, Node, NodeId, RawScope, RawSignal, Scope, Signal, State, capture, rt, spawn_raw};
use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};
use core::future::Future;
use core::pin::Pin;
use core::ptr::NonNull;
use core::task::{Context, Poll, Waker};

ui_local! {
    static SILENT: Cell<bool> = Cell::new(false);
    static TRANSITION: Cell<Option<u64>> = Cell::new(None);
    static NEXT_TRANSITION: Cell<u64> = Cell::new(1);
    static RESOLVE_WAITERS: RefCell<Vec<Waker>> = RefCell::new(Vec::new());
    // Optimistic overlays written during each live transition: the
    // transition, the overlay signal, and how to revert it. An entry is
    // removed when its scope goes, so its borrows are always alive.
    static OVERLAYS: RefCell<Vec<(u64, NodeId, Box<dyn Fn()>)>> = RefCell::new(Vec::new());
}

/// Polls a future inside a transition.
struct InTransition<F> {
    inner: Pin<Box<F>>,
    transition: Option<u64>,
}

impl<F: Future<Output = ()>> Future for InTransition<F> {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let transition = self.transition;
        let previous = TRANSITION.with(|current| current.replace(transition));
        let poll = self.inner.as_mut().poll(cx);
        TRANSITION.with(|current| current.set(previous));
        poll
    }
}

fn wake_resolve_waiters() {
    let waiters = RESOLVE_WAITERS.with(|waiters| core::mem::take(&mut *waiters.borrow_mut()));
    for waker in waiters {
        waker.wake();
    }
}

/// An async value's node: its memo, its fetch, and the value that landed
/// and waits for the next flush.
struct AsyncNode<T, Fe> {
    memo: Memo<T>,
    fetch: Fe,
    landed: RefCell<Option<T>>,
    /// Whether a fetch is in flight (not a quiet refresh).
    flag: RawSignal<bool>,
    scope: RawScope,
}

impl<T, Fe> AsyncNode<T, Fe> {
    fn resolve(&self, id: NodeId, version: u64, outcome: Result<T, String>) {
        let current = rt(|rt| rt.with_data(id, |data| data.version == version)).unwrap_or(false);
        if !current {
            return;
        }
        match outcome {
            Ok(value) => {
                rt(|rt| {
                    rt.with_data(id, |data| {
                        data.error = None;
                        data.resolved = version;
                    })
                });
                let previous = self.landed.borrow_mut().replace(value);
                drop(previous);
                rt(|rt| rt.queue_write(id, true));
            }
            Err(message) => {
                let landed = rt(|rt| {
                    rt.with_data(id, |data| {
                        data.error = Some(message);
                        data.not_ready = false;
                        data.resolved = version;
                    })
                });
                if landed.is_none() {
                    return;
                }
                rt(|rt| {
                    rt.changed(id);
                    rt.request_flush();
                });
            }
        }
        self.flag.set(false);
        wake_resolve_waiters();
    }
}

impl<T, Fut: Future<Output = Result<T, String>>, Fe: Fn() -> Fut> Node for AsyncNode<T, Fe> {
    fn commit(&self) -> bool {
        let Some(value) = self.landed.borrow_mut().take() else { return false };
        // A landed value is a real one.
        let was_placeholder = rt(|rt| rt.with_data(self.memo.id(), |data| core::mem::replace(&mut data.not_ready, false))).unwrap_or(false);
        self.memo.store(value) || was_placeholder
    }

    fn run(&self, id: NodeId) -> bool {
        let (future, outcome) = rt(|rt| rt.run_scope(id, &self.fetch));
        if let Some(message) = outcome.error {
            rt(|rt| rt.with_data(id, |data| data.error = Some(message)));
            return true;
        }
        // An input is a placeholder: fetch once it lands.
        if outcome.not_ready {
            return false;
        }
        let Some(version) = rt(|rt| {
            rt.with_data(id, |data| {
                data.version = data.version.wrapping_add(1);
                data.version
            })
        }) else {
            return false;
        };
        // A refetch of a failed value is pending, not failed (as Solid
        // 2.0's `Errored` reset expects): its readers wait for it again.
        let recovered = rt(|rt| {
            rt.with_data(id, |data| {
                let failed = data.error.take().is_some();
                if failed {
                    data.not_ready = true;
                }
                failed
            })
        })
        .unwrap_or(false);
        if !SILENT.with(Cell::get) {
            self.flag.set(true);
        }
        let this = NonNull::from(self);
        // SAFETY: the task belongs to the node's scope, which holds the node
        // and everything the fetch borrows; it is dropped with the scope.
        unsafe {
            spawn_raw(Some(self.scope), async move {
                let outcome = future.await;
                this.as_ref().resolve(id, version, outcome);
            })
        };
        recovered
    }
}

impl<'a, 'p> Scope<'a, 'p> {
    fn async_node<T: PartialEq + 'a, Fut: Future<Output = Result<T, String>> + 'a>(self, initial: T, fetch: impl Fn() -> Fut + 'a) -> &'a Memo<T> {
        let flag = RawSignal::new(false);
        let id = rt(|rt| {
            let id = rt.create(Kind::Async, State::Dirty, Some(self.id), Some(flag.id));
            rt.with_data(id, |data| data.not_ready = true);
            id
        });
        let memo = Memo::new(id, Equals::partial_eq());
        memo.store(initial);
        let node = self.make_node(id, AsyncNode { memo, fetch, landed: RefCell::new(None), flag, scope: self.raw() });
        rt(|rt| rt.update_if_necessary(id));
        &node.memo
    }

    /// A value computed by a future. The closure runs tracked, so the future
    /// is fetched again whenever what it read changes; the future may borrow
    /// anything the scope can. Until the first fetch lands the value is
    /// `T::default()` and its readers are not ready, which holds the nearest
    /// `loading` boundary; afterwards a refetch keeps the last value until
    /// the new one lands, and [`is_pending`] reports it.
    pub fn async_memo<T: PartialEq + Default + 'a, F: Future<Output = T> + 'a>(self, fetch: impl Fn() -> F + 'a) -> &'a Memo<T> {
        self.async_memo_with(T::default(), fetch)
    }

    /// An [`Scope::async_memo`] whose placeholder is `initial`, for types
    /// without a default.
    pub fn async_memo_with<T: PartialEq + 'a, F: Future<Output = T> + 'a>(self, initial: T, fetch: impl Fn() -> F + 'a) -> &'a Memo<T> {
        self.async_node(initial, move || {
            let future = fetch();
            async move { Ok(future.await) }
        })
    }

    /// An async value whose fetch can fail. An `Err` marks its readers failed,
    /// which shows the nearest `errored` boundary's fallback.
    pub fn try_async_memo<T: PartialEq + Default + 'a, E: core::fmt::Display, F: Future<Output = Result<T, E>> + 'a>(self, fetch: impl Fn() -> F + 'a) -> &'a Memo<T> {
        self.async_node(T::default(), move || {
            let future = fetch();
            async move { future.await.map_err(|error| error.to_string()) }
        })
    }

    /// Wrap an async mutation as an [`Action`]. The future typically writes
    /// an optimistic value, awaits the server, and awaits [`refresh`] of the
    /// data it changed, so the transition ends when the truth has landed.
    pub fn action<I: 'a, F: Future<Output = ()> + 'a>(self, f: impl Fn(I) -> F + 'a) -> Action<'a, I> {
        let running = self.signal(0u32);
        let run: Box<dyn Fn(I) -> Pin<Box<dyn Future<Output = ()> + 'a>> + 'a> = Box::new(move |input| Box::pin(f(input)));
        Action { inner: self.alloc(ActionInner { run, running, scope: self.raw() }) }
    }

    /// A value that shows `source` except while an optimistic write
    /// overrides it. Writes made inside an [`Action`] revert when its
    /// transition ends.
    pub fn optimistic<T: Clone + PartialEq + 'a>(self, source: impl Fn() -> T + 'a) -> Optimistic<'a, T> {
        let overlay: &'a Signal<Option<T>> = self.signal(None);
        let shown = self.memo(move || match overlay.get() {
            Some(value) => value,
            None => source(),
        });
        let key = overlay.id;
        self.on_cleanup(move || {
            let gone: Vec<Box<dyn Fn()>> = OVERLAYS.with(|overlays| {
                let mut overlays = overlays.borrow_mut();
                let (gone, rest): (Vec<_>, Vec<_>) = overlays.drain(..).partition(|(_, owner, _)| *owner == key);
                *overlays = rest;
                gone.into_iter().map(|(_, _, revert)| revert).collect()
            });
            drop(gone);
        });
        Optimistic { overlay, shown }
    }
}

/// The async values `f` depends on, directly or through memos, and whether
/// `f` read a placeholder or a failure.
fn probe(f: impl FnOnce()) -> (Vec<NodeId>, bool) {
    rt(|rt| rt.probes.borrow_mut().push(Vec::new()));
    let ((), outcome) = capture(f);
    let read = rt(|rt| rt.probes.borrow_mut().pop().unwrap_or_default());
    let found = rt(|rt| rt.core.borrow().async_sources(read));
    (found, !outcome.is_ok())
}

/// Whether a change is in flight for what `f` reads: a value it depends on
/// has not resolved yet, or is being fetched again because an input
/// changed. A quiet [`refresh`] does not count. Reactive like any read.
pub fn is_pending<R>(f: impl FnOnce() -> R) -> bool {
    let (sources, unsettled) = probe(|| {
        f();
    });
    let mut pending = unsettled;
    for id in sources {
        let flag = rt(|rt| rt.core.borrow().aux(id));
        if let Some(flag) = flag
            && RawSignal::<bool>::from_id(flag).get().unwrap_or(false)
        {
            pending = true;
        }
    }
    pending
}

/// The value of `f`, or `None` while what it reads is not ready.
pub fn latest<R>(f: impl FnOnce() -> R) -> Option<R> {
    let (value, outcome) = capture(f);
    (!outcome.not_ready).then_some(value)
}

/// Fetch the async values `f` reads again, quietly: they keep their values
/// and `is_pending` stays false. The returned future completes when every
/// refetch has landed; it can be ignored.
pub fn refresh<R>(f: impl FnOnce() -> R) -> impl Future<Output = ()> {
    let (sources, _) = super::untrack(|| {
        probe(|| {
            f();
        })
    });
    let mut waiting = Vec::new();
    SILENT.with(|silent| silent.set(true));
    for id in sources {
        rt(|rt| {
            rt.set_state(id, State::Dirty);
            rt.recompute(id);
            rt.set_state(id, State::Clean);
        });
        if let Some(version) = rt(|rt| rt.with_data(id, |data| data.version)) {
            waiting.push((id, version));
        }
    }
    SILENT.with(|silent| silent.set(false));
    Landed { waiting }
}

struct Landed {
    waiting: Vec<(NodeId, u64)>,
}

impl Future for Landed {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let done = rt(|rt| self.waiting.iter().all(|&(id, version)| rt.with_data(id, |data| data.resolved >= version || data.version != version).unwrap_or(true)));
        if done {
            Poll::Ready(())
        } else {
            RESOLVE_WAITERS.with(|waiters| waiters.borrow_mut().push(cx.waker().clone()));
            Poll::Pending
        }
    }
}

struct ActionInner<'a, I> {
    run: Box<dyn Fn(I) -> Pin<Box<dyn Future<Output = ()> + 'a>> + 'a>,
    running: &'a Signal<u32>,
    scope: RawScope,
}

/// A mutation run as a transition: a `Copy` handle, made with
/// [`Scope::action`].
pub struct Action<'a, I> {
    inner: &'a ActionInner<'a, I>,
}

impl<I> Clone for Action<'_, I> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<I> Copy for Action<'_, I> {}

impl<'a, I> Action<'a, I> {
    /// Start the mutation. Optimistic writes made inside it revert when it
    /// completes.
    pub fn run(&self, input: I) {
        let transition = NEXT_TRANSITION.with(|next| {
            let id = next.get();
            next.set(id + 1);
            id
        });
        let future = (self.inner.run)(input);
        let running = self.inner.running;
        running.update(|count| *count += 1);
        // SAFETY: the task belongs to the action's scope, which holds what
        // the future borrows.
        unsafe {
            spawn_raw(
                Some(self.inner.scope),
                InTransition {
                    inner: Box::pin(async move {
                        future.await;
                        end_transition(transition);
                        running.update(|count| *count -= 1);
                    }),
                    transition: Some(transition),
                },
            )
        };
    }

    /// Whether a run of this action is in flight. Reactive.
    pub fn pending(&self) -> bool {
        self.inner.running.get() > 0
    }
}

fn end_transition(transition: u64) {
    let reverts: Vec<Box<dyn Fn()>> = OVERLAYS.with(|overlays| {
        let mut overlays = overlays.borrow_mut();
        let (done, rest): (Vec<_>, Vec<_>) = overlays.drain(..).partition(|(id, _, _)| *id == transition);
        *overlays = rest;
        done.into_iter().map(|(_, _, revert)| revert).collect()
    });
    for revert in reverts {
        revert();
    }
}

/// A value shown optimistically: a `Copy` handle, made with
/// [`Scope::optimistic`].
pub struct Optimistic<'a, T> {
    overlay: &'a Signal<Option<T>>,
    shown: &'a Memo<T>,
}

impl<T> Clone for Optimistic<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Optimistic<'_, T> {}

impl<'a, T: Clone + PartialEq> Optimistic<'a, T> {
    /// The shown value. Tracked.
    pub fn get(&self) -> T {
        self.shown.get()
    }

    /// Read the shown value in place. Tracked.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        self.shown.with(f)
    }

    /// Edit the shown value. Inside an action the edit reverts when the
    /// action's transition completes.
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        let mut draft = self.shown.get_untracked();
        f(&mut draft);
        self.set(draft);
    }

    pub fn set(&self, value: T) {
        self.overlay.set(Some(value));
        if let Some(transition) = TRANSITION.with(Cell::get) {
            let overlay = self.overlay;
            let revert: Box<dyn Fn() + 'a> = Box::new(move || overlay.set(None));
            // SAFETY: the entry is removed when the overlay's scope goes
            // (`Scope::optimistic`), before its memory is freed.
            let revert = unsafe { core::mem::transmute::<Box<dyn Fn() + 'a>, Box<dyn Fn()>>(revert) };
            OVERLAYS.with(|overlays| overlays.borrow_mut().push((transition, overlay.id, revert)));
        }
    }
}

#[allow(dead_code)]
fn _cx_is_scope(cx: Cx<'_>) -> Scope<'_, '_> {
    cx
}
