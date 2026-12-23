//! Chains over a collection (FAMILIES.md step D): `keyed.incremental_iter()`, stages
//! composed into one call per entry (`map`, `filter`, `filter_map`,
//! `inspect`: virtual, nothing stored), and a sink folding the stages'
//! items by differences: `sum`, `count`, `any`, `all`, `min`, `max`, and
//! in an order (the keys', or `sort_by_key`'s) `first`, `last`, `nth`,
//! `position_of`, `collect`, a window of it (`skip`, `take`, `rev`).
//!
//! A sink is one cell (a slot of its own family) on its collection's
//! `notify` list: a write notes the entry's value before, once until the
//! sink runs, and the sink takes off what the stages gave for it and adds
//! what they give now. The cells the stages read are the sink's: one
//! changing folds everything again (an entry's item before cannot be told
//! from the cells' values before).

use super::*;
use alloc::collections::BTreeSet;
use core::cmp::Ordering;
use core::ops::Mul;
use crate::sort_by::SortedBy;

/// `keyed.incremental_iter()` and the stages after it: a collection and what each
/// entry goes through, composed (`M`: the context's mode, inferred).
/// `from`: the collection's producer (a projection's), or `NONE`.
/// `mapped`: what makes the collection first, of a map's chain (`c` is then
/// the map's handle).
pub struct Chain<K, V, S, B: Brand = Dynamic, M: Mode = Local> { pub(crate) c: Keyed<K, V, B>, pub(crate) s: S, pub(crate) from: Id, pub(crate) mapped: Option<Mapped<K, V, B, M>> }
pub(crate) type Mapped<K, V, B, M> = fn(&mut Cx<M, B>, Keyed<K, V, B>) -> Projection<K, V, B>;

impl<K, V, B: Brand> Keyed<K, V, B> {
    /// Start a chain whose result stays up to date as entries change.
    /// Use [`Cx::iter`] to read the current entries with a Rust iterator.
    ///
    /// ```
    /// craft_planes::root(|cx| {
    ///     let rows = cx.keyed::<u32, i64>();
    ///     cx.insert(rows, 1, 3);
    ///     let snapshot: i64 = cx.iter(rows).map(|(_, v)| *v).sum();
    ///     let total = rows.incremental_iter().sum(cx);
    ///     cx.insert(rows, 2, 7);
    ///     assert_eq!(snapshot, 3);
    ///     assert_eq!(cx[total], 10);
    /// });
    /// ```
    pub fn incremental_iter<M: Mode>(self) -> Chain<K, V, Same, B, M> { Chain::over(self, NONE) }
}

impl<K, V, B: Brand, M: Mode> Chain<K, V, Same, B, M> {
    pub(crate) fn over(c: Keyed<K, V, B>, from: Id) -> Self { Chain { c, s: Same, from, mapped: None } }
}

/// What a chain does with an entry: its item, handed to `then` (by
/// reference: the entry itself when nothing changed it), or nothing (left
/// out).
pub trait Stage<M: Mode, B: Brand, K, V> {
    /// What it gives for an entry.
    type Out;
    #[doc(hidden)]
    /// Whether replacing a stored slot must still visit its previous item
    /// for callbacks or dependencies. Only an identity stage can skip it.
    fn visits_previous(&self) -> bool { true }
    #[doc(hidden)]
    /// How many filters it has (each knows its number: those before it).
    const FILTERS: u32 = 0;
    #[doc(hidden)]
    /// Runs it on entry `k`: `then`'s result, or the number of the filter
    /// that leaves the entry out.
    fn apply<R>(&self, cx: &Cx<M, B>, k: &K, v: &V, then: impl FnOnce(&Self::Out) -> R) -> Result<R, u32>;
}

/// The entry as it is.
pub struct Same;
impl<M: Mode, B: Brand, K, V> Stage<M, B, K, V> for Same {
    type Out = V;
    fn visits_previous(&self) -> bool { false }
    #[inline(always)]
    fn apply<R>(&self, _: &Cx<M, B>, _: &K, v: &V, then: impl FnOnce(&V) -> R) -> Result<R, u32> { Ok(then(v)) }
}

/// `map(f)`.
pub struct MapS<S, F, W>(S, F, PhantomData<fn() -> W>);
impl<M: Mode, B: Brand, K, V, S: Stage<M, B, K, V>, F: Fn(&Cx<M, B>, &K, &S::Out) -> W, W> Stage<M, B, K, V> for MapS<S, F, W> {
    type Out = W;
    const FILTERS: u32 = S::FILTERS;
    #[inline(always)]
    fn apply<R>(&self, cx: &Cx<M, B>, k: &K, v: &V, then: impl FnOnce(&W) -> R) -> Result<R, u32> { self.0.apply(cx, k, v, |o| then(&(self.1)(cx, k, o))) }
}

/// `filter(keep)`.
pub struct FilterS<S, F>(S, F);
impl<M: Mode, B: Brand, K, V, S: Stage<M, B, K, V>, F: Fn(&Cx<M, B>, &K, &S::Out) -> bool> Stage<M, B, K, V> for FilterS<S, F> {
    type Out = S::Out;
    const FILTERS: u32 = S::FILTERS + 1;
    #[inline(always)]
    fn apply<R>(&self, cx: &Cx<M, B>, k: &K, v: &V, then: impl FnOnce(&S::Out) -> R) -> Result<R, u32> { self.0.apply(cx, k, v, |o| if (self.1)(cx, k, o) { Ok(then(o)) } else { Err(S::FILTERS) }).flatten() }
}

/// `filter_map(f)`.
pub struct FilterMapS<S, F, W>(S, F, PhantomData<fn() -> W>);
impl<M: Mode, B: Brand, K, V, S: Stage<M, B, K, V>, F: Fn(&Cx<M, B>, &K, &S::Out) -> Option<W>, W> Stage<M, B, K, V> for FilterMapS<S, F, W> {
    type Out = W;
    const FILTERS: u32 = S::FILTERS + 1;
    #[inline(always)]
    fn apply<R>(&self, cx: &Cx<M, B>, k: &K, v: &V, then: impl FnOnce(&W) -> R) -> Result<R, u32> { self.0.apply(cx, k, v, |o| (self.1)(cx, k, o).map(|w| then(&w)).ok_or(S::FILTERS)).flatten() }
}

/// `inspect(f)`.
pub struct InspectS<S, F>(S, F);
impl<M: Mode, B: Brand, K, V, S: Stage<M, B, K, V>, F: Fn(&Cx<M, B>, &K, &S::Out)> Stage<M, B, K, V> for InspectS<S, F> {
    type Out = S::Out;
    const FILTERS: u32 = S::FILTERS;
    #[inline(always)]
    fn apply<R>(&self, cx: &Cx<M, B>, k: &K, v: &V, then: impl FnOnce(&S::Out) -> R) -> Result<R, u32> { self.0.apply(cx, k, v, |o| { (self.1)(cx, k, o); then(o) }) }
}

/// What a sink keeps of the items, by differences: `add` an item, `sub`
/// one added before (the same entry, slot `s`, and item), and the value it
/// shows.
pub trait Agg<M: Mode, B: Brand, K, T> {
    /// What it keeps of them.
    type Acc;
    /// What it shows.
    type Out: PartialEq;
    /// The fold of no items (made once, when the sink is).
    fn fresh(&mut self) -> Self::Acc;
    /// Back to the fold of no items.
    fn reset(&self, acc: &mut Self::Acc);
    /// Adds item `t` of entry `k`, at slot `s`.
    fn add(&self, cx: &Cx<M, B>, acc: &mut Self::Acc, s: u32, k: &K, t: &T);
    /// Takes off an item added before.
    fn sub(&self, cx: &Cx<M, B>, acc: &mut Self::Acc, s: u32, k: &K, t: &T);
    /// A slot-addressed aggregate can replace its contribution directly.
    /// The writer accepts the final item, or None for a removed/filtered slot.
    fn slot_writer(&self) -> Option<fn(&mut Self::Acc, u32, Option<&T>)> { None }
    /// Complete any deferred work once after the batch, before reading
    /// the result. Eager accumulators are already current.
    fn flush(&self, _acc: &mut Self::Acc) {}
    /// Whether what was folded cannot be kept as it was: the sink resets
    /// the fold and adds every item again. True at most once a sink.
    fn restart(&self, _acc: &Self::Acc) -> bool { false }
    /// What the fold is now.
    fn out(&self, acc: &Self::Acc) -> Self::Out;
    /// The run folded all it had to: writes what the fold writes, if it does.
    fn show(&self, _cx: &Cx<M, B>, _acc: &mut Self::Acc) {}
}

/// `sum`: a running total while each step can be undone, else a tree of
/// the items ([`Total`]).
pub struct SumA;

/// A sum's fold. An item is taken off a running total by subtracting it,
/// which gives the total back only where adding it lost nothing. A NaN, an
/// infinity or a rounded float does lose something, and a total that has
/// lost it stays wrong after the item is gone. So each step is checked, and
/// from the first inexact one on the items themselves are kept, summed in
/// a tree by slot (O(log n) a change): the sum is then one of the entries
/// there, though the order they are added in, and so its last digits, can
/// depend on the slots they took. `f32` and `f64` start with the tree,
/// so their sums do not depend on when a step first rounded either.
/// Integers skip all of it.
pub struct Total<T> { total: T, items: Option<BatchTree<T>>, inexact: bool }

impl<T: Copy + Default + PartialEq + Add<Output = T> + Sub<Output = T>> Total<T> {
    /// Whether every step of a `T`'s total can be undone, as its type says
    /// (known when compiled: such a sum has no tree and tests nothing).
    #[inline(always)]
    fn exact() -> bool {
        macro_rules! any { ($($t:ty),*) => { false $(|| type_key::<T>() == TypeId::of::<$t>())* }; }
        any!(u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize)
    }
    fn fresh() -> Self {
        let float = [TypeId::of::<f32>(), TypeId::of::<f64>()].contains(&type_key::<T>());
        Total { total: T::default(), items: float.then(Default::default), inexact: float }
    }
    /// Of no items, those to come kept from the first on.
    pub(crate) fn kept() -> Self { Total { total: T::default(), items: Some(Default::default()), inexact: true } }
}

impl<M: Mode, B: Brand, K, T: Copy + Default + PartialEq + Add<Output = T> + Sub<Output = T>> Agg<M, B, K, T> for SumA {
    type Acc = Total<T>;
    fn fresh(&mut self) -> Self::Acc { Total::fresh() }
    fn reset(&self, acc: &mut Self::Acc) {
        acc.total = T::default();
        acc.items = acc.inexact.then(Default::default);
    }
    type Out = T;
    #[inline(always)]
    fn add(&self, _: &Cx<M, B>, acc: &mut Total<T>, s: u32, _: &K, t: &T) {
        if Total::<T>::exact() { acc.total = acc.total + *t; return; }
        if let Some(items) = &mut acc.items { return items.set(s, Some(*t)); }
        let next = acc.total + *t;
        // Two floats' rounding error is zero exactly when both hold (the
        // larger one's test decides).
        if !(next - *t == acc.total && next - acc.total == *t) { acc.inexact = true; }
        acc.total = next;
    }
    #[inline(always)]
    fn sub(&self, _: &Cx<M, B>, acc: &mut Total<T>, s: u32, _: &K, t: &T) {
        if Total::<T>::exact() { acc.total = acc.total - *t; return; }
        if let Some(items) = &mut acc.items { return items.set(s, None); }
        let next = acc.total - *t;
        if !(next + *t == acc.total && acc.total - next == *t) { acc.inexact = true; }
        acc.total = next;
    }
    #[inline(always)]
    fn flush(&self, acc: &mut Total<T>) { if !Total::<T>::exact() && let Some(items) = &mut acc.items { items.finish(&|a: &T, b: &T| *a + *b); } }
    #[inline(always)]
    fn restart(&self, acc: &Total<T>) -> bool { !Total::<T>::exact() && acc.inexact && acc.items.is_none() }
    #[inline(always)]
    fn out(&self, acc: &Total<T>) -> T { if Total::<T>::exact() { return acc.total; } match &acc.items { Some(items) => items.root().copied().unwrap_or_default(), None => acc.total } }
}

/// `count`, `any` and `all`: the items `p` holds for (for `all`: fails
/// for) counted, shown by `Sh`.
pub struct CountA<P, Sh>(P, PhantomData<fn() -> Sh>);
impl<P, Sh> CountA<P, Sh> { pub(crate) fn new(p: P) -> Self { CountA(p, PhantomData) } }
impl<M: Mode, B: Brand, K, T, P: Fn(&Cx<M, B>, &K, &T) -> bool, Sh: Show> Agg<M, B, K, T> for CountA<P, Sh> {
    type Acc = usize;
    fn fresh(&mut self) -> usize { 0 }
    fn reset(&self, acc: &mut usize) { *acc = 0 }
    type Out = Sh::Out;
    #[inline(always)]
    fn add(&self, cx: &Cx<M, B>, acc: &mut usize, _: u32, k: &K, t: &T) { *acc += ((self.0)(cx, k, t) != Sh::ALL) as usize }
    #[inline(always)]
    fn sub(&self, cx: &Cx<M, B>, acc: &mut usize, _: u32, k: &K, t: &T) { *acc -= ((self.0)(cx, k, t) != Sh::ALL) as usize }
    #[inline(always)]
    fn out(&self, acc: &usize) -> Sh::Out { Sh::show(*acc) }
}

/// How a count is shown.
pub trait Show { type Out: PartialEq; const ALL: bool; fn show(n: usize) -> Self::Out; }
/// As a number.
pub struct AsCount;
impl Show for AsCount { type Out = usize; const ALL: bool = false; fn show(n: usize) -> usize { n } }
/// Some item passes.
pub struct AsAny;
impl Show for AsAny { type Out = bool; const ALL: bool = false; fn show(n: usize) -> bool { n > 0 } }
/// No item fails.
pub struct AsAll;
impl Show for AsAll { type Out = bool; const ALL: bool = true; fn show(n: usize) -> bool { n == 0 } }

/// The extremes: the items in order, with their keys (a tie goes to the
/// first key for `min`, the last for `max`, as `Iterator`'s).
pub struct ExtremeA<const MAX: bool>;
impl<M: Mode, B: Brand, K: Ord + Clone, T: Ord + Clone, const MAX: bool> Agg<M, B, K, T> for ExtremeA<MAX> {
    type Acc = BTreeSet<(T, K)>;
    fn fresh(&mut self) -> Self::Acc { Default::default() }
    fn reset(&self, acc: &mut Self::Acc) { *acc = Default::default() }
    type Out = Option<(K, T)>;
    fn add(&self, _: &Cx<M, B>, acc: &mut Self::Acc, _: u32, k: &K, t: &T) { acc.insert((t.clone(), k.clone())); }
    fn sub(&self, _: &Cx<M, B>, acc: &mut Self::Acc, _: u32, k: &K, t: &T) { acc.remove(&(t.clone(), k.clone())); }
    fn out(&self, acc: &Self::Acc) -> Self::Out {
        let e = if MAX { acc.last() } else { acc.first() };
        e.map(|(t, k)| (k.clone(), t.clone()))
    }
}

/// An order: what an ordered sink keeps its items in, sorted.
pub trait SortKey<M: Mode, B: Brand, K, I> {
    /// The items (each with its key and what the stages after the sort
    /// gave), in order.
    type Map<T>: Seq<K, T>;
    /// Empty (made once, when the sink is).
    fn map<T>(&mut self) -> Self::Map<T>;
    fn insert<T>(&self, cx: &Cx<M, B>, map: &mut Self::Map<T>, k: &K, i: &I, t: T);
    fn remove<T>(&self, cx: &Cx<M, B>, map: &mut Self::Map<T>, k: &K, i: &I);
    fn clear<T>(map: &mut Self::Map<T>);
}

/// The map of an order by a sort key per item (ties by key).
type KeyMap<X, K, T> = BTreeMap<(X, K), T>;

/// `sort_by_key(f)`: `f`'s key.
pub struct KeyFn<F, X>(F, PhantomData<fn() -> X>);
impl<M: Mode, B: Brand, K: Ord + Clone, I, X: Ord, F: Fn(&Cx<M, B>, &K, &I) -> X> SortKey<M, B, K, I> for KeyFn<F, X> {
    type Map<T> = KeyMap<X, K, T>;
    fn map<T>(&mut self) -> Self::Map<T> { BTreeMap::new() }
    #[inline(always)]
    fn insert<T>(&self, cx: &Cx<M, B>, map: &mut Self::Map<T>, k: &K, i: &I, t: T) { map.insert(((self.0)(cx, k, i), k.clone()), t); }
    #[inline(always)]
    fn remove<T>(&self, cx: &Cx<M, B>, map: &mut Self::Map<T>, k: &K, i: &I) { map.remove(&((self.0)(cx, k, i), k.clone())); }
    fn clear<T>(map: &mut Self::Map<T>) { map.clear() }
}

/// The keys' order: no sort key (ties by key are the order).
pub struct KeyOrder;
impl<M: Mode, B: Brand, K: Ord + Clone, I> SortKey<M, B, K, I> for KeyOrder {
    type Map<T> = KeyMap<(), K, T>;
    fn map<T>(&mut self) -> Self::Map<T> { BTreeMap::new() }
    #[inline(always)]
    fn insert<T>(&self, _: &Cx<M, B>, map: &mut Self::Map<T>, k: &K, _: &I, t: T) { map.insert(((), k.clone()), t); }
    #[inline(always)]
    fn remove<T>(&self, _: &Cx<M, B>, map: &mut Self::Map<T>, k: &K, _: &I) { map.remove(&((), k.clone())); }
    fn clear<T>(map: &mut Self::Map<T>) { map.clear() }
}

/// `sort_by(compare)`: the items compared by `compare`, ties by key. The
/// comparator moves into the sink's map when the sink is made.
pub struct CmpFn<C>(Option<C>);
impl<M: Mode, B: Brand, K: Ord + Clone, I: Clone, C: Fn(&I, &I) -> Ordering> SortKey<M, B, K, I> for CmpFn<C> {
    type Map<T> = SortedBy<I, K, C, T>;
    fn map<T>(&mut self) -> Self::Map<T> { SortedBy::new(self.0.take().expect("a sink's map is made once")) }
    fn insert<T>(&self, _: &Cx<M, B>, map: &mut Self::Map<T>, k: &K, i: &I, t: T) { map.insert(i.clone(), k.clone(), t) }
    fn remove<T>(&self, _: &Cx<M, B>, map: &mut Self::Map<T>, k: &K, i: &I) { map.remove(i.clone(), k.clone()); }
    fn clear<T>(map: &mut Self::Map<T>) { map.clear() }
}

/// The items in an order: sorted by `f` (ties by key), then through the
/// stages after the sort, `t`; then a pick of them.
pub struct OrderA<F, T, P> { f: F, t: T, pick: P }
/// What it keeps: the items, in order. Where a filter follows `skip` or
/// `take`, which count the items it leaves out too, those stay in the order,
/// each with the number of the filter it failed (`WithFailed`: from the
/// first such filter's number on).
pub enum Kept<A, C> { Items(A), WithFailed(u32, C) }
impl<M: Mode, B: Brand, K: Ord + Clone, I, F: SortKey<M, B, K, I>, T: Stage<M, B, K, I>, P: Pick<K, T::Out>> Agg<M, B, K, I> for OrderA<F, T, P> where T::Out: Clone {
    // (The sinks' bounds speak of the first map alone: the second holds the
    // same and a number, so it may be sent wherever that one may.)
    type Acc = Kept<F::Map<T::Out>, F::Map<Result<T::Out, u32>>>;
    type Out = P::Out;
    fn fresh(&mut self) -> Self::Acc {
        if T::FILTERS > 0 && let Some((_, n)) = self.pick.window().first_cut() { return Kept::WithFailed(n, self.f.map()); }
        Kept::Items(self.f.map())
    }
    fn reset(&self, acc: &mut Self::Acc) { match acc { Kept::Items(map) => F::clear(map), Kept::WithFailed(_, map) => if T::FILTERS > 0 { F::clear(map) } } }
    fn add(&self, cx: &Cx<M, B>, acc: &mut Self::Acc, _: u32, k: &K, i: &I) {
        match acc {
            Kept::Items(map) => { let _ = self.t.apply(cx, k, i, |t| self.f.insert(cx, map, k, i, t.clone())); }
            Kept::WithFailed(from, map) => if T::FILTERS > 0 {
                let t = self.t.apply(cx, k, i, |t| t.clone());
                if !matches!(t, Err(n) if n < *from) { self.f.insert(cx, map, k, i, t); }
            }
        }
    }
    fn sub(&self, cx: &Cx<M, B>, acc: &mut Self::Acc, _: u32, k: &K, i: &I) {
        match acc {
            Kept::Items(map) => { let _ = self.t.apply(cx, k, i, |_| self.f.remove(cx, map, k, i)); }
            Kept::WithFailed(from, map) => if T::FILTERS > 0 {
                if !matches!(self.t.apply(cx, k, i, |_| ()), Err(n) if n < *from) { self.f.remove(cx, map, k, i); }
            }
        }
    }
    fn out(&self, acc: &Self::Acc) -> P::Out {
        match acc {
            Kept::Items(map) => self.pick.pick(map),
            Kept::WithFailed(_, map) => if T::FILTERS > 0 { self.pick.of(self.pick.window().filtered(map)) } else { unreachable!() }
        }
    }
}

/// The items of an order, front to back: what a pick reads.
pub trait Seq<K, T> {
    fn len(&self) -> usize;
    fn items<'a>(&'a self) -> impl DoubleEndedIterator<Item = (&'a K, &'a T)> where K: 'a, T: 'a;
}
impl<X, K, T> Seq<K, T> for BTreeMap<(X, K), T> {
    fn len(&self) -> usize { BTreeMap::len(self) }
    fn items<'a>(&'a self) -> impl DoubleEndedIterator<Item = (&'a K, &'a T)> where K: 'a, T: 'a { self.iter().map(|((_, k), t)| (k, t)) }
}
impl<I, K: Ord, C: Fn(&I, &I) -> Ordering, T> Seq<K, T> for SortedBy<I, K, C, T> {
    fn len(&self) -> usize { SortedBy::len(self) }
    fn items<'a>(&'a self) -> impl DoubleEndedIterator<Item = (&'a K, &'a T)> where K: 'a, T: 'a { SortedBy::items(self) }
}

/// What an ordered sink shows of the window.
pub trait Pick<K, T> {
    /// What it shows.
    type Out: PartialEq;
    fn window(&self) -> &Window;
    /// Reads it off the window's items.
    fn of<'a>(&self, items: impl Iterator<Item = (&'a K, &'a T)>) -> Self::Out where K: 'a, T: 'a;
    /// Reads it off the ordered items.
    fn pick(&self, acc: &impl Seq<K, T>) -> Self::Out { self.of(self.window().items(acc)) }
}

/// A window of an order: the steps (`skip`, `take`, `rev`) in turn, each
/// of what the ones before it leave, as `Iterator`'s. A filter after one
/// that leaves items out is a step too (`Cut`): of the entries, those that
/// failed filter `n` are out from there on.
#[derive(Clone, Default)]
pub struct Window(Box<[Step]>);
#[derive(Clone, Copy)]
enum Step { Skip(usize), Take(usize), Rev, Cut(u32) }

impl Window {
    fn edit(&mut self, f: impl FnOnce(&mut Vec<Step>)) { let mut steps = core::mem::take(&mut self.0).into_vec(); f(&mut steps); self.0 = steps.into(); }
    /// Filter `n` comes next.
    fn filter(&mut self, n: u32) { if self.0.iter().any(|s| !matches!(s, Step::Rev)) { self.edit(|w| w.push(Step::Cut(n))); } }
    /// Turned around. Before the filters at its end, which say the same of
    /// any order: it can then be read from its other end, not gathered.
    fn rev(&mut self) {
        let at = self.0.iter().rposition(|s| !matches!(s, Step::Cut(_))).map_or(0, |i| i + 1);
        self.edit(|w| if matches!(w[..at].last(), Some(Step::Rev)) { w.remove(at - 1); } else { w.insert(at, Step::Rev) });
    }
    /// The first `Cut`: where, and the number of its filter.
    fn first_cut(&self) -> Option<(usize, u32)> { self.0.iter().enumerate().find_map(|(i, s)| if let Step::Cut(n) = *s { Some((i, n)) } else { None }) }
    /// What the window is of an order of `len` items: how many are before
    /// it, how many in it, and whether it is read from its end.
    fn place(&self, len: usize) -> (usize, usize, bool) {
        let (mut a, mut n, mut rev) = (0, len, false);
        for step in &self.0 {
            match *step {
                Step::Skip(k) => { let k = k.min(n); n -= k; if !rev { a += k } }
                Step::Take(k) => { let k = k.min(n); if rev { a += n - k } n = k; }
                Step::Rev => rev = !rev,
                // The steps before the first one: see `filtered`.
                Step::Cut(_) => break,
            }
        }
        (a, n, rev)
    }
    /// The window's `i`th item, stepped to from the nearer end.
    fn nth<'a, K, T>(&self, acc: &'a impl Seq<K, T>, i: usize) -> Option<(&'a K, &'a T)> {
        let (a, n, rev) = self.place(acc.len());
        if i >= n { return None; }
        let at = if rev { a + n - 1 - i } else { a + i };
        let after = acc.len() - 1 - at;
        if at <= after { acc.items().nth(at) } else { acc.items().rev().nth(after) }
    }
    /// The way to the window's items: from the front or not, how many to
    /// pass, how many to take; and whether the window is read from its end.
    /// (Those met the other way are to be turned around: only where the way
    /// itself is so much shorter.)
    #[inline(always)]
    fn way(&self, len: usize) -> (bool, usize, usize, bool) {
        let (a, n, rev) = self.place(len);
        let after = len - a - n;
        let front = if rev { after > a + n } else { a <= after + n };
        (front, if front { a } else { after }, n, rev)
    }
    /// The window's items, in its order.
    fn items<'a, K: 'a, T: 'a>(&self, acc: &'a impl Seq<K, T>) -> impl Iterator<Item = (&'a K, &'a T)> + 'a {
        let (front, pass, n, rev) = self.way(acc.len());
        let turned = (front == rev).then(|| {
            let v: Vec<_> = if front { acc.items().skip(pass).take(n).collect() } else { acc.items().rev().skip(pass).take(n).collect() };
            v.into_iter().rev()
        });
        let fwd = (front && !rev).then(|| acc.items().skip(pass).take(n));
        let back = (!front && rev).then(|| acc.items().rev().skip(pass).take(n));
        turned.into_iter().flatten().chain(fwd.into_iter().flatten()).chain(back.into_iter().flatten())
    }
    /// The same of a window with filters in it: the steps in turn, only as
    /// far as they are asked for (a `rev` in the middle gathers what comes to
    /// it first).
    fn filtered<'a, K: 'a, T: 'a>(&self, acc: &'a impl Seq<K, Result<T, u32>>) -> impl Iterator<Item = (&'a K, &'a T)> {
        let (front, pass, n, rev) = self.way(acc.len());
        let mut items: Box<dyn Iterator<Item = (&'a K, &'a Result<T, u32>)> + 'a> = if front { Box::new(acc.items().skip(pass).take(n)) } else { Box::new(acc.items().rev().skip(pass).take(n)) };
        let cut = self.first_cut().map_or(self.0.len(), |c| c.0);
        for step in (front == rev).then_some(&Step::Rev).into_iter().chain(&self.0[cut..]) {
            items = match *step {
                Step::Skip(k) => Box::new(items.skip(k)),
                Step::Take(k) => Box::new(items.take(k)),
                Step::Rev => Box::new(items.collect::<Vec<_>>().into_iter().rev()),
                Step::Cut(n) => Box::new(items.filter(move |(_, t)| !matches!(t, Err(failed) if *failed == n))),
            };
        }
        items.filter_map(|(k, t)| t.as_ref().ok().map(|t| (k, t)))
    }
}

/// `nth(i)` (`first` is `nth(0)`).
pub struct Nth(Window, usize);
impl<K: Clone + PartialEq, T: Clone + PartialEq> Pick<K, T> for Nth {
    type Out = Option<(K, T)>;
    fn window(&self) -> &Window { &self.0 }
    fn of<'a>(&self, mut items: impl Iterator<Item = (&'a K, &'a T)>) -> Self::Out where K: 'a, T: 'a { items.nth(self.1).map(|(k, t)| (k.clone(), t.clone())) }
    fn pick(&self, acc: &impl Seq<K, T>) -> Self::Out { self.0.nth(acc, self.1).map(|(k, t)| (k.clone(), t.clone())) }
}

/// `collect`: the window's items.
pub struct All(Window);
impl<K: Clone + PartialEq, T: Clone + PartialEq> Pick<K, T> for All {
    type Out = Vec<(K, T)>;
    fn window(&self) -> &Window { &self.0 }
    fn of<'a>(&self, items: impl Iterator<Item = (&'a K, &'a T)>) -> Self::Out where K: 'a, T: 'a { items.map(|(k, t)| (k.clone(), t.clone())).collect() }
}

/// `position_of(key)`: where the key's item is in the window.
pub struct Position<K>(Window, K);
impl<K: PartialEq, T> Pick<K, T> for Position<K> {
    type Out = Option<usize>;
    fn window(&self) -> &Window { &self.0 }
    fn of<'a>(&self, mut items: impl Iterator<Item = (&'a K, &'a T)>) -> Self::Out where K: 'a, T: 'a { items.position(|(k, _)| *k == self.1) }
}

/// `fold`, `reduce`, `product`: the items combined by `op`, kept as a
/// segment tree over the source's slots (O(log n) a change; `op` needs no
/// inverse). Shown from the identity (`fold`) or as an `Option` (`reduce`).
pub struct FoldA<F, T> { op: F, identity: T }
impl<F, T> FoldA<F, T> { pub(crate) fn new(op: F, identity: T) -> Self { FoldA { op, identity } } }
/// `reduce`: as `fold`, `None` for no items.
pub struct ReduceA<F>(pub(crate) F);

use crate::batch_tree::BatchTree;

impl<M: Mode, B: Brand, K, T: Clone + PartialEq, F: Fn(&T, &T) -> T> Agg<M, B, K, T> for FoldA<F, T> {
    type Acc = BatchTree<T>;
    fn fresh(&mut self) -> Self::Acc { Default::default() }
    fn reset(&self, acc: &mut Self::Acc) { *acc = Default::default() }
    type Out = T;
    fn add(&self, _: &Cx<M, B>, acc: &mut BatchTree<T>, s: u32, _: &K, t: &T) { acc.set(s, Some(t.clone())) }
    fn sub(&self, _: &Cx<M, B>, acc: &mut BatchTree<T>, s: u32, _: &K, _: &T) { acc.set(s, None) }
    fn slot_writer(&self) -> Option<fn(&mut Self::Acc, u32, Option<&T>)> { Some(BatchTree::replace) }
    fn flush(&self, acc: &mut BatchTree<T>) { acc.finish(&self.op) }
    fn out(&self, acc: &BatchTree<T>) -> T { acc.root().unwrap_or(&self.identity).clone() }
}

impl<M: Mode, B: Brand, K, T: Clone + PartialEq, F: Fn(&T, &T) -> T> Agg<M, B, K, T> for ReduceA<F> {
    type Acc = BatchTree<T>;
    fn fresh(&mut self) -> Self::Acc { Default::default() }
    fn reset(&self, acc: &mut Self::Acc) { *acc = Default::default() }
    type Out = Option<T>;
    fn add(&self, _: &Cx<M, B>, acc: &mut BatchTree<T>, s: u32, _: &K, t: &T) { acc.set(s, Some(t.clone())) }
    fn sub(&self, _: &Cx<M, B>, acc: &mut BatchTree<T>, s: u32, _: &K, _: &T) { acc.set(s, None) }
    fn slot_writer(&self) -> Option<fn(&mut Self::Acc, u32, Option<&T>)> { Some(BatchTree::replace) }
    fn flush(&self, acc: &mut BatchTree<T>) { acc.finish(&self.0) }
    fn out(&self, acc: &BatchTree<T>) -> Option<T> { acc.root().cloned() }
}

/// A sink's column: the chain's source and stages, its fold, the value it
/// shows, and the entries changed since it ran (each once, with its value
/// before; `noted` marks them). `around` is what its closures run within.
struct FoldCol<K, V, S, A, C, O, W, const FROM: bool> { src: u32, from: Id, stage: S, agg: A, around: W, acc: UnsafeCell<C>, out: Chunks<MaybeUninit<O>>, deltas: UnsafeCell<Vec<(u32, Option<V>)>>, noted: UnsafeCell<Plane>, pulling: core::cell::Cell<bool>, _k: PhantomData<fn() -> K> }

impl<K, V: Clone, S, A, C, O: PartialEq, W, const FROM: bool> FoldCol<K, V, S, A, C, O, W, FROM> {
    /// `run`, within what is around its closures.
    fn fold<M: Mode, B: Brand>(&self, cx: &Cx<M, B>, had: bool, full: bool) -> bool where S: Stage<M, B, K, V>, A: Agg<M, B, K, S::Out, Acc = C, Out = O> {
        let me = fam_of(cx.gr().running) as usize;
        // Over a projection: its producer first (its writes are noted here).
        // (A constant: a plain collection's sinks have no test.)
        if FROM { self.pulling.set(true); produce(cx, self.from); self.pulling.set(false); }
        let col = cx.keyed_ref::<K, V>(self.src);
        let deltas = unsafe { &mut *self.deltas.get() };
        let noted = unsafe { &mut *self.noted.get() };
        let acc = unsafe { &mut *self.acc.get() };
        // Clear a single bit directly. For larger batches, clear whole
        // words only if that takes at most one store per changed slot.
        if deltas.len() > 1 && deltas.len() >= noted.words.len() {
            noted.words.fill(0);
        } else {
            for &(s, _) in deltas.iter() { noted.remove(s); }
        }
        // Stages that read untracked may not give for the value before what
        // they gave: all is folded again, as a rule runs whole.
        let whole = !had || full || cx.gr().fams[me].untracks;
        if !whole {
            // Each changed entry's difference: what the stages gave before
            // (the cells they read unchanged), and now.
            for (s, before) in deltas.drain(..) {
                let key = &col.keys[s as usize];
                let writer = self.agg.slot_writer();
                if let Some(before) = before {
                    // Stages such as inspect still observe both sides in order.
                    let _ = self.stage.apply(cx, key, &before, |t| {
                        if writer.is_none() { self.agg.sub(cx, acc, s, key, t); }
                    });
                }
                let present = cx.gr().fams[self.src as usize].marks.get(PRESENT, s);
                // SAFETY: a present slot has an initialized value.
                let added = present && self.stage.apply(cx, key, unsafe { col.vals[s as usize].assume_init_ref() }, |t| {
                    if let Some(write) = writer { write(acc, s, Some(t)); }
                    else { self.agg.add(cx, acc, s, key, t); }
                }).is_ok();
                if !added && let Some(write) = writer { write(acc, s, None); }
            }
        }
        if whole || self.agg.restart(acc) || cx.gr().fams[me].untracks {
            deltas.clear();
            self.agg.reset(acc);
            let present = cx.g().fams[self.src as usize].marks.plane(PRESENT);
            loop {
                for (s, v) in col.vals.iter().enumerate() {
                    if present.contains(s as u32) { let key = &col.keys[s]; let _ = self.stage.apply(cx, key, unsafe { v.assume_init_ref() }, |t| self.agg.add(cx, acc, s as u32, key, t)); }
                }
                if !self.agg.restart(acc) { break; }
                self.agg.reset(acc);
            }
        }
        self.agg.flush(acc);
        self.agg.show(cx, acc);
        let out = self.agg.out(acc);
        let slot = unsafe { &mut *self.out.at(0) };
        if had {
            let old = unsafe { slot.assume_init_mut() };
            if *old == out { return false; }
            *old = out;
        } else { slot.write(out); }
        true
    }
}

impl<M: Mode, B: Brand, K, V: Clone, S: Stage<M, B, K, V>, A: Agg<M, B, K, S::Out>, const FROM: bool> Ops<M, B> for FoldCol<K, V, S, A, A::Acc, A::Out, B::Around, FROM> {
    fn vals(&self) -> *const () { &self.out as *const _ as *const () }
    fn run(&self, cx: &Cx<M, B>, _: u32, _: (usize, usize), had: bool, full: bool) -> bool {
        B::rule(&self.around, cx, || self.fold(cx, had, full))
    }
    fn release(&mut self, present: &Plane, _: &Plane) {
        if present.contains(0) { unsafe { (*self.out.at(0)).assume_init_drop() } }
    }
    fn clear(&mut self, present: &Plane, dead: &Plane) {
        <Self as Ops<M, B>>::release(self, present, dead);
        self.deltas.get_mut().clear();
        *self.noted.get_mut() = Plane::default();
        self.agg.reset(self.acc.get_mut());
    }
    fn owes(&self, s: u32) -> bool { unsafe { &*self.noted.get() }.contains(s) }
    fn pulling(&self) -> bool { self.pulling.get() }
    fn note(&self, s: u32, old: Option<*const ()>) {
        // Record each slot once. Difference-based aggregates and stage
        // callbacks need its first value, a plain tree overwrite does not.
        if unsafe { &*self.noted.get() }.contains(s) { return; }
        // Cloned before the entry is noted: a clone that panics leaves it
        // to be noted by its next write.
        // SAFETY: `old` points to the entry's value, a `V`, before it changes.
        let old = if !self.stage.visits_previous() && self.agg.slot_writer().is_some() {
            None
        } else { old.map(|p| unsafe { (*(p as *const V)).clone() }) };
        unsafe { (*self.noted.get()).insert(s); (*self.deltas.get()).push((s, old)) };
    }
}

/// A sink over a projection brings its producer up to date: out of line,
/// off a plain collection's path.
#[cold]
#[inline(never)]
pub(crate) fn produce<M: Mode, B: Brand>(cx: &Cx<M, B>, p: Id) { cx.fetch(p) }

impl<K, V, S, B: Brand, M: Mode> Chain<K, V, S, B, M> {
    /// A map's chain: its members' values as a collection, made now.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub(crate) fn make(&mut self, cx: &mut Cx<M, B>) {
        let Some(mapped) = self.mapped.take() else { return };
        let p = mapped(cx, Keyed { id: self.c.id, stamp: self.c.stamp, _t: PhantomData });
        (self.c, self.from) = (Keyed { id: p.id, stamp: p.stamp, _t: PhantomData }, project::producer(fam_of(p.id)));
    }
}

impl<K: Ord + Clone, V, S, B: Brand, M: Mode> Chain<K, V, S, B, M> where S: Stage<M, B, K, V> {
    /// Each item mapped by `f(cx, key, item)`.
    pub fn map<W, F: Fn(&Cx<M, B>, &K, &S::Out) -> W>(self, f: F) -> Chain<K, V, MapS<S, F, W>, B, M> { Chain { c: self.c, from: self.from, mapped: self.mapped, s: MapS(self.s, f, PhantomData) } }
    /// The items `keep` holds for.
    pub fn filter<F: Fn(&Cx<M, B>, &K, &S::Out) -> bool>(self, keep: F) -> Chain<K, V, FilterS<S, F>, B, M> { Chain { c: self.c, from: self.from, mapped: self.mapped, s: FilterS(self.s, keep) } }
    /// Each item mapped by `f`, those it gives `None` left out.
    pub fn filter_map<W, F: Fn(&Cx<M, B>, &K, &S::Out) -> Option<W>>(self, f: F) -> Chain<K, V, FilterMapS<S, F, W>, B, M> { Chain { c: self.c, from: self.from, mapped: self.mapped, s: FilterMapS(self.s, f, PhantomData) } }
    /// `f` called on each item as it passes (when the sink folds it).
    pub fn inspect<F: Fn(&Cx<M, B>, &K, &S::Out)>(self, f: F) -> Chain<K, V, InspectS<S, F>, B, M> { Chain { c: self.c, from: self.from, mapped: self.mapped, s: InspectS(self.s, f) } }
}

impl<K: Ord + Clone, V: Clone, S, B: Brand, M: Mode> Chain<K, V, S, B, M> where S: Stage<M, B, K, V> {
    /// Any order will do (a bag): its `collect` is a `Vec` (in the keys'
    /// order, one of them).
    pub fn unordered(self) -> Bag<K, V, S, B, M> { Bag(self) }

    /// The sink folding the items by `agg`: a cell.
    /// (The public sinks bound what the caller hands in: the stages, the
    /// items, the closures. The column holds only those.)
    #[cfg_attr(feature = "diagnostics", track_caller)]
    fn sink<A: Agg<M, B, K, S::Out>>(mut self, cx: &mut Cx<M, B>, agg: A) -> Derived<A::Out, B> {
        self.make(cx);
        cx.before_write();
        cx.check_at(self.c.stamp, self.c.id);
        let src = fam_of(self.c.id);
        let col: Box<dyn Ops<M, B> + '_> = if self.from == NONE { Box::new(Self::fold_col::<A, false>(src, self.from, self.s, agg)) } else { Box::new(Self::fold_col::<A, true>(src, self.from, self.s, agg)) };
        let f = cx.new_fam(Kind::Sum, col);
        let g = cx.g.get_mut();
        g.fams[f as usize].slot();
        g.fams[f as usize].marks.set(DIRTY, 0);
        g.fams[src as usize].notify.push(id(f, 0));
        cx.fam_over(f, &[src]);
        Derived::at(id(f, 0), cx)
    }

    /// The same, folding into a collection: a projection. `agg` makes the
    /// fold, given the collection to write.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub(crate) fn sink_into<G: Ord + Clone, O, A: Agg<M, B, K, S::Out, Out = ()>>(mut self, cx: &mut Cx<M, B>, agg: impl FnOnce(u32) -> A) -> Projection<G, O, B> {
        self.make(cx);
        cx.check_at(self.c.stamp, self.c.id);
        let src = fam_of(self.c.id);
        let (from, stage) = (self.from, self.s);
        let p = if from == NONE { cx.new_projection(Sorted::new(), Kind::Sum, |out| Self::fold_col::<A, false>(src, from, stage, agg(out))) } else { cx.new_projection(Sorted::new(), Kind::Sum, |out| Self::fold_col::<A, true>(src, from, stage, agg(out))) };
        let made = project::producer(fam_of(p.id));
        cx.g.get_mut().fams[src as usize].notify.push(made);
        cx.fam_over(fam_of(made), &[src]);
        p
    }

    fn fold_col<A: Agg<M, B, K, S::Out>, const FROM: bool>(src: u32, from: Id, stage: S, mut agg: A) -> FoldCol<K, V, S, A, A::Acc, A::Out, B::Around, FROM> {
        let col = FoldCol { src, from, stage, around: B::Around::here(), acc: UnsafeCell::new(agg.fresh()), agg, out: Chunks::new(), deltas: UnsafeCell::new(Vec::new()), noted: UnsafeCell::new(Plane::default()), pulling: Default::default(), _k: PhantomData };
        col.out.push(MaybeUninit::uninit());
        col
    }

    /// The items by group: `by(cx, key, item)` says which, and what follows
    /// (`sum`, `count`, `max`, `collect`, …) is kept for each. A write to an
    /// entry changes its group alone, or the two it moves between.
    ///
    /// ```
    /// craft_planes::root(|cx| {
    ///     let tasks = cx.keyed::<u32, (&str, u32)>();
    ///     cx.insert(tasks, 1, ("Ana", 3));
    ///     cx.insert(tasks, 2, ("Bo", 5));
    ///     cx.insert(tasks, 3, ("Ana", 4));
    ///     let hours = tasks.incremental_iter()
    ///         .group_by(|_, _, task| task.0)
    ///         .collect(cx);
    ///     assert_eq!(cx.get(hours, &"Ana").unwrap().len(), 2);
    ///     let busy = tasks.incremental_iter().group_by(|_, _, task| task.0).count(cx);
    ///     cx.insert(tasks, 3, ("Bo", 4));
    ///     assert_eq!((cx.get(busy, &"Ana"), cx.get(busy, &"Bo")), (Some(&1), Some(&2)));
    /// });
    /// ```
    pub fn group_by<G: Ord + Clone, F: Fn(&Cx<M, B>, &K, &S::Out) -> G>(self, by: F) -> Groups<K, V, S, F, B, M> { Groups { chain: self, by } }

    /// Fold a shared pipeline into one reactive value. Every changed
    /// contribution goes to all reducers before the result is published.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn fold_with<R>(self, cx: &mut Cx<M, B>, reducer: R) -> Derived<R::State, B>
    where
        R: reducers::Retract<Item = S::Out> + Holds<M> + Outlives<B>,
        R::State: Copy + PartialEq + Shares<M> + Outlives<B>,
        S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B>,
    {
        self.sink(cx, reducers::Sink(reducer))
    }

    /// The sum of the items, kept by differences: O(1) a change while each
    /// can be undone exactly, as with integers. Floats are summed in a tree
    /// (O(log n) a change), so a NaN, an infinity or a huge value leaves no
    /// trace once its entry is gone.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn sum(self, cx: &mut Cx<M, B>) -> Derived<S::Out, B> where S::Out: Copy + Default + PartialEq + Add<Output = S::Out> + Sub<Output = S::Out> + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.sink(cx, SumA) }

    /// How many items there are.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn count(self, cx: &mut Cx<M, B>) -> Derived<usize, B> where S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> {
        self.sink(cx, CountA::<_, AsCount>(|_: &Cx<M, B>, _: &K, _: &S::Out| true, PhantomData))
    }

    /// Whether `p` holds for some item.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn any<P: Fn(&Cx<M, B>, &K, &S::Out) -> bool + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, p: P) -> Derived<bool, B> where S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> {
        self.sink(cx, CountA::<_, AsAny>(p, PhantomData))
    }

    /// Whether `p` holds for every item.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn all<P: Fn(&Cx<M, B>, &K, &S::Out) -> bool + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, p: P) -> Derived<bool, B> where S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> {
        self.sink(cx, CountA::<_, AsAll>(p, PhantomData))
    }

    /// The items combined by `op` from `identity`, kept as a segment tree
    /// over the entries (O(log n) a change; `op` needs no inverse). `op`
    /// should be associative and commutative, `identity` its identity, for
    /// the result to be the same whatever order entries come in (it is not
    /// always [`Cx::iter`]'s).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn fold<F: Fn(&S::Out, &S::Out) -> S::Out + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, identity: S::Out, op: F) -> Derived<S::Out, B> where S::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.sink(cx, FoldA { op, identity }) }

    /// The items combined by `op`, `None` when there are none (see
    /// [`fold`](Self::fold)).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn reduce<F: Fn(&S::Out, &S::Out) -> S::Out + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, op: F) -> Derived<Option<S::Out>, B> where S::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.sink(cx, ReduceA(op)) }

    /// The items multiplied, as `Iterator::product` (a fold: a zero has no
    /// inverse to divide by).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn product(self, cx: &mut Cx<M, B>) -> Derived<S::Out, B> where S::Out: core::iter::Product + Clone + PartialEq + Shares<M> + Outlives<B>, for<'a> &'a S::Out: Mul<&'a S::Out, Output = S::Out>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> {
        let one = <S::Out as core::iter::Product>::product(core::iter::empty());
        self.sink(cx, FoldA { op: |a: &S::Out, b: &S::Out| a * b, identity: one })
    }

    /// The largest item and its key (of equal ones, the last key's).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn max(self, cx: &mut Cx<M, B>) -> Derived<Option<(K, S::Out)>, B> where S::Out: Ord + Clone + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.sink(cx, ExtremeA::<true>) }

    /// The smallest item and its key (of equal ones, the first key's).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn min(self, cx: &mut Cx<M, B>) -> Derived<Option<(K, S::Out)>, B> where S::Out: Ord + Clone + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.sink(cx, ExtremeA::<false>) }

    /// The items ordered by `f(cx, key, item)`, ties by key.
    pub fn sort_by_key<X: Ord, F: Fn(&Cx<M, B>, &K, &S::Out) -> X>(self, f: F) -> Ordered<K, V, S, KeyFn<F, X>, Same, B, M> { Ordered { chain: self, f: KeyFn(f, PhantomData), t: Same, w: Window::default() } }

    /// The items ordered by `compare`, ties by key.
    pub fn sort_by<C: Fn(&S::Out, &S::Out) -> Ordering>(self, compare: C) -> Ordered<K, V, S, CmpFn<C>, Same, B, M> where S::Out: Clone { Ordered { chain: self, f: CmpFn(Some(compare)), t: Same, w: Window::default() } }

    /// In the keys' order (see [`Ordered`]).
    fn by_key(self) -> ByKey<K, V, S, B, M> { Ordered { chain: self, f: KeyOrder, t: Same, w: Window::default() } }
    /// The item of the lowest key.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn first(self, cx: &mut Cx<M, B>) -> Derived<Option<(K, S::Out)>, B> where S::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.by_key().nth_in(cx, 0) }
    /// The item of the highest key.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn last(self, cx: &mut Cx<M, B>) -> Derived<Option<(K, S::Out)>, B> where S::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.by_key().last_in(cx) }
    /// The `i`th item in key order.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn nth(self, cx: &mut Cx<M, B>, i: usize) -> Derived<Option<(K, S::Out)>, B> where S::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.by_key().nth_in(cx, i) }
    /// The first `n` items in key order.
    pub fn take(self, n: usize) -> ByKey<K, V, S, B, M> { self.by_key().take(n) }
    /// The items after the first `n`, in key order.
    pub fn skip(self, n: usize) -> ByKey<K, V, S, B, M> { self.by_key().skip(n) }
    /// In the keys' order turned around.
    pub fn rev(self) -> ByKey<K, V, S, B, M> { self.by_key().rev() }
    /// Where `key`'s item is in key order (if it passes the stages).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn position_of(self, cx: &mut Cx<M, B>, key: K) -> Derived<Option<usize>, B> where S: Holds<M> + Outlives<B>, S::Out: Clone, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.by_key().position_in(cx, key) }
}

/// A chain in key order.
pub type ByKey<K, V, S, B, M> = Ordered<K, V, S, KeyOrder, Same, B, M>;

/// A chain in an order (by `f`'s key, the stages `t` after it), and a
/// window of it.
///
/// `skip`, `take`, `rev`, `filter` and the others mean what they do of an
/// `Iterator`, each of what the ones before it leave: `take(3).filter(p)` is
/// those of the first three that `p` holds for, `filter(p).take(3)` the
/// first three that it holds for. One thing differs: a closure is called for
/// the entries outside the window as well, when they change, and not when the
/// window moves. What it gives is kept for when they come into it. So one that
/// panics for an entry outside the window panics in the read.
pub struct Ordered<K, V, S, F, T, B: Brand = Dynamic, M: Mode = Local> { chain: Chain<K, V, S, B, M>, f: F, t: T, w: Window }

impl<K: Ord + Clone, V: Clone, S, F, T, B: Brand, M: Mode> Ordered<K, V, S, F, T, B, M> where S: Stage<M, B, K, V>, F: SortKey<M, B, K, S::Out>, T: Stage<M, B, K, S::Out> {
    /// The items after the first `n` of those left by what is before it.
    pub fn skip(mut self, n: usize) -> Self { self.w.edit(|w| w.push(Step::Skip(n))); self }
    /// At most the first `n` items of those left by what is before it.
    pub fn take(mut self, n: usize) -> Self { self.w.edit(|w| w.push(Step::Take(n))); self }
    /// The order turned around.
    pub fn rev(mut self) -> Self { self.w.rev(); self }

    /// Each item mapped by `g(cx, key, item)`, in the same order.
    pub fn map<W, G: Fn(&Cx<M, B>, &K, &T::Out) -> W>(self, g: G) -> Ordered<K, V, S, F, MapS<T, G, W>, B, M> { Ordered { chain: self.chain, f: self.f, t: MapS(self.t, g, PhantomData), w: self.w } }
    /// The items `keep` holds for, in the same order; after `skip` or
    /// `take`, those of the window's (`keep` is asked of the others too, see
    /// [`Ordered`]). Put it first where either will do: what it leaves out
    /// is then not kept.
    ///
    /// ```
    /// craft_planes::root(|cx| {
    ///     let rows = cx.keyed::<u32, u32>();
    ///     for (k, v) in [(1, 8), (2, 5), (3, 6), (4, 7)] { cx.insert(rows, k, v); }
    ///     let sorted = || rows.incremental_iter().sort_by_key(|_, _, v| *v);
    ///     let even_of_two = sorted().take(2).filter(|_, _, v| v % 2 == 0).collect(cx);
    ///     let two_even = sorted().filter(|_, _, v| v % 2 == 0).take(2).collect(cx);
    ///     assert_eq!(cx[even_of_two], [(3, 6)]);
    ///     assert_eq!(cx[two_even], [(3, 6), (1, 8)]);
    /// });
    /// ```
    pub fn filter<G: Fn(&Cx<M, B>, &K, &T::Out) -> bool>(mut self, keep: G) -> Ordered<K, V, S, F, FilterS<T, G>, B, M> { self.w.filter(T::FILTERS); Ordered { chain: self.chain, f: self.f, t: FilterS(self.t, keep), w: self.w } }
    /// Each item mapped by `g`, those it gives `None` left out: as
    /// [`filter`](Self::filter).
    pub fn filter_map<W, G: Fn(&Cx<M, B>, &K, &T::Out) -> Option<W>>(mut self, g: G) -> Ordered<K, V, S, F, FilterMapS<T, G, W>, B, M> { self.w.filter(T::FILTERS); Ordered { chain: self.chain, f: self.f, t: FilterMapS(self.t, g, PhantomData), w: self.w } }
    /// `g` called on each item as it passes.
    pub fn inspect<G: Fn(&Cx<M, B>, &K, &T::Out)>(self, g: G) -> Ordered<K, V, S, F, InspectS<T, G>, B, M> { Ordered { chain: self.chain, f: self.f, t: InspectS(self.t, g), w: self.w } }

    #[cfg_attr(feature = "diagnostics", track_caller)]
    fn pick<P: Pick<K, T::Out>>(self, cx: &mut Cx<M, B>, pick: P) -> Derived<P::Out, B> where T::Out: Clone {
        self.chain.sink(cx, OrderA { f: self.f, t: self.t, pick })
    }

    /// The first item.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn first(self, cx: &mut Cx<M, B>) -> Derived<Option<(K, T::Out)>, B> where T::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, F: Holds<M> + Outlives<B>, T: Holds<M> + Outlives<B>, F::Map<T::Out>: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.nth_in(cx, 0) }
    /// The last item.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn last(self, cx: &mut Cx<M, B>) -> Derived<Option<(K, T::Out)>, B> where T::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, F: Holds<M> + Outlives<B>, T: Holds<M> + Outlives<B>, F::Map<T::Out>: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.last_in(cx) }
    /// The `i`th item.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn nth(self, cx: &mut Cx<M, B>, i: usize) -> Derived<Option<(K, T::Out)>, B> where T::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, F: Holds<M> + Outlives<B>, T: Holds<M> + Outlives<B>, F::Map<T::Out>: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.nth_in(cx, i) }
    /// The window's items, in order.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn collect(self, cx: &mut Cx<M, B>) -> Derived<Vec<(K, T::Out)>, B> where T::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, F: Holds<M> + Outlives<B>, T: Holds<M> + Outlives<B>, F::Map<T::Out>: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.collect_in(cx) }
    /// Where `key`'s item is in the window.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn position_of(self, cx: &mut Cx<M, B>, key: K) -> Derived<Option<usize>, B> where T::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, F: Holds<M> + Outlives<B>, T: Holds<M> + Outlives<B>, F::Map<T::Out>: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.position_in(cx, key) }

    // The same, bounds checked by the caller.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    fn nth_in(self, cx: &mut Cx<M, B>, i: usize) -> Derived<Option<(K, T::Out)>, B> where T::Out: Clone + PartialEq { let w = self.w.clone(); self.pick(cx, Nth(w, i)) }
    #[cfg_attr(feature = "diagnostics", track_caller)]
    fn last_in(self, cx: &mut Cx<M, B>) -> Derived<Option<(K, T::Out)>, B> where T::Out: Clone + PartialEq {
        // Walked to where it is filtered: from its end.
        if self.w.first_cut().is_some() { return self.rev().nth_in(cx, 0); }
        let w = self.w.clone(); self.pick(cx, LastOf(w))
    }
    #[cfg_attr(feature = "diagnostics", track_caller)]
    fn collect_in(self, cx: &mut Cx<M, B>) -> Derived<Vec<(K, T::Out)>, B> where T::Out: Clone + PartialEq { let w = self.w.clone(); self.pick(cx, All(w)) }
    #[cfg_attr(feature = "diagnostics", track_caller)]
    fn position_in(self, cx: &mut Cx<M, B>, key: K) -> Derived<Option<usize>, B> where T::Out: Clone { let w = self.w.clone(); self.pick(cx, Position(w, key)) }
}

/// `last` of a window: its last item.
pub struct LastOf(Window);
impl<K: Clone + PartialEq, T: Clone + PartialEq> Pick<K, T> for LastOf {
    type Out = Option<(K, T)>;
    fn window(&self) -> &Window { &self.0 }
    fn of<'a>(&self, items: impl Iterator<Item = (&'a K, &'a T)>) -> Self::Out where K: 'a, T: 'a { items.last().map(|(k, t)| (k.clone(), t.clone())) }
    fn pick(&self, acc: &impl Seq<K, T>) -> Self::Out {
        let (_, n, _) = self.0.place(acc.len());
        let e = n.checked_sub(1).and_then(|last| self.0.nth(acc, last));
        e.map(|(k, t)| (k.clone(), t.clone()))
    }
}

/// `unordered()`: a chain in any order. Its sinks are the chain's; its
/// `collect` a `Vec`.
pub struct Bag<K, V, S, B: Brand = Dynamic, M: Mode = Local>(Chain<K, V, S, B, M>);

impl<K: Ord + Clone, V: Clone, S, B: Brand, M: Mode> Bag<K, V, S, B, M> where S: Stage<M, B, K, V> {
    /// As [`Chain::map`].
    pub fn map<W, F: Fn(&Cx<M, B>, &K, &S::Out) -> W>(self, f: F) -> Bag<K, V, MapS<S, F, W>, B, M> { Bag(self.0.map(f)) }
    /// As [`Chain::filter`].
    pub fn filter<F: Fn(&Cx<M, B>, &K, &S::Out) -> bool>(self, keep: F) -> Bag<K, V, FilterS<S, F>, B, M> { Bag(self.0.filter(keep)) }
    /// As [`Chain::filter_map`].
    pub fn filter_map<W, F: Fn(&Cx<M, B>, &K, &S::Out) -> Option<W>>(self, f: F) -> Bag<K, V, FilterMapS<S, F, W>, B, M> { Bag(self.0.filter_map(f)) }
    /// As [`Chain::inspect`].
    pub fn inspect<F: Fn(&Cx<M, B>, &K, &S::Out)>(self, f: F) -> Bag<K, V, InspectS<S, F>, B, M> { Bag(self.0.inspect(f)) }
    /// The items, in some order.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn collect(self, cx: &mut Cx<M, B>) -> Derived<Vec<(K, S::Out)>, B> where S::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.0.by_key().collect_in(cx) }
    /// As [`Chain::sum`].
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn sum(self, cx: &mut Cx<M, B>) -> Derived<S::Out, B> where S::Out: Copy + Default + PartialEq + Add<Output = S::Out> + Sub<Output = S::Out> + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.0.sum(cx) }
    /// As [`Chain::count`].
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn count(self, cx: &mut Cx<M, B>) -> Derived<usize, B> where S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.0.count(cx) }
    /// As [`Chain::any`].
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn any<P: Fn(&Cx<M, B>, &K, &S::Out) -> bool + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, p: P) -> Derived<bool, B> where S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.0.any(cx, p) }
    /// As [`Chain::all`].
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn all<P: Fn(&Cx<M, B>, &K, &S::Out) -> bool + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, p: P) -> Derived<bool, B> where S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.0.all(cx, p) }
    /// As [`Chain::max`].
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn max(self, cx: &mut Cx<M, B>) -> Derived<Option<(K, S::Out)>, B> where S::Out: Ord + Clone + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.0.max(cx) }
    /// As [`Chain::min`].
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn min(self, cx: &mut Cx<M, B>) -> Derived<Option<(K, S::Out)>, B> where S::Out: Ord + Clone + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.0.min(cx) }
}
