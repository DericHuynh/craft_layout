//! Incremental iteration over a collection: `items.iter()` in key order
//! and `items.sorted_iter(by)` in the order of `by`, with the same
//! adapters on both (`map`, `filter`, `filter_map`) and consumers that
//! give cells kept up to date entry by entry (`collect`, `sum`, `count`,
//! `max`, `min`; `first`, `last`, `take(n).collect` in sorted order).
//!
//! A chain's adapters become one closure, attached to the collection's
//! projection (one node computes every entry, each entry only a node of
//! its own for the cells its run read). Adapters may read other cells: an
//! entry re-runs when what it read changes, or its source entry does.
//! A consumer then hears which entries changed and costs what changed:
//! O(1) for sums and counts, O(1) for `max`/`min` until the winner
//! leaves, O(log n) for the sorted order (an order-statistics tree).
//!
//! Chains take a builder: a root's `Cx`, whose cells live as long as the
//! root, or a scope (`Scoped`), whose cells go when it ends.

use crate::{Collection, Cx, Derived, Group, Keyed, Projection};
use core::marker::PhantomData;

/// What a chain's consumers make cells in: a root (`Cx`) or a scope
/// (`Scoped`). An implementation detail of the chains.
pub trait Build<'h, 's: 'h, 'env: 's> {
    #[doc(hidden)]
    fn __filter_map<K: Ord + Clone + 's, V: 's, W: PartialEq + 's>(&mut self, source: &'h Keyed<'s, K, V>, map: impl Fn(&Cx<'s, 'env>, &K, &V) -> Option<W> + 'h) -> &'h Projection<'s, K, W>;
    #[doc(hidden)]
    fn __fold<K: 's, V: 's, A: Group + 's>(&mut self, source: &'h Keyed<'s, K, V>, map: impl Fn(&K, &V) -> A + 'h) -> &'h Derived<'s, A>;
    #[doc(hidden)]
    fn __best<K: Ord + Clone + 's, V: 's, A: Ord + Clone + 's, const MAX: bool>(&mut self, source: &'h Keyed<'s, K, V>, map: impl Fn(&K, &V) -> A + 'h) -> &'h Derived<'s, Option<(K, A)>>;
    #[doc(hidden)]
    fn __index<K: Ord + Clone + 's, S: Ord + Clone + 's, W: Clone + 's>(&mut self, source: &'h Keyed<'s, K, (S, W)>) -> &'h Order<'s, K, S, W>;
    #[doc(hidden)]
    fn __derive<T: PartialEq + 's>(&mut self, rule: impl Fn(&Cx<'s, 'env>) -> T + 'h) -> &'h Derived<'s, T>;
    #[doc(hidden)]
    fn __project<K: Ord + Clone + 's, V: PartialEq + 's>(&mut self, rule: impl Fn(&Cx<'s, 'env>, &mut crate::Draft<'_, K, V>) + 'h) -> &'h Projection<'s, K, V>;
}

/// No adapter yet: the source's own values.
pub struct All;

/// Adapters so far, as one closure from a source entry to an item (or
/// none, filtered out).
pub struct Mapped<F, W>(F, PhantomData<fn() -> W>);

/// A collection's entries in key order, to adapt and consume
/// ([`Keyed::iter`]).
#[must_use = "a chain makes nothing until a consumer (`collect`, `sum`, `count`, `max`, `min`) is called"]
pub struct Iter<'h, 's, K, V, A> { source: &'h Keyed<'s, K, V>, adapt: A }

/// A collection's entries in the order of a sort key, then key
/// ([`Keyed::sorted_iter`]).
#[must_use = "a chain makes nothing until a consumer (`first`, `last`, `take(n).collect`) is called"]
pub struct SortedIter<'h, 's, K, V, A, B> { iter: Iter<'h, 's, K, V, A>, by: B }

/// The first `n` entries of a sorted chain, to collect.
#[must_use = "`take` makes nothing until `collect` is called"]
pub struct Take<'h, 's, K, V, A, B> { sorted: SortedIter<'h, 's, K, V, A, B>, n: usize }

impl<'s, K, V> Keyed<'s, K, V> {
    /// The entries in key order, as a chain whose consumers stay up to
    /// date entry by entry.
    ///
    /// ```
    /// craft_reactive::root(|cx| {
    ///     let prices = cx.keyed::<&str, u32>();
    ///     cx.insert(prices, "tea", 3);
    ///     cx.insert(prices, "cake", 5);
    ///     let total = prices.iter().sum(cx);
    ///     let dear = prices.iter().filter(|_, _, &p| p > 4).count(cx);
    ///     let top = prices.iter().max(cx);
    ///     assert_eq!((cx[total], cx[dear], cx[top]), (8, 1, Some(("cake", 5))));
    ///     cx.insert(prices, "pie", 7); // each consumer takes in one entry
    ///     assert_eq!((cx[total], cx[dear], cx[top]), (15, 2, Some(("pie", 7))));
    /// });
    /// ```
    pub fn iter<'h>(&'h self) -> Iter<'h, 's, K, V, All> { Iter { source: self, adapt: All } }

    /// The entries in the order of `by(cx, key, value)`, then key, kept in
    /// an order-statistics tree: a change costs O(log n).
    ///
    /// ```
    /// craft_reactive::root(|cx| {
    ///     let scores = cx.keyed::<&str, u32>();
    ///     for (who, s) in [("ann", 7), ("bob", 9), ("cy", 4)] { cx.insert(scores, who, s); }
    ///     let lowest = scores.sorted_iter(|_, _, &s| s).first(cx);
    ///     let podium = scores.sorted_iter(|_, _, &s| core::cmp::Reverse(s)).take(2).collect(cx);
    ///     assert_eq!(cx[lowest], Some(("cy", 4)));
    ///     assert_eq!(cx.keys(podium).copied().collect::<Vec<_>>(), ["ann", "bob"]);
    ///     cx.insert(scores, "dee", 8);
    ///     assert_eq!(cx.keys(podium).copied().collect::<Vec<_>>(), ["bob", "dee"]);
    /// });
    /// ```
    pub fn sorted_iter<'h, 'env: 'h, S: Ord, B: Fn(&Cx<'s, 'env>, &K, &V) -> S>(&'h self, by: B) -> SortedIter<'h, 's, K, V, All, B> {
        SortedIter { iter: self.iter(), by }
    }
}

impl<'s, K, V> Projection<'s, K, V> {
    /// The entries in key order ([`Keyed::iter`]).
    pub fn iter<'h>(&'h self) -> Iter<'h, 's, K, V, All> { self.keyed().iter() }

    /// The entries in the order of `by` ([`Keyed::sorted_iter`]).
    pub fn sorted_iter<'h, 'env: 'h, S: Ord, B: Fn(&Cx<'s, 'env>, &K, &V) -> S>(&'h self, by: B) -> SortedIter<'h, 's, K, V, All, B> {
        SortedIter { iter: self.iter(), by }
    }
}

// Adapters on the source's own values.
impl<'h, 's, K, V> Iter<'h, 's, K, V, All> {
    /// Each entry's value through `f`.
    pub fn map<'env: 'h + 's, W, F: Fn(&Cx<'s, 'env>, &K, &V) -> W>(self, f: F) -> Iter<'h, 's, K, V, Mapped<impl Fn(&Cx<'s, 'env>, &K, &V) -> Option<W>, W>> {
        Iter { source: self.source, adapt: Mapped(move |cx: &Cx<'s, 'env>, k: &K, v: &V| Some(f(cx, k, v)), PhantomData) }
    }

    /// The entries `keep` keeps (their values cloned into the chain).
    pub fn filter<'env: 'h + 's, F: Fn(&Cx<'s, 'env>, &K, &V) -> bool>(self, keep: F) -> Iter<'h, 's, K, V, Mapped<impl Fn(&Cx<'s, 'env>, &K, &V) -> Option<V>, V>> where V: Clone {
        Iter { source: self.source, adapt: Mapped(move |cx: &Cx<'s, 'env>, k: &K, v: &V| keep(cx, k, v).then(|| v.clone()), PhantomData) }
    }

    /// Each entry's value through `f`, those it gives `None` left out.
    pub fn filter_map<'env: 'h + 's, W, F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W>>(self, f: F) -> Iter<'h, 's, K, V, Mapped<F, W>> {
        Iter { source: self.source, adapt: Mapped(f, PhantomData) }
    }
}

// Adapters after others: each composes into the one closure.
impl<'h, 's, K, V, F, W> Iter<'h, 's, K, V, Mapped<F, W>> {
    /// Each item through `g`.
    pub fn map<'env: 'h + 's, X, G: Fn(&Cx<'s, 'env>, &K, &W) -> X>(self, g: G) -> Iter<'h, 's, K, V, Mapped<impl Fn(&Cx<'s, 'env>, &K, &V) -> Option<X>, X>> where F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W> {
        let f = self.adapt.0;
        Iter { source: self.source, adapt: Mapped(move |cx: &Cx<'s, 'env>, k: &K, v: &V| f(cx, k, v).map(|w| g(cx, k, &w)), PhantomData) }
    }

    /// The items `keep` keeps.
    pub fn filter<'env: 'h + 's, G: Fn(&Cx<'s, 'env>, &K, &W) -> bool>(self, keep: G) -> Iter<'h, 's, K, V, Mapped<impl Fn(&Cx<'s, 'env>, &K, &V) -> Option<W>, W>> where F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W> {
        let f = self.adapt.0;
        Iter { source: self.source, adapt: Mapped(move |cx: &Cx<'s, 'env>, k: &K, v: &V| f(cx, k, v).filter(|w| keep(cx, k, w)), PhantomData) }
    }

    /// Each item through `g`, those it gives `None` left out.
    pub fn filter_map<'env: 'h + 's, X, G: Fn(&Cx<'s, 'env>, &K, &W) -> Option<X>>(self, g: G) -> Iter<'h, 's, K, V, Mapped<impl Fn(&Cx<'s, 'env>, &K, &V) -> Option<X>, X>> where F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W> {
        let f = self.adapt.0;
        Iter { source: self.source, adapt: Mapped(move |cx: &Cx<'s, 'env>, k: &K, v: &V| f(cx, k, v).and_then(|w| g(cx, k, &w)), PhantomData) }
    }
}

// Consumers of the source's own values: straight from the collection.
impl<'h, 's, K: Ord + Clone + 's, V: 's> Iter<'h, 's, K, V, All> {
    /// How many entries there are, kept as they come and go.
    pub fn count<'env: 's, C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, usize> { cx.__fold(self.source, |_, _| 1usize) }

    /// The values added up ([`Group`]): a change takes the old value out
    /// and puts the new one in.
    pub fn sum<'env: 's, C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, V> where V: Group { cx.__fold(self.source, |_, v| v.clone()) }

    /// The largest value and its key, the first in key order of equal
    /// ones (what a scan from scratch gives). O(1) a change unless it
    /// takes the winner: then the next equal one after it, or, with none
    /// left, a scan on the next read.
    pub fn max<'env: 's, C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, Option<(K, V)>> where V: Ord + Clone { cx.__best::<K, V, V, true>(self.source, |_, v| v.clone()) }

    /// The smallest value and its key ([`max`](Self::max)).
    pub fn min<'env: 's, C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, Option<(K, V)>> where V: Ord + Clone { cx.__best::<K, V, V, false>(self.source, |_, v| v.clone()) }
}

// Consumers after adapters: the items, collected entry by entry, then as
// above.
impl<'h, 's, K: Ord + Clone + 's, V: 's, F, W: PartialEq + 's> Iter<'h, 's, K, V, Mapped<F, W>> {
    /// The items as a collection, by key: an entry re-runs its adapters
    /// when its source entry or a cell they read changes, and a reader of
    /// one key re-runs only when that key's item does.
    pub fn collect<'env: 's, C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Projection<'s, K, W> where F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W> + 'h {
        cx.__filter_map(self.source, self.adapt.0)
    }

    /// How many items there are.
    pub fn count<'env: 's, C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, usize> where F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W> + 'h {
        let items = self.collect(cx);
        cx.__fold(items.keyed(), |_, _| 1usize)
    }

    /// The items added up ([`Iter::sum`]).
    pub fn sum<'env: 's, C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, W> where F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W> + 'h, W: Group {
        let items = self.collect(cx);
        cx.__fold(items.keyed(), |_, w| w.clone())
    }

    /// The largest item and its key ([`Iter::max`]).
    pub fn max<'env: 's, C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, Option<(K, W)>> where F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W> + 'h, W: Ord + Clone {
        let items = self.collect(cx);
        cx.__best::<K, W, W, true>(items.keyed(), |_, w| w.clone())
    }

    /// The smallest item and its key ([`Iter::max`]).
    pub fn min<'env: 's, C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, Option<(K, W)>> where F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W> + 'h, W: Ord + Clone {
        let items = self.collect(cx);
        cx.__best::<K, W, W, false>(items.keyed(), |_, w| w.clone())
    }
}

// Sorted chains: the same adapters, the order kept.
impl<'h, 's, K, V, B> SortedIter<'h, 's, K, V, All, B> {
    /// Each entry's value through `f`, in the same order.
    pub fn map<'env: 'h + 's, W, F: Fn(&Cx<'s, 'env>, &K, &V) -> W>(self, f: F) -> SortedIter<'h, 's, K, V, Mapped<impl Fn(&Cx<'s, 'env>, &K, &V) -> Option<W>, W>, B> { SortedIter { iter: self.iter.map(f), by: self.by } }
    /// The entries `keep` keeps.
    pub fn filter<'env: 'h + 's, F: Fn(&Cx<'s, 'env>, &K, &V) -> bool>(self, keep: F) -> SortedIter<'h, 's, K, V, Mapped<impl Fn(&Cx<'s, 'env>, &K, &V) -> Option<V>, V>, B> where V: Clone { SortedIter { iter: self.iter.filter(keep), by: self.by } }
    /// Each entry's value through `f`, those it gives `None` left out.
    pub fn filter_map<'env: 'h + 's, W, F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W>>(self, f: F) -> SortedIter<'h, 's, K, V, Mapped<F, W>, B> { SortedIter { iter: self.iter.filter_map(f), by: self.by } }
}

impl<'h, 's, K, V, F, W, B> SortedIter<'h, 's, K, V, Mapped<F, W>, B> {
    /// Each item through `g`, in the same order.
    pub fn map<'env: 'h + 's, X, G: Fn(&Cx<'s, 'env>, &K, &W) -> X>(self, g: G) -> SortedIter<'h, 's, K, V, Mapped<impl Fn(&Cx<'s, 'env>, &K, &V) -> Option<X>, X>, B> where F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W> { SortedIter { iter: self.iter.map(g), by: self.by } }
    /// The items `keep` keeps.
    pub fn filter<'env: 'h + 's, G: Fn(&Cx<'s, 'env>, &K, &W) -> bool>(self, keep: G) -> SortedIter<'h, 's, K, V, Mapped<impl Fn(&Cx<'s, 'env>, &K, &V) -> Option<W>, W>, B> where F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W> { SortedIter { iter: self.iter.filter(keep), by: self.by } }
    /// Each item through `g`, those it gives `None` left out.
    pub fn filter_map<'env: 'h + 's, X, G: Fn(&Cx<'s, 'env>, &K, &W) -> Option<X>>(self, g: G) -> SortedIter<'h, 's, K, V, Mapped<impl Fn(&Cx<'s, 'env>, &K, &V) -> Option<X>, X>, B> where F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W> { SortedIter { iter: self.iter.filter_map(g), by: self.by } }
}

/// What a sorted chain's consumers build on: per entry, its sort key and
/// item. An implementation detail of the chains.
#[doc(hidden)]
pub trait SortedSource<'h, 's: 'h, 'env: 's, K, S, W> {
    fn index<C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Order<'s, K, S, W>;
}

impl<'h, 's: 'h, 'env: 's, K: Ord + Clone + 's, V: Clone + PartialEq + 's, S: Ord + Clone + PartialEq + 's, B: Fn(&Cx<'s, 'env>, &K, &V) -> S + 'h> SortedSource<'h, 's, 'env, K, S, V> for SortedIter<'h, 's, K, V, All, B> {
    fn index<C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Order<'s, K, S, V> {
        let by = self.by;
        let pairs = cx.__filter_map(self.iter.source, move |cx, k, v: &V| Some((by(cx, k, v), v.clone())));
        cx.__index(pairs.keyed())
    }
}

impl<'h, 's: 'h, 'env: 's, K: Ord + Clone + 's, V: 's, S: Ord + Clone + PartialEq + 's, W: Clone + PartialEq + 's, F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W> + 'h, B: Fn(&Cx<'s, 'env>, &K, &V) -> S + 'h> SortedSource<'h, 's, 'env, K, S, W> for SortedIter<'h, 's, K, V, Mapped<F, W>, B> {
    fn index<C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Order<'s, K, S, W> {
        let (by, f) = (self.by, self.iter.adapt.0);
        let pairs = cx.__filter_map(self.iter.source, move |cx, k, v: &V| f(cx, k, v).map(|w| (by(cx, k, v), w)));
        cx.__index(pairs.keyed())
    }
}

/// Sorted consumers, for any adapters: the items in order.
impl<'h, 's: 'h, K: Ord + Clone + 's, V: 's, A, B> SortedIter<'h, 's, K, V, A, B> {
    /// The first item in the order and its key. O(log n) a change.
    pub fn first<'env: 's, S: Ord + Clone + 's, W: Clone + PartialEq + 's, C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, Option<(K, W)>> where Self: SortedSource<'h, 's, 'env, K, S, W> {
        let index = self.index(cx);
        cx.__derive(move |cx| { index.sync(cx); index.nth(0) })
    }

    /// The last item in the order and its key. O(log n) a change.
    pub fn last<'env: 's, S: Ord + Clone + 's, W: Clone + PartialEq + 's, C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Derived<'s, Option<(K, W)>> where Self: SortedSource<'h, 's, 'env, K, S, W> {
        let index = self.index(cx);
        cx.__derive(move |cx| { index.sync(cx); index.len().checked_sub(1).and_then(|last| index.nth(last)) })
    }

    /// The first `n` items in the order.
    pub fn take(self, n: usize) -> Take<'h, 's, K, V, A, B> { Take { sorted: self, n } }
}

impl<'h, 's: 'h, K: Ord + Clone + 's, V: 's, A, B> Take<'h, 's, K, V, A, B> {
    /// The first `n` items as a collection, by key: a change costs
    /// O(log n) to place and `n` to compare the window; a reader of one
    /// key re-runs only when that key enters, leaves or changes.
    pub fn collect<'env: 's, S: Ord + Clone + 's, W: Clone + PartialEq + 's, C: Build<'h, 's, 'env>>(self, cx: &mut C) -> &'h Projection<'s, K, W> where SortedIter<'h, 's, K, V, A, B>: SortedSource<'h, 's, 'env, K, S, W> {
        let n = self.n;
        let index = self.sorted.index(cx);
        // The last window: a run inserts what entered or changed and removes
        // what left, so a key that was in the window once costs nothing
        // after (a draft's `reconcile` would pass over every such key).
        let last = core::cell::RefCell::new(alloc::vec::Vec::<K>::new());
        cx.__project(move |cx, out| {
            index.sync(cx);
            let window: alloc::vec::Vec<(K, W)> = (0..n.min(index.len())).filter_map(|i| index.nth(i)).collect();
            let mut last = last.borrow_mut();
            for key in last.iter() {
                if !window.iter().any(|(k, _)| k == key) { out.remove(key); }
            }
            last.clear();
            for (key, item) in window {
                last.push(key.clone());
                out.insert(key, item);
            }
        })
    }
}

/// A sorted chain's order: its items' `(sort key, key)` in an
/// order-statistics tree, kept from the changes its source (a projection
/// of `(sort key, item)` per key) reports. Made by [`Build::__index`].
#[doc(hidden)]
pub struct Order<'s, K, S, W> {
    pub(crate) source: &'s Keyed<'s, K, (S, W)>,
    pending: core::cell::UnsafeCell<alloc::vec::Vec<u32>>,
    queued: core::cell::UnsafeCell<alloc::vec::Vec<bool>>,
    /// Per source slot, the sort key it is filed under.
    filed: core::cell::UnsafeCell<alloc::vec::Vec<Option<S>>>,
    tree: core::cell::UnsafeCell<Tree<(S, K)>>,
}

impl<'s, K: Ord + Clone, S: Ord + Clone, W: Clone> Order<'s, K, S, W> {
    pub(crate) fn new(source: &'s Keyed<'s, K, (S, W)>) -> Self {
        // SAFETY: made under `&mut Cx`: no reference into the source is alive.
        let inner = unsafe { &*source.inner.get() };
        let live: alloc::vec::Vec<u32> = (0..inner.slots.len() as u32).filter(|&s| inner.slots[s as usize].value.is_some()).collect();
        let queued = (0..inner.slots.len()).map(|s| inner.slots[s].value.is_some()).collect();
        Order { source, pending: core::cell::UnsafeCell::new(live), queued: core::cell::UnsafeCell::new(queued), filed: core::cell::UnsafeCell::new(alloc::vec::Vec::new()), tree: core::cell::UnsafeCell::new(Tree::new()) }
    }

    /// Brings the order up to date with the source, tracking every change
    /// of it: O(log n) for each entry changed since.
    pub(crate) fn sync(&self, cx: &Cx<'s, '_>) {
        // A projection reports its changes when it runs: refresh it first.
        cx.read_node(self.source.changes);
        // SAFETY: as in `FoldState::recompute`: refreshes hold `&Cx`, so no
        // write (and no `touch`) runs now, and only a sync touches these.
        let (pending, queued, filed, tree) = unsafe { (&mut *self.pending.get(), &mut *self.queued.get(), &mut *self.filed.get(), &mut *self.tree.get()) };
        let inner = unsafe { &*self.source.inner.get() };
        for slot in pending.drain(..) {
            queued[slot as usize] = false;
            if filed.len() <= slot as usize { filed.resize_with(slot as usize + 1, || None); }
            let entry = &inner.slots[slot as usize];
            let now = entry.value.as_ref().map(|(s, _)| s);
            if filed[slot as usize].as_ref() == now && now.is_some() { continue; }
            if let Some(old) = filed[slot as usize].take() { tree.remove(&(old, entry.key.clone())); }
            if let Some(s) = now {
                tree.insert((s.clone(), entry.key.clone()), slot);
                filed[slot as usize] = Some(s.clone());
            }
        }
        #[cfg(debug_assertions)]
        {
            let mut fresh: alloc::vec::Vec<(&S, &K)> = inner.slots.iter().filter_map(|e| e.value.as_ref().map(|(s, _)| (s, &e.key))).collect();
            fresh.sort();
            debug_assert_eq!(tree.len(), fresh.len(), "sorted index: size");
            for (i, (s, k)) in fresh.iter().enumerate() {
                let slot = tree.nth(i).expect("in range");
                debug_assert!(&inner.slots[slot as usize].key == *k && inner.slots[slot as usize].value.as_ref().map(|(s, _)| s) == Some(*s), "sorted index: order differs from a sort from scratch at {i}");
            }
        }
    }

    pub(crate) fn len(&self) -> usize { unsafe { &*self.tree.get() }.len() }

    /// The item at position `i` in the order and its key. O(log n).
    pub(crate) fn nth(&self, i: usize) -> Option<(K, W)> {
        let slot = unsafe { &*self.tree.get() }.nth(i)?;
        let entry = &unsafe { &*self.source.inner.get() }.slots[slot as usize];
        entry.value.as_ref().map(|(_, w)| (entry.key.clone(), w.clone()))
    }
}

impl<'s, K, S, W> crate::Touch for Order<'s, K, S, W> {
    fn touch(&self, slot: u32) {
        // SAFETY: as in `FoldState::touch`.
        let queued = unsafe { &mut *self.queued.get() };
        if queued.len() <= slot as usize { queued.resize(slot as usize + 1, false); }
        if !queued[slot as usize] {
            queued[slot as usize] = true;
            unsafe { &mut *self.pending.get() }.push(slot);
        }
    }
}

impl<'s, K, S, W> crate::OwnedNodes for Order<'s, K, S, W> {
    fn owned_nodes(&self) -> alloc::vec::Vec<u32> { alloc::vec::Vec::new() }
    fn detach(&self) {
        let me = self as *const Self as *const u8;
        // SAFETY: as in `FoldState::detach`.
        unsafe { &mut *self.source.inner.get() }.folds.retain(|&touch| touch as *const u8 != me);
    }
}

/// An order-statistics tree: a treap whose nodes know their subtree's
/// size, so inserting, removing, and finding the item at a position or
/// the position of an item each cost O(log n) expected.
pub(crate) struct Tree<T> {
    nodes: alloc::vec::Vec<TreeNode<T>>,
    free: alloc::vec::Vec<u32>,
    root: u32,
    seed: u64,
}

const NIL: u32 = u32::MAX;

struct TreeNode<T> {
    item: Option<T>,
    slot: u32,
    priority: u32,
    size: u32,
    left: u32,
    right: u32,
}

impl<T: Ord> Tree<T> {
    pub(crate) fn new() -> Self { Tree { nodes: alloc::vec::Vec::new(), free: alloc::vec::Vec::new(), root: NIL, seed: 0x9e37_79b9_7f4a_7c15 } }

    fn size(&self, n: u32) -> u32 { if n == NIL { 0 } else { self.nodes[n as usize].size } }

    fn fix(&mut self, n: u32) {
        let (l, r) = (self.nodes[n as usize].left, self.nodes[n as usize].right);
        self.nodes[n as usize].size = 1 + self.size(l) + self.size(r);
    }

    fn item(&self, n: u32) -> &T { self.nodes[n as usize].item.as_ref().expect("a live node") }

    /// Splits `n` into the items before `at` and the rest.
    fn split(&mut self, n: u32, at: &T) -> (u32, u32) {
        if n == NIL { return (NIL, NIL); }
        if self.item(n) < at {
            let (l, r) = self.split(self.nodes[n as usize].right, at);
            self.nodes[n as usize].right = l;
            self.fix(n);
            (n, r)
        } else {
            let (l, r) = self.split(self.nodes[n as usize].left, at);
            self.nodes[n as usize].left = r;
            self.fix(n);
            (l, n)
        }
    }

    /// Joins `a` and `b`, every item of `a` before every item of `b`.
    fn merge(&mut self, a: u32, b: u32) -> u32 {
        if a == NIL { return b; }
        if b == NIL { return a; }
        if self.nodes[a as usize].priority > self.nodes[b as usize].priority {
            let right = self.merge(self.nodes[a as usize].right, b);
            self.nodes[a as usize].right = right;
            self.fix(a);
            a
        } else {
            let left = self.merge(a, self.nodes[b as usize].left);
            self.nodes[b as usize].left = left;
            self.fix(b);
            b
        }
    }

    pub(crate) fn len(&self) -> usize { self.size(self.root) as usize }

    /// The link to `parent`'s child on side `left`, or the root's.
    fn link(&mut self, parent: u32, left: bool, child: u32) {
        if parent == NIL { self.root = child; }
        else if left { self.nodes[parent as usize].left = child; }
        else { self.nodes[parent as usize].right = child; }
    }

    /// Files `item` (not already in) with `slot`: one walk down while the
    /// nodes outrank it, counting it in each, then the subtree below split
    /// around it (expected O(1) in size).
    pub(crate) fn insert(&mut self, item: T, slot: u32) {
        self.seed ^= self.seed << 13; self.seed ^= self.seed >> 7; self.seed ^= self.seed << 17;
        let priority = self.seed as u32;
        let (mut parent, mut left, mut cur) = (NIL, false, self.root);
        while cur != NIL && self.nodes[cur as usize].priority > priority {
            self.nodes[cur as usize].size += 1;
            parent = cur;
            left = item < *self.item(cur);
            cur = if left { self.nodes[cur as usize].left } else { self.nodes[cur as usize].right };
        }
        let (l, r) = self.split(cur, &item);
        let node = TreeNode { item: Some(item), slot, priority, size: 1 + self.size(l) + self.size(r), left: l, right: r };
        let n = match self.free.pop() { Some(n) => { self.nodes[n as usize] = node; n } None => { self.nodes.push(node); self.nodes.len() as u32 - 1 } };
        self.link(parent, left, n);
    }

    /// Takes `item` out, if in: found in one walk, uncounted along a
    /// second, replaced by its children merged (expected O(1) work).
    pub(crate) fn remove(&mut self, item: &T) {
        let mut cur = self.root;
        while cur != NIL && self.item(cur) != item {
            cur = if item < self.item(cur) { self.nodes[cur as usize].left } else { self.nodes[cur as usize].right };
        }
        if cur == NIL { return; }
        let (mut parent, mut left, mut at) = (NIL, false, self.root);
        while at != cur {
            self.nodes[at as usize].size -= 1;
            parent = at;
            left = item < self.item(at);
            at = if left { self.nodes[at as usize].left } else { self.nodes[at as usize].right };
        }
        let joined = self.merge(self.nodes[cur as usize].left, self.nodes[cur as usize].right);
        self.link(parent, left, joined);
        self.nodes[cur as usize].item = None;
        self.free.push(cur);
    }

    /// The slot of the item at position `i`.
    pub(crate) fn nth(&self, mut i: usize) -> Option<u32> {
        let mut n = self.root;
        while n != NIL {
            let left = self.size(self.nodes[n as usize].left) as usize;
            if i < left { n = self.nodes[n as usize].left; }
            else if i == left { return Some(self.nodes[n as usize].slot); }
            else { i -= left + 1; n = self.nodes[n as usize].right; }
        }
        None
    }
}

impl<'s, 'env: 's> Build<'s, 's, 'env> for Cx<'s, 'env> {
    fn __filter_map<K: Ord + Clone + 's, V: 's, W: PartialEq + 's>(&mut self, source: &'s Keyed<'s, K, V>, map: impl Fn(&Cx<'s, 'env>, &K, &V) -> Option<W> + 's) -> &'s Projection<'s, K, W> { self.filter_map_in(source, map) }
    fn __fold<K: 's, V: 's, A: Group + 's>(&mut self, source: &'s Keyed<'s, K, V>, map: impl Fn(&K, &V) -> A + 's) -> &'s Derived<'s, A> { self.fold_in(source, map) }
    fn __best<K: Ord + Clone + 's, V: 's, A: Ord + Clone + 's, const MAX: bool>(&mut self, source: &'s Keyed<'s, K, V>, map: impl Fn(&K, &V) -> A + 's) -> &'s Derived<'s, Option<(K, A)>> { self.best_by::<K, V, A, _, MAX>(source, map) }
    fn __index<K: Ord + Clone + 's, S: Ord + Clone + 's, W: Clone + 's>(&mut self, source: &'s Keyed<'s, K, (S, W)>) -> &'s Order<'s, K, S, W> {
        let index = self.alloc(Order::new(source));
        let touch: *const (dyn crate::Touch + 's) = index;
        // SAFETY: `&mut self`: no shared reference into the collection is alive.
        unsafe { &mut *source.inner.get() }.folds.push(touch);
        // SAFETY: as in `input`.
        unsafe { &*index }
    }
    fn __derive<T: PartialEq + 's>(&mut self, rule: impl Fn(&Cx<'s, 'env>) -> T + 's) -> &'s Derived<'s, T> { self.derive(rule) }
    fn __project<K: Ord + Clone + 's, V: PartialEq + 's>(&mut self, rule: impl Fn(&Cx<'s, 'env>, &mut crate::Draft<'_, K, V>) + 's) -> &'s Projection<'s, K, V> { self.project(rule) }
}
