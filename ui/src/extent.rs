//! Extents, verified with Verus (`ui/proofs/repaint.rs` includes this file).
//!
//! An element's extent is a content-space rectangle holding everything its
//! subtree may paint or hit; its ink, everything its subtree paints. Both
//! are one theory (`Extents`), differing in what an element's rectangle
//! holds of its own besides its drawn rectangle (`own`): its bounds for the
//! extent, nothing for the ink. Frames build each from the element's own
//! part and grow it by each child's (`absorb`): a child's rectangle, or,
//! when the element clips (the child may lie in a scrolled space), the
//! element's bounds once the child's is not empty. A child whose rectangle
//! grows grows its ancestors' the same way (`grow`). Each element then keeps
//! `local`: its rectangle holds its drawn rectangle, its own part, and what
//! each showing child needs of it (`holds`).
//!
//! The ink is what moving, adding or removing a subtree damages: the
//! subtree draws within it (`draws_within`), so its units, old and new, lie
//! wholly in that damage, whatever its layout bounds (a transparent
//! full-screen backdrop costs nothing).
//!
//! Places put a content space on the canvas (`space::device` of the
//! rectangle clamped into `space::LIMIT`, `place_device`). A child shares its
//! parent's place unless the parent clips; then its clip lies within the
//! parent's bounds on the canvas (`nests`).
//!
//! From `local` at every element and `nests`, `walk_covers` derives
//! `walk::covers` for the frame walks' view (each showing element's extent
//! and drawn rectangle on the canvas; a hidden element is an empty leaf),
//! the hypothesis of `walk::pruned_in_order`; and `hit_bounded` derives
//! `hit::bounded`, the hypothesis of `hit::pruning_is_exact`. What remains
//! the frame code's is that its stored extents keep `local`: that every
//! change to an element's drawn rectangle, bounds, children or clipping
//! recomputes it, and every change to a showing child's extent grows it.
//! `graph::check_frame` checks `walk::covers` and `hit::bounded` on every
//! checked frame.
#![allow(unexpected_cfgs)]

use crate::damage::*;
#[cfg(verus_keep_ghost)]
use crate::space::{LIMIT, small, small_shift};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {

/// The canvas pixel `(x, y)` shows content pixel `(x - dx, y - dy)` of `r`:
/// a pixel within `LIMIT`, and within `clip`.
pub open spec fn placed(r: IRect, dx: int, dy: int, clip: IRect, x: int, y: int) -> bool {
    &&& contains(r, x - dx, y - dy)
    &&& -LIMIT <= x - dx < LIMIT && -LIMIT <= y - dy < LIMIT
    &&& contains(clip, x, y)
}

/// The element tree as its stored extents describe it, in content space.
pub trait Extents {
    type Id;
    /// The element's children, in paint order.
    spec fn kids(&self, n: Self::Id) -> Seq<Self::Id>;
    /// The element and every ancestor show (none is hidden). Its segment's
    /// bounds are then its layout bounds, which its children's clip uses.
    spec fn shows(&self, n: Self::Id) -> bool;
    /// The element clips its children to its bounds.
    spec fn clips(&self, n: Self::Id) -> bool;
    /// The element's bounds, as its segment records them.
    spec fn bounds(&self, n: Self::Id) -> IRect;
    /// What its rectangle holds of its own besides its drawn rectangle: its
    /// bounds for extents, nothing for ink.
    spec fn own(&self, n: Self::Id) -> IRect;
    /// The rectangle its own units paint.
    spec fn drawn(&self, n: Self::Id) -> IRect;
    /// Its stored rectangle (extent or ink).
    spec fn ext(&self, n: Self::Id) -> IRect;
    /// Its place: the shift to the canvas, and the clip there.
    spec fn shift(&self, n: Self::Id) -> (int, int);
    spec fn clip(&self, n: Self::Id) -> IRect;
}

/// Some pixel lies in `r`.
pub open spec fn nonempty(r: IRect) -> bool {
    r.x0 < r.x1 && r.y0 < r.y1
}

/// What a showing child `c` needs of `n`'s rectangle: its own, or, when `n`
/// clips (`c` may lie in a scrolled space), `n`'s bounds once `c`'s is not
/// empty.
pub open spec fn holds<E: Extents>(e: E, n: E::Id, c: E::Id) -> bool {
    e.shows(c) ==> if e.clips(n) {
        nonempty(e.ext(c)) ==> includes(e.ext(n), e.bounds(n))
    } else {
        includes(e.ext(n), e.ext(c))
    }
}

/// The element's rectangle holds what it paints, its own part, and what
/// each child needs.
pub open spec fn local<E: Extents>(e: E, n: E::Id) -> bool {
    e.shows(n) ==> {
        &&& includes(e.ext(n), e.drawn(n))
        &&& includes(e.ext(n), e.own(n))
        &&& forall|i: int| 0 <= i < e.kids(n).len() ==> #[trigger] holds(e, n, e.kids(n)[i])
    }
}

/// Containing a pixel, a rectangle is not empty.
pub proof fn contains_nonempty(r: IRect, x: int, y: int)
    requires contains(r, x, y),
    ensures nonempty(r),
{
}

/// Holding more keeps what a child needs.
pub proof fn holds_wider<E: Extents>(before: E, after: E, n: E::Id, c: E::Id)
    requires
        holds(before, n, c), includes(after.ext(n), before.ext(n)), after.ext(c) == before.ext(c),
        after.shows(c) == before.shows(c), after.clips(n) == before.clips(n), after.bounds(n) == before.bounds(n),
    ensures holds(after, n, c),
{
}

/// Places nest: a child of an element that does not clip shares its place;
/// a child of one that clips has its clip within the element's bounds on
/// the canvas.
pub open spec fn nests<E: Extents>(e: E, n: E::Id) -> bool {
    forall|i: int| 0 <= i < e.kids(n).len() ==> {
        let c = #[trigger] e.kids(n)[i];
        if e.clips(n) {
            forall|x: int, y: int| #[trigger] contains(e.clip(c), x, y)
                ==> placed(e.bounds(n), e.shift(n).0, e.shift(n).1, e.clip(n), x, y)
        } else {
            e.shift(c) == e.shift(n) && e.clip(c) == e.clip(n)
        }
    }
}

/// `r` on the canvas at `n`'s place, when `n` shows.
pub open spec fn shown<E: Extents>(e: E, n: E::Id, r: IRect, x: int, y: int) -> bool {
    e.shows(n) && placed(r, e.shift(n).0, e.shift(n).1, e.clip(n), x, y)
}

/// The frame walks' view of the element tree (`walk::Forest`): a showing
/// element's children, extent and drawn rectangle on the canvas at its
/// place; an element that does not show is an empty leaf (the walks never
/// enter it: they stop at the hidden ancestor).
pub open spec fn walk_view<E: Extents, W: crate::walk::Forest<Id = E::Id>>(e: E, w: W) -> bool {
    &&& forall|n: E::Id| #[trigger] w.kids(n) == if e.shows(n) { e.kids(n) } else { Seq::empty() }
    &&& forall|n: E::Id, x: int, y: int| #[trigger] contains(w.extent(n), x, y) == shown(e, n, e.ext(n), x, y)
    &&& forall|n: E::Id, x: int, y: int| #[trigger] contains(w.drawn(n), x, y) == shown(e, n, e.drawn(n), x, y)
}

/// Placing keeps inclusion.
pub proof fn placed_includes(a: IRect, b: IRect, dx: int, dy: int, clip: IRect, x: int, y: int)
    requires includes(a, b), placed(b, dx, dy, clip, x, y),
    ensures placed(a, dx, dy, clip, x, y),
{
    assert(contains(b, x - dx, y - dy));
}

/// Extents that keep `local`, in places that nest, cover in the frame
/// walks' view: `walk::pruned_in_order` applies to the frame's walks.
pub proof fn walk_covers<E: Extents, W: crate::walk::Forest<Id = E::Id>>(e: E, w: W)
    requires
        forall|n: E::Id| #[trigger] local(e, n),
        forall|n: E::Id| #[trigger] nests(e, n),
        walk_view(e, w),
    ensures crate::walk::covers(w),
{
    assert forall|n: E::Id| #[trigger] includes(w.extent(n), w.drawn(n)) by {
        assert(local(e, n));
        assert forall|x: int, y: int| #[trigger] contains(w.drawn(n), x, y) implies contains(w.extent(n), x, y) by {
            assert(contains(w.drawn(n), x, y) == shown(e, n, e.drawn(n), x, y));
            assert(contains(w.extent(n), x, y) == shown(e, n, e.ext(n), x, y));
            if e.shows(n) {
                placed_includes(e.ext(n), e.drawn(n), e.shift(n).0, e.shift(n).1, e.clip(n), x, y);
            }
        }
    }
    assert forall|n: E::Id, i: int| 0 <= i < w.kids(n).len()
        implies #[trigger] includes(w.extent(n), w.extent(w.kids(n)[i])) by {
        assert(w.kids(n) == if e.shows(n) { e.kids(n) } else { Seq::empty() });
        assert(e.shows(n));
        let c = e.kids(n)[i];
        assert(w.kids(n)[i] == c);
        assert(local(e, n));
        assert(nests(e, n));
        assert(holds(e, n, c));
        assert forall|x: int, y: int| #[trigger] contains(w.extent(c), x, y) implies contains(w.extent(n), x, y) by {
            assert(contains(w.extent(c), x, y) == shown(e, c, e.ext(c), x, y));
            assert(contains(w.extent(n), x, y) == shown(e, n, e.ext(n), x, y));
            contains_nonempty(e.ext(c), x - e.shift(c).0, y - e.shift(c).1);
            if e.clips(n) {
                assert(contains(e.clip(c), x, y));
                placed_includes(e.ext(n), e.bounds(n), e.shift(n).0, e.shift(n).1, e.clip(n), x, y);
            } else {
                assert(e.shift(c) == e.shift(n) && e.clip(c) == e.clip(n));
                placed_includes(e.ext(n), e.ext(c), e.shift(n).0, e.shift(n).1, e.clip(n), x, y);
            }
        }
    }
}

/// A subtree draws within its root's rectangle on the canvas: every unit
/// of it, at the root's place. With ink, damage holding a subtree's ink
/// where it was and where it is holds every unit the move, insertion or
/// removal changes (`walk::subtree_inside`).
pub proof fn draws_within<E: Extents, W: crate::walk::Forest<Id = E::Id>>(e: E, w: W, n: E::Id)
    requires
        forall|n: E::Id| #[trigger] local(e, n),
        forall|n: E::Id| #[trigger] nests(e, n),
        walk_view(e, w),
    ensures crate::walk::inside(w, crate::walk::subtree(w, n), w.extent(n)),
{
    walk_covers(e, w);
    crate::walk::subtree_inside(w, n);
}

/// The hit test's view of the element tree for the pixel `(x, y)`
/// (`hit::HitForest`): the same children, showing and clipping; the pixel,
/// moved by the element's place shift, lies in its bounds only within its
/// segment's bounds, and in its extent exactly when it lies in the stored
/// extent. A hidden element is a leaf (the search never enters it).
pub open spec fn hit_view<E: Extents, F: crate::hit::HitForest<Id = E::Id>>(e: E, f: F, x: int, y: int) -> bool {
    &&& forall|n: E::Id| #[trigger] f.kids(n) == if e.shows(n) { e.kids(n) } else { Seq::empty() }
    &&& forall|n: E::Id| #[trigger] f.shows(n) == e.shows(n)
    &&& forall|n: E::Id| #[trigger] f.clips(n) == e.clips(n)
    &&& forall|n: E::Id| #[trigger] f.inside(n) ==> e.shows(n) && contains(e.bounds(n), x - e.shift(n).0, y - e.shift(n).1)
    &&& forall|n: E::Id| #[trigger] f.in_extent(n) == (e.shows(n) && contains(e.ext(n), x - e.shift(n).0, y - e.shift(n).1))
}

/// Extents (holding their bounds) that keep `local`, in places that
/// nest, bound hits: `hit::pruning_is_exact` applies to the frame's hit
/// test.
pub proof fn hit_bounded<E: Extents, F: crate::hit::HitForest<Id = E::Id>>(e: E, f: F, x: int, y: int)
    requires
        forall|n: E::Id| #[trigger] local(e, n),
        forall|n: E::Id| #[trigger] nests(e, n),
        forall|n: E::Id| #[trigger] e.own(n) == e.bounds(n),
        hit_view(e, f, x, y),
    ensures crate::hit::bounded(f),
{
    assert forall|n: E::Id| #[trigger] f.inside(n) implies f.in_extent(n) by {
        assert(local(e, n));
        assert(e.own(n) == e.bounds(n));
    }
    assert forall|n: E::Id, i: int| 0 <= i < f.kids(n).len() && !f.clips(n) && f.in_extent(#[trigger] f.kids(n)[i])
        implies f.in_extent(n) by {
        assert(f.kids(n) == if e.shows(n) { e.kids(n) } else { Seq::empty() });
        let c = e.kids(n)[i];
        assert(local(e, n));
        assert(nests(e, n));
        assert(e.shift(c) == e.shift(n));
        assert(f.in_extent(c) == (e.shows(c) && contains(e.ext(c), x - e.shift(c).0, y - e.shift(c).1)));
        assert(holds(e, n, c));
        assert(includes(e.ext(n), e.ext(c)));
    }
}

/// A step that grows an element's rectangle and keeps everything else
/// keeps `local` at every element, provided the element's own `local`
/// holds afterwards and its parent holds what it needs of it. `grow`
/// repeats it up the ancestors; a recompute closes an element with its own
/// part and `absorb`.
pub proof fn grow_keeps_local<E: Extents>(before: E, after: E, m: E::Id, n: E::Id)
    requires
        local(before, n),
        local(after, m),
        same_shape(before, after),
        forall|k: E::Id| k != m ==> #[trigger] after.ext(k) == before.ext(k),
        // The parent of `m` holds what `m` needs of it.
        forall|i: int| 0 <= i < before.kids(n).len() && before.kids(n)[i] == m && n != m ==> holds(after, n, m),
    ensures local(after, n),
{
    if n != m && after.shows(n) {
        assert(after.ext(n) == before.ext(n));
        assert forall|i: int| 0 <= i < after.kids(n).len() implies #[trigger] holds(after, n, after.kids(n)[i]) by {
            let c = before.kids(n)[i];
            if c != m {
                assert(holds(before, n, c));
                holds_wider(before, after, n, c);
            }
        }
    }
}


/// `n`'s fact with the children in `todo` excused: what holds while they
/// still wait for their frame update.
pub open spec fn ok<E: Extents>(e: E, todo: Set<E::Id>, n: E::Id) -> bool {
    e.shows(n) ==> {
        &&& includes(e.ext(n), e.drawn(n))
        &&& includes(e.ext(n), e.own(n))
        &&& forall|i: int| 0 <= i < e.kids(n).len() && !todo.contains(e.kids(n)[i]) ==> #[trigger] holds(e, n, e.kids(n)[i])
    }
}

/// Every element not waiting for its update keeps its fact, excusing the
/// children that wait. With none waiting, every element keeps `local`.
pub open spec fn settled<E: Extents>(e: E, todo: Set<E::Id>) -> bool {
    forall|n: E::Id| !todo.contains(n) ==> #[trigger] ok(e, todo, n)
}

pub proof fn settled_local<E: Extents>(e: E, n: E::Id)
    requires settled(e, Set::empty()),
    ensures local(e, n),
{
    assert(ok(e, Set::empty(), n));
}

/// The element tree with its parent links, for growing rectangles.
pub trait Grow: Extents + Sized {
    spec fn parent(&self, n: Self::Id) -> Option<Self::Id>;
    /// Decreases from an element to its parent.
    spec fn depth(&self, n: Self::Id) -> nat;

    proof fn tree(&self)
        ensures
            forall|p: Self::Id, i: int| 0 <= i < self.kids(p).len() ==> #[trigger] self.parent(self.kids(p)[i]) == Some(p),
            forall|n: Self::Id| #[trigger] self.parent(n) is Some ==> self.depth(self.parent(n).unwrap()) < self.depth(n);

    fn parent_of(&self, n: Self::Id) -> (r: Option<Self::Id>)
        ensures r == self.parent(n),
        no_unwind;

    /// What `c` needs of its parent `p`'s rectangle: nothing when that
    /// already holds whatever `p`'s is (`c` does not show, or `p` clips and
    /// `c`'s is empty); else `c`'s own, or `p`'s bounds when `p` clips.
    fn need_of(&self, c: Self::Id, p: Self::Id) -> (r: Option<IRect>)
        ensures
            r is None ==> holds(*self, p, c),
            r matches Some(need) ==> self.shows(c) && need == if self.clips(p) { self.bounds(p) } else { self.ext(c) },
        no_unwind;

    fn ext_of(&self, n: Self::Id) -> (r: IRect)
        ensures r == self.ext(n),
        no_unwind;

    fn set_ext(&mut self, n: Self::Id, r: IRect)
        ensures
            same_shape(*old(self), *final(self)),
            forall|k: Self::Id| #[trigger] final(self).parent(k) == old(self).parent(k),
            forall|k: Self::Id| #[trigger] final(self).depth(k) == old(self).depth(k),
            final(self).ext(n) == r,
            forall|k: Self::Id| k != n ==> #[trigger] final(self).ext(k) == old(self).ext(k),
        no_unwind;
}

/// The same elements, whatever the rectangles.
pub open spec fn same_shape<E: Extents>(a: E, b: E) -> bool {
    &&& forall|k: E::Id| #[trigger] b.kids(k) == a.kids(k)
    &&& forall|k: E::Id| #[trigger] b.shows(k) == a.shows(k)
    &&& forall|k: E::Id| #[trigger] b.clips(k) == a.clips(k)
    &&& forall|k: E::Id| #[trigger] b.bounds(k) == a.bounds(k)
    &&& forall|k: E::Id| #[trigger] b.own(k) == a.own(k)
    &&& forall|k: E::Id| #[trigger] b.drawn(k) == a.drawn(k)
}

/// The same tree, whatever the rectangles.
pub open spec fn same_tree<G: Grow>(a: G, b: G) -> bool {
    &&& same_shape(a, b)
    &&& forall|k: G::Id| #[trigger] b.parent(k) == a.parent(k)
    &&& forall|k: G::Id| #[trigger] b.depth(k) == a.depth(k)
}

/// Settled, except that `m`'s parent may not hold what `m` needs yet.
pub open spec fn pending<G: Grow>(e: G, todo: Set<G::Id>, m: G::Id) -> bool {
    &&& forall|n: G::Id| !todo.contains(n) && e.parent(m) != Some(n) ==> #[trigger] ok(e, todo, n)
    &&& forall|p: G::Id| e.parent(m) == Some(p) && !todo.contains(p) ==> #[trigger] ok(e, todo.insert(m), p)
}

/// A frame update of one waiting element `d`: its rectangle recomputed so
/// its own fact holds (its own part, then `absorb` of every child), nothing
/// else changed. Then only its parent may miss what it needs: `grow` fixes
/// that.
pub proof fn recompute_step<G: Grow>(before: G, after: G, todo: Set<G::Id>, d: G::Id)
    requires
        settled(before, todo), todo.contains(d), same_tree(before, after),
        forall|k: G::Id| k != d ==> #[trigger] after.ext(k) == before.ext(k),
        ok(after, todo.remove(d), d),
    ensures pending(after, todo.remove(d), d),
{
    let rest = todo.remove(d);
    after.tree();
    assert forall|n: G::Id| !rest.contains(n) && after.parent(d) != Some(n) implies #[trigger] ok(after, rest, n) by {
        if n != d {
            assert(ok(before, todo, n));
            if after.shows(n) {
                assert forall|i: int| 0 <= i < after.kids(n).len() && !rest.contains(after.kids(n)[i])
                    implies #[trigger] holds(after, n, after.kids(n)[i]) by {
                    let c = after.kids(n)[i];
                    assert(after.parent(c) == Some(n));
                    assert(c != d);
                    assert(holds(before, n, c));
                    holds_wider(before, after, n, c);
                }
            }
        }
    }
    assert forall|p: G::Id| after.parent(d) == Some(p) && !rest.contains(p) implies #[trigger] ok(after, rest.insert(d), p) by {
        assert(p != d) by { before.tree(); }
        assert(ok(before, todo, p));
        assert(rest.insert(d) =~= todo);
        if after.shows(p) {
            assert forall|i: int| 0 <= i < after.kids(p).len() && !todo.contains(after.kids(p)[i])
                implies #[trigger] holds(after, p, after.kids(p)[i]) by {
                let c = after.kids(p)[i];
                assert(c != d);
                assert(holds(before, p, c));
                holds_wider(before, after, p, c);
            }
        }
    }
}

/// One step of `grow`: `p`, the parent of `c`, takes `grown`, which holds
/// its old rectangle and what `c` needs. Now only `p`'s parent may miss
/// what `p` needs.
proof fn grow_step<G: Grow>(before: G, after: G, todo: Set<G::Id>, c: G::Id, p: G::Id, grown: IRect)
    requires
        pending(before, todo, c), before.parent(c) == Some(p), same_tree(before, after),
        after.ext(p) == grown, forall|k: G::Id| k != p ==> #[trigger] after.ext(k) == before.ext(k),
        includes(grown, before.ext(p)), holds(after, p, c),
    ensures pending(after, todo, p),
{
    before.tree();
    after.tree();
    assert(c != p);
    assert forall|n: G::Id| !todo.contains(n) && after.parent(p) != Some(n) implies #[trigger] ok(after, todo, n) by {
        if n == p {
            assert(ok(before, todo.insert(c), p));
            if after.shows(p) {
                assert forall|i: int| 0 <= i < after.kids(p).len() && !todo.contains(after.kids(p)[i])
                    implies #[trigger] holds(after, p, after.kids(p)[i]) by {
                    let k = after.kids(p)[i];
                    if k != c {
                        assert(after.parent(k) == Some(p));
                        assert(k != p);
                        assert(holds(before, p, k));
                        holds_wider(before, after, p, k);
                    }
                }
            }
        } else {
            assert(before.parent(c) != Some(n));
            assert(ok(before, todo, n));
            if after.shows(n) {
                assert forall|i: int| 0 <= i < after.kids(n).len() && !todo.contains(after.kids(n)[i])
                    implies #[trigger] holds(after, n, after.kids(n)[i]) by {
                    let k = after.kids(n)[i];
                    assert(after.parent(k) == Some(n));
                    assert(k != p);
                    assert(holds(before, n, k));
                    holds_wider(before, after, n, k);
                }
            }
        }
    }
    assert forall|q: G::Id| after.parent(p) == Some(q) && !todo.contains(q) implies #[trigger] ok(after, todo.insert(p), q) by {
        assert(before.depth(q) < before.depth(p));
        assert(before.depth(p) < before.depth(c));
        assert(q != p && q != c);
        assert(ok(before, todo, q));
        if after.shows(q) {
            assert forall|i: int| 0 <= i < after.kids(q).len() && !todo.insert(p).contains(after.kids(q)[i])
                implies #[trigger] holds(after, q, after.kids(q)[i]) by {
                let k = after.kids(q)[i];
                assert(k != p);
                assert(holds(before, q, k));
                holds_wider(before, after, q, k);
            }
        }
    }
}

/// `grow` stops: `c`'s parent `p` holds what `c` needs.
proof fn grow_done<G: Grow>(e: G, todo: Set<G::Id>, c: G::Id)
    requires
        pending(e, todo, c),
        forall|p: G::Id| e.parent(c) == Some(p) ==> #[trigger] holds(e, p, c),
    ensures settled(e, todo),
{
    assert forall|n: G::Id| !todo.contains(n) implies #[trigger] ok(e, todo, n) by {
        if e.parent(c) == Some(n) {
            assert(ok(e, todo.insert(c), n));
            assert(holds(e, n, c));
            if e.shows(n) {
                assert forall|i: int| 0 <= i < e.kids(n).len() && !todo.contains(e.kids(n)[i])
                    implies #[trigger] holds(e, n, e.kids(n)[i]) by {
                    if e.kids(n)[i] != c {
                        assert(!todo.insert(c).contains(e.kids(n)[i]));
                    }
                }
            }
        }
    }
}
} // verus!

/// An element's extent before its children: its drawn rectangle and its
/// bounds.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures includes(out, *drawn), includes(out, *bounds), no_unwind))]
pub fn own_extent(drawn: &IRect, bounds: &IRect) -> IRect {
    union(drawn, bounds)
}

/// A rectangle grown by what a child needs of it (`holds`): the child's,
/// or, when the element clips, the element's `bounds` once the child's is
/// not empty. An extent already holds its bounds, so a clipping element's
/// extent stays as it is.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures
        includes(out, *extent),
        !clipping ==> includes(out, *child),
        clipping && nonempty(*child) ==> includes(out, *bounds),
    no_unwind
))]
pub fn absorb(extent: &IRect, child: &IRect, clipping: bool, bounds: &IRect) -> IRect {
    if clipping {
        if is_empty(child) { *extent } else { union(extent, bounds) }
    } else {
        union(extent, child)
    }
}

/// Content rectangle `r` on the canvas at a place: clamped into `LIMIT`,
/// moved by `(dx, dy)` and clipped to `clip`. Exactly the `placed` pixels.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires small_shift(dx, dy),
    ensures forall|x: int, y: int| #[trigger] contains(out, x, y) == placed(*r, dx as int, dy as int, *clip, x, y),
    no_unwind
))]
pub fn place_device(r: &IRect, dx: i32, dy: i32, clip: &IRect) -> IRect {
    let inside = crate::space::bounded(r);
    let out = crate::space::device(&inside, dx, dy, clip);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(small(inside));
        assert forall|x: int, y: int| #[trigger] contains(out, x, y) == placed(*r, dx as int, dy as int, *clip, x, y) by {
            assert(contains(out, x, y) == (contains(inside, x - dx, y - dy) && contains(*clip, x, y)));
            if contains(inside, x - dx, y - dy) {
                assert(-LIMIT <= inside.x0 && inside.x1 <= LIMIT && -LIMIT <= inside.y0 && inside.y1 <= LIMIT);
            }
        }
    }
    out
}


/// The element tree with its parent links, for growing extents.
#[cfg(not(verus_keep_ghost))]
pub trait Grow {
    type Id: Copy;
    fn parent_of(&self, n: Self::Id) -> Option<Self::Id>;
    /// What `c` needs of its parent `p`'s rectangle: nothing when `c` does
    /// not show or `p` clips and `c`'s is empty; else `c`'s own, or `p`'s
    /// bounds when `p` clips.
    fn need_of(&self, c: Self::Id, p: Self::Id) -> Option<IRect>;
    fn ext_of(&self, n: Self::Id) -> IRect;
    fn set_ext(&mut self, n: Self::Id, r: IRect);
}

/// Whether two rectangles are equal.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (*a == *b), no_unwind))]
fn same_rect(a: &IRect, b: &IRect) -> bool {
    a.x0 == b.x0 && a.y0 == b.y0 && a.x1 == b.x1 && a.y1 == b.y1
}

/// Grow `el`'s ancestors' rectangles to hold what each child needs, up to
/// the first that already holds it, or whose child needs nothing. Whatever elements still wait (`todo`), if
/// only `el`'s parent missed `el`'s extent before, all is settled after.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures forall|todo: Set<G::Id>| #[trigger] pending(*old(g), todo, el) ==> settled(*final(g), todo),
    no_unwind
))]
pub fn grow<G: Grow>(g: &mut G, el: G::Id) where G::Id: Copy {
    let mut child = el;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant forall|todo: Set<G::Id>| #[trigger] pending(*old(g), todo, el) ==> pending(*g, todo, child),
        decreases g.depth(child),
    ))]
    loop {
        let Some(parent) = g.parent_of(child) else {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|todo: Set<G::Id>| #[trigger] pending(*old(g), todo, el) implies settled(*g, todo) by {
                    grow_done(*g, todo, child);
                }
            }
            return;
        };
        let Some(need) = g.need_of(child, parent) else {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|todo: Set<G::Id>| #[trigger] pending(*old(g), todo, el) implies settled(*g, todo) by {
                    grow_done(*g, todo, child);
                }
            }
            return;
        };
        let held = g.ext_of(parent);
        let grown = union(&held, &need);
        if same_rect(&grown, &held) {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(includes(held, need));
                assert(holds(*g, parent, child));
                assert forall|todo: Set<G::Id>| #[trigger] pending(*old(g), todo, el) implies settled(*g, todo) by {
                    grow_done(*g, todo, child);
                }
            }
            return;
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost g0 = *g; }
        g.set_ext(parent, grown);
        #[cfg(verus_keep_ghost)]
        proof! {
            g0.tree();
            assert(child != parent);
            assert(g.ext(child) == g0.ext(child));
            assert(holds(*g, parent, child));
            assert forall|todo: Set<G::Id>| #[trigger] pending(*old(g), todo, el) implies pending(*g, todo, parent) by {
                grow_step(g0, *g, todo, child, parent, grown);
            }
        }
        child = parent;
    }
}
