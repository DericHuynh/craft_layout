//! `members`: a set a cell chooses, and per key whether it holds the key
//! (COLLECTIONS.md §7.2, the `member` row). `which` generalized from one
//! key to a set: a list's rows ask whether they are selected, and a new
//! selection runs the rows whose answer changed, not all.
//!
//! As `which`'s, a member reads the source without depending on it (a
//! dependency would check every row on every change), and the family's
//! settle, before a read from outside rules and before each flush round,
//! marks the members whose answer the change moved. It finds them the
//! cheaper of two ways:
//! - both sets listed (`MemberSet::listed`) and together no longer than
//!   the family: their symmetric difference, walked in order, each key
//!   looked up among the members;
//! - otherwise (a set not listed, as `All`, or many keys and few rows):
//!   each member asked of both sets.
//!
//! So `All` ↔ `Keys` marks exactly the members whose answer moved (those
//! outside the listed keys), at a cost of one question per member, and
//! nothing per key of the set: selecting all of a million keys with fifty
//! rows asking costs fifty questions. A write of an equal set marks
//! nothing.
//!
//! The family keeps a copy of the set it last settled to, to compare
//! against: a change of the set clones it once and compares it once (a
//! set shared behind an `Rc` or `Arc` makes the clone a count). A settle
//! with no change (before every read from outside rules) costs a load: the
//! source's rule notes that it ran.

use super::*;
use alloc::collections::BTreeSet;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};

/// A set a [`Members`] family answers for: what its source gives.
///
/// Implement it for an app's selection type (or convert to [`KeySet`]).
/// `has` must agree with `listed` where that gives the keys.
pub trait MemberSet<K>: PartialEq + Clone {
    /// Whether the set holds `key`.
    fn has(&self, key: &K) -> bool;
    /// The keys, ascending and distinct, and how many, when the set is a
    /// finite list (a `BTreeSet`'s keys): a change between two listed sets
    /// is then found by walking both. `None` (the default): a set not
    /// listed (every key, every key but some), whose changes are found by
    /// asking each member.
    fn listed<'s>(&'s self) -> Option<(usize, impl Iterator<Item = &'s K>)> where K: 's { None::<(usize, core::iter::Empty<&'s K>)> }
    /// Calls `f` with each key in exactly one of `self` and `old` (an
    /// earlier version of the set), when the set can find them cheaper
    /// than by walking both lists: whether it did. A persistent set
    /// ([`PersistentSet`](crate::host::PersistentSet)) walks only where two
    /// versions stop sharing nodes. `false` (the default): the members
    /// find the change by `listed` or by asking.
    fn changes_since(&self, _old: &Self, _f: &mut dyn FnMut(&K)) -> bool { false }
}

/// A shared set: the members' copy of it is a count, and two versions
/// that are one allocation are equal without a look.
impl<K, S: MemberSet<K>> MemberSet<K> for alloc::rc::Rc<S> {
    #[inline]
    fn has(&self, key: &K) -> bool { (**self).has(key) }
    fn listed<'s>(&'s self) -> Option<(usize, impl Iterator<Item = &'s K>)> where K: 's { (**self).listed() }
    fn changes_since(&self, old: &Self, f: &mut dyn FnMut(&K)) -> bool {
        if alloc::rc::Rc::ptr_eq(self, old) { return true; }
        (**self).changes_since(old, f)
    }
}

/// As for `Rc`.
impl<K, S: MemberSet<K>> MemberSet<K> for Arc<S> {
    #[inline]
    fn has(&self, key: &K) -> bool { (**self).has(key) }
    fn listed<'s>(&'s self) -> Option<(usize, impl Iterator<Item = &'s K>)> where K: 's { (**self).listed() }
    fn changes_since(&self, old: &Self, f: &mut dyn FnMut(&K)) -> bool {
        if Arc::ptr_eq(self, old) { return true; }
        (**self).changes_since(old, f)
    }
}

/// Some keys, or every key: a selection that can be "all" without
/// listing them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum KeySet<K> {
    /// These keys.
    Keys(BTreeSet<K>),
    /// Every key.
    All,
}

impl<K> Default for KeySet<K> { fn default() -> Self { KeySet::Keys(BTreeSet::new()) } }

impl<K: Ord + Clone> MemberSet<K> for KeySet<K> {
    #[inline]
    fn has(&self, key: &K) -> bool {
        match self { KeySet::Keys(keys) => keys.contains(key), KeySet::All => true }
    }
    fn listed<'s>(&'s self) -> Option<(usize, impl Iterator<Item = &'s K>)> where K: 's {
        match self { KeySet::Keys(keys) => Some((keys.len(), keys.iter())), KeySet::All => None }
    }
}

impl<K: Ord + Clone> MemberSet<K> for BTreeSet<K> {
    #[inline]
    fn has(&self, key: &K) -> bool { self.contains(key) }
    fn listed<'s>(&'s self) -> Option<(usize, impl Iterator<Item = &'s K>)> where K: 's { Some((self.len(), self.iter())) }
}

/// One key or none: `which` over an optional choice, as a set.
impl<K: Ord + Clone> MemberSet<K> for Option<K> {
    #[inline]
    fn has(&self, key: &K) -> bool { self.as_ref() == Some(key) }
    fn listed<'s>(&'s self) -> Option<(usize, impl Iterator<Item = &'s K>)> where K: 's { Some((self.is_some() as usize, self.iter())) }
}

/// A `members` family's task: a key's member is whether the set holds it.
/// `last`: the set as of the last settle (only settle touches it).
/// `ran`: the source's rule ran since (set by the rule, taken by settle),
/// so a settle with nothing new, before every read from outside rules,
/// costs a load, not a comparison of two sets.
struct MembersTask<K, S> { source: Id, last: UnsafeCell<S>, ran: Arc<AtomicBool>, early: Early, _key: PhantomData<fn(&K)> }

impl<M: Mode, B: Brand, K: Ord + Clone, S: MemberSet<K>> Work<M, B, Keys<K>, bool> for MembersTask<K, S> {
    #[inline(always)]
    fn call(&self, cx: &Cx<M, B>, space: &Keys<K>, s: u32, at: (usize, usize)) -> bool {
        cx.refresh(self.source);
        if self.ran.load(Ordering::Relaxed) { self.early.note(cx, s) }
        // SAFETY: the slot was pushed with its key (at `at`).
        cx.derived_value::<S>(self.source).has(unsafe { &*space.keys.at_in(at) })
    }
    fn settle(&self, cx: &Cx<M, B>, f: u32, space: &Keys<K>) -> bool {
        cx.refresh(self.source);
        // Acquire: a run on a thread of `settle` stored it (the threads
        // have joined by now; this orders it without relying on that).
        // A load, not a swap, in the common case: nothing ran.
        if !self.ran.load(Ordering::Acquire) { return false; }
        let told = self.early.again(cx, f) | self.compare(cx, f, space);
        // Not before: a comparison or a clone of the user's may panic, and
        // the next settle looks again.
        self.ran.store(false, Ordering::Relaxed);
        told
    }
}

impl<K: Ord + Clone, S: MemberSet<K>> MembersTask<K, S> {
    /// The set, against the one last settled to: the members whose answer
    /// moved marked, and the set kept; whether anything reads one.
    fn compare<M: Mode, B: Brand>(&self, cx: &Cx<M, B>, f: u32, space: &Keys<K>) -> bool {
        let now = cx.derived_value::<S>(self.source);
        // SAFETY: only settle touches `last`, never reentrantly.
        let last = unsafe { &mut *self.last.get() };
        // SAFETY: the index is not changed while settle walks it (marking
        // makes and frees no member).
        let index = unsafe { &*space.index.get() };
        let mut raised = false;
        let mut raise = |s: u32| {
            let fam = &mut cx.g().fams[f as usize];
            if fam.marks.get(DEAD, s) { return; }
            // Dirty, its readers checked through it (as a source that may
            // have changed): they run only if its answer did.
            fam.marks.dirty(s);
            if fam.readers[s as usize] != NONE { cx.g().work.push(id(f, s)); raised = true; }
        };
        let members = cx.gr().fams[f as usize].readers.len();
        // A set that finds its own change (a persistent one): only the
        // keys that moved, whatever the set's size.
        let mut differ = false;
        if now.changes_since(last, &mut |key| { differ = true; if let Some(s) = index.get(key) { raise(s) } }) {
            if !differ { return false; }
            if raised { cx.propagate(); }
            last.clone_from(now);
            return raised;
        }
        match (last.listed(), now.listed()) {
            (Some((a, old)), Some((b, new))) if a + b <= members => {
                // The walk is the comparison: equal sets differ nowhere.
                let mut differ = false;
                symmetric_difference(old, new, |key| { differ = true; if let Some(s) = index.get(key) { raise(s) } });
                if !differ { return false; }
            }
            _ => {
                if *now == *last { return false; }
                // A members index is never dense (`Keys::new`).
                if let Some(entries) = index.in_order() {
                    for (key, s) in entries { if last.has(key) != now.has(key) { raise(s) } }
                }
            }
        }
        if raised { cx.propagate(); }
        last.clone_from(now);
        raised
    }
}

/// Calls `f` with each key in exactly one of `a` and `b` (both ascending
/// and distinct), in order.
fn symmetric_difference<'k, K: Ord + 'k>(a: impl Iterator<Item = &'k K>, b: impl Iterator<Item = &'k K>, mut f: impl FnMut(&K)) {
    let (mut a, mut b) = (a.peekable(), b.peekable());
    loop {
        match (a.peek(), b.peek()) {
            (Some(x), Some(y)) => match x.cmp(y) {
                core::cmp::Ordering::Less => { f(x); a.next(); }
                core::cmp::Ordering::Greater => { f(y); b.next(); }
                core::cmp::Ordering::Equal => { a.next(); b.next(); }
            },
            (Some(x), None) => { f(x); a.next(); }
            (None, Some(y)) => { f(y); b.next(); }
            (None, None) => return,
        }
    }
}

/// `members`: the set a cell chooses, and per key whether it holds the
/// key ([`Members::is`]).
pub struct Members<K, S = KeySet<K>, B: Brand = Dynamic> { source: Derived<S, B>, is: Family<K, bool, B> }
impl<K, S, B: Brand> Clone for Members<K, S, B> { fn clone(&self) -> Self { *self } }
impl<K, S, B: Brand> Copy for Members<K, S, B> {}

impl<K: Ord + Clone, S: MemberSet<K>, B: Brand> Members<K, S, B> {
    /// Whether the set holds `key`: a rule asking runs again only when the
    /// answer for `key` changes. Outside rules, the source read: no member
    /// made.
    pub fn is<M: Mode, C: Brand>(self, cx: &Cx<M, C>, key: &K) -> bool where B: Under<C> {
        if outside(cx.gr().running) || cx.untracked_now() { return cx[self.source].has(key); }
        *cx.at(self.is, key)
    }
    /// The set (a read of the source cell: a rule reading it runs again on
    /// any change of the set).
    pub fn get<M: Mode, C: Brand>(self, cx: &Cx<M, C>) -> &S where B: Under<C> { &cx[self.source] }
    /// How many keys the set lists (`None`: a set not listed, as
    /// [`KeySet::All`]). A read of the source cell, as `get`.
    pub fn count<M: Mode, C: Brand>(self, cx: &Cx<M, C>) -> Option<usize> where B: Under<C> { cx[self.source].listed().map(|(n, _)| n) }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// The set `source` chooses, asked per key ([`Members::is`]): a list's
    /// rows ask whether they are selected, and a new selection runs the
    /// rows whose answer changed, not all (`which` for a set).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn members<K: Ord + Clone + Shares<M> + Outlives<B>, S: MemberSet<K> + Shares<M> + Outlives<B>, F: Fn(&Cx<M, B>) -> S + Holds<M> + Outlives<B>>(&mut self, source: F) -> Members<K, S, B> {
        self.members_in(source)
    }

    /// [`members`](Self::members) of the set an input holds: a source a
    /// generic caller can name (no closure of its own to bound).
    #[cfg_attr(feature = "diagnostics", track_caller)]
    pub fn members_of<K: Ord + Clone + Shares<M> + Outlives<B>, S: MemberSet<K> + Shares<M> + Outlives<B>, H: Under<B>>(&mut self, input: Input<S, H>) -> Members<K, S, B> {
        // A handle is `Send` and `Sync`; the bounds on `S` are checked
        // above.
        self.members_in(move |cx: &Cx<M, B>| cx[input].clone())
    }

    /// `members`, its bounds checked by the caller.
    #[cfg_attr(feature = "diagnostics", track_caller)]
    fn members_in<K: Ord + Clone, S: MemberSet<K>, F: Fn(&Cx<M, B>) -> S>(&mut self, source: F) -> Members<K, S, B> {
        let ran = Arc::new(AtomicBool::new(false));
        let mark = ran.clone();
        // `Holds<M>` whenever `source` is (an `Arc<AtomicBool>` is `Send`).
        let source = self.derive_in(move |cx: &Cx<M, B>| { mark.store(true, Ordering::Release); source(cx) });
        // As `which`'s: unbounded, a handle is `Send`, `Sync`, and as
        // long-lived as the brand.
        self.before_write();
        // The set now, computed (`derive_now` makes the cell dirty).
        self.fetch(source.id);
        let last = UnsafeCell::new(self.derived_value::<S>(source.id).clone());
        ran.store(false, Ordering::Relaxed);
        let col = Box::new(DerivedCol::<Keys<K>, bool, MembersTask<K, S>> { space: Keys::new(), vals: Chunks::new(), task: MembersTask { source: source.id, last, ran, early: Early::default(), _key: PhantomData } });
        let fam = self.new_fam(Kind::Member, col);
        self.g.get_mut().fams[fam as usize].transient = true;
        // Settled with the `which` families (the list is of families with
        // a settle).
        self.g.get_mut().whiches.push(fam);
        Members { source, is: Family::at(id(fam, WHOLE), self) }
    }
}
