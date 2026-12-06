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
    /// keys are: numbers, strings, enums), or nothing.
    type Key: Ord + Clone + 'static;
    /// How ties break.
    type Ties: Ties + 'static;
}
impl Order for KeyOrder { type Key = (); type Ties = ByKey; }
impl<S: Ord + Clone + 'static> Order for SortedBy<S> { type Key = S; type Ties = ByKey; }
impl Order for Unordered { type Key = (); type Ties = BySlot; }

/// An order with positions: key order, or sorted.
#[doc(hidden)]
pub trait Positional: Order {}
impl Positional for KeyOrder {}
impl<S: Ord + Clone + 'static> Positional for SortedBy<S> {}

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

    /// Each item through `f`, in the same order.
    fn map<W, F: Fn(&Cx<'s, 'env>, &Self::Key, &Self::Item) -> W>(self, f: F) -> Map<Self, F, W> { Map { chain: self, f, _w: PhantomData } }

    /// The items `keep` keeps.
    fn filter<F: Fn(&Cx<'s, 'env>, &Self::Key, &Self::Item) -> bool>(self, keep: F) -> Filter<Self, F> { Filter { chain: self, keep } }

    /// Each item through `f`, those it gives `None` left out.
    fn filter_map<W, F: Fn(&Cx<'s, 'env>, &Self::Key, &Self::Item) -> Option<W>>(self, f: F) -> FilterMap<Self, F, W> { FilterMap { chain: self, f, _w: PhantomData } }

    /// The items in the order of `by(cx, key, item)`, then key, kept in
    /// sorted blocks: a change costs O(log n) and a move within one block.
    fn sort_by<S: Ord + Clone + 'static, F: Fn(&Cx<'s, 'env>, &Self::Key, &Self::Item) -> S>(self, by: F) -> SortBy<Self, F, S> { SortBy { chain: self, by, _s: PhantomData } }

    /// The same items with no order ([`Unordered`]).
    fn unordered(self) -> NoOrder<Self> { NoOrder { chain: self } }

    /// The first `n` items in the order, to collect.
    fn take(self, n: usize) -> Take<Self> where 's: 'h, 'env: 's, Self::Order: Positional { Take { chain: self, n } }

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

    /// The largest item and its key: of equal ones, the first in key order
    /// (by slot, unordered). O(1) a change unless it takes the winner: then
    /// the next equal one after it, or, with none left, a scan on the next
    /// read.
    fn max<C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, Option<(Self::Key, Self::Item)>> where 's: 'h, 'env: 's, Self: 'h, Self::Item: 's, Self::Item: Ord + Clone {
        self.__reduce(cx, BestSink::<Self::Item, true, <Self::Order as Order>::Ties>::new())
    }

    /// The smallest item and its key ([`max`](Self::max)).
    fn min<C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, Option<(Self::Key, Self::Item)>> where 's: 'h, 'env: 's, Self: 'h, Self::Item: 's, Self::Item: Ord + Clone {
        self.__reduce(cx, BestSink::<Self::Item, false, <Self::Order as Order>::Ties>::new())
    }

    /// The first item in the order and its key. O(log n) a change.
    fn first<C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, Option<(Self::Key, Self::Item)>> where 's: 'h, 'env: 's, Self::Order: Positional, Self: 'h, Self::Item: 's, Self::Item: Clone + PartialEq {
        self.__reduce(cx, OrderSink::new(First))
    }

    /// The last item in the order and its key.
    fn last<C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, Option<(Self::Key, Self::Item)>> where 's: 'h, 'env: 's, Self::Order: Positional, Self: 'h, Self::Item: 's, Self::Item: Clone + PartialEq {
        self.__reduce(cx, OrderSink::new(Last))
    }

    /// The item at position `i` in the order and its key.
    fn nth<C: Build<'h, 's, 'env>>(self, cx: &mut C, i: usize) -> &'h Derived<'s, Option<(Self::Key, Self::Item)>> where 's: 'h, 'env: 's, Self::Order: Positional, Self: 'h, Self::Item: 's, Self::Item: Clone + PartialEq {
        self.__reduce(cx, OrderSink::new(Nth(i)))
    }

    /// Where `key`'s item is in the order, if present. O(log n).
    fn position<C: Build<'h, 's, 'env>>(self, cx: &mut C, key: Self::Key) -> &'h Derived<'s, Option<usize>> where 's: 'h, 'env: 's, Self::Order: Positional, Self: 'h, Self::Item: 's, Self::Item: Clone + PartialEq {
        self.__reduce(cx, OrderSink::new(Position(key)))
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
        &cx.__install(map_rule(source, move |cx: &Cx<'s, 'env>, k: &Self::Key, v: &Self::Value| self.__visit(cx, k, v, |_, _| ((), ())), Reduced::new(source, CountSink(0)))).out.cell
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
    ///     let cheapest = prices.iter().sort_by(|_, _, &p| p).first(cx);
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
    fn __source(&self) -> &'h Keyed<'s, K, V> { self.source }
    #[inline]
    fn __visit<R>(&self, _: &Cx<'s, 'env>, _: &K, value: &V, then: impl FnOnce(&(), &V) -> R) -> Option<R> { Some(then(&(), value)) }

    /// The bare source reduces its values straight from the collection,
    /// with no per-entry rule.
    fn __reduce<C: Build<'h, 's, 'env>, S: Sink<K, ((), V)> + 'h>(self, cx: &mut C, sink: S) -> &'h Derived<'s, S::Out> where 's: 'h, 'env: 's, Self: 'h, V: Clone + PartialEq + 's {
        &cx.__install(Reduce::new(widen(self.source), |_: &Cx<'s, 'env>, _: &K, v: &V| ((), v.clone()), sink)).cell
    }

    fn __count<C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, usize> where 's: 'h, 'env: 's, Self: 'h {
        &cx.__install(Reduce::new(widen(self.source), |_: &Cx<'s, 'env>, _: &K, _: &V| ((), ()), CountSink(0))).cell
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
/// [`Chain::take`]: the first `n` items of an ordered chain, to collect.
#[derive(Clone)]
#[must_use = "`take` makes nothing until `collect` is called"]
pub struct Take<C> { chain: C, n: usize }

impl<C: Clone, F: Clone, W> Clone for Map<C, F, W> { fn clone(&self) -> Self { Map { chain: self.chain.clone(), f: self.f.clone(), _w: PhantomData } } }
impl<C: Clone, F: Clone, W> Clone for FilterMap<C, F, W> { fn clone(&self) -> Self { FilterMap { chain: self.chain.clone(), f: self.f.clone(), _w: PhantomData } } }
impl<C: Clone, F: Clone, S> Clone for SortBy<C, F, S> { fn clone(&self) -> Self { SortBy { chain: self.chain.clone(), by: self.by.clone(), _s: PhantomData } } }

impl<'h, 's, 'env, C: Chain<'h, 's, 'env>, F: Fn(&Cx<'s, 'env>, &C::Key, &C::Item) -> W, W> Chain<'h, 's, 'env> for Map<C, F, W> {
    type Key = C::Key;
    type Value = C::Value;
    type Item = W;
    type Order = C::Order;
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


/// A chain by reference: for a chain that outlives the consumers built
/// from it (a component's, kept with it); each runs it per entry.
impl<'r: 'h, 'h, 's, 'env, C: Chain<'h, 's, 'env>> Chain<'h, 's, 'env> for &'r C {
    type Key = C::Key;
    type Value = C::Value;
    type Item = C::Item;
    type Order = C::Order;
    const LENDS: bool = C::LENDS;
    fn __source(&self) -> &'h Keyed<'s, C::Key, C::Value> { (**self).__source() }
    #[inline]
    fn __visit<R>(&self, cx: &Cx<'s, 'env>, key: &C::Key, value: &C::Value, then: impl FnOnce(&<C::Order as Order>::Key, &C::Item) -> R) -> Option<R> {
        (**self).__visit(cx, key, value, then)
    }
    #[inline]
    fn __take(&self, cx: &Cx<'s, 'env>, key: &C::Key, value: &C::Value) -> Option<(<C::Order as Order>::Key, C::Item)> where Self::Item: Clone { (**self).__take(cx, key, value) }
}


impl<C> Take<C> {
    /// The first `n` items in the order: a change costs O(log n) to place
    /// and `n` to compare the window; readers re-run when the window does.
    pub fn collect<'h, 's: 'h, 'env: 's, B: Build<'h, 's, 'env>>(self, cx: &mut B) -> &'h Derived<'s, Vec<(C::Key, C::Item)>> where C: Chain<'h, 's, 'env> + 'h, C::Order: Positional, C::Item: Clone + PartialEq + 's {
        let n = self.n;
        self.chain.__reduce(cx, OrderSink::new(Window(n)))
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
/// Blocks, not a pointer tree: a change is a binary search over the
/// blocks' last items, one inside a block, and a short move within it,
/// all in contiguous memory (a treap walks some 25 dependent nodes). And a
/// key range is a contiguous run of blocks, so `blocks.split_at_mut`
/// hands disjoint key ranges to separate workers, checked by the borrow
/// checker (`PIPELINES.md`).
pub(crate) struct Tree<T> {
    /// Non-empty, sorted, every item of one before every item of the next.
    blocks: alloc::vec::Vec<alloc::vec::Vec<(T, u32)>>,
    /// Fenwick tree over the blocks' sizes (1-based).
    sizes: alloc::vec::Vec<u32>,
    len: usize,
}

/// Items per block, at most. Inserting moves up to this many; a full
/// block splits in two.
const BLOCK: usize = 128;

impl<T: Ord> Tree<T> {
    pub(crate) fn new() -> Self { Tree { blocks: alloc::vec::Vec::new(), sizes: alloc::vec::Vec::new(), len: 0 } }

    pub(crate) fn len(&self) -> usize { self.len }

    /// The block `item` belongs in: the first whose last item is not
    /// before it, else the last block.
    fn block_of(&self, item: &T) -> usize {
        let i = self.blocks.partition_point(|b| &b.last().expect("blocks are not empty").0 < item);
        i.min(self.blocks.len().saturating_sub(1))
    }

    /// The Fenwick tree from the blocks' sizes, after blocks came or went.
    fn rebuild(&mut self) {
        let n = self.blocks.len();
        self.sizes.clear();
        self.sizes.resize(n + 1, 0);
        for i in 1..=n {
            self.sizes[i] += self.blocks[i - 1].len() as u32;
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
    pub(crate) fn insert(&mut self, item: T, slot: u32) {
        self.len += 1;
        if self.blocks.is_empty() {
            self.blocks.push(alloc::vec![(item, slot)]);
            self.rebuild();
            return;
        }
        let b = self.block_of(&item);
        let block = &mut self.blocks[b];
        let at = block.partition_point(|(x, _)| x < &item);
        block.insert(at, (item, slot));
        if block.len() > BLOCK {
            let upper = block.split_off(BLOCK / 2);
            self.blocks.insert(b + 1, upper);
            self.rebuild();
        } else {
            self.resize(b, 1);
        }
    }

    /// Takes `item` out, if in.
    pub(crate) fn remove(&mut self, item: &T) {
        if self.blocks.is_empty() { return; }
        let b = self.block_of(item);
        let block = &mut self.blocks[b];
        let at = block.partition_point(|(x, _)| x < item);
        if at == block.len() || &block[at].0 != item { return; }
        block.remove(at);
        self.len -= 1;
        if block.is_empty() {
            self.blocks.remove(b);
            self.rebuild();
        } else {
            self.resize(b, -1);
        }
    }

    /// Where `item` is, if in: its block's place by the Fenwick tree, then
    /// a binary search in the block.
    pub(crate) fn rank(&self, item: &T) -> Option<usize> {
        if self.blocks.is_empty() { return None; }
        let b = self.block_of(item);
        let block = &self.blocks[b];
        let at = block.partition_point(|(x, _)| x < item);
        if at == block.len() || &block[at].0 != item { return None; }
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
        Some(self.blocks[pos][rest as usize].1)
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
                Ok(at) => { model.remove(at); tree.remove(&item); }
                Err(at) => { model.insert(at, item); tree.insert(item, item.0 * 10 + item.1); }
            }
            // Removing everything now and then empties blocks.
            if round % 9000 == 8999 { for item in model.drain(..) { tree.remove(&item); } }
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
}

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
}

/// `count`: how many items there are.
pub(crate) struct CountSink(usize);

impl<K, I> Sink<K, I> for CountSink {
    type Out = usize;
    fn empty(&self) -> usize { 0 }
    fn change<V>(&mut self, view: &View<'_, '_, K, V, I>, slot: u32, old: Option<&I>) where K: Ord {
        if old.is_some() { self.0 -= 1; }
        if view.item(slot).is_some() { self.0 += 1; }
    }
    fn finish<V>(&mut self, _: &View<'_, '_, K, V, I>) -> usize where K: Ord { self.0 }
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
pub(crate) struct BestSink<A, const MAX: bool, T> {
    _ties: PhantomData<fn() -> T>,
    value: Option<A>,
    ties: usize,
    winner: Option<u32>,
    left: Option<u32>,
    candidate: Option<u32>,
    stale: bool,
}

impl<A: Ord + Clone, const MAX: bool, T: Ties> BestSink<A, MAX, T> {
    pub(crate) fn new() -> Self { BestSink { _ties: PhantomData, value: None, ties: 0, winner: None, left: None, candidate: None, stale: false } }
    #[inline]
    fn beats(a: &A, b: &A) -> bool { if MAX { a > b } else { a < b } }
    /// Slot `a` comes before slot `b` among ties.
    #[inline]
    fn before<K: Ord, V, P>(&self, view: &View<'_, '_, K, V, (P, A)>, a: u32, b: u32) -> bool { if T::BY_KEY { view.key(a) < view.key(b) } else { a < b } }
}

impl<K: Clone + PartialEq, P, A: Ord + Clone, const MAX: bool, T: Ties> Sink<K, (P, A)> for BestSink<A, MAX, T> {
    type Out = Option<(K, A)>;
    fn empty(&self) -> Self::Out { None }

    fn change<V>(&mut self, view: &View<'_, '_, K, V, (P, A)>, slot: u32, old: Option<&(P, A)>) where K: Ord {
        if self.stale { return; }
        if let Some((_, old)) = old && self.value.as_ref() == Some(old) {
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
            Some(best) if Self::beats(new, best) => {
                self.value = Some(new.clone());
                self.ties = 1;
                self.winner = Some(slot);
                self.left = None;
                self.candidate = None;
            }
            Some(best) if new == best => {
                self.ties += 1;
                match self.winner {
                    Some(w) => if self.before(view, slot, w) { self.winner = Some(slot); },
                    None => if self.candidate.is_none_or(|c| self.before(view, slot, c)) { self.candidate = Some(slot); },
                }
            }
            Some(_) => {}
        }
    }

    fn finish<V>(&mut self, view: &View<'_, '_, K, V, (P, A)>) -> Self::Out where K: Ord {
        if self.stale {
            // Everything, by a sweep of the items in slot order (contiguous,
            // no walk of the key index), keys compared only between ties.
            let (mut best, mut ties, mut winner): (Option<&A>, usize, u32) = (None, 0, 0);
            for (slot, (_, c)) in view.items.iter() {
                match best {
                    Some(b) if c == b => { ties += 1; if self.before(view, slot, winner) { winner = slot; } }
                    Some(b) if !Self::beats(c, b) => {}
                    _ => { best = Some(c); ties = 1; winner = slot; }
                }
            }
            *self = Self::new();
            if let Some(b) = best { self.value = Some(b.clone()); self.ties = ties; self.winner = Some(winner); }
        } else if self.winner.is_none() && self.value.is_some() {
            // The winner left, but ties remain, all after it: the first one
            // after it, unless a tie that came meanwhile is earlier.
            let after = self.left.expect("the winner that left");
            let value = self.value.as_ref().expect("a best value");
            let holds = |slot: u32| view.item(slot).is_some_and(|(_, c)| c == value);
            let next = if T::BY_KEY {
                view.inner.index.range((core::ops::Bound::Excluded(view.key(after)), core::ops::Bound::Unbounded)).map(|(_, &slot)| slot).find(|&slot| holds(slot))
            } else {
                view.items.iter().map(|(slot, _)| slot).find(|&slot| slot > after && holds(slot))
            };
            self.winner = match (next, self.candidate) {
                (Some(n), Some(c)) => Some(if self.before(view, c, n) { c } else { n }),
                (n, c) => n.or(c),
            };
            debug_assert!(self.winner.is_some(), "a tie remains");
        }
        self.left = None;
        self.candidate = None;
        let result = self.value.as_ref().zip(self.winner).map(|(v, w)| (view.key(w).clone(), v.clone()));
        #[cfg(debug_assertions)]
        {
            // What a run from scratch gives, in the tie order.
            let mut fresh: Option<(u32, &A)> = None;
            for (slot, (_, c)) in view.items.iter() {
                let better = match fresh { None => true, Some((w, b)) => Self::beats(c, b) || (c == b && self.before(view, slot, w)) };
                if better { fresh = Some((slot, c)); }
            }
            debug_assert!(result.as_ref().map(|(k, v)| (k, v)) == fresh.map(|(w, b)| (view.key(w), b)), "max/min: incremental result differs from a full scan");
        }
        result
    }
}

/// The positions an ordered chain's consumers ask of its order.
pub(crate) trait Pick<K, P, W> {
    type Out: PartialEq;
    fn empty(&self) -> Self::Out;
    fn pick<V>(&self, tree: &Tree<(P, K)>, view: &View<'_, '_, K, V, (P, W)>) -> Self::Out where K: Ord + Clone, P: Ord + Clone, W: Clone;
}

/// The item at a position and its key.
fn at<K: Ord + Clone, V, P, W: Clone>(tree: &Tree<(P, K)>, view: &View<'_, '_, K, V, (P, W)>, i: usize) -> Option<(K, W)> where P: Ord {
    let slot = tree.nth(i)?;
    view.item(slot).map(|(_, w)| (view.key(slot).clone(), w.clone()))
}

pub(crate) struct First;
pub(crate) struct Last;
pub(crate) struct Nth(usize);
pub(crate) struct Position<K>(K);
pub(crate) struct Window(usize);

impl<K: PartialEq, P, W: PartialEq> Pick<K, P, W> for First {
    type Out = Option<(K, W)>;
    fn empty(&self) -> Self::Out { None }
    fn pick<V>(&self, tree: &Tree<(P, K)>, view: &View<'_, '_, K, V, (P, W)>) -> Self::Out where K: Ord + Clone, P: Ord + Clone, W: Clone { at(tree, view, 0) }
}

impl<K: PartialEq, P, W: PartialEq> Pick<K, P, W> for Last {
    type Out = Option<(K, W)>;
    fn empty(&self) -> Self::Out { None }
    fn pick<V>(&self, tree: &Tree<(P, K)>, view: &View<'_, '_, K, V, (P, W)>) -> Self::Out where K: Ord + Clone, P: Ord + Clone, W: Clone { tree.len().checked_sub(1).and_then(|last| at(tree, view, last)) }
}

impl<K: PartialEq, P, W: PartialEq> Pick<K, P, W> for Nth {
    type Out = Option<(K, W)>;
    fn empty(&self) -> Self::Out { None }
    fn pick<V>(&self, tree: &Tree<(P, K)>, view: &View<'_, '_, K, V, (P, W)>) -> Self::Out where K: Ord + Clone, P: Ord + Clone, W: Clone { at(tree, view, self.0) }
}

impl<K, P, W> Pick<K, P, W> for Position<K> {
    type Out = Option<usize>;
    fn empty(&self) -> Self::Out { None }
    fn pick<V>(&self, tree: &Tree<(P, K)>, view: &View<'_, '_, K, V, (P, W)>) -> Self::Out where K: Ord + Clone, P: Ord + Clone, W: Clone {
        let &slot = view.inner.index.get(&self.0)?;
        let (p, _) = view.item(slot)?;
        tree.rank(&(p.clone(), self.0.clone()))
    }
}

impl<K: PartialEq, P, W: PartialEq> Pick<K, P, W> for Window {
    type Out = Vec<(K, W)>;
    fn empty(&self) -> Self::Out { Vec::new() }
    fn pick<V>(&self, tree: &Tree<(P, K)>, view: &View<'_, '_, K, V, (P, W)>) -> Self::Out where K: Ord + Clone, P: Ord + Clone, W: Clone {
        (0..self.0.min(tree.len())).filter_map(|i| at(tree, view, i)).collect()
    }
}

/// An ordered chain's positions: its items' `(order key, key)` in sorted
/// blocks, and what to pick from them.
pub(crate) struct OrderSink<P, K, Q> { tree: Tree<(P, K)>, pick: Q }

impl<P: Ord, K: Ord, Q> OrderSink<P, K, Q> {
    pub(crate) fn new(pick: Q) -> Self { OrderSink { tree: Tree::new(), pick } }
}

impl<K: Ord + Clone, P: Ord + Clone, W: Clone, Q: Pick<K, P, W>> Sink<K, (P, W)> for OrderSink<P, K, Q> {
    type Out = Q::Out;
    fn empty(&self) -> Q::Out { self.pick.empty() }

    fn change<V>(&mut self, view: &View<'_, '_, K, V, (P, W)>, slot: u32, old: Option<&(P, W)>) where K: Ord {
        let new = view.item(slot);
        // Only the item changed, not its place.
        if let (Some((a, _)), Some((b, _))) = (old, new) && a == b { return; }
        let key = view.key(slot);
        if let Some((p, _)) = old { self.tree.remove(&(p.clone(), key.clone())); }
        if let Some((p, _)) = new { self.tree.insert((p.clone(), key.clone()), slot); }
    }

    fn finish<V>(&mut self, view: &View<'_, '_, K, V, (P, W)>) -> Q::Out where K: Ord {
        #[cfg(debug_assertions)]
        {
            let mut fresh: Vec<(&P, &K)> = view.items.iter().map(|(slot, (p, _))| (p, view.key(slot))).collect();
            fresh.sort();
            debug_assert_eq!(self.tree.len(), fresh.len(), "order: size");
            for (i, (p, k)) in fresh.iter().enumerate() {
                let slot = self.tree.nth(i).expect("in range");
                debug_assert!(view.key(slot) == *k && view.item(slot).map(|(p, _)| p) == Some(*p), "order: differs from a sort from scratch at {i}");
            }
        }
        self.pick.pick(&self.tree, view)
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
        for slot in pending.drain(..) {
            queued[slot as usize] = false;
            let entry = &inner.slots[slot as usize];
            let new = entry.value.as_ref().map(|v| (self.map)(cx, &entry.key, v));
            let old = items.replace(slot, new);
            sink.change(&View { inner, items: &*items }, slot, old.as_ref());
        }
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
