//! Folds over a map (FAMILIES.md step D): `map.iter().sum(cx)` and the
//! other sinks of a chain, over the members' values, kept by differences.
//!
//! The fold reads every member (an edge each) and the collection whole
//! (entries come and go), and keeps a copy of each member's value as it
//! folded it. Its run brings every member up to date (one that is fresh
//! is a test) and compares each with its copy: what differs is taken off
//! (the copy) and added (the value now). So a change reruns only the
//! members it reaches (`f` runs for those alone) and the fold applies only
//! their differences; the rest is a pass of compares. Nothing elsewhere
//! pays for it: a hook in a member's run (to note the fold) cost maps 1.3
//! to 2%, a call in the marking of readers (to tell which member) 0.7% on
//! every workload.
//!
//! Its stages are the map's own (fold the map's values: transform them in
//! the map).

use super::*;
use crate::chain::{Agg, SumA, CountA, AsCount, ExtremeA, FoldA, ReduceA};
use core::ops::{Add, Mul, Sub};

/// A map's fold column: the map and its collection, the fold, the value it
/// shows, and each member's value as folded (`None`: absent).
struct MapFoldCol<K, W, A, C, O, const P: bool> {
    map: u32,
    src: u32,
    agg: A,
    acc: UnsafeCell<C>,
    out: Chunks<MaybeUninit<O>>,
    last: UnsafeCell<Vec<Option<W>>>,
    _k: PhantomData<fn() -> K>,
}

impl<M: Mode, B: Brand, K: Ord + Clone, W: Clone + PartialEq, A: Agg<M, B, K, W, Acc = C, Out = O>, C, O: PartialEq, const P: bool> Ops<M, B> for MapFoldCol<K, W, A, C, O, P> {
    fn vals(&self) -> *const () { &self.out as *const _ as *const () }

    fn run(&self, cx: &Cx<M, B>, _: u32, _: (usize, usize), had: bool, full: bool) -> bool {
        let (m, src) = (self.map, self.src);
        // What it reads: the collection whole, the producer (over a
        // projection), every member. A sink re-reads what it read before
        // unless folded whole (`full`, or a first run): then all again.
        let again = full || !had;
        if P && again { cx.fetch(project::producer(src)) }
        if again { cx.read_whole(src) }
        // SAFETY: the graph's thread alone touches a column; the map's
        // collection is a `KeyedData<K, _>` (read as `()` values).
        let (acc, last) = unsafe { (&mut *self.acc.get(), &mut *self.last.get()) };
        let d = cx.keyed_ref::<K, ()>(src);
        let n = d.keys.len() as u32;
        if n > 0 { cx.map_member::<W>(m, n - 1); }
        let seen = last.len() as u32;
        if !had { self.agg.reset(acc); last.clear(); }
        last.resize(n as usize, None);
        // One pass: each member up to date (one of an entry gone drops its
        // value: the entry coming back is a change, whatever its value),
        // then compared with its copy.
        for s in 0..n {
            let x = id(m, s);
            if again || s >= seen { cx.fetch(x) } else { cx.refresh(x) }
            let present = cx.gr().fams[src as usize].marks.get(PRESENT, s) && cx.gr().fams[m as usize].marks.get(PRESENT, s);
            let now = present.then(|| cx.derived_value::<W>(x));
            let before = &mut last[s as usize];
            if before.as_ref() == now { continue; }
            let key = &d.keys[s as usize];
            if let Some(b) = before.take() { self.agg.sub(cx, acc, s, key, &b) }
            if let Some(v) = now { self.agg.add(cx, acc, s, key, v) }
            *before = now.cloned();
        }
        let out = self.agg.out(acc);
        // SAFETY: the one slot was pushed; it holds a value when `had`.
        let slot = unsafe { &mut *self.out.at(0) };
        if had {
            let old = unsafe { slot.assume_init_mut() };
            if *old == out { return false; }
            *old = out;
        } else { slot.write(out); }
        true
    }

    fn release(&mut self, present: &Plane, _: &Plane) {
        if present.contains(0) { unsafe { (*self.out.at(0)).assume_init_drop() } }
    }

    fn clear(&mut self, present: &Plane) {
        <Self as Ops<M, B>>::release(self, present, &Plane::default());
        self.last.get_mut().clear();
        self.agg.reset(self.acc.get_mut());
    }
}

/// A chain over a map's members (`map.iter()`): its sinks fold the
/// members' values by differences.
pub struct MapChain<Mp, M = Local> { map: Mp, _m: PhantomData<fn() -> M> }

impl<K, W, H: Brand> Map<K, W, H> {
    /// The members' values, to fold.
    pub fn iter<M>(self) -> MapChain<Self, M> { MapChain { map: self, _m: PhantomData } }
}

impl<K, W, H: Brand> ProjectedMap<K, W, H> {
    /// The members' values, to fold.
    pub fn iter<M>(self) -> MapChain<Self, M> { MapChain { map: self, _m: PhantomData } }
}

impl<Mp, M: Mode> MapChain<Mp, M> {
    fn sink<B: Brand, A: Agg<M, B, Mp::K, Mp::W>>(self, cx: &mut Cx<M, B>, mut agg: A) -> Derived<A::Out, B> where Mp: MapOf<B>, Mp::K: Ord + Clone, Mp::W: Clone + PartialEq {
        cx.before_write();
        let m = self.map.fam_in(cx);
        let src = cx.map_src(m);
        let acc = UnsafeCell::new(agg.fresh());
        let col: Box<dyn Ops<M, B> + '_> = if Mp::PRODUCED {
            Box::new(MapFoldCol::<Mp::K, Mp::W, A, A::Acc, A::Out, true> { map: m, src, agg, acc, out: Chunks::new(), last: UnsafeCell::new(Vec::new()), _k: PhantomData })
        } else {
            Box::new(MapFoldCol::<Mp::K, Mp::W, A, A::Acc, A::Out, false> { map: m, src, agg, acc, out: Chunks::new(), last: UnsafeCell::new(Vec::new()), _k: PhantomData })
        };
        // SAFETY: the column's out is its first value chunk (`vals`).
        let f = cx.new_fam(Kind::Sum, col);
        let g = cx.g.get_mut();
        // SAFETY: just made; `out` holds the one slot.
        unsafe { (*(g.fams[f as usize].vals as *const Chunks<MaybeUninit<A::Out>>)).push(MaybeUninit::uninit()) };
        g.fams[f as usize].slot();
        g.fams[f as usize].marks.set(DIRTY, 0);
        Derived::at(id(f, 0), g.root)
    }

    /// The members' values added, kept by differences.
    pub fn sum<B: Brand>(self, cx: &mut Cx<M, B>) -> Derived<Mp::W, B> where Mp: MapOf<B>, Mp::K: Ord + Clone + Shares<M> + Outlives<B>, Mp::W: Copy + Default + PartialEq + Add<Output = Mp::W> + Sub<Output = Mp::W> + Shares<M> + Outlives<B> {
        self.sink(cx, SumA)
    }

    /// How many members there are (entries present).
    pub fn count<B: Brand>(self, cx: &mut Cx<M, B>) -> Derived<usize, B> where Mp: MapOf<B>, Mp::K: Ord + Clone + Shares<M> + Outlives<B>, Mp::W: Clone + PartialEq + Shares<M> + Outlives<B> {
        self.sink(cx, CountA::<_, AsCount>::new(|_: &Cx<M, B>, _: &Mp::K, _: &Mp::W| true))
    }

    /// The largest value and its key (of equal ones, the last key's).
    pub fn max<B: Brand>(self, cx: &mut Cx<M, B>) -> Derived<Option<(Mp::K, Mp::W)>, B> where Mp: MapOf<B>, Mp::K: Ord + Clone + Shares<M> + Outlives<B>, Mp::W: Ord + Clone + Shares<M> + Outlives<B> { self.sink(cx, ExtremeA::<true>) }

    /// The smallest value and its key (of equal ones, the first key's).
    pub fn min<B: Brand>(self, cx: &mut Cx<M, B>) -> Derived<Option<(Mp::K, Mp::W)>, B> where Mp: MapOf<B>, Mp::K: Ord + Clone + Shares<M> + Outlives<B>, Mp::W: Ord + Clone + Shares<M> + Outlives<B> { self.sink(cx, ExtremeA::<false>) }

    /// The values combined by `op` from `identity` (a segment tree over
    /// the members: O(log n) a change).
    pub fn fold<B: Brand, F: Fn(&Mp::W, &Mp::W) -> Mp::W + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, identity: Mp::W, op: F) -> Derived<Mp::W, B> where Mp: MapOf<B>, Mp::K: Ord + Clone + Shares<M> + Outlives<B>, Mp::W: Clone + PartialEq + Shares<M> + Outlives<B> { self.sink(cx, FoldA::new(op, identity)) }

    /// The values combined by `op`, `None` when there are none.
    pub fn reduce<B: Brand, F: Fn(&Mp::W, &Mp::W) -> Mp::W + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, op: F) -> Derived<Option<Mp::W>, B> where Mp: MapOf<B>, Mp::K: Ord + Clone + Shares<M> + Outlives<B>, Mp::W: Clone + PartialEq + Shares<M> + Outlives<B> { self.sink(cx, ReduceA(op)) }

    /// The values multiplied (a fold).
    pub fn product<B: Brand>(self, cx: &mut Cx<M, B>) -> Derived<Mp::W, B> where Mp: MapOf<B>, Mp::K: Ord + Clone + Shares<M> + Outlives<B>, Mp::W: Clone + PartialEq + core::iter::Product + Shares<M> + Outlives<B>, for<'a> &'a Mp::W: Mul<&'a Mp::W, Output = Mp::W> {
        let one = <Mp::W as core::iter::Product>::product(core::iter::empty());
        self.sink(cx, FoldA::new(|a: &Mp::W, b: &Mp::W| a * b, one))
    }
}
