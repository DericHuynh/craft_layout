//! Async work belonging to a component. A keyed request owns one child
//! scope, so cancellation reaches both the waiter and the producer.
use super::*;
use core::{cell::Cell, future::Future};
use craft_planes::{CancelGuard, host::RequestPhase};

/// Cancellable task or subscription owned by the current scope.
pub type TaskHandle<'b> = craft_planes::Task<Brand<'b>>;
/// An in-flight action, accepted by cancel_action.
pub type ActionHandle<'b> = craft_planes::Action<Brand<'b>>;
/// Ordered writes staged by an atomic UI action.
pub type Mutation<'b> = craft_planes::Mutation<'b, Ctx<'b>>;

/// Use `cx.transaction(staged(async move |mut tx| { ... }))` to publish
/// all writes together on completion. Cancel with `cx.cancel_action(handle)`.
pub fn staged<'b, F: Future<Output = ()> + 'b>(
    start: impl FnOnce(Mutation<'b>) -> F,
) -> impl FnOnce(&mut Ctx<'b>) -> ActionHandle<'b> {
    let run = craft_planes::staged(start);
    move |cx| {
        let handle = run(cx);
        DUE.with(|due| due.set(true));
        handle
    }
}

/// Like [`staged`], with a fallible future and a completion callback in
/// the initiating component. Only successful work commits its writes.
pub fn try_staged<'b, T: 'static, E: 'static, F: Future<Output = Result<T, E>> + 'b>(
    start: impl FnOnce(Mutation<'b>) -> F,
    done: impl FnOnce(&mut Ui<'b>, Result<T, E>) + 'b,
) -> impl FnOnce(&mut Ctx<'b>) -> ActionHandle<'b> {
    move |cx| ui(cx).atomic(start, done)
}

/// What a view reading the old answer should do when the key changes.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum ResourcePolicy {
    /// Keep the rendered result and its dependent labels together.
    #[default]
    Together,
    /// Let a view show a new query beside the last value.
    Deferred,
    /// Drop the old value immediately, e.g. when changing accounts.
    Clear,
}

pub(super) struct Latest<'b> {
    parent: Option<Scope<'b>>,
    child: Cell<Option<Child<'b>>>,
}

impl<'b> Latest<'b> {
    pub(super) fn new(cx: &mut Ui<'b>) -> &'b Self {
        let parent = cx.this();
        cx.alloc(Self {
            parent,
            child: Cell::new(None),
        })
    }

    fn replace(
        &self,
        cx: &mut Ui<'b>,
        run: impl for<'c> FnOnce(&mut Cx<Local, Fresh<'static, 'c, 'b>>, CancelGuard),
    ) {
        if let Some(old) = self.child.take() {
            cx.dispose(old);
        }
        let (child, ()) = scope_raw(cx, self.parent, move |cx| run(cx, CancelGuard::new()));
        self.child.set(Some(child));
    }

    pub(super) fn fetch<T: 'static, F: Future<Output = T> + 'b>(
        &self,
        cx: &mut Ui<'b>,
        build: impl FnOnce(Cancellation) -> F,
        publish: impl FnOnce(&mut Ctx<'b>, T) + 'b,
    ) {
        let parent = self.parent;
        self.replace(cx, move |cx, guard| {
            let future = build(guard.token());
            let task = cx.task(future, move |cx, result| {
                guard.finish();
                enter(cx.flat(), parent, |cx| publish(cx, result));
            });
            cx.on_cleanup(move |cx| cx.cancel(task));
        });
    }
}

/// A subscription's latest item and termination state. Errors can be
/// represented as Result items. An empty stream closes without a value.
pub struct Live<'b, T: 'static> {
    value: Input<'b, Option<T>>,
    closed: Input<'b, bool>,
    reloads: Input<'b, u64>,
}

impl<'b, T: 'static> Live<'b, T> {
    /// Most recent item for this key, retained after EOF.
    pub fn latest<'a, 'c>(&self, cx: &'a Ctx<'c>) -> Option<&'a T>
    where
        'b: 'c,
    {
        cx[self.value].as_ref()
    }
    /// The producer returned EOF.
    pub fn is_closed<'c>(&self, cx: &Ctx<'c>) -> bool
    where
        'b: 'c,
    {
        cx[self.closed]
    }
    /// Waiting for the first item of this subscription.
    pub fn is_loading<'c>(&self, cx: &Ctx<'c>) -> bool
    where
        'b: 'c,
    {
        !self.is_closed(cx) && self.latest(cx).is_none()
    }
    /// Drop the old producer and reopen this key.
    pub fn reload<'c>(&self, cx: &mut Ctx<'c>)
    where
        'b: 'c,
    {
        cx[self.reloads] += 1;
    }
}

impl<'b> Ui<'b> {
    /// Portable loading boundary. A missing value short-circuits with
    /// `?` instead of unwinding. Dependencies remain tracked.
    pub fn when_ready<T: PartialEq + 'b>(
        &mut self,
        content: impl Fn(&Ctx<'b>) -> Option<T> + 'b,
        fallback: impl Fn(&Ctx<'b>) -> T + 'b,
    ) -> Derived<'b, T> {
        self.0.when_ready(rule(content), rule(fallback))
    }

    /// Every item is delivered in order, including buffered items. The
    /// completion callback runs once on EOF, never on cancellation.
    pub fn subscribe<S: Stream + 'b>(
        &mut self,
        source: S,
        mut item: impl FnMut(&mut Self, S::Item) + 'b,
        closed: impl FnOnce(&mut Self) + 'b,
    ) -> TaskHandle<'b> {
        let scope = self.this();
        let contexts = captured();
        let end = contexts.clone();
        self.0.subscribe(
            source,
            move |cx, v| {
                with_contexts(contexts.clone(), || {
                    enter(cx, scope, |cx| item(cx, v));
                })
            },
            move |cx| {
                with_contexts(end, || {
                    enter(cx, scope, closed);
                })
            },
        )
    }

    /// Subscribe to a stream per key. The old producer is dropped before
    /// the next one starts. Use subscribe for lossless per-item callbacks.
    pub fn stream<K: PartialEq + Clone + 'static, S: Stream + 'b>(
        &mut self,
        key: impl Fn(&Ctx<'b>) -> K + 'b,
        open: impl Fn(K, Cancellation) -> S + 'b,
    ) -> &'b Live<'b, S::Item>
    where
        S::Item: 'static,
    {
        let value = self.input(None);
        let closed = self.input(false);
        let reloads = self.input(0u64);
        let running = Latest::new(self);
        self.effect(
            move |cx| (key(cx), cx[reloads]),
            move |cx, (k, _)| {
                cx[value] = None;
                cx[closed] = false;
                cx.request_phase(value, RequestPhase::Initial);
                let open = &open;
                running.replace(cx, move |cx, guard| {
                    let source = open(k, guard.token());
                    cx.subscribe(
                        source,
                        move |cx, item| {
                            cx[value] = Some(item);
                            cx.request_phase(value, RequestPhase::Ready);
                        },
                        move |cx| {
                            guard.finish();
                            cx[closed] = true;
                            cx.request_phase(value, RequestPhase::Ready);
                        },
                    );
                });
            },
        );
        self.alloc(Live {
            value,
            closed,
            reloads,
        })
    }

    /// Fetch a keyed value, signalling superseded and disposed workers.
    pub fn resource_cancellable<
        K: PartialEq + Clone + 'static,
        T: 'static,
        F: Future<Output = T> + 'b,
    >(
        &mut self,
        key: impl Fn(&Ctx<'b>) -> K + 'b,
        fetch: impl Fn(K, Cancellation) -> F + 'b,
    ) -> &'b Resource<'b, T> {
        self.resource_with_policy(key, ResourcePolicy::Together, fetch)
    }

    /// Select how previously committed data is shown when the key changes.
    pub fn resource_with_policy<
        K: PartialEq + Clone + 'static,
        T: 'static,
        F: Future<Output = T> + 'b,
    >(
        &mut self,
        key: impl Fn(&Ctx<'b>) -> K + 'b,
        policy: ResourcePolicy,
        fetch: impl Fn(K, Cancellation) -> F + 'b,
    ) -> &'b Resource<'b, T> {
        let value = self.input(None);
        let pending = self.input(true);
        let reloads = self.input(0u64);
        let joined: &'b Cell<Option<craft_planes::Joined>> = self.alloc(Cell::new(None));
        let running = Latest::new(self);
        let key = self.derive(key);
        // A reload during a key change must still hold the new key.
        // Compare with the last published key, not the last attempted one.
        let committed = self.alloc(RefCell::new(None));
        self.request_phase(value, RequestPhase::Initial);
        self.effect(
            move |cx| (cx.unheld(|cx| cx[key].clone()), cx[reloads]),
            move |cx, (k, _)| {
                let changed = committed.borrow().as_ref() != Some(&k);
                let answer_key = k.clone();
                if changed && policy == ResourcePolicy::Clear {
                    cx[value] = None;
                }
                let phase = if cx[value].is_none() {
                    RequestPhase::Initial
                } else if !changed {
                    RequestPhase::Refreshing
                } else if policy == ResourcePolicy::Deferred {
                    RequestPhase::Deferred
                } else {
                    RequestPhase::Replacing
                };
                if phase == RequestPhase::Replacing {
                    cx.replace_request(value, key);
                } else {
                    cx.request_phase(value, phase);
                }
                cx[pending] = true;
                running.fetch(
                    cx,
                    |cancel| fetch(k, cancel),
                    move |cx, v| {
                        committed.replace(Some(answer_key));
                        cx[value] = Some(v);
                        cx[pending] = false;
                        cx.request_phase(value, RequestPhase::Ready);
                        if let Some(j) = joined.take() {
                            cx.leave_action(j);
                        }
                    },
                );
            },
        );
        self.on_cleanup(move |cx| {
            cx.request_phase(value, RequestPhase::Ready);
            if let Some(j) = joined.take() {
                cx.leave_action(j);
            }
        });
        self.alloc(Resource {
            value,
            pending,
            reloads,
            joined,
        })
    }

    /// A cancellable task for a blocking worker or an abortable transport.
    pub fn spawn_cancellable<T: 'static, F: Future<Output = T> + 'b>(
        &mut self,
        start: impl FnOnce(Cancellation) -> F,
        done: impl FnOnce(&mut Self, T) + 'b,
    ) -> TaskHandle<'b> {
        let guard = CancelGuard::new();
        self.spawn_task(start(guard.token()), move |cx, v| {
            guard.finish();
            done(cx, v);
        })
    }

    /// First poll happens inline. Keep blocking work off the UI thread.
    pub fn spawn_task<T: 'static>(
        &mut self,
        future: impl Future<Output = T> + 'b,
        done: impl FnOnce(&mut Ui<'b>, T) + 'b,
    ) -> TaskHandle<'b> {
        let this = self.this();
        let contexts = captured();
        let task = self.0.task(future, move |cx, v| {
            with_contexts(contexts, || {
                enter(cx, this, |cx| done(cx, v));
            })
        });
        if this.is_some() {
            self.0.on_cleanup(move |cx| cx.cancel(task));
        }
        DUE.with(|due| due.set(true));
        task
    }

    /// A cancellable action with the original immediate-start semantics.
    pub fn start_action<T: 'static, F: Future<Output = T> + 'b>(
        &mut self,
        start: impl FnOnce(&mut Ui<'b>) -> F,
        done: impl FnOnce(&mut Ui<'b>, T) + 'b,
    ) -> ActionHandle<'b> {
        let this = self.this();
        let contexts = captured();
        let handle = self.0.action(
            move |cx| start(ui(cx)),
            move |cx, v| {
                with_contexts(contexts, || {
                    enter(cx, this, |cx| done(cx, v));
                })
            },
        );
        DUE.with(|due| due.set(true));
        handle
    }

    /// Stage writes across any number of awaits. Publish once on Ok.
    pub fn atomic<T: 'static, E: 'static, F: Future<Output = Result<T, E>> + 'b>(
        &mut self,
        start: impl FnOnce(Mutation<'b>) -> F,
        done: impl FnOnce(&mut Self, Result<T, E>) + 'b,
    ) -> ActionHandle<'b> {
        self.atomic_with(move |_, tx| start(tx), done)
    }

    /// The start hook can display optimistic state before the first await.
    pub fn atomic_with<T: 'static, E: 'static, F: Future<Output = Result<T, E>> + 'b>(
        &mut self,
        start: impl FnOnce(&mut Self, Mutation<'b>) -> F,
        done: impl FnOnce(&mut Self, Result<T, E>) + 'b,
    ) -> ActionHandle<'b> {
        let this = self.this();
        let contexts = captured();
        let handle = self.0.atomic_with(
            move |cx, tx| start(ui(cx), tx),
            move |cx, v| {
                with_contexts(contexts, || {
                    enter(cx, this, |cx| done(cx, v));
                })
            },
        );
        DUE.with(|due| due.set(true));
        handle
    }
}
