//! Opt-in transaction handle for local contexts. The closure result selects
//! the storage at compile time. Use `sync` or `schedule` to force a route.
//!
//! ```
//! craft_planes::root(|cx| {
//!     let count = cx.input(0);
//!     let n = cx.unified().transaction(|tx| {
//!         tx.set(count, 41);
//!         tx.get(count)
//!     });
//!     assert_eq!(n, 41);
//!     cx.unified().transaction(async move |tx| {
//!         let delta = async { 1 }.await;
//!         tx.update(count, move |n| *n += delta);
//!     });
//!     assert_eq!(cx[count], 42);
//! });
//! ```
//!
//! A borrowed read must finish before the next mutation.
//!
//! ```compile_fail
//! craft_planes::root(|cx| {
//!     let n = cx.input(0);
//!     cx.unified().transaction(|tx| {
//!         let leaked = tx.read(|cx| &cx[n]);
//!         tx.set(n, 4);
//!         assert_eq!(*leaked, 0);
//!     });
//! });
//! ```
//!
//! To read private edits across awaits, select inputs with `snapshot`.
//!
//! ```
//! craft_planes::root(|cx| {
//!     let x = cx.input(3);
//!     let y = cx.input(String::from("old"));
//!     let receipt = cx.unified().snapshot(x).and(y).transaction(async move |tx| {
//!         tx.update(x, |n| *n += 1);
//!         let n = async { tx.get(x) }.await;
//!         tx.set(y, n.to_string());
//!         assert_eq!(&*tx.borrow(y), "4");
//!     });
//!     assert_eq!(receipt.take(), Some(Ok(())));
//!     assert_eq!(cx[y], "4");
//! });
//! ```
//!
//! The default write queue has no graph to read, even before the first await.
//!
//! ```compile_fail
//! craft_planes::root(|cx| {
//!     let n = cx.input(0);
//!     cx.unified().transaction(async move |tx| {
//!         let snapshot = tx.get(n);
//!         tx.set(n, snapshot + 1);
//!     });
//! });
//! ```
mod snapshot;
use super::{
    Action, Brand, Cancellation, Cx, Input, Later, Local, Mutation, Now, Settable, Under, staged,
    try_staged, work::Stage,
};
use alloc::rc::Rc;
use core::{
    cell::{Cell, Ref, RefCell},
    future::Future,
    marker::PhantomData,
    ops::Index,
};
pub use snapshot::{Draft, Snapshot, SnapshotError};

/// A temporary adapter. The existing `Cx::transaction` still accepts a
/// mutable context and returns any value, including unscheduled futures.
pub struct Unified<'c, B: Brand>(&'c mut Cx<Local, B>);

impl<B: Brand> Cx<Local, B> {
    /// Try the owned transaction API without changing ordinary transaction calls.
    #[doc(hidden)]
    pub fn unified(&mut self) -> Unified<'_, B> {
        Unified(self)
    }
}

impl<B: Brand> Unified<'_, B> {
    /// Ordinary movable results return directly. Async closures return
    /// `()` or `Result<T,E>` and run as cancellable actions. Use [`Self::sync`]
    /// for a pinned result or [`Self::schedule`] for an `Unpin` future.
    pub fn transaction<'a, K, R>(
        &mut self,
        run: impl for<'s> FnOnce(Tx<B, K::Storage<&'s mut Cx<Local, B>>>) -> R,
    ) -> R::Output
    where
        B: 'a,
        Cx<Local, B>: Stage<'a, B>,
        K: Route<'a, B>,
        R: Dispatch<'a, B, K>,
    {
        R::run(self.0, run)
    }

    /// Run immediately and return any type, even a future, without scheduling it.
    pub fn sync<R>(&mut self, run: impl FnOnce(Tx<B, Direct<'_, B>>) -> R) -> R {
        self.0.transaction(|cx| run(Tx::new(RefCell::new(cx))))
    }

    /// Schedule a future explicitly, including named futures like `Ready`.
    pub fn schedule<'a, F>(
        &mut self,
        run: impl FnOnce(Tx<B, Queued<'a, B>>) -> F,
    ) -> <F::Output as Finish<'a, B>>::Handle
    where
        B: 'a,
        Cx<Local, B>: Stage<'a, B>,
        F: Future + 'a,
        F::Output: Finish<'a, B>,
    {
        F::Output::launch(self.0, move |queue| run(Tx::new(queue)))
    }

    /// Deliver an async result during the commit instead of storing a receipt.
    pub fn try_transaction<'a, T, E, F>(
        &mut self,
        run: impl FnOnce(Tx<B, Queued<'a, B>>) -> F,
        done: impl FnOnce(&mut Cx<Local, B>, Result<T, E>) + 'a,
    ) -> Action<B>
    where
        B: 'a,
        Cx<Local, B>: Stage<'a, B>,
        F: Future<Output = Result<T, E>> + 'a,
    {
        self.0
            .transaction(try_staged(move |queue| run(Tx::new(queue)), done))
    }
}

/// Only direct transactions hold a graph borrow. A future owns its write
/// queue even before it is first polled.
pub struct Tx<B: Brand, S> {
    storage: S,
    brand: PhantomData<B>,
}

impl<B: Brand, S> Tx<B, S> {
    fn new(storage: S) -> Self {
        Self {
            storage,
            brand: PhantomData,
        }
    }

    /// Apply a change now or queue it for commit. Inside the callback use
    /// its `cx` for all accesses, since the graph is exclusively borrowed.
    pub fn write<'w>(&self, apply: impl FnOnce(&mut Cx<Local, B>) + 'w)
    where
        S: Write<'w, B>,
    {
        self.storage.apply(apply);
    }

    /// Uses the same equality cutoff as `Cx::set`.
    pub fn set<'w, H: Settable<B> + 'w>(&self, handle: H, value: H::Value)
    where
        S: Write<'w, B>,
        H::Value: 'w,
    {
        self.write(move |cx| cx.set(handle, value));
    }

    /// Edits `input` in place, now or at the commit.
    pub fn update<'w, T: 'w, H: Under<B> + 'w>(
        &self,
        input: Input<T, H>,
        update: impl FnOnce(&mut T) + 'w,
    ) where
        S: Write<'w, B>,
    {
        self.write(move |cx| cx.update(input, update));
    }
}

type Direct<'s, B> = RefCell<&'s mut Cx<Local, B>>;
type Queued<'a, B> = Mutation<'a, Cx<Local, B>>;

impl<B: Brand> Tx<B, Direct<'_, B>> {
    /// Read current graph state without cloning it. References to it cannot
    /// outlive the callback or overlap a write. Calling a mutating method on
    /// the same handle inside this callback panics, as with `RefCell`.
    pub fn read<R>(&self, read: impl FnOnce(&Cx<Local, B>) -> R) -> R {
        read(&self.storage.borrow())
    }

    /// Borrow a value without cloning. Drop the guard before writing.
    pub fn borrow<H, T>(&self, handle: H) -> Ref<'_, T>
    where
        Cx<Local, B>: Index<H, Output = T>,
    {
        Ref::map(self.storage.borrow(), |cx| &cx[handle])
    }

    /// Copy a small value. Use `borrow` for non-Copy values.
    pub fn get<H, T: Copy>(&self, handle: H) -> T
    where
        Cx<Local, B>: Index<H, Output = T>,
    {
        self.read(|cx| cx[handle])
    }
}

impl<B: Brand> Tx<B, Queued<'_, B>> {
    /// Tells work outside the transaction that it was cancelled.
    pub fn cancellation(&self) -> Cancellation {
        self.storage.cancellation()
    }
}

#[doc(hidden)]
pub trait Write<'w, B: Brand> {
    fn apply(&self, f: impl FnOnce(&mut Cx<Local, B>) + 'w);
}
impl<'w, B: Brand> Write<'w, B> for Direct<'_, B> {
    fn apply(&self, f: impl FnOnce(&mut Cx<Local, B>) + 'w) {
        f(&mut self.borrow_mut());
    }
}
impl<'w, B: Brand> Write<'w, B> for Queued<'w, B> {
    fn apply(&self, f: impl FnOnce(&mut Cx<Local, B>) + 'w) {
        self.enqueue(f);
    }
}

// Keep the borrow inside the type parameter. The async projection ignores
// it entirely so the future has no lifetime tied to the call.
#[doc(hidden)]
pub trait Route<'a, B: Brand> {
    type Storage<C>;
}
impl<'a, B: Brand> Route<'a, B> for Now {
    type Storage<C> = RefCell<C>;
}
impl<'a, B: Brand + 'a> Route<'a, B> for Later {
    type Storage<C> = Queued<'a, B>;
}

#[doc(hidden)]
pub trait Dispatch<'a, B: Brand, K: Route<'a, B>>: Sized {
    type Output;
    fn run(
        cx: &mut Cx<Local, B>,
        run: impl for<'s> FnOnce(Tx<B, K::Storage<&'s mut Cx<Local, B>>>) -> Self,
    ) -> Self::Output;
}
impl<'a, B: Brand, T: Unpin> Dispatch<'a, B, Now> for T {
    type Output = T;
    fn run(cx: &mut Cx<Local, B>, run: impl FnOnce(Tx<B, Direct<'_, B>>) -> Self) -> T {
        cx.unified().sync(run)
    }
}
impl<'a, B: Brand + 'a, F: Future + 'a> Dispatch<'a, B, Later> for F
where
    Cx<Local, B>: Stage<'a, B>,
    F::Output: Finish<'a, B>,
{
    type Output = <F::Output as Finish<'a, B>>::Handle;
    fn run(cx: &mut Cx<Local, B>, run: impl FnOnce(Tx<B, Queued<'a, B>>) -> Self) -> Self::Output {
        cx.unified().schedule(run)
    }
}

#[doc(hidden)]
pub trait Finish<'a, B: Brand>: Sized {
    type Handle;
    fn launch<F: Future<Output = Self> + 'a>(
        cx: &mut Cx<Local, B>,
        start: impl FnOnce(Queued<'a, B>) -> F,
    ) -> Self::Handle;
}
impl<'a, B: Brand + 'a> Finish<'a, B> for ()
where
    Cx<Local, B>: Stage<'a, B>,
{
    type Handle = Action<B>;
    fn launch<F: Future<Output = Self> + 'a>(
        cx: &mut Cx<Local, B>,
        start: impl FnOnce(Queued<'a, B>) -> F,
    ) -> Self::Handle {
        cx.transaction(staged(start))
    }
}

/// A fallible action retains its result until taken. Dropping the receipt
/// leaves the action running. Cancel with `cx.cancel_action(receipt.action)`.
#[must_use = "check the result of the fallible transaction"]
pub struct Receipt<B: Brand, T, E> {
    /// The action that runs it.
    pub action: Action<B>,
    result: Rc<Cell<Option<Result<T, E>>>>,
}
impl<B: Brand, T, E> Receipt<B, T, E> {
    /// True while the action owns its completion callback.
    pub fn is_pending(&self) -> bool {
        Rc::strong_count(&self.result) > 1
    }
    /// None before completion, after cancellation or after a previous take.
    pub fn take(&self) -> Option<Result<T, E>> {
        self.result.take()
    }
}

impl<'a, B: Brand + 'a, T: 'a, E: 'a> Finish<'a, B> for Result<T, E>
where
    Cx<Local, B>: Stage<'a, B>,
{
    type Handle = Receipt<B, T, E>;
    fn launch<F: Future<Output = Self> + 'a>(
        cx: &mut Cx<Local, B>,
        start: impl FnOnce(Queued<'a, B>) -> F,
    ) -> Self::Handle {
        let result = Rc::new(Cell::new(None));
        let out = result.clone();
        let action = cx.transaction(try_staged(start, move |_, r| out.set(Some(r))));
        Receipt { action, result }
    }
}
