//! Inherited style attributes (`docs/history/FRAMEWORK.md` §8.2), verified with Verus
//! (`ui/proofs/repaint.rs` includes this file).
//!
//! An inherited attribute gives every element a value computed from the
//! value its parent passes down and its own inputs, by one equation:
//!
//! ```text
//! value(n) = step(passed(n), n)
//! passed(n) = value(parent(n)), or `root` at the root
//! ```
//!
//! Layout rules (`graph::RulesNode`) and the inherited text style
//! (`style::ResolvedText`) are such attributes. Their values live in a
//! cache that holds values only for some elements, filled on demand:
//!
//! - `resolve` reads a value: it climbs to the nearest element whose value
//!   is cached (or past the root) and folds `step` back down, caching every
//!   value on the way. It returns `value(n)` exactly.
//! - `edited` is the reference update for tests and proofs. The live scene
//!   propagates changes through its projection. Only values in the edited
//!   element's subtree can change (`outside`). If its own value comes out
//!   the same, none changes (`cutoff`), and the cache stays as it is;
//!   otherwise the subtree's cached values are dropped.
//!
//! Both keep the cache `sound`: every cached value is the element's
//! value, and an element is cached only with its parent. The element tree
//! implements `Inherit` in `graph/rules.rs`, as a trusted boundary: its `step_of`
//! is the equation, its `same` is equality of values as every reader reads
//! them, and its `forget_below` drops exactly a subtree's entries.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use alloc::vec::Vec;
#[allow(unused_imports)]
use crate::memory::VecMemory;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {

/// An element tree with one inherited attribute, as the proofs see it.
pub trait Inheritance {
    type Id;
    type Value;
    /// The element's parent, if any.
    spec fn parent(&self, n: Self::Id) -> Option<Self::Id>;
    /// Decreases from an element to its parent.
    spec fn depth(&self, n: Self::Id) -> nat;
    /// What the root inherits.
    spec fn root(&self) -> Self::Value;
    /// The equation: the element's value from what its parent passes down
    /// and its own inputs.
    spec fn step(&self, passed: Self::Value, n: Self::Id) -> Self::Value;

    proof fn parent_depth(&self, n: Self::Id)
        ensures self.parent(n) matches Some(p) ==> self.depth(p) < self.depth(n);
}

/// A cache of values, as the proofs see it.
pub trait CacheView<K, V> {
    spec fn view(&self) -> Map<K, V>;
}

/// The element's value.
pub open spec fn value<T: Inheritance>(t: T, n: T::Id) -> T::Value
    decreases t.depth(n)
{
    match t.parent(n) {
        Some(p) => if t.depth(p) < t.depth(n) { t.step(value(t, p), n) } else { t.step(t.root(), n) },
        None => t.step(t.root(), n),
    }
}

/// What the element's parent passes down to it.
pub open spec fn passed<T: Inheritance>(t: T, n: T::Id) -> T::Value {
    match t.parent(n) {
        Some(p) => value(t, p),
        None => t.root(),
    }
}

/// `n` is `e` or lies in its subtree.
pub open spec fn below<T: Inheritance>(t: T, n: T::Id, e: T::Id) -> bool
    decreases t.depth(n)
{
    n == e || match t.parent(n) {
        Some(p) => t.depth(p) < t.depth(n) && below(t, p, e),
        None => false,
    }
}

/// Every cached value is the element's value, and an element is cached
/// only with its parent.
pub open spec fn sound<T: Inheritance>(t: T, c: Map<T::Id, T::Value>) -> bool {
    forall|n: T::Id| #[trigger] c.contains_key(n) ==> {
        &&& c[n] == value(t, n)
        &&& t.parent(n) matches Some(p) ==> c.contains_key(p)
    }
}

/// `b` is `a` after an edit of `e`'s inputs: the same tree, and the same
/// equation at every other element.
pub open spec fn differs_at<T: Inheritance>(a: T, b: T, e: T::Id) -> bool {
    &&& forall|n: T::Id| #[trigger] a.parent(n) == b.parent(n)
    &&& forall|n: T::Id| #[trigger] a.depth(n) == b.depth(n)
    &&& a.root() == b.root()
    &&& forall|v: T::Value, n: T::Id| n != e ==> #[trigger] a.step(v, n) == b.step(v, n)
}

pub proof fn value_unfold<T: Inheritance>(t: T, n: T::Id)
    ensures value(t, n) == t.step(passed(t, n), n),
{
    t.parent_depth(n);
}

/// An ancestor lies above everything in its subtree.
pub proof fn below_depth<T: Inheritance>(t: T, n: T::Id, e: T::Id)
    requires below(t, n, e),
    ensures t.depth(e) <= t.depth(n),
    decreases t.depth(n)
{
    if n != e {
        let p = t.parent(n)->Some_0;
        below_depth(t, p, e);
    }
}

/// `below` reads only parents and depths.
pub proof fn below_agrees<T: Inheritance>(a: T, b: T, e: T::Id, n: T::Id)
    requires
        forall|m: T::Id| #[trigger] a.parent(m) == b.parent(m),
        forall|m: T::Id| #[trigger] a.depth(m) == b.depth(m),
    ensures below(a, n, e) == below(b, n, e),
    decreases a.depth(n)
{
    if n != e {
        if let Some(p) = a.parent(n) {
            if a.depth(p) < a.depth(n) {
                below_agrees(a, b, e, p);
            }
        }
    }
}

/// An edit changes no value outside the edited element's subtree.
pub proof fn outside<T: Inheritance>(a: T, b: T, e: T::Id, n: T::Id)
    requires differs_at(a, b, e), !below(a, n, e),
    ensures value(a, n) == value(b, n),
    decreases a.depth(n)
{
    a.parent_depth(n);
    b.parent_depth(n);
    value_unfold(a, n);
    value_unfold(b, n);
    assert(a.parent(n) == b.parent(n));
    if let Some(p) = a.parent(n) {
        outside(a, b, e, p);
    }
    assert(a.step(passed(a, n), n) == b.step(passed(a, n), n));
}

/// Early cutoff: an edit that leaves the edited element's value as it was
/// changes no value at all.
pub proof fn cutoff<T: Inheritance>(a: T, b: T, e: T::Id, n: T::Id)
    requires differs_at(a, b, e), value(a, e) == value(b, e),
    ensures value(a, n) == value(b, n),
    decreases a.depth(n)
{
    if n != e {
        a.parent_depth(n);
        b.parent_depth(n);
        value_unfold(a, n);
        value_unfold(b, n);
        assert(a.parent(n) == b.parent(n));
        if let Some(p) = a.parent(n) {
            cutoff(a, b, e, p);
        }
        assert(a.step(passed(a, n), n) == b.step(passed(a, n), n));
    }
}

/// In a sound cache, an element of a subtree is cached only with the
/// subtree's root.
pub proof fn cached_above<T: Inheritance>(t: T, c: Map<T::Id, T::Value>, d: T::Id, e: T::Id)
    requires sound(t, c), c.contains_key(d), below(t, d, e),
    ensures c.contains_key(e),
    decreases t.depth(d)
{
    if d != e {
        let p = t.parent(d)->Some_0;
        cached_above(t, c, p, e);
    }
}

/// Caching an element's value, with its parent cached, keeps a cache sound.
pub proof fn put_sound<T: Inheritance>(t: T, c: Map<T::Id, T::Value>, x: T::Id, v: T::Value)
    requires
        sound(t, c),
        v == value(t, x),
        t.parent(x) matches Some(p) ==> c.contains_key(p),
    ensures sound(t, c.insert(x, v)),
{
    assert forall|n: T::Id| #[trigger] c.insert(x, v).contains_key(n) implies {
        &&& c.insert(x, v)[n] == value(t, n)
        &&& t.parent(n) matches Some(p) ==> c.insert(x, v).contains_key(p)
    } by {
        if n != x {
            assert(c.contains_key(n));
        }
    }
}

/// An empty cache is sound (what a change of `root` leaves).
pub proof fn empty_sound<T: Inheritance>(t: T)
    ensures sound(t, Map::empty()),
{
}

/// Where `resolve` stops climbing: `n` itself is cached, or the last
/// element of the chain is the root or has its parent cached, and `above`
/// is what that element's parent passes down.
pub open spec fn top<T: Inheritance>(t: T, c: Map<T::Id, T::Value>, chain: Seq<T::Id>, n: T::Id, above: T::Value) -> bool {
    if chain.len() == 0 {
        c.contains_key(n) && above == value(t, n)
    } else {
        &&& above == passed(t, chain.last())
        &&& t.parent(chain.last()) matches Some(p) ==> c.contains_key(p)
    }
}

/// Each element of the chain is the previous one's parent.
pub open spec fn climbs<T: Inheritance>(t: T, chain: Seq<T::Id>, n: T::Id) -> bool {
    &&& chain.len() > 0 ==> chain[0] == n
    &&& forall|i: int| 0 <= i < chain.len() - 1 ==> #[trigger] t.parent(chain[i]) == Some(chain[i + 1])
}

/// The cache only grew: every entry it had is still there, unchanged.
pub open spec fn grew<K, V>(before: Map<K, V>, after: Map<K, V>) -> bool {
    forall|k: K| #[trigger] before.contains_key(k) ==> after.contains_key(k) && after[k] == before[k]
}

} // verus!

/// The executable side of a cache of values.
#[cfg(verus_keep_ghost)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub trait Cache<K, V>: CacheView<K, V> + Sized {
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures r == (if self.view().contains_key(k) { Some(self.view()[k]) } else { None }),
        no_unwind
    ))]
    fn get(&self, k: K) -> Option<V>;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures final(self).view() == old(self).view().insert(k, v),
        no_unwind
    ))]
    fn put(&mut self, k: K, v: V);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures final(self).view() == old(self).view().remove(k),
        no_unwind
    ))]
    fn remove(&mut self, k: K);
}

/// The executable side of a cache of values.
#[cfg(not(verus_keep_ghost))]
pub trait Cache<K, V> {
    /// The cached value, if any.
    fn get(&self, k: K) -> Option<V>;
    /// Cache `v` for `k`.
    fn put(&mut self, k: K, v: V);
    /// Drop `k`'s value.
    #[cfg(test)]
    fn remove(&mut self, k: K);
}

/// The executable side of an inherited attribute: the element tree, its
/// equation, and equality of values.
#[cfg(verus_keep_ghost)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub trait Inherit: Inheritance + Sized {
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == self.parent(n), no_unwind))]
    fn parent_of(&self, n: Self::Id) -> Option<Self::Id>;
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == self.root(), no_unwind))]
    fn root_value(&self) -> Self::Value;
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == self.step(passed, n), no_unwind))]
    fn step_of(&self, passed: Self::Value, n: Self::Id) -> Self::Value;
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (a == b), no_unwind))]
    fn same(&self, a: Self::Value, b: Self::Value) -> bool;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures
            forall|k: Self::Id| #[trigger] final(cache).view().contains_key(k)
                == (old(cache).view().contains_key(k) && !below(*self, k, e)),
            forall|k: Self::Id| #[trigger] final(cache).view().contains_key(k)
                ==> final(cache).view()[k] == old(cache).view()[k],
        no_unwind
    ))]
    fn forget_below<C: Cache<Self::Id, Self::Value>>(&self, cache: &mut C, e: Self::Id);
}

/// The executable side of an inherited attribute: the element tree, its
/// equation, and equality of values.
#[cfg(not(verus_keep_ghost))]
pub trait Inherit {
    type Id: Copy;
    type Value: Copy;
    /// The element's parent, if any.
    fn parent_of(&self, n: Self::Id) -> Option<Self::Id>;
    /// What the root inherits.
    fn root_value(&self) -> Self::Value;
    /// The equation: the element's value from what its parent passes down.
    fn step_of(&self, passed: Self::Value, n: Self::Id) -> Self::Value;
    /// Whether two values are equal, as every reader of them reads them.
    #[cfg(test)]
    fn same(&self, a: Self::Value, b: Self::Value) -> bool;
    /// Drop the cached values of `e`'s subtree, `e` included.
    #[cfg(test)]
    fn forget_below<C: Cache<Self::Id, Self::Value>>(&self, cache: &mut C, e: Self::Id);
}

/// `n`'s value, from the cache or resolved down from its nearest cached
/// ancestor (or the root), caching every value on the way.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires sound(*t, old(cache).view()),
    ensures
        sound(*t, final(cache).view()),
        grew(old(cache).view(), final(cache).view()),
        final(cache).view().contains_key(n),
        r == value(*t, n),
    no_unwind
))]
pub fn resolve<M: VecMemory, T: Inherit, C: Cache<T::Id, T::Value>>(t: &T, cache: &mut C, n: T::Id) -> T::Value
where
    T::Id: Copy,
    T::Value: Copy,
{
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost c0 = cache.view(); }
    // Up to the nearest cached element, or past the root.
    let mut chain: Vec<T::Id> = M::empty();
    let mut at = n;
    let mut above = t.root_value();
    let mut climbing = true;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            cache.view() == c0,
            sound(*t, c0),
            climbs(*t, chain@, n),
            forall|i: int| 0 <= i < chain@.len() ==> !c0.contains_key(#[trigger] chain@[i]),
            climbing ==> above == t.root(),
            climbing ==> (chain@.len() == 0 ==> at == n),
            climbing ==> (chain@.len() > 0 ==> t.parent(chain@.last()) == Some(at)),
            !climbing ==> top(*t, c0, chain@, n, above),
        decreases if climbing { t.depth(at) + 1 } else { 0 }
    ))]
    while climbing {
        match cache.get(at) {
            Some(v) => {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(c0.contains_key(at));
                    assert(v == value(*t, at));
                    if chain@.len() > 0 {
                        assert(passed(*t, chain@.last()) == value(*t, at));
                    }
                }
                above = v;
                climbing = false;
            }
            None => {
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost before = chain@; }
                M::append(&mut chain, at);
                #[cfg(verus_keep_ghost)]
                proof! {
                    t.parent_depth(at);
                    assert(chain@.last() == at);
                    assert forall|i: int| 0 <= i < chain@.len() - 1 implies #[trigger] t.parent(chain@[i]) == Some(chain@[i + 1]) by {
                        if i < before.len() - 1 {
                            assert(chain@[i] == before[i] && chain@[i + 1] == before[i + 1]);
                        } else {
                            assert(chain@[i] == before.last());
                        }
                    }
                }
                match t.parent_of(at) {
                    Some(p) => at = p,
                    None => climbing = false,
                }
            }
        }
    }
    // Down again: each value from the one above it, cached as it comes.
    let mut i = chain.len();
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= chain@.len(),
            sound(*t, cache.view()),
            grew(c0, cache.view()),
            climbs(*t, chain@, n),
            forall|j: int| i <= j < chain@.len() ==> cache.view().contains_key(#[trigger] chain@[j]),
            forall|j: int| 0 <= j < chain@.len() ==> !c0.contains_key(#[trigger] chain@[j]),
            i == chain@.len() ==> top(*t, c0, chain@, n, above),
            i < chain@.len() ==> above == value(*t, chain@[i as int]),
        decreases i
    ))]
    while i > 0 {
        i -= 1;
        let x = chain[i];
        let v = t.step_of(above, x);
        #[cfg(verus_keep_ghost)]
        proof! {
            value_unfold(*t, x);
            if i + 1 < chain@.len() {
                assert(t.parent(chain@[i as int]) == Some(chain@[i + 1]));
                assert(cache.view().contains_key(chain@[i + 1]));
            } else {
                assert(x == chain@.last());
                if let Some(p) = t.parent(x) {
                    assert(c0.contains_key(p));
                }
            }
            put_sound(*t, cache.view(), x, v);
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost c1 = cache.view(); }
        cache.put(x, v);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(!c0.contains_key(x));
            assert forall|k: T::Id| #[trigger] c0.contains_key(k) implies cache.view().contains_key(k) && cache.view()[k] == c0[k] by {
                assert(c1.contains_key(k));
            }
            assert forall|j: int| i <= j < chain@.len() implies cache.view().contains_key(#[trigger] chain@[j]) by {
                if j > i {
                    assert(c1.contains_key(chain@[j]));
                }
            }
        }
        above = v;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        if chain@.len() > 0 {
            assert(chain@[0] == n);
        }
    }
    above
}

/// Follow an edit of `e`'s inputs: `t` is the tree after it, and the cache
/// was sound before it (`before`). Recompute `e`'s value from its parent's;
/// if it is unchanged, so is every value (early cutoff, `cutoff`), and the
/// cache stays. Otherwise drop the cached values of `e`'s subtree, the only
/// values that can have changed (`outside`). Returns whether values may
/// have changed: `false` means none did. Without a cached value for `e`
/// there is nothing to compare with, and it answers `true`.
#[cfg(any(test, verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(changed =>
    requires sound(before@, old(cache).view()), differs_at(before@, *t, e),
    ensures
        sound(*t, final(cache).view()),
        !changed ==> final(cache).view() == old(cache).view(),
        !changed ==> forall|n: T::Id| #[trigger] value(*t, n) == value(before@, n),
    no_unwind
))]
pub fn edited<T: Inherit, C: Cache<T::Id, T::Value>>(
    t: &T,
    cache: &mut C,
    e: T::Id,
    #[cfg(verus_keep_ghost)] before: Ghost<T>,
) -> bool
where
    T::Id: Copy,
    T::Value: Copy,
{
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost c0 = cache.view(); let ghost b = before@; }
    let Some(old) = cache.get(e) else {
        // Nothing in its subtree is cached.
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|k: T::Id| #[trigger] c0.contains_key(k) implies {
                &&& c0[k] == value(*t, k)
                &&& t.parent(k) matches Some(p) ==> c0.contains_key(p)
            } by {
                if below(b, k, e) {
                    cached_above(b, c0, k, e);
                }
                outside(b, *t, e, k);
            }
        }
        return true;
    };
    let passed = match t.parent_of(e) {
        None => t.root_value(),
        Some(p) => match cache.get(p) {
            Some(v) => v,
            None => {
                // Never: a cached element's parent is cached.
                t.forget_below(cache, e);
                #[cfg(verus_keep_ghost)]
                proof! { assert(false); }
                return true;
            }
        },
    };
    let fresh = t.step_of(passed, e);
    #[cfg(verus_keep_ghost)]
    proof! {
        value_unfold(*t, e);
        b.parent_depth(e);
        if let Some(p) = t.parent(e) {
            if below(b, p, e) {
                below_depth(b, p, e);
            }
            outside(b, *t, e, p);
        }
        assert(fresh == value(*t, e));
        assert(old == value(b, e));
    }
    if t.same(fresh, old) {
        // Its value is as it was: so is every value.
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|k: T::Id| #[trigger] c0.contains_key(k) implies {
                &&& c0[k] == value(*t, k)
                &&& t.parent(k) matches Some(p) ==> c0.contains_key(p)
            } by {
                cutoff(b, *t, e, k);
            }
            assert forall|n: T::Id| #[trigger] value(*t, n) == value(b, n) by {
                cutoff(b, *t, e, n);
            }
        }
        false
    } else {
        t.forget_below(cache, e);
        #[cfg(verus_keep_ghost)]
        proof! {
            let c = cache.view();
            assert forall|k: T::Id| #[trigger] c.contains_key(k) implies {
                &&& c[k] == value(*t, k)
                &&& t.parent(k) matches Some(p) ==> c.contains_key(p)
            } by {
                below_agrees(b, *t, e, k);
                outside(b, *t, e, k);
                if let Some(p) = t.parent(k) {
                    t.parent_depth(k);
                    below_agrees(b, *t, e, p);
                    // Its parent outside the subtree too (else it would be in it).
                    assert(!below(*t, p, e));
                    assert(c.contains_key(p));
                }
            }
        }
        true
    }
}
