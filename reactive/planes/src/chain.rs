//! Chains over a collection (FAMILIES.md step D): `keyed.iter()`, stages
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

/// `keyed.iter()` and the stages after it: a collection and what each
/// entry goes through, composed (`M`: the context's mode, inferred).
/// `from`: the collection's producer (a projection's), or `NONE`.
pub struct Chain<K, V, S, B: Brand = Dynamic, M = Local> { pub(crate) c: Keyed<K, V, B>, pub(crate) s: S, pub(crate) from: Id, _m: PhantomData<fn() -> M> }

impl<K, V, B: Brand> Keyed<K, V, B> {
    /// A chain over the collection's entries, in key order.
    pub fn iter<M>(self) -> Chain<K, V, Same, B, M> { Chain::over(self, NONE) }
}

impl<K, V, B: Brand, M> Chain<K, V, Same, B, M> {
    pub(crate) fn over(c: Keyed<K, V, B>, from: Id) -> Self { Chain { c, s: Same, from, _m: PhantomData } }
}

/// What a chain does with an entry: its item, handed to `then` (by
/// reference: the entry itself when nothing changed it), or nothing (left
/// out).
pub trait Stage<M: Mode, B: Brand, K, V> {
    type Out;
    fn apply<R>(&self, cx: &Cx<M, B>, k: &K, v: &V, then: impl FnOnce(&Self::Out) -> R) -> Option<R>;
}

/// The entry as it is.
pub struct Same;
impl<M: Mode, B: Brand, K, V> Stage<M, B, K, V> for Same {
    type Out = V;
    #[inline(always)]
    fn apply<R>(&self, _: &Cx<M, B>, _: &K, v: &V, then: impl FnOnce(&V) -> R) -> Option<R> { Some(then(v)) }
}

/// `map(f)`.
pub struct MapS<S, F, W>(S, F, PhantomData<fn() -> W>);
impl<M: Mode, B: Brand, K, V, S: Stage<M, B, K, V>, F: Fn(&Cx<M, B>, &K, &S::Out) -> W, W> Stage<M, B, K, V> for MapS<S, F, W> {
    type Out = W;
    #[inline(always)]
    fn apply<R>(&self, cx: &Cx<M, B>, k: &K, v: &V, then: impl FnOnce(&W) -> R) -> Option<R> { self.0.apply(cx, k, v, |o| then(&(self.1)(cx, k, o))) }
}

/// `filter(keep)`.
pub struct FilterS<S, F>(S, F);
impl<M: Mode, B: Brand, K, V, S: Stage<M, B, K, V>, F: Fn(&Cx<M, B>, &K, &S::Out) -> bool> Stage<M, B, K, V> for FilterS<S, F> {
    type Out = S::Out;
    #[inline(always)]
    fn apply<R>(&self, cx: &Cx<M, B>, k: &K, v: &V, then: impl FnOnce(&S::Out) -> R) -> Option<R> { self.0.apply(cx, k, v, |o| (self.1)(cx, k, o).then(|| then(o))).flatten() }
}

/// `filter_map(f)`.
pub struct FilterMapS<S, F, W>(S, F, PhantomData<fn() -> W>);
impl<M: Mode, B: Brand, K, V, S: Stage<M, B, K, V>, F: Fn(&Cx<M, B>, &K, &S::Out) -> Option<W>, W> Stage<M, B, K, V> for FilterMapS<S, F, W> {
    type Out = W;
    #[inline(always)]
    fn apply<R>(&self, cx: &Cx<M, B>, k: &K, v: &V, then: impl FnOnce(&W) -> R) -> Option<R> { self.0.apply(cx, k, v, |o| (self.1)(cx, k, o).map(|w| then(&w))).flatten() }
}

/// `inspect(f)`.
pub struct InspectS<S, F>(S, F);
impl<M: Mode, B: Brand, K, V, S: Stage<M, B, K, V>, F: Fn(&Cx<M, B>, &K, &S::Out)> Stage<M, B, K, V> for InspectS<S, F> {
    type Out = S::Out;
    #[inline(always)]
    fn apply<R>(&self, cx: &Cx<M, B>, k: &K, v: &V, then: impl FnOnce(&S::Out) -> R) -> Option<R> { self.0.apply(cx, k, v, |o| { (self.1)(cx, k, o); then(o) }) }
}

/// What a sink keeps of the items, by differences: `add` an item, `sub`
/// one added before (the same entry, slot `s`, and item), and the value it
/// shows.
pub trait Agg<M: Mode, B: Brand, K, T> {
    type Acc: Default;
    type Out: PartialEq;
    fn add(&self, cx: &Cx<M, B>, acc: &mut Self::Acc, s: u32, k: &K, t: &T);
    fn sub(&self, cx: &Cx<M, B>, acc: &mut Self::Acc, s: u32, k: &K, t: &T);
    fn out(&self, acc: &Self::Acc) -> Self::Out;
}

/// `sum`.
pub struct SumA;
impl<M: Mode, B: Brand, K, T: Copy + Default + PartialEq + Add<Output = T> + Sub<Output = T>> Agg<M, B, K, T> for SumA {
    type Acc = T;
    type Out = T;
    #[inline(always)]
    fn add(&self, _: &Cx<M, B>, acc: &mut T, _: u32, _: &K, t: &T) { *acc = *acc + *t }
    #[inline(always)]
    fn sub(&self, _: &Cx<M, B>, acc: &mut T, _: u32, _: &K, t: &T) { *acc = *acc - *t }
    #[inline(always)]
    fn out(&self, acc: &T) -> T { *acc }
}

/// `count`, `any` and `all`: the items `p` holds for (for `all`: fails
/// for) counted, shown by `Sh`.
pub struct CountA<P, Sh>(P, PhantomData<fn() -> Sh>);
impl<M: Mode, B: Brand, K, T, P: Fn(&Cx<M, B>, &K, &T) -> bool, Sh: Show> Agg<M, B, K, T> for CountA<P, Sh> {
    type Acc = usize;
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
    type Out = Option<(K, T)>;
    fn add(&self, _: &Cx<M, B>, acc: &mut Self::Acc, _: u32, k: &K, t: &T) { acc.insert((t.clone(), k.clone())); }
    fn sub(&self, _: &Cx<M, B>, acc: &mut Self::Acc, _: u32, k: &K, t: &T) { acc.remove(&(t.clone(), k.clone())); }
    fn out(&self, acc: &Self::Acc) -> Self::Out {
        let e = if MAX { acc.last() } else { acc.first() };
        e.map(|(t, k)| (k.clone(), t.clone()))
    }
}

/// An order's sort key for an item.
pub trait SortKey<M: Mode, B: Brand, K, I> {
    type X: Ord;
    fn key(&self, cx: &Cx<M, B>, k: &K, i: &I) -> Self::X;
}

/// `sort_by_key(f)`: `f`'s key.
pub struct KeyFn<F, X>(F, PhantomData<fn() -> X>);
impl<M: Mode, B: Brand, K, I, X: Ord, F: Fn(&Cx<M, B>, &K, &I) -> X> SortKey<M, B, K, I> for KeyFn<F, X> {
    type X = X;
    #[inline(always)]
    fn key(&self, cx: &Cx<M, B>, k: &K, i: &I) -> X { (self.0)(cx, k, i) }
}

/// The keys' order: no sort key (ties by key are the order).
pub struct KeyOrder;
impl<M: Mode, B: Brand, K, I> SortKey<M, B, K, I> for KeyOrder {
    type X = ();
    #[inline(always)]
    fn key(&self, _: &Cx<M, B>, _: &K, _: &I) {}
}

/// `sort_by(compare)`: the item as its key, compared by `compare`.
pub struct CmpFn<C>(C);
impl<M: Mode, B: Brand, K, I: Clone, C: Fn(&I, &I) -> Ordering> SortKey<M, B, K, I> for CmpFn<C> {
    type X = ByCmp<I, C>;
    fn key(&self, _: &Cx<M, B>, _: &K, i: &I) -> ByCmp<I, C> { ByCmp(i.clone(), &self.0) }
}

/// An item ordered by a comparator: the sink's own (it lives in the
/// sink's column, as long as the keys that point to it).
pub struct ByCmp<I, C>(I, *const C);
// SAFETY: the comparator moves with the column that holds these keys; it
// is called on one thread at a time.
unsafe impl<I: Send, C: Send> Send for ByCmp<I, C> {}
impl<I, C: Fn(&I, &I) -> Ordering> Ord for ByCmp<I, C> {
    fn cmp(&self, o: &Self) -> Ordering { unsafe { (*self.1)(&self.0, &o.0) } }
}
impl<I, C: Fn(&I, &I) -> Ordering> PartialOrd for ByCmp<I, C> { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }
impl<I, C: Fn(&I, &I) -> Ordering> PartialEq for ByCmp<I, C> { fn eq(&self, o: &Self) -> bool { self.cmp(o) == Ordering::Equal } }
impl<I, C: Fn(&I, &I) -> Ordering> Eq for ByCmp<I, C> {}

/// The items in an order: by the sort key `f` gives (ties by key), then
/// through the stages after the sort, `t`; then a pick of them.
pub struct OrderA<F, T, P> { f: F, t: T, pick: P }
impl<M: Mode, B: Brand, K: Ord + Clone, I, F: SortKey<M, B, K, I>, T: Stage<M, B, K, I>, P: Pick<K, T::Out>> Agg<M, B, K, I> for OrderA<F, T, P> where T::Out: Clone {
    type Acc = BTreeMap<(F::X, K), T::Out>;
    type Out = P::Out;
    fn add(&self, cx: &Cx<M, B>, acc: &mut Self::Acc, _: u32, k: &K, i: &I) {
        let x = self.f.key(cx, k, i);
        self.t.apply(cx, k, i, |t| acc.insert((x, k.clone()), t.clone()));
    }
    fn sub(&self, cx: &Cx<M, B>, acc: &mut Self::Acc, _: u32, k: &K, i: &I) {
        let x = self.f.key(cx, k, i);
        self.t.apply(cx, k, i, |_| acc.remove(&(x, k.clone())));
    }
    fn out(&self, acc: &Self::Acc) -> P::Out { self.pick.pick(acc) }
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

/// What an ordered sink shows of the window.
pub trait Pick<K, T> {
    type Out: PartialEq;
    fn pick(&self, acc: &impl Seq<K, T>) -> Self::Out;
}

/// A window of an order: `skip` from its start, `rev` turned around, at
/// most `take`.
#[derive(Clone, Copy)]
pub struct Window { skip: usize, rev: bool, take: usize }

impl Window {
    fn items<'a, K: 'a, T: 'a>(&self, acc: &'a impl Seq<K, T>) -> impl Iterator<Item = (&'a K, &'a T)> + 'a {
        let (skip, rev, take) = (self.skip, self.rev, self.take);
        let fwd = (!rev).then(|| acc.items()).into_iter().flatten();
        let back = rev.then(|| acc.items().rev()).into_iter().flatten();
        fwd.chain(back).skip(skip).take(take)
    }
}

/// `nth(i)` (`first` is `nth(0)`).
pub struct Nth(Window, usize);
impl<K: Clone + PartialEq, T: Clone + PartialEq> Pick<K, T> for Nth {
    type Out = Option<(K, T)>;
    fn pick(&self, acc: &impl Seq<K, T>) -> Self::Out { self.0.items(acc).nth(self.1).map(|(k, t)| (k.clone(), t.clone())) }
}

/// `collect`: the window's items.
pub struct All(Window);
impl<K: Clone + PartialEq, T: Clone + PartialEq> Pick<K, T> for All {
    type Out = Vec<(K, T)>;
    fn pick(&self, acc: &impl Seq<K, T>) -> Self::Out { self.0.items(acc).map(|(k, t)| (k.clone(), t.clone())).collect() }
}

/// `position_of(key)`: where the key's item is in the window.
pub struct Position<K>(Window, K);
impl<K: PartialEq, T> Pick<K, T> for Position<K> {
    type Out = Option<usize>;
    fn pick(&self, acc: &impl Seq<K, T>) -> Self::Out { self.0.items(acc).position(|(k, _)| *k == self.1) }
}

/// `fold`, `reduce`, `product`: the items combined by `op`, kept as a
/// segment tree over the source's slots (O(log n) a change; `op` needs no
/// inverse). Shown from the identity (`fold`) or as an `Option` (`reduce`).
pub struct FoldA<F, T> { op: F, identity: T }
/// `reduce`: as `fold`, `None` for no items.
pub struct ReduceA<F>(F);

/// A segment tree: leaf `s` the item of slot `s` (none: absent), each
/// node its children combined.
pub struct Tree<T> { cap: usize, nodes: Vec<Option<T>> }
impl<T> Default for Tree<T> { fn default() -> Self { Tree { cap: 0, nodes: Vec::new() } } }

impl<T: Clone> Tree<T> {
    fn join(a: &Option<T>, b: &Option<T>, op: &impl Fn(&T, &T) -> T) -> Option<T> {
        match (a, b) { (Some(a), Some(b)) => Some(op(a, b)), (Some(a), None) => Some(a.clone()), (None, Some(b)) => Some(b.clone()), (None, None) => None }
    }
    fn set(&mut self, s: usize, v: Option<T>, op: &impl Fn(&T, &T) -> T) {
        if s >= self.cap {
            // Doubled to fit: the leaves moved, the nodes made again.
            let cap = (s + 1).next_power_of_two().max(1);
            let mut nodes: Vec<Option<T>> = (0..2 * cap).map(|_| None).collect();
            for (i, leaf) in self.nodes.drain(..).skip(self.cap).enumerate() { nodes[cap + i] = leaf; }
            for i in (1..cap).rev() { nodes[i] = Self::join(&nodes[2 * i], &nodes[2 * i + 1], op); }
            (self.cap, self.nodes) = (cap, nodes);
        }
        let mut i = self.cap + s;
        self.nodes[i] = v;
        while i > 1 { i /= 2; self.nodes[i] = Self::join(&self.nodes[2 * i], &self.nodes[2 * i + 1], op); }
    }
    fn root(&self) -> Option<&T> { self.nodes.get(1).and_then(|n| n.as_ref()) }
}

impl<M: Mode, B: Brand, K, T: Clone + PartialEq, F: Fn(&T, &T) -> T> Agg<M, B, K, T> for FoldA<F, T> {
    type Acc = Tree<T>;
    type Out = T;
    fn add(&self, _: &Cx<M, B>, acc: &mut Tree<T>, s: u32, _: &K, t: &T) { acc.set(s as usize, Some(t.clone()), &self.op) }
    fn sub(&self, _: &Cx<M, B>, acc: &mut Tree<T>, s: u32, _: &K, _: &T) { acc.set(s as usize, None, &self.op) }
    fn out(&self, acc: &Tree<T>) -> T { acc.root().unwrap_or(&self.identity).clone() }
}

impl<M: Mode, B: Brand, K, T: Clone + PartialEq, F: Fn(&T, &T) -> T> Agg<M, B, K, T> for ReduceA<F> {
    type Acc = Tree<T>;
    type Out = Option<T>;
    fn add(&self, _: &Cx<M, B>, acc: &mut Tree<T>, s: u32, _: &K, t: &T) { acc.set(s as usize, Some(t.clone()), &self.0) }
    fn sub(&self, _: &Cx<M, B>, acc: &mut Tree<T>, s: u32, _: &K, _: &T) { acc.set(s as usize, None, &self.0) }
    fn out(&self, acc: &Tree<T>) -> Option<T> { acc.root().cloned() }
}

/// A sink's column: the chain's source and stages, its fold, the value it
/// shows, and the entries changed since it ran (each once, with its value
/// before; `noted` marks them).
struct FoldCol<K, V, S, A, C, O, const FROM: bool> { src: u32, from: Id, stage: S, agg: A, acc: UnsafeCell<C>, out: Chunks<MaybeUninit<O>>, deltas: UnsafeCell<Vec<(u32, Option<V>)>>, noted: UnsafeCell<Plane>, _k: PhantomData<fn() -> K> }

impl<M: Mode, B: Brand, K, V: Clone, S: Stage<M, B, K, V>, A: Agg<M, B, K, S::Out>, const FROM: bool> Ops<M, B> for FoldCol<K, V, S, A, A::Acc, A::Out, FROM> {
    fn vals(&self) -> *const () { &self.out as *const _ as *const () }
    fn run(&self, cx: &Cx<M, B>, _: u32, _: (usize, usize), had: bool, full: bool) -> bool {
        // Over a projection: its producer first (its writes are noted here).
        // (A constant: a plain collection's sinks have no test.)
        if FROM { produce(cx, self.from) }
        let col = cx.keyed_col::<K, V>(self.src);
        let deltas = unsafe { &mut *self.deltas.get() };
        let noted = unsafe { &mut *self.noted.get() };
        let acc = unsafe { &mut *self.acc.get() };
        for &(s, _) in deltas.iter() { noted.remove(s); }
        if had && !full {
            // Each changed entry's difference: what the stages gave before
            // (the cells they read unchanged), and now.
            for (s, before) in deltas.drain(..) {
                let key = &col.keys[s as usize];
                if let Some(before) = before { self.stage.apply(cx, key, &before, |t| self.agg.sub(cx, acc, s, key, t)); }
                if cx.g().fams[self.src as usize].marks.get(PRESENT, s) { self.stage.apply(cx, key, unsafe { col.vals[s as usize].assume_init_ref() }, |t| self.agg.add(cx, acc, s, key, t)); }
            }
        } else {
            deltas.clear();
            *acc = A::Acc::default();
            let present = cx.g().fams[self.src as usize].marks.plane(PRESENT);
            for (s, v) in col.vals.iter().enumerate() {
                if present.contains(s as u32) { let key = &col.keys[s]; self.stage.apply(cx, key, unsafe { v.assume_init_ref() }, |t| self.agg.add(cx, acc, s as u32, key, t)); }
            }
        }
        let out = self.agg.out(acc);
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
        self.deltas.get_mut().clear();
        *self.noted.get_mut() = Plane::default();
        *self.acc.get_mut() = A::Acc::default();
    }
    fn note(&self, s: u32, old: Option<*const ()>) {
        // An entry changed again since the sink ran: its first value before
        // is the one the fold holds.
        if !unsafe { &mut *self.noted.get() }.insert(s) { return; }
        // SAFETY: `old` points to the entry's value, a `V`, before it changes.
        let old = old.map(|p| unsafe { (*(p as *const V)).clone() });
        unsafe { (*self.deltas.get()).push((s, old)) };
    }
}

/// A sink over a projection brings its producer up to date: out of line,
/// off a plain collection's path.
#[cold]
#[inline(never)]
pub(crate) fn produce<M: Mode, B: Brand>(cx: &Cx<M, B>, p: Id) { cx.fetch(p) }

impl<K: Ord + Clone, V: Clone, S, B: Brand, M: Mode> Chain<K, V, S, B, M> where S: Stage<M, B, K, V> {
    /// Each item mapped by `f(cx, key, item)`.
    pub fn map<W, F: Fn(&Cx<M, B>, &K, &S::Out) -> W>(self, f: F) -> Chain<K, V, MapS<S, F, W>, B, M> { Chain { c: self.c, from: self.from, s: MapS(self.s, f, PhantomData), _m: PhantomData } }
    /// The items `keep` holds for.
    pub fn filter<F: Fn(&Cx<M, B>, &K, &S::Out) -> bool>(self, keep: F) -> Chain<K, V, FilterS<S, F>, B, M> { Chain { c: self.c, from: self.from, s: FilterS(self.s, keep), _m: PhantomData } }
    /// Each item mapped by `f`, those it gives `None` left out.
    pub fn filter_map<W, F: Fn(&Cx<M, B>, &K, &S::Out) -> Option<W>>(self, f: F) -> Chain<K, V, FilterMapS<S, F, W>, B, M> { Chain { c: self.c, from: self.from, s: FilterMapS(self.s, f, PhantomData), _m: PhantomData } }
    /// `f` called on each item as it passes (when the sink folds it).
    pub fn inspect<F: Fn(&Cx<M, B>, &K, &S::Out)>(self, f: F) -> Chain<K, V, InspectS<S, F>, B, M> { Chain { c: self.c, from: self.from, s: InspectS(self.s, f), _m: PhantomData } }
    /// Any order will do (a bag): its `collect` is a `Vec` (in the keys'
    /// order, one of them).
    pub fn unordered(self) -> Bag<K, V, S, B, M> { Bag(self) }

    /// The sink folding the items by `agg`: a cell.
    /// (The public sinks bound what the caller hands in: the stages, the
    /// items, the closures. The column holds only those.)
    fn sink<A: Agg<M, B, K, S::Out>>(self, cx: &mut Cx<M, B>, agg: A) -> Derived<A::Out, B> {
        cx.before_write();
        let src = fam_of(self.c.id);
        let col = if self.from == NONE { Self::fold_col::<A, false>(src, self.from, self.s, agg) } else { Self::fold_col::<A, true>(src, self.from, self.s, agg) };
        let f = cx.new_fam(Kind::Sum, col);
        let g = cx.g.get_mut();
        g.fams[f as usize].slot();
        g.fams[f as usize].marks.set(DIRTY, 0);
        g.fams[src as usize].notify.push(id(f, 0));
        Derived::at(id(f, 0), cx.g.get_mut().root)
    }

    fn fold_col<'a, A: Agg<M, B, K, S::Out> + 'a, const FROM: bool>(src: u32, from: Id, stage: S, agg: A) -> Box<dyn Ops<M, B> + 'a> where S: 'a, K: 'a, V: 'a, A::Acc: 'a, A::Out: 'a {
        let col = Box::new(FoldCol::<K, V, S, A, A::Acc, A::Out, FROM> { src, from, stage, agg, acc: UnsafeCell::new(A::Acc::default()), out: Chunks::new(), deltas: UnsafeCell::new(Vec::new()), noted: UnsafeCell::new(Plane::default()), _k: PhantomData });
        col.out.push(MaybeUninit::uninit());
        col
    }

    /// The sum of the items, kept by differences.
    pub fn sum(self, cx: &mut Cx<M, B>) -> Derived<S::Out, B> where S::Out: Copy + Default + PartialEq + Add<Output = S::Out> + Sub<Output = S::Out> + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.sink(cx, SumA) }

    /// How many items there are.
    pub fn count(self, cx: &mut Cx<M, B>) -> Derived<usize, B> where S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> {
        self.sink(cx, CountA::<_, AsCount>(|_: &Cx<M, B>, _: &K, _: &S::Out| true, PhantomData))
    }

    /// Whether `p` holds for some item.
    pub fn any<P: Fn(&Cx<M, B>, &K, &S::Out) -> bool + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, p: P) -> Derived<bool, B> where S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> {
        self.sink(cx, CountA::<_, AsAny>(p, PhantomData))
    }

    /// Whether `p` holds for every item.
    pub fn all<P: Fn(&Cx<M, B>, &K, &S::Out) -> bool + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, p: P) -> Derived<bool, B> where S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> {
        self.sink(cx, CountA::<_, AsAll>(p, PhantomData))
    }

    /// The items combined by `op` from `identity`, kept as a segment tree
    /// over the entries (O(log n) a change; `op` needs no inverse). `op`
    /// should be associative and commutative, `identity` its identity, for
    /// the result to be the same whatever order entries come in.
    pub fn fold<F: Fn(&S::Out, &S::Out) -> S::Out + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, identity: S::Out, op: F) -> Derived<S::Out, B> where S::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.sink(cx, FoldA { op, identity }) }

    /// The items combined by `op`, `None` when there are none (see
    /// [`fold`](Self::fold)).
    pub fn reduce<F: Fn(&S::Out, &S::Out) -> S::Out + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, op: F) -> Derived<Option<S::Out>, B> where S::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.sink(cx, ReduceA(op)) }

    /// The items multiplied, as `Iterator::product` (a fold: a zero has no
    /// inverse to divide by).
    pub fn product(self, cx: &mut Cx<M, B>) -> Derived<S::Out, B> where S::Out: core::iter::Product + Clone + PartialEq + Shares<M> + Outlives<B>, for<'a> &'a S::Out: Mul<&'a S::Out, Output = S::Out>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> {
        let one = <S::Out as core::iter::Product>::product(core::iter::empty());
        self.sink(cx, FoldA { op: |a: &S::Out, b: &S::Out| a * b, identity: one })
    }

    /// The largest item and its key (of equal ones, the last key's).
    pub fn max(self, cx: &mut Cx<M, B>) -> Derived<Option<(K, S::Out)>, B> where S::Out: Ord + Clone + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.sink(cx, ExtremeA::<true>) }

    /// The smallest item and its key (of equal ones, the first key's).
    pub fn min(self, cx: &mut Cx<M, B>) -> Derived<Option<(K, S::Out)>, B> where S::Out: Ord + Clone + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.sink(cx, ExtremeA::<false>) }

    /// The items ordered by `f(cx, key, item)`, ties by key.
    pub fn sort_by_key<X: Ord, F: Fn(&Cx<M, B>, &K, &S::Out) -> X>(self, f: F) -> Ordered<K, V, S, KeyFn<F, X>, Same, B, M> { Ordered { chain: self, f: KeyFn(f, PhantomData), t: Same, w: Window { skip: 0, rev: false, take: usize::MAX } } }

    /// The items ordered by `compare`, ties by key.
    pub fn sort_by<C: Fn(&S::Out, &S::Out) -> Ordering>(self, compare: C) -> Ordered<K, V, S, CmpFn<C>, Same, B, M> where S::Out: Clone { Ordered { chain: self, f: CmpFn(compare), t: Same, w: Window { skip: 0, rev: false, take: usize::MAX } } }

    /// In the keys' order (see [`Ordered`]).
    fn by_key(self) -> ByKey<K, V, S, B, M> { Ordered { chain: self, f: KeyOrder, t: Same, w: Window { skip: 0, rev: false, take: usize::MAX } } }
    /// The item of the lowest key.
    pub fn first(self, cx: &mut Cx<M, B>) -> Derived<Option<(K, S::Out)>, B> where S::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.by_key().nth_in(cx, 0) }
    /// The item of the highest key.
    pub fn last(self, cx: &mut Cx<M, B>) -> Derived<Option<(K, S::Out)>, B> where S::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.by_key().last_in(cx) }
    /// The `i`th item in key order.
    pub fn nth(self, cx: &mut Cx<M, B>, i: usize) -> Derived<Option<(K, S::Out)>, B> where S::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.by_key().nth_in(cx, i) }
    /// The first `n` items in key order.
    pub fn take(self, n: usize) -> ByKey<K, V, S, B, M> { self.by_key().take(n) }
    /// The items after the first `n`, in key order.
    pub fn skip(self, n: usize) -> ByKey<K, V, S, B, M> { self.by_key().skip(n) }
    /// In the keys' order turned around.
    pub fn rev(self) -> ByKey<K, V, S, B, M> { self.by_key().rev() }
    /// Where `key`'s item is in key order (if it passes the stages).
    pub fn position_of(self, cx: &mut Cx<M, B>, key: K) -> Derived<Option<usize>, B> where S: Holds<M> + Outlives<B>, S::Out: Clone, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.by_key().position_in(cx, key) }
}

/// A chain in key order.
pub type ByKey<K, V, S, B, M> = Ordered<K, V, S, KeyOrder, Same, B, M>;

/// A chain in an order (by `f`'s key, the stages `t` after it), and a
/// window of it.
pub struct Ordered<K, V, S, F, T, B: Brand = Dynamic, M = Local> { chain: Chain<K, V, S, B, M>, f: F, t: T, w: Window }

impl<K: Ord + Clone, V: Clone, S, F, T, B: Brand, M: Mode> Ordered<K, V, S, F, T, B, M> where S: Stage<M, B, K, V>, F: SortKey<M, B, K, S::Out>, T: Stage<M, B, K, S::Out> {
    /// The items after the first `n`.
    pub fn skip(mut self, n: usize) -> Self { self.w.skip = self.w.skip.saturating_add(n); self.w.take = self.w.take.saturating_sub(n); self }
    /// At most the first `n` items.
    pub fn take(mut self, n: usize) -> Self { self.w.take = self.w.take.min(n); self }
    /// The order turned around.
    pub fn rev(mut self) -> Self { self.w.rev = !self.w.rev; self }

    /// Each item mapped by `g(cx, key, item)`, in the same order.
    pub fn map<W, G: Fn(&Cx<M, B>, &K, &T::Out) -> W>(self, g: G) -> Ordered<K, V, S, F, MapS<T, G, W>, B, M> { Ordered { chain: self.chain, f: self.f, t: MapS(self.t, g, PhantomData), w: self.w } }
    /// The items `keep` holds for, in the same order.
    pub fn filter<G: Fn(&Cx<M, B>, &K, &T::Out) -> bool>(self, keep: G) -> Ordered<K, V, S, F, FilterS<T, G>, B, M> { Ordered { chain: self.chain, f: self.f, t: FilterS(self.t, keep), w: self.w } }
    /// Each item mapped by `g`, those it gives `None` left out.
    pub fn filter_map<W, G: Fn(&Cx<M, B>, &K, &T::Out) -> Option<W>>(self, g: G) -> Ordered<K, V, S, F, FilterMapS<T, G, W>, B, M> { Ordered { chain: self.chain, f: self.f, t: FilterMapS(self.t, g, PhantomData), w: self.w } }
    /// `g` called on each item as it passes.
    pub fn inspect<G: Fn(&Cx<M, B>, &K, &T::Out)>(self, g: G) -> Ordered<K, V, S, F, InspectS<T, G>, B, M> { Ordered { chain: self.chain, f: self.f, t: InspectS(self.t, g), w: self.w } }

    fn pick<P: Pick<K, T::Out>>(self, cx: &mut Cx<M, B>, pick: P) -> Derived<P::Out, B> where T::Out: Clone {
        self.chain.sink(cx, OrderA { f: self.f, t: self.t, pick })
    }

    /// The first item.
    pub fn first(self, cx: &mut Cx<M, B>) -> Derived<Option<(K, T::Out)>, B> where T::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, F: Holds<M> + Outlives<B>, T: Holds<M> + Outlives<B>, F::X: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.nth_in(cx, 0) }
    /// The last item.
    pub fn last(self, cx: &mut Cx<M, B>) -> Derived<Option<(K, T::Out)>, B> where T::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, F: Holds<M> + Outlives<B>, T: Holds<M> + Outlives<B>, F::X: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.last_in(cx) }
    /// The `i`th item.
    pub fn nth(self, cx: &mut Cx<M, B>, i: usize) -> Derived<Option<(K, T::Out)>, B> where T::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, F: Holds<M> + Outlives<B>, T: Holds<M> + Outlives<B>, F::X: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.nth_in(cx, i) }
    /// The window's items, in order.
    pub fn collect(self, cx: &mut Cx<M, B>) -> Derived<Vec<(K, T::Out)>, B> where T::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, F: Holds<M> + Outlives<B>, T: Holds<M> + Outlives<B>, F::X: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.collect_in(cx) }
    /// Where `key`'s item is in the window.
    pub fn position_of(self, cx: &mut Cx<M, B>, key: K) -> Derived<Option<usize>, B> where T::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, F: Holds<M> + Outlives<B>, T: Holds<M> + Outlives<B>, F::X: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.position_in(cx, key) }

    // The same, bounds checked by the caller.
    fn nth_in(self, cx: &mut Cx<M, B>, i: usize) -> Derived<Option<(K, T::Out)>, B> where T::Out: Clone + PartialEq { let w = self.w; self.pick(cx, Nth(w, i)) }
    fn last_in(self, cx: &mut Cx<M, B>) -> Derived<Option<(K, T::Out)>, B> where T::Out: Clone + PartialEq { let w = self.w; self.pick(cx, LastOf(w)) }
    fn collect_in(self, cx: &mut Cx<M, B>) -> Derived<Vec<(K, T::Out)>, B> where T::Out: Clone + PartialEq { let w = self.w; self.pick(cx, All(w)) }
    fn position_in(self, cx: &mut Cx<M, B>, key: K) -> Derived<Option<usize>, B> where T::Out: Clone { let w = self.w; self.pick(cx, Position(w, key)) }
}

/// `last` of a window: its last item.
pub struct LastOf(Window);
impl<K: Clone + PartialEq, T: Clone + PartialEq> Pick<K, T> for LastOf {
    type Out = Option<(K, T)>;
    fn pick(&self, acc: &impl Seq<K, T>) -> Self::Out {
        // An uncut window ends where the order does (one step from it).
        let w = self.0;
        let e = if w.take == usize::MAX {
            if acc.len() <= w.skip { None } else if w.rev { acc.items().next() } else { acc.items().next_back() }
        } else { w.items(acc).last() };
        e.map(|(k, t)| (k.clone(), t.clone()))
    }
}

/// `unordered()`: a chain in any order. Its sinks are the chain's; its
/// `collect` a `Vec`.
pub struct Bag<K, V, S, B: Brand = Dynamic, M = Local>(Chain<K, V, S, B, M>);

impl<K: Ord + Clone, V: Clone, S, B: Brand, M: Mode> Bag<K, V, S, B, M> where S: Stage<M, B, K, V> {
    pub fn map<W, F: Fn(&Cx<M, B>, &K, &S::Out) -> W>(self, f: F) -> Bag<K, V, MapS<S, F, W>, B, M> { Bag(self.0.map(f)) }
    pub fn filter<F: Fn(&Cx<M, B>, &K, &S::Out) -> bool>(self, keep: F) -> Bag<K, V, FilterS<S, F>, B, M> { Bag(self.0.filter(keep)) }
    pub fn filter_map<W, F: Fn(&Cx<M, B>, &K, &S::Out) -> Option<W>>(self, f: F) -> Bag<K, V, FilterMapS<S, F, W>, B, M> { Bag(self.0.filter_map(f)) }
    pub fn inspect<F: Fn(&Cx<M, B>, &K, &S::Out)>(self, f: F) -> Bag<K, V, InspectS<S, F>, B, M> { Bag(self.0.inspect(f)) }
    /// The items, in some order.
    pub fn collect(self, cx: &mut Cx<M, B>) -> Derived<Vec<(K, S::Out)>, B> where S::Out: Clone + PartialEq + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.0.by_key().collect_in(cx) }
    pub fn sum(self, cx: &mut Cx<M, B>) -> Derived<S::Out, B> where S::Out: Copy + Default + PartialEq + Add<Output = S::Out> + Sub<Output = S::Out> + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.0.sum(cx) }
    pub fn count(self, cx: &mut Cx<M, B>) -> Derived<usize, B> where S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.0.count(cx) }
    pub fn any<P: Fn(&Cx<M, B>, &K, &S::Out) -> bool + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, p: P) -> Derived<bool, B> where S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.0.any(cx, p) }
    pub fn all<P: Fn(&Cx<M, B>, &K, &S::Out) -> bool + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, p: P) -> Derived<bool, B> where S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.0.all(cx, p) }
    pub fn max(self, cx: &mut Cx<M, B>) -> Derived<Option<(K, S::Out)>, B> where S::Out: Ord + Clone + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.0.max(cx) }
    pub fn min(self, cx: &mut Cx<M, B>) -> Derived<Option<(K, S::Out)>, B> where S::Out: Ord + Clone + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Shares<M> + Outlives<B> { self.0.min(cx) }
}

/// `chain.par()` (`std`): the sink's sweeps combined across threads. As
/// craft_reactive's: entries still run on this thread (they read the
/// graph); the items a sweep adds are buffered and combined in halves on
/// rayon's threads when the sink shows its value. A change (a difference)
/// folds in at once.
#[cfg(feature = "std")]
pub struct Par<K, V, S, B: Brand = Dynamic, M = Local>(Chain<K, V, S, B, M>);

#[cfg(feature = "std")]
impl<K, V, S, B: Brand, M> Chain<K, V, S, B, M> {
    /// The sink's sweeps split across threads ([`Par`]).
    pub fn par(self) -> Par<K, V, S, B, M> { Par(self) }
}

/// Below this many items a sweep is combined on this thread.
#[cfg(feature = "std")]
const PAR_MIN: usize = 4096;

/// `v` combined by `op` from `zero`, in halves on rayon's threads.
#[cfg(feature = "std")]
fn par_fold<T: Send + Sync + Copy>(v: &[T], zero: T, op: &(impl Fn(T, T) -> T + Sync)) -> T {
    if v.len() <= PAR_MIN { return v.iter().fold(zero, |a, &b| op(a, b)); }
    let (l, r) = v.split_at(v.len() / 2);
    let (a, b) = rayon_core::join(|| par_fold(l, zero, op), || par_fold(r, zero, op));
    op(a, b)
}

/// A `par` sum: a total, and items added since it showed.
#[cfg(feature = "std")]
pub struct ParSumA;
#[cfg(feature = "std")]
impl<M: Mode, B: Brand, K, T: Copy + Default + PartialEq + Add<Output = T> + Sub<Output = T> + Send + Sync> Agg<M, B, K, T> for ParSumA {
    type Acc = core::cell::RefCell<(T, Vec<T>)>;
    type Out = T;
    fn add(&self, _: &Cx<M, B>, acc: &mut Self::Acc, _: u32, _: &K, t: &T) { acc.get_mut().1.push(*t) }
    fn sub(&self, _: &Cx<M, B>, acc: &mut Self::Acc, _: u32, _: &K, t: &T) { let a = acc.get_mut(); a.0 = a.0 - *t }
    fn out(&self, acc: &Self::Acc) -> T {
        let mut a = acc.borrow_mut();
        let added = par_fold(&a.1, T::default(), &|x, y| x + y);
        a.1.clear();
        a.0 = a.0 + added;
        a.0
    }
}

/// A `par` count (`count`, `any`, `all`): the predicate on this thread,
/// the flags counted across threads.
#[cfg(feature = "std")]
pub struct ParCountA<P, Sh>(P, PhantomData<fn() -> Sh>);
#[cfg(feature = "std")]
impl<M: Mode, B: Brand, K, T, P: Fn(&Cx<M, B>, &K, &T) -> bool, Sh: Show> Agg<M, B, K, T> for ParCountA<P, Sh> {
    type Acc = core::cell::RefCell<(usize, Vec<usize>)>;
    type Out = Sh::Out;
    fn add(&self, cx: &Cx<M, B>, acc: &mut Self::Acc, _: u32, k: &K, t: &T) { acc.get_mut().1.push(((self.0)(cx, k, t) != Sh::ALL) as usize) }
    fn sub(&self, cx: &Cx<M, B>, acc: &mut Self::Acc, _: u32, k: &K, t: &T) { acc.get_mut().0 -= ((self.0)(cx, k, t) != Sh::ALL) as usize }
    fn out(&self, acc: &Self::Acc) -> Sh::Out {
        let mut a = acc.borrow_mut();
        let added = par_fold(&a.1, 0usize, &|x, y| x + y);
        a.1.clear();
        a.0 += added;
        Sh::show(a.0)
    }
}

#[cfg(feature = "std")]
impl<K: Ord + Clone, V: Clone, S, B: Brand, M: Mode> Par<K, V, S, B, M> where S: Stage<M, B, K, V> {
    /// [`Chain::sum`], its sweeps combined across threads.
    pub fn sum(self, cx: &mut Cx<M, B>) -> Derived<S::Out, B> where S::Out: Copy + Default + PartialEq + Add<Output = S::Out> + Sub<Output = S::Out> + Send + Sync + Shares<M> + Outlives<B>, S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.0.sink(cx, ParSumA) }
    /// [`Chain::count`], likewise.
    pub fn count(self, cx: &mut Cx<M, B>) -> Derived<usize, B> where S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> {
        self.0.sink(cx, ParCountA::<_, AsCount>(|_: &Cx<M, B>, _: &K, _: &S::Out| true, PhantomData))
    }
    /// [`Chain::any`], likewise.
    pub fn any<P: Fn(&Cx<M, B>, &K, &S::Out) -> bool + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, p: P) -> Derived<bool, B> where S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.0.sink(cx, ParCountA::<_, AsAny>(p, PhantomData)) }
    /// [`Chain::all`], likewise.
    pub fn all<P: Fn(&Cx<M, B>, &K, &S::Out) -> bool + Holds<M> + Outlives<B>>(self, cx: &mut Cx<M, B>, p: P) -> Derived<bool, B> where S: Holds<M> + Outlives<B>, V: Shares<M> + Outlives<B>, K: Outlives<B> { self.0.sink(cx, ParCountA::<_, AsAll>(p, PhantomData)) }
}
