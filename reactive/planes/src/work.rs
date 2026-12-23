//! Owned work with no mutable context borrowed across a suspension.
use super::*;
use alloc::{rc::Rc, sync::Arc};
use core::{
    cell::{OnceCell, RefCell},
    future::Future,
    sync::atomic::{AtomicBool, Ordering},
};

type Abort = Box<dyn FnOnce() + Send>;
#[derive(Default)]
struct Signal {
    stopped: AtomicBool,
    callbacks: spin::Mutex<Hooks>,
}

#[derive(Default)]
struct Hooks {
    callbacks: Vec<Abort>,
    finished: bool,
}

/// A worker can check this between blocking operations or register an
/// abort hook for a transport. Dropping a token never cancels its owner.
#[derive(Clone, Default)]
pub struct Cancellation(Arc<Signal>);

impl Cancellation {
    /// Whether its owner has cancelled.
    pub fn is_cancelled(&self) -> bool {
        self.0.stopped.load(Ordering::Acquire)
    }

    /// Runs once, immediately if already cancelled. Called outside the lock.
    pub fn on_cancel(&self, f: impl FnOnce() + Send + 'static) {
        let mut callbacks = self.0.callbacks.lock();
        if self.is_cancelled() {
            drop(callbacks);
            f();
        } else if !callbacks.finished {
            callbacks.callbacks.push(Box::new(f));
        }
    }
}

/// Keep this guard in the future or subscription. Dropping it before
/// normal completion signals any worker which outlives its waiter.
pub struct CancelGuard(Option<Cancellation>);
impl Default for CancelGuard {
    fn default() -> Self {
        Self::new()
    }
}
impl CancelGuard {
    /// A guard with a signal of its own.
    pub fn new() -> Self {
        Self(Some(Cancellation::default()))
    }
    /// The signal, to hand to the worker.
    pub fn token(&self) -> Cancellation {
        self.0.as_ref().unwrap().clone()
    }
    /// The work is done: dropping the guard cancels nothing any more.
    pub fn finish(mut self) {
        if let Some(token) = self.0.take() {
            let mut hooks = token.0.callbacks.lock();
            hooks.finished = true;
            // Release captures outside the lock, including any token clones.
            let callbacks = core::mem::take(&mut hooks.callbacks);
            drop(hooks);
            drop(callbacks);
        }
    }
}
impl Drop for CancelGuard {
    fn drop(&mut self) {
        if let Some(token) = self.0.take() {
            token.0.stopped.store(true, Ordering::Release);
            let callbacks = core::mem::take(&mut token.0.callbacks.lock().callbacks);
            for f in callbacks {
                f();
            }
        }
    }
}

// A transaction already shares its journal or snapshot with the callback.
// Only allocate a thread-safe cancellation signal if a worker needs one.
pub(crate) struct Pending<T> {
    pub(crate) value: T,
    token: OnceCell<Cancellation>,
}

impl<T> Pending<T> {
    pub(crate) fn cancellation(&self) -> Cancellation {
        self.token.get_or_init(Cancellation::default).clone()
    }
}

pub(crate) struct PendingGuard<T, D: FnOnce(&T)>(Option<(Rc<Pending<T>>, D)>);

impl<T, D: FnOnce(&T)> PendingGuard<T, D> {
    pub(crate) fn new(value: T, discard: D) -> (Self, Rc<Pending<T>>) {
        let state = Rc::new(Pending {
            value,
            token: OnceCell::new(),
        });
        (Self(Some((state.clone(), discard))), state)
    }

    fn guard(state: &Rc<Pending<T>>) -> Option<CancelGuard> {
        // A mutation or draft can outlive the job, even as its result.
        // Its first *later* token must observe the same terminal state.
        (state.token.get().is_some() || Rc::strong_count(state) > 1)
            .then(|| CancelGuard(Some(state.cancellation())))
    }

    pub(crate) fn finish(mut self) -> Rc<Pending<T>> {
        let (state, _) = self.0.take().unwrap();
        if let Some(guard) = Self::guard(&state) {
            guard.finish();
        }
        state
    }
}

impl<T, D: FnOnce(&T)> Drop for PendingGuard<T, D> {
    fn drop(&mut self) {
        if let Some((state, discard)) = self.0.take() {
            // Signal workers before dropping pending write captures.
            drop(Self::guard(&state));
            discard(&state.value);
        }
    }
}

mod writes;
use writes::Writes;

/// Ordered, deferred writes. Captures can live for the owning scope.
/// No context reference is kept. A successful action applies the writes
/// to current state, so two concurrent increments compose.
pub struct Mutation<'a, C> {
    writes: Rc<Pending<RefCell<Option<Writes<'a, C>>>>>,
}
impl<'a, C> Mutation<'a, C> {
    /// Pass to a worker that must stop if the action is abandoned.
    pub fn cancellation(&self) -> Cancellation {
        self.writes.cancellation()
    }

    /// Apply a batch to a model or collection when this action succeeds.
    pub fn write(&mut self, apply: impl FnOnce(&mut C) + 'a) {
        self.enqueue(apply);
    }

    pub(crate) fn enqueue(&self, apply: impl FnOnce(&mut C) + 'a) {
        if let Some(batch) = self.writes.value.borrow_mut().as_mut() {
            batch.push(apply);
        }
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// Modify the current input immediately. A staged transaction runs the
    /// same operation against the current value at commit time.
    pub fn update<T, H: Under<B>>(&mut self, input: Input<T, H>, f: impl FnOnce(&mut T)) {
        f(&mut self[input]);
    }
}

impl<'a, B: Brand + 'a> Mutation<'a, Cx<Local, B>> {
    /// Writes `value` to `input` when the transaction commits.
    pub fn set<T: 'a, H: Under<B> + 'a>(&mut self, input: Input<T, H>, value: T) {
        self.write(move |cx| cx[input] = value);
    }
    /// Edits `input` in place when the transaction commits.
    pub fn update<T: 'a, H: Under<B> + 'a>(
        &mut self,
        input: Input<T, H>,
        f: impl FnOnce(&mut T) + 'a,
    ) {
        self.write(move |cx| cx.update(input, f));
    }
}

/// Adapt an infallible async closure for [`Cx::transaction`]. The action
/// starts immediately. Cancel it with [`Cx::cancel_action`] to discard writes.
pub fn staged<'a, B: Brand + 'a, F: Future<Output = ()> + 'a>(
    start: impl FnOnce(Mutation<'a, Cx<Local, B>>) -> F,
) -> impl FnOnce(&mut Cx<Local, B>) -> Action<B>
where
    Cx<Local, B>: Stage<'a, B>,
{
    try_staged(
        move |tx| {
            let future = start(tx);
            async move {
                future.await;
                Ok::<_, core::convert::Infallible>(())
            }
        },
        |_, _| {},
    )
}

/// Adapt fallible async work for [`Cx::transaction`]. On success, writes
/// and `done` run in one batch. On error, only `done` runs. Cancellation
/// discards the writes and skips `done`.
pub fn try_staged<'a, B: Brand + 'a, T, E, F: Future<Output = Result<T, E>> + 'a>(
    start: impl FnOnce(Mutation<'a, Cx<Local, B>>) -> F,
    done: impl FnOnce(&mut Cx<Local, B>, Result<T, E>) + 'a,
) -> impl FnOnce(&mut Cx<Local, B>) -> Action<B>
where
    Cx<Local, B>: Stage<'a, B>,
{
    move |cx| cx.atomic(start, done)
}

// Only the concrete brand determines how long a scheduled action can
// borrow. Keep that distinction here, outside the transaction machinery.
pub trait Stage<'a, B: Brand>: Sized {
    fn stage_action<T, F: Future<Output = T> + 'a>(
        &mut self,
        start: impl FnOnce(&mut Self) -> F,
        done: impl FnOnce(&mut Self, T) + 'a,
    ) -> Action<B>;
}

impl Stage<'static, Dynamic> for Cx<Local, Dynamic> {
    fn stage_action<T, F: Future<Output = T> + 'static>(
        &mut self,
        start: impl FnOnce(&mut Self) -> F,
        done: impl FnOnce(&mut Self, T) + 'static,
    ) -> Action<Dynamic> {
        self.action(start, done)
    }
}

impl<'r: 's, 's, 'p, A: crate::Around> Stage<'s, Fresh<'r, 's, 'p, A>> for Cx<Local, Fresh<'r, 's, 'p, A>> {
    fn stage_action<T, F: Future<Output = T> + 's>(
        &mut self,
        start: impl FnOnce(&mut Self) -> F,
        done: impl FnOnce(&mut Self, T) + 's,
    ) -> Action<Fresh<'r, 's, 'p, A>> {
        self.action(start, done)
    }
}

impl<'a, B: Brand + 'a> Cx<Local, B>
where
    Self: Stage<'a, B>,
{
    /// Shorthand for a fallible staged action. See [`try_staged`].
    pub fn atomic<T, E, F: Future<Output = Result<T, E>> + 'a>(
        &mut self,
        start: impl FnOnce(Mutation<'a, Self>) -> F,
        done: impl FnOnce(&mut Self, Result<T, E>) + 'a,
    ) -> Action<B> {
        self.atomic_with(|_, tx| start(tx), done)
    }

    /// Set up optimistic state synchronously, then stage ordinary
    /// writes in the future. The final callback runs in the same
    /// transaction and may join a resource reload.
    pub fn atomic_with<T, E, F: Future<Output = Result<T, E>> + 'a>(
        &mut self,
        start: impl FnOnce(&mut Self, Mutation<'a, Self>) -> F,
        done: impl FnOnce(&mut Self, Result<T, E>) + 'a,
    ) -> Action<B> {
        let (guard, writes) = PendingGuard::new(RefCell::new(Some(Writes::new())), |writes| {
            drop(writes.take());
        });
        let tx = Mutation { writes };
        self.stage_action(
            |cx| start(cx, tx),
            move |cx, result| {
                let writes = guard.finish();
                // Take even on error: a retained Mutation must neither keep
                // discarded captures alive nor accept writes after completion.
                let batch = writes.value.take().unwrap();
                if result.is_ok() {
                    batch.apply(cx);
                } else {
                    drop(batch);
                }
                done(cx, result);
            },
        )
    }
}
