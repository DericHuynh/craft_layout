//! A map fold subscribes to the membership proxy and a growing prefix of slots. Dirty and
//! check propagation queue the affected members in each fold independently.
//! Collection notifications wake the fold for new slots. Existing members
//! keep their own dynamic dependencies, even when another reader pulls them
//! before this fold runs. The aggregate only sees changed contributions.

use super::*;
use crate::chain::{Agg, SumA, CountA, AsCount, ExtremeA, FoldA, ReduceA};
use core::ops::{Add, Mul, Sub};

#[path = "map_fold_pending.rs"]
mod pending;
use pending::Pending;

/// A map's fold column: the map and its collection, the fold, the value it
/// shows, and each member's value as folded (`None`: absent).
struct MapFoldCol<K, W, A, C, O> {
    map: u32,
    src: u32,
    agg: A,
    acc: UnsafeCell<C>,
    out: Chunks<MaybeUninit<O>>,
    last: UnsafeCell<Vec<Option<W>>>,
    pending: core::cell::RefCell<Pending>,
    pulling: core::cell::Cell<bool>,
    _k: PhantomData<fn() -> K>,
}

impl<M: Mode, B: Brand, K: Ord + Clone, W: Clone + PartialEq, A: Agg<M, B, K, W, Acc = C, Out = O>, C, O: PartialEq> Ops<M, B> for MapFoldCol<K, W, A, C, O> {
    fn vals(&self) -> *const () { &self.out as *const _ as *const () }

    fn cell_changed(&self, source: Id) -> bool {
        if fam_of(source) == self.map {
            self.pending.borrow_mut().mark(slot_of(source));
        }
        true
    }

    fn owes(&self, s: u32) -> bool {
        // SAFETY: asked only while the fold is not running, or has only
        // pulled what its collection is written by (`pulling`). (Only
        // marked to be looked at, an entry adds nothing yet to take off.)
        unsafe { &*self.last.get() }.get(s as usize).is_some_and(|v| v.is_some())
    }

    fn pulling(&self) -> bool { self.pulling.get() }

    fn run(&self, cx: &Cx<M, B>, _: u32, _: (usize, usize), had: bool, full: bool) -> bool {
        let (m, src) = (self.map, self.src);
        let again = full || !had;
        // Membership wakes us on insert/remove and pulls the producer
        // for projected collections. Ordinary edits only mark members.
        self.pulling.set(true);
        if again {
            cx.read_members(src);
        } else {
            let g = cx.gr();
            cx.refresh(id(g.whole, g.fams[src as usize].members));
        }
        self.pulling.set(false);
        // SAFETY: one graph thread runs a fold at a time. A notification
        // during refresh touches only pending, never acc or last.
        let (acc, last) = unsafe { (&mut *self.acc.get(), &mut *self.last.get()) };
        let d = cx.keyed_ref::<K, ()>(src);
        let n = d.keys.len() as u32;
        if n > 0 { cx.map_member::<W>(m, n - 1); }
        if again {
            self.agg.reset(acc);
            last.clear();
            *self.pending.borrow_mut() = Pending::default();
        }
        // Reader edges cover only previously fetched slots. Reserve a
        // bit for each before fetching, including during nested pulls.
        self.pending.borrow_mut().marked.resize(pending::word_count(n), 0);
        let seen = last.len() as u32;
        last.resize_with(n as usize, || None);
        let mut apply = |s: u32| {
            let x = id(m, s);
            if s >= seen { cx.fetch(x); } else { cx.refresh(x); }
            let present = cx.gr().fams[src as usize].marks.get(PRESENT, s)
                && cx.gr().fams[m as usize].marks.get(PRESENT, s);
            let now = present.then(|| cx.derived_value::<W>(x));
            let before = &mut last[s as usize];
            if before.as_ref() == now { return; }
            let key = &d.keys[s as usize];
            if let Some(write) = self.agg.slot_writer() {
                write(acc, s, now);
            } else {
                if let Some(b) = before.take() { self.agg.sub(cx, acc, s, key, &b) }
                if let Some(v) = now { self.agg.add(cx, acc, s, key, v) }
            }
            *before = now.cloned();
        };
        // Preserve the old slot order of differences, including for
        // floating-point sums. Only sort occupied words. Bits stay set
        // during the pull to coalesce the member's own notification.
        {
            let mut p = self.pending.borrow_mut();
            if p.words.is_sorted() { p.words.reverse(); }
            else { p.words.sort_unstable_by(|a,b| b.cmp(a)); }
        }
        loop {
            let (w, bits) = {
                let mut p = self.pending.borrow_mut();
                if p.words.is_empty() { break; }
                p.take()
            };
            visit_bits(w, bits, |s| {
                if s < seen { apply(s); }
            });
            self.pending.borrow_mut().finish(w, bits);
        }
        for s in seen..n { apply(s); }
        // The members are up to date and read: only the fold starts over.
        while self.agg.restart(acc) {
            self.agg.reset(acc);
            for (s, v) in last.iter().enumerate() {
                if let Some(v) = v { self.agg.add(cx, acc, s as u32, &d.keys[s], v); }
            }
        }
        self.agg.flush(acc);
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

    fn clear(&mut self, present: &Plane, dead: &Plane) {
        <Self as Ops<M, B>>::release(self, present, dead);
        self.last.get_mut().clear();
        *self.pending.get_mut() = Pending::default();
        self.agg.reset(self.acc.get_mut());
    }
}

/// A chain over a map's members (`map.incremental()`): its sinks fold the
/// members' values by differences.
pub struct MapChain<Mp, M = Local> { map: Mp, _m: PhantomData<fn() -> M> }

impl<K, W, H: Brand> Map<K, W, H> {
    /// Start a fold maintained from changes to the mapped members.
    pub fn incremental<M>(self) -> MapChain<Self, M> { MapChain { map: self, _m: PhantomData } }
}

impl<K, W, H: Brand> ProjectedMap<K, W, H> {
    /// Start a fold maintained from changes to the mapped members.
    pub fn incremental<M>(self) -> MapChain<Self, M> { MapChain { map: self, _m: PhantomData } }
}

impl<Mp, M: Mode> MapChain<Mp, M> {
    #[cfg_attr(feature = "diagnostics", track_caller)]
    fn sink<B: Brand, A: Agg<M, B, Mp::K, Mp::W>>(self, cx: &mut Cx<M, B>, mut agg: A) -> Derived<A::Out, B> where Mp: MapOf<B>, Mp::K: Ord + Clone, Mp::W: Clone + PartialEq {
        cx.before_write();
        let m = self.map.fam_in(cx);
        let src = cx.map_src(m);
        let acc = UnsafeCell::new(agg.fresh());
        let col = Box::new(MapFoldCol::<Mp::K, Mp::W, A, A::Acc, A::Out> {
            map: m, src, agg, acc, out: Chunks::new(),
            last: UnsafeCell::new(Vec::new()), pending: Default::default(), pulling: Default::default(), _k: PhantomData,
        });
        // SAFETY: the column's out is its first value chunk (`vals`).
        let f = cx.new_fam(Kind::MapFold, col);
        let g = cx.g.get_mut();
        // SAFETY: just made; `out` holds the one slot.
        unsafe { (*(g.fams[f as usize].vals as *const Chunks<MaybeUninit<A::Out>>)).push(MaybeUninit::uninit()) };
        g.fams[f as usize].slot();
        g.fams[f as usize].marks.set(DIRTY, 0);
        cx.fam_over(f, &[m, src]);
        Derived::at(id(f, 0), cx)
    }

    /// Fold the cached contributions of this map into one reactive value.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn fold_with<B: Brand, R>(self, cx: &mut Cx<M, B>, reducer: R) -> Derived<R::State, B>
    where
        Mp: MapOf<B>, Mp::K: Ord + Clone + Shares<M> + Outlives<B>,
        Mp::W: Clone + PartialEq + Shares<M> + Outlives<B>,
        R: reducers::Retract<Item = Mp::W> + Holds<M> + Outlives<B>,
        R::State: Copy + PartialEq + Shares<M> + Outlives<B>,
    {
        self.sink(cx, reducers::Sink(reducer))
    }

    /// The members' values added, kept by differences (floats in a tree, as
    /// [`Chain::sum`](crate::Chain::sum)).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn sum<B: Brand>(self, cx: &mut Cx<M, B>) -> Derived<Mp::W, B> where Mp: MapOf<B>, Mp::K: Ord + Clone + Shares<M> + Outlives<B>, Mp::W: Copy + Default + PartialEq + Add<Output = Mp::W> + Sub<Output = Mp::W> + Shares<M> + Outlives<B> {
        self.sink(cx, SumA)
    }

    /// How many members there are (entries present).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn count<B: Brand>(self, cx: &mut Cx<M, B>) -> Derived<usize, B> where Mp: MapOf<B>, Mp::K: Ord + Clone + Shares<M> + Outlives<B>, Mp::W: Clone + PartialEq + Shares<M> + Outlives<B> {
        self.sink(cx, CountA::<_, AsCount>::new(|_: &Cx<M, B>, _: &Mp::K, _: &Mp::W| true))
    }

    /// The largest value and its key (of equal ones, the last key's).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn max<B: Brand>(self, cx: &mut Cx<M, B>) -> Derived<Option<(Mp::K, Mp::W)>, B> where Mp: MapOf<B>, Mp::K: Ord + Clone + Shares<M> + Outlives<B>, Mp::W: Ord + Clone + Shares<M> + Outlives<B> { self.sink(cx, ExtremeA::<true>) }

    /// The smallest value and its key (of equal ones, the first key's).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn min<B: Brand>(self, cx: &mut Cx<M, B>) -> Derived<Option<(Mp::K, Mp::W)>, B> where Mp: MapOf<B>, Mp::K: Ord + Clone + Shares<M> + Outlives<B>, Mp::W: Ord + Clone + Shares<M> + Outlives<B> { self.sink(cx, ExtremeA::<false>) }

    /// The values combined by `op` from `identity` (a segment tree over
    /// the members: O(log n) a change).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn fold<B: Brand, F: Fn(&Mp::W, &Mp::W) -> Mp::W + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, identity: Mp::W, op: F) -> Derived<Mp::W, B> where Mp: MapOf<B>, Mp::K: Ord + Clone + Shares<M> + Outlives<B>, Mp::W: Clone + PartialEq + Shares<M> + Outlives<B> { self.sink(cx, FoldA::new(op, identity)) }

    /// The values combined by `op`, `None` when there are none.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn reduce<B: Brand, F: Fn(&Mp::W, &Mp::W) -> Mp::W + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, op: F) -> Derived<Option<Mp::W>, B> where Mp: MapOf<B>, Mp::K: Ord + Clone + Shares<M> + Outlives<B>, Mp::W: Clone + PartialEq + Shares<M> + Outlives<B> { self.sink(cx, ReduceA(op)) }

    /// The values multiplied (a fold).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn product<B: Brand>(self, cx: &mut Cx<M, B>) -> Derived<Mp::W, B> where Mp: MapOf<B>, Mp::K: Ord + Clone + Shares<M> + Outlives<B>, Mp::W: Clone + PartialEq + core::iter::Product + Shares<M> + Outlives<B>, for<'a> &'a Mp::W: Mul<&'a Mp::W, Output = Mp::W> {
        let one = <Mp::W as core::iter::Product>::product(core::iter::empty());
        self.sink(cx, FoldA::new(|a: &Mp::W, b: &Mp::W| a * b, one))
    }
}
