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
//! leaves, O(log n) for the sorted order (sorted blocks with a Fenwick tree of
//! their sizes).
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
    /// sorted blocks: a change costs O(log n) and a move within one block.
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
/// order-statistics structure (sorted blocks), kept from the changes its source (a projection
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

#[cfg(test)]
mod tests {
    use super::Tree;
    use alloc::vec::Vec;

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
