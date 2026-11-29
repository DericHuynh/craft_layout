//! The pruned paint-order walk every frame pass uses, verified with Verus
//! (`ui/proofs/repaint.rs` includes this file).
//!
//! A walk visits an element when its device extent meets the query
//! rectangles, then its children in paint order; it may skip a child only
//! when the child's extent misses the query (`drops`). `walk` appends
//! exactly `pruned` to the walk's log. When every extent covers its own
//! drawn rectangle and its children's extents (`covers`), `pruned_in_order`
//! shows that sequence is a subsequence of the subtree's paint order
//! (`subtree`) holding, in order, every element whose drawn rectangle meets
//! the query: what emitting a pass, collecting shapes and finding covers
//! need. The frame code implements `Walk` over the element tree; its
//! contracts (children in paint order, ranks decreasing toward the leaves,
//! extents and drawn rectangles of this frame) are the host's, as in
//! craft_layout's tree walks. `extent::walk_covers` derives `covers` for
//! that view from what each element's stored extent keeps.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use alloc::vec::Vec;
#[allow(unused_imports)]
use crate::memory::VecMemory;
#[allow(unused_imports)]
use crate::damage::*;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {

/// The forest a walk sees, as of this frame.
pub trait Forest {
    type Id;
    /// Children in paint order.
    spec fn kids(&self, n: Self::Id) -> Seq<Self::Id>;
    /// Decreases from a node to its children.
    spec fn rank(&self, n: Self::Id) -> nat;
    /// The device pixels covering the node and its subtree.
    spec fn extent(&self, n: Self::Id) -> IRect;
    /// The device pixels the node's own units paint.
    spec fn drawn(&self, n: Self::Id) -> IRect;
    /// The rectangles the walk looks for.
    spec fn query(&self) -> Seq<IRect>;
    /// The nodes visited so far.
    spec fn log(&self) -> Seq<Self::Id>;

    proof fn kids_rank(&self, n: Self::Id)
        ensures forall|i: int| 0 <= i < self.kids(n).len() ==> #[trigger] self.rank(self.kids(n)[i]) < self.rank(n);
}

/// The two views describe the same forest and query.
pub open spec fn same_forest<W: Forest>(a: W, b: W) -> bool {
    &&& forall|n: W::Id| #[trigger] a.kids(n) == b.kids(n)
    &&& forall|n: W::Id| #[trigger] a.rank(n) == b.rank(n)
    &&& forall|n: W::Id| #[trigger] a.extent(n) == b.extent(n)
    &&& forall|n: W::Id| #[trigger] a.drawn(n) == b.drawn(n)
    &&& a.query() == b.query()
}

/// The walk enters the node: its extent meets the query.
pub open spec fn hit<W: Forest>(w: W, n: W::Id) -> bool {
    meets_any(w.extent(n), w.query())
}

/// The node paints where the query looks.
pub open spec fn needed<W: Forest>(w: W, n: W::Id) -> bool {
    meets_any(w.drawn(n), w.query())
}

/// The nodes a walk from `n` visits: `n` and, in paint order, its
/// children's, unless its extent misses the query.
pub open spec fn pruned<W: Forest>(w: W, n: W::Id) -> Seq<W::Id>
    decreases w.rank(n), 1nat, 0nat
{
    if !hit(w, n) { Seq::empty() } else { seq![n] + pruned_seq(w, w.kids(n), w.rank(n)) }
}

/// `pruned` of each of `ks` (all of rank below `b`), concatenated.
pub open spec fn pruned_seq<W: Forest>(w: W, ks: Seq<W::Id>, b: nat) -> Seq<W::Id>
    decreases b, 0nat, ks.len()
{
    if ks.len() == 0 {
        Seq::empty()
    } else {
        (if w.rank(ks[0]) < b { pruned(w, ks[0]) } else { Seq::empty() }) + pruned_seq(w, ks.drop_first(), b)
    }
}

/// The subtree of `n` in paint order: `n`, then its children's subtrees.
pub open spec fn subtree<W: Forest>(w: W, n: W::Id) -> Seq<W::Id>
    decreases w.rank(n), 1nat, 0nat
{
    seq![n] + subtree_seq(w, w.kids(n), w.rank(n))
}

pub open spec fn subtree_seq<W: Forest>(w: W, ks: Seq<W::Id>, b: nat) -> Seq<W::Id>
    decreases b, 0nat, ks.len()
{
    if ks.len() == 0 {
        Seq::empty()
    } else {
        (if w.rank(ks[0]) < b { subtree(w, ks[0]) } else { Seq::empty() }) + subtree_seq(w, ks.drop_first(), b)
    }
}

/// Every extent covers its node's drawn rectangle and its children's
/// extents.
pub open spec fn covers<W: Forest>(w: W) -> bool {
    &&& forall|n: W::Id| #[trigger] includes(w.extent(n), w.drawn(n))
    &&& forall|n: W::Id, i: int| 0 <= i < w.kids(n).len() ==> #[trigger] includes(w.extent(n), w.extent(w.kids(n)[i]))
}

/// `out` is `ks` with some nodes the query misses left out.
pub open spec fn drops<W: Forest>(w: W, ks: Seq<W::Id>, out: Seq<W::Id>) -> bool
    decreases ks.len()
{
    if ks.len() == 0 {
        out.len() == 0
    } else {
        (out.len() > 0 && out[0] == ks[0] && drops(w, ks.drop_first(), out.drop_first()))
            || (!hit(w, ks[0]) && drops(w, ks.drop_first(), out))
    }
}

/// `a` is a subsequence of `b`.
pub open spec fn subseq<T>(a: Seq<T>, b: Seq<T>) -> bool
    decreases b.len()
{
    if a.len() == 0 {
        true
    } else if b.len() == 0 {
        false
    } else {
        (a[0] == b[0] && subseq(a.drop_first(), b.drop_first())) || subseq(a, b.drop_first())
    }
}

pub proof fn subseq_extend<T>(a: Seq<T>, b: Seq<T>, c: Seq<T>)
    requires subseq(a, b),
    ensures subseq(a, c + b),
    decreases c.len(),
{
    if c.len() > 0 {
        subseq_extend(a, b, c.drop_first());
        assert((c + b).drop_first() =~= c.drop_first() + b);
        if a.len() > 0 {
            assert((c + b).len() > 0);
        }
    } else {
        assert(c + b =~= b);
    }
}

pub proof fn subseq_concat<T>(a1: Seq<T>, b1: Seq<T>, a2: Seq<T>, b2: Seq<T>)
    requires subseq(a1, b1), subseq(a2, b2),
    ensures subseq(a1 + a2, b1 + b2),
    decreases b1.len(),
{
    if b1.len() == 0 {
        assert(a1.len() == 0);
        assert(a1 + a2 =~= a2);
        assert(b1 + b2 =~= b2);
    } else if a1.len() == 0 {
        subseq_extend(a2, b2, b1);
        assert(a1 + a2 =~= a2);
    } else {
        assert((b1 + b2).drop_first() =~= b1.drop_first() + b2);
        assert((b1 + b2)[0] == b1[0]);
        assert((a1 + a2)[0] == a1[0]);
        if a1[0] == b1[0] && subseq(a1.drop_first(), b1.drop_first()) {
            subseq_concat(a1.drop_first(), b1.drop_first(), a2, b2);
            assert((a1 + a2).drop_first() =~= a1.drop_first() + a2);
        } else {
            subseq_concat(a1, b1.drop_first(), a2, b2);
        }
    }
}

pub proof fn subseq_refl<T>(a: Seq<T>)
    ensures subseq(a, a),
    decreases a.len(),
{
    if a.len() > 0 {
        subseq_refl(a.drop_first());
    }
}

/// Every node of `s` draws within `r`.
pub open spec fn inside<W: Forest>(w: W, s: Seq<W::Id>, r: IRect) -> bool {
    forall|i: int| 0 <= i < s.len() ==> includes(r, #[trigger] w.drawn(s[i]))
}

proof fn inside_concat<W: Forest>(w: W, a: Seq<W::Id>, b: Seq<W::Id>, r: IRect)
    requires inside(w, a, r), inside(w, b, r),
    ensures inside(w, a + b, r),
{
    assert forall|i: int| 0 <= i < (a + b).len() implies includes(r, #[trigger] w.drawn((a + b)[i])) by {
        if i < a.len() {
            assert((a + b)[i] == a[i]);
        } else {
            assert((a + b)[i] == b[i - a.len()]);
        }
    }
}

proof fn inside_wider<W: Forest>(w: W, s: Seq<W::Id>, r: IRect, outer: IRect)
    requires inside(w, s, r), includes(outer, r),
    ensures inside(w, s, outer),
{
    assert forall|i: int| 0 <= i < s.len() implies includes(outer, #[trigger] w.drawn(s[i])) by {
        assert forall|x: int, y: int| #[trigger] contains(w.drawn(s[i]), x, y) implies contains(outer, x, y) by {
            assert(contains(r, x, y));
        }
    }
}

/// A subtree draws within its root's extent.
pub proof fn subtree_inside<W: Forest>(w: W, n: W::Id)
    requires covers(w),
    ensures inside(w, subtree(w, n), w.extent(n)),
    decreases w.rank(n), 1nat, 0nat
{
    w.kids_rank(n);
    assert forall|i: int| 0 <= i < w.kids(n).len() implies includes(w.extent(n), #[trigger] w.extent(w.kids(n)[i])) by {}
    subtree_seq_inside(w, w.kids(n), w.rank(n), w.extent(n));
    assert(includes(w.extent(n), w.drawn(n)));
    assert(inside(w, seq![n], w.extent(n)));
    inside_concat(w, seq![n], subtree_seq(w, w.kids(n), w.rank(n)), w.extent(n));
}

proof fn subtree_seq_inside<W: Forest>(w: W, ks: Seq<W::Id>, b: nat, r: IRect)
    requires covers(w), forall|i: int| 0 <= i < ks.len() ==> includes(r, #[trigger] w.extent(ks[i])),
    ensures inside(w, subtree_seq(w, ks, b), r),
    decreases b, 0nat, ks.len()
{
    if ks.len() > 0 {
        let rest = ks.drop_first();
        assert forall|i: int| 0 <= i < rest.len() implies includes(r, #[trigger] w.extent(rest[i])) by {
            assert(rest[i] == ks[i + 1]);
        }
        subtree_seq_inside(w, rest, b, r);
        let head = if w.rank(ks[0]) < b { subtree(w, ks[0]) } else { Seq::empty() };
        if w.rank(ks[0]) < b {
            subtree_inside(w, ks[0]);
            assert(includes(r, w.extent(ks[0])));
            inside_wider(w, head, w.extent(ks[0]), r);
        }
        inside_concat(w, head, subtree_seq(w, rest, b), r);
    }
}

/// Nodes drawing within an extent the query misses are not needed.
proof fn none_needed<W: Forest>(w: W, s: Seq<W::Id>, r: IRect)
    requires inside(w, s, r), !meets_any(r, w.query()),
    ensures s.filter(|m: W::Id| needed(w, m)) =~= Seq::<W::Id>::empty(),
    decreases s.len(),
{
    reveal_with_fuel(Seq::filter, 1);
    if s.len() > 0 {
        let rest = s.drop_last();
        assert forall|i: int| 0 <= i < rest.len() implies includes(r, #[trigger] w.drawn(rest[i])) by {
            assert(rest[i] == s[i]);
        }
        none_needed(w, rest, r);
        let m = s.last();
        assert(includes(r, w.drawn(s[s.len() - 1])));
        if needed(w, m) {
            let i = choose|i: int| 0 <= i < w.query().len() && #[trigger] meets(w.drawn(m), w.query()[i]);
            let (x, y) = choose|x: int, y: int| #[trigger] contains(w.drawn(m), x, y) && contains(w.query()[i], x, y);
            assert(contains(r, x, y));
            assert(meets(r, w.query()[i]));
        }
    }
}

/// The walk's visits are a subsequence of the subtree's paint order, and
/// hold, in order, every node the query needs.
pub proof fn pruned_in_order<W: Forest>(w: W, n: W::Id)
    requires covers(w),
    ensures
        subseq(pruned(w, n), subtree(w, n)),
        subseq(subtree(w, n).filter(|m: W::Id| needed(w, m)), pruned(w, n)),
    decreases w.rank(n), 1nat, 0nat
{
    let p = |m: W::Id| needed(w, m);
    let ss = subtree_seq(w, w.kids(n), w.rank(n));
    if !hit(w, n) {
        subtree_inside(w, n);
        none_needed(w, subtree(w, n), w.extent(n));
        assert(subseq(Seq::<W::Id>::empty(), subtree(w, n)));
    } else {
        let ps = pruned_seq(w, w.kids(n), w.rank(n));
        pruned_seq_in_order(w, w.kids(n), w.rank(n));
        subseq_refl(seq![n]);
        subseq_concat(seq![n], seq![n], ps, ss);
        Seq::filter_distributes_over_add(seq![n], ss, p);
        reveal_with_fuel(Seq::filter, 2);
        let head = seq![n].filter(p);
        assert(subseq(head, seq![n])) by {
            if head.len() > 0 {
                assert(head =~= seq![n]);
                subseq_refl(seq![n]);
            }
        }
        subseq_concat(head, seq![n], ss.filter(p), ps);
    }
}

proof fn pruned_seq_in_order<W: Forest>(w: W, ks: Seq<W::Id>, b: nat)
    requires covers(w),
    ensures
        subseq(pruned_seq(w, ks, b), subtree_seq(w, ks, b)),
        subseq(subtree_seq(w, ks, b).filter(|m: W::Id| needed(w, m)), pruned_seq(w, ks, b)),
    decreases b, 0nat, ks.len()
{
    let p = |m: W::Id| needed(w, m);
    if ks.len() == 0 {
        assert(subtree_seq(w, ks, b).filter(p) =~= Seq::<W::Id>::empty());
    } else {
        let rest = ks.drop_first();
        pruned_seq_in_order(w, rest, b);
        let (ph, sh) = if w.rank(ks[0]) < b { (pruned(w, ks[0]), subtree(w, ks[0])) } else { (Seq::empty(), Seq::empty()) };
        if w.rank(ks[0]) < b {
            pruned_in_order(w, ks[0]);
        } else {
            assert(sh.filter(p) =~= Seq::<W::Id>::empty());
        }
        subseq_concat(ph, sh, pruned_seq(w, rest, b), subtree_seq(w, rest, b));
        Seq::filter_distributes_over_add(sh, subtree_seq(w, rest, b), p);
        subseq_concat(sh.filter(p), ph, subtree_seq(w, rest, b).filter(p), pruned_seq(w, rest, b));
    }
}

/// `pruned_seq` of a list with one more node.
proof fn pruned_seq_push<W: Forest>(w: W, ks: Seq<W::Id>, k: W::Id, b: nat)
    ensures pruned_seq(w, ks.push(k), b) == pruned_seq(w, ks, b) + (if w.rank(k) < b { pruned(w, k) } else { Seq::empty() }),
    decreases ks.len(),
{
    let tail = if w.rank(k) < b { pruned(w, k) } else { Seq::empty() };
    if ks.len() == 0 {
        assert(ks.push(k).drop_first() =~= Seq::<W::Id>::empty());
        assert(ks.push(k)[0] == k);
        assert(pruned_seq(w, Seq::<W::Id>::empty(), b) == Seq::<W::Id>::empty());
        assert(pruned_seq(w, ks, b) == Seq::<W::Id>::empty());
        assert(pruned_seq(w, ks.push(k), b) =~= tail + Seq::<W::Id>::empty());
        assert(pruned_seq(w, ks.push(k), b) =~= tail);
        assert(pruned_seq(w, ks, b) + tail =~= tail);
    } else {
        pruned_seq_push(w, ks.drop_first(), k, b);
        assert(ks.push(k).drop_first() =~= ks.drop_first().push(k));
        assert(ks.push(k)[0] == ks[0]);
        let head = if w.rank(ks[0]) < b { pruned(w, ks[0]) } else { Seq::empty() };
        assert(head + (pruned_seq(w, ks.drop_first(), b) + tail) =~= (head + pruned_seq(w, ks.drop_first(), b)) + tail);
    }
}

/// Leaving out nodes the query misses does not change the visits.
proof fn drops_same<W: Forest>(w: W, ks: Seq<W::Id>, out: Seq<W::Id>, b: nat)
    requires drops(w, ks, out),
    ensures
        pruned_seq(w, out, b) == pruned_seq(w, ks, b),
        forall|i: int| 0 <= i < out.len() ==> ks.contains(#[trigger] out[i]),
    decreases ks.len(),
{
    if ks.len() == 0 {
        assert(out.len() == 0);
    } else {
        let rest = ks.drop_first();
        if out.len() > 0 && out[0] == ks[0] && drops(w, rest, out.drop_first()) {
            drops_same(w, rest, out.drop_first(), b);
            assert(pruned_seq(w, out, b) == (if w.rank(out[0]) < b { pruned(w, out[0]) } else { Seq::empty() }) + pruned_seq(w, out.drop_first(), b));
            assert forall|i: int| 0 <= i < out.len() implies ks.contains(#[trigger] out[i]) by {
                if i == 0 {
                    assert(ks[0] == out[0]);
                } else {
                    assert(out[i] == out.drop_first()[i - 1]);
                    let j = choose|j: int| 0 <= j < rest.len() && rest[j] == out.drop_first()[i - 1];
                    assert(ks[j + 1] == rest[j]);
                }
            }
        } else {
            drops_same(w, rest, out, b);
            assert(!hit(w, ks[0]));
            assert(pruned(w, ks[0]) == Seq::<W::Id>::empty());
            let head = if w.rank(ks[0]) < b { pruned(w, ks[0]) } else { Seq::empty() };
            assert(head =~= Seq::<W::Id>::empty());
            assert(pruned_seq(w, ks, b) == head + pruned_seq(w, rest, b));
            assert(head + pruned_seq(w, rest, b) =~= pruned_seq(w, rest, b));
            assert forall|i: int| 0 <= i < out.len() implies ks.contains(#[trigger] out[i]) by {
                let j = choose|j: int| 0 <= j < rest.len() && rest[j] == out[i];
                assert(ks[j + 1] == rest[j]);
            }
        }
    }
}

/// `drops` reads only the forest and query.
proof fn drops_forest<W: Forest>(a: W, b: W, ks: Seq<W::Id>, out: Seq<W::Id>)
    requires same_forest(a, b), drops(a, ks, out),
    ensures drops(b, ks, out),
    decreases ks.len(),
{
    if ks.len() > 0 {
        assert(a.extent(ks[0]) == b.extent(ks[0]));
        if out.len() > 0 && out[0] == ks[0] && drops(a, ks.drop_first(), out.drop_first()) {
            drops_forest(a, b, ks.drop_first(), out.drop_first());
        } else {
            drops_forest(a, b, ks.drop_first(), out);
        }
    }
}

pub proof fn pruned_same<W: Forest>(a: W, b: W, n: W::Id)
    requires same_forest(a, b),
    ensures pruned(a, n) == pruned(b, n),
    decreases a.rank(n), 1nat, 0nat
{
    assert(a.kids(n) == b.kids(n) && a.rank(n) == b.rank(n) && a.extent(n) == b.extent(n));
    pruned_seq_same(a, b, a.kids(n), a.rank(n));
}

proof fn pruned_seq_same<W: Forest>(a: W, b: W, ks: Seq<W::Id>, bound: nat)
    requires same_forest(a, b),
    ensures pruned_seq(a, ks, bound) == pruned_seq(b, ks, bound),
    decreases bound, 0nat, ks.len()
{
    if ks.len() > 0 {
        assert(a.rank(ks[0]) == b.rank(ks[0]));
        if a.rank(ks[0]) < bound {
            pruned_same(a, b, ks[0]);
        }
        pruned_seq_same(a, b, ks.drop_first(), bound);
    }
}

} // verus!

/// The executable side of a walk: the frame code's visitors.
#[cfg(verus_keep_ghost)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub trait Walk: Forest + Sized {
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == hit(*self, n), no_unwind))]
    fn hits(&self, n: Self::Id) -> bool;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures same_forest(*final(self), *old(self)), final(self).log() == old(self).log().push(n),
        no_unwind
    ))]
    fn enter(&mut self, n: Self::Id);
    #[cfg_attr(verus_keep_ghost, verus_spec(out =>
        ensures same_forest(*final(self), *old(self)), final(self).log() == old(self).log(), drops(*old(self), old(self).kids(n), out@),
        no_unwind
    ))]
    fn kids_of(&mut self, n: Self::Id) -> Vec<Self::Id>;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures same_forest(*final(self), *old(self)), final(self).log() == old(self).log(),
        no_unwind
    ))]
    fn leave(&mut self, n: Self::Id);
}

/// The executable side of a walk: the frame code's visitors.
#[cfg(not(verus_keep_ghost))]
pub trait Walk {
    type Id: Copy;
    /// Whether the node's extent meets the query.
    fn hits(&self, n: Self::Id) -> bool;
    /// Visit the node (before its children).
    fn enter(&mut self, n: Self::Id);
    /// The node's children in paint order, possibly without some the query
    /// misses.
    fn kids_of(&mut self, n: Self::Id) -> Vec<Self::Id>;
    /// Leave the node (after its children).
    fn leave(&mut self, n: Self::Id);
}

#[cfg(verus_keep_ghost)]
verus! {

/// The nodes in `n`'s subtree, for the worklist's termination.
pub open spec fn size<W: Forest>(w: W, n: W::Id) -> nat
    decreases w.rank(n), 1nat, 0nat
{
    1 + size_seq(w, w.kids(n), w.rank(n))
}

pub open spec fn size_seq<W: Forest>(w: W, ks: Seq<W::Id>, b: nat) -> nat
    decreases b, 0nat, ks.len()
{
    if ks.len() == 0 { 0 } else { (if w.rank(ks[0]) < b { size(w, ks[0]) } else { 0 }) + size_seq(w, ks.drop_first(), b) }
}

/// The walk's open nodes, bottom first: each node, the children to visit,
/// and how many it has visited. What is left to log: each frame's
/// unvisited children's `pruned`, top first.
pub open spec fn rest<W: Forest>(w: W, s: Seq<(W::Id, Seq<W::Id>, int)>) -> Seq<W::Id>
    decreases s.len()
{
    if s.len() == 0 { Seq::empty() } else { pruned_seq(w, s.last().1.skip(s.last().2), w.rank(s.last().0)) + rest(w, s.drop_last()) }
}

/// The nodes left below the open frames' unvisited children.
pub open spec fn left<W: Forest>(w: W, s: Seq<(W::Id, Seq<W::Id>, int)>) -> nat
    decreases s.len()
{
    if s.len() == 0 { 0 } else { size_seq(w, s.last().1.skip(s.last().2), w.rank(s.last().0)) + left(w, s.drop_last()) }
}

/// Every frame has visited at most its children, all of rank below its
/// node's.
pub open spec fn frames_ok<W: Forest>(w: W, s: Seq<(W::Id, Seq<W::Id>, int)>) -> bool {
    forall|j: int| 0 <= j < s.len() ==> 0 <= #[trigger] s[j].2 <= s[j].1.len() && forall|t: int| 0 <= t < s[j].1.len() ==> w.rank(#[trigger] s[j].1[t]) < w.rank(s[j].0)
}

proof fn size_drops<W: Forest>(w: W, ks: Seq<W::Id>, out: Seq<W::Id>, b: nat)
    requires drops(w, ks, out),
    ensures size_seq(w, out, b) <= size_seq(w, ks, b),
    decreases ks.len(),
{
    if ks.len() > 0 {
        let rest = ks.drop_first();
        if out.len() > 0 && out[0] == ks[0] && drops(w, rest, out.drop_first()) {
            size_drops(w, rest, out.drop_first(), b);
        } else {
            size_drops(w, rest, out, b);
        }
    }
}

/// Visiting child `i`: what its frame has left is its `pruned` (or size)
/// and the rest's.
proof fn skip_step<W: Forest>(w: W, ks: Seq<W::Id>, i: int, b: nat)
    requires 0 <= i < ks.len(),
    ensures
        pruned_seq(w, ks.skip(i), b) == (if w.rank(ks[i]) < b { pruned(w, ks[i]) } else { Seq::empty() }) + pruned_seq(w, ks.skip(i + 1), b),
        size_seq(w, ks.skip(i), b) == (if w.rank(ks[i]) < b { size(w, ks[i]) } else { 0 }) + size_seq(w, ks.skip(i + 1), b),
{
    assert(ks.skip(i).drop_first() =~= ks.skip(i + 1));
    assert(ks.skip(i)[0] == ks[i]);
}

proof fn skip_end<W: Forest>(w: W, ks: Seq<W::Id>, b: nat)
    ensures pruned_seq(w, ks.skip(ks.len() as int), b) == Seq::<W::Id>::empty(), size_seq(w, ks.skip(ks.len() as int), b) == 0,
{
    assert(ks.skip(ks.len() as int) =~= Seq::<W::Id>::empty());
}

proof fn frames_push<W: Forest>(w: W, s: Seq<(W::Id, Seq<W::Id>, int)>, f: (W::Id, Seq<W::Id>, int))
    ensures
        rest(w, s.push(f)) == pruned_seq(w, f.1.skip(f.2), w.rank(f.0)) + rest(w, s),
        left(w, s.push(f)) == size_seq(w, f.1.skip(f.2), w.rank(f.0)) + left(w, s),
{
    assert(s.push(f).drop_last() =~= s);
}

proof fn frames_ok_push<W: Forest>(w: W, s: Seq<(W::Id, Seq<W::Id>, int)>, f: (W::Id, Seq<W::Id>, int))
    requires frames_ok(w, s), 0 <= f.2 <= f.1.len(), forall|t: int| 0 <= t < f.1.len() ==> w.rank(#[trigger] f.1[t]) < w.rank(f.0),
    ensures frames_ok(w, s.push(f)),
{
    assert forall|j: int| 0 <= j < s.push(f).len() implies 0 <= #[trigger] s.push(f)[j].2 <= s.push(f)[j].1.len() && forall|t: int| 0 <= t < s.push(f)[j].1.len() ==> w.rank(#[trigger] s.push(f)[j].1[t]) < w.rank(s.push(f)[j].0) by {
        if j < s.len() {
            assert(s.push(f)[j] == s[j]);
        }
    }
}

proof fn frames_ok_drop<W: Forest>(w: W, s: Seq<(W::Id, Seq<W::Id>, int)>)
    requires frames_ok(w, s), s.len() > 0,
    ensures frames_ok(w, s.drop_last()),
{
    assert forall|j: int| 0 <= j < s.drop_last().len() implies 0 <= #[trigger] s.drop_last()[j].2 <= s.drop_last()[j].1.len() && forall|t: int| 0 <= t < s.drop_last()[j].1.len() ==> w.rank(#[trigger] s.drop_last()[j].1[t]) < w.rank(s.drop_last()[j].0) by {
        assert(s.drop_last()[j] == s[j]);
    }
}

/// The worklist's storage matches its ghost frames `g`: frame `j` of `f`
/// is `(node, start, end, next)` with its children `b[start..end]`, frames
/// lie in order in `b`, adjacent ones abut, and the top ends at `e`.
#[verifier::opaque]
pub open spec fn layout<Id>(f: Seq<(Id, usize, usize, usize)>, g: Seq<(Id, Seq<Id>, int)>, b: Seq<Id>, e: int) -> bool {
    &&& f.len() == g.len()
    &&& e <= b.len()
    &&& f.len() > 0 ==> f.last().2 == e
    &&& forall|j: int| 0 <= j < f.len() ==> {
        &&& (#[trigger] f[j]).0 == g[j].0
        &&& f[j].1 <= f[j].3 <= f[j].2 <= e
        &&& g[j].1 == b.subrange(f[j].1 as int, f[j].2 as int)
        &&& g[j].2 == f[j].3 - f[j].1
    }
    &&& forall|j: int, k: int| 0 <= j < k < f.len() ==> #[trigger] f[j].2 <= #[trigger] f[k].1
    &&& forall|j: int| 0 <= j < f.len() - 1 ==> #[trigger] f[j].2 == f[j + 1].1
}

/// Popping the top frame: what it holds, and the layout below it, which
/// ends where the top began.
pub proof fn layout_pop<Id>(f: Seq<(Id, usize, usize, usize)>, g: Seq<(Id, Seq<Id>, int)>, b: Seq<Id>, e: int)
    requires layout(f, g, b, e), f.len() > 0,
    ensures
        f.last().0 == g.last().0, f.last().1 <= f.last().3 <= f.last().2, f.last().2 == e,
        g.last().1 == b.subrange(f.last().1 as int, f.last().2 as int), g.last().2 == f.last().3 - f.last().1,
        layout(f.drop_last(), g.drop_last(), b, f.last().1 as int),
{
    reveal(layout);
    let (fd, gd) = (f.drop_last(), g.drop_last());
    let top = f.len() - 1;
    assert(f[top] == f.last());
    assert forall|j: int| 0 <= j < fd.len() implies {
        &&& (#[trigger] fd[j]).0 == gd[j].0
        &&& fd[j].1 <= fd[j].3 <= fd[j].2 <= f.last().1
        &&& gd[j].1 == b.subrange(fd[j].1 as int, fd[j].2 as int)
        &&& gd[j].2 == fd[j].3 - fd[j].1
    } by {
        let (fj, gj) = (f[j], g[j]);
        assert(fd[j] == fj && gd[j] == gj);
        assert(fj.0 == gj.0 && fj.1 <= fj.3 <= fj.2);
        assert(gj.1 == b.subrange(fj.1 as int, fj.2 as int) && gj.2 == fj.3 - fj.1);
        assert(fj.2 <= f[top].1);
    }
    assert forall|j: int, k: int| 0 <= j < k < fd.len() implies #[trigger] fd[j].2 <= #[trigger] fd[k].1 by {
        assert(fd[j] == f[j] && fd[k] == f[k]);
    }
    assert forall|j: int| 0 <= j < fd.len() - 1 implies #[trigger] fd[j].2 == fd[j + 1].1 by {
        assert(fd[j] == f[j] && fd[j + 1] == f[j + 1]);
    }
    if fd.len() > 0 {
        assert(fd.last() == f[top - 1]);
    }
}

/// Pushing a frame that starts where the top ends.
pub proof fn layout_push<Id>(f: Seq<(Id, usize, usize, usize)>, g: Seq<(Id, Seq<Id>, int)>, b: Seq<Id>, e: int, top: (Id, usize, usize, usize), gtop: (Id, Seq<Id>, int))
    requires
        layout(f, g, b, e), top.1 == e, top.1 <= top.3 <= top.2 <= b.len(), top.0 == gtop.0,
        gtop.1 == b.subrange(top.1 as int, top.2 as int), gtop.2 == top.3 - top.1,
    ensures layout(f.push(top), g.push(gtop), b, top.2 as int),
{
    reveal(layout);
    let (fp, gp) = (f.push(top), g.push(gtop));
    assert forall|j: int| 0 <= j < fp.len() implies {
        &&& (#[trigger] fp[j]).0 == gp[j].0
        &&& fp[j].1 <= fp[j].3 <= fp[j].2 <= top.2
        &&& gp[j].1 == b.subrange(fp[j].1 as int, fp[j].2 as int)
        &&& gp[j].2 == fp[j].3 - fp[j].1
    } by {
        if j < f.len() {
            assert(fp[j] == f[j] && gp[j] == g[j]);
        }
    }
    assert forall|j: int, k: int| 0 <= j < k < fp.len() implies #[trigger] fp[j].2 <= #[trigger] fp[k].1 by {
        if k < f.len() {
            assert(fp[j] == f[j] && fp[k] == f[k]);
        } else {
            assert(fp[j] == f[j]);
        }
    }
    assert forall|j: int| 0 <= j < fp.len() - 1 implies #[trigger] fp[j].2 == fp[j + 1].1 by {
        assert(fp[j] == f[j]);
        if j + 1 < f.len() {
            assert(fp[j + 1] == f[j + 1]);
        } else {
            assert(f.last() == f[j]);
        }
    }
}

/// Growing the buffer past the top keeps the frames.
pub proof fn layout_extend<Id>(f: Seq<(Id, usize, usize, usize)>, g: Seq<(Id, Seq<Id>, int)>, b: Seq<Id>, e: int, more: Seq<Id>)
    requires layout(f, g, b, e),
    ensures layout(f, g, b + more, e),
{
    reveal(layout);
    assert forall|j: int| 0 <= j < f.len() implies g[j].1 == (b + more).subrange((#[trigger] f[j]).1 as int, f[j].2 as int) by {
        assert(b.subrange(f[j].1 as int, f[j].2 as int) =~= (b + more).subrange(f[j].1 as int, f[j].2 as int));
    }
}

/// Cutting the buffer at the top's end keeps the frames.
pub proof fn layout_cut<Id>(f: Seq<(Id, usize, usize, usize)>, g: Seq<(Id, Seq<Id>, int)>, b: Seq<Id>, e: int)
    requires layout(f, g, b, e), 0 <= e,
    ensures layout(f, g, b.take(e), e),
{
    reveal(layout);
    assert forall|j: int| 0 <= j < f.len() implies g[j].1 == b.take(e).subrange((#[trigger] f[j]).1 as int, f[j].2 as int) by {
        assert(b.subrange(f[j].1 as int, f[j].2 as int) =~= b.take(e).subrange(f[j].1 as int, f[j].2 as int));
    }
}

pub proof fn layout_empty<Id>(b: Seq<Id>)
    ensures layout(Seq::<(Id, usize, usize, usize)>::empty(), Seq::<(Id, Seq<Id>, int)>::empty(), b, 0),
{
    reveal(layout);
}

} // verus!

/// Copy `kids` onto `buf`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures final(buf)@ == old(buf)@ + kids@,
    no_unwind
))]
pub fn extend<M: VecMemory, T: Copy>(buf: &mut Vec<T>, kids: &[T]) {
    let mut j = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant j <= kids@.len(), buf@ == old(buf)@ + kids@.take(j as int),
        decreases kids@.len() - j
    ))]
    while j < kids.len() {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(kids@.take(j as int + 1) =~= kids@.take(j as int).push(kids@[j as int]));
        }
        M::append(buf, kids[j]);
        j += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(kids@.take(kids@.len() as int) =~= kids@);
    }
}

/// Walk the subtree of `n`: visit it and its children's subtrees in paint
/// order, skipping every subtree whose extent misses the query. Appends
/// exactly `pruned(n)` to the log. An explicit worklist: open nodes are
/// frames `(node, start, end, next)` over one buffer holding each open
/// node's children (`buf[start..end]`, `next` the next to visit), so a deep
/// tree costs heap, not native stack.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures same_forest(*final(w), *old(w)), final(w).log() == old(w).log() + pruned(*old(w), n),
    no_unwind
))]
#[allow(clippy::len_zero)] // Verus reads `len() > 0`.
pub fn walk<M: VecMemory, W: Walk>(w: &mut W, n: W::Id)
where
    W::Id: Copy,
{
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost w0 = *w; }
    if !w.hits(n) {
        #[cfg(verus_keep_ghost)]
        proof! { assert(w.log() =~= w0.log() + pruned(w0, n)); }
        return;
    }
    w.enter(n);
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost entered = *w; }
    let kids = w.kids_of(n);
    let mut buf: Vec<W::Id> = M::empty();
    extend::<M, W::Id>(&mut buf, kids.as_slice());
    let mut frames: Vec<(W::Id, usize, usize, usize)> = M::empty();
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost f0 = frames@;
        let ghost mut gs: Seq<(W::Id, Seq<W::Id>, int)> = seq![(n, kids@, 0int)];
    }
    M::append(&mut frames, (n, 0, buf.len(), 0));
    #[cfg(verus_keep_ghost)]
    proof! {
        w0.kids_rank(n);
        assert(entered.kids(n) == w0.kids(n));
        drops_forest(entered, w0, w0.kids(n), kids@);
        drops_same(w0, w0.kids(n), kids@, w0.rank(n));
        assert(buf@ =~= kids@);
        assert(buf@.subrange(0, buf@.len() as int) =~= kids@);
        layout_empty(buf@);
        assert(f0 =~= Seq::<(W::Id, usize, usize, usize)>::empty());
        layout_push(f0, Seq::empty(), buf@, 0, (n, 0usize, buf@.len() as usize, 0usize), (n, kids@, 0int));
        assert(f0.push((n, 0usize, buf@.len() as usize, 0usize)) == frames@);
        assert(Seq::<(W::Id, Seq<W::Id>, int)>::empty().push((n, kids@, 0int)) =~= gs);
        assert forall|t: int| 0 <= t < kids@.len() implies w0.rank(#[trigger] kids@[t]) < w0.rank(n) by {
            assert(w0.kids(n).contains(kids@[t]));
            let m = choose|m: int| 0 <= m < w0.kids(n).len() && w0.kids(n)[m] == kids@[t];
            assert(w0.rank(w0.kids(n)[m]) < w0.rank(n));
        }
        frames_ok_push(w0, Seq::empty(), (n, kids@, 0int));
        frames_push(w0, Seq::empty(), (n, kids@, 0int));
        assert(kids@.skip(0) =~= kids@);
        assert(rest(w0, Seq::<(W::Id, Seq<W::Id>, int)>::empty()) =~= Seq::<W::Id>::empty());
        assert(w.log() + rest(w0, gs) =~= w0.log() + pruned(w0, n));
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            same_forest(*w, w0),
            frames_ok(w0, gs),
            layout(frames@, gs, buf@, buf@.len() as int),
            w.log() + rest(w0, gs) == w0.log() + pruned(w0, n),
        decreases left(w0, gs), gs.len()
    ))]
    while frames.len() > 0 {
        #[cfg(verus_keep_ghost)]
        proof! {
            reveal(layout);
            assert(gs.len() > 0);
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost before = frames@;
            let ghost below = gs.drop_last();
            let ghost top = gs.last();
        }
        let Some((node, start, end, next)) = M::take_last(&mut frames) else {
            // Never: the list is not empty.
            #[cfg(verus_keep_ghost)]
            proof! { assert(false); }
            return;
        };
        #[cfg(verus_keep_ghost)]
        proof! {
            layout_pop(before, gs, buf@, buf@.len() as int);
            assert(before.last() == (node, start, end, next));
            assert(before.drop_last() == frames@);
            assert(gs =~= below.push(top));
            frames_ok_drop(w0, gs);
            assert(gs[gs.len() - 1] == top);
            assert(0 <= top.2 <= top.1.len());
            frames_push(w0, below, top);
        }
        if next < end {
            let k = buf[next];
            M::append(&mut frames, (node, start, end, next + 1));
            #[cfg(verus_keep_ghost)]
            proof! {
                let kids_top = top.1;
                let r = top.2;
                assert(kids_top[r] == buf@[next as int]);
                assert(w0.rank(kids_top[r]) < w0.rank(node));
                skip_step(w0, kids_top, r, w0.rank(node));
                layout_push(before.drop_last(), below, buf@, start as int, (node, start, end, (next + 1) as usize), (node, kids_top, r + 1));
                gs = below.push((node, kids_top, r + 1));
                frames_ok_push(w0, below, (node, kids_top, r + 1));
                frames_push(w0, below, (node, kids_top, r + 1));
            }
            if w.hits(k) {
                w.enter(k);
                #[cfg(verus_keep_ghost)]
                proof_decl! {
                    let ghost at = *w;
                    let ghost b0 = buf@;
                    let ghost f1 = frames@;
                }
                let out = w.kids_of(k);
                let begin = buf.len();
                extend::<M, W::Id>(&mut buf, out.as_slice());
                M::append(&mut frames, (k, begin, buf.len(), begin));
                #[cfg(verus_keep_ghost)]
                proof! {
                    w0.kids_rank(k);
                    assert(at.kids(k) == w0.kids(k));
                    drops_forest(at, w0, w0.kids(k), out@);
                    drops_same(w0, w0.kids(k), out@, w0.rank(k));
                    size_drops(w0, w0.kids(k), out@, w0.rank(k));
                    assert(hit(w0, k));
                    assert forall|t: int| 0 <= t < out@.len() implies w0.rank(#[trigger] out@[t]) < w0.rank(k) by {
                        assert(w0.kids(k).contains(out@[t]));
                        let m = choose|m: int| 0 <= m < w0.kids(k).len() && w0.kids(k)[m] == out@[t];
                        assert(w0.rank(w0.kids(k)[m]) < w0.rank(k));
                    }
                    let g1 = gs;
                    layout_extend(f1, g1, b0, b0.len() as int, out@);
                    assert(buf@ == b0 + out@);
                    assert(buf@.subrange(begin as int, buf@.len() as int) =~= out@);
                    layout_push(f1, g1, buf@, b0.len() as int, (k, begin, buf@.len() as usize, begin), (k, out@, 0int));
                    frames_ok_push(w0, g1, (k, out@, 0int));
                    frames_push(w0, g1, (k, out@, 0int));
                    assert(out@.skip(0) =~= out@);
                    gs = g1.push((k, out@, 0int));
                    assert(w.log() + rest(w0, gs) =~= w0.log() + pruned(w0, n));
                }
            } else {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(!hit(w0, k));
                    assert(pruned(w0, k) =~= Seq::<W::Id>::empty());
                    assert(w.log() + rest(w0, gs) =~= w0.log() + pruned(w0, n));
                }
            }
        } else {
            w.leave(node);
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost b0 = buf@; }
            M::cut(&mut buf, start);
            #[cfg(verus_keep_ghost)]
            proof! {
                skip_end(w0, top.1, w0.rank(node));
                assert(top.2 == top.1.len());
                layout_cut(frames@, below, b0, start as int);
                gs = below;
                assert(w.log() + rest(w0, gs) =~= w0.log() + pruned(w0, n));
            }
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        reveal(layout);
        assert(gs.len() == 0);
        assert(w.log() =~= w0.log() + pruned(w0, n));
    }
}
