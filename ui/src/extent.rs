//! Extents, verified with Verus (`ui/proofs/repaint.rs` includes this file).
//!
//! An element's extent is a content-space rectangle holding everything its
//! subtree may paint or hit. Frames build it from the element's own drawn
//! rectangle and bounds (`own_extent`) and grow it by each child's extent
//! unless the element clips (`absorb`); a child whose extent grows grows its
//! ancestors' the same way up to the first that clips. Each element then
//! keeps `local`: its extent holds its drawn rectangle and bounds, and,
//! unless it clips, each showing child's extent.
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
    spec fn own(&self, n: Self::Id) -> IRect;
    /// The rectangle its own units paint.
    spec fn drawn(&self, n: Self::Id) -> IRect;
    /// Its stored extent.
    spec fn ext(&self, n: Self::Id) -> IRect;
    /// Its place: the shift to the canvas, and the clip there.
    spec fn shift(&self, n: Self::Id) -> (int, int);
    spec fn clip(&self, n: Self::Id) -> IRect;
}

/// The element's extent holds what it paints and its bounds, and, unless it
/// clips, every showing child's extent.
pub open spec fn local<E: Extents>(e: E, n: E::Id) -> bool {
    e.shows(n) ==> {
        &&& includes(e.ext(n), e.drawn(n))
        &&& includes(e.ext(n), e.own(n))
        &&& !e.clips(n) ==> forall|i: int| 0 <= i < e.kids(n).len() && e.shows(#[trigger] e.kids(n)[i])
            ==> includes(e.ext(n), e.ext(e.kids(n)[i]))
    }
}

/// Places nest: a child of an element that does not clip shares its place;
/// a child of one that clips has its clip within the element's bounds on
/// the canvas.
pub open spec fn nests<E: Extents>(e: E, n: E::Id) -> bool {
    forall|i: int| 0 <= i < e.kids(n).len() ==> {
        let c = #[trigger] e.kids(n)[i];
        if e.clips(n) {
            forall|x: int, y: int| #[trigger] contains(e.clip(c), x, y)
                ==> placed(e.own(n), e.shift(n).0, e.shift(n).1, e.clip(n), x, y)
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
        assert forall|x: int, y: int| #[trigger] contains(w.extent(c), x, y) implies contains(w.extent(n), x, y) by {
            assert(contains(w.extent(c), x, y) == shown(e, c, e.ext(c), x, y));
            assert(contains(w.extent(n), x, y) == shown(e, n, e.ext(n), x, y));
            if e.clips(n) {
                assert(contains(e.clip(c), x, y));
                placed_includes(e.ext(n), e.own(n), e.shift(n).0, e.shift(n).1, e.clip(n), x, y);
            } else {
                assert(e.shift(c) == e.shift(n) && e.clip(c) == e.clip(n));
                assert(e.shows(e.kids(n)[i]));
                placed_includes(e.ext(n), e.ext(c), e.shift(n).0, e.shift(n).1, e.clip(n), x, y);
            }
        }
    }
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
    &&& forall|n: E::Id| #[trigger] f.inside(n) ==> e.shows(n) && contains(e.own(n), x - e.shift(n).0, y - e.shift(n).1)
    &&& forall|n: E::Id| #[trigger] f.in_extent(n) == (e.shows(n) && contains(e.ext(n), x - e.shift(n).0, y - e.shift(n).1))
}

/// Extents that keep `local`, in places that nest, bound hits:
/// `hit::pruning_is_exact` applies to the frame's hit test.
pub proof fn hit_bounded<E: Extents, F: crate::hit::HitForest<Id = E::Id>>(e: E, f: F, x: int, y: int)
    requires
        forall|n: E::Id| #[trigger] local(e, n),
        forall|n: E::Id| #[trigger] nests(e, n),
        hit_view(e, f, x, y),
    ensures crate::hit::bounded(f),
{
    assert forall|n: E::Id| #[trigger] f.inside(n) implies f.in_extent(n) by {
        assert(local(e, n));
    }
    assert forall|n: E::Id, i: int| 0 <= i < f.kids(n).len() && !f.clips(n) && f.in_extent(#[trigger] f.kids(n)[i])
        implies f.in_extent(n) by {
        assert(f.kids(n) == if e.shows(n) { e.kids(n) } else { Seq::empty() });
        let c = e.kids(n)[i];
        assert(local(e, n));
        assert(nests(e, n));
        assert(e.shift(c) == e.shift(n));
        assert(f.in_extent(c) == (e.shows(c) && contains(e.ext(c), x - e.shift(c).0, y - e.shift(c).1)));
        assert(includes(e.ext(n), e.ext(c)));
    }
}

/// A step that grows an element's extent to `grown` and keeps everything
/// else keeps `local` at every element, provided the element's own `local`
/// holds afterwards and its parent (when it shows and does not clip) holds
/// `grown`. `grow_extents` repeats it up to the first clipping ancestor; a
/// recompute closes an element with `own_extent` and `absorb`.
pub proof fn grow_keeps_local<E: Extents>(before: E, after: E, m: E::Id, n: E::Id)
    requires
        local(before, n),
        local(after, m),
        forall|k: E::Id| #[trigger] after.kids(k) == before.kids(k),
        forall|k: E::Id| #[trigger] after.shows(k) == before.shows(k),
        forall|k: E::Id| #[trigger] after.clips(k) == before.clips(k),
        forall|k: E::Id| #[trigger] after.own(k) == before.own(k),
        forall|k: E::Id| #[trigger] after.drawn(k) == before.drawn(k),
        forall|k: E::Id| k != m ==> #[trigger] after.ext(k) == before.ext(k),
        // The parent of `m`, when it shows and does not clip, holds the new
        // extent.
        forall|i: int| 0 <= i < before.kids(n).len() && before.kids(n)[i] == m && n != m
            && before.shows(n) && !before.clips(n) && before.shows(m) ==> includes(after.ext(n), after.ext(m)),
    ensures local(after, n),
{
    if n != m && after.shows(n) {
        assert(after.ext(n) == before.ext(n));
        if !after.clips(n) {
            assert forall|i: int| 0 <= i < after.kids(n).len() && after.shows(#[trigger] after.kids(n)[i])
                implies includes(after.ext(n), after.ext(after.kids(n)[i])) by {
                let c = before.kids(n)[i];
                if c != m {
                    assert(after.ext(c) == before.ext(c));
                }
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
        &&& !e.clips(n) ==> forall|i: int| 0 <= i < e.kids(n).len() && e.shows(#[trigger] e.kids(n)[i])
            && !todo.contains(e.kids(n)[i]) ==> includes(e.ext(n), e.ext(e.kids(n)[i]))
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

/// The element tree with its parent links, for growing extents.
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

    /// Whether `c`'s extent must stay within its parent `p`'s: false only
    /// when `c` does not show or `p` clips.
    fn grows_into(&self, c: Self::Id, p: Self::Id) -> (r: bool)
        ensures !r ==> !self.shows(c) || self.clips(p),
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

/// The same elements, whatever the extents.
pub open spec fn same_shape<E: Extents>(a: E, b: E) -> bool {
    &&& forall|k: E::Id| #[trigger] b.kids(k) == a.kids(k)
    &&& forall|k: E::Id| #[trigger] b.shows(k) == a.shows(k)
    &&& forall|k: E::Id| #[trigger] b.clips(k) == a.clips(k)
    &&& forall|k: E::Id| #[trigger] b.own(k) == a.own(k)
    &&& forall|k: E::Id| #[trigger] b.drawn(k) == a.drawn(k)
}

/// The same tree, whatever the extents.
pub open spec fn same_tree<G: Grow>(a: G, b: G) -> bool {
    &&& same_shape(a, b)
    &&& forall|k: G::Id| #[trigger] b.parent(k) == a.parent(k)
    &&& forall|k: G::Id| #[trigger] b.depth(k) == a.depth(k)
}

/// Settled, except that `m`'s parent may not hold `m`'s extent yet.
pub open spec fn pending<G: Grow>(e: G, todo: Set<G::Id>, m: G::Id) -> bool {
    &&& forall|n: G::Id| !todo.contains(n) && e.parent(m) != Some(n) ==> #[trigger] ok(e, todo, n)
    &&& forall|p: G::Id| e.parent(m) == Some(p) && !todo.contains(p) ==> #[trigger] ok(e, todo.insert(m), p)
}

/// A frame update of one waiting element `d`: its extent recomputed so its
/// own fact holds (`own_extent`, then `absorb` of every child), nothing
/// else changed. Then only its parent may miss its new extent: `grow`
/// fixes that.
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
            if after.shows(n) && !after.clips(n) {
                assert forall|i: int| 0 <= i < after.kids(n).len() && after.shows(#[trigger] after.kids(n)[i])
                    && !rest.contains(after.kids(n)[i]) implies includes(after.ext(n), after.ext(after.kids(n)[i])) by {
                    let c = after.kids(n)[i];
                    assert(after.parent(c) == Some(n));
                    assert(c != d);
                }
            }
        }
    }
    assert forall|p: G::Id| after.parent(d) == Some(p) && !rest.contains(p) implies #[trigger] ok(after, rest.insert(d), p) by {
        assert(p != d) by { before.tree(); }
        assert(ok(before, todo, p));
        assert(rest.insert(d) =~= todo);
        if after.shows(p) && !after.clips(p) {
            assert forall|i: int| 0 <= i < after.kids(p).len() && after.shows(#[trigger] after.kids(p)[i])
                && !todo.contains(after.kids(p)[i]) implies includes(after.ext(p), after.ext(after.kids(p)[i])) by {
                assert(after.kids(p)[i] != d);
            }
        }
    }
}

/// One step of `grow`: `p`, the parent of `c`, takes `grown`, which holds
/// its old extent and `c`'s. Now only `p`'s parent may miss `p`'s.
proof fn grow_step<G: Grow>(before: G, after: G, todo: Set<G::Id>, c: G::Id, p: G::Id, grown: IRect)
    requires
        pending(before, todo, c), before.parent(c) == Some(p), same_tree(before, after),
        after.ext(p) == grown, forall|k: G::Id| k != p ==> #[trigger] after.ext(k) == before.ext(k),
        includes(grown, before.ext(p)), includes(grown, before.ext(c)),
    ensures pending(after, todo, p),
{
    before.tree();
    after.tree();
    assert(c != p);
    assert forall|n: G::Id| !todo.contains(n) && after.parent(p) != Some(n) implies #[trigger] ok(after, todo, n) by {
        if n == p {
            assert(ok(before, todo.insert(c), p));
            if after.shows(p) && !after.clips(p) {
                assert forall|i: int| 0 <= i < after.kids(p).len() && after.shows(#[trigger] after.kids(p)[i])
                    && !todo.contains(after.kids(p)[i]) implies includes(after.ext(p), after.ext(after.kids(p)[i])) by {
                    let k = after.kids(p)[i];
                    if k != c { assert(includes(before.ext(p), before.ext(k))); }
                }
            }
        } else {
            assert(before.parent(c) != Some(n));
            assert(ok(before, todo, n));
            if after.shows(n) && !after.clips(n) {
                assert forall|i: int| 0 <= i < after.kids(n).len() && after.shows(#[trigger] after.kids(n)[i])
                    && !todo.contains(after.kids(n)[i]) implies includes(after.ext(n), after.ext(after.kids(n)[i])) by {
                    let k = after.kids(n)[i];
                    assert(after.parent(k) == Some(n));
                    assert(k != p);
                }
            }
        }
    }
    assert forall|q: G::Id| after.parent(p) == Some(q) && !todo.contains(q) implies #[trigger] ok(after, todo.insert(p), q) by {
        assert(before.depth(q) < before.depth(p));
        assert(before.depth(p) < before.depth(c));
        assert(q != p && q != c);
        assert(ok(before, todo, q));
        if after.shows(q) && !after.clips(q) {
            assert forall|i: int| 0 <= i < after.kids(q).len() && after.shows(#[trigger] after.kids(q)[i])
                && !todo.insert(p).contains(after.kids(q)[i]) implies includes(after.ext(q), after.ext(after.kids(q)[i])) by {
                let k = after.kids(q)[i];
                assert(k != p);
            }
        }
    }
}

/// `grow` stops: `c`'s parent `p` needs nothing more from it.
proof fn grow_done<G: Grow>(e: G, todo: Set<G::Id>, c: G::Id)
    requires
        pending(e, todo, c),
        forall|p: G::Id| e.parent(c) == Some(p) ==> !e.shows(c) || e.clips(p) || includes(e.ext(p), e.ext(c)),
    ensures settled(e, todo),
{
    assert forall|n: G::Id| !todo.contains(n) implies #[trigger] ok(e, todo, n) by {
        if e.parent(c) == Some(n) {
            assert(ok(e, todo.insert(c), n));
            if e.shows(n) && !e.clips(n) {
                assert forall|i: int| 0 <= i < e.kids(n).len() && e.shows(#[trigger] e.kids(n)[i])
                    && !todo.contains(e.kids(n)[i]) implies includes(e.ext(n), e.ext(e.kids(n)[i])) by {}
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

/// An extent grown by a child's extent, unless the element clips (its
/// children stay within its bounds).
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures includes(out, *extent), !clipping ==> includes(out, *child), clipping ==> out == *extent,
    no_unwind
))]
pub fn absorb(extent: &IRect, child: &IRect, clipping: bool) -> IRect {
    if clipping { *extent } else { union(extent, child) }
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
    /// Whether `c`'s extent must stay within its parent `p`'s: false only
    /// when `c` does not show or `p` clips.
    fn grows_into(&self, c: Self::Id, p: Self::Id) -> bool;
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

/// Grow `el`'s ancestors' extents to hold its new one, up to the first that
/// clips (its children stay within its bounds), that already holds it, or
/// whose child does not show. Whatever elements still wait (`todo`), if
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
        if !g.grows_into(child, parent) {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|todo: Set<G::Id>| #[trigger] pending(*old(g), todo, el) implies settled(*g, todo) by {
                    grow_done(*g, todo, child);
                }
            }
            return;
        }
        let held = g.ext_of(parent);
        let ext = g.ext_of(child);
        let grown = union(&held, &ext);
        if same_rect(&grown, &held) {
            #[cfg(verus_keep_ghost)]
            proof! {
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
            assert forall|todo: Set<G::Id>| #[trigger] pending(*old(g), todo, el) implies pending(*g, todo, parent) by {
                grow_step(g0, *g, todo, child, parent, grown);
            }
        }
        child = parent;
    }
}
