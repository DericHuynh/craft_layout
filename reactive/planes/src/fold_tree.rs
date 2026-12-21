//! The reference point-update tree for testing the batched fold. Slot `s`'s item
//! at leaf `cap + s` (absent: `None`), each node the join of its children
//! (`join`: an absent side gives the other), so a change is O(log n) and
//! `op` needs no inverse.
//!
//! Verified as shipped (`verus/shipped.rs`): for any `op` whose results
//! are an associative function `f`, `set` keeps every node the join of its
//! children and the leaves the slots' items (grown, absent, to the next
//! power of two past the slot), and `root` is the fold of the leaves in
//! slot order.
#![allow(unexpected_cfgs)]

#[cfg(any(test, verus_keep_ghost))]
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A segment tree: leaf `s` the item of slot `s`, each node its children
/// combined.
#[cfg(any(test, verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Tree<T> { pub(crate) cap: usize, pub(crate) nodes: Vec<Option<T>> }

#[cfg(any(test, verus_keep_ghost))]
impl<T> Default for Tree<T> { fn default() -> Self { Tree { cap: 0, nodes: Vec::new() } } }

/// `a` and `b` combined by `op`; an absent side gives the other.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires clones_equal::<T>(), op_ok::<T, O>(*op),
    ensures r == join_spec(op_fn(*op), *a, *b),
))]
pub(crate) fn join<T: Clone, O: Fn(&T, &T) -> T>(a: &Option<T>, b: &Option<T>, op: &O) -> Option<T> {
    #[cfg(verus_keep_ghost)]
    proof! { reveal(clones_equal); reveal(op_is); let f = choose|f: spec_fn(T, T) -> T| op_is(*op, f); }
    match (a, b) { (Some(a), Some(b)) => Some(op(a, b)), (Some(a), None) => Some(a.clone()), (None, Some(b)) => Some(b.clone()), (None, None) => None }
}

#[cfg(any(test, verus_keep_ghost))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<T: Clone> Tree<T> {
    /// Slot `s`'s item `v` (absent: `None`); grown to fit, the nodes above
    /// it joined again.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires ok(op_fn(*op), *old(self)), s < 0x1000_0000, old(self).cap < 0x1000_0000, clones_equal::<T>(), op_ok::<T, O>(*op),
        ensures ok(op_fn(*op), *final(self)), final(self).cap > s, final(self).cap < 0x2000_0000,
            leaves(*final(self)) == grown(leaves(*old(self)), final(self).cap as int).update(s as int, v),
    ))]
    pub(crate) fn set<O: Fn(&T, &T) -> T>(&mut self, s: usize, v: Option<T>, op: &O) {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost f = op_fn(*op); }
        // Doubled to fit: the leaves moved, the nodes made again.
        if s >= self.cap { self.grow(s, op); }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = leaves(*self); let ghost before_nodes = self.nodes@; }
        let i = self.cap + s;
        self.nodes[i] = v;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(leaves(*self) =~= before.update(s as int, v));
            reveal(joined_at);
            assert forall|j: int| 1 <= j < self.cap && !above(j, i as int) implies #[trigger] joined_at(f, self.nodes@, j) by {
                if 2 * j == i as int || 2 * j + 1 == i as int { lemma_above_step(j, i as int); }
                assert(joined_at(f, before_nodes, j));
            }
        }
        self.climb(i, op);
    }

    /// Grown to the next power of two past `s`: the leaves moved, new ones
    /// absent, every node joined again.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires ok(op_fn(*op), *old(self)), s < 0x1000_0000, old(self).cap <= s, clones_equal::<T>(), op_ok::<T, O>(*op),
        ensures ok(op_fn(*op), *final(self)), final(self).cap > s, final(self).cap < 0x2000_0000,
            leaves(*final(self)) == grown(leaves(*old(self)), final(self).cap as int),
    ))]
    fn grow<O: Fn(&T, &T) -> T>(&mut self, s: usize, op: &O) {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost f = op_fn(*op); }
        // The next power of two past `s` (`(s + 1).next_power_of_two()`).
        let mut cap: usize = 1;
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost mut h: nat = 0; }
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant cap as int == pow2(h), 1 <= cap <= 0x2000_0000, s < 0x1000_0000, cap < 2 * (s + 1),
            decreases 0x2000_0000 - cap,
        ))]
        while cap < s + 1 {
            cap = cap * 2;
            #[cfg(verus_keep_ghost)]
            proof! { h = h + 1; }
        }
        let mut nodes: Vec<Option<T>> = Vec::new();
        let mut k = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant k <= 2 * cap, nodes.len() == k, forall|j: int| 0 <= j < k ==> #[trigger] nodes@[j] == None::<T>, cap <= 0x2000_0000,
            decreases 2 * cap - k,
        ))]
        while k < 2 * cap {
            nodes.push(None);
            k += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost old_leaves = leaves(*self); }
        // The leaves moved (split off the old nodes, the last first).
        let n = self.cap;
        let mut old: Vec<Option<T>> = self.nodes.split_off(n);
        let mut i = n;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                i <= n, n <= s, s < cap, nodes.len() == 2 * cap, old.len() == i, old_leaves.len() == n,
                forall|j: int| 0 <= j < i ==> #[trigger] old@[j] == old_leaves[j],
                forall|j: int| cap <= j < 2 * cap ==> #[trigger] nodes@[j] == (if i <= j - cap < n { old_leaves[j - cap] } else { None::<T> }),
            decreases i,
        ))]
        while i > 0 {
            i -= 1;
            let leaf = old.pop().unwrap();
            nodes[cap + i] = leaf;
        }
        #[cfg(verus_keep_ghost)]
        proof! { assert(nodes@.subrange(cap as int, 2 * cap as int) =~= grown(old_leaves, cap as int)); }
        let mut i = cap;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                1 <= i <= cap, nodes.len() == 2 * cap, f == op_fn(*op), clones_equal::<T>(), op_ok::<T, O>(*op),
                forall|j: int| i <= j < cap ==> #[trigger] joined_at(f, nodes@, j),
                nodes@.subrange(cap as int, 2 * cap as int) == grown(old_leaves, cap as int),
            decreases i,
        ))]
        while i > 1 {
            i -= 1;
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost n0 = nodes@; }
            let joined = join(&nodes[2 * i], &nodes[2 * i + 1], op);
            nodes[i] = joined;
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(nodes@.subrange(cap as int, 2 * cap as int) =~= grown(old_leaves, cap as int));
                reveal(joined_at);
                assert forall|j: int| i <= j < cap implies #[trigger] joined_at(f, nodes@, j) by {
                    if j > i as int { assert(joined_at(f, n0, j)); }
                }
            }
        }
        self.cap = cap;
        self.nodes = nodes;
        #[cfg(verus_keep_ghost)]
        proof! { assert(is_pow2(self.cap as int)); }
    }

    /// From leaf `i`, the nodes above it joined again, to the root.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires is_pow2(old(self).cap as int), old(self).nodes.len() == 2 * old(self).cap, old(self).cap <= i < 2 * old(self).cap,
            old(self).cap < 0x2000_0000, ok_but(op_fn(*op), *old(self), i as int), clones_equal::<T>(), op_ok::<T, O>(*op),
        ensures ok(op_fn(*op), *final(self)), final(self).cap == old(self).cap, leaves(*final(self)) == leaves(*old(self)),
    ))]
    fn climb<O: Fn(&T, &T) -> T>(&mut self, i: usize, op: &O) {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost f = op_fn(*op); }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost l0 = leaves(*self); }
        let mut i = i;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                f == op_fn(*op), ok_but(f, *self, i as int), clones_equal::<T>(), op_ok::<T, O>(*op), 1 <= i < 2 * self.cap, is_pow2(self.cap as int), self.nodes.len() == 2 * self.cap,
                self.cap == old(self).cap, leaves(*self) == l0, self.cap < 0x2000_0000,
            decreases i,
        ))]
        while i > 1 {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost (c, n0) = (i as int, self.nodes@); }
            i /= 2;
            let joined = join(&self.nodes[2 * i], &self.nodes[2 * i + 1], op);
            self.nodes[i] = joined;
            #[cfg(verus_keep_ghost)]
            proof! { lemma_climb_step(f, n0, self.nodes@, self.cap as int, c, i as int); assert(leaves(*self) =~= l0); }
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|j: int| 1 <= j < self.cap implies #[trigger] joined_at(f, self.nodes@, j) by {
                lemma_above_step(j, 1);
            }
        }
    }

    /// The items combined in slot order (none for no items).
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures forall|f: spec_fn(T, T) -> T| assoc(f) && #[trigger] ok(f, *self) ==> deref(r) == fold(f, leaves(*self)),
    ))]
    pub(crate) fn root(&self) -> Option<&T> {
        if self.nodes.len() > 1 {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|f: spec_fn(T, T) -> T| assoc(f) && #[trigger] ok(f, *self) implies self.nodes@[1] == fold(f, leaves(*self)) by {
                    lemma_root(f, self.nodes@, self.cap as int);
                }
            }
            self.nodes[1].as_ref()
        } else {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|f: spec_fn(T, T) -> T| assoc(f) && #[trigger] ok(f, *self) implies fold(f, leaves(*self)) == None::<T> by {
                    assert(leaves(*self) =~= Seq::<Option<T>>::empty());
                }
            }
            None
        }
    }
}

#[cfg(verus_keep_ghost)]
verus! {

/// The item a reference points at.
pub open spec fn deref<T>(r: Option<&T>) -> Option<T> { match r { Some(x) => Some(*x), None => None } }

/// `T`'s clones equal what they cloned.
#[verifier::opaque]
#[verifier::prophetic]
pub open spec fn clones_equal<T: Clone>() -> bool { forall|a: T, b: T| #[trigger] call_ensures(T::clone, (&a,), b) ==> a == b }

/// `op` computes some function.
#[verifier::prophetic]
pub open spec fn op_ok<T, O: Fn(&T, &T) -> T>(op: O) -> bool { exists|f: spec_fn(T, T) -> T| op_is(op, f) }
/// The function `op` computes.
#[verifier::prophetic]
pub open spec fn op_fn<T, O: Fn(&T, &T) -> T>(op: O) -> spec_fn(T, T) -> T { choose|f: spec_fn(T, T) -> T| op_is(op, f) }

/// `op` computes `f`.
#[verifier::opaque]
#[verifier::prophetic]
pub open spec fn op_is<T, O: Fn(&T, &T) -> T>(op: O, f: spec_fn(T, T) -> T) -> bool {
    &&& forall|a: &T, b: &T| #[trigger] op.requires((a, b))
    &&& forall|a: &T, b: &T, r: T| #[trigger] op.ensures((a, b), r) ==> r == f(*a, *b)
}

#[verifier::opaque]
pub open spec fn assoc<T>(f: spec_fn(T, T) -> T) -> bool { forall|a: T, b: T, c: T| #[trigger] f(f(a, b), c) == f(a, f(b, c)) }

pub open spec fn join_spec<T>(f: spec_fn(T, T) -> T, a: Option<T>, b: Option<T>) -> Option<T> {
    match (a, b) { (Some(x), Some(y)) => Some(f(x, y)), (Some(x), None) => Some(x), (None, Some(y)) => Some(y), (None, None) => None }
}

/// The items present, combined left to right.
pub open spec fn fold<T>(f: spec_fn(T, T) -> T, s: Seq<Option<T>>) -> Option<T> decreases s.len() {
    if s.len() == 0 { None } else { join_spec(f, fold(f, s.drop_last()), s.last()) }
}

pub open spec fn pow2(k: nat) -> int decreases k { if k == 0 { 1 } else { 2 * pow2((k - 1) as nat) } }
pub open spec fn is_pow2(c: int) -> bool { exists|h: nat| pow2(h) == c }

/// Node `j` is its children joined (opaque: a trigger that instantiating
/// never makes, so the solver does not walk `j`, `2 j`, `4 j`, …).
#[verifier::opaque]
pub open spec fn joined_at<T>(f: spec_fn(T, T) -> T, nodes: Seq<Option<T>>, j: int) -> bool { nodes[j] == join_spec(f, nodes[2 * j], nodes[2 * j + 1]) }

pub open spec fn joined<T>(f: spec_fn(T, T) -> T, nodes: Seq<Option<T>>, cap: int) -> bool {
    forall|j: int| 1 <= j < cap ==> #[trigger] joined_at(f, nodes, j)
}

pub(crate) open spec fn ok<T>(f: spec_fn(T, T) -> T, t: Tree<T>) -> bool {
    (t.cap == 0 && t.nodes.len() == 0) || (is_pow2(t.cap as int) && t.nodes.len() == 2 * t.cap && joined(f, t.nodes@, t.cap as int))
}

pub(crate) open spec fn leaves<T>(t: Tree<T>) -> Seq<Option<T>> { t.nodes@.subrange(t.cap as int, 2 * t.cap as int) }

/// The leaves grown to `cap`, the new ones absent.
pub open spec fn grown<T>(l: Seq<Option<T>>, cap: int) -> Seq<Option<T>> {
    if cap <= l.len() { l } else { l + Seq::new((cap - l.len()) as nat, |j: int| None::<T>) }
}

/// `j` is above node `i` (an ancestor).
#[verifier::opaque]
pub open spec fn above(j: int, i: int) -> bool decreases i { if i <= 1 { false } else { j == i / 2 || above(j, i / 2) } }

pub proof fn lemma_above_step(j: int, i: int) ensures above(j, i) == (i > 1 && (j == i / 2 || above(j, i / 2))) {
    reveal_with_fuel(above, 2);
}

/// Joined but the nodes above `i`.
pub(crate) open spec fn ok_but<T>(f: spec_fn(T, T) -> T, t: Tree<T>, i: int) -> bool {
    forall|j: int| 1 <= j < t.cap && !above(j, i) ==> #[trigger] joined_at(f, t.nodes@, j)
}

/// A climb step: node `c / 2` joined again; only nodes above it are left.
pub proof fn lemma_climb_step<T>(f: spec_fn(T, T) -> T, n0: Seq<Option<T>>, n1: Seq<Option<T>>, cap: int, c: int, i: int)
    requires
        2 <= c < 2 * cap, i == c / 2, n0.len() == 2 * cap, n1 == n0.update(i, join_spec(f, n0[2 * i], n0[2 * i + 1])),
        forall|j: int| 1 <= j < cap && !above(j, c) ==> #[trigger] joined_at(f, n0, j),
    ensures forall|j: int| 1 <= j < cap && !above(j, i) ==> #[trigger] joined_at(f, n1, j),
{
    reveal(joined_at);
    assert forall|j: int| 1 <= j < cap && !above(j, i) implies #[trigger] joined_at(f, n1, j) by {
        lemma_above_step(j, c);
        if j != i {
            assert(!above(j, c));
            assert(joined_at(f, n0, j));
            if 2 * j == i || 2 * j + 1 == i { lemma_above_step(j, i); }
            assert(n1[j] == n0[j] && n1[2 * j] == n0[2 * j] && n1[2 * j + 1] == n0[2 * j + 1]);
        } else {
            assert(n1[2 * i] == n0[2 * i] && n1[2 * i + 1] == n0[2 * i + 1]);
        }
    }
}

// ------------------------------------------------------------ the root

pub proof fn lemma_join_assoc<T>(f: spec_fn(T, T) -> T, a: Option<T>, b: Option<T>, c: Option<T>)
    requires assoc(f),
    ensures join_spec(f, join_spec(f, a, b), c) == join_spec(f, a, join_spec(f, b, c)),
{
    reveal(assoc);
    if a.is_some() && b.is_some() && c.is_some() { assert(f(f(a.unwrap(), b.unwrap()), c.unwrap()) == f(a.unwrap(), f(b.unwrap(), c.unwrap()))); }
}

/// Neighbours joined in pairs.
pub open spec fn pairs<T>(f: spec_fn(T, T) -> T, s: Seq<Option<T>>) -> Seq<Option<T>> {
    Seq::new((s.len() / 2) as nat, |k: int| join_spec(f, s[2 * k], s[2 * k + 1]))
}

/// Joining in pairs keeps the fold.
pub proof fn lemma_pairs<T>(f: spec_fn(T, T) -> T, s: Seq<Option<T>>)
    requires assoc(f), s.len() % 2 == 0,
    ensures fold(f, pairs(f, s)) == fold(f, s),
    decreases s.len()
{
    if s.len() > 0 {
        let t = s.subrange(0, s.len() - 2);
        let (a, b) = (s[s.len() - 2], s[s.len() - 1]);
        lemma_pairs(f, t);
        let ps = pairs(f, s);
        assert(ps.len() == pairs(f, t).len() + 1);
        assert(ps.drop_last() =~= pairs(f, t));
        assert(ps.last() == join_spec(f, a, b));
        assert(fold(f, ps) == join_spec(f, fold(f, pairs(f, t)), join_spec(f, a, b)));
        assert(s.drop_last() =~= t.push(a));
        assert(s.last() == b);
        assert(t.push(a).drop_last() =~= t);
        assert(t.push(a).last() == a);
        assert(fold(f, t.push(a)) == join_spec(f, fold(f, t), a));
        assert(fold(f, s) == join_spec(f, fold(f, s.drop_last()), b));
        lemma_join_assoc(f, fold(f, t), a, b);
    } else {
        assert(pairs(f, s) =~= Seq::<Option<T>>::empty());
    }
}

/// Level `p` (nodes `p .. 2 p`) is level `2 p` joined in pairs.
pub proof fn lemma_level<T>(f: spec_fn(T, T) -> T, nodes: Seq<Option<T>>, cap: int, p: int)
    requires joined(f, nodes, cap), nodes.len() == 2 * cap, 1 <= p, 2 * p <= cap,
    ensures nodes.subrange(p, 2 * p) == pairs(f, nodes.subrange(2 * p, 4 * p)),
{
    assert forall|k: int| 0 <= k < p implies #[trigger] nodes.subrange(p, 2 * p)[k] == pairs(f, nodes.subrange(2 * p, 4 * p))[k] by {
        assert(joined_at(f, nodes, p + k));
        reveal(joined_at);
        assert(nodes[p + k] == join_spec(f, nodes[2 * (p + k)], nodes[2 * (p + k) + 1]));
    }
    assert(nodes.subrange(p, 2 * p) =~= pairs(f, nodes.subrange(2 * p, 4 * p)));
}

/// From level `2^d` down to the leaves (level `cap = 2^h`), the fold is
/// the same.
pub proof fn lemma_levels<T>(f: spec_fn(T, T) -> T, nodes: Seq<Option<T>>, h: nat, d: nat)
    requires assoc(f), joined(f, nodes, pow2(h)), nodes.len() == 2 * pow2(h), d <= h,
    ensures fold(f, nodes.subrange(pow2(d), 2 * pow2(d))) == fold(f, nodes.subrange(pow2(h), 2 * pow2(h))),
    decreases h - d
{
    if d < h {
        lemma_levels(f, nodes, h, d + 1);
        let p = pow2(d);
        assert(pow2(d + 1) == 2 * p);
        lemma_pow2_le(d + 1, h);
        lemma_pow2_pos(d);
        lemma_level(f, nodes, pow2(h), p);
        lemma_pairs(f, nodes.subrange(2 * p, 4 * p));
    }
}

pub proof fn lemma_pow2_pos(k: nat) ensures pow2(k) >= 1 decreases k { if k > 0 { lemma_pow2_pos((k - 1) as nat); } }
pub proof fn lemma_pow2_le(a: nat, b: nat) requires a <= b ensures pow2(a) <= pow2(b) decreases b {
    lemma_pow2_pos(a);
    if a < b { lemma_pow2_le(a, (b - 1) as nat); lemma_pow2_pos((b - 1) as nat); }
}

/// The root is the fold of the leaves.
pub proof fn lemma_root<T>(f: spec_fn(T, T) -> T, nodes: Seq<Option<T>>, cap: int)
    requires assoc(f), is_pow2(cap), joined(f, nodes, cap), nodes.len() == 2 * cap, nodes.len() > 1,
    ensures nodes[1] == fold(f, nodes.subrange(cap, 2 * cap)),
{
    let h = choose|h: nat| pow2(h) == cap;
    assert(pow2(0) == 1);
    lemma_levels(f, nodes, h, 0);
    let one = nodes.subrange(1, 2);
    assert(one.len() == 1 && one[0] == nodes[1]);
    assert(one.drop_last() =~= Seq::<Option<T>>::empty());
    assert(fold(f, one.drop_last()) == None::<T>);
    assert(fold(f, one) == join_spec(f, None, nodes[1]));
    assert(join_spec(f, None, nodes[1]) == nodes[1]);
    assert(nodes.subrange(pow2(0), 2 * pow2(0)) == one);
}

} // verus!
