//! Culling a renderer's draws, verified with Verus (`ui/proofs/repaint.rs`
//! includes this file): each draw of one target, in order, keeps only the
//! pixels where it can still change the result, as disjoint rectangles.
//!
//! A draw is a rectangle of pixels the renderer shades (`bounds`), where
//! some pixels are known to be written whatever lies below (`opaque`: an
//! opaque fill at full coverage, a clear) and some to be left as they are
//! (`zero`: a border's coverage is exactly 0 inside its inner edge). A
//! draw's pixel may go when it is in its `zero` rectangles, or when a later
//! draw writes it opaquely: nothing it writes there survives.
//!
//! `culled_paints_the_same` proves, over any per-pixel drawing functions
//! with those two properties, that painting each draw over its pieces gives
//! every pixel the value painting each draw over its whole bounds gives.
//! The pieces of a draw are pairwise disjoint, so a renderer that shades a
//! rectangle's pixels once shades each of the draw's pixels at most once,
//! as the model applies it. That a fill's coverage is exactly 1 where it
//! says it is opaque and a border's exactly 0 where it says zero are the
//! renderer's premises (its shader), which `ui/gpu/tests/cull.rs` tests.
#![allow(unexpected_cfgs)]
#![allow(clippy::ptr_arg)]
#![allow(unused_variables, unused_assignments)]
#![allow(clippy::vec_init_then_push)]

#[allow(unused_imports)]
use alloc::vec::Vec;
use crate::damage::*;
use crate::memory::VecMemory;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// One draw: the pixels it shades, where it writes whatever is below
/// (`opaque0..2`) and where it changes nothing (`zero0`, `zero1`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Draw {
    /// The pixels it shades.
    pub bounds: IRect,
    /// A rectangle it paints opaquely, hiding what is below.
    pub opaque0: IRect,
    /// A second rectangle it paints opaquely.
    pub opaque1: IRect,
    /// A third rectangle it paints opaquely.
    pub opaque2: IRect,
    /// A rectangle where it changes nothing.
    pub zero0: IRect,
    /// A second rectangle where it changes nothing.
    pub zero1: IRect,
}

/// At most this many rectangles per draw: further cuts are skipped (a draw
/// may keep pixels it could lose, never lose one it must keep).
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const MAX_PIECES: usize = 64;
/// At most this many opaque rectangles of later draws are cut away: the
/// largest, largest first.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const MAX_COVERS: usize = 64;

#[cfg(verus_keep_ghost)]
verus! {

/// Draw `d` writes the pixel whatever lies below.
pub open spec fn opaque_at(d: Draw, x: int, y: int) -> bool {
    contains(d.bounds, x, y) && (contains(d.opaque0, x, y) || contains(d.opaque1, x, y) || contains(d.opaque2, x, y))
}

/// Draw `d` leaves the pixel as it is.
pub open spec fn zero_at(d: Draw, x: int, y: int) -> bool {
    contains(d.zero0, x, y) || contains(d.zero1, x, y)
}

/// A draw after `k` writes the pixel opaquely.
pub open spec fn hidden_after(draws: Seq<Draw>, k: int, x: int, y: int) -> bool {
    exists|j: int| k < j < draws.len() && #[trigger] opaque_at(draws[j], x, y)
}

/// Some rectangle of `s[lo..hi]` holds the pixel.
pub open spec fn kept(s: Seq<IRect>, lo: int, hi: int, x: int, y: int) -> bool {
    exists|i: int| lo <= i < hi && #[trigger] contains(s[i], x, y)
}

/// No pixel lies in two rectangles of `s[lo..hi]`.
pub open spec fn pairwise(s: Seq<IRect>, lo: int, hi: int) -> bool {
    forall|i: int, j: int, x: int, y: int|
        #![trigger contains(s[i], x, y), contains(s[j], x, y)]
        lo <= i < hi && lo <= j < hi && i != j && contains(s[i], x, y) ==> !contains(s[j], x, y)
}

/// What `cull` delivers: each draw's pieces lie in its bounds, are pairwise
/// disjoint, and every pixel of its bounds they leave out is one it leaves
/// alone or a later draw writes opaquely.
pub open spec fn culled(draws: Seq<Draw>, pieces: Seq<IRect>, start: Seq<usize>, end: Seq<usize>) -> bool {
    &&& start.len() == draws.len() && end.len() == draws.len()
    &&& forall|k: int| 0 <= k < draws.len() ==> #[trigger] start[k] <= end[k] && end[k] <= pieces.len()
    &&& forall|k: int, i: int| #![trigger includes(draws[k].bounds, pieces[i])] 0 <= k < draws.len() && start[k] <= i < end[k] ==> includes(draws[k].bounds, pieces[i])
    &&& forall|k: int| 0 <= k < draws.len() ==> pairwise(pieces, #[trigger] start[k] as int, end[k] as int)
    &&& forall|k: int, x: int, y: int| 0 <= k < draws.len() && #[trigger] contains(draws[k].bounds, x, y) && !kept(pieces, start[k] as int, end[k] as int, x, y)
        ==> zero_at(draws[k], x, y) || hidden_after(draws, k, x, y)
}

/// The pixel `(x, y)` after the first `n` draws over `base`: each draw
/// over its whole bounds (`whole`), or over its pieces. `ink(k, x, y, d)`
/// is what draw `k` makes of the pixel holding `d`.
pub open spec fn paint(whole: bool, draws: Seq<Draw>, pieces: Seq<IRect>, start: Seq<usize>, end: Seq<usize>,
    ink: spec_fn(int, int, int, int) -> int, n: int, x: int, y: int, base: int) -> int
    decreases n,
{
    if n <= 0 {
        base
    } else {
        let below = paint(whole, draws, pieces, start, end, ink, n - 1, x, y, base);
        let k = n - 1;
        let drawn = if whole { contains(draws[k].bounds, x, y) } else { kept(pieces, start[k] as int, end[k] as int, x, y) };
        if drawn { ink(k, x, y, below) } else { below }
    }
}

/// The drawing functions agree with the draws' declarations.
pub open spec fn honest(draws: Seq<Draw>, ink: spec_fn(int, int, int, int) -> int) -> bool {
    &&& forall|k: int, x: int, y: int, a: int, b: int| #![trigger ink(k, x, y, a), ink(k, x, y, b)]
        0 <= k < draws.len() && opaque_at(draws[k], x, y) ==> ink(k, x, y, a) == ink(k, x, y, b)
    &&& forall|k: int, x: int, y: int, a: int| #![trigger ink(k, x, y, a)]
        0 <= k < draws.len() && zero_at(draws[k], x, y) ==> ink(k, x, y, a) == a
}

/// After `m` draws the two paintings agree, or a later draw (from `m` on)
/// writes the pixel opaquely.
proof fn agree_or_hidden(draws: Seq<Draw>, pieces: Seq<IRect>, start: Seq<usize>, end: Seq<usize>,
    ink: spec_fn(int, int, int, int) -> int, m: int, x: int, y: int, base: int)
    requires
        culled(draws, pieces, start, end), honest(draws, ink), 0 <= m <= draws.len(),
        forall|k: int, i: int| #![trigger includes(draws[k].bounds, pieces[i])] 0 <= k < draws.len() && start[k] <= i < end[k] ==> includes(draws[k].bounds, pieces[i]),
    ensures
        paint(false, draws, pieces, start, end, ink, m, x, y, base) == paint(true, draws, pieces, start, end, ink, m, x, y, base)
            || exists|j: int| m <= j < draws.len() && #[trigger] opaque_at(draws[j], x, y),
    decreases m,
{
    if m > 0 {
        agree_or_hidden(draws, pieces, start, end, ink, m - 1, x, y, base);
        let k = m - 1;
        let a = paint(false, draws, pieces, start, end, ink, k, x, y, base);
        let b = paint(true, draws, pieces, start, end, ink, k, x, y, base);
        let in_new = kept(pieces, start[k] as int, end[k] as int, x, y);
        let in_old = contains(draws[k].bounds, x, y);
        // The pieces lie in the bounds.
        if in_new {
            let i = choose|i: int| start[k] as int <= i < end[k] as int && #[trigger] contains(pieces[i], x, y);
            assert(includes(draws[k].bounds, pieces[i]));
            assert(in_old);
        }
        if in_old && !in_new {
            // Dropped: left alone there, or hidden later.
            assert(zero_at(draws[k], x, y) || hidden_after(draws, k, x, y));
            if zero_at(draws[k], x, y) {
                assert(ink(k, x, y, b) == b);
            } else {
                let j = choose|j: int| k < j < draws.len() && #[trigger] opaque_at(draws[j], x, y);
                assert(m <= j);
            }
        }
        if a != b {
            // Hidden from `k` on; if at `k` itself, `k` writes it opaquely.
            let j = choose|j: int| k <= j < draws.len() && #[trigger] opaque_at(draws[j], x, y);
            if j == k {
                if in_new {
                    assert(ink(k, x, y, a) == ink(k, x, y, b));
                } else if zero_at(draws[k], x, y) {
                    // Opaque and untouched at once: every color is the same.
                    assert(ink(k, x, y, a) == a && ink(k, x, y, b) == b && ink(k, x, y, a) == ink(k, x, y, b));
                } else {
                    let l = choose|l: int| k < l < draws.len() && #[trigger] opaque_at(draws[l], x, y);
                    assert(m <= l);
                }
            } else {
                assert(m <= j);
            }
        }
    }
}

/// Painting each draw over its pieces gives every pixel the value painting
/// it over its whole bounds gives.
pub proof fn culled_paints_the_same(draws: Seq<Draw>, pieces: Seq<IRect>, start: Seq<usize>, end: Seq<usize>,
    ink: spec_fn(int, int, int, int) -> int, x: int, y: int, base: int)
    requires culled(draws, pieces, start, end), honest(draws, ink),
    ensures paint(false, draws, pieces, start, end, ink, draws.len() as int, x, y, base)
        == paint(true, draws, pieces, start, end, ink, draws.len() as int, x, y, base),
{
    agree_or_hidden(draws, pieces, start, end, ink, draws.len() as int, x, y, base);
}

pub open spec fn empty_spec(r: IRect) -> bool {
    r.x0 >= r.x1 || r.y0 >= r.y1
}

} // verus!

/// The pixels of `r` outside `cut`, as four disjoint rectangles within `r`:
/// the bands above and below `cut`, and beside it. Some may be empty.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires cut.x0 < cut.x1 && cut.y0 < cut.y1,
    ensures
        forall|i: int| 0 <= i < 4 ==> includes(*r, #[trigger] out@[i]),
        forall|i: int, x: int, y: int| 0 <= i < 4 && #[trigger] contains(out@[i], x, y) ==> !contains(*cut, x, y),
        pairwise(out@, 0, 4),
        forall|x: int, y: int| #[trigger] contains(*r, x, y) && !contains(*cut, x, y) ==> kept(out@, 0, 4, x, y),
        out@.len() == 4,
    no_unwind))]
pub fn split(r: &IRect, cut: &IRect) -> [IRect; 4] {
    let mid_y0 = if r.y0 > cut.y0 { r.y0 } else { cut.y0 };
    let mid_y1 = if r.y1 < cut.y1 { r.y1 } else { cut.y1 };
    let top = IRect { x0: r.x0, y0: r.y0, x1: r.x1, y1: if cut.y0 < r.y1 { cut.y0 } else { r.y1 } };
    let bottom = IRect { x0: r.x0, y0: if cut.y1 > r.y0 { cut.y1 } else { r.y0 }, x1: r.x1, y1: r.y1 };
    let left = IRect { x0: r.x0, y0: mid_y0, x1: if cut.x0 < r.x1 { cut.x0 } else { r.x1 }, y1: mid_y1 };
    let right = IRect { x0: if cut.x1 > r.x0 { cut.x1 } else { r.x0 }, y0: mid_y0, x1: r.x1, y1: mid_y1 };
    let out = [top, bottom, left, right];
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(out@[0] == top && out@[1] == bottom && out@[2] == left && out@[3] == right);
        // Top rows lie above `cut`, bottom rows below, the sides within its
        // rows, left of it and right of it.
        assert forall|i: int, j: int, x: int, y: int|
            #![trigger contains(out@[i], x, y), contains(out@[j], x, y)]
            0 <= i < 4 && 0 <= j < 4 && i != j && contains(out@[i], x, y) implies !contains(out@[j], x, y) by {}
        assert forall|x: int, y: int| #[trigger] contains(*r, x, y) && !contains(*cut, x, y) implies kept(out@, 0, 4, x, y) by {
            if y < cut.y0 {
                assert(contains(out@[0], x, y));
            } else if y >= cut.y1 {
                assert(contains(out@[1], x, y));
            } else if x < cut.x0 {
                assert(contains(out@[2], x, y));
            } else {
                assert(contains(out@[3], x, y));
            }
        }
    }
    out
}

/// `cur`'s rectangles with the pixels of `cut` removed, appended to `next`
/// (cleared first): each kept rectangle within one of `cur`'s, none in
/// `cut`, pairwise disjoint if `cur`'s are, and every pixel of `cur`
/// outside `cut` kept.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires pairwise(cur@, 0, cur@.len() as int), cut.x0 < cut.x1 && cut.y0 < cut.y1,
    ensures
        pairwise(final(next)@, 0, final(next)@.len() as int),
        forall|i: int, x: int, y: int| 0 <= i < final(next)@.len() && #[trigger] contains(final(next)@[i], x, y)
            ==> kept(cur@, 0, cur@.len() as int, x, y) && !contains(*cut, x, y),
        forall|i: int, x: int, y: int| 0 <= i < cur@.len() && #[trigger] contains(cur@[i], x, y) && !contains(*cut, x, y)
            ==> kept(final(next)@, 0, final(next)@.len() as int, x, y),
    no_unwind))]
pub fn cut_away<M: VecMemory>(cur: &Vec<IRect>, cut: &IRect, next: &mut Vec<IRect>) {
    *next = M::empty();
    let mut c = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            c <= cur@.len(), pairwise(cur@, 0, cur@.len() as int), cut.x0 < cut.x1 && cut.y0 < cut.y1,
            pairwise(next@, 0, next@.len() as int),
            // What `next` holds comes from `cur[..c]`, outside `cut`.
            forall|i: int, x: int, y: int| 0 <= i < next@.len() && #[trigger] contains(next@[i], x, y)
                ==> kept(cur@, 0, c as int, x, y) && !contains(*cut, x, y),
            forall|i: int, x: int, y: int| 0 <= i < c && #[trigger] contains(cur@[i], x, y) && !contains(*cut, x, y)
                ==> kept(next@, 0, next@.len() as int, x, y),
        decreases cur@.len() - c
    ))]
    while c < cur.len() {
        let r = cur[c];
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = next@; }
        if !intersects(&r, cut) {
            M::append(next, r);
            #[cfg(verus_keep_ghost)]
            proof! {
                let n = before.len() as int;
                assert(next@[n] == r);
                // `r` misses `cut` and every earlier rectangle.
                assert forall|x: int, y: int| contains(r, x, y) implies !contains(*cut, x, y) by {
                    if contains(*cut, x, y) { assert(meets(r, *cut)); }
                }
                assert forall|i: int, x: int, y: int| 0 <= i < next@.len() && #[trigger] contains(next@[i], x, y)
                    implies kept(cur@, 0, c as int + 1, x, y) && !contains(*cut, x, y) by {
                    if i < n { assert(next@[i] == before[i]); } else { assert(contains(cur@[c as int], x, y)); }
                }
                assert(pairwise(next@, 0, next@.len() as int)) by {
                    assert forall|i: int, j: int, x: int, y: int|
                        #![trigger contains(next@[i], x, y), contains(next@[j], x, y)]
                        0 <= i < next@.len() && 0 <= j < next@.len() && i != j && contains(next@[i], x, y) implies !contains(next@[j], x, y) by {
                        if i < n && j < n {
                            assert(next@[i] == before[i] && next@[j] == before[j]);
                            assert(contains(before[i], x, y));
                        } else if i < n {
                            assert(next@[i] == before[i]);
                            let p = choose|p: int| 0 <= p < c && #[trigger] contains(cur@[p], x, y);
                            assert(contains(cur@[p], x, y) && p != c);
                        } else {
                            assert(next@[j] == before[j]);
                            if contains(next@[j], x, y) {
                                let p = choose|p: int| 0 <= p < c && #[trigger] contains(cur@[p], x, y);
                                assert(contains(cur@[p], x, y) && p != c);
                            }
                        }
                    }
                }
                assert forall|i: int, x: int, y: int| 0 <= i < c + 1 && #[trigger] contains(cur@[i], x, y) && !contains(*cut, x, y)
                    implies kept(next@, 0, next@.len() as int, x, y) by {
                    if i < c {
                        let q = choose|q: int| 0 <= q < before.len() && #[trigger] contains(before[q], x, y);
                        assert(next@[q] == before[q]);
                    } else {
                        assert(contains(next@[n], x, y));
                    }
                }
            }
        } else {
            let parts = split(&r, cut);
            let mut p = 0;
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant
                    p <= 4, c < cur@.len(), r == cur@[c as int], pairwise(cur@, 0, cur@.len() as int), cut.x0 < cut.x1 && cut.y0 < cut.y1,
                    before.len() <= next@.len(),
                    forall|i: int| 0 <= i < before.len() ==> next@[i] == before[i],
                    forall|i: int| 0 <= i < 4 ==> includes(r, #[trigger] parts@[i]),
                    forall|i: int, x: int, y: int| 0 <= i < 4 && #[trigger] contains(parts@[i], x, y) ==> !contains(*cut, x, y),
                    pairwise(parts@, 0, 4),
                    forall|x: int, y: int| #[trigger] contains(r, x, y) && !contains(*cut, x, y) ==> kept(parts@, 0, 4, x, y),
                    pairwise(before, 0, before.len() as int),
                    forall|i: int, x: int, y: int| 0 <= i < before.len() && #[trigger] contains(before[i], x, y)
                        ==> kept(cur@, 0, c as int, x, y) && !contains(*cut, x, y),
                    forall|i: int, x: int, y: int| 0 <= i < c && #[trigger] contains(cur@[i], x, y) && !contains(*cut, x, y)
                        ==> kept(before, 0, before.len() as int, x, y),
                    // The new rectangles are parts `< p`, each from `r`.
                    forall|i: int, x: int, y: int| before.len() <= i < next@.len() && #[trigger] contains(next@[i], x, y)
                        ==> exists|q: int| 0 <= q < p && #[trigger] contains(parts@[q], x, y),
                    forall|i: int, j: int, x: int, y: int|
                        #![trigger contains(next@[i], x, y), contains(next@[j], x, y)]
                        before.len() <= i < next@.len() && before.len() <= j < next@.len() && i != j && contains(next@[i], x, y)
                        ==> !contains(next@[j], x, y),
                    forall|q: int, x: int, y: int| 0 <= q < p && #[trigger] contains(parts@[q], x, y)
                        ==> kept(next@, before.len() as int, next@.len() as int, x, y),
                    // Each new rectangle is a part, and no two are one part.
                    forall|i: int| #![trigger next@[i]] before.len() <= i < next@.len() ==> exists|q: int| 0 <= q < p && #[trigger] parts@[q] == next@[i],
                decreases 4 - p
            ))]
            while p < 4 {
                if !is_empty(&parts[p]) {
                    #[cfg(verus_keep_ghost)]
                    proof_decl! { let ghost mid = next@; }
                    M::append(next, parts[p]);
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        let n = mid.len() as int;
                        assert(next@[n] == parts@[p as int]);
                        assert forall|i: int| 0 <= i < before.len() implies next@[i] == before[i] by { assert(mid[i] == before[i]); }
                        assert forall|i: int, x: int, y: int| before.len() <= i < next@.len() && #[trigger] contains(next@[i], x, y)
                            implies exists|q: int| 0 <= q < p + 1 && #[trigger] contains(parts@[q], x, y) by {
                            if i < n { assert(next@[i] == mid[i]); } else { assert(contains(parts@[p as int], x, y)); }
                        }
                        assert forall|i: int, j: int, x: int, y: int|
                            #![trigger contains(next@[i], x, y), contains(next@[j], x, y)]
                            before.len() <= i < next@.len() && before.len() <= j < next@.len() && i != j && contains(next@[i], x, y)
                            implies !contains(next@[j], x, y) by {
                            if i < n && j < n {
                                assert(next@[i] == mid[i] && next@[j] == mid[j]);
                            } else if i < n {
                                assert(next@[i] == mid[i]);
                                let q = choose|q: int| 0 <= q < p && #[trigger] parts@[q] == mid[i];
                                assert(contains(parts@[q], x, y));
                                assert(q != p);
                            } else if j < n {
                                assert(next@[j] == mid[j]);
                                if contains(next@[j], x, y) {
                                    let q = choose|q: int| 0 <= q < p && #[trigger] parts@[q] == mid[j];
                                    assert(contains(parts@[q], x, y));
                                    assert(q != p);
                                    assert(contains(parts@[p as int], x, y));
                                }
                            }
                        }
                        assert forall|q: int, x: int, y: int| 0 <= q < p + 1 && #[trigger] contains(parts@[q], x, y)
                            implies kept(next@, before.len() as int, next@.len() as int, x, y) by {
                            if q < p {
                                let i = choose|i: int| before.len() <= i < mid.len() && #[trigger] contains(mid[i], x, y);
                                assert(next@[i] == mid[i]);
                            } else {
                                assert(contains(next@[n], x, y));
                            }
                        }
                        assert forall|i: int| before.len() <= i < next@.len() implies exists|q: int| 0 <= q < p + 1 && #[trigger] parts@[q] == #[trigger] next@[i] by {
                            if i < n {
                                assert(next@[i] == mid[i]);
                                let q = choose|q: int| 0 <= q < p && #[trigger] parts@[q] == mid[i];
                            } else {
                                assert(parts@[p as int] == next@[i]);
                            }
                        }
                    }
                } else {
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        assert forall|q: int, x: int, y: int| 0 <= q < p + 1 && #[trigger] contains(parts@[q], x, y)
                            implies kept(next@, before.len() as int, next@.len() as int, x, y) by {
                            if q == p { assert(empty_spec(parts@[p as int])); }
                        }
                    }
                }
                p += 1;
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                let n = before.len() as int;
                assert forall|i: int, x: int, y: int| 0 <= i < next@.len() && #[trigger] contains(next@[i], x, y)
                    implies kept(cur@, 0, c as int + 1, x, y) && !contains(*cut, x, y) by {
                    if i < n {
                        assert(next@[i] == before[i]);
                        let q = choose|q: int| 0 <= q < c && #[trigger] contains(cur@[q], x, y);
                    } else {
                        let q = choose|q: int| 0 <= q < 4 && #[trigger] contains(parts@[q], x, y);
                        assert(includes(r, parts@[q]));
                        assert(contains(cur@[c as int], x, y));
                    }
                }
                assert forall|i: int, j: int, x: int, y: int|
                    #![trigger contains(next@[i], x, y), contains(next@[j], x, y)]
                    0 <= i < next@.len() && 0 <= j < next@.len() && i != j && contains(next@[i], x, y) implies !contains(next@[j], x, y) by {
                    if i < n && j < n {
                        assert(next@[i] == before[i] && next@[j] == before[j]);
                    } else if i < n {
                        assert(next@[i] == before[i]);
                        let a = choose|a: int| 0 <= a < c && #[trigger] contains(cur@[a], x, y);
                        if contains(next@[j], x, y) {
                            let q = choose|q: int| 0 <= q < 4 && #[trigger] contains(parts@[q], x, y);
                            assert(includes(r, parts@[q]));
                            assert(contains(cur@[c as int], x, y));
                        }
                    } else if j < n {
                        assert(next@[j] == before[j]);
                        if contains(next@[j], x, y) {
                            let a = choose|a: int| 0 <= a < c && #[trigger] contains(cur@[a], x, y);
                            let q = choose|q: int| 0 <= q < 4 && #[trigger] contains(parts@[q], x, y);
                            assert(includes(r, parts@[q]));
                            assert(contains(cur@[c as int], x, y));
                        }
                    }
                }
                assert forall|i: int, x: int, y: int| 0 <= i < c + 1 && #[trigger] contains(cur@[i], x, y) && !contains(*cut, x, y)
                    implies kept(next@, 0, next@.len() as int, x, y) by {
                    if i < c {
                        let q = choose|q: int| 0 <= q < before.len() && #[trigger] contains(before[q], x, y);
                        assert(next@[q] == before[q]);
                    } else {
                        let q = choose|q: int| 0 <= q < 4 && #[trigger] contains(parts@[q], x, y);
                        let k = choose|k: int| n <= k < next@.len() && #[trigger] contains(next@[k], x, y);
                    }
                }
            }
        }
        c += 1;
    }
}

/// A size to rank covers by: the area, with sides capped at 2^20.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
pub fn area(r: &IRect) -> u64 {
    if r.x0 >= r.x1 || r.y0 >= r.y1 {
        return 0;
    }
    let w = (r.x1 as i64) - (r.x0 as i64);
    let h = (r.y1 as i64) - (r.y0 as i64);
    let w: u64 = if w > 1048576 { 1048576 } else { w as u64 };
    let h: u64 = if h > 1048576 { 1048576 } else { h as u64 };
    #[cfg(verus_keep_ghost)]
    proof! { vstd::arithmetic::mul::lemma_mul_upper_bound(w as int, 1048576int, h as int, 1048576int); }
    w * h
}

/// Add `r` to `covers` (largest first, at most `MAX_COVERS`): every cover
/// after is `r` or was one before.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires old(covers)@.len() <= MAX_COVERS,
    ensures
        final(covers)@.len() <= MAX_COVERS,
        forall|c: int| #![trigger final(covers)@[c]] 0 <= c < final(covers)@.len() ==> final(covers)@[c] == *r || exists|d: int| 0 <= d < old(covers)@.len() && old(covers)@[d] == final(covers)@[c],
    no_unwind))]
pub fn insert_cover<M: VecMemory>(covers: &mut Vec<IRect>, r: &IRect) {
    let size = area(r);
    let mut at = covers.len();
    if at < MAX_COVERS {
        M::append(covers, *r);
    } else if size > area(&covers[at - 1]) {
        at -= 1;
        M::replace(covers, at, *r);
    } else {
        return;
    }
    // Move it up past smaller ones.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            at < covers@.len(), covers@.len() <= MAX_COVERS, covers@[at as int] == *r,
            forall|c: int| #![trigger covers@[c]] 0 <= c < covers@.len() ==> covers@[c] == *r || exists|d: int| 0 <= d < old(covers)@.len() && old(covers)@[d] == covers@[c],
        decreases at
    ))]
    while at > 0 && area(&covers[at - 1]) < size {
        let above = covers[at - 1];
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost was = covers@; }
        M::replace(covers, at, above);
        M::replace(covers, at - 1, *r);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|c: int| #![trigger covers@[c]] 0 <= c < covers@.len() implies covers@[c] == *r || exists|d: int| 0 <= d < old(covers)@.len() && old(covers)@[d] == covers@[c] by {
                if c == at as int {
                    assert(covers@[c] == was[at - 1]);
                    assert(was[at - 1] == *r || exists|d: int| 0 <= d < old(covers)@.len() && old(covers)@[d] == was[at - 1]);
                } else if c != at - 1 {
                    assert(covers@[c] == was[c]);
                }
            }
        }
        at -= 1;
    }
}

/// Cull `draws` (one target's, in order): for each draw `k`, the
/// rectangles `pieces[start[k]..end[k]]` it still needs to shade (see
/// `culled`). Later draws' opaque rectangles are cut away from earlier
/// draws, up to `MAX_COVERS` of them and `MAX_PIECES` rectangles per draw.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures culled(draws@, final(pieces)@, final(start)@, final(end)@),
    no_unwind))]
pub fn cull<M: VecMemory>(draws: &Vec<Draw>, pieces: &mut Vec<IRect>, start: &mut Vec<usize>, end: &mut Vec<usize>) {
    let n = draws.len();
    *pieces = M::empty();
    *start = M::empty();
    *end = M::empty();
    let mut z = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant z <= n, n == draws@.len(), start@.len() == z, end@.len() == z,
            forall|k: int| 0 <= k < z ==> #[trigger] start@[k] == 0 && end@[k] == 0,
        decreases n - z
    ))]
    while z < n {
        M::append(start, 0);
        M::append(end, 0);
        z += 1;
    }
    let mut covers: Vec<IRect> = M::empty();
    let mut cur: Vec<IRect> = M::empty();
    let mut next: Vec<IRect> = M::empty();
    let mut k = n;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            k <= n, n == draws@.len(), start@.len() == n, end@.len() == n, covers@.len() <= MAX_COVERS,
            forall|c: int, x: int, y: int| 0 <= c < covers@.len() && #[trigger] contains(covers@[c], x, y)
                ==> exists|j: int| k <= j < n && #[trigger] opaque_at(draws@[j], x, y),
            forall|q: int| k <= q < n ==> #[trigger] start@[q] <= end@[q] && end@[q] <= pieces@.len(),
            forall|q: int, i: int| #![trigger includes(draws@[q].bounds, pieces@[i])] k <= q < n && start@[q] <= i < end@[q] ==> includes(draws@[q].bounds, pieces@[i]),
            forall|q: int| k <= q < n ==> pairwise(pieces@, #[trigger] start@[q] as int, end@[q] as int),
            forall|q: int, x: int, y: int| k <= q < n && #[trigger] contains(draws@[q].bounds, x, y) && !kept(pieces@, start@[q] as int, end@[q] as int, x, y)
                ==> zero_at(draws@[q], x, y) || hidden_after(draws@, q, x, y),
        decreases k
    ))]
    while k > 0 {
        k -= 1;
        let d = draws[k];
        cur = M::empty();
        if !is_empty(&d.bounds) {
            M::append(&mut cur, d.bounds);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(pairwise(cur@, 0, cur@.len() as int));
            assert forall|x: int, y: int| #[trigger] contains(d.bounds, x, y) implies kept(cur@, 0, cur@.len() as int, x, y) || zero_at(d, x, y) || hidden_after(draws@, k as int, x, y) by {
                assert(contains(cur@[0], x, y));
            }
        }
        // Cut away the pixels it leaves alone, then those later draws hide.
        let mut step = 0usize;
        let total = 2 + covers.len();
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                step <= total, total == 2 + covers@.len(), covers@.len() <= MAX_COVERS, k < n, n == draws@.len(), d == draws@[k as int],
                pairwise(cur@, 0, cur@.len() as int),
                forall|i: int| 0 <= i < cur@.len() ==> includes(d.bounds, #[trigger] cur@[i]),
                forall|x: int, y: int| #[trigger] contains(d.bounds, x, y)
                    ==> kept(cur@, 0, cur@.len() as int, x, y) || zero_at(d, x, y) || hidden_after(draws@, k as int, x, y),
                forall|c: int, x: int, y: int| 0 <= c < covers@.len() && #[trigger] contains(covers@[c], x, y)
                    ==> exists|j: int| k + 1 <= j < n && #[trigger] opaque_at(draws@[j], x, y),
            decreases total - step
        ))]
        while step < total {
            if cur.len() >= MAX_PIECES {
                break;
            }
            let cut = if step == 0 { d.zero0 } else if step == 1 { d.zero1 } else { covers[step - 2] };
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost was = cur@; }
            // A cut that misses the draw changes nothing: skip it.
            if !is_empty(&cut) && intersects(&d.bounds, &cut) {
                cut_away::<M>(&cur, &cut, &mut next);
                core::mem::swap(&mut cur, &mut next);
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert forall|i: int| 0 <= i < cur@.len() implies includes(d.bounds, #[trigger] cur@[i]) by {
                        assert forall|x: int, y: int| #[trigger] contains(cur@[i], x, y) implies contains(d.bounds, x, y) by {
                            let q = choose|q: int| 0 <= q < was.len() && #[trigger] contains(was[q], x, y);
                            assert(includes(d.bounds, was[q]));
                        }
                    }
                    assert forall|x: int, y: int| #[trigger] contains(d.bounds, x, y)
                        implies kept(cur@, 0, cur@.len() as int, x, y) || zero_at(d, x, y) || hidden_after(draws@, k as int, x, y) by {
                        if kept(was, 0, was.len() as int, x, y) && contains(cut, x, y) {
                            if step >= 2 {
                                let j = choose|j: int| k + 1 <= j < n && #[trigger] opaque_at(draws@[j], x, y);
                            }
                        } else if kept(was, 0, was.len() as int, x, y) {
                            let q = choose|q: int| 0 <= q < was.len() && #[trigger] contains(was[q], x, y);
                        }
                    }
                }
            }
            step += 1;
        }
        let s = pieces.len();
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost prev = pieces@; }
        M::extend(pieces, cur.as_slice());
        let e = pieces.len();
        M::replace(start, k, s);
        M::replace(end, k, e);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|i: int| 0 <= i < prev.len() implies pieces@[i] == prev[i] by {}
            assert forall|i: int| s <= i < e implies pieces@[i] == cur@[i - s] by {}
            assert forall|q: int, i: int| #![trigger includes(draws@[q].bounds, pieces@[i])] k <= q < n && start@[q] <= i < end@[q] implies includes(draws@[q].bounds, pieces@[i]) by {
                if q == k { assert(pieces@[i] == cur@[i - s]); } else { assert(pieces@[i] == prev[i]); }
            }
            assert forall|q: int| k <= q < n implies pairwise(pieces@, #[trigger] start@[q] as int, end@[q] as int) by {
                if q == k {
                    assert forall|i: int, j: int, x: int, y: int|
                        #![trigger contains(pieces@[i], x, y), contains(pieces@[j], x, y)]
                        s <= i < e && s <= j < e && i != j && contains(pieces@[i], x, y) implies !contains(pieces@[j], x, y) by {
                        assert(pieces@[i] == cur@[i - s] && pieces@[j] == cur@[j - s]);
                        assert(contains(cur@[i - s], x, y));
                    }
                } else {
                    assert(pairwise(prev, start@[q] as int, end@[q] as int));
                    assert forall|i: int, j: int, x: int, y: int|
                        #![trigger contains(pieces@[i], x, y), contains(pieces@[j], x, y)]
                        start@[q] <= i < end@[q] && start@[q] <= j < end@[q] && i != j && contains(pieces@[i], x, y) implies !contains(pieces@[j], x, y) by {
                        assert(pieces@[i] == prev[i] && pieces@[j] == prev[j]);
                        assert(contains(prev[i], x, y));
                    }
                }
            }
            assert forall|q: int, x: int, y: int| k <= q < n && #[trigger] contains(draws@[q].bounds, x, y) && !kept(pieces@, start@[q] as int, end@[q] as int, x, y)
                implies zero_at(draws@[q], x, y) || hidden_after(draws@, q, x, y) by {
                if q == k {
                    if kept(cur@, 0, cur@.len() as int, x, y) {
                        let i = choose|i: int| 0 <= i < cur@.len() && #[trigger] contains(cur@[i], x, y);
                        assert(pieces@[s + i] == cur@[i]);
                        assert(contains(pieces@[s + i], x, y));
                    }
                } else {
                    if kept(prev, start@[q] as int, end@[q] as int, x, y) {
                        let i = choose|i: int| start@[q] <= i < end@[q] && #[trigger] contains(prev[i], x, y);
                        assert(pieces@[i] == prev[i]);
                    }
                }
            }
        }
        // Its opaque rectangles hide what earlier draws paint there.
        let mut o = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                o <= 3, k < n, n == draws@.len(), d == draws@[k as int], covers@.len() <= MAX_COVERS,
                // A cover is one of this draw's opaque rectangles (within its
                // bounds) or one from a later draw.
                forall|c: int, x: int, y: int| 0 <= c < covers@.len() && #[trigger] contains(covers@[c], x, y)
                    ==> opaque_at(d, x, y) || exists|j: int| k + 1 <= j < n && #[trigger] opaque_at(draws@[j], x, y),
            decreases 3 - o
        ))]
        while o < 3 {
            let r = intersection(&d.bounds, if o == 0 { &d.opaque0 } else if o == 1 { &d.opaque1 } else { &d.opaque2 });
            if !is_empty(&r) {
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost before = covers@; }
                insert_cover::<M>(&mut covers, &r);
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert forall|c: int, x: int, y: int| 0 <= c < covers@.len() && #[trigger] contains(covers@[c], x, y)
                        implies opaque_at(d, x, y) || exists|j: int| k + 1 <= j < n && #[trigger] opaque_at(draws@[j], x, y) by {
                        if covers@[c] != r {
                            let e = choose|e: int| 0 <= e < before.len() && before[e] == covers@[c];
                            assert(contains(before[e], x, y));
                        }
                    }
                }
            }
            o += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|c: int, x: int, y: int| 0 <= c < covers@.len() && #[trigger] contains(covers@[c], x, y)
                implies exists|j: int| k <= j < n && #[trigger] opaque_at(draws@[j], x, y) by {
                if opaque_at(d, x, y) {
                    assert(opaque_at(draws@[k as int], x, y));
                } else {
                    let j = choose|j: int| k + 1 <= j < n && #[trigger] opaque_at(draws@[j], x, y);
                }
            }
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(k == 0);
        assert forall|q: int| 0 <= q < draws@.len() implies #[trigger] start@[q] <= end@[q] && end@[q] <= pieces@.len() by {
            assert(k <= q < n);
            assert(start@[q] <= end@[q]);
            assert(end@[q] <= pieces@.len());
        }
        assert forall|q: int| 0 <= q < draws@.len() implies pairwise(pieces@, #[trigger] start@[q] as int, end@[q] as int) by {}
        assert forall|q: int, x: int, y: int| 0 <= q < draws@.len() && #[trigger] contains(draws@[q].bounds, x, y) && !kept(pieces@, start@[q] as int, end@[q] as int, x, y)
            implies zero_at(draws@[q], x, y) || hidden_after(draws@, q, x, y) by {}
    }
}
