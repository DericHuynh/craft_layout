//! Exact device-pixel partitions for compositing, pixel moves and clip changes.
//! A cover alone is insufficient. Overlapping compositor passes can blend
//! the same translucent pixel twice.
use super::*;

#[cfg(verus_keep_ghost)]
verus! {

pub open spec fn pixel(r: IRect, x: int, y: int) -> nat {
    if contains(r, x, y) { 1nat } else { 0 }
}

/// Number of passes that visit a pixel, in submission order.
pub open spec fn visits(s: Seq<IRect>, x: int, y: int) -> nat
    decreases s.len(),
{
    if s.len() == 0 { 0 } else { visits(s.drop_last(), x, y) + pixel(s.last(), x, y) }
}

proof fn visits_concat(a: Seq<IRect>, b: Seq<IRect>, x: int, y: int)
    ensures visits(a + b, x, y) == visits(a, x, y) + visits(b, x, y),
    decreases b.len(),
{
    if b.len() == 0 {
        assert(a + b =~= a);
    } else {
        visits_concat(a, b.drop_last(), x, y);
        assert((a + b).drop_last() =~= a + b.drop_last());
        assert((a + b).last() == b.last());
    }
}

pub(super) proof fn visits_step(a: Seq<IRect>, k: int, x: int, y: int)
    requires 0 <= k < a.len(),
    ensures visits(a.take(k + 1), x, y) == visits(a.take(k), x, y) + pixel(a[k], x, y),
{
    assert(a.take(k + 1).drop_last() =~= a.take(k));
    assert(a.take(k + 1).last() == a[k]);
}

proof fn covered_step(a: Seq<IRect>, k: int, x: int, y: int)
    requires 0 <= k < a.len(),
    ensures covered(a.take(k + 1), x, y) == (covered(a.take(k), x, y) || contains(a[k], x, y)),
{
    if covered(a.take(k + 1), x, y) {
        let j = choose|j: int| 0 <= j <= k && #[trigger] contains(a.take(k + 1)[j], x, y);
        if j < k { assert(contains(a.take(k)[j], x, y)); }
    }
    if covered(a.take(k), x, y) {
        let j = choose|j: int| 0 <= j < k && #[trigger] contains(a.take(k)[j], x, y);
        assert(contains(a.take(k + 1)[j], x, y));
    }
    assert(a.take(k + 1)[k] == a[k]);
}

pub proof fn visits_covered(a: Seq<IRect>, x: int, y: int)
    ensures (visits(a, x, y) > 0) == covered(a, x, y),
    decreases a.len(),
{
    if a.len() > 0 {
        let k = a.len() - 1;
        assert(a.take(k + 1) =~= a);
        visits_covered(a.take(k), x, y);
        visits_step(a, k, x, y);
        covered_step(a, k, x, y);
    }
}

/// Requested pixels are visited exactly once. All others are untouched.
pub open spec fn partitions(requests: Seq<IRect>, passes: Seq<IRect>) -> bool {
    forall|x: int, y: int| #[trigger] visits(passes, x, y) == if covered(requests, x, y) { 1nat } else { 0 }
}

} // verus!

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures forall|x: int, y: int| #[trigger] visits(final(out)@, x, y) == visits(old(out)@, x, y) + pixel(r, x, y),
    no_unwind))]
fn emit<M: VecMemory>(r: IRect, out: &mut Vec<IRect>) {
    if !is_empty(&r) {
        M::append(out, r);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(out@.drop_last() =~= old(out)@);
            assert(out@.last() == r);
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures forall|x: int, y: int| #[trigger] visits(final(out)@, x, y) == visits(old(out)@, x, y)
        + (if contains(cut, x, y) { 0 } else { pixel(r, x, y) }),
    no_unwind))]
fn emit_outside<M: VecMemory>(r: IRect, cut: IRect, out: &mut Vec<IRect>) {
    if intersects(&r, &cut) {
        let (top, bottom, left, right) = bands(&r, &cut);
        emit::<M>(top, out);
        emit::<M>(bottom, out);
        emit::<M>(left, out);
        emit::<M>(right, out);
    } else {
        emit::<M>(r, out);
    }
}

/// Changes of a stationary clip: only newly exposed or newly hidden pixels.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures forall|x: int, y: int| #[trigger] visits(out@, x, y)
        == if contains(a, x, y) != contains(b, x, y) { 1nat } else { 0 },
    no_unwind))]
pub fn clip_changes<M: VecMemory>(a: IRect, b: IRect) -> Vec<IRect> {
    let mut out = M::empty();
    emit_outside::<M>(a, b, &mut out);
    emit_outside::<M>(b, a, &mut out);
    out
}

/// Cut a hole out of every piece. A cut preserves the multiplicity of
/// every pixel outside it, even for an empty or inverted hole.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires old(out)@.len() == 0,
    ensures forall|x: int, y: int| #[trigger] visits(final(out)@, x, y)
        == if contains(cut, x, y) { 0 } else { visits(pieces@, x, y) },
    no_unwind))]
fn cut_each<M: VecMemory>(pieces: &[IRect], cut: IRect, out: &mut Vec<IRect>) {
    let mut j = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant j <= pieces@.len(),
            forall|x: int, y: int| #[trigger] visits(out@, x, y)
                == if contains(cut, x, y) { 0 } else { visits(pieces@.take(j as int), x, y) },
        decreases pieces@.len() - j
    ))]
    while j < pieces.len() {
        emit_outside::<M>(pieces[j], cut, out);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|x: int, y: int| #[trigger] visits(out@, x, y)
                == if contains(cut, x, y) { 0 } else { visits(pieces@.take(j + 1), x, y) } by {
                visits_step(pieces@, j as int, x, y);
            }
        }
        j += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(pieces@.take(j as int) =~= pieces@); }
}

/// The pixels of one rectangle less an arbitrary set of holes, each
/// exactly once. Alternate between two buffers instead of allocating a
/// temporary list for every cut.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(pieces =>
    ensures forall|x: int, y: int| #[trigger] visits(pieces@, x, y)
        == if covered(holes@, x, y) { 0 } else { pixel(r, x, y) },
    no_unwind))]
pub fn outside<M: VecMemory>(r: IRect, holes: &[IRect]) -> Vec<IRect> {
    let mut pieces = M::empty();
    emit::<M>(r, &mut pieces);
    let mut next = M::empty();
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= holes@.len(),
            forall|x: int, y: int| #[trigger] visits(pieces@, x, y)
                == if covered(holes@.take(i as int), x, y) { 0 } else { pixel(r, x, y) },
        decreases holes@.len() - i
    ))]
    while i < holes.len() {
        if pieces.is_empty() {
            return pieces;
        }
        M::cut(&mut next, 0);
        cut_each::<M>(pieces.as_slice(), holes[i], &mut next);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|x: int, y: int| #[trigger] visits(next@, x, y)
                == if covered(holes@.take(i + 1), x, y) { 0 } else { pixel(r, x, y) } by {
                covered_step(holes@, i as int, x, y);
            }
        }
        core::mem::swap(&mut pieces, &mut next);
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(holes@.take(i as int) =~= holes@); }
    pieces
}

/// The usual case is an already disjoint request. Append it directly
/// without allocating scratch lists.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures forall|x: int, y: int| #[trigger] visits(final(out)@, x, y)
        == visits(old(out)@, x, y) + (if covered(old(out)@, x, y) { 0 } else { pixel(r, x, y) }),
    no_unwind))]
fn append_new<M: VecMemory>(r: IRect, out: &mut Vec<IRect>) {
    if meets_damage(out.as_slice(), &r) {
        let pieces = outside::<M>(r, out.as_slice());
        M::extend(out, pieces.as_slice());
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|x: int, y: int| #[trigger] visits(out@, x, y)
                == visits(old(out)@, x, y) + visits(pieces@, x, y) by {
                visits_concat(old(out)@, pieces@, x, y);
            }
        }
    } else {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|x: int, y: int| #[trigger] covered(old(out)@, x, y) implies !contains(r, x, y) by {
                let i = choose|i: int| 0 <= i < old(out)@.len() && #[trigger] contains(old(out)@[i], x, y);
                assert(!meets(r, old(out)@[i]));
            }
        }
        emit::<M>(r, out);
    }
}

/// Partition the requested composite region, preserving the first
/// occurrence of each pixel and removing all later occurrences.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures partitions(requests@, out@),
    no_unwind))]
pub fn disjoint<M: VecMemory>(requests: &[IRect]) -> Vec<IRect> {
    let mut out = M::empty();
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= requests@.len(), partitions(requests@.take(i as int), out@),
        decreases requests@.len() - i
    ))]
    while i < requests.len() {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = out@; }
        append_new::<M>(requests[i], &mut out);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|x: int, y: int| #[trigger] visits(out@, x, y)
                == if covered(requests@.take(i + 1), x, y) { 1nat } else { 0 } by {
                covered_step(requests@, i as int, x, y);
                visits_covered(before, x, y);
            }
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(requests@.take(i as int) =~= requests@); }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::Heap;

    fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> IRect {
        IRect { x0, y0, x1, y1 }
    }

    // Independent half-open pixel oracle, deliberately without damage helpers.
    fn hits(rects: &[IRect], x: i32, y: i32) -> usize {
        rects.iter().filter(|r| (r.x0..r.x1).contains(&x) && (r.y0..r.y1).contains(&y)).count()
    }

    #[test]
    fn inverted_offscreen_cut_cannot_duplicate_move_destinations() {
        // A clipped-out element can have crossed edges after intersection.
        let r = rect(i32::MIN, -1, i32::MAX, 3);
        let cut = intersection(&rect(-4, 0, -2, 2), &rect(2, 0, 4, 2));
        let mut bands = Vec::new();
        subtract::<Heap>(&r, &cut, &mut bands);
        assert_eq!(hits(&bands, 0, 1), 1);
        assert_eq!(outside::<Heap>(r, &[cut]), [r]);
        assert_eq!(clip_changes::<Heap>(cut, r), [r]);
    }

    #[test]
    fn clip_and_hole_pixels_match_exhaustive_small_grids() {
        let mut clips = Vec::new();
        for x0 in -1..=1 {
            for x1 in -1..=1 {
                for y0 in -1..=1 {
                    for y1 in -1..=1 {
                        clips.push(rect(x0, y0, x1, y1));
                    }
                }
            }
        }
        for &a in &clips {
            for &b in &clips {
                let edges = clip_changes::<Heap>(a, b);
                let moved = outside::<Heap>(a, &[b]);
                for y in -2..=1 {
                    for x in -2..=1 {
                        let old = hits(&[a], x, y) == 1;
                        let new = hits(&[b], x, y) == 1;
                        assert_eq!(hits(&edges, x, y), usize::from(old != new));
                        assert_eq!(hits(&moved, x, y), usize::from(old && !new));
                    }
                }
            }
        }
    }

    #[test]
    fn overlapping_passes_blend_once_and_multiple_holes_cut_exactly() {
        let canvas = rect(-4, -4, 7, 6);
        let requests = [
            rect(-3, -2, 2, 4), rect(-1, -3, 5, 1), rect(1, 0, 6, 5),
            rect(-3, -2, 2, 4), rect(1, 1, 2, 2), rect(2, 2, 3, -2),
        ];
        let passes = disjoint::<Heap>(&requests);
        let remaining = outside::<Heap>(canvas, &requests);
        assert!(disjoint::<Heap>(&[]).is_empty());
        assert!(passes.iter().all(|r| !is_empty(r)));
        for y in -5..=6 {
            for x in -5..=7 {
                let covered = hits(&requests, x, y) > 0;
                assert_eq!(hits(&passes, x, y), usize::from(covered));
                assert_eq!(hits(&remaining, x, y), usize::from(!covered) * hits(&[canvas], x, y));
            }
        }
    }
}
