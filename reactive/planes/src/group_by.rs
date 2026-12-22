//! Sinks whose value is a collection. `group_by`: a chain's items by what
//! a function gives for each, one fold a group, kept as a projection by
//! group. And a map's `collect`: its members' values as a projection.
//!
//! Both are ordinary sinks ([`Agg`]) that fold into what is to be written
//! and write it when they are done ([`Agg::show`]): a reader of one group
//! runs again only when that group's fold changes.

use super::*;
use crate::chain::{Agg, AsCount, CountA, ExtremeA, FoldA, ReduceA, Stage, SumA};
use alloc::collections::BTreeSet;
use core::ops::Sub;

/// `group_by(f)`: a chain's items by group, to be folded (`sum`, `count`,
/// `max`, …) or listed (`collect`), each a [`Projection`] with an entry a
/// group. A group is there while it has an item. [`Cx::iter`] goes over them
/// in the order they came, those of one run in their keys'
/// ([`Cx::keys_in_order`] sorts them all).
pub struct Groups<K, V, S, F, B: Brand = Dynamic, M: Mode = Local> { pub(crate) chain: Chain<K, V, S, B, M>, pub(crate) by: F }

/// A fold there may be several of: one a group.
pub trait GroupAgg<M: Mode, B: Brand, K, T>: Agg<M, B, K, T> {
    /// The fold of no items. `restarted`: a group's fold asked to start over
    /// ([`Agg::restart`]): this one starts as that one went on.
    fn group(&self, restarted: bool) -> Self::Acc;
}
macro_rules! group_aggs {
    ($(($($g:tt)*) $t:ty, [$($b:tt)*];)*) => {$(
        impl<M: Mode, B: Brand, K, T, $($g)*> GroupAgg<M, B, K, T> for $t where $t: Agg<M, B, K, T>, $($b)* {
            fn group(&self, _: bool) -> Self::Acc { Default::default() }
        }
    )*};
}
group_aggs! {
    (P) CountA<P, AsCount>, [Self::Acc: Default];
    (const MAX: bool) ExtremeA<MAX>, [Self::Acc: Default];
    (F) FoldA<F, T>, [Self::Acc: Default];
    (F) ReduceA<F>, [Self::Acc: Default];
    () Items, [Self::Acc: Default];
}
impl<M: Mode, B: Brand, K, T: Copy + Default + PartialEq + Add<Output = T> + Sub<Output = T>> GroupAgg<M, B, K, T> for SumA {
    fn group(&self, restarted: bool) -> Self::Acc { if restarted { Self::Acc::kept() } else { <SumA as Agg<M, B, K, T>>::fresh(&mut SumA) } }
}

/// A group's items, by key.
pub struct Items;
impl<M: Mode, B: Brand, K: Ord + Clone, T: Clone + PartialEq> Agg<M, B, K, T> for Items {
    type Acc = BTreeMap<K, T>;
    type Out = Vec<(K, T)>;
    fn fresh(&mut self) -> Self::Acc { BTreeMap::new() }
    fn reset(&self, acc: &mut Self::Acc) { acc.clear() }
    fn add(&self, _: &Cx<M, B>, acc: &mut Self::Acc, _: u32, k: &K, t: &T) { acc.insert(k.clone(), t.clone()); }
    fn sub(&self, _: &Cx<M, B>, acc: &mut Self::Acc, _: u32, k: &K, _: &T) { acc.remove(k); }
    fn out(&self, acc: &Self::Acc) -> Self::Out { acc.iter().map(|(k, t)| (k.clone(), t.clone())).collect() }
}

/// A fold that is `None` of no items, of a group: it has one.
pub struct Full<A>(A);
impl<M: Mode, B: Brand, K, T, O: PartialEq, A: Agg<M, B, K, T, Out = Option<O>>> Agg<M, B, K, T> for Full<A> {
    type Acc = A::Acc;
    type Out = O;
    fn fresh(&mut self) -> Self::Acc { self.0.fresh() }
    fn reset(&self, acc: &mut Self::Acc) { self.0.reset(acc) }
    fn add(&self, cx: &Cx<M, B>, acc: &mut Self::Acc, s: u32, k: &K, t: &T) { self.0.add(cx, acc, s, k, t) }
    fn sub(&self, cx: &Cx<M, B>, acc: &mut Self::Acc, s: u32, k: &K, t: &T) { self.0.sub(cx, acc, s, k, t) }
    fn flush(&self, acc: &mut Self::Acc) { self.0.flush(acc) }
    fn restart(&self, acc: &Self::Acc) -> bool { self.0.restart(acc) }
    fn out(&self, acc: &Self::Acc) -> O { self.0.out(acc).expect("a group has an item") }
}
impl<M: Mode, B: Brand, K, T, O: PartialEq, A: GroupAgg<M, B, K, T, Out = Option<O>>> GroupAgg<M, B, K, T> for Full<A> {
    fn group(&self, restarted: bool) -> Self::Acc { self.0.group(restarted) }
}

/// The folds of a `group_by`, written to collection `out`.
pub(crate) struct GroupA<F, A, G> { out: u32, by: F, agg: A, _g: PhantomData<fn() -> G> }

/// `at`: by source slot, the group its item is in and its place there (a
/// tree's leaf: a group's tree is as deep as the group is large).
/// `touched`: the groups folded since `show`; `whole`: all of them.
/// `restarted`: a group's fold asked to start over once: every group is made
/// so from then on, so that the sink starts over once, not once a group.
pub(crate) struct Grouped<G, C> { groups: BTreeMap<G, Group<C>>, at: Vec<Option<(G, u32)>>, touched: BTreeSet<G>, whole: bool, restarted: bool }
struct Group<C> { acc: C, items: usize, places: u32, free: Vec<u32> }

impl<M: Mode, B: Brand, K, T, G: Ord + Clone, F: Fn(&Cx<M, B>, &K, &T) -> G, A: GroupAgg<M, B, K, T>> Agg<M, B, K, T> for GroupA<F, A, G> {
    type Acc = Grouped<G, A::Acc>;
    type Out = ();
    fn fresh(&mut self) -> Self::Acc { Grouped { groups: BTreeMap::new(), at: Vec::new(), touched: BTreeSet::new(), whole: true, restarted: false } }
    fn reset(&self, acc: &mut Self::Acc) {
        // (The groups stay until `show`: one's fold that asked to start over
        // knows it did.)
        acc.restarted |= acc.groups.values().any(|g| self.agg.restart(&g.acc));
        acc.whole = true;
        acc.touched.clear();
        acc.at.clear();
        for g in acc.groups.values_mut() {
            if acc.restarted { g.acc = self.agg.group(true) } else { self.agg.reset(&mut g.acc) }
            (g.items, g.places) = (0, 0);
            g.free.clear();
        }
    }
    fn add(&self, cx: &Cx<M, B>, acc: &mut Self::Acc, s: u32, k: &K, t: &T) {
        let key = (self.by)(cx, k, t);
        let restarted = acc.restarted;
        let g = acc.groups.entry(key.clone()).or_insert_with(|| Group { acc: self.agg.group(restarted), items: 0, places: 0, free: Vec::new() });
        let place = g.free.pop().unwrap_or_else(|| { g.places += 1; g.places - 1 });
        self.agg.add(cx, &mut g.acc, place, k, t);
        g.items += 1;
        if !acc.touched.contains(&key) { acc.touched.insert(key.clone()); }
        if acc.at.len() <= s as usize { acc.at.resize_with(s as usize + 1, || None); }
        acc.at[s as usize] = Some((key, place));
    }
    fn sub(&self, cx: &Cx<M, B>, acc: &mut Self::Acc, s: u32, k: &K, t: &T) {
        // Where it was put, not where `by` would put it now.
        let Some((key, place)) = acc.at.get_mut(s as usize).and_then(Option::take) else { return };
        let g = acc.groups.get_mut(&key).expect("an item's group is there");
        self.agg.sub(cx, &mut g.acc, place, k, t);
        g.items -= 1;
        g.free.push(place);
        acc.touched.insert(key);
    }
    fn restart(&self, acc: &Self::Acc) -> bool { acc.touched.iter().any(|g| self.agg.restart(&acc.groups[g].acc)) }
    fn flush(&self, acc: &mut Self::Acc) {
        for g in &acc.touched { self.agg.flush(&mut acc.groups.get_mut(g).expect("a group folded into is there").acc) }
    }
    fn out(&self, _: &Self::Acc) {}
    fn show(&self, cx: &Cx<M, B>, acc: &mut Self::Acc) {
        let mut keep = Plane::default();
        for key in core::mem::take(&mut acc.touched) {
            let g = &acc.groups[&key];
            if g.items == 0 { cx.out_write::<G, A::Out>(self.out, &key, None); }
            else if let Some(s) = cx.out_write(self.out, &key, Some(self.agg.out(&g.acc))) && acc.whole { keep.insert(s); }
            if acc.groups[&key].items == 0 { acc.groups.remove(&key); }
        }
        if acc.whole {
            acc.groups.retain(|_, g| g.items != 0);
            cx.out_keep::<G, A::Out>(self.out, &keep);
            acc.whole = false;
        }
    }
}

impl<K: Ord + Clone, V: Clone, S, F, G: Ord + Clone, B: Brand, M: Mode> Groups<K, V, S, F, B, M> where S: Stage<M, B, K, V>, F: Fn(&Cx<M, B>, &K, &S::Out) -> G {
    #[cfg_attr(feature = "diagnostics", track_caller)]
    fn sink<A: GroupAgg<M, B, K, S::Out>>(self, cx: &mut Cx<M, B>, agg: A) -> Projection<G, A::Out, B> {
        let by = self.by;
        self.chain.sink_into(cx, |out| GroupA { out, by, agg, _g: PhantomData })
    }

    /// Each group's items added.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn sum(self, cx: &mut Cx<M, B>) -> Projection<G, S::Out, B> where G: Shares<M> + Outlives<B>, F: Holds<M> + Outlives<B>, S::Out: Copy + Default + PartialEq + Add<Output = S::Out> + Sub<Output = S::Out> + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.sink(cx, SumA) }

    /// How many items each group has.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn count(self, cx: &mut Cx<M, B>) -> Projection<G, usize, B> where G: Shares<M> + Outlives<B>, F: Holds<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> {
        self.sink(cx, CountA::<_, AsCount>::new(|_: &Cx<M, B>, _: &K, _: &S::Out| true))
    }

    /// Each group's largest item and its key (of equal ones, the last key's).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn max(self, cx: &mut Cx<M, B>) -> Projection<G, (K, S::Out), B> where G: Shares<M> + Outlives<B>, F: Holds<M> + Outlives<B>, S::Out: Ord + Clone + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.sink(cx, Full(ExtremeA::<true>)) }

    /// Each group's smallest item and its key (of equal ones, the first
    /// key's).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn min(self, cx: &mut Cx<M, B>) -> Projection<G, (K, S::Out), B> where G: Shares<M> + Outlives<B>, F: Holds<M> + Outlives<B>, S::Out: Ord + Clone + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.sink(cx, Full(ExtremeA::<false>)) }

    /// Each group's items combined by `op` from `identity` (O(log n) a
    /// change of a group of n; see [`Chain::fold`]).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn fold<O: Fn(&S::Out, &S::Out) -> S::Out + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, identity: S::Out, op: O) -> Projection<G, S::Out, B> where G: Shares<M> + Outlives<B>, F: Holds<M> + Outlives<B>, S::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.sink(cx, FoldA::new(op, identity)) }

    /// Each group's items combined by `op` (as [`fold`](Self::fold); a group
    /// has an item, so there is always a value).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn reduce<O: Fn(&S::Out, &S::Out) -> S::Out + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, op: O) -> Projection<G, S::Out, B> where G: Shares<M> + Outlives<B>, F: Holds<M> + Outlives<B>, S::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.sink(cx, Full(ReduceA(op))) }

    /// Each group's items with their keys, in the keys' order. A change
    /// copies its group: to show how many there are, or what they add up to,
    /// `count` and `sum` do not.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn collect(self, cx: &mut Cx<M, B>) -> Projection<G, Vec<(K, S::Out)>, B> where G: Shares<M> + Outlives<B>, F: Holds<M> + Outlives<B>, S::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.sink(cx, Items) }
}

/// A map's `collect`: its members' values, written to collection `out`.
/// `src`: the collection the map is over.
pub(crate) struct EntriesA { pub(crate) src: u32, pub(crate) out: u32 }

/// What to write: each key's value now (`None`: gone), and its entry's slot.
pub(crate) struct Entries<K, T> { next: BTreeMap<K, (u32, Option<T>)>, whole: bool }

impl<M: Mode, B: Brand, K: Ord + Clone, T: Clone + PartialEq> Agg<M, B, K, T> for EntriesA {
    type Acc = Entries<K, T>;
    type Out = ();
    fn fresh(&mut self) -> Self::Acc { Entries { next: BTreeMap::new(), whole: true } }
    fn reset(&self, acc: &mut Self::Acc) { acc.next.clear(); acc.whole = true; }
    fn add(&self, _: &Cx<M, B>, acc: &mut Self::Acc, s: u32, k: &K, t: &T) { acc.next.insert(k.clone(), (s, Some(t.clone()))); }
    fn sub(&self, _: &Cx<M, B>, acc: &mut Self::Acc, s: u32, k: &K, _: &T) { acc.next.insert(k.clone(), (s, None)); }
    fn out(&self, _: &Self::Acc) {}
    fn show(&self, cx: &Cx<M, B>, acc: &mut Self::Acc) {
        let mut keep = Plane::default();
        let mut wrote = |s: Option<u32>| if let Some(s) = s && acc.whole { keep.insert(s); };
        // The entries that come, as they came to the map's collection.
        let mut new = Vec::new();
        for (k, (from, t)) in core::mem::take(&mut acc.next) {
            match cx.entry_slot(self.out, &k) {
                Some(s) => wrote(cx.out_write_slot::<K, T>(self.out, s, t).0),
                None => new.extend(t.map(|t| (from, k, t))),
            }
        }
        cx.keyed_ref::<K, ()>(self.src).came.sort(&mut new, |e| e.0);
        for (_, k, t) in new { wrote(cx.out_write(self.out, &k, Some(t))) }
        if acc.whole { cx.out_keep::<K, T>(self.out, &keep); acc.whole = false; }
    }
}
