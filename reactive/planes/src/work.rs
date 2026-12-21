//! Owned work with no mutable context borrowed across a suspension.
use super::*;
use alloc::{rc::Rc, sync::Arc};
use core::{
    cell::RefCell,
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
    pub fn new() -> Self {
        Self(Some(Cancellation::default()))
    }
    pub fn token(&self) -> Cancellation {
        self.0.as_ref().unwrap().clone()
    }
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

type Writes<'a, C> = Vec<Box<dyn FnOnce(&mut C) + 'a>>;

/// Ordered, deferred writes. Captures can live for the owning scope.
/// No context reference is kept. A successful action applies the writes
/// to current state, so two concurrent increments compose.
pub struct Mutation<'a, C> {
    writes: Rc<RefCell<Writes<'a, C>>>,
    cancellation: Cancellation,
}
impl<'a, C> Mutation<'a, C> {
    /// Pass to a worker that must stop if the action is abandoned.
    pub fn cancellation(&self) -> Cancellation {
        self.cancellation.clone()
    }

    /// Apply a batch to a model or collection when this action succeeds.
    pub fn write(&mut self, apply: impl FnOnce(&mut C) + 'a) {
        self.enqueue(apply);
    }

    pub(crate) fn enqueue(&self, apply: impl FnOnce(&mut C) + 'a) {
        self.writes.borrow_mut().push(Box::new(apply));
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
    pub fn set<T: 'a, H: Under<B> + 'a>(&mut self, input: Input<T, H>, value: T) {
        self.write(move |cx| cx[input] = value);
    }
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

impl<'r: 's, 's, 'p> Stage<'s, Fresh<'r, 's, 'p>> for Cx<Local, Fresh<'r, 's, 'p>> {
    fn stage_action<T, F: Future<Output = T> + 's>(
        &mut self,
        start: impl FnOnce(&mut Self) -> F,
        done: impl FnOnce(&mut Self, T) + 's,
    ) -> Action<Fresh<'r, 's, 'p>> {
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
        let writes = Rc::new(RefCell::new(Vec::new()));
        let guard = CancelGuard::new();
        let tx = Mutation {
            writes: writes.clone(),
            cancellation: guard.token(),
        };
        self.stage_action(
            |cx| start(cx, tx),
            move |cx, result| {
                guard.finish();
                if result.is_ok() {
                    let batch = core::mem::take(&mut *writes.borrow_mut());
                    for apply in batch {
                        apply(cx);
                    }
                }
                done(cx, result);
            },
        )
    }
}
