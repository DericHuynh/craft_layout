//! Finding the children that can meet a band of rows without visiting them
//! all, verified with Verus (`ui/proofs/repaint.rs` includes this file).
//!
//! Children keep their paint order; each has a vertical span `[top,
//! bottom)` (its extent's rows; an empty extent is `(i32::MAX, i32::MIN)`).
//! Running maxima of the bottoms and minima, from the end, of the tops are
//! monotonic, so two binary searches bound a window of children outside
//! which no span meets the band (`window`).
#![allow(unexpected_cfgs)]
// Verus reasons about `&Vec` parameters directly.
#![allow(clippy::ptr_arg)]

#[allow(unused_imports)]
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
use crate::memory::VecMemory;

#[cfg(verus_keep_ghost)]
verus! {

/// Span `i` meets rows `[y0, y1)`.
pub open spec fn meets_band(tops: Seq<i32>, bottoms: Seq<i32>, i: int, y0: i32, y1: i32) -> bool {
    tops[i] < y1 && y0 < bottoms[i]
}

/// `bottom_max` and `top_min` index the spans: each bounds the spans at and
/// before (after) it, and both are monotonic.
pub open spec fn indexes(tops: Seq<i32>, bottoms: Seq<i32>, bottom_max: Seq<i32>, top_min: Seq<i32>) -> bool {
    &&& tops.len() == bottoms.len() && bottom_max.len() == bottoms.len() && top_min.len() == tops.len()
    &&& forall|j: int, i: int| 0 <= j <= i < bottoms.len() ==> #[trigger] bottoms[j] <= #[trigger] bottom_max[i]
    &&& forall|i: int, k: int| 0 <= i <= k < bottoms.len() ==> #[trigger] bottom_max[i] <= #[trigger] bottom_max[k]
    &&& forall|i: int, j: int| 0 <= i <= j < tops.len() ==> #[trigger] top_min[i] <= #[trigger] tops[j]
    &&& forall|i: int, k: int| 0 <= i <= k < tops.len() ==> #[trigger] top_min[i] <= #[trigger] top_min[k]
}

} // verus!

/// The running maxima of `bottoms` and the minima from the end of `tops`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires tops@.len() == bottoms@.len(),
    ensures indexes(tops@, bottoms@, r.0@, r.1@),
    no_unwind))]
pub fn build<M: VecMemory>(tops: &Vec<i32>, bottoms: &Vec<i32>) -> (Vec<i32>, Vec<i32>) {
    let n = bottoms.len();
    let mut bottom_max: Vec<i32> = M::empty();
    let mut running = i32::MIN;
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= n, n == bottoms@.len(), bottom_max@.len() == i,
            i > 0 ==> running == bottom_max@[i - 1],
            forall|j: int, k: int| 0 <= j <= k < i ==> #[trigger] bottoms@[j] <= #[trigger] bottom_max@[k],
            forall|k: int, l: int| 0 <= k <= l < i ==> #[trigger] bottom_max@[k] <= #[trigger] bottom_max@[l],
        decreases n - i
    ))]
    while i < n {
        let b = bottoms[i];
        running = if b > running { b } else { running };
        M::append(&mut bottom_max, running);
        i += 1;
    }
    let mut top_min: Vec<i32> = M::empty();
    let mut k = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant k <= n, top_min@.len() == k,
        decreases n - k
    ))]
    while k < n {
        M::append(&mut top_min, i32::MAX);
        k += 1;
    }
    let mut running = i32::MAX;
    let mut i = n;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= n, n == tops@.len(), top_min@.len() == n,
            i < n ==> running == top_min@[i as int],
            forall|k: int, j: int| i <= k <= j < n ==> #[trigger] top_min@[k] <= #[trigger] tops@[j],
            forall|k: int, l: int| i <= k <= l < n ==> #[trigger] top_min@[k] <= #[trigger] top_min@[l],
        decreases i
    ))]
    while i > 0 {
        i -= 1;
        let t = tops[i];
        running = if t < running { t } else { running };
        M::replace(&mut top_min, i, running);
    }
    (bottom_max, top_min)
}

/// The window `[start, end)` of children that may meet rows `[y0, y1)`:
/// no span outside it does.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires indexes(tops@, bottoms@, bottom_max@, top_min@),
    ensures
        r.0 <= r.1 <= bottoms@.len(),
        forall|i: int| 0 <= i < bottoms@.len() && meets_band(tops@, bottoms@, i, y0, y1) ==> r.0 <= i < r.1,
    no_unwind))]
// `tops` and `bottoms` appear only in the specification.
#[allow(unused_variables)]
pub fn window(tops: &Vec<i32>, bottoms: &Vec<i32>, bottom_max: &Vec<i32>, top_min: &Vec<i32>, y0: i32, y1: i32) -> (usize, usize) {
    let n = bottom_max.len();
    // The first child whose running bottom passes `y0`: every child before
    // it ends at or above the band.
    let (mut lo, mut hi) = (0, n);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            lo <= hi <= n, n == bottom_max@.len(), indexes(tops@, bottoms@, bottom_max@, top_min@),
            forall|i: int| 0 <= i < lo ==> #[trigger] bottom_max@[i] <= y0,
        decreases hi - lo
    ))]
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if bottom_max[mid] <= y0 {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|i: int| 0 <= i <= mid implies #[trigger] bottom_max@[i] <= y0 by {
                    assert(bottom_max@[i] <= bottom_max@[mid as int]);
                }
            }
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let start = lo;
    // The first child from `start` whose running top reaches `y1`: every
    // child from it on starts at or below the band.
    let (mut lo, mut hi) = (start, n);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            start <= lo <= hi <= n, n == top_min@.len(), indexes(tops@, bottoms@, bottom_max@, top_min@),
            forall|i: int| hi <= i < n ==> #[trigger] top_min@[i] >= y1,
        decreases hi - lo
    ))]
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if top_min[mid] >= y1 {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|i: int| mid <= i < n implies #[trigger] top_min@[i] >= y1 by {
                    assert(top_min@[mid as int] <= top_min@[i]);
                }
            }
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|i: int| 0 <= i < bottoms@.len() && meets_band(tops@, bottoms@, i, y0, y1) implies start <= i < lo by {
            if i < start {
                assert(bottoms@[i] <= bottom_max@[i]);
            }
            if i >= lo {
                assert(top_min@[i] <= tops@[i]);
            }
        }
    }
    (start, lo)
}
