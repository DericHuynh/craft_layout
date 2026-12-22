//! Damage: the device-pixel rectangles an incremental frame repaints, and the
//! rectangle tests that decide which paint operations a frame replays.
//!
//! An incremental frame keeps the canvas's pixels outside the damage, and
//! inside it clears to the background and replays every operation of the
//! new frame that meets the damage. Verified with Verus
//! (`ui/proofs/repaint.rs`): these functions compute exactly what their
//! contracts state, and the result equals a full repaint of the new frame
//! whenever every operation that changed between the frames lies within the
//! damage (`incremental_repaint_is_full_repaint`).
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
use crate::memory::VecMemory;

#[path = "damage/partition.rs"]
pub mod partition;

/// A half-open rectangle of device pixels: `x0 <= x < x1`, `y0 <= y < y1`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct IRect {
    /// The left edge, included.
    pub x0: i32,
    /// The top edge, included.
    pub y0: i32,
    /// The right edge, excluded.
    pub x1: i32,
    /// The bottom edge, excluded.
    pub y1: i32,
}

/// The most rectangles a damage set holds; further damage merges. Each
/// rectangle replays only its own operations, so a few dozen cost little,
/// and they keep the strips around an occluder or a resized box apart.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const MAX_RECTS: usize = 32;

#[cfg(verus_keep_ghost)]
verus! {

/// The pixel `(x, y)` lies in `r`.
pub open spec fn contains(r: IRect, x: int, y: int) -> bool {
    r.x0 <= x < r.x1 && r.y0 <= y < r.y1
}

/// The pixel `(x, y)` lies in some rectangle of `d`.
pub open spec fn covered(d: Seq<IRect>, x: int, y: int) -> bool {
    exists|i: int| 0 <= i < d.len() && #[trigger] contains(d[i], x, y)
}

/// Some pixel lies in both rectangles.
pub open spec fn meets(a: IRect, b: IRect) -> bool {
    exists|x: int, y: int| #[trigger] contains(a, x, y) && contains(b, x, y)
}

/// `r` meets some rectangle of `d`.
pub open spec fn meets_any(r: IRect, d: Seq<IRect>) -> bool {
    exists|i: int| 0 <= i < d.len() && #[trigger] meets(r, d[i])
}

/// Every pixel of `inner` lies in `outer`.
pub open spec fn includes(outer: IRect, inner: IRect) -> bool {
    forall|x: int, y: int| #[trigger] contains(inner, x, y) ==> contains(outer, x, y)
}

/// Every pixel of `r` lies in the damage `d`.
pub open spec fn within(r: IRect, d: Seq<IRect>) -> bool {
    forall|x: int, y: int| #[trigger] contains(r, x, y) ==> covered(d, x, y)
}

} // verus!

/// Whether `r` covers no pixel.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(empty => ensures empty == (r.x0 >= r.x1 || r.y0 >= r.y1), no_unwind))]
pub fn is_empty(r: &IRect) -> bool {
    r.x0 >= r.x1 || r.y0 >= r.y1
}

/// Whether some pixel lies in both rectangles.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(met => ensures met == meets(*a, *b), no_unwind))]
pub fn intersects(a: &IRect, b: &IRect) -> bool {
    let x0 = if a.x0 > b.x0 { a.x0 } else { b.x0 };
    let x1 = if a.x1 < b.x1 { a.x1 } else { b.x1 };
    let y0 = if a.y0 > b.y0 { a.y0 } else { b.y0 };
    let y1 = if a.y1 < b.y1 { a.y1 } else { b.y1 };
    let met = x0 < x1 && y0 < y1;
    #[cfg(verus_keep_ghost)]
    proof! {
        if met {
            assert(contains(*a, x0 as int, y0 as int) && contains(*b, x0 as int, y0 as int));
        } else {
            assert forall|x: int, y: int| #[trigger] contains(*a, x, y) && contains(*b, x, y) implies false by {
                assert(x0 <= x < x1 && y0 <= y < y1);
            }
        }
    }
    met
}

/// Whether every pixel of `inner` lies in `outer`. An empty `inner` lies in
/// every rectangle.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(inside => ensures inside ==> includes(*outer, *inner), no_unwind))]
pub fn includes_rect(outer: &IRect, inner: &IRect) -> bool {
    is_empty(inner) || (outer.x0 <= inner.x0 && inner.x1 <= outer.x1 && outer.y0 <= inner.y0 && inner.y1 <= outer.y1)
}

/// A rectangle covering both: their bounding box, or the other one when one
/// is empty.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures includes(out, *a), includes(out, *b), no_unwind))]
pub fn union(a: &IRect, b: &IRect) -> IRect {
    if is_empty(a) {
        return *b;
    }
    if is_empty(b) {
        return *a;
    }
    IRect {
        x0: if a.x0 < b.x0 { a.x0 } else { b.x0 },
        y0: if a.y0 < b.y0 { a.y0 } else { b.y0 },
        x1: if a.x1 > b.x1 { a.x1 } else { b.x1 },
        y1: if a.y1 > b.y1 { a.y1 } else { b.y1 },
    }
}

/// Whether `r` meets some rectangle of `damage`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(met => ensures met == meets_any(*r, damage@), no_unwind))]
pub fn meets_damage(damage: &[IRect], r: &IRect) -> bool {
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= damage@.len(),
            forall|j: int| 0 <= j < i ==> !meets(*r, #[trigger] damage@[j]),
        decreases damage@.len() - i
    ))]
    while i < damage.len() {
        if intersects(r, &damage[i]) {
            return true;
        }
        i += 1;
    }
    false
}

/// The pixels in both rectangles.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures forall|x: int, y: int| #[trigger] contains(out, x, y) == (contains(*a, x, y) && contains(*b, x, y)), no_unwind))]
pub fn intersection(a: &IRect, b: &IRect) -> IRect {
    IRect {
        x0: if a.x0 > b.x0 { a.x0 } else { b.x0 },
        y0: if a.y0 > b.y0 { a.y0 } else { b.y0 },
        x1: if a.x1 < b.x1 { a.x1 } else { b.x1 },
        y1: if a.y1 < b.y1 { a.y1 } else { b.y1 },
    }
}

/// Four bands of `r` outside `cut`. Treat an inverted cut as empty:
/// opposing bands would otherwise overlap when a clip is off screen.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(b =>
    ensures
        forall|x: int, y: int| #[trigger] partition::pixel(b.0, x, y) + partition::pixel(b.1, x, y)
            + partition::pixel(b.2, x, y) + partition::pixel(b.3, x, y)
            == if contains(*cut, x, y) { 0 } else { partition::pixel(*r, x, y) },
        includes(*r, b.0), includes(*r, b.1), includes(*r, b.2), includes(*r, b.3),
    no_unwind))]
fn bands(r: &IRect, cut: &IRect) -> (IRect, IRect, IRect, IRect) {
    if is_empty(cut) {
        let empty = IRect { x0: 0, y0: 0, x1: 0, y1: 0 };
        return (*r, empty, empty, empty);
    }
    // The rows `cut` spans, within `r`.
    let mid_y0 = if r.y0 > cut.y0 { r.y0 } else { cut.y0 };
    let mid_y1 = if r.y1 < cut.y1 { r.y1 } else { cut.y1 };
    let top = IRect { x0: r.x0, y0: r.y0, x1: r.x1, y1: if cut.y0 < r.y1 { cut.y0 } else { r.y1 } };
    let bottom = IRect { x0: r.x0, y0: if cut.y1 > r.y0 { cut.y1 } else { r.y0 }, x1: r.x1, y1: r.y1 };
    let left = IRect { x0: r.x0, y0: mid_y0, x1: if cut.x0 < r.x1 { cut.x0 } else { r.x1 }, y1: mid_y1 };
    let right = IRect { x0: if cut.x1 > r.x0 { cut.x1 } else { r.x0 }, y0: mid_y0, x1: r.x1, y1: mid_y1 };
    (top, bottom, left, right)
}

/// Append four bands covering each pixel of `r` outside `cut` exactly once.
/// Some bands may be empty.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures
        final(out)@.len() == old(out)@.len() + 4,
        forall|x: int, y: int| #[trigger] partition::visits(final(out)@, x, y)
            == partition::visits(old(out)@, x, y) + (if contains(*cut, x, y) { 0 } else { partition::pixel(*r, x, y) }),
        forall|i: int| 0 <= i < old(out)@.len() ==> final(out)@[i] == old(out)@[i],
        forall|i: int| old(out)@.len() <= i < final(out)@.len() ==> includes(*r, #[trigger] final(out)@[i]),
        forall|x: int, y: int| #[trigger] contains(*r, x, y) && !contains(*cut, x, y)
            ==> exists|i: int| old(out)@.len() <= i < final(out)@.len() && #[trigger] contains(final(out)@[i], x, y),
    no_unwind))]
pub fn subtract<M: VecMemory>(r: &IRect, cut: &IRect, out: &mut Vec<IRect>) {
    let (top, bottom, left, right) = bands(r, cut);
    M::append(out, top);
    M::append(out, bottom);
    M::append(out, left);
    M::append(out, right);
    #[cfg(verus_keep_ghost)]
    proof! {
        let n = old(out)@.len() as int;
        assert(out@[n] == top && out@[n + 1] == bottom && out@[n + 2] == left && out@[n + 3] == right);
        assert(out@.take(n) =~= old(out)@);
        assert(out@.take(n + 4) =~= out@);
        assert forall|x: int, y: int| #[trigger] partition::visits(out@, x, y)
            == partition::visits(old(out)@, x, y) + (if contains(*cut, x, y) { 0 } else { partition::pixel(*r, x, y) }) by {
            partition::visits_step(out@, n, x, y);
            partition::visits_step(out@, n + 1, x, y);
            partition::visits_step(out@, n + 2, x, y);
            partition::visits_step(out@, n + 3, x, y);
        }
        assert forall|x: int, y: int| #[trigger] contains(*r, x, y) && !contains(*cut, x, y)
            implies exists|i: int| n <= i < out@.len() && #[trigger] contains(out@[i], x, y) by {
            assert(partition::pixel(top, x, y) + partition::pixel(bottom, x, y)
                + partition::pixel(left, x, y) + partition::pixel(right, x, y) == 1);
        }
    }
}

/// Whether every pixel of `r` lies in `damage` (checked against single
/// rectangles, so `false` can be conservative).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(inside => ensures inside ==> within(*r, damage@), no_unwind))]
pub fn within_damage(damage: &[IRect], r: &IRect) -> bool {
    if is_empty(r) {
        return true;
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(invariant i <= damage@.len(), decreases damage@.len() - i))]
    while i < damage.len() {
        if includes_rect(&damage[i], r) {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|x: int, y: int| #[trigger] contains(*r, x, y) implies covered(damage@, x, y) by {
                    assert(contains(damage@[i as int], x, y));
                }
            }
            return true;
        }
        i += 1;
    }
    false
}

/// Grow `damage` to cover `r`. The set keeps at most `MAX_RECTS`
/// rectangles: rectangles `r` includes go (it covers their pixels, and a
/// pass over each would draw them again), and once full, `r` merges into
/// the rectangle whose bounding box grows least.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires old(damage)@.len() <= MAX_RECTS,
    ensures
        final(damage)@.len() <= MAX_RECTS,
        forall|x: int, y: int| (covered(old(damage)@, x, y) || contains(r, x, y)) ==> #[trigger] covered(final(damage)@, x, y),
    no_unwind))]
pub fn add_damage<M: VecMemory>(damage: &mut Vec<IRect>, r: IRect) {
    if is_empty(&r) {
        return;
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= damage@.len(), damage@ == old(damage)@, damage@.len() <= MAX_RECTS,
        decreases damage@.len() - i
    ))]
    while i < damage.len() {
        if includes_rect(&damage[i], &r) {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|x: int, y: int| (covered(old(damage)@, x, y) || contains(r, x, y)) implies #[trigger] covered(damage@, x, y) by {
                    if contains(r, x, y) {
                        assert(contains(damage@[i as int], x, y));
                    }
                }
            }
            return;
        }
        i += 1;
    }
    // Keep, in order, the rectangles `r` does not include.
    let mut kept = 0;
    let mut k = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            kept <= k <= damage@.len(),
            damage@.len() == old(damage)@.len(),
            old(damage)@.len() <= MAX_RECTS,
            forall|j: int| k <= j < damage@.len() ==> damage@[j] == old(damage)@[j],
            forall|x: int, y: int, j: int| 0 <= j < k && #[trigger] contains(old(damage)@[j], x, y) && !contains(r, x, y)
                ==> exists|m: int| 0 <= m < kept && #[trigger] contains(damage@[m], x, y),
        decreases damage@.len() - k
    ))]
    while k < damage.len() {
        let d = damage[k];
        if !includes_rect(&r, &d) {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = damage@; }
            M::replace(damage, kept, d);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|x: int, y: int, j: int| 0 <= j < k + 1 && #[trigger] contains(old(damage)@[j], x, y) && !contains(r, x, y)
                    implies exists|m: int| 0 <= m < kept + 1 && #[trigger] contains(damage@[m], x, y) by {
                    if j == k as int {
                        assert(contains(damage@[kept as int], x, y));
                    } else {
                        let m = choose|m: int| 0 <= m < kept && #[trigger] contains(before[m], x, y);
                        assert(damage@[m] == before[m]);
                        assert(contains(damage@[m], x, y));
                    }
                }
            }
            kept += 1;
        } else {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|x: int, y: int, j: int| 0 <= j < k + 1 && #[trigger] contains(old(damage)@[j], x, y) && !contains(r, x, y)
                    implies exists|m: int| 0 <= m < kept && #[trigger] contains(damage@[m], x, y) by {
                    if j == k as int {
                        assert(includes(r, d));
                        assert(contains(r, x, y));
                    }
                }
            }
        }
        k += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost compacted = damage@; }
    M::cut(damage, kept);
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost mid = damage@; }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(mid == compacted.take(kept as int));
        assert forall|x: int, y: int| (covered(old(damage)@, x, y) || contains(r, x, y)) implies (covered(mid, x, y) || contains(r, x, y)) by {
            if covered(old(damage)@, x, y) && !contains(r, x, y) {
                let j = choose|j: int| 0 <= j < old(damage)@.len() && #[trigger] contains(old(damage)@[j], x, y);
                assert(0 <= j < k && contains(old(damage)@[j], x, y) && !contains(r, x, y));
                let m = choose|m: int| 0 <= m < kept && #[trigger] contains(compacted[m], x, y);
                assert(mid[m] == compacted[m]);
                assert(contains(mid[m], x, y));
            }
        }
    }
    if damage.len() < MAX_RECTS {
        M::append(damage, r);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|x: int, y: int| (covered(mid, x, y) || contains(r, x, y)) implies #[trigger] covered(damage@, x, y) by {
                if contains(r, x, y) {
                    assert(contains(damage@[damage@.len() - 1], x, y));
                } else {
                    let j = choose|j: int| 0 <= j < mid.len() && #[trigger] contains(mid[j], x, y);
                    assert(contains(damage@[j], x, y));
                }
            }
        }
        return;
    }
    // Merge into the rectangle whose perimeter grows least.
    let mut best = 0;
    let mut best_growth = i64::MAX;
    let mut j = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant j <= damage@.len(), damage@ == mid, damage@.len() == MAX_RECTS, best < MAX_RECTS,
        decreases damage@.len() - j
    ))]
    while j < damage.len() {
        let merged = union(&damage[j], &r);
        let growth = perimeter(&merged) - perimeter(&damage[j]);
        if growth < best_growth {
            best = j;
            best_growth = growth;
        }
        j += 1;
    }
    let merged = union(&damage[best], &r);
    M::replace(damage, best, merged);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|x: int, y: int| (covered(mid, x, y) || contains(r, x, y)) implies #[trigger] covered(damage@, x, y) by {
            if contains(r, x, y) {
                assert(contains(damage@[best as int], x, y));
            } else {
                let k = choose|k: int| 0 <= k < mid.len() && #[trigger] contains(mid[k], x, y);
                if k == best as int {
                    assert(contains(damage@[k], x, y));
                } else {
                    assert(damage@[k] == mid[k]);
                }
            }
        }
    }
}

/// Half the perimeter, as a growth measure.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(p => ensures -0x2_0000_0000 <= p <= 0x2_0000_0000, no_unwind))]
fn perimeter(r: &IRect) -> i64 {
    (r.x1 as i64 - r.x0 as i64) + (r.y1 as i64 - r.y0 as i64)
}
