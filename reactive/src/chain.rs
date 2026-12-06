//! Incremental iteration over a collection: `items.iter()`, then stages
//! (`map`, `filter`, `filter_map`, `sort_by`, `unordered`), then a
//! consumer that makes a cell kept up to date entry by entry.
//!
//! A chain carries its order in its type (`PIPELINES.md` §3a): key order
//! by default, `SortedBy<S>` after `sort_by`, `Unordered` after
//! `unordered`. Stages keep the order they find; consumers choose by it:
//! positional ones (`first`, `last`, `nth`, `position`, `take`) exist only
//! on an ordered chain, `max`/`min` break ties by key on one and by slot on
//! an unordered one, and `collect` makes a keyed collection in key order
//! and a bag (a dense vector, swap-back removal) unordered.
//!
//! A chain's stages become one closure, run per entry by one node, an
//! entry tracked on its own for the cells its run read: an entry re-runs
//! when its source entry or a cell it read changes. Consumers hear which
//! entries changed and cost what changed: O(1) for sums and counts, O(1)
//! for `max`/`min` until the winner leaves, O(log n) for positions
//! (sorted blocks).
//!
//! Chains take a builder: a root's `Cx`, whose cells live as long as the
//! root, or a scope (`Scoped`), whose cells go when it ends.

use crate::{Collection, Cx, Derived, Keyed, Projection};
use core::iter::Sum;
use core::ops::{AddAssign, SubAssign};
use core::marker::PhantomData;

/// What a chain's consumers make cells in: a root (`Cx`) or a scope
/// (`Scoped`), which owns what it installs. An implementation detail of
/// the chains.
pub trait Build<'h, 's, 'env> {
    /// Owns `pipeline`, gives it a node, and runs it once.
    #[doc(hidden)]
    fn __install<P: Pipeline<'s, 'env> + 'h>(&mut self, pipeline: P) -> &'h P where 'env: 's;
}

/// Key order: a chain's default. Ties break by key; positions are by key.
pub struct KeyOrder;

/// Sorted by a key `S` ([`Chain::sort_by`]), then by key.
pub struct SortedBy<S>(PhantomData<fn() -> S>);

/// No order ([`Chain::unordered`]): results are those of a computation from
/// scratch as a set; ties break by storage slot; `collect` makes a bag.
pub struct Unordered;

/// A chain's order. An implementation detail of the chains.
#[doc(hidden)]
pub trait Order {
    /// What an item carries for the order: the sort key (owned, as sort
    /// keys are: numbers, strings, enums), the item itself for a
    /// comparator's order, or nothing. Compared by the chain's `Rank`.
    type Key: Clone + PartialEq + 'static;
    /// How ties break.
    type Ties: Ties + 'static;
}
impl Order for KeyOrder { type Key = (); type Ties = ByKey; }
impl<S: Clone + PartialEq + 'static> Order for SortedBy<S> { type Key = S; type Ties = ByKey; }
impl<W: Clone + PartialEq + 'static> Order for SortedWith<W> { type Key = W; type Ties = ByKey; }
impl Order for Unordered { type Key = (); type Ties = BySlot; }

/// An order with positions: key order, or sorted.
#[doc(hidden)]
pub trait Positional: Order {}
impl Positional for KeyOrder {}
impl<S: Clone + PartialEq + 'static> Positional for SortedBy<S> {}
impl<W: Clone + PartialEq + 'static> Positional for SortedWith<W> {}

/// Sorted by a comparator ([`Chain::sort_by`]), then by key.
pub struct SortedWith<W>(PhantomData<fn() -> W>);

/// How two values compare for an order, `max` or `min`: by their own
/// `Ord` (`Natural`), a key's (`KeyRank`), or a comparator's
/// (`CmpRank`). An implementation detail of the chains.
#[doc(hidden)]
pub trait Rank<A> {
    #[doc(hidden)]
    fn rank(&self, a: &A, b: &A) -> core::cmp::Ordering;
}
/// By the values' own `Ord`.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct Natural;
impl<A: Ord> Rank<A> for Natural { #[inline] fn rank(&self, a: &A, b: &A) -> core::cmp::Ordering { a.cmp(b) } }
/// By a key of each value.
#[doc(hidden)]
#[derive(Clone)]
pub struct KeyRank<F>(F);
impl<A, S: Ord, F: Fn(&A) -> S> Rank<A> for KeyRank<F> { #[inline] fn rank(&self, a: &A, b: &A) -> core::cmp::Ordering { (self.0)(a).cmp(&(self.0)(b)) } }
/// By a comparator.
#[doc(hidden)]
#[derive(Clone)]
pub struct CmpRank<F>(F);
impl<A, F: Fn(&A, &A) -> core::cmp::Ordering> Rank<A> for CmpRank<F> { #[inline] fn rank(&self, a: &A, b: &A) -> core::cmp::Ordering { (self.0)(a, b) } }

/// What `product` needs, all std: the empty product (`Product`, as
/// `Iterator::product`), multiplication by reference, `Clone` and
/// `PartialEq`. Implemented for every such type: never by hand.
pub trait Multipliable: core::iter::Product + Clone + PartialEq where for<'a> &'a Self: core::ops::Mul<&'a Self, Output = Self> {}
impl<T: core::iter::Product + Clone + PartialEq> Multipliable for T where for<'a> &'a T: core::ops::Mul<&'a T, Output = T> {}

/// What `sum` needs, all std: the empty sum (`Sum`, as `Iterator::sum`),
/// an item put in (`+=` by reference) and taken out (`-=`), and `Clone`
/// and `PartialEq` for the total. Implemented for every such type (all
/// std numbers, and a user's type implementing those): never by hand.
pub trait Summable: Sum + for<'a> AddAssign<&'a Self> + for<'a> SubAssign<&'a Self> + Clone + PartialEq {}
impl<T: Sum + for<'a> AddAssign<&'a T> + for<'a> SubAssign<&'a T> + Clone + PartialEq> Summable for T {}

/// A collection's entries as an incremental iterator, as `Iterator` is in
/// std: adapters (`map`, `filter`, `filter_map`, `sort_by`, `unordered`,
/// `take`) are structs implementing it, and consumers (`collect`, `sum`,
/// `count`, `max`, `min`, `first`, `last`, `nth`, `position`) make a cell
/// kept up to date entry by entry. A trait, so chains can be returned
/// (`impl Chain<..>`), extended (a user trait with a blanket impl over
/// `Chain`, as itertools extends `Iterator`), cloned into the several
/// consumers a component builds, or passed by reference (`&C` is a chain).
///
/// ```
/// use craft_reactive::{Chain, Keyed};
///
/// /// A user's own adapter, on any chain of prices.
/// trait Dear<'h, 's, 'env>: Chain<'h, 's, 'env, Item = u32> {
///     fn dear(self) -> impl Chain<'h, 's, 'env, Key = Self::Key, Value = Self::Value, Item = u32, Order = Self::Order> + Clone where Self: Clone {
///         self.filter(|_, _, &p| p > 4)
///     }
/// }
/// impl<'h, 's, 'env, C: Chain<'h, 's, 'env, Item = u32>> Dear<'h, 's, 'env> for C {}
///
/// craft_reactive::root(|cx| {
///     let prices = cx.keyed::<&str, u32>();
///     for (item, p) in [("tea", 3), ("cake", 5), ("pie", 7)] { cx.insert(prices, item, p); }
///     let dear = prices.iter().dear();
///     // One chain, two consumers, each incremental.
///     let (count, total) = (dear.clone().count(cx), dear.sum(cx));
///     assert_eq!((cx[count], cx[total]), (2, 12));
///     cx.insert(prices, "tart", 9);
///     assert_eq!((cx[count], cx[total]), (3, 21));
/// });
/// ```
pub trait Chain<'h, 's, 'env>: Sized {
    /// The source's keys.
    type Key: Ord + Clone + 's;
    /// The source's values.
    type Value: 's;
    /// What each entry gives.
    type Item;
    /// The chain's order: [`KeyOrder`], [`SortedBy`] or [`Unordered`].
    type Order: Order;

    #[doc(hidden)]
    fn __source(&self) -> &'h Keyed<'s, Self::Key, Self::Value>;

    /// Entry `(key, value)`'s item and order key, lent to `then`; `None` if
    /// a stage filtered it out. The source lends its own value: no clone.
    #[doc(hidden)]
    fn __visit<R>(&self, cx: &Cx<'s, 'env>, key: &Self::Key, value: &Self::Value, then: impl FnOnce(&<Self::Order as Order>::Key, &Self::Item) -> R) -> Option<R>;

    /// Looking at an item costs nothing over taking it (the bare source):
    /// a filter then looks before it takes, cloning only what it keeps.
    #[doc(hidden)]
    const LENDS: bool = false;

    /// How the chain's order keys compare.
    #[doc(hidden)]
    type Ranker: Rank<<Self::Order as Order>::Key> + Clone + 'static;
    #[doc(hidden)]
    fn __ranker(&self) -> Self::Ranker;

    /// Each item through `f`, in the same order.
    fn map<W, F: Fn(&Cx<'s, 'env>, &Self::Key, &Self::Item) -> W>(self, f: F) -> Map<Self, F, W> { Map { chain: self, f, _w: PhantomData } }

    /// The items `keep` keeps.
    fn filter<F: Fn(&Cx<'s, 'env>, &Self::Key, &Self::Item) -> bool>(self, keep: F) -> Filter<Self, F> { Filter { chain: self, keep } }

    /// Each item through `f`, those it gives `None` left out.
    fn filter_map<W, F: Fn(&Cx<'s, 'env>, &Self::Key, &Self::Item) -> Option<W>>(self, f: F) -> FilterMap<Self, F, W> { FilterMap { chain: self, f, _w: PhantomData } }

    /// Calls `f` on each item as its entry runs (when it or a cell its
    /// stages read changes), passing it on unchanged.
    fn inspect<F: Fn(&Cx<'s, 'env>, &Self::Key, &Self::Item)>(self, f: F) -> Inspect<Self, F> { Inspect { chain: self, f } }

    /// The items in the order of `key(cx, key, item)`, then key, kept in
    /// sorted blocks: a change costs O(log n) and a move within one block.
    fn sort_by_key<S: Ord + Clone + 'static, F: Fn(&Cx<'s, 'env>, &Self::Key, &Self::Item) -> S>(self, key: F) -> SortBy<Self, F, S> { SortBy { chain: self, by: key, _s: PhantomData } }

    /// The items in the order `compare` gives, then key ([`sort_by_key`](Self::sort_by_key));
    /// floats sort with `|a, b| a.total_cmp(b)`. `compare` sees only the
    /// items (it reads no cells: comparing happens outside entries' runs),
    /// and must be a total order, as std's `sort_by` asks; each item is
    /// kept a second time, in the order.
    fn sort_by<F: Fn(&Self::Item, &Self::Item) -> core::cmp::Ordering + Clone + 'static>(self, compare: F) -> SortWith<Self, F> where Self::Item: Clone + PartialEq + 'static { SortWith { chain: self, compare } }

    /// The same items with no order ([`Unordered`]).
    fn unordered(self) -> NoOrder<Self> { NoOrder { chain: self } }

    /// The items in reverse order, for `first`, `last`, `nth`, `take`.
    fn rev(self) -> Positioned<Self> where Self::Order: Positional { Positioned { chain: self, front: 0, back: 0, reversed: true } }

    /// The items after the first `n`, for `first`, `last`, `nth`, `take`:
    /// `skip(n).take(m).collect` is a page.
    fn skip(self, n: usize) -> Positioned<Self> where Self::Order: Positional { Positioned { chain: self, front: n, back: 0, reversed: false } }

    /// The first `n` items in the order, to collect.
    fn take(self, n: usize) -> Take<Self> where Self::Order: Positional { Take { at: Positioned { chain: self, front: 0, back: 0, reversed: false }, n } }

    /// How many items there are: entries run into the count, with no
    /// collection between.
    fn count<C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, usize> where 's: 'h, 'env: 's, Self: 'h { self.__count(cx) }

    /// The items added up, as `Iterator::sum` would: incrementally, a
    /// change taking the old item out (`-=`) and putting the new one in
    /// (`+=`); the empty sum is `Sum`'s over nothing. Integers give what a
    /// sum from scratch gives; floats may differ in the last bits, as
    /// adding and taking out rounds.
    fn sum<C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, Self::Item> where 's: 'h, 'env: 's, Self: 'h, Self::Item: Summable + 's {
        self.__reduce(cx, SumSink(<Self::Item as Sum>::sum(core::iter::empty())))
    }

    /// The items multiplied, as `Iterator::product` would, kept in a
    /// segment tree: O(log n) a change (a product cannot take a factor
    /// back out, a zero having none to divide by).
    fn product<C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, Self::Item> where 's: 'h, 'env: 's, Self: 'h, Self::Item: Multipliable + 's, for<'a> &'a Self::Item: core::ops::Mul<&'a Self::Item, Output = Self::Item> {
        let one = <Self::Item as core::iter::Product>::product(core::iter::empty());
        self.__reduce(cx, FoldSink::new(one, |a: &Self::Item, b: &Self::Item| a * b))
    }

    /// The items combined by `op` from `identity`, kept in a segment tree:
    /// O(log n) a change. As rayon's `reduce`, `op` must be associative and
    /// commutative, and `identity` its identity, for the result to be the
    /// same whatever order entries change in; it sees only items (map
    /// first to fold into another type).
    fn fold<C: Build<'h, 's, 'env>, F: Fn(&Self::Item, &Self::Item) -> Self::Item + 'h>(self, cx: &mut C, identity: Self::Item, op: F) -> &'h Derived<'s, Self::Item> where 's: 'h, 'env: 's, Self: 'h, Self::Item: Clone + PartialEq + 's {
        self.__reduce(cx, FoldSink::new(identity, op))
    }

    /// The items combined by `op`, `None` when there are none ([`fold`](Self::fold)).
    fn reduce<C: Build<'h, 's, 'env>, F: Fn(&Self::Item, &Self::Item) -> Self::Item + 'h>(self, cx: &mut C, op: F) -> &'h Derived<'s, Option<Self::Item>> where 's: 'h, 'env: 's, Self: 'h, Self::Item: Clone + PartialEq + 's {
        self.__reduce(cx, ReduceSink { seg: Seg::new(), op })
    }

    /// Whether any item satisfies `p`: counts kept, O(1) a change.
    fn any<C: Build<'h, 's, 'env>, F: Fn(&Cx<'s, 'env>, &Self::Key, &Self::Item) -> bool + 'h>(self, cx: &mut C, p: F) -> &'h Derived<'s, bool> where 's: 'h, 'env: 's, Self: 'h {
        self.map(p).__reduce(cx, TruthSink { yes: 0, no: 0, any: true })
    }

    /// Whether every item satisfies `p` (true with none): counts kept.
    fn all<C: Build<'h, 's, 'env>, F: Fn(&Cx<'s, 'env>, &Self::Key, &Self::Item) -> bool + 'h>(self, cx: &mut C, p: F) -> &'h Derived<'s, bool> where 's: 'h, 'env: 's, Self: 'h {
        self.map(p).__reduce(cx, TruthSink { yes: 0, no: 0, any: false })
    }

    /// The largest item and its key: of equal ones the last in key order,
    /// as std's `max` (by slot, unordered). O(1) a change unless it takes
    /// the winner: then the nearest equal one, or, with none left, a scan
    /// on the next read.
    fn max<C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, Option<(Self::Key, Self::Item)>> where 's: 'h, 'env: 's, Self: 'h, Self::Item: Ord + Clone + 's {
        self.__reduce(cx, BestSink::<Self::Item, true, <Self::Order as Order>::Ties, Natural>::new(Natural))
    }

    /// The smallest item and its key: of equal ones the first, as std's
    /// `min` ([`max`](Self::max)).
    fn min<C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, Option<(Self::Key, Self::Item)>> where 's: 'h, 'env: 's, Self: 'h, Self::Item: Ord + Clone + 's {
        self.__reduce(cx, BestSink::<Self::Item, false, <Self::Order as Order>::Ties, Natural>::new(Natural))
    }

    /// The item with the largest `key(item)` ([`max`](Self::max)); `key`
    /// sees only the item (comparing happens outside entries' runs).
    fn max_by_key<C: Build<'h, 's, 'env>, S: Ord, F: Fn(&Self::Item) -> S + 'h>(self, cx: &mut C, key: F) -> &'h Derived<'s, Option<(Self::Key, Self::Item)>> where 's: 'h, 'env: 's, Self: 'h, Self::Item: Clone + PartialEq + 's {
        self.__reduce(cx, BestSink::<Self::Item, true, <Self::Order as Order>::Ties, KeyRank<F>>::new(KeyRank(key)))
    }

    /// The item with the smallest `key(item)` ([`max_by_key`](Self::max_by_key)).
    fn min_by_key<C: Build<'h, 's, 'env>, S: Ord, F: Fn(&Self::Item) -> S + 'h>(self, cx: &mut C, key: F) -> &'h Derived<'s, Option<(Self::Key, Self::Item)>> where 's: 'h, 'env: 's, Self: 'h, Self::Item: Clone + PartialEq + 's {
        self.__reduce(cx, BestSink::<Self::Item, false, <Self::Order as Order>::Ties, KeyRank<F>>::new(KeyRank(key)))
    }

    /// The largest item by `compare` ([`max`](Self::max)): floats with
    /// `|a, b| a.total_cmp(b)`; `compare` must be a total order.
    fn max_by<C: Build<'h, 's, 'env>, F: Fn(&Self::Item, &Self::Item) -> core::cmp::Ordering + 'h>(self, cx: &mut C, compare: F) -> &'h Derived<'s, Option<(Self::Key, Self::Item)>> where 's: 'h, 'env: 's, Self: 'h, Self::Item: Clone + PartialEq + 's {
        self.__reduce(cx, BestSink::<Self::Item, true, <Self::Order as Order>::Ties, CmpRank<F>>::new(CmpRank(compare)))
    }

    /// The smallest item by `compare` ([`max_by`](Self::max_by)).
    fn min_by<C: Build<'h, 's, 'env>, F: Fn(&Self::Item, &Self::Item) -> core::cmp::Ordering + 'h>(self, cx: &mut C, compare: F) -> &'h Derived<'s, Option<(Self::Key, Self::Item)>> where 's: 'h, 'env: 's, Self: 'h, Self::Item: Clone + PartialEq + 's {
        self.__reduce(cx, BestSink::<Self::Item, false, <Self::Order as Order>::Ties, CmpRank<F>>::new(CmpRank(compare)))
    }

    /// The first item in the order and its key (std's `next`). O(log n) a
    /// change.
    fn first<C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, Option<(Self::Key, Self::Item)>> where 's: 'h, 'env: 's, Self::Order: Positional, Self: 'h, Self::Item: Clone + PartialEq + 's {
        Positioned::new(self).first(cx)
    }

    /// The last item in the order and its key.
    fn last<C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, Option<(Self::Key, Self::Item)>> where 's: 'h, 'env: 's, Self::Order: Positional, Self: 'h, Self::Item: Clone + PartialEq + 's {
        Positioned::new(self).last(cx)
    }

    /// The item at position `i` in the order and its key.
    fn nth<C: Build<'h, 's, 'env>>(self, cx: &mut C, i: usize) -> &'h Derived<'s, Option<(Self::Key, Self::Item)>> where 's: 'h, 'env: 's, Self::Order: Positional, Self: 'h, Self::Item: Clone + PartialEq + 's {
        Positioned::new(self).nth(cx, i)
    }

    /// The first item in the order that satisfies `p`, and its key.
    fn find<C: Build<'h, 's, 'env>, F: Fn(&Cx<'s, 'env>, &Self::Key, &Self::Item) -> bool + 'h>(self, cx: &mut C, p: F) -> &'h Derived<'s, Option<(Self::Key, Self::Item)>> where 's: 'h, 'env: 's, Self::Order: Positional, Self: 'h, Self::Item: Clone + PartialEq + 's {
        self.filter(p).first(cx)
    }

    /// The first `Some` that `f` gives in the order, and its key.
    fn find_map<C: Build<'h, 's, 'env>, W: Clone + PartialEq + 's, F: Fn(&Cx<'s, 'env>, &Self::Key, &Self::Item) -> Option<W> + 'h>(self, cx: &mut C, f: F) -> &'h Derived<'s, Option<(Self::Key, W)>> where 's: 'h, 'env: 's, Self::Order: Positional, Self: 'h {
        self.filter_map(f).first(cx)
    }

    /// Where the first item that satisfies `p` is in the order (std's
    /// `position`): two orders kept, all items and those that satisfy
    /// `p`, O(log n) a change.
    fn position<C: Build<'h, 's, 'env>, F: Fn(&Cx<'s, 'env>, &Self::Key, &Self::Item) -> bool + 'h>(self, cx: &mut C, p: F) -> &'h Derived<'s, Option<usize>> where 's: 'h, 'env: 's, Self::Order: Positional, Self: 'h {
        let rank = self.__ranker();
        self.map(p).__reduce(cx, PositionSink { all: Tree::new(), hits: Tree::new(), rank })
    }

    /// Where `key`'s item is in the order, if present. O(log n).
    fn position_of<C: Build<'h, 's, 'env>>(self, cx: &mut C, key: Self::Key) -> &'h Derived<'s, Option<usize>> where 's: 'h, 'env: 's, Self::Order: Positional, Self: 'h, Self::Item: Clone + PartialEq + 's {
        let rank = self.__ranker();
        self.__reduce(cx, OrderSink::new(PositionOf(key), rank))
    }

    /// The items `p` keeps and those it does not, collected as
    /// [`collect`](Self::collect) does: two consumers of the one chain.
    #[allow(clippy::type_complexity)]
    fn partition<C: Build<'h, 's, 'env>, F: Fn(&Cx<'s, 'env>, &Self::Key, &Self::Item) -> bool + Clone + 'h>(self, cx: &mut C, p: F) -> (&'h <Self::Order as Collects<'h, 's, 'env, Self::Key, Self::Item>>::Out, &'h <Self::Order as Collects<'h, 's, 'env, Self::Key, Self::Item>>::Out) where 's: 'h, 'env: 's, Self: Clone + 'h, Self::Order: Collects<'h, 's, 'env, Self::Key, Self::Item>, Self::Item: Clone {
        let q = p.clone();
        let yes = Filter { chain: self.clone(), keep: p }.collect(cx);
        let no = Filter { chain: self, keep: move |cx: &Cx<'s, 'env>, k: &Self::Key, w: &Self::Item| !q(cx, k, w) }.collect(cx);
        (yes, no)
    }

    /// Pairs' halves collected apart, as [`collect`](Self::collect) does.
    #[allow(clippy::type_complexity)]
    fn unzip<C: Build<'h, 's, 'env>, A: Clone + 's, B: Clone + 's>(self, cx: &mut C) -> (&'h <Self::Order as Collects<'h, 's, 'env, Self::Key, A>>::Out, &'h <Self::Order as Collects<'h, 's, 'env, Self::Key, B>>::Out) where 's: 'h, 'env: 's, Self: Chain<'h, 's, 'env, Item = (A, B)> + Clone + 'h, Self::Order: Collects<'h, 's, 'env, Self::Key, A> + Collects<'h, 's, 'env, Self::Key, B> {
        let a = self.clone().map(|_: &Cx<'s, 'env>, _: &Self::Key, (a, _): &(A, B)| a.clone()).collect(cx);
        let b = self.map(|_: &Cx<'s, 'env>, _: &Self::Key, (_, b): &(A, B)| b.clone()).collect(cx);
        (a, b)
    }

    /// The items collected as the order has them: a keyed collection in key
    /// order (a reader of one key re-runs only when that key's item does),
    /// a bag unordered (a dense vector, swap-back removal). Not for a sorted
    /// chain: `take(n).collect` gives its first `n` in order.
    fn collect<C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h <Self::Order as Collects<'h, 's, 'env, Self::Key, Self::Item>>::Out where 's: 'h, 'env: 's, Self::Order: Collects<'h, 's, 'env, Self::Key, Self::Item>, Self: 'h, Self::Item: Clone {
        <Self::Order as Collects<'h, 's, 'env, Self::Key, Self::Item>>::__collect(self, cx)
    }

    /// Entry `(key, value)`'s item and order key, owned: lent and cloned,
    /// unless a stage made it (`map`, `filter_map`), which hands its own
    /// over; `None` if filtered out.
    #[doc(hidden)]
    #[inline]
    fn __take(&self, cx: &Cx<'s, 'env>, key: &Self::Key, value: &Self::Value) -> Option<(<Self::Order as Order>::Key, Self::Item)> where Self::Item: Clone {
        self.__visit(cx, key, value, |p, w| (p.clone(), w.clone()))
    }

    /// Reduces into `sink`: entries run per entry (a `MapRule`, tracking
    /// each entry's reads, lazily) into it. The bare source reduces its
    /// values directly.
    #[doc(hidden)]
    fn __reduce<C: Build<'h, 's, 'env>, S: Sink<Self::Key, (<Self::Order as Order>::Key, Self::Item)> + 'h>(self, cx: &mut C, sink: S) -> &'h Derived<'s, S::Out> where 's: 'h, 'env: 's, Self: 'h, Self::Item: Clone + PartialEq + 's {
        let source = widen(self.__source());
        &cx.__install(map_rule(source, move |cx: &Cx<'s, 'env>, k: &Self::Key, v: &Self::Value| self.__take(cx, k, v), Reduced::new(source, sink))).out.cell
    }

    /// `count`, whose items need not be owned.
    #[doc(hidden)]
    fn __count<C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, usize> where 's: 'h, 'env: 's, Self: 'h {
        let source = widen(self.__source());
        &cx.__install(map_rule(source, move |cx: &Cx<'s, 'env>, k: &Self::Key, v: &Self::Value| self.__visit(cx, k, v, |_, _| ((), ())), Reduced::new(source, CountSink { n: 0, skipped: 0 }))).out.cell
    }
}

/// What `collect` makes for an order. An implementation detail of the
/// chains.
#[doc(hidden)]
pub trait Collects<'h, 's, 'env, K, W>: Order {
    #[doc(hidden)]
    type Out: ?Sized + 'h;
    #[doc(hidden)]
    fn __collect<Ch: Chain<'h, 's, 'env, Key = K, Item = W, Order = Self> + 'h, C: Build<'h, 's, 'env>>(chain: Ch, cx: &mut C) -> &'h Self::Out;
}

impl<'h, 's: 'h, 'env: 's, K: Ord + Clone + 's, W: Clone + PartialEq + 's> Collects<'h, 's, 'env, K, W> for KeyOrder {
    type Out = Projection<'s, K, W>;
    fn __collect<Ch: Chain<'h, 's, 'env, Key = K, Item = W, Order = Self> + 'h, C: Build<'h, 's, 'env>>(chain: Ch, cx: &mut C) -> &'h Projection<'s, K, W> {
        let source = widen(chain.__source());
        let rule = cx.__install(map_rule(source, move |cx: &Cx<'s, 'env>, k: &K, v: &Ch::Value| chain.__take(cx, k, v).map(|(_, w)| w), crate::Collected::new()));
        // SAFETY: `Projection` is `repr(transparent)` over `Keyed`.
        unsafe { &*(&rule.out.out as *const Keyed<'s, K, W> as *const Projection<'s, K, W>) }
    }
}

impl<'h, 's: 'h, 'env: 's, K: Ord + Clone + 's, W: Clone + PartialEq + 's> Collects<'h, 's, 'env, K, W> for Unordered {
    type Out = Derived<'s, Vec<(K, W)>>;
    fn __collect<Ch: Chain<'h, 's, 'env, Key = K, Item = W, Order = Self> + 'h, C: Build<'h, 's, 'env>>(chain: Ch, cx: &mut C) -> &'h Derived<'s, Vec<(K, W)>> {
        let source = widen(chain.__source());
        &cx.__install(map_rule(source, move |cx: &Cx<'s, 'env>, k: &K, v: &Ch::Value| chain.__take(cx, k, v).map(|(_, w)| w), Bagged::new())).out.cell
    }
}

/// A collection's entries in key order ([`Keyed::iter`]): the chain's
/// source.
pub struct Iter<'h, 's, K, V> { source: &'h Keyed<'s, K, V> }

impl<K, V> Clone for Iter<'_, '_, K, V> { fn clone(&self) -> Self { *self } }
impl<K, V> Copy for Iter<'_, '_, K, V> {}

impl<'s, K, V> Keyed<'s, K, V> {
    /// The entries in key order, as a chain whose consumers stay up to
    /// date entry by entry ([`Chain`]).
    ///
    /// ```
    /// use craft_reactive::Chain;
    /// craft_reactive::root(|cx| {
    ///     let prices = cx.keyed::<&str, u32>();
    ///     cx.insert(prices, "tea", 3);
    ///     cx.insert(prices, "cake", 5);
    ///     let total = prices.iter().sum(cx);
    ///     let dear = prices.iter().filter(|_, _, &p| p > 4).count(cx);
    ///     let top = prices.iter().max(cx);
    ///     let cheapest = prices.iter().sort_by_key(|_, _, &p| p).first(cx);
    ///     assert_eq!((cx[total], cx[dear], cx[top], cx[cheapest]), (8, 1, Some(("cake", 5)), Some(("tea", 3))));
    ///     cx.insert(prices, "pie", 2); // each consumer takes in one entry
    ///     assert_eq!((cx[total], cx[dear], cx[top], cx[cheapest]), (10, 1, Some(("cake", 5)), Some(("pie", 2))));
    /// });
    /// ```
    pub fn iter<'h>(&'h self) -> Iter<'h, 's, K, V> { Iter { source: self } }
}

impl<'s, K, V> Projection<'s, K, V> {
    /// The entries in key order ([`Keyed::iter`]).
    pub fn iter<'h>(&'h self) -> Iter<'h, 's, K, V> { Iter { source: self.keyed() } }
}

impl<'h, 's, 'env, K: Ord + Clone + 's, V: 's> Chain<'h, 's, 'env> for Iter<'h, 's, K, V> {
    type Key = K;
    type Value = V;
    type Item = V;
    type Order = KeyOrder;
    const LENDS: bool = true;
    type Ranker = Natural;
    fn __ranker(&self) -> Natural { Natural }
    fn __source(&self) -> &'h Keyed<'s, K, V> { self.source }
    #[inline]
    fn __visit<R>(&self, _: &Cx<'s, 'env>, _: &K, value: &V, then: impl FnOnce(&(), &V) -> R) -> Option<R> { Some(then(&(), value)) }

    /// The bare source reduces its values straight from the collection,
    /// with no per-entry rule.
    fn __reduce<C: Build<'h, 's, 'env>, S: Sink<K, ((), V)> + 'h>(self, cx: &mut C, sink: S) -> &'h Derived<'s, S::Out> where 's: 'h, 'env: 's, Self: 'h, V: Clone + PartialEq + 's {
        &cx.__install(Reduce::new(widen(self.source), |_: &Cx<'s, 'env>, _: &K, v: &V| ((), v.clone()), sink)).cell
    }

    fn __count<C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, usize> where 's: 'h, 'env: 's, Self: 'h {
        &cx.__install(Reduce::new(widen(self.source), |_: &Cx<'s, 'env>, _: &K, _: &V| ((), ()), CountSink { n: 0, skipped: 0 })).cell
    }
}

/// [`Chain::map`].
pub struct Map<C, F, W> { chain: C, f: F, _w: PhantomData<fn() -> W> }
/// [`Chain::filter`].
#[derive(Clone)]
pub struct Filter<C, F> { chain: C, keep: F }
/// [`Chain::filter_map`].
pub struct FilterMap<C, F, W> { chain: C, f: F, _w: PhantomData<fn() -> W> }
/// [`Chain::sort_by`].
pub struct SortBy<C, F, S> { chain: C, by: F, _s: PhantomData<fn() -> S> }
/// [`Chain::unordered`].
#[derive(Clone)]
pub struct NoOrder<C> { chain: C }
/// [`Chain::inspect`].
#[derive(Clone)]
pub struct Inspect<C, F> { chain: C, f: F }
/// [`Chain::sort_by`].
#[derive(Clone)]
pub struct SortWith<C, F> { chain: C, compare: F }
/// [`Chain::skip`], [`Chain::rev`]: an ordered chain's positions from
/// `front` to `len - back`, read forward or `reversed`.
#[derive(Clone)]
#[must_use = "`skip` and `rev` make nothing until a consumer (`first`, `last`, `nth`, `take(n).collect`, `count`) is called"]
pub struct Positioned<C> { chain: C, front: usize, back: usize, reversed: bool }
/// [`Chain::take`]: the first `n` items of an ordered chain, to collect.
#[derive(Clone)]
#[must_use = "`take` makes nothing until `collect` is called"]
pub struct Take<C> { at: Positioned<C>, n: usize }

impl<C: Clone, F: Clone, W> Clone for Map<C, F, W> { fn clone(&self) -> Self { Map { chain: self.chain.clone(), f: self.f.clone(), _w: PhantomData } } }
impl<C: Clone, F: Clone, W> Clone for FilterMap<C, F, W> { fn clone(&self) -> Self { FilterMap { chain: self.chain.clone(), f: self.f.clone(), _w: PhantomData } } }
impl<C: Clone, F: Clone, S> Clone for SortBy<C, F, S> { fn clone(&self) -> Self { SortBy { chain: self.chain.clone(), by: self.by.clone(), _s: PhantomData } } }

impl<'h, 's, 'env, C: Chain<'h, 's, 'env>, F: Fn(&Cx<'s, 'env>, &C::Key, &C::Item) -> W, W> Chain<'h, 's, 'env> for Map<C, F, W> {
    type Key = C::Key;
    type Value = C::Value;
    type Item = W;
    type Order = C::Order;
    type Ranker = C::Ranker;
    fn __ranker(&self) -> C::Ranker { self.chain.__ranker() }
    fn __source(&self) -> &'h Keyed<'s, C::Key, C::Value> { self.chain.__source() }
    #[inline]
    fn __visit<R>(&self, cx: &Cx<'s, 'env>, key: &C::Key, value: &C::Value, then: impl FnOnce(&<C::Order as Order>::Key, &W) -> R) -> Option<R> {
        self.chain.__visit(cx, key, value, |p, w| then(p, &(self.f)(cx, key, w)))
    }
    #[inline]
    fn __take(&self, cx: &Cx<'s, 'env>, key: &C::Key, value: &C::Value) -> Option<(<C::Order as Order>::Key, W)> where Self::Item: Clone {
        self.chain.__visit(cx, key, value, |p, w| (p.clone(), (self.f)(cx, key, w)))
    }
}


impl<'h, 's, 'env, C: Chain<'h, 's, 'env>, F: Fn(&Cx<'s, 'env>, &C::Key, &C::Item) -> bool> Chain<'h, 's, 'env> for Filter<C, F> {
    type Key = C::Key;
    type Value = C::Value;
    type Item = C::Item;
    type Order = C::Order;
    type Ranker = C::Ranker;
    fn __ranker(&self) -> C::Ranker { self.chain.__ranker() }
    fn __source(&self) -> &'h Keyed<'s, C::Key, C::Value> { self.chain.__source() }
    #[inline]
    fn __visit<R>(&self, cx: &Cx<'s, 'env>, key: &C::Key, value: &C::Value, then: impl FnOnce(&<C::Order as Order>::Key, &C::Item) -> R) -> Option<R> {
        self.chain.__visit(cx, key, value, |p, w| (self.keep)(cx, key, w).then(|| then(p, w))).flatten()
    }
    #[inline]
    fn __take(&self, cx: &Cx<'s, 'env>, key: &C::Key, value: &C::Value) -> Option<(<C::Order as Order>::Key, C::Item)> where Self::Item: Clone {
        if C::LENDS {
            // Look first, take (clone) only what is kept.
            if !self.chain.__visit(cx, key, value, |_, w| (self.keep)(cx, key, w))? { return None; }
            self.chain.__take(cx, key, value)
        } else {
            self.chain.__take(cx, key, value).filter(|(_, w)| (self.keep)(cx, key, w))
        }
    }
}


impl<'h, 's, 'env, C: Chain<'h, 's, 'env>, F: Fn(&Cx<'s, 'env>, &C::Key, &C::Item) -> Option<W>, W> Chain<'h, 's, 'env> for FilterMap<C, F, W> {
    type Key = C::Key;
    type Value = C::Value;
    type Item = W;
    type Order = C::Order;
    type Ranker = C::Ranker;
    fn __ranker(&self) -> C::Ranker { self.chain.__ranker() }
    fn __source(&self) -> &'h Keyed<'s, C::Key, C::Value> { self.chain.__source() }
    #[inline]
    fn __visit<R>(&self, cx: &Cx<'s, 'env>, key: &C::Key, value: &C::Value, then: impl FnOnce(&<C::Order as Order>::Key, &W) -> R) -> Option<R> {
        self.chain.__visit(cx, key, value, |p, w| (self.f)(cx, key, w).map(|x| then(p, &x))).flatten()
    }
    #[inline]
    fn __take(&self, cx: &Cx<'s, 'env>, key: &C::Key, value: &C::Value) -> Option<(<C::Order as Order>::Key, W)> where Self::Item: Clone {
        self.chain.__visit(cx, key, value, |p, w| (self.f)(cx, key, w).map(|x| (p.clone(), x))).flatten()
    }
}


impl<'h, 's, 'env, C: Chain<'h, 's, 'env>, F: Fn(&Cx<'s, 'env>, &C::Key, &C::Item) -> S, S: Ord + Clone + 'static> Chain<'h, 's, 'env> for SortBy<C, F, S> {
    type Key = C::Key;
    type Value = C::Value;
    type Item = C::Item;
    type Order = SortedBy<S>;
    type Ranker = Natural;
    fn __ranker(&self) -> Natural { Natural }
    fn __source(&self) -> &'h Keyed<'s, C::Key, C::Value> { self.chain.__source() }
    #[inline]
    fn __visit<R>(&self, cx: &Cx<'s, 'env>, key: &C::Key, value: &C::Value, then: impl FnOnce(&S, &C::Item) -> R) -> Option<R> {
        self.chain.__visit(cx, key, value, |_, w| then(&(self.by)(cx, key, w), w))
    }
    #[inline]
    fn __take(&self, cx: &Cx<'s, 'env>, key: &C::Key, value: &C::Value) -> Option<(S, C::Item)> where Self::Item: Clone {
        self.chain.__take(cx, key, value).map(|(_, w)| ((self.by)(cx, key, &w), w))
    }
}


impl<'h, 's, 'env, C: Chain<'h, 's, 'env>> Chain<'h, 's, 'env> for NoOrder<C> {
    type Key = C::Key;
    type Value = C::Value;
    type Item = C::Item;
    type Order = Unordered;
    type Ranker = Natural;
    fn __ranker(&self) -> Natural { Natural }
    const LENDS: bool = C::LENDS;
    fn __source(&self) -> &'h Keyed<'s, C::Key, C::Value> { self.chain.__source() }
    #[inline]
    fn __visit<R>(&self, cx: &Cx<'s, 'env>, key: &C::Key, value: &C::Value, then: impl FnOnce(&(), &C::Item) -> R) -> Option<R> {
        self.chain.__visit(cx, key, value, |_, w| then(&(), w))
    }
    #[inline]
    fn __take(&self, cx: &Cx<'s, 'env>, key: &C::Key, value: &C::Value) -> Option<((), C::Item)> where Self::Item: Clone {
        self.chain.__take(cx, key, value).map(|(_, w)| ((), w))
    }
}


impl<'h, 's, 'env, C: Chain<'h, 's, 'env>, F: Fn(&Cx<'s, 'env>, &C::Key, &C::Item)> Chain<'h, 's, 'env> for Inspect<C, F> {
    type Key = C::Key;
    type Value = C::Value;
    type Item = C::Item;
    type Order = C::Order;
    type Ranker = C::Ranker;
    fn __ranker(&self) -> C::Ranker { self.chain.__ranker() }
    fn __source(&self) -> &'h Keyed<'s, C::Key, C::Value> { self.chain.__source() }
    #[inline]
    fn __visit<R>(&self, cx: &Cx<'s, 'env>, key: &C::Key, value: &C::Value, then: impl FnOnce(&<C::Order as Order>::Key, &C::Item) -> R) -> Option<R> {
        self.chain.__visit(cx, key, value, |p, w| { (self.f)(cx, key, w); then(p, w) })
    }
    #[inline]
    fn __take(&self, cx: &Cx<'s, 'env>, key: &C::Key, value: &C::Value) -> Option<(<C::Order as Order>::Key, C::Item)> where Self::Item: Clone {
        let taken = self.chain.__take(cx, key, value)?;
        (self.f)(cx, key, &taken.1);
        Some(taken)
    }
}

impl<'h, 's, 'env, C: Chain<'h, 's, 'env>, F: Fn(&C::Item, &C::Item) -> core::cmp::Ordering + Clone + 'static> Chain<'h, 's, 'env> for SortWith<C, F> where C::Item: Clone + PartialEq + 'static {
    type Key = C::Key;
    type Value = C::Value;
    type Item = C::Item;
    type Order = SortedWith<C::Item>;
    type Ranker = CmpRank<F>;
    fn __ranker(&self) -> CmpRank<F> { CmpRank(self.compare.clone()) }
    fn __source(&self) -> &'h Keyed<'s, C::Key, C::Value> { self.chain.__source() }
    #[inline]
    fn __visit<R>(&self, cx: &Cx<'s, 'env>, key: &C::Key, value: &C::Value, then: impl FnOnce(&C::Item, &C::Item) -> R) -> Option<R> {
        self.chain.__visit(cx, key, value, |_, w| then(w, w))
    }
    #[inline]
    fn __take(&self, cx: &Cx<'s, 'env>, key: &C::Key, value: &C::Value) -> Option<(C::Item, C::Item)> where Self::Item: Clone {
        self.chain.__take(cx, key, value).map(|(_, w)| (w.clone(), w))
    }
}

/// A chain by reference: for a chain that outlives the consumers built
/// from it (a component's, kept with it); each runs it per entry.
impl<'r: 'h, 'h, 's, 'env, C: Chain<'h, 's, 'env>> Chain<'h, 's, 'env> for &'r C {
    type Key = C::Key;
    type Value = C::Value;
    type Item = C::Item;
    type Order = C::Order;
    type Ranker = C::Ranker;
    fn __ranker(&self) -> C::Ranker { (**self).__ranker() }
    const LENDS: bool = C::LENDS;
    fn __source(&self) -> &'h Keyed<'s, C::Key, C::Value> { (**self).__source() }
    #[inline]
    fn __visit<R>(&self, cx: &Cx<'s, 'env>, key: &C::Key, value: &C::Value, then: impl FnOnce(&<C::Order as Order>::Key, &C::Item) -> R) -> Option<R> {
        (**self).__visit(cx, key, value, then)
    }
    #[inline]
    fn __take(&self, cx: &Cx<'s, 'env>, key: &C::Key, value: &C::Value) -> Option<(<C::Order as Order>::Key, C::Item)> where Self::Item: Clone { (**self).__take(cx, key, value) }
}


impl<C> Positioned<C> {
    fn new(chain: C) -> Self { Positioned { chain, front: 0, back: 0, reversed: false } }
    fn bounds(&self) -> Bounds { Bounds { front: self.front, back: self.back, reversed: self.reversed } }

    /// The items after the next `n`.
    pub fn skip(mut self, n: usize) -> Self { if self.reversed { self.back += n } else { self.front += n } self }
    /// The same positions read the other way.
    pub fn rev(mut self) -> Self { self.reversed = !self.reversed; self }
    /// The next `n` items, to collect.
    pub fn take(self, n: usize) -> Take<C> { Take { at: self, n } }

    /// The first item and its key. O(log n) a change.
    pub fn first<'h, 's, 'env, B: Build<'h, 's, 'env>>(self, cx: &mut B) -> &'h Derived<'s, Option<(C::Key, C::Item)>> where 's: 'h, 'env: 's, C: Chain<'h, 's, 'env> + 'h, C::Order: Positional, C::Item: Clone + PartialEq + 's {
        let (bounds, rank) = (self.bounds(), self.chain.__ranker());
        self.chain.__reduce(cx, OrderSink::new(At { bounds, at: Some(0) }, rank))
    }
    /// The last item and its key.
    pub fn last<'h, 's, 'env, B: Build<'h, 's, 'env>>(self, cx: &mut B) -> &'h Derived<'s, Option<(C::Key, C::Item)>> where 's: 'h, 'env: 's, C: Chain<'h, 's, 'env> + 'h, C::Order: Positional, C::Item: Clone + PartialEq + 's {
        let (bounds, rank) = (self.bounds(), self.chain.__ranker());
        self.chain.__reduce(cx, OrderSink::new(At { bounds, at: None }, rank))
    }
    /// The item at position `i` and its key.
    pub fn nth<'h, 's, 'env, B: Build<'h, 's, 'env>>(self, cx: &mut B, i: usize) -> &'h Derived<'s, Option<(C::Key, C::Item)>> where 's: 'h, 'env: 's, C: Chain<'h, 's, 'env> + 'h, C::Order: Positional, C::Item: Clone + PartialEq + 's {
        let (bounds, rank) = (self.bounds(), self.chain.__ranker());
        self.chain.__reduce(cx, OrderSink::new(At { bounds, at: Some(i) }, rank))
    }
    /// How many items there are between the bounds.
    pub fn count<'h, 's, 'env, B: Build<'h, 's, 'env>>(self, cx: &mut B) -> &'h Derived<'s, usize> where 's: 'h, 'env: 's, C: Chain<'h, 's, 'env> + 'h {
        let skipped = self.front + self.back;
        self.chain.map(|_: &Cx<'s, 'env>, _: &C::Key, _: &C::Item| ()).__reduce(cx, CountSink { n: 0, skipped })
    }
}

impl<C> Take<C> {
    /// The items, in order: a change costs O(log n) to place and `n` to
    /// compare the window; readers re-run when the window does.
    pub fn collect<'h, 's, 'env, B: Build<'h, 's, 'env>>(self, cx: &mut B) -> &'h Derived<'s, Vec<(C::Key, C::Item)>> where 's: 'h, 'env: 's, C: Chain<'h, 's, 'env> + 'h, C::Order: Positional, C::Item: Clone + PartialEq + 's {
        let (bounds, n, rank) = (self.at.bounds(), self.n, self.at.chain.__ranker());
        self.at.chain.__reduce(cx, OrderSink::new(Window { bounds, n }, rank))
    }
}

/// A `MapRule` over `source` running `map` per entry into `out`.
fn map_rule<'s, 'env, K, V, W, F, O>(source: &'s Keyed<'s, K, V>, map: F, out: O) -> crate::MapRule<'s, 'env, K, V, W, F, O> {
    crate::MapRule { source, out, map, owner: 0, entries: core::cell::Cell::new(0), _env: PhantomData, lazy: core::cell::UnsafeCell::new(crate::LazyEntries::default()), holds: core::cell::Cell::new([0; 3]), group: core::cell::Cell::new(0) }
}

/// A source handle at the root's lifetime, for the pipeline that keeps it.
/// Sound because a chain's builder lives no longer than its source
/// (`Build<'h, ..>` takes the source's `'h`), and a scope's pipeline goes
/// with its scope, leaving the source's listeners first (`__detach`).
fn widen<'h, 's, K, V>(source: &'h Keyed<'s, K, V>) -> &'s Keyed<'s, K, V> {
    // SAFETY: as above.
    unsafe { &*(source as *const Keyed<'s, K, V>) }
}

/// An order-statistics structure: the items sorted, in blocks of at most
/// `BLOCK` (each a sorted array), and the blocks' sizes in a Fenwick tree,
/// so a position is found in O(log n) as in a balanced tree.
///
/// Blocks, not a pointer tree: a change finds its block among the blocks'
/// last items (`fences`, contiguous), its place within the block, and
/// moves at most a block's items, all in contiguous memory. Both searches
/// count the items before the one sought, which for small plain items is
/// a compare and add per item with no branch: the compiler vectorizes it
/// (`count_before`). A key range is a contiguous run of blocks, so
/// `blocks.split_at_mut` hands disjoint key ranges to separate workers,
/// checked by the borrow checker (`PIPELINES.md`).
pub(crate) struct Tree<T> {
    /// Non-empty, sorted, every item of one before every item of the next.
    blocks: Vec<Block<T>>,
    /// Each block's last item, in block order: what `block_of` searches.
    fences: Vec<T>,
    /// Fenwick tree over the blocks' sizes (1-based).
    sizes: Vec<u32>,
    len: usize,
}

/// A block's items and, apart, their slots: the items contiguous, for the
/// counting search.
struct Block<T> { items: Vec<T>, slots: Vec<u32> }

/// Items per block, at most. Inserting moves up to this many; a full
/// block splits in two.
const BLOCK: usize = 128;

/// Searches narrow by halving to this many items, then count them.
const WINDOW: usize = 8;

/// How many of `sorted` come before `item`: its place. Halving down to a
/// window of `WINDOW` items (a branch a step, each mispredicted half the
/// time), then, for small plain items (numbers, small tuples of them), a
/// count of compares with no branch, which vectorizes; items that own
/// memory (strings), where a compare costs more, keep halving.
#[inline]
fn count_before<T>(sorted: &[T], item: &T, cmp: &impl Fn(&T, &T) -> core::cmp::Ordering) -> usize {
    if !(core::mem::size_of::<T>() <= 16 && !core::mem::needs_drop::<T>()) {
        return sorted.partition_point(|x| cmp(x, item).is_lt());
    }
    let (mut lo, mut hi) = (0, sorted.len());
    while hi - lo > WINDOW {
        let mid = lo + (hi - lo) / 2;
        if cmp(&sorted[mid], item).is_lt() { lo = mid + 1 } else { hi = mid }
    }
    lo + sorted[lo..hi].iter().map(|x| cmp(x, item).is_lt() as usize).sum::<usize>()
}

impl<T> Tree<T> {
    pub(crate) fn new() -> Self { Tree { blocks: Vec::new(), fences: Vec::new(), sizes: Vec::new(), len: 0 } }

    pub(crate) fn len(&self) -> usize { self.len }

    /// The tree of `sorted` (in order, distinct): cut into blocks three
    /// quarters full, room to grow before splitting.
    pub(crate) fn from_sorted(sorted: Vec<(T, u32)>) -> Self where T: Clone {
        let len = sorted.len();
        let per = BLOCK * 3 / 4;
        let mut blocks = Vec::with_capacity(len.div_ceil(per));
        let mut fences = Vec::with_capacity(len.div_ceil(per));
        let mut rest = sorted.into_iter().peekable();
        while rest.peek().is_some() {
            let (items, slots): (Vec<T>, Vec<u32>) = rest.by_ref().take(per).unzip();
            fences.push(items.last().expect("a block is not empty").clone());
            blocks.push(Block { items, slots });
        }
        let mut tree = Tree { blocks, fences, sizes: Vec::new(), len };
        tree.rebuild();
        tree
    }

    /// The block `item` belongs in: the first whose last item is not
    /// before it, else the last block. Many blocks: halve down to a window
    /// of fences, then count.
    fn block_of(&self, item: &T, cmp: &impl Fn(&T, &T) -> core::cmp::Ordering) -> usize {
        count_before(&self.fences, item, cmp).min(self.blocks.len().saturating_sub(1))
    }

    /// The Fenwick tree from the blocks' sizes, after blocks came or went.
    fn rebuild(&mut self) {
        let n = self.blocks.len();
        self.sizes.clear();
        self.sizes.resize(n + 1, 0);
        for i in 1..=n {
            self.sizes[i] += self.blocks[i - 1].items.len() as u32;
            let parent = i + (i & i.wrapping_neg());
            if parent <= n { self.sizes[parent] += self.sizes[i]; }
        }
    }

    /// Block `b`'s size changed by `delta`.
    fn resize(&mut self, b: usize, delta: i32) {
        let mut i = b + 1;
        while i < self.sizes.len() {
            self.sizes[i] = (self.sizes[i] as i32 + delta) as u32;
            i += i & i.wrapping_neg();
        }
    }

    /// Files `item` (not already in) with `slot`.
    pub(crate) fn insert(&mut self, item: T, slot: u32, cmp: &impl Fn(&T, &T) -> core::cmp::Ordering) where T: Clone {
        self.len += 1;
        if self.blocks.is_empty() {
            self.fences.push(item.clone());
            self.blocks.push(Block { items: alloc::vec![item], slots: alloc::vec![slot] });
            self.rebuild();
            return;
        }
        let b = self.block_of(&item, cmp);
        let block = &mut self.blocks[b];
        let at = count_before(&block.items, &item, cmp);
        if at == block.items.len() { self.fences[b] = item.clone(); }
        block.items.insert(at, item);
        block.slots.insert(at, slot);
        self.resize(b, 1);
        if self.blocks[b].items.len() > BLOCK { self.overflow(b); }
    }

    /// Block `b` holds one item too many. Moving blocks after it, and
    /// rebuilding the sizes, costs as many steps as there are blocks, so it
    /// is the last resort:
    /// - the last block hands its upper half to a new last block: nothing
    ///   moves, and the sizes grow by one (`push_size`, O(log n));
    /// - else a neighbour with room takes items, as a B-tree rotates:
    ///   no block is made, only two sizes change;
    /// - else (both neighbours full) the block splits, those after it move
    ///   along, and the sizes are rebuilt.
    fn overflow(&mut self, b: usize) where T: Clone {
        let last = b + 1 == self.blocks.len();
        if last {
            let block = &mut self.blocks[b];
            let upper = Block { items: block.items.split_off(BLOCK / 2), slots: block.slots.split_off(BLOCK / 2) };
            let moved = upper.items.len();
            self.fences[b] = block.items.last().expect("a split keeps items").clone();
            self.fences.push(upper.items.last().expect("a split keeps items").clone());
            self.blocks.push(upper);
            self.resize(b, -(moved as i32));
            self.push_size(moved as u32);
            return;
        }
        let right = self.blocks[b + 1].items.len();
        if right < BLOCK {
            // The upper part, to the front of the right neighbour.
            let (left, rest) = self.blocks.split_at_mut(b + 1);
            let (from, to) = (&mut left[b], &mut rest[0]);
            let k = (from.items.len() - right).div_ceil(2);
            let cut = from.items.len() - k;
            to.items.splice(0..0, from.items.drain(cut..));
            to.slots.splice(0..0, from.slots.drain(cut..));
            self.fences[b] = from.items.last().expect("half stays").clone();
            self.resize(b, -(k as i32));
            self.resize(b + 1, k as i32);
            return;
        }
        if b > 0 && self.blocks[b - 1].items.len() < BLOCK {
            // The lower part, to the end of the left neighbour.
            let (left, rest) = self.blocks.split_at_mut(b);
            let (to, from) = (&mut left[b - 1], &mut rest[0]);
            let k = (from.items.len() - to.items.len()).div_ceil(2);
            to.items.extend(from.items.drain(..k));
            to.slots.extend(from.slots.drain(..k));
            self.fences[b - 1] = to.items.last().expect("items moved in").clone();
            self.resize(b - 1, k as i32);
            self.resize(b, -(k as i32));
            return;
        }
        let block = &mut self.blocks[b];
        let upper = Block { items: block.items.split_off(BLOCK / 2), slots: block.slots.split_off(BLOCK / 2) };
        self.fences[b] = block.items.last().expect("a split keeps items").clone();
        self.fences.insert(b + 1, upper.items.last().expect("a split keeps items").clone());
        self.blocks.insert(b + 1, upper);
        self.rebuild();
    }

    /// One more block at the end, of `size` items: its Fenwick node is its
    /// size and those of the blocks its range covers, O(log n), no rebuild.
    fn push_size(&mut self, size: u32) {
        let i = self.sizes.len();
        let covered = self.prefix(i - 1) - self.prefix(i - (i & i.wrapping_neg()));
        self.sizes.push(size + covered);
    }

    /// The items in the first `i` blocks.
    fn prefix(&self, mut i: usize) -> u32 {
        let mut sum = 0;
        while i > 0 { sum += self.sizes[i]; i -= i & i.wrapping_neg(); }
        sum
    }

    /// Takes `item` out, if in.
    pub(crate) fn remove(&mut self, item: &T, cmp: &impl Fn(&T, &T) -> core::cmp::Ordering) where T: Clone {
        if self.blocks.is_empty() { return; }
        let b = self.block_of(item, cmp);
        let block = &mut self.blocks[b];
        let at = count_before(&block.items, item, cmp);
        if at == block.items.len() || !cmp(&block.items[at], item).is_eq() { return; }
        block.items.remove(at);
        block.slots.remove(at);
        self.len -= 1;
        if block.items.is_empty() {
            self.blocks.remove(b);
            self.fences.remove(b);
            // The last block: its Fenwick node covers only blocks before it,
            // which keep theirs; any other: blocks after it renumber.
            if b == self.blocks.len() { self.sizes.pop(); } else { self.rebuild(); }
        } else {
            if at == block.items.len() { self.fences[b] = block.items[at - 1].clone(); }
            self.resize(b, -1);
        }
    }

    /// Where `item` is, if in: its block's place by the Fenwick tree, then
    /// its place in the block.
    pub(crate) fn rank(&self, item: &T, cmp: &impl Fn(&T, &T) -> core::cmp::Ordering) -> Option<usize> {
        if self.blocks.is_empty() { return None; }
        let b = self.block_of(item, cmp);
        let block = &self.blocks[b];
        let at = count_before(&block.items, item, cmp);
        if at == block.items.len() || !cmp(&block.items[at], item).is_eq() { return None; }
        let (mut i, mut before) = (b, 0usize);
        while i > 0 { before += self.sizes[i] as usize; i -= i & i.wrapping_neg(); }
        Some(before + at)
    }

    /// The slot of the item at position `i`: the Fenwick tree finds its
    /// block, then it is an index.
    pub(crate) fn nth(&self, i: usize) -> Option<u32> {
        if i >= self.len { return None; }
        let n = self.blocks.len();
        let (mut pos, mut rest) = (0usize, i as u32);
        let mut step = n.next_power_of_two();
        while step > 0 {
            let next = pos + step;
            if next <= n && self.sizes[next] <= rest { pos = next; rest -= self.sizes[next]; }
            step >>= 1;
        }
        Some(self.blocks[pos].slots[rest as usize])
    }
}

impl<'s, 'env: 's> Build<'s, 's, 'env> for Cx<'s, 'env> {
    fn __install<P: Pipeline<'s, 'env> + 's>(&mut self, pipeline: P) -> &'s P {
        let this: *mut Installed<P> = self.alloc(Installed(pipeline));
        let node = self.add_node(Kind::Input);
        let (compute, me): (*const (dyn crate::Recompute<'s, 'env> + 's), *const (dyn crate::Touch + 's)) = (this, this);
        // SAFETY: the allocation lives as long as the root, its node too.
        unsafe { Installed::install(this, self, node, compute, me); &(*this).0 }
    }
}

#[cfg(test)]
mod tests {
    use super::Tree;
    use alloc::vec::Vec;

    /// The item store against `Vec<Option<_>>`: the same items, each
    /// dropped once, and a zero-sized item costing only its bit.
    #[test]
    fn items_match_options() {
        use super::Items;
        use alloc::rc::Rc;
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        let live = Rc::new(());
        {
            let mut items: Items<(u32, Rc<()>)> = Items::new();
            let mut model: Vec<Option<u32>> = Vec::new();
            for _ in 0..if cfg!(miri) { 300 } else { 20_000 } {
                let slot = (next() % 150) as u32;
                let new = (next() % 3 != 0).then(|| (next() % 1000) as u32);
                if model.len() <= slot as usize { model.resize(slot as usize + 1, None); }
                let old = items.replace(slot, new.map(|v| (v, live.clone())));
                assert_eq!(old.map(|(v, _)| v), core::mem::replace(&mut model[slot as usize], new));
                assert_eq!(items.get(slot).map(|(v, _)| *v), new);
                let present: Vec<(u32, u32)> = items.iter().map(|(s, (v, _))| (s, *v)).collect();
                let want: Vec<(u32, u32)> = model.iter().enumerate().filter_map(|(s, v)| v.map(|v| (s as u32, v))).collect();
                assert_eq!(present, want);
                assert_eq!(Rc::strong_count(&live) - 1, want.len(), "each present item held once");
            }
        }
        assert_eq!(Rc::strong_count(&live), 1, "every item dropped");
        let mut zero: Items<((), ())> = Items::new();
        for slot in 0..1000 { zero.replace(slot, Some(((), ()))); }
        assert_eq!(zero.values.capacity() * core::mem::size_of::<core::mem::MaybeUninit<((), ())>>(), 0);
        assert_eq!(zero.present.len(), 16, "a bit each");
    }

    /// Appends (a new last block), prepends and clustered inserts
    /// (neighbours taking the overflow, then splits), and removals that
    /// empty the last block: every position right, and the sizes kept
    /// without a rebuild equal to sizes rebuilt from scratch.
    #[test]
    fn overflows_keep_positions_and_sizes() {
        let check = |tree: &Tree<(u32, u32)>, model: &[(u32, u32)]| {
            assert_eq!(tree.len(), model.len());
            for (i, item) in model.iter().enumerate() { assert_eq!(tree.nth(i), Some(item.1), "position {i}"); }
            let mut fresh = Tree { blocks: Vec::new(), fences: Vec::new(), sizes: Vec::new(), len: 0 };
            fresh.blocks = tree.blocks.iter().map(|b| super::Block { items: b.items.clone(), slots: b.slots.clone() }).collect();
            fresh.rebuild();
            assert_eq!(tree.sizes, fresh.sizes, "sizes as rebuilt");
            assert!(tree.blocks.iter().all(|b| !b.items.is_empty() && b.items.len() <= super::BLOCK));
            for (b, block) in tree.blocks.iter().enumerate() { assert_eq!(&tree.fences[b], block.items.last().unwrap()); }
        };
        let rounds = if cfg!(miri) { 300 } else { 5000 };
        let mut tree = Tree::new();
        let mut model: Vec<(u32, u32)> = Vec::new();
        // Appends.
        for i in 0..rounds { let item = (1_000_000 + i, i); tree.insert(item, i, &Ord::cmp); model.push(item); }
        check(&tree, &model);
        // Prepends.
        for i in 0..rounds { let item = (999_999 - i, rounds + i); tree.insert(item, rounds + i, &Ord::cmp); model.insert(0, item); }
        check(&tree, &model);
        // Clustered inserts in the middle.
        for i in 0..rounds { let item = (999_999 + (i % 7), 9_000_000 + i); let at = model.partition_point(|x| x < &item); tree.insert(item, 9_000_000 + i, &Ord::cmp); model.insert(at, item); }
        check(&tree, &model);
        // Removals from the end: the last block empties, again and again.
        for _ in 0..rounds { let item = model.pop().unwrap(); tree.remove(&item, &Ord::cmp); }
        check(&tree, &model);
    }

    /// Items that own memory (strings) search by halving, not counting:
    /// the same order either way.
    #[test]
    fn owned_items_order_as_plain_ones() {
        use alloc::string::{String, ToString};
        let mut seed = 0x1234_5678_9abc_def1u64;
        let mut next = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        let mut tree: Tree<(String, u32)> = Tree::new();
        let mut model: Vec<(String, u32)> = Vec::new();
        for _ in 0..if cfg!(miri) { 300 } else { 6000 } {
            let item = (((next() % 900) as u32).to_string(), (next() % 3) as u32);
            match model.binary_search(&item) {
                Ok(at) => { model.remove(at); tree.remove(&item, &Ord::cmp); }
                Err(at) => { model.insert(at, item.clone()); tree.insert(item, at as u32, &Ord::cmp); }
            }
        }
        assert_eq!(tree.len(), model.len());
        for (i, item) in model.iter().enumerate() { assert_eq!(tree.rank(item, &Ord::cmp), Some(i)); }
    }

    /// Random inserts and removals across many blocks (splits, emptied
    /// blocks), against a sorted vector: every position agrees.
    #[test]
    fn blocks_match_a_sorted_vector() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        let mut tree = Tree::new();
        let mut model: Vec<(u32, u32)> = Vec::new();
        let rounds = if cfg!(miri) { 600 } else { 40_000 };
        for round in 0..rounds {
            let item = ((next() % 3000) as u32, (next() % 7) as u32);
            match model.binary_search(&item) {
                Ok(at) => { model.remove(at); tree.remove(&item, &Ord::cmp); }
                Err(at) => { model.insert(at, item); tree.insert(item, item.0 * 10 + item.1, &Ord::cmp); }
            }
            // Removing everything now and then empties blocks.
            if round % 9000 == 8999 { for item in model.drain(..) { tree.remove(&item, &Ord::cmp); } }
            if round % 97 == 0 || model.len() < 3 {
                assert_eq!(tree.len(), model.len());
                for (i, &(a, b)) in model.iter().enumerate() { assert_eq!(tree.nth(i), Some(a * 10 + b), "position {i} of {}", model.len()); }
                assert_eq!(tree.nth(model.len()), None);
            }
        }
    }
}

// ---------------------------------------------------------------------
// Sinks and pipelines (`PIPELINES.md` §3): a chain without stages reduces
// its source's values directly (`Reduce`); a chain with stages runs them
// per entry in a `MapRule` whose outputs go to a sink (`Reduced`), a
// collection (`Collected`) or a bag (`Bagged`). Each is a `Pipeline`,
// installed by a builder, which only owns it.

use crate::{Aspects, KeyedInner, Mark, Kind, ALL};
use alloc::vec::Vec;
use core::cell::UnsafeCell;

/// Per source slot, its last item or none: what `Vec<Option<I>>` holds,
/// laid out as std lays out what it can. The values sit unpadded, side by
/// side, and whether each is there is one bit: absence costs a bit, not a
/// tag and padding (an `Option<u64>` is 16 bytes), and a zero-sized item
/// (a count's) costs only its bit. The present slots are swept a word of
/// bits at a time.
pub(crate) struct Items<I> {
    values: Vec<core::mem::MaybeUninit<I>>,
    present: Vec<u64>,
}

impl<I> Items<I> {
    pub(crate) const fn new() -> Self { Items { values: Vec::new(), present: Vec::new() } }

    /// Slots so far.
    #[inline]
    pub(crate) fn len(&self) -> usize { self.values.len() }

    #[inline]
    fn has(&self, slot: usize) -> bool { self.present.get(slot / 64).is_some_and(|w| w >> (slot % 64) & 1 != 0) }

    /// Slot `slot`'s item.
    #[inline]
    pub(crate) fn get(&self, slot: u32) -> Option<&I> {
        let slot = slot as usize;
        // SAFETY: a set bit means the value at `slot` was written and not
        // taken (`replace` keeps them together).
        if self.has(slot) { Some(unsafe { self.values.get_unchecked(slot).assume_init_ref() }) } else { None }
    }

    /// Makes room for `len` slots, none present.
    pub(crate) fn grow_to(&mut self, len: usize) {
        if self.values.len() < len {
            self.values.resize_with(len, core::mem::MaybeUninit::uninit);
            self.present.resize(len.div_ceil(64), 0);
        }
    }

    /// Sets slot `slot`'s item; the one it had.
    pub(crate) fn replace(&mut self, slot: u32, new: Option<I>) -> Option<I> {
        let slot = slot as usize;
        self.grow_to(slot + 1);
        // SAFETY: as in `get`; the bit and the value change together.
        let old = if self.has(slot) { Some(unsafe { self.values[slot].assume_init_read() }) } else { None };
        match new {
            Some(value) => { self.values[slot].write(value); self.present[slot / 64] |= 1 << (slot % 64); }
            None => self.present[slot / 64] &= !(1 << (slot % 64)),
        }
        old
    }

    /// Each word of 64 slots: its first slot, which are present, and, when
    /// all 64 are, their items as a plain slice: what a sweep hands the
    /// compiler to vectorize (a partial word goes slot by slot).
    #[inline]
    pub(crate) fn words(&self) -> impl Iterator<Item = (u32, u64, Option<&[I]>)> + '_ {
        self.present.iter().enumerate().map(move |(w, &bits)| {
            let base = w * 64;
            let full = (bits == u64::MAX && base + 64 <= self.values.len()).then(|| {
                // SAFETY: every bit is set, so all 64 values are written and
                // not taken (as in `get`); `MaybeUninit<I>` has `I`'s layout.
                unsafe { &*(&self.values[base..base + 64] as *const [core::mem::MaybeUninit<I>] as *const [I]) }
            });
            (base as u32, bits, full)
        })
    }

    /// The present slots and their items, in slot order: a word of bits
    /// at a time, each present slot found by its lowest set bit.
    #[inline]
    pub(crate) fn iter(&self) -> ItemsIter<'_, I> { ItemsIter { items: self, word: 0, bits: self.present.first().copied().unwrap_or(0) } }
}

/// [`Items::iter`].
pub(crate) struct ItemsIter<'a, I> { items: &'a Items<I>, word: usize, bits: u64 }

impl<'a, I> Iterator for ItemsIter<'a, I> {
    type Item = (u32, &'a I);
    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        while self.bits == 0 {
            self.word += 1;
            self.bits = *self.items.present.get(self.word)?;
        }
        let slot = self.word * 64 + self.bits.trailing_zeros() as usize;
        self.bits &= self.bits - 1;
        // SAFETY: as in `Items::get`.
        Some((slot as u32, unsafe { self.items.values.get_unchecked(slot).assume_init_ref() }))
    }
}

impl<I> Drop for Items<I> {
    fn drop(&mut self) {
        if !core::mem::needs_drop::<I>() { return; }
        for slot in 0..self.values.len() {
            // SAFETY: as in `get`; each present value is dropped once.
            if self.has(slot) { unsafe { self.values[slot].assume_init_drop() } }
        }
    }
}

/// What a sink sees: the source's keys (in key order through its index)
/// and each slot's current item, `(order key, item)`.
#[doc(hidden)]
pub struct View<'a, 's, K, V, I> {
    inner: &'a KeyedInner<'s, K, V>,
    items: &'a Items<I>,
}

impl<'a, 's, K: Ord, V, I> View<'a, 's, K, V, I> {
    #[inline]
    fn key(&self, slot: u32) -> &'a K {
        debug_assert!((slot as usize) < self.inner.slots.len());
        // SAFETY: a sink is told only of the source's slots, which never
        // go (a removed key keeps its slot).
        &unsafe { self.inner.slots.get_unchecked(slot as usize) }.key
    }
    #[inline]
    fn item(&self, slot: u32) -> Option<&'a I> { self.items.get(slot) }
}

/// A consumer of item changes: told each entry's old item as its new one
/// replaces it, and asked for its result after a batch.
#[doc(hidden)]
pub trait Sink<K, I> {
    type Out: PartialEq;
    /// The result over no entries.
    fn empty(&self) -> Self::Out;
    /// Slot `slot`'s item went from `old` to `view.item(slot)`.
    fn change<V>(&mut self, view: &View<'_, '_, K, V, I>, slot: u32, old: Option<&I>) where K: Ord;
    /// The result now.
    fn finish<V>(&mut self, view: &View<'_, '_, K, V, I>) -> Self::Out where K: Ord;
    /// Whether it can recompute from the items alone ([`rebuild`](Self::rebuild)).
    const REBUILDS: bool = false;
    /// Recomputes from every present item, for a batch that touched most
    /// slots: one sweep over contiguous items, which the compiler can
    /// vectorize, in place of a change per slot.
    fn rebuild<V>(&mut self, _view: &View<'_, '_, K, V, I>) where K: Ord {}
}

/// A batch this large (of the slots so far) is rebuilt, not changed slot
/// by slot.
#[inline]
fn bulk(changed: usize, slots: usize) -> bool { changed >= 64 && changed * 4 >= slots }

/// `sum`: the total; a change takes the old item out (`-=`) and puts the
/// new one in (`+=`).
pub(crate) struct SumSink<W>(W);

impl<K, P, W: Summable> Sink<K, (P, W)> for SumSink<W> {
    type Out = W;
    fn empty(&self) -> W { W::sum(core::iter::empty()) }
    fn change<V>(&mut self, view: &View<'_, '_, K, V, (P, W)>, slot: u32, old: Option<&(P, W)>) where K: Ord {
        if let Some((_, old)) = old { self.0 -= old; }
        if let Some((_, new)) = view.item(slot) { self.0 += new; }
    }
    fn finish<V>(&mut self, _: &View<'_, '_, K, V, (P, W)>) -> W where K: Ord { self.0.clone() }
    const REBUILDS: bool = true;
    fn rebuild<V>(&mut self, view: &View<'_, '_, K, V, (P, W)>) where K: Ord {
        let mut total = W::sum(core::iter::empty());
        for (base, bits, full) in view.items.words() {
            match full {
                // A full word: a plain loop over 64 contiguous items.
                Some(items) => for (_, w) in items { total += w; },
                None => for i in Bits(bits) { if let Some((_, w)) = view.item(base + i) { total += w; } },
            }
        }
        self.0 = total;
    }
}

/// The set bits of a word, lowest first.
struct Bits(u64);
impl Iterator for Bits {
    type Item = u32;
    #[inline]
    fn next(&mut self) -> Option<u32> { if self.0 == 0 { return None; } let i = self.0.trailing_zeros(); self.0 &= self.0 - 1; Some(i) }
}

/// `count`: how many items there are.
/// (`skipped`: those a `skip` leaves out, for a positioned count.)
pub(crate) struct CountSink { pub(crate) n: usize, pub(crate) skipped: usize }

impl<K, I> Sink<K, I> for CountSink {
    type Out = usize;
    fn empty(&self) -> usize { 0 }
    fn change<V>(&mut self, view: &View<'_, '_, K, V, I>, slot: u32, old: Option<&I>) where K: Ord {
        if old.is_some() { self.n -= 1; }
        if view.item(slot).is_some() { self.n += 1; }
    }
    fn finish<V>(&mut self, _: &View<'_, '_, K, V, I>) -> usize where K: Ord { self.n.saturating_sub(self.skipped) }
    const REBUILDS: bool = true;
    fn rebuild<V>(&mut self, view: &View<'_, '_, K, V, I>) where K: Ord {
        self.n = view.items.present.iter().map(|w| w.count_ones() as usize).sum();
    }
}

/// `any`/`all`: how many items said yes and no.
pub(crate) struct TruthSink { pub(crate) yes: usize, pub(crate) no: usize, pub(crate) any: bool }

impl<K, P> Sink<K, (P, bool)> for TruthSink {
    type Out = bool;
    fn empty(&self) -> bool { !self.any }
    fn change<V>(&mut self, view: &View<'_, '_, K, V, (P, bool)>, slot: u32, old: Option<&(P, bool)>) where K: Ord {
        if let Some((_, b)) = old { if *b { self.yes -= 1 } else { self.no -= 1 } }
        if let Some((_, b)) = view.item(slot) { if *b { self.yes += 1 } else { self.no += 1 } }
    }
    fn finish<V>(&mut self, _: &View<'_, '_, K, V, (P, bool)>) -> bool where K: Ord { if self.any { self.yes > 0 } else { self.no == 0 } }
    const REBUILDS: bool = true;
    fn rebuild<V>(&mut self, view: &View<'_, '_, K, V, (P, bool)>) where K: Ord {
        let (mut yes, mut all) = (0usize, 0usize);
        for (base, bits, full) in view.items.words() {
            all += bits.count_ones() as usize;
            match full {
                Some(items) => yes += items.iter().filter(|(_, b)| *b).count(),
                None => for i in Bits(bits) { if view.item(base + i).is_some_and(|(_, b)| *b) { yes += 1; } },
            }
        }
        (self.yes, self.no) = (yes, all - yes);
    }
}

/// A segment tree over source slots: each node the combination of the
/// present items below it, so a change re-combines its path, O(log n).
/// `op` must be associative and commutative (slots are not the order).
pub(crate) struct Seg<A> { size: usize, nodes: Vec<Option<A>> }

impl<A: Clone> Seg<A> {
    pub(crate) const fn new() -> Self { Seg { size: 0, nodes: Vec::new() } }

    fn combine(a: &Option<A>, b: &Option<A>, op: &impl Fn(&A, &A) -> A) -> Option<A> {
        match (a, b) { (Some(a), Some(b)) => Some(op(a, b)), (Some(x), None) | (None, Some(x)) => Some(x.clone()), (None, None) => None }
    }

    /// Slot `slot`'s item is `item`.
    fn set(&mut self, slot: u32, item: Option<A>, op: &impl Fn(&A, &A) -> A) {
        let slot = slot as usize;
        if slot >= self.size {
            // Twice the room, the leaves kept, the rest combined again.
            let size = (slot + 1).next_power_of_two();
            let mut nodes = alloc::vec![None; 2 * size];
            for i in 0..self.size { nodes[size + i] = self.nodes[self.size + i].take(); }
            for i in (1..size).rev() { nodes[i] = Self::combine(&nodes[2 * i], &nodes[2 * i + 1], op); }
            (self.size, self.nodes) = (size, nodes);
        }
        let mut i = self.size + slot;
        self.nodes[i] = item;
        while i > 1 {
            i /= 2;
            self.nodes[i] = Self::combine(&self.nodes[2 * i], &self.nodes[2 * i + 1], op);
        }
    }

    fn root(&self) -> Option<&A> { self.nodes.get(1).and_then(Option::as_ref) }

    /// Every leaf from `items`, then each node combined once, bottom-up:
    /// O(n), not O(n log n) for n changes.
    fn refill<P, K, V>(&mut self, view: &View<'_, '_, K, V, (P, A)>, op: &impl Fn(&A, &A) -> A) where K: Ord {
        let size = view.items.len().max(1).next_power_of_two();
        let mut nodes = alloc::vec![None; 2 * size];
        for (slot, (_, a)) in view.items.iter() { nodes[size + slot as usize] = Some(a.clone()); }
        for i in (1..size).rev() { nodes[i] = Self::combine(&nodes[2 * i], &nodes[2 * i + 1], op); }
        (self.size, self.nodes) = (size, nodes);
    }
}

/// `fold`, `product`: the items combined from an identity.
pub(crate) struct FoldSink<A, F> { seg: Seg<A>, identity: A, op: F }

impl<A: Clone, F> FoldSink<A, F> {
    pub(crate) fn new(identity: A, op: F) -> Self { FoldSink { seg: Seg::new(), identity, op } }
}

impl<K, P, A: Clone + PartialEq, F: Fn(&A, &A) -> A> Sink<K, (P, A)> for FoldSink<A, F> {
    type Out = A;
    fn empty(&self) -> A { self.identity.clone() }
    fn change<V>(&mut self, view: &View<'_, '_, K, V, (P, A)>, slot: u32, _: Option<&(P, A)>) where K: Ord {
        self.seg.set(slot, view.item(slot).map(|(_, a)| a.clone()), &self.op);
    }
    fn finish<V>(&mut self, _: &View<'_, '_, K, V, (P, A)>) -> A where K: Ord {
        match self.seg.root() { Some(all) => (self.op)(&self.identity, all), None => self.identity.clone() }
    }
    const REBUILDS: bool = true;
    fn rebuild<V>(&mut self, view: &View<'_, '_, K, V, (P, A)>) where K: Ord { self.seg.refill(view, &self.op) }
}

/// `reduce`: the items combined, `None` with none.
pub(crate) struct ReduceSink<A, F> { pub(crate) seg: Seg<A>, pub(crate) op: F }

impl<K, P, A: Clone + PartialEq, F: Fn(&A, &A) -> A> Sink<K, (P, A)> for ReduceSink<A, F> {
    type Out = Option<A>;
    fn empty(&self) -> Option<A> { None }
    fn change<V>(&mut self, view: &View<'_, '_, K, V, (P, A)>, slot: u32, _: Option<&(P, A)>) where K: Ord {
        self.seg.set(slot, view.item(slot).map(|(_, a)| a.clone()), &self.op);
    }
    fn finish<V>(&mut self, _: &View<'_, '_, K, V, (P, A)>) -> Option<A> where K: Ord { self.seg.root().cloned() }
    const REBUILDS: bool = true;
    fn rebuild<V>(&mut self, view: &View<'_, '_, K, V, (P, A)>) where K: Ord { self.seg.refill(view, &self.op) }
}

/// How a chain breaks ties: by key (an ordered chain) or by storage slot
/// (unordered: cheaper, keys never compared). A type, so the choice is
/// made when compiling, not on each comparison.
pub trait Ties { #[doc(hidden)] const BY_KEY: bool; }
/// Ties break by key.
pub struct ByKey;
/// Ties break by storage slot.
pub struct BySlot;
impl Ties for ByKey { const BY_KEY: bool = true; }
impl Ties for BySlot { const BY_KEY: bool = false; }

/// `max`/`min` (DESIGN_LOG 58): the best item and its key, the first of
/// equal ones in key order (`T = ByKey`), else in slot order (`BySlot`). It counts ties, and knows the winner: a
/// change costs O(1) unless it takes the winner, then the next tie after
/// it is found by a scan up to it, and with no tie left everything is
/// scanned, once, at the next result.
pub(crate) struct BestSink<A, const MAX: bool, T, R> {
    _ties: PhantomData<fn() -> T>,
    /// How items compare: their own order, a key's, a comparator's.
    rank: R,
    /// A copy of the best item, for comparing after its entry left.
    value: Option<A>,
    ties: usize,
    winner: Option<u32>,
    left: Option<u32>,
    candidate: Option<u32>,
    stale: bool,
}

impl<A: Clone, const MAX: bool, T: Ties, R: Rank<A>> BestSink<A, MAX, T, R> {
    pub(crate) fn new(rank: R) -> Self { BestSink { _ties: PhantomData, rank, value: None, ties: 0, winner: None, left: None, candidate: None, stale: false } }
    #[inline]
    fn beats(&self, a: &A, b: &A) -> bool { let o = self.rank.rank(a, b); if MAX { o.is_gt() } else { o.is_lt() } }
    #[inline]
    fn ties_with(&self, a: &A, b: &A) -> bool { self.rank.rank(a, b).is_eq() }
    /// Slot `a` wins over slot `b` among ties: as std, `max` keeps the
    /// last of equal items and `min` the first, in key order (in slot
    /// order unordered).
    #[inline]
    fn before<K: Ord, V, P>(&self, view: &View<'_, '_, K, V, (P, A)>, a: u32, b: u32) -> bool {
        let earlier = if T::BY_KEY { view.key(a) < view.key(b) } else { a < b };
        if MAX { !earlier && a != b } else { earlier }
    }
    fn reset(&mut self) { (self.value, self.ties, self.winner, self.left, self.candidate, self.stale) = (None, 0, None, None, None, false); }
}

impl<K: Clone + PartialEq, P, A: Clone + PartialEq, const MAX: bool, T: Ties, R: Rank<A>> Sink<K, (P, A)> for BestSink<A, MAX, T, R> {
    type Out = Option<(K, A)>;
    fn empty(&self) -> Self::Out { None }

    fn change<V>(&mut self, view: &View<'_, '_, K, V, (P, A)>, slot: u32, old: Option<&(P, A)>) where K: Ord {
        if self.stale { return; }
        if let Some((_, old)) = old && self.value.as_ref().is_some_and(|b| self.ties_with(old, b)) {
            self.ties -= 1;
            if self.ties == 0 { self.stale = true; return; }
            if self.winner == Some(slot) { self.winner = None; self.left = Some(slot); }
            // A tie that came while the winner was unknown, gone again:
            // others may have come before it, so look at everything.
            if self.candidate == Some(slot) { self.stale = true; return; }
        }
        let Some((_, new)) = view.item(slot) else { return };
        match &self.value {
            None => { self.value = Some(new.clone()); self.ties = 1; self.winner = Some(slot); }
            Some(best) if self.beats(new, best) => {
                self.value = Some(new.clone());
                self.ties = 1;
                self.winner = Some(slot);
                self.left = None;
                self.candidate = None;
            }
            Some(best) if self.ties_with(new, best) => {
                self.ties += 1;
                match self.winner {
                    Some(w) => if self.before(view, slot, w) { self.winner = Some(slot); },
                    None => if self.candidate.is_none_or(|c| self.before(view, slot, c)) { self.candidate = Some(slot); },
                }
            }
            Some(_) => {}
        }
    }

    const REBUILDS: bool = true;
    fn rebuild<V>(&mut self, _: &View<'_, '_, K, V, (P, A)>) where K: Ord { self.reset(); self.stale = true; }

    fn finish<V>(&mut self, view: &View<'_, '_, K, V, (P, A)>) -> Self::Out where K: Ord {
        if self.stale {
            // Everything, in two sweeps over the items in slot order. First
            // the best value: a select per item, no branch, over each full
            // word (a vector max or min for numbers).
            let pick = |m: A, a: &A| if self.beats(a, &m) { a.clone() } else { m };
            let mut best: Option<A> = None;
            for (base, bits, full) in view.items.words() {
                let local = match full {
                    Some(items) => items[1..].iter().fold(Some(items[0].1.clone()), |m, (_, a)| m.map(|m| pick(m, a))),
                    None => Bits(bits).filter_map(|i| view.item(base + i)).fold(None, |m: Option<A>, (_, a)| Some(match m { Some(m) => pick(m, a), None => a.clone() })),
                };
                if let Some(l) = local { best = Some(match best { Some(b) => pick(b, &l), None => l }); }
            }
            self.reset();
            if let Some(value) = best {
                // Then the ties: counted by a compare per item, and the
                // winner chosen among them alone (keys compared only there).
                let (mut ties, mut winner) = (0usize, None::<u32>);
                let mut take = |slot: u32| winner = Some(match winner { Some(w) if !self.before(view, slot, w) => w, _ => slot });
                for (base, bits, full) in view.items.words() {
                    match full {
                        Some(items) => {
                            let n = items.iter().filter(|(_, a)| self.ties_with(a, &value)).count();
                            if n == 0 { continue; }
                            ties += n;
                            for (i, (_, a)) in items.iter().enumerate() { if self.ties_with(a, &value) { take(base + i as u32); } }
                        }
                        None => for i in Bits(bits) {
                            if view.item(base + i).is_some_and(|(_, a)| self.ties_with(a, &value)) { ties += 1; take(base + i); }
                        },
                    }
                }
                self.value = Some(value);
                self.ties = ties;
                self.winner = winner;
            }
        } else if self.winner.is_none() && self.value.is_some() {
            // The winner left, but ties remain, all on its losing side (after
            // it for `min`, before it for `max`): the nearest, unless a tie
            // that came meanwhile wins over it.
            let after = self.left.expect("the winner that left");
            let value = self.value.as_ref().expect("a best value");
            let holds = |slot: u32| view.item(slot).is_some_and(|(_, c)| self.ties_with(c, value));
            let next = match (T::BY_KEY, MAX) {
                (true, false) => view.inner.index.range((core::ops::Bound::Excluded(view.key(after)), core::ops::Bound::Unbounded)).map(|(_, &slot)| slot).find(|&slot| holds(slot)),
                (true, true) => view.inner.index.range(..view.key(after)).rev().map(|(_, &slot)| slot).find(|&slot| holds(slot)),
                (false, false) => view.items.iter().map(|(slot, _)| slot).find(|&slot| slot > after && holds(slot)),
                (false, true) => view.items.iter().map(|(slot, _)| slot).filter(|&slot| slot < after && holds(slot)).last(),
            };
            self.winner = match (next, self.candidate) {
                (Some(n), Some(c)) => Some(if self.before(view, c, n) { c } else { n }),
                (n, c) => n.or(c),
            };
            debug_assert!(self.winner.is_some(), "a tie remains");
        }
        self.left = None;
        self.candidate = None;
        // The winner's own item: equal rank need not mean an equal item.
        let result = self.winner.and_then(|w| view.item(w).map(|(_, a)| (view.key(w).clone(), a.clone())));
        #[cfg(debug_assertions)]
        {
            // What a run from scratch gives, in the tie order.
            let mut fresh: Option<(u32, &A)> = None;
            for (slot, (_, c)) in view.items.iter() {
                let better = match fresh { None => true, Some((w, b)) => self.beats(c, b) || (self.ties_with(c, b) && self.before(view, slot, w)) };
                if better { fresh = Some((slot, c)); }
            }
            debug_assert!(result.as_ref().map(|(k, v)| (k, v)) == fresh.map(|(w, b)| (view.key(w), b)), "max/min: incremental result differs from a full scan");
        }
        result
    }
}

/// A positioned chain's bounds: positions `front..len - back`, read
/// forward or `reversed`.
#[derive(Clone, Copy)]
pub(crate) struct Bounds { front: usize, back: usize, reversed: bool }

impl Bounds {
    fn visible(self, len: usize) -> usize { len.saturating_sub(self.front + self.back) }
    /// The order position of the `i`th visible item.
    fn position(self, len: usize, i: usize) -> Option<usize> {
        if i >= self.visible(len) { return None; }
        Some(if self.reversed { len - 1 - self.back - i } else { self.front + i })
    }
}

/// What an ordered chain's consumer asks of its order.
pub(crate) trait Pick<K, P, W> {
    type Out: PartialEq;
    fn empty(&self) -> Self::Out;
    fn pick<V>(&self, tree: &Tree<(P, K)>, view: &View<'_, '_, K, V, (P, W)>, cmp: &impl Fn(&(P, K), &(P, K)) -> core::cmp::Ordering) -> Self::Out where K: Ord + Clone, P: Clone, W: Clone;
}

/// The item at an order position and its key.
fn at<K: Ord + Clone, V, P, W: Clone>(tree: &Tree<(P, K)>, view: &View<'_, '_, K, V, (P, W)>, position: usize) -> Option<(K, W)> {
    let slot = tree.nth(position)?;
    view.item(slot).map(|(_, w)| (view.key(slot).clone(), w.clone()))
}

/// The `at`th visible item (`None`: the last).
pub(crate) struct At { bounds: Bounds, at: Option<usize> }
/// The first `n` visible items.
pub(crate) struct Window { bounds: Bounds, n: usize }
/// Where a key's item is.
pub(crate) struct PositionOf<K>(K);

impl<K: PartialEq, P, W: PartialEq> Pick<K, P, W> for At {
    type Out = Option<(K, W)>;
    fn empty(&self) -> Self::Out { None }
    fn pick<V>(&self, tree: &Tree<(P, K)>, view: &View<'_, '_, K, V, (P, W)>, _: &impl Fn(&(P, K), &(P, K)) -> core::cmp::Ordering) -> Self::Out where K: Ord + Clone, P: Clone, W: Clone {
        let len = tree.len();
        let i = match self.at { Some(i) => i, None => self.bounds.visible(len).checked_sub(1)? };
        at(tree, view, self.bounds.position(len, i)?)
    }
}

impl<K: PartialEq, P, W: PartialEq> Pick<K, P, W> for Window {
    type Out = Vec<(K, W)>;
    fn empty(&self) -> Self::Out { Vec::new() }
    fn pick<V>(&self, tree: &Tree<(P, K)>, view: &View<'_, '_, K, V, (P, W)>, _: &impl Fn(&(P, K), &(P, K)) -> core::cmp::Ordering) -> Self::Out where K: Ord + Clone, P: Clone, W: Clone {
        let len = tree.len();
        (0..self.n.min(self.bounds.visible(len))).filter_map(|i| at(tree, view, self.bounds.position(len, i)?)).collect()
    }
}

impl<K, P, W> Pick<K, P, W> for PositionOf<K> {
    type Out = Option<usize>;
    fn empty(&self) -> Self::Out { None }
    fn pick<V>(&self, tree: &Tree<(P, K)>, view: &View<'_, '_, K, V, (P, W)>, cmp: &impl Fn(&(P, K), &(P, K)) -> core::cmp::Ordering) -> Self::Out where K: Ord + Clone, P: Clone, W: Clone {
        let &slot = view.inner.index.get(&self.0)?;
        let (p, _) = view.item(slot)?;
        tree.rank(&(p.clone(), self.0.clone()), cmp)
    }
}

/// An ordered chain's positions: its items' `(order key, key)` in sorted
/// blocks, compared by the chain's rank then key, and what to pick.
pub(crate) struct OrderSink<P, K, Q, R> { tree: Tree<(P, K)>, pick: Q, rank: R }

impl<P, K, Q, R> OrderSink<P, K, Q, R> {
    pub(crate) fn new(pick: Q, rank: R) -> Self { OrderSink { tree: Tree::new(), pick, rank } }
}

/// The order of `(order key, key)` pairs: by `rank`, then by key.
#[inline]
fn by<P, K: Ord>(rank: &impl Rank<P>) -> impl Fn(&(P, K), &(P, K)) -> core::cmp::Ordering + '_ { move |a, b| rank.rank(&a.0, &b.0).then_with(|| a.1.cmp(&b.1)) }

impl<K: Ord + Clone, P: Clone, W: Clone, Q: Pick<K, P, W>, R: Rank<P>> Sink<K, (P, W)> for OrderSink<P, K, Q, R> {
    type Out = Q::Out;
    fn empty(&self) -> Q::Out { self.pick.empty() }

    fn change<V>(&mut self, view: &View<'_, '_, K, V, (P, W)>, slot: u32, old: Option<&(P, W)>) where K: Ord {
        let new = view.item(slot);
        // Only the item changed, not its place.
        if let (Some((a, _)), Some((b, _))) = (old, new) && self.rank.rank(a, b).is_eq() { return; }
        let key = view.key(slot);
        let cmp = by(&self.rank);
        if let Some((p, _)) = old { self.tree.remove(&(p.clone(), key.clone()), &cmp); }
        if let Some((p, _)) = new { self.tree.insert((p.clone(), key.clone()), slot, &cmp); }
    }

    const REBUILDS: bool = true;
    fn rebuild<V>(&mut self, view: &View<'_, '_, K, V, (P, W)>) where K: Ord {
        let cmp = by(&self.rank);
        let mut all: Vec<((P, K), u32)> = view.items.iter().map(|(slot, (p, _))| ((p.clone(), view.key(slot).clone()), slot)).collect();
        all.sort_unstable_by(|a, b| cmp(&a.0, &b.0));
        self.tree = Tree::from_sorted(all);
    }

    fn finish<V>(&mut self, view: &View<'_, '_, K, V, (P, W)>) -> Q::Out where K: Ord {
        let cmp = by(&self.rank);
        #[cfg(debug_assertions)]
        {
            let mut fresh: Vec<(u32, (&P, &K))> = view.items.iter().map(|(slot, (p, _))| (slot, (p, view.key(slot)))).collect();
            fresh.sort_by(|a, b| self.rank.rank(a.1.0, b.1.0).then_with(|| a.1.1.cmp(b.1.1)));
            debug_assert_eq!(self.tree.len(), fresh.len(), "order: size");
            for (i, (slot, _)) in fresh.iter().enumerate() {
                debug_assert_eq!(self.tree.nth(i), Some(*slot), "order: differs from a sort from scratch at {i}");
            }
        }
        self.pick.pick(&self.tree, view, &cmp)
    }
}

/// `position(p)`: two orders, every item and those `p` said yes to; the
/// answer is where the first yes is among all. O(log n) a change.
pub(crate) struct PositionSink<P, K, R> { pub(crate) all: Tree<(P, K)>, pub(crate) hits: Tree<(P, K)>, pub(crate) rank: R }

impl<K: Ord + Clone, P: Clone, R: Rank<P>> Sink<K, (P, bool)> for PositionSink<P, K, R> {
    type Out = Option<usize>;
    fn empty(&self) -> Option<usize> { None }

    fn change<V>(&mut self, view: &View<'_, '_, K, V, (P, bool)>, slot: u32, old: Option<&(P, bool)>) where K: Ord {
        let key = view.key(slot);
        let cmp = by(&self.rank);
        if let Some((p, hit)) = old {
            let item = (p.clone(), key.clone());
            if *hit { self.hits.remove(&item, &cmp); }
            self.all.remove(&item, &cmp);
        }
        if let Some((p, hit)) = view.item(slot) {
            let item = (p.clone(), key.clone());
            if *hit { self.hits.insert(item.clone(), slot, &cmp); }
            self.all.insert(item, slot, &cmp);
        }
    }

    const REBUILDS: bool = true;
    fn rebuild<V>(&mut self, view: &View<'_, '_, K, V, (P, bool)>) where K: Ord {
        let cmp = by(&self.rank);
        let mut all: Vec<((P, K), u32, bool)> = view.items.iter().map(|(slot, (p, hit))| ((p.clone(), view.key(slot).clone()), slot, *hit)).collect();
        all.sort_unstable_by(|a, b| cmp(&a.0, &b.0));
        self.hits = Tree::from_sorted(all.iter().filter(|e| e.2).map(|(item, slot, _)| (item.clone(), *slot)).collect());
        self.all = Tree::from_sorted(all.into_iter().map(|(item, slot, _)| (item, slot)).collect());
    }

    fn finish<V>(&mut self, view: &View<'_, '_, K, V, (P, bool)>) -> Option<usize> where K: Ord {
        let first = self.hits.nth(0)?;
        let (p, _) = view.item(first)?;
        self.all.rank(&(p.clone(), view.key(first).clone()), &by(&self.rank))
    }
}

/// `collect` of an unordered chain: the items in a dense vector, an item
/// that leaves swapped out from the back (O(1)). Per slot, where its item
/// is; per position, whose it is. Changes apply when the driver's run
/// ends, on a copy while the run is pending (a transition shows readers
/// outside rules the last final vector).
pub(crate) struct Bagged<'s, K, W> {
    pub(crate) cell: Derived<'s, Vec<(K, W)>>,
    keys: UnsafeCell<Vec<K>>,
    at: UnsafeCell<Vec<u32>>,
    owner: UnsafeCell<Vec<u32>>,
    pending: UnsafeCell<Vec<(u32, Option<W>)>>,
    /// Per slot, its place in `pending`, or `ABSENT`.
    queued: UnsafeCell<Vec<u32>>,
}

const ABSENT: u32 = u32::MAX;

impl<'s, K, W> Bagged<'s, K, W> {
    pub(crate) fn new() -> Self {
        Bagged { cell: Derived { id: 0, value: UnsafeCell::new(Vec::new()), _brand: PhantomData }, keys: UnsafeCell::new(Vec::new()), at: UnsafeCell::new(Vec::new()), owner: UnsafeCell::new(Vec::new()), pending: UnsafeCell::new(Vec::new()), queued: UnsafeCell::new(Vec::new()) }
    }
}

impl<'s, 'env: 's, K: Ord + Clone + 's, W: Clone + PartialEq> crate::EntryOut<'s, 'env, K, W> for Bagged<'s, K, W> {
    const LAZY: bool = true;

    fn grow(&self, key: &K, slot: u32, _node: u32) {
        // SAFETY: only the driver's run touches these.
        let (keys, at, queued) = unsafe { (&mut *self.keys.get(), &mut *self.at.get(), &mut *self.queued.get()) };
        debug_assert_eq!(keys.len(), slot as usize);
        keys.push(key.clone());
        at.push(ABSENT);
        queued.push(ABSENT);
    }

    fn put(&self, _cx: &Cx<'s, 'env>, slot: u32, new: Option<W>) -> bool {
        // SAFETY: as in `grow`; the vector is read, not written, here.
        let (at, pending, queued, bag) = unsafe { (&*self.at.get(), &mut *self.pending.get(), &mut *self.queued.get(), &*self.cell.value.get()) };
        let latest = match (queued[slot as usize], at[slot as usize]) {
            (ABSENT, ABSENT) => None,
            (ABSENT, i) => Some(&bag[i as usize].1),
            (q, _) => pending[q as usize].1.as_ref(),
        };
        if latest == new.as_ref() { return false; }
        match queued[slot as usize] {
            ABSENT => { queued[slot as usize] = pending.len() as u32; pending.push((slot, new)); }
            q => pending[q as usize].1 = new,
        }
        true
    }

    fn report(&self, cx: &Cx<'s, 'env>) -> Aspects {
        // SAFETY: as in `grow`.
        let (keys, at, owner, pending, queued) = unsafe { (&*self.keys.get(), &mut *self.at.get(), &mut *self.owner.get(), &mut *self.pending.get(), &mut *self.queued.get()) };
        if pending.is_empty() { return Aspects::NONE; }
        for &(slot, _) in pending.iter() { queued[slot as usize] = ABSENT; }
        // SAFETY: the driver is computing: no reference to the vector is
        // alive (S4).
        let value = unsafe { &mut *self.cell.value.get() };
        let apply = |bag: &mut Vec<(K, W)>, at: &mut Vec<u32>, owner: &mut Vec<u32>, pending: &mut Vec<(u32, Option<W>)>| {
            for (slot, new) in pending.drain(..) {
                match (at[slot as usize], new) {
                    (ABSENT, None) => {}
                    (ABSENT, Some(w)) => { at[slot as usize] = bag.len() as u32; owner.push(slot); bag.push((keys[slot as usize].clone(), w)); }
                    (i, Some(w)) => bag[i as usize].1 = w,
                    (i, None) => {
                        bag.swap_remove(i as usize);
                        owner.swap_remove(i as usize);
                        if (i as usize) < bag.len() { at[owner[i as usize] as usize] = i; }
                        at[slot as usize] = ABSENT;
                    }
                }
            }
        };
        if cx.run_pending() {
            let mut next = value.clone();
            apply(&mut next, at, owner, pending);
            cx.store(value, next);
        } else {
            apply(value, at, owner, pending);
        }
        ALL
    }

    fn owned_nodes(&self) -> Vec<u32> { Vec::new() }
}

/// A pipeline a builder installs: its own graph node computes it, and it
/// may listen to a source's slot changes. An implementation detail of the
/// chains.
#[doc(hidden)]
pub trait Pipeline<'s, 'env> {
    /// Made, before its first run: `node` is its node; `me` is it as a
    /// listener, to hand to what it listens to.
    #[doc(hidden)]
    fn __attach(&mut self, cx: &mut Cx<'s, 'env>, node: u32, me: Listener<'s>);
    /// Its node's run: what of its result changed.
    #[doc(hidden)]
    fn __run(&self, cx: &Cx<'s, 'env>) -> Aspects;
    /// A source slot changed.
    #[doc(hidden)]
    fn __touch(&self, _slot: u32) {}
    /// Nodes it made besides its own, freed with its scope.
    #[doc(hidden)]
    fn __owned_nodes(&self) -> Vec<u32> { Vec::new() }
    /// Its slot in `Graph::maps`, freed with its scope.
    #[doc(hidden)]
    fn __map_slot(&self) -> Option<u32> { None }
    /// Leaves what outlives it, before its scope's memory goes.
    #[doc(hidden)]
    fn __detach(&self) {}
}

/// A pipeline as a listener of its source's slot changes.
#[doc(hidden)]
pub struct Listener<'s>(*const (dyn crate::Touch + 's));

/// A pipeline as the graph sees it: its node's rule, a source's listener,
/// and a scope's owned part. `repr(transparent)`: the pipeline's address.
#[repr(transparent)]
pub(crate) struct Installed<P>(pub(crate) P);

impl<'s, 'env: 's, P: Pipeline<'s, 'env>> crate::Recompute<'s, 'env> for Installed<P> {
    fn recompute(&self, cx: &Cx<'s, 'env>) -> Aspects { self.0.__run(cx) }
}

impl<'s, 'env: 's, P: Pipeline<'s, 'env>> crate::Touch for Installed<P> {
    fn touch(&self, slot: u32) { self.0.__touch(slot) }
}

impl<'s, 'env: 's, P: Pipeline<'s, 'env>> crate::OwnedNodes for Installed<P> {
    fn owned_nodes(&self) -> Vec<u32> { self.0.__owned_nodes() }
    fn map_slot(&self) -> Option<u32> { self.0.__map_slot() }
    fn detach(&self) { self.0.__detach() }
}

impl<'s, 'env: 's, P: Pipeline<'s, 'env>> Installed<P> {
    /// Installs `this` (allocated, its address final) as node `node`'s
    /// rule, listener `me`, and runs it once.
    ///
    /// # Safety
    /// `this` stays allocated until the node is freed, and `compute` and
    /// `me` point to it.
    pub(crate) unsafe fn install(this: *mut Self, cx: &mut Cx<'s, 'env>, node: u32, compute: *const (dyn crate::Recompute<'s, 'env> + 's), me: *const (dyn crate::Touch + 's)) {
        // SAFETY: the caller's.
        unsafe { (*this).0.__attach(cx, node, Listener(me)) };
        let graph = cx.graph.get_mut();
        graph.set_kind(node, Kind::Derived(compute));
        graph.nodes[node as usize].mark = Mark::Dirty;
        cx.refresh(node);
    }
}

/// A chain without stages, reduced straight from its source: per slot the
/// last item (`map` of the entry), and a sink.
pub(crate) struct Reduce<'s, K, V, W, M, S: Sink<K, W>> {
    pub(crate) cell: Derived<'s, S::Out>,
    source: &'s Keyed<'s, K, V>,
    map: M,
    pending: UnsafeCell<Vec<u32>>,
    queued: UnsafeCell<Vec<bool>>,
    items: UnsafeCell<Items<W>>,
    sink: UnsafeCell<S>,
}

impl<'s, K, V, W, M, S: Sink<K, W>> Reduce<'s, K, V, W, M, S> {
    pub(crate) fn new(source: &'s Keyed<'s, K, V>, map: M, sink: S) -> Self {
        let empty = sink.empty();
        Reduce { cell: Derived { id: 0, value: UnsafeCell::new(empty), _brand: PhantomData }, source, map, pending: UnsafeCell::new(Vec::new()), queued: UnsafeCell::new(Vec::new()), items: UnsafeCell::new(Items::new()), sink: UnsafeCell::new(sink) }
    }
}

impl<'s, 'env: 's, K: Ord, V, W, M: Fn(&Cx<'s, 'env>, &K, &V) -> W, S: Sink<K, W>> Pipeline<'s, 'env> for Reduce<'s, K, V, W, M, S> {
    fn __attach(&mut self, _cx: &mut Cx<'s, 'env>, node: u32, me: Listener<'s>) {
        self.cell.id = node;
        // SAFETY: made under `&mut Cx`: no reference into the source is alive.
        let inner = unsafe { &mut *self.source.inner.get() };
        // Every present entry, pending: the first run takes them in.
        *self.pending.get_mut() = (0..inner.slots.len() as u32).filter(|&s| inner.slots[s as usize].value.is_some()).collect();
        *self.queued.get_mut() = inner.slots.iter().map(|s| s.value.is_some()).collect();
        inner.folds.push(me.0);
    }

    fn __run(&self, cx: &Cx<'s, 'env>) -> Aspects {
        // A projection reports its changes when it runs: refresh it first.
        cx.read_node(self.source.changes);
        // SAFETY: refreshes hold `&Cx`, so no collection write (and no
        // `touch`) runs now; only this run touches these.
        let (pending, queued, items, sink) = unsafe { (&mut *self.pending.get(), &mut *self.queued.get(), &mut *self.items.get(), &mut *self.sink.get()) };
        let inner = unsafe { &*self.source.inner.get() };
        // A batch touching most slots: items first, then one sweep.
        let rebuild = S::REBUILDS && bulk(pending.len(), inner.slots.len());
        for slot in pending.drain(..) {
            queued[slot as usize] = false;
            let entry = &inner.slots[slot as usize];
            let new = entry.value.as_ref().map(|v| (self.map)(cx, &entry.key, v));
            let old = items.replace(slot, new);
            if !rebuild { sink.change(&View { inner, items: &*items }, slot, old.as_ref()); }
        }
        if rebuild { sink.rebuild(&View { inner, items: &*items }); }
        let result = sink.finish(&View { inner, items: &*items });
        // SAFETY: as in `Compute::recompute`.
        let value = unsafe { &mut *self.cell.value.get() };
        if *value == result { Aspects::NONE } else { cx.store(value, result); ALL }
    }

    fn __touch(&self, slot: u32) {
        // SAFETY: as in `FoldState::touch`: called only from collection
        // writes, which hold `&mut Cx`.
        let queued = unsafe { &mut *self.queued.get() };
        if queued.len() <= slot as usize { queued.resize(slot as usize + 1, false); }
        if !queued[slot as usize] {
            queued[slot as usize] = true;
            unsafe { &mut *self.pending.get() }.push(slot);
        }
    }

    fn __detach(&self) {
        let me = self as *const Self as *const u8;
        // SAFETY: as in `FoldState::detach`.
        unsafe { &mut *self.source.inner.get() }.folds.retain(|&touch| touch as *const u8 != me);
    }
}

/// A [`MapRule`](crate::MapRule)'s outputs going to a sink, not a
/// collection: per slot the last item, the slots changed in this run with
/// their old items, and the result cell (the rule's own node).
pub(crate) struct Reduced<'s, K, V, W, S: Sink<K, W>> {
    pub(crate) cell: Derived<'s, S::Out>,
    source: &'s Keyed<'s, K, V>,
    items: UnsafeCell<Items<W>>,
    changed: UnsafeCell<Vec<(u32, Option<W>)>>,
    seen: UnsafeCell<Vec<bool>>,
    sink: UnsafeCell<S>,
}

impl<'s, K, V, W, S: Sink<K, W>> Reduced<'s, K, V, W, S> {
    pub(crate) fn new(source: &'s Keyed<'s, K, V>, sink: S) -> Self {
        let empty = sink.empty();
        Reduced { cell: Derived { id: 0, value: UnsafeCell::new(empty), _brand: PhantomData }, source, items: UnsafeCell::new(Items::new()), changed: UnsafeCell::new(Vec::new()), seen: UnsafeCell::new(Vec::new()), sink: UnsafeCell::new(sink) }
    }
}

impl<'s, 'env: 's, K: Ord + Clone + 's, V, W: PartialEq, S: Sink<K, W>> crate::EntryOut<'s, 'env, K, W> for Reduced<'s, K, V, W, S> {
    const LAZY: bool = true;

    fn grow(&self, _key: &K, slot: u32, _node: u32) {
        // SAFETY: only the driver's run touches these.
        let (items, seen) = unsafe { (&mut *self.items.get(), &mut *self.seen.get()) };
        debug_assert_eq!(items.len(), slot as usize);
        items.grow_to(slot as usize + 1);
        seen.push(false);
    }

    fn put(&self, _cx: &Cx<'s, 'env>, slot: u32, new: Option<W>) -> bool {
        // SAFETY: as in `grow`.
        let (items, seen, changed) = unsafe { (&mut *self.items.get(), &mut *self.seen.get(), &mut *self.changed.get()) };
        if items.get(slot) == new.as_ref() { return false; }
        let old = items.replace(slot, new);
        // An entry may run twice in one driver run: the sink hears the
        // first old item and the last new one.
        if !seen[slot as usize] { seen[slot as usize] = true; changed.push((slot, old)); }
        true
    }

    fn report(&self, cx: &Cx<'s, 'env>) -> Aspects {
        // SAFETY: as in `grow`; the source is read under `&Cx` (S4).
        let (items, seen, changed, sink) = unsafe { (&*self.items.get(), &mut *self.seen.get(), &mut *self.changed.get(), &mut *self.sink.get()) };
        let inner = unsafe { &*self.source.inner.get() };
        // A batch touching most slots: one sweep over the items.
        if S::REBUILDS && bulk(changed.len(), items.len()) {
            for (slot, _) in changed.drain(..) { seen[slot as usize] = false; }
            sink.rebuild(&View { inner, items: &*items });
        }
        for (slot, old) in changed.drain(..) {
            seen[slot as usize] = false;
            sink.change(&View { inner, items: &*items }, slot, old.as_ref());
        }
        let result = sink.finish(&View { inner, items: &*items });
        // SAFETY: as in `Compute::recompute`.
        let value = unsafe { &mut *self.cell.value.get() };
        if *value == result { Aspects::NONE } else { cx.store(value, result); ALL }
    }

    fn owned_nodes(&self) -> Vec<u32> { Vec::new() }
}

impl<'s, 'env: 's, K: Ord + Clone + 's, V: 's, W: PartialEq + 's, F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W>, S: Sink<K, W>> Pipeline<'s, 'env> for crate::MapRule<'s, 'env, K, V, W, F, Reduced<'s, K, V, W, S>> {
    fn __attach(&mut self, cx: &mut Cx<'s, 'env>, node: u32, me: Listener<'s>) {
        self.out.cell.id = node;
        lazy_attach(self.source, self.lazy.get_mut(), me);
        self.owner = cx.map_slot(node);
    }
    fn __run(&self, cx: &Cx<'s, 'env>) -> Aspects { crate::Recompute::recompute(self, cx) }
    fn __touch(&self, slot: u32) { lazy_touch(&self.lazy, slot) }
    fn __owned_nodes(&self) -> Vec<u32> { lazy_nodes(&self.lazy) }
    fn __map_slot(&self) -> Option<u32> { Some(self.owner) }
    fn __detach(&self) { lazy_detach(self.source, self) }
}

/// A lazy pipeline listens to its source's slot notices; the slots present
/// now are pending, for its first run.
fn lazy_attach<'s, K, V>(source: &'s Keyed<'s, K, V>, lazy: &mut crate::LazyEntries, me: Listener<'s>) {
    // SAFETY: made under `&mut Cx`: no reference into the source is alive.
    let inner = unsafe { &mut *source.inner.get() };
    for (slot, entry) in inner.slots.iter().enumerate() { if entry.value.is_some() { lazy.touch(slot as u32); } }
    inner.folds.push(me.0);
}

fn lazy_touch(lazy: &UnsafeCell<crate::LazyEntries>, slot: u32) {
    // SAFETY: notices come from collection writes (under `&mut Cx`) or a
    // source projection's run, never while the rule reads its bookkeeping.
    unsafe { &mut *lazy.get() }.touch(slot)
}

fn lazy_nodes(lazy: &UnsafeCell<crate::LazyEntries>) -> Vec<u32> {
    // SAFETY: read when the owning scope is freed: nothing else runs.
    unsafe { &*lazy.get() }.nodes.iter().copied().filter(|&n| n != crate::NO_NODE).collect()
}

fn lazy_detach<'s, K, V, T>(source: &'s Keyed<'s, K, V>, me: &T) {
    let me = me as *const T as *const u8;
    // SAFETY: as in `Reduce::__detach`.
    unsafe { &mut *source.inner.get() }.folds.retain(|&touch| touch as *const u8 != me);
}

impl<'s, 'env: 's, K: Ord + Clone + 's, V: 's, W: PartialEq + 's, F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W>> Pipeline<'s, 'env> for crate::MapRule<'s, 'env, K, V, W, F, crate::Collected<'s, K, W>> {
    fn __attach(&mut self, cx: &mut Cx<'s, 'env>, node: u32, _: Listener<'s>) {
        // The output collection's two collection-wide flags read the driver.
        let (structure, structure_flag) = cx.new_flag(node);
        let (changes, changes_flag) = cx.new_flag(node);
        let out = &mut self.out.out;
        out.structure = structure;
        out.changes = changes;
        out.driver = Some(node);
        *out.flags.get_mut() = alloc::vec![structure_flag, changes_flag];
        self.owner = cx.map_slot(node);
    }
    fn __run(&self, cx: &Cx<'s, 'env>) -> Aspects { crate::Recompute::recompute(self, cx) }
    fn __owned_nodes(&self) -> Vec<u32> {
        // The output's nodes (flags, entries, absent keys) and adopted
        // flags; not the driver, which is the pipeline's own node.
        let driver = self.out.out.driver;
        let mut nodes = crate::OwnedNodes::owned_nodes(&self.out.out);
        nodes.retain(|&n| Some(n) != driver);
        nodes.extend(crate::EntryOut::<'s, 'env, K, W>::owned_nodes(&self.out));
        nodes
    }
    fn __map_slot(&self) -> Option<u32> { Some(self.owner) }
}

impl<'s, 'env: 's, K: Ord + Clone + 's, V: 's, W: Clone + PartialEq + 's, F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W>> Pipeline<'s, 'env> for crate::MapRule<'s, 'env, K, V, W, F, Bagged<'s, K, W>> {
    fn __attach(&mut self, cx: &mut Cx<'s, 'env>, node: u32, me: Listener<'s>) {
        self.out.cell.id = node;
        lazy_attach(self.source, self.lazy.get_mut(), me);
        self.owner = cx.map_slot(node);
    }
    fn __run(&self, cx: &Cx<'s, 'env>) -> Aspects { crate::Recompute::recompute(self, cx) }
    fn __touch(&self, slot: u32) { lazy_touch(&self.lazy, slot) }
    fn __owned_nodes(&self) -> Vec<u32> { lazy_nodes(&self.lazy) }
    fn __map_slot(&self) -> Option<u32> { Some(self.owner) }
    fn __detach(&self) { lazy_detach(self.source, self) }
}
