//! The decisions behind a frame's damage, verified with Verus
//! (`ui/proofs/repaint.rs` includes this file). The frame code walks the
//! element tree and hands these functions flat data, in paint order; each
//! states, pixel by pixel, what the proof's theorems need:
//!
//! - `common_ends`, `pair_damage`, `paired_middle`, `cover_all`: an
//!   element's diff. Outside the damage they push, every unit of the middle
//!   is unchanged, or a pair painting the pixel opaquely in one color.
//! - `occlude`: trimming damage candidates by covers painted after them.
//!   Every pixel a candidate loses lies in the opaque interior of a later
//!   cover.
//! - `widen`: growing damage rectangles until none cuts a shape where it is
//!   antialiased. The result covers everything the input did.
#![allow(unexpected_cfgs)]
// Verus reasons about `&Vec` parameters directly.
#![allow(clippy::ptr_arg)]
// Some variables exist for the proofs alone.
#![allow(unused_variables, unused_assignments)]
// Vectors are built with `push`, which Verus reasons about.
#![allow(clippy::vec_init_then_push)]

#[allow(unused_imports)]
use alloc::vec::Vec;
use crate::damage::*;
use crate::memory::VecMemory;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// One side of a diffed unit on the canvas: its footprint, its opaque
/// interior (empty when none) and that interior's color.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Side {
    pub footprint: IRect,
    pub opaque: IRect,
    pub color: u32,
}

/// A unit painting opaquely, unchanged, after damage candidates armed
/// before it.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Cover {
    pub footprint: IRect,
    pub opaque: IRect,
}

/// A shape a damage rectangle may cut only where it is flat: in `flat0` or
/// `flat1` (where it covers pixels wholly or not at all).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Shape {
    pub shape: IRect,
    pub flat0: IRect,
    pub flat1: IRect,
}

#[cfg(verus_keep_ghost)]
verus! {

/// Some rectangle of `out` from `from` on holds the pixel.
pub open spec fn pushed(out: Seq<IRect>, from: int, x: int, y: int) -> bool {
    exists|i: int| 0 <= from <= i < out.len() && #[trigger] contains(out[i], x, y)
}

/// Both sides paint the pixel opaquely, in one color.
pub open spec fn paired_opaquely(a: Side, b: Side, x: int, y: int) -> bool {
    contains(a.footprint, x, y) && contains(a.opaque, x, y) && contains(b.footprint, x, y) && contains(b.opaque, x, y) && a.color == b.color
}

/// Outside what `out` pushed from `from`, the pair leaves every pixel of
/// its footprints alone: unchanged, or painted opaquely in one color.
pub open spec fn left_alone(a: Side, b: Side, same: bool, out: Seq<IRect>, from: int) -> bool {
    forall|x: int, y: int| #![trigger pushed(out, from, x, y)]
        (contains(a.footprint, x, y) || contains(b.footprint, x, y)) && !pushed(out, from, x, y) ==> same || paired_opaquely(a, b, x, y)
}

pub open spec fn extends(old: Seq<IRect>, new: Seq<IRect>) -> bool {
    old.len() <= new.len() && forall|i: int| 0 <= i < old.len() ==> new[i] == old[i]
}

pub proof fn pushed_grows(old: Seq<IRect>, new: Seq<IRect>, from: int, x: int, y: int)
    requires extends(old, new), pushed(old, from, x, y),
    ensures pushed(new, from, x, y),
{
    let i = choose|i: int| from <= i < old.len() && #[trigger] contains(old[i], x, y);
    assert(contains(new[i], x, y));
}

pub proof fn left_alone_grows(a: Side, b: Side, same: bool, old: Seq<IRect>, new: Seq<IRect>, from: int, start: int)
    requires extends(old, new), left_alone(a, b, same, old, from), 0 <= start <= from,
    ensures left_alone(a, b, same, new, start),
{
    assert forall|x: int, y: int| #![trigger pushed(new, start, x, y)]
        (contains(a.footprint, x, y) || contains(b.footprint, x, y)) && !pushed(new, start, x, y) implies same || paired_opaquely(a, b, x, y) by {
        if pushed(old, from, x, y) {
            pushed_grows(old, new, from, x, y);
            let i = choose|i: int| 0 <= from <= i < new.len() && #[trigger] contains(new[i], x, y);
            assert(start <= i);
            assert(pushed(new, start, x, y));
        }
    }
}

/// The pixel lies in the opaque interior and footprint of a cover from
/// `from` up to `upto`.
pub open spec fn hidden_from(covers: Seq<Cover>, from: int, upto: int, x: int, y: int) -> bool {
    exists|u: int| from <= u < upto && #[trigger] contains(covers[u].opaque, x, y) && contains(covers[u].footprint, x, y)
}

/// The pixels around `s`, a pixel beyond it on each side.
pub open spec fn near(s: IRect, x: int, y: int) -> bool {
    s.x0 - 1 <= x < s.x1 + 1 && s.y0 - 1 <= y < s.y1 + 1
}

/// Rectangle `r` may cut the shape as it does: it misses it, holds it with
/// a pixel to spare (within the canvas), or meets it only where it is flat.
pub open spec fn safe(r: IRect, u: Shape, canvas: IRect) -> bool {
    ||| !meets(r, u.shape)
    ||| (forall|x: int, y: int| #[trigger] near(u.shape, x, y) && contains(canvas, x, y) ==> contains(r, x, y))
    ||| (forall|x: int, y: int| #[trigger] contains(r, x, y) && contains(u.shape, x, y) ==> contains(u.flat0, x, y) || contains(u.flat1, x, y))
}

/// Coordinates far from overflow.
pub open spec fn bounded(r: IRect) -> bool {
    -0x4000_0000 < r.x0 < 0x4000_0000 && -0x4000_0000 < r.y0 < 0x4000_0000 && -0x4000_0000 < r.x1 < 0x4000_0000
        && -0x4000_0000 < r.y1 < 0x4000_0000
}

} // verus!

/// The lengths of the common prefix and suffix of two unit sequences of
/// lengths `la` and `lb`: `front[i]` says whether units `i` of both are
/// equal, `back[s]` whether units `la - 1 - s` and `lb - 1 - s` are (each
/// read up to its first `false`). The prefix and suffix do not overlap.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        r.0 + r.1 <= la, r.0 + r.1 <= lb,
        r.0 <= front@.len(), r.1 <= back@.len(),
        forall|i: int| 0 <= i < r.0 ==> front@[i],
        forall|s: int| 0 <= s < r.1 ==> back@[s],
    no_unwind))]
pub fn common_ends(front: &Vec<bool>, back: &Vec<bool>, la: usize, lb: usize) -> (usize, usize) {
    let n = if la < lb { la } else { lb };
    let mut p = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant p <= n, n <= la, n <= lb, p <= front@.len(), forall|i: int| 0 <= i < p ==> front@[i],
        decreases n - p
    ))]
    while p < n && p < front.len() && front[p] {
        p += 1;
    }
    let mut s = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant p <= n, n <= la, n <= lb, s <= n - p, s <= back@.len(), forall|t: int| 0 <= t < s ==> back@[t],
        decreases n - p - s
    ))]
    while s < n - p && s < back.len() && back[s] {
        s += 1;
    }
    (p, s)
}

/// Append `v` to `out`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(ensures final(out)@ == old(out)@ + v@, no_unwind))]
fn append<M: VecMemory>(out: &mut Vec<IRect>, v: &Vec<IRect>) {
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= v@.len(), out@ == old(out)@ + v@.subrange(0, i as int),
        decreases v@.len() - i
    ))]
    while i < v.len() {
        M::append(out, v[i]);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(v@.subrange(0, i as int + 1) =~= v@.subrange(0, i as int).push(v@[i as int]));
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(v@.subrange(0, v@.len() as int) =~= v@);
    }
}

/// The damage of a middle pair: none when unchanged (`same`); when both
/// sides paint one color opaquely, their footprints outside the interior
/// both paint; otherwise both footprints.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures
        extends(old(out)@, final(out)@),
        left_alone(*a, *b, same, final(out)@, old(out)@.len() as int),
    no_unwind))]
pub fn pair_damage<M: VecMemory>(a: &Side, b: &Side, same: bool, out: &mut Vec<IRect>) {
    if same {
        return;
    }
    let inner = intersection(&intersection(&a.opaque, &b.opaque), &intersection(&a.footprint, &b.footprint));
    if a.color == b.color && !is_empty(&inner) {
        let mut pa = M::empty();
        subtract::<M>(&a.footprint, &inner, &mut pa);
        let mut pb = M::empty();
        subtract::<M>(&b.footprint, &inner, &mut pb);
        append::<M>(out, &pa);
        append::<M>(out, &pb);
        #[cfg(verus_keep_ghost)]
        proof! {
            let n = old(out)@.len() as int;
            assert forall|x: int, y: int| #![trigger pushed(out@, n, x, y)]
                (contains(a.footprint, x, y) || contains(b.footprint, x, y)) && !pushed(out@, n, x, y) implies same || paired_opaquely(*a, *b, x, y) by {
                if !contains(inner, x, y) {
                    if contains(a.footprint, x, y) {
                        let i = choose|i: int| 0 <= i < pa@.len() && #[trigger] contains(pa@[i], x, y);
                        assert(out@[n + i] == pa@[i]);
                        assert(contains(out@[n + i], x, y));
                    } else {
                        let i = choose|i: int| 0 <= i < pb@.len() && #[trigger] contains(pb@[i], x, y);
                        assert(out@[n + 4 + i] == pb@[i]);
                        assert(contains(out@[n + 4 + i], x, y));
                    }
                }
            }
        }
    } else {
        M::append(out, a.footprint);
        M::append(out, b.footprint);
        #[cfg(verus_keep_ghost)]
        proof! {
            let n = old(out)@.len() as int;
            assert forall|x: int, y: int| #![trigger pushed(out@, n, x, y)]
                (contains(a.footprint, x, y) || contains(b.footprint, x, y)) && !pushed(out@, n, x, y) implies same || paired_opaquely(*a, *b, x, y) by {
                if contains(a.footprint, x, y) {
                    assert(contains(out@[n], x, y));
                } else {
                    assert(contains(out@[n + 1], x, y));
                }
            }
        }
    }
}

/// The damage of a middle paired in order: `pair_damage` for each pair.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires a@.len() == b@.len(), a@.len() == same@.len(),
    ensures
        extends(old(out)@, final(out)@),
        forall|k: int| 0 <= k < a@.len() ==> left_alone(#[trigger] a@[k], b@[k], same@[k], final(out)@, old(out)@.len() as int),
    no_unwind))]
pub fn paired_middle<M: VecMemory>(a: &Vec<Side>, b: &Vec<Side>, same: &Vec<bool>, out: &mut Vec<IRect>) {
    let start = out.len();
    let mut k = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            k <= a@.len(), a@.len() == b@.len(), a@.len() == same@.len(), start == old(out)@.len(),
            extends(old(out)@, out@),
            forall|j: int| 0 <= j < k ==> left_alone(#[trigger] a@[j], b@[j], same@[j], out@, start as int),
        decreases a@.len() - k
    ))]
    while k < a.len() {
        let before = out.len();
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost ghost_before = out@; }
        pair_damage::<M>(&a[k], &b[k], same[k], out);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|j: int| 0 <= j < k + 1 implies left_alone(#[trigger] a@[j], b@[j], same@[j], out@, start as int) by {
                if j < k {
                    left_alone_grows(a@[j], b@[j], same@[j], ghost_before, out@, start as int, start as int);
                } else {
                    left_alone_grows(a@[j], b@[j], same@[j], out@, out@, before as int, start as int);
                }
            }
        }
        k += 1;
    }
}

/// Damage every side's footprint: an unpaired middle.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures
        extends(old(out)@, final(out)@),
        forall|k: int, x: int, y: int| 0 <= k < sides@.len() && #[trigger] contains(sides@[k].footprint, x, y)
            ==> pushed(final(out)@, old(out)@.len() as int, x, y),
    no_unwind))]
pub fn cover_all<M: VecMemory>(sides: &Vec<Side>, out: &mut Vec<IRect>) {
    let start = out.len();
    let mut k = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            k <= sides@.len(), start == old(out)@.len(), out@.len() == start + k,
            extends(old(out)@, out@),
            forall|j: int| 0 <= j < k ==> out@[start + j] == #[trigger] sides@[j].footprint,
        decreases sides@.len() - k
    ))]
    while k < sides.len() {
        M::append(out, sides[k].footprint);
        k += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|j: int, x: int, y: int| 0 <= j < sides@.len() && #[trigger] contains(sides@[j].footprint, x, y)
            implies pushed(out@, start as int, x, y) by {
            assert(contains(out@[start + j], x, y));
        }
    }
}

/// Trim each damage candidate by the covers painted after it: candidate `c`
/// may lose pixels to covers `armed[c]` and later, where they paint
/// opaquely. A candidate loses all of itself, or what one rectangle cannot
/// keep stays.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires old(rects)@.len() == armed@.len(),
    ensures
        final(rects)@.len() == old(rects)@.len(),
        forall|c: int| 0 <= c < old(rects)@.len() ==> includes(old(rects)@[c], #[trigger] final(rects)@[c]),
        forall|c: int, x: int, y: int| 0 <= c < old(rects)@.len() && #[trigger] contains(old(rects)@[c], x, y) && !contains(final(rects)@[c], x, y)
            ==> hidden_from(covers@, armed@[c] as int, covers@.len() as int, x, y),
    no_unwind))]
pub fn occlude<M: VecMemory>(rects: &mut Vec<IRect>, armed: &Vec<usize>, covers: &Vec<Cover>) {
    let mut u = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            u <= covers@.len(), rects@.len() == old(rects)@.len(), rects@.len() == armed@.len(),
            forall|c: int| 0 <= c < rects@.len() ==> includes(old(rects)@[c], #[trigger] rects@[c]),
            forall|c: int, x: int, y: int| 0 <= c < rects@.len() && #[trigger] contains(old(rects)@[c], x, y) && !contains(rects@[c], x, y)
                ==> hidden_from(covers@, armed@[c] as int, u as int, x, y),
        decreases covers@.len() - u
    ))]
    while u < covers.len() {
        let cover = intersection(&covers[u].opaque, &covers[u].footprint);
        let mut c = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                u < covers@.len(), c <= rects@.len(), rects@.len() == old(rects)@.len(), rects@.len() == armed@.len(),
                forall|x: int, y: int| #[trigger] contains(cover, x, y) == (contains(covers@[u as int].opaque, x, y) && contains(covers@[u as int].footprint, x, y)),
                forall|d: int| 0 <= d < rects@.len() ==> includes(old(rects)@[d], #[trigger] rects@[d]),
                forall|d: int, x: int, y: int| 0 <= d < rects@.len() && #[trigger] contains(old(rects)@[d], x, y) && !contains(rects@[d], x, y)
                    ==> hidden_from(covers@, armed@[d] as int, u as int + 1, x, y),
            decreases rects@.len() - c
        ))]
        while c < rects.len() {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost ghost_rects = rects@; }
            let current = rects[c];
            if armed[c] <= u && intersects(&current, &cover) {
                let mut pieces = M::empty();
                subtract::<M>(&current, &cover, &mut pieces);
                let mut kept = 0usize;
                let mut at = 0usize;
                let mut keep = IRect { x0: 0, y0: 0, x1: 0, y1: 0 };
                let mut i = 0;
                #[cfg_attr(verus_keep_ghost, verus_spec(
                    invariant
                        i <= 4, pieces@.len() == 4, kept <= i,
                        kept >= 1 ==> at < i && pieces@[at as int] == keep,
                        kept == 0 ==> keep == (IRect { x0: 0, y0: 0, x1: 0, y1: 0 }),
                        forall|j: int| 0 <= j < i && !is_empty_spec(#[trigger] pieces@[j]) ==> kept >= 1 && (kept == 1 ==> j == at),
                    decreases 4 - i
                ))]
                while i < 4 {
                    if !is_empty(&pieces[i]) {
                        kept += 1;
                        at = i;
                        keep = pieces[i];
                    }
                    i += 1;
                }
                if kept <= 1 {
                    M::replace(rects, c, keep);
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        // Pixels `current` loses lie in the cover.
                        assert forall|x: int, y: int| contains(current, x, y) && !contains(keep, x, y) implies contains(cover, x, y) by {
                            if !contains(cover, x, y) {
                                let j = choose|j: int| 0 <= j < pieces@.len() && #[trigger] contains(pieces@[j], x, y);
                                assert(!is_empty_spec(pieces@[j]));
                                assert(j == at);
                            }
                        }
                        assert(includes(current, keep)) by {
                            if kept == 1 {
                                assert(includes(current, pieces@[at as int]));
                            }
                        }
                        assert forall|d: int| 0 <= d < rects@.len() implies includes(old(rects)@[d], #[trigger] rects@[d]) by {
                            if d == c {
                                assert(includes(old(rects)@[d], ghost_rects[d]));
                            }
                        }
                        assert forall|d: int, x: int, y: int| 0 <= d < rects@.len() && #[trigger] contains(old(rects)@[d], x, y) && !contains(rects@[d], x, y)
                            implies hidden_from(covers@, armed@[d] as int, u as int + 1, x, y) by {
                            if d == c && contains(ghost_rects[d], x, y) {
                                assert(contains(cover, x, y));
                                assert(contains(covers@[u as int].opaque, x, y) && contains(covers@[u as int].footprint, x, y));
                            } else if d != c {
                                assert(rects@[d] == ghost_rects[d]);
                            }
                        }
                    }
                }
            }
            c += 1;
        }
        u += 1;
    }
}

#[cfg(verus_keep_ghost)]
verus! {
pub open spec fn is_empty_spec(r: IRect) -> bool {
    r.x0 >= r.x1 || r.y0 >= r.y1
}
}

/// Whether every pixel of `rect` lies in `a` or `b` (`false` may be
/// conservative).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(inside =>
    ensures inside ==> forall|x: int, y: int| #[trigger] contains(*rect, x, y) ==> contains(*a, x, y) || contains(*b, x, y),
    no_unwind))]
pub fn within_either<M: VecMemory>(rect: &IRect, a: &IRect, b: &IRect) -> bool {
    if is_empty(rect) || includes_rect(a, rect) || includes_rect(b, rect) {
        return true;
    }
    let mut rest = M::empty();
    subtract::<M>(rect, a, &mut rest);
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= 4, rest@.len() == 4,
            forall|j: int| 0 <= j < i ==> is_empty_spec(#[trigger] rest@[j]) || includes(*b, rest@[j]),
        decreases 4 - i
    ))]
    while i < 4 {
        if !is_empty(&rest[i]) && !includes_rect(b, &rest[i]) {
            return false;
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|x: int, y: int| #[trigger] contains(*rect, x, y) implies contains(*a, x, y) || contains(*b, x, y) by {
            if !contains(*a, x, y) {
                let j = choose|j: int| 0 <= j < rest@.len() && #[trigger] contains(rest@[j], x, y);
                assert(!is_empty_spec(rest@[j]));
            }
        }
    }
    true
}

/// Whether `r`'s coordinates are far from overflow (`bounded`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures ok == bounded(*r), no_unwind))]
pub fn bounded_rect(r: &IRect) -> bool {
    -0x4000_0000 < r.x0 && r.x0 < 0x4000_0000 && -0x4000_0000 < r.y0 && r.y0 < 0x4000_0000 && -0x4000_0000 < r.x1 && r.x1 < 0x4000_0000
        && -0x4000_0000 < r.y1 && r.y1 < 0x4000_0000
}

/// The canvas pixels at most one beyond `s`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires bounded(*s),
    ensures forall|x: int, y: int| #[trigger] contains(out, x, y) == (near(*s, x, y) && contains(*canvas, x, y)),
    no_unwind))]
pub(crate) fn spare(s: &IRect, canvas: &IRect) -> IRect {
    intersection(&IRect { x0: s.x0 - 1, y0: s.y0 - 1, x1: s.x1 + 1, y1: s.y1 + 1 }, canvas)
}

/// Whether rectangle `r` may cut `u` as it does (`false` may be
/// conservative).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(ok =>
    requires bounded(u.shape),
    ensures ok ==> safe(*r, *u, *canvas),
    no_unwind))]
pub fn is_safe<M: VecMemory>(r: &IRect, u: &Shape, canvas: &IRect) -> bool {
    if !intersects(r, &u.shape) {
        return true;
    }
    let room = spare(&u.shape, canvas);
    if includes_rect(r, &room) {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|x: int, y: int| #[trigger] near(u.shape, x, y) && contains(*canvas, x, y) implies contains(*r, x, y) by {
                assert(contains(room, x, y));
            }
        }
        return true;
    }
    let cut = intersection(r, &u.shape);
    let flat = within_either::<M>(&cut, &u.flat0, &u.flat1);
    #[cfg(verus_keep_ghost)]
    proof! {
        if flat {
            assert forall|x: int, y: int| #[trigger] contains(*r, x, y) && contains(u.shape, x, y) implies contains(u.flat0, x, y) || contains(u.flat1, x, y) by {
                assert(contains(cut, x, y));
            }
        }
    }
    flat
}

/// A copy of `v`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures out@ == v@, no_unwind))]
fn copy<M: VecMemory>(v: &Vec<IRect>) -> Vec<IRect> {
    let mut out = M::empty();
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= v@.len(), out@ == v@.subrange(0, i as int),
        decreases v@.len() - i
    ))]
    while i < v.len() {
        M::append(&mut out, v[i]);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(v@.subrange(0, i as int + 1) =~= v@.subrange(0, i as int).push(v@[i as int]));
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(v@.subrange(0, v@.len() as int) =~= v@);
    }
    out
}

#[cfg(verus_keep_ghost)]
verus! {
pub open spec fn within(rects: Seq<IRect>, canvas: IRect) -> bool {
    forall|i: int| 0 <= i < rects.len() ==> includes(canvas, #[trigger] rects[i])
}

pub open spec fn shapes_ok(units: Seq<Shape>) -> bool {
    forall|u: int| 0 <= u < units.len() ==> bounded(#[trigger] units[u].shape)
}
}

/// Grow the damage rectangles `rects` until each may cut every shape of
/// `units` as it does (see `safe`), merging them into at most `MAX_RECTS`.
/// The result covers every pixel `rects` did and stays within the canvas;
/// if growing does not settle, it is the whole canvas.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires
        rects@.len() <= MAX_RECTS, within(rects@, canvas), shapes_ok(units@),
    ensures
        out@.len() <= MAX_RECTS, within(out@, canvas),
        forall|x: int, y: int| #[trigger] covered(rects@, x, y) ==> covered(out@, x, y),
        forall|i: int, u: int| 0 <= i < out@.len() && 0 <= u < units@.len() ==> safe(#[trigger] out@[i], #[trigger] units@[u], canvas),
    no_unwind))]
pub fn widen<M: VecMemory>(rects: Vec<IRect>, units: &Vec<Shape>, canvas: IRect) -> Vec<IRect> {
    let mut current = rects;
    let mut round = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            current@.len() <= MAX_RECTS, within(current@, canvas), shapes_ok(units@), within(rects@, canvas),
            forall|x: int, y: int| #[trigger] covered(rects@, x, y) ==> covered(current@, x, y),
        decreases 64 - round
    ))]
    while round < 64 {
        let mut grown = copy::<M>(&current);
        let mut changed = false;
        let mut r = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                r <= grown@.len(), grown@.len() == current@.len(), within(grown@, canvas), shapes_ok(units@),
                forall|i: int| 0 <= i < grown@.len() ==> includes(#[trigger] grown@[i], current@[i]),
                !changed ==> grown@ == current@,
                !changed ==> forall|i: int, u: int| 0 <= i < r && 0 <= u < units@.len() ==> safe(#[trigger] grown@[i], #[trigger] units@[u], canvas),
            decreases grown@.len() - r
        ))]
        while r < grown.len() {
            let mut u = 0;
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant
                    r < grown@.len(), u <= units@.len(), grown@.len() == current@.len(), within(grown@, canvas), shapes_ok(units@),
                    forall|i: int| 0 <= i < grown@.len() ==> includes(#[trigger] grown@[i], current@[i]),
                    !changed ==> grown@ == current@,
                    !changed ==> forall|i: int, v: int| 0 <= i < r && 0 <= v < units@.len() ==> safe(#[trigger] grown@[i], #[trigger] units@[v], canvas),
                    !changed ==> forall|v: int| 0 <= v < u ==> safe(grown@[r as int], #[trigger] units@[v], canvas),
                decreases units@.len() - u
            ))]
            while u < units.len() {
                #[cfg(verus_keep_ghost)]
                proof! { assert(bounded(units@[u as int].shape)); }
                if !is_safe::<M>(&grown[r], &units[u], &canvas) {
                    let room = spare(&units[u].shape, &canvas);
                    let g = intersection(&union(&grown[r], &room), &canvas);
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        assert(includes(canvas, grown@[r as int]));
                        assert forall|x: int, y: int| #[trigger] contains(grown@[r as int], x, y) implies contains(g, x, y) by {
                            assert(contains(canvas, x, y));
                        }
                        assert(includes(g, current@[r as int]));
                    }
                    M::replace(&mut grown, r, g);
                    changed = true;
                }
                u += 1;
            }
            r += 1;
        }
        if !changed {
            return grown;
        }
        let mut merged = M::empty();
        let mut i = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                i <= grown@.len(), merged@.len() <= MAX_RECTS, grown@.len() == current@.len(),
                forall|x: int, y: int| #[trigger] covered(grown@.subrange(0, i as int), x, y) ==> covered(merged@, x, y),
            decreases grown@.len() - i
        ))]
        while i < grown.len() {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost ghost_merged = merged@; }
            add_damage::<M>(&mut merged, grown[i]);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|x: int, y: int| #[trigger] covered(grown@.subrange(0, i as int + 1), x, y) implies covered(merged@, x, y) by {
                    let k = choose|k: int| 0 <= k < i + 1 && #[trigger] contains(grown@.subrange(0, i as int + 1)[k], x, y);
                    if k < i {
                        assert(grown@.subrange(0, i as int + 1)[k] == grown@.subrange(0, i as int)[k]);
                        assert(contains(grown@.subrange(0, i as int)[k], x, y));
                        assert(covered(grown@.subrange(0, i as int), x, y));
                        assert(covered(ghost_merged, x, y));
                    } else {
                        assert(contains(grown@[i as int], x, y));
                    }
                }
            }
            i += 1;
        }
        // Back within the canvas: merging takes bounding boxes.
        let mut next = M::empty();
        let mut j = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                j <= merged@.len(), next@.len() == j, merged@.len() <= MAX_RECTS,
                forall|k: int, x: int, y: int| 0 <= k < j ==> #[trigger] contains(next@[k], x, y) == (contains(merged@[k], x, y) && contains(canvas, x, y)),
                within(next@, canvas),
            decreases merged@.len() - j
        ))]
        while j < merged.len() {
            let m = intersection(&merged[j], &canvas);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|x: int, y: int| #[trigger] contains(m, x, y) implies contains(canvas, x, y) by {}
            }
            M::append(&mut next, m);
            j += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(grown@.subrange(0, grown@.len() as int) =~= grown@);
            assert forall|x: int, y: int| #[trigger] covered(rects@, x, y) implies covered(next@, x, y) by {
                assert(covered(current@, x, y));
                let k = choose|k: int| 0 <= k < current@.len() && #[trigger] contains(current@[k], x, y);
                assert(contains(grown@[k], x, y));
                assert(covered(grown@, x, y));
                assert(covered(merged@, x, y));
                let m = choose|m: int| 0 <= m < merged@.len() && #[trigger] contains(merged@[m], x, y);
                let i0 = choose|i0: int| 0 <= i0 < rects@.len() && #[trigger] contains(rects@[i0], x, y);
                assert(contains(canvas, x, y));
                assert(contains(next@[m], x, y));
            }
        }
        current = next;
        round += 1;
    }
    let mut whole = M::empty();
    M::append(&mut whole, canvas);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|x: int, y: int| #[trigger] covered(rects@, x, y) implies covered(whole@, x, y) by {
            let i0 = choose|i0: int| 0 <= i0 < rects@.len() && #[trigger] contains(rects@[i0], x, y);
            assert(contains(whole@[0], x, y));
        }
        assert forall|i: int, u: int| 0 <= i < whole@.len() && 0 <= u < units@.len() implies safe(#[trigger] whole@[i], #[trigger] units@[u], canvas) by {
            assert forall|x: int, y: int| #[trigger] near(units@[u].shape, x, y) && contains(canvas, x, y) implies contains(whole@[i], x, y) by {}
        }
    }
    whole
}

#[cfg(verus_keep_ghost)]
verus! {
pub open spec fn intersection_spec(a: IRect, b: IRect) -> IRect {
    IRect {
        x0: if a.x0 > b.x0 { a.x0 } else { b.x0 },
        y0: if a.y0 > b.y0 { a.y0 } else { b.y0 },
        x1: if a.x1 < b.x1 { a.x1 } else { b.x1 },
        y1: if a.y1 < b.y1 { a.y1 } else { b.y1 },
    }
}
}
