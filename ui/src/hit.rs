//! Hit testing, verified with Verus (`ui/proofs/repaint.rs` includes this
//! file).
//!
//! A hit test asks which element a device pixel belongs to: the last
//! element, in paint order, whose bounds hold the pixel and that takes
//! pointer events, searching only inside the clips that hold it. Every
//! test happens in the same integer device-pixel space painting uses: the
//! pixel minus the element's place shift (the rounded scroll shifts of the
//! scroll containers around it, `space::scrolled`), so the element a pixel
//! hits is the element whose bounds cover that pixel on the canvas.
//!
//! An element's bounds are where it shows: its layout rectangle through
//! the paint-time transforms (translate, scale) of it and its ancestors
//! (`frame::transform_of`). Under a rotation, the pixel's center is mapped
//! back through the rotations of the element and its ancestors before the
//! test (`HitSearch::holds_at`), so a rotated element is hit on its rotated
//! shape. So a transform is part of `inside`, and so are rounded corners:
//! the pixel's center must also lie within them, on the shape painting
//! draws (`paint::corner_radii`, `paint::within_corners`). That shape lies
//! in the element's rectangle, so its extent still bounds it. Each element's extent is in
//! its parent's content space; a rotated element's holds its subtree's
//! extent through the rotation, so `bounded` still holds in each node's
//! own space: `graph::check_frame` checks it on the same rotated
//! rectangles.
//!
//! `hit_at(n, false)` is the full search; `hit_at(n, true)` also skips
//! every subtree whose extent misses the pixel. `pruning_is_exact` proves
//! the two agree whenever extents bound hits (`bounded`): an element's
//! extent holds its bounds and, unless it clips, its children's extents.
//! `extent::hit_bounded` derives `bounded` from what each element's stored
//! extent keeps (its bounds, its drawn rectangle and its unclipped showing
//! children's extents), and `graph::check_frame` checks it every checked
//! frame. `hit` computes
//! `hit_at` exactly; the element tree implements `Hit` in `graph/hit.rs`.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use alloc::vec::Vec;
#[allow(unused_imports)]
use crate::memory::VecMemory;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {

/// The element tree as a hit test sees it, for one pixel.
pub trait HitForest {
    type Id;
    /// Children in paint order.
    spec fn kids(&self, n: Self::Id) -> Seq<Self::Id>;
    /// Decreases from a node to its children.
    spec fn rank(&self, n: Self::Id) -> nat;
    /// The node shows.
    spec fn shows(&self, n: Self::Id) -> bool;
    /// The node clips its children to its bounds.
    spec fn clips(&self, n: Self::Id) -> bool;
    /// The pixel lies in the node's bounds, as it shows: its layout
    /// rectangle through its own and its ancestors' paint-time transforms
    /// (translate, scale and rotate).
    spec fn inside(&self, n: Self::Id) -> bool;
    /// The pixel lies in the node's extent.
    spec fn in_extent(&self, n: Self::Id) -> bool;
    /// The node takes pointer events.
    spec fn takes(&self, n: Self::Id) -> bool;

    proof fn kids_rank(&self, n: Self::Id)
        ensures forall|i: int| 0 <= i < self.kids(n).len() ==> #[trigger] self.rank(self.kids(n)[i]) < self.rank(n);
}

pub open spec fn same_hit<F: HitForest>(a: F, b: F) -> bool {
    &&& forall|n: F::Id| #[trigger] a.kids(n) == b.kids(n)
    &&& forall|n: F::Id| #[trigger] a.rank(n) == b.rank(n)
    &&& forall|n: F::Id| #[trigger] a.shows(n) == b.shows(n)
    &&& forall|n: F::Id| #[trigger] a.clips(n) == b.clips(n)
    &&& forall|n: F::Id| #[trigger] a.inside(n) == b.inside(n)
    &&& forall|n: F::Id| #[trigger] a.in_extent(n) == b.in_extent(n)
    &&& forall|n: F::Id| #[trigger] a.takes(n) == b.takes(n)
}

/// The element the pixel hits in `n`'s subtree: the last child's hit, in
/// paint order, or else `n` itself; nothing outside a clip that misses the
/// pixel, and, when pruning, nothing in a subtree whose extent misses it.
pub open spec fn hit_at<F: HitForest>(f: F, n: F::Id, prune: bool) -> Option<F::Id>
    decreases f.rank(n), 1nat, 0nat
{
    if !f.shows(n) || (prune && !f.in_extent(n)) || (f.clips(n) && !f.inside(n)) {
        None
    } else {
        match hit_last(f, f.kids(n), prune, f.rank(n)) {
            Some(h) => Some(h),
            None => if f.takes(n) && f.inside(n) { Some(n) } else { None },
        }
    }
}

/// The hit of the last of `ks` (all of rank below `b`) that has one.
pub open spec fn hit_last<F: HitForest>(f: F, ks: Seq<F::Id>, prune: bool, b: nat) -> Option<F::Id>
    decreases b, 0nat, ks.len()
{
    if ks.len() == 0 {
        None
    } else {
        let h = if f.rank(ks.last()) < b { hit_at(f, ks.last(), prune) } else { None };
        match h {
            Some(x) => Some(x),
            None => hit_last(f, ks.drop_last(), prune, b),
        }
    }
}

/// Extents bound hits: every element's extent holds the pixel when its
/// bounds do, and, unless it clips, when a child's extent does.
pub open spec fn bounded<F: HitForest>(f: F) -> bool {
    &&& forall|n: F::Id| #[trigger] f.inside(n) ==> f.in_extent(n)
    &&& forall|n: F::Id, i: int| 0 <= i < f.kids(n).len() && !f.clips(n) && f.in_extent(#[trigger] f.kids(n)[i]) ==> f.in_extent(n)
}

/// A full search finds something only inside the extent.
pub proof fn found_in_extent<F: HitForest>(f: F, n: F::Id)
    requires bounded(f), hit_at(f, n, false) is Some,
    ensures f.in_extent(n),
    decreases f.rank(n), 1nat, 0nat
{
    f.kids_rank(n);
    if hit_last(f, f.kids(n), false, f.rank(n)) is Some {
        let i = found_kid(f, n, f.kids(n), false, f.rank(n));
        found_in_extent(f, f.kids(n)[i]);
        if !f.clips(n) {
            assert(f.in_extent(f.kids(n)[i]));
        }
    }
}

/// When the last-child search finds something, some child (of rank below
/// `b`) has a hit.
proof fn found_kid<F: HitForest>(f: F, n: F::Id, ks: Seq<F::Id>, prune: bool, b: nat) -> (i: int)
    requires hit_last(f, ks, prune, b) is Some, ks.len() <= f.kids(n).len(), ks =~= f.kids(n).take(ks.len() as int),
    ensures 0 <= i < ks.len(), f.rank(ks[i]) < b, hit_at(f, ks[i], prune) is Some, ks[i] == f.kids(n)[i],
    decreases ks.len()
{
    let h = if f.rank(ks.last()) < b { hit_at(f, ks.last(), prune) } else { None };
    if h is Some {
        ks.len() - 1
    } else {
        assert(ks.drop_last() =~= f.kids(n).take(ks.len() - 1));
        found_kid(f, n, ks.drop_last(), prune, b)
    }
}

/// Pruning by extents finds exactly what the full search finds.
pub proof fn pruning_is_exact<F: HitForest>(f: F, n: F::Id)
    requires bounded(f),
    ensures hit_at(f, n, true) == hit_at(f, n, false),
    decreases f.rank(n), 1nat, 0nat
{
    f.kids_rank(n);
    if !f.in_extent(n) && hit_at(f, n, false) is Some {
        found_in_extent(f, n);
    }
    pruning_is_exact_last(f, n, f.kids(n), f.rank(n));
}

proof fn pruning_is_exact_last<F: HitForest>(f: F, n: F::Id, ks: Seq<F::Id>, b: nat)
    requires bounded(f), b == f.rank(n), ks.len() <= f.kids(n).len(), ks =~= f.kids(n).take(ks.len() as int),
    ensures hit_last(f, ks, true, b) == hit_last(f, ks, false, b),
    decreases b, 0nat, ks.len()
{
    if ks.len() > 0 {
        f.kids_rank(n);
        assert(ks.last() == f.kids(n)[ks.len() - 1]);
        if f.rank(ks.last()) < b {
            pruning_is_exact(f, ks.last());
        }
        assert(ks.drop_last() =~= f.kids(n).take(ks.len() - 1));
        pruning_is_exact_last(f, n, ks.drop_last(), b);
    }
}

/// Views of the same forest hit alike.
pub proof fn hit_same<F: HitForest>(a: F, b: F, n: F::Id, prune: bool)
    requires same_hit(a, b),
    ensures hit_at(a, n, prune) == hit_at(b, n, prune),
    decreases a.rank(n), 1nat, 0nat
{
    assert(a.kids(n) == b.kids(n) && a.rank(n) == b.rank(n));
    hit_same_last(a, b, a.kids(n), prune, a.rank(n));
}

proof fn hit_same_last<F: HitForest>(a: F, b: F, ks: Seq<F::Id>, prune: bool, r: nat)
    requires same_hit(a, b),
    ensures hit_last(a, ks, prune, r) == hit_last(b, ks, prune, r),
    decreases r, 0nat, ks.len()
{
    if ks.len() > 0 {
        assert(a.rank(ks.last()) == b.rank(ks.last()));
        if a.rank(ks.last()) < r {
            hit_same(a, b, ks.last(), prune);
        }
        hit_same_last(a, b, ks.drop_last(), prune, r);
    }
}

/// Nodes in a subtree, for the worklist's termination.
pub open spec fn size<F: HitForest>(f: F, n: F::Id) -> nat
    decreases f.rank(n), 1nat, 0nat
{
    1 + size_seq(f, f.kids(n), f.rank(n))
}

pub open spec fn size_seq<F: HitForest>(f: F, ks: Seq<F::Id>, b: nat) -> nat
    decreases b, 0nat, ks.len()
{
    if ks.len() == 0 { 0 } else { (if f.rank(ks.last()) < b { size(f, ks.last()) } else { 0 }) + size_seq(f, ks.drop_last(), b) }
}

/// The search's open nodes, bottom first: each node, its children, and
/// how many of them (from the front) are left to search. What the search
/// finds from here: the top's unsearched children's hit, else the top
/// itself, else what its frame below finds.
pub open spec fn resume<F: HitForest>(f: F, prune: bool, s: Seq<(F::Id, Seq<F::Id>, int)>) -> Option<F::Id>
    decreases s.len()
{
    if s.len() == 0 {
        None
    } else {
        let (n, ks, i) = s.last();
        match hit_last(f, ks.take(i), prune, f.rank(n)) {
            Some(x) => Some(x),
            None => if f.takes(n) && f.inside(n) { Some(n) } else { resume(f, prune, s.drop_last()) },
        }
    }
}

pub open spec fn left<F: HitForest>(f: F, s: Seq<(F::Id, Seq<F::Id>, int)>) -> nat
    decreases s.len()
{
    if s.len() == 0 { 0 } else { size_seq(f, s.last().1.take(s.last().2), f.rank(s.last().0)) + left(f, s.drop_last()) }
}

pub open spec fn frames_ok<F: HitForest>(f: F, s: Seq<(F::Id, Seq<F::Id>, int)>) -> bool {
    forall|j: int| 0 <= j < s.len() ==> 0 <= #[trigger] s[j].2 <= s[j].1.len() && s[j].1 == f.kids(s[j].0)
}

proof fn frames_push<F: HitForest>(f: F, prune: bool, s: Seq<(F::Id, Seq<F::Id>, int)>, top: (F::Id, Seq<F::Id>, int))
    ensures
        resume(f, prune, s.push(top)) == match hit_last(f, top.1.take(top.2), prune, f.rank(top.0)) {
            Some(x) => Some(x),
            None => if f.takes(top.0) && f.inside(top.0) { Some(top.0) } else { resume(f, prune, s) },
        },
        left(f, s.push(top)) == size_seq(f, top.1.take(top.2), f.rank(top.0)) + left(f, s),
{
    assert(s.push(top).drop_last() =~= s);
}

proof fn frames_ok_push<F: HitForest>(f: F, s: Seq<(F::Id, Seq<F::Id>, int)>, top: (F::Id, Seq<F::Id>, int))
    requires frames_ok(f, s), 0 <= top.2 <= top.1.len(), top.1 == f.kids(top.0),
    ensures frames_ok(f, s.push(top)),
{
    assert forall|j: int| 0 <= j < s.push(top).len() implies 0 <= #[trigger] s.push(top)[j].2 <= s.push(top)[j].1.len() && s.push(top)[j].1 == f.kids(s.push(top)[j].0) by {
        if j < s.len() {
            assert(s.push(top)[j] == s[j]);
        }
    }
}

proof fn frames_ok_drop<F: HitForest>(f: F, s: Seq<(F::Id, Seq<F::Id>, int)>)
    requires frames_ok(f, s), s.len() > 0,
    ensures frames_ok(f, s.drop_last()), 0 <= s.last().2 <= s.last().1.len(), s.last().1 == f.kids(s.last().0),
{
    assert(s.last() == s[s.len() - 1]);
    assert forall|j: int| 0 <= j < s.drop_last().len() implies 0 <= #[trigger] s.drop_last()[j].2 <= s.drop_last()[j].1.len() && s.drop_last()[j].1 == f.kids(s.drop_last()[j].0) by {
        assert(s.drop_last()[j] == s[j]);
    }
}

/// Searching child `i - 1` of a frame with `i` left.
proof fn take_step<F: HitForest>(f: F, ks: Seq<F::Id>, i: int, prune: bool, b: nat)
    requires 0 < i <= ks.len(),
    ensures
        hit_last(f, ks.take(i), prune, b) == (match (if f.rank(ks[i - 1]) < b { hit_at(f, ks[i - 1], prune) } else { None }) {
            Some(x) => Some(x),
            None => hit_last(f, ks.take(i - 1), prune, b),
        }),
        size_seq(f, ks.take(i), b) == (if f.rank(ks[i - 1]) < b { size(f, ks[i - 1]) } else { 0 }) + size_seq(f, ks.take(i - 1), b),
{
    assert(ks.take(i).drop_last() =~= ks.take(i - 1));
    assert(ks.take(i).last() == ks[i - 1]);
}

/// Searching child `i - 1` of the top frame: entering it (when the search
/// may) or skipping it finds what the frame did, with less left to search.
proof fn visit<F: HitForest>(f: F, prune: bool, below: Seq<(F::Id, Seq<F::Id>, int)>, node: F::Id, ks: Seq<F::Id>, i: int)
    requires 0 < i <= ks.len(), ks == f.kids(node),
    ensures ({
        let k = ks[i - 1];
        let opened = f.shows(k) && !(prune && !f.in_extent(k)) && !(f.clips(k) && !f.inside(k));
        let old = below.push((node, ks, i));
        let next = below.push((node, ks, i - 1));
        let inner = next.push((k, f.kids(k), f.kids(k).len() as int));
        &&& opened ==> resume(f, prune, inner) == resume(f, prune, old) && left(f, inner) < left(f, old)
        &&& !opened ==> resume(f, prune, next) == resume(f, prune, old) && left(f, next) < left(f, old)
    }),
{
    let k = ks[i - 1];
    f.kids_rank(node);
    assert(f.rank(ks[i - 1]) < f.rank(node));
    take_step(f, ks, i, prune, f.rank(node));
    let next = below.push((node, ks, i - 1));
    let kk = f.kids(k);
    frames_push(f, prune, below, (node, ks, i));
    frames_push(f, prune, below, (node, ks, i - 1));
    frames_push(f, prune, next, (k, kk, kk.len() as int));
    assert(kk.take(kk.len() as int) =~= kk);
}

} // verus!

/// The executable side of a hit test: the element tree, with a stack of
/// places for the node being searched.
#[cfg(verus_keep_ghost)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub trait Hit: HitForest + Sized {
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == self.shows(n), no_unwind))]
    fn shows_at(&self, n: Self::Id) -> bool;
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == self.clips(n), no_unwind))]
    fn clips_at(&self, n: Self::Id) -> bool;
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == self.inside(n), no_unwind))]
    fn inside_at(&self, n: Self::Id) -> bool;
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == self.in_extent(n), no_unwind))]
    fn in_extent_at(&self, n: Self::Id) -> bool;
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == self.takes(n), no_unwind))]
    fn takes_at(&self, n: Self::Id) -> bool;
    #[cfg_attr(verus_keep_ghost, verus_spec(out => ensures same_hit(*final(self), *old(self)), out@ == old(self).kids(n), no_unwind))]
    fn enter(&mut self, n: Self::Id) -> Vec<Self::Id>;
    #[cfg_attr(verus_keep_ghost, verus_spec(ensures same_hit(*final(self), *old(self)), no_unwind))]
    fn recycle(&mut self, kids: Vec<Self::Id>);
    #[cfg_attr(verus_keep_ghost, verus_spec(ensures same_hit(*final(self), *old(self)), no_unwind))]
    fn leave(&mut self, n: Self::Id);
}

/// The executable side of a hit test: the element tree, with a stack of
/// places for the node being searched.
#[cfg(not(verus_keep_ghost))]
pub trait Hit {
    type Id: Copy;
    /// Whether the node shows.
    fn shows_at(&self, n: Self::Id) -> bool;
    /// Whether it clips its children to its bounds.
    fn clips_at(&self, n: Self::Id) -> bool;
    /// Whether the pixel lies in its bounds.
    fn inside_at(&self, n: Self::Id) -> bool;
    /// Whether the pixel lies in its extent.
    fn in_extent_at(&self, n: Self::Id) -> bool;
    /// Whether it takes pointer events.
    fn takes_at(&self, n: Self::Id) -> bool;
    /// Search inside the node: its children in paint order, now in their
    /// place.
    fn enter(&mut self, n: Self::Id) -> Vec<Self::Id>;
    /// A children list `enter` returned, for reuse.
    fn recycle(&mut self, kids: Vec<Self::Id>);
    /// Back to the node's place.
    fn leave(&mut self, n: Self::Id);
}

/// Whether a search may enter `n`: it shows, its extent holds the pixel
/// when pruning, and its bounds do when it clips.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures r == (h.shows(n) && !(prune && !h.in_extent(n)) && !(h.clips(n) && !h.inside(n))),
    no_unwind
))]
fn opens<H: Hit>(h: &H, n: H::Id, prune: bool) -> bool
where
    H::Id: Copy,
{
    h.shows_at(n) && !(prune && !h.in_extent_at(n)) && !(h.clips_at(n) && !h.inside_at(n))
}

/// The element the pixel hits in `n`'s subtree (`hit_at`), pruning by
/// extents when `prune`. An explicit worklist: open nodes are frames
/// `(node, start, end, next)` over one buffer holding their children
/// (`buf[start..end]`; those before `next` are still to search, last
/// first), so a deep tree costs heap, not native stack.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures same_hit(*final(h), *old(h)), r == hit_at(*old(h), n, prune),
    no_unwind
))]
#[allow(clippy::len_zero)] // Verus reads `len() > 0`.
pub fn hit<M: VecMemory, H: Hit>(h: &mut H, n: H::Id, prune: bool) -> Option<H::Id>
where
    H::Id: Copy,
{
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost h0 = *h; }
    if !opens(h, n, prune) {
        return None;
    }
    let kids = h.enter(n);
    let mut buf: Vec<H::Id> = M::empty();
    crate::walk::extend::<M, H::Id>(&mut buf, kids.as_slice());
    h.recycle(kids);
    let mut frames: Vec<(H::Id, usize, usize, usize)> = M::empty();
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost f0 = frames@;
        let ghost mut gs: Seq<(H::Id, Seq<H::Id>, int)> = seq![(n, h0.kids(n), h0.kids(n).len() as int)];
    }
    M::append(&mut frames, (n, 0, buf.len(), buf.len()));
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(buf@ =~= h0.kids(n));
        assert(buf@.subrange(0, buf@.len() as int) =~= h0.kids(n));
        crate::walk::layout_empty(buf@);
        assert(f0 =~= Seq::<(H::Id, usize, usize, usize)>::empty());
        crate::walk::layout_push(f0, Seq::empty(), buf@, 0, (n, 0usize, buf@.len() as usize, buf@.len() as usize), (n, h0.kids(n), h0.kids(n).len() as int));
        assert(f0.push((n, 0usize, buf@.len() as usize, buf@.len() as usize)) == frames@);
        assert(Seq::<(H::Id, Seq<H::Id>, int)>::empty().push((n, h0.kids(n), h0.kids(n).len() as int)) =~= gs);
        frames_ok_push(h0, Seq::empty(), (n, h0.kids(n), h0.kids(n).len() as int));
        frames_push(h0, prune, Seq::empty(), (n, h0.kids(n), h0.kids(n).len() as int));
        assert(h0.kids(n).take(h0.kids(n).len() as int) =~= h0.kids(n));
        assert(resume(h0, prune, gs) == hit_at(h0, n, prune));
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            h0 == *old(h),
            same_hit(*h, h0),
            frames_ok(h0, gs),
            crate::walk::layout(frames@, gs, buf@, buf@.len() as int),
            resume(h0, prune, gs) == hit_at(h0, n, prune),
        decreases left(h0, gs), gs.len()
    ))]
    while frames.len() > 0 {
        #[cfg(verus_keep_ghost)]
        proof! {
            reveal(crate::walk::layout);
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
            return None;
        };
        #[cfg(verus_keep_ghost)]
        proof! {
            crate::walk::layout_pop(before, gs, buf@, buf@.len() as int);
            assert(before.last() == (node, start, end, next));
            assert(before.drop_last() == frames@);
            assert(gs =~= below.push(top));
            frames_ok_drop(h0, gs);
            h0.kids_rank(node);
            frames_push(h0, prune, below, top);
        }
        if start < next {
            let k = buf[next - 1];
            M::append(&mut frames, (node, start, end, next - 1));
            #[cfg(verus_keep_ghost)]
            proof! {
                let (ks, i) = (top.1, top.2);
                assert(ks[i - 1] == buf@[next - 1]);
                visit(h0, prune, below, node, ks, i);
                assert(below.push((node, ks, i)) == gs);
                crate::walk::layout_push(before.drop_last(), below, buf@, start as int, (node, start, end, (next - 1) as usize), (node, ks, i - 1));
                gs = below.push((node, ks, i - 1));
                frames_ok_push(h0, below, (node, ks, i - 1));
            }
            if opens(h, k, prune) {
                #[cfg(verus_keep_ghost)]
                proof_decl! {
                    let ghost b0 = buf@;
                    let ghost f1 = frames@;
                }
                let kids = h.enter(k);
                let begin = buf.len();
                crate::walk::extend::<M, H::Id>(&mut buf, kids.as_slice());
                h.recycle(kids);
                M::append(&mut frames, (k, begin, buf.len(), buf.len()));
                #[cfg(verus_keep_ghost)]
                proof! {
                    let g1 = gs;
                    let kk = h0.kids(k);
                    crate::walk::layout_extend(f1, g1, b0, b0.len() as int, kk);
                    assert(buf@ == b0 + kk);
                    assert(buf@.subrange(begin as int, buf@.len() as int) =~= kk);
                    crate::walk::layout_push(f1, g1, buf@, b0.len() as int, (k, begin, buf@.len() as usize, buf@.len() as usize), (k, kk, kk.len() as int));
                    frames_ok_push(h0, g1, (k, kk, kk.len() as int));
                    gs = g1.push((k, kk, kk.len() as int));
                }
            }
        } else {
            h.leave(node);
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost b0 = buf@; }
            M::cut(&mut buf, start);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(top.1.take(0) =~= Seq::<H::Id>::empty());
                crate::walk::layout_cut(frames@, below, b0, start as int);
            }
            if h.takes_at(node) && h.inside_at(node) {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(hit_last(h0, top.1.take(0), prune, h0.rank(node)) is None);
                    assert(resume(h0, prune, gs) == Some(node));
                }
                // Found: leave every node still open, innermost first.
                #[cfg_attr(verus_keep_ghost, verus_spec(
                    invariant h0 == *old(h), same_hit(*h, h0), hit_at(h0, n, prune) == Some(node),
                    decreases frames@.len()
                ))]
                while frames.len() > 0 {
                    match M::take_last(&mut frames) {
                        Some((open, _, _, _)) => h.leave(open),
                        None => break,
                    }
                }
                return Some(node);
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                gs = below;
            }
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        reveal(crate::walk::layout);
        assert(gs.len() == 0);
    }
    None
}
