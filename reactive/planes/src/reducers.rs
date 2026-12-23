//! Composable, whole-input folds for Rust iterators and Craft collections.
//!
//! ```
//! use craft_planes::reducers::{count, sum, FoldWith, Reducer, Retract};
//! let rows = ["3", "7", "-2"];
//! let stats = rows.into_iter().map(|s| s.parse::<i64>().unwrap())
//!     .filter(|x| *x > 0).fold_with(sum().fanout(count()));
//! assert_eq!(stats, (10, 2));
//!
//! // A caller that already has old/new rows can retain just the state.
//! let mut live = sum().fanout(count()).maintain(|s: &str| {
//!     s.parse::<i64>().ok().filter(|x| *x > 0)
//! });
//! assert_eq!(live.apply([(None, Some("3")), (None, Some("7"))]), stats);
//! assert_eq!(live.apply([(Some("7"), Some("-2"))]), (3, 1));
//! ```
//!
//! For a Craft collection use `rows.incremental_iter().map(...).fold_with(cx, reducer)`.
//! The graph supplies old/new items and publishes one derived value. Ordinary
//! transaction reads still see prior writes. Effects run after the batch.

use crate::{Agg, Brand, Cx, Mode};
use core::{marker::PhantomData, ops::Add};

/// An independent left fold. Keep all changing state in the accumulator.
/// Both sides of a fanout borrow each accepted item in source order.
pub trait Reducer {
    /// What it folds.
    type Item;
    /// What it has folded so far.
    type State;
    /// The fold of nothing.
    fn start(&self) -> Self::State;
    /// Folds one more item in.
    fn push(&self, state: &mut Self::State, item: &Self::Item);

    /// This and `right`, over the same items in one pass: a pair of states.
    fn fanout<R: Reducer<Item = Self::Item>>(self, right: R) -> Pair<Self, R>
    where
        Self: Sized,
    {
        Pair(self, right)
    }
}

/// Opt in only for order-independent reductions. Removing a present item
/// must undo its contribution regardless of subsequent additions.
/// Pairing a retractable count with a one-shot reducer remains one-shot.
///
/// ```compile_fail
/// use craft_planes::reducers::{count, sum, Reducer, Retract};
/// // Floating-point addition cannot reliably undo an earlier contribution.
/// let _ = sum::<f64>().fanout(count()).maintain(|value: &f64| Some(*value));
/// ```
pub trait Retract: Reducer {
    /// Takes out an item pushed before.
    fn remove(&self, state: &mut Self::State, item: &Self::Item);

    /// Start empty. The same row must always produce the same contribution,
    /// including rejection (`None`). Interior mutability can violate this
    /// contract even for an `Fn`.
    fn maintain<Row: ?Sized, F>(self, transform: F) -> Maintained<Self, F, Row>
    where
        Self: Sized,
        Self::State: Copy,
        F: Fn(&Row) -> Option<Self::Item>,
    {
        Maintained {
            state: self.start(),
            reducer: self,
            transform,
            row: PhantomData,
        }
    }
}

/// A statically dispatched product of two reductions, nestable via fanout.
pub struct Pair<L, R>(L, R);

impl<L: Reducer, R: Reducer<Item = L::Item>> Reducer for Pair<L, R> {
    type Item = L::Item;
    type State = (L::State, R::State);
    fn start(&self) -> Self::State {
        (self.0.start(), self.1.start())
    }
    #[inline]
    fn push(&self, state: &mut Self::State, item: &Self::Item) {
        self.0.push(&mut state.0, item);
        self.1.push(&mut state.1, item);
    }
}
impl<L: Retract, R: Retract<Item = L::Item>> Retract for Pair<L, R> {
    #[inline]
    fn remove(&self, state: &mut Self::State, item: &Self::Item) {
        self.0.remove(&mut state.0, item);
        self.1.remove(&mut state.1, item);
    }
}

/// Use the iterator's own fold so adapters can fuse with the consumer.
pub trait FoldWith: Iterator + Sized {
    /// Folds every item with `reducer`.
    #[inline]
    fn fold_with<R: Reducer<Item = Self::Item>>(self, reducer: R) -> R::State {
        self.fold(reducer.start(), |mut state, item| {
            reducer.push(&mut state, &item);
            state
        })
    }
}
impl<I: Iterator> FoldWith for I {}

/// Addition from the default value. Retractions are enabled for i64 sums.
/// All intermediate sums and differences must fit, including during a batch.
pub struct Sum<T>(PhantomData<fn(T)>);
/// Construct a sum reducer. The accumulator type follows the input.
pub fn sum<T>() -> Sum<T> {
    Sum(PhantomData)
}
impl<T: Copy + Default + Add<Output = T>> Reducer for Sum<T> {
    type Item = T;
    type State = T;
    fn start(&self) -> T {
        T::default()
    }
    #[inline]
    fn push(&self, state: &mut T, item: &T) {
        *state = *state + *item;
    }
}
impl Retract for Sum<i64> {
    #[inline]
    fn remove(&self, state: &mut i64, item: &i64) {
        *state -= *item;
    }
}

/// Number of accepted items. The count must fit in usize.
pub struct Count<T>(PhantomData<fn(T)>);
/// Construct a count reducer for any item type.
pub fn count<T>() -> Count<T> {
    Count(PhantomData)
}
impl<T> Reducer for Count<T> {
    type Item = T;
    type State = usize;
    fn start(&self) -> usize {
        0
    }
    #[inline]
    fn push(&self, state: &mut usize, _: &T) {
        *state += 1;
    }
}
impl<T> Retract for Count<T> {
    #[inline]
    fn remove(&self, state: &mut usize, _: &T) {
        *state -= 1;
    }
}

/// Batch consumer for a trusted change stream. No row history is stored.
/// Old rows must match the current collection, including earlier batch edits.
pub struct Maintained<R: Reducer, F, Row: ?Sized> {
    state: R::State,
    reducer: R,
    transform: F,
    row: PhantomData<fn(&Row)>,
}

impl<R, F, Row: ?Sized> Maintained<R, F, Row>
where
    R: Retract,
    R::State: Copy,
    F: Fn(&Row) -> Option<R::Item>,
{
    /// The fold of the rows as they are now.
    pub fn value(&self) -> R::State {
        self.state
    }

    /// Apply (old, new) pairs in order. An absent side is skipped.
    /// Publish once on normal completion, even for a lazy edit iterator.
    #[inline]
    pub fn apply<'a>(
        &mut self,
        edits: impl IntoIterator<Item = (Option<&'a Row>, Option<&'a Row>)>,
    ) -> R::State
    where
        Row: 'a,
    {
        let mut next = self.state;
        for (old, new) in edits {
            if let Some(v) = old.and_then(&self.transform) {
                self.reducer.remove(&mut next, &v);
            }
            if let Some(v) = new.and_then(&self.transform) {
                self.reducer.push(&mut next, &v);
            }
        }
        self.state = next;
        next
    }
}

/// Reuse both existing graph sinks, including their dependency tracking.
pub(crate) struct Sink<R>(pub R);
impl<M: Mode, B: Brand, K, R: Retract> Agg<M, B, K, R::Item> for Sink<R>
where
    R::State: Copy + PartialEq,
{
    type Acc = R::State;
    type Out = R::State;
    fn fresh(&mut self) -> Self::Acc {
        self.0.start()
    }
    fn reset(&self, acc: &mut Self::Acc) {
        *acc = self.0.start();
    }
    #[inline]
    fn add(&self, _: &Cx<M, B>, acc: &mut Self::Acc, _: u32, _: &K, t: &R::Item) {
        self.0.push(acc, t);
    }
    #[inline]
    fn sub(&self, _: &Cx<M, B>, acc: &mut Self::Acc, _: u32, _: &K, t: &R::Item) {
        self.0.remove(acc, t);
    }
    fn out(&self, acc: &Self::Acc) -> Self::Out {
        *acc
    }
}
