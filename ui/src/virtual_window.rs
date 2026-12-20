//! Which rows of a virtual list to mount, and how to keep the reader's
//! place when rows above it change height, verified with Verus
//! (`ui/proofs/repaint.rs` includes this file).
//!
//! Row heights are integers (fixed-point pixels, `UNIT` per pixel) and
//! `tops[i]` is where row `i` starts: `tops[0] == 0`, non-decreasing, and
//! `tops[n]` the total height.
//!
//! - `window` returns `[first, end)`: every row meeting the viewport
//!   `[offset, offset + height)` widened by `overscan` on each side, and
//!   no row that misses the widened viewport (`window_is_exact`).
//! - `anchored_offset` returns the scroll offset that keeps the anchor row
//!   at the same place in the viewport after heights change or rows move
//!   (the anchor at index `was` before and `now` after): its new top minus
//!   the offset equals its old top minus the old offset (`anchor_stays`),
//!   unless the content can no longer scroll that far.
#![allow(unexpected_cfgs)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Fixed-point units per pixel.
pub const UNIT: i64 = 64;

#[cfg(verus_keep_ghost)]
verus! {

/// `tops` are row starts: from 0, non-decreasing, bounded.
pub open spec fn valid_tops(tops: Seq<i64>) -> bool {
    &&& tops.len() >= 1 && tops[0] == 0
    &&& forall|i: int, j: int| 0 <= i <= j < tops.len() ==> tops[i] <= tops[j]
    &&& tops[tops.len() - 1] <= 1125899906842624i64
}

/// Row `i` ends after `at` (or is empty and starts at or after it).
pub open spec fn ends_after(tops: Seq<i64>, i: int, at: int) -> bool {
    tops[i + 1] > at || (tops[i] == tops[i + 1] && tops[i] >= at)
}

/// Row `i` (`[tops[i], tops[i + 1])`) meets `[lo, hi)`. An empty row meets
/// it when it sits inside.
pub open spec fn meets(tops: Seq<i64>, i: int, lo: int, hi: int) -> bool {
    tops[i] < hi && ends_after(tops, i, lo)
}

} // verus!

/// The first row whose end is past `at` (`tops.len() - 1` if none).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires valid_tops(tops@),
    ensures
        r < tops@.len(),
        r < tops@.len() - 1 ==> ends_after(tops@, r as int, at as int),
        forall|i: int| 0 <= i < r ==> !#[trigger] ends_after(tops@, i, at as int),
    no_unwind
))]
fn first_ending_after(tops: &[i64], at: i64) -> usize {
    let n = tops.len() - 1;
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= n, n == tops@.len() - 1, valid_tops(tops@),
            forall|k: int| 0 <= k < i ==> !#[trigger] ends_after(tops@, k, at as int),
        decreases n - i,
    ))]
    while i < n {
        if tops[i + 1] > at || (tops[i] == tops[i + 1] && tops[i] >= at) {
            return i;
        }
        i += 1;
    }
    n
}

/// Rows `[first, end)` meeting `[offset - overscan, offset + height + overscan)`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires valid_tops(tops@), 0 <= height <= 1125899906842624i64, 0 <= overscan <= 1125899906842624i64, -(4503599627370496i64) <= offset <= 4503599627370496i64,
    ensures
        r.0 <= r.1 < tops@.len(),
        forall|i: int| 0 <= i < tops@.len() - 1 ==>
            (r.0 <= i < r.1 <==> #[trigger] meets(tops@, i, offset - overscan, offset + height + overscan)),
    no_unwind
))]
pub fn window(tops: &[i64], offset: i64, height: i64, overscan: i64) -> (usize, usize) {
    let lo = offset - overscan;
    let hi = offset + height + overscan;
    let first = first_ending_after(tops, lo);
    let n = tops.len() - 1;
    let mut end = first;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant first <= end <= n, n == tops@.len() - 1, valid_tops(tops@),
            forall|k: int| first <= k < end ==> tops@[k] < hi,
        decreases n - end,
    ))]
    while end < n && tops[end] < hi {
        end += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|i: int| 0 <= i < tops@.len() - 1 implies
            (first <= i < end <==> #[trigger] meets(tops@, i, lo as int, hi as int)) by {
            if i < first {
                assert(!ends_after(tops@, i, lo as int));
            } else if i >= end {
                assert(end < n);
                assert(tops@[end as int] >= hi);
                assert(tops@[end as int] <= tops@[i]);
            } else {
                assert(tops@[i] < hi);
                assert(first < n);
                assert(ends_after(tops@, first as int, lo as int));
                if i > first {
                    assert(tops@[first as int + 1] <= tops@[i + 1]);
                    assert(tops@[first as int] <= tops@[i]);
                    assert(tops@[i] <= tops@[i + 1]);
                }
            }
        }
    }
    (first, end)
}

/// The offset that keeps the anchor row where it was in the viewport,
/// after row starts change from `old` to `new` and the row moves from
/// index `was` to index `now` (a sort, an insert above it), clamped to
/// `[0, max]`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires was < old@.len(), now < new@.len(), 0 <= max <= 4503599627370496i64,
        -(4503599627370496i64) <= offset <= 4503599627370496i64,
        valid_tops(old@), valid_tops(new@),
    ensures
        0 <= r <= max,
        0 <= offset + new@[now as int] - old@[was as int] <= max ==>
            new@[now as int] - r == old@[was as int] - offset,
    no_unwind
))]
pub fn anchored_offset(old: &[i64], new: &[i64], was: usize, now: usize, offset: i64, max: i64) -> i64 {
    let wanted = offset + (new[now] - old[was]);
    if wanted < 0 { 0 } else if wanted > max { max } else { wanted }
}

#[cfg(verus_keep_ghost)]
verus! {
/// The reader's place holds: the anchor sits at the same distance from the
/// viewport's top after the correction, whenever the content can scroll
/// that far.
pub proof fn anchor_stays(old: Seq<i64>, new: Seq<i64>, was: int, now: int, offset: int, r: int, max: int)
    requires 0 <= was < old.len(), 0 <= now < new.len(),
        r == offset + new[now] - old[was], 0 <= r <= max,
    ensures new[now] - r == old[was] - offset,
{
}
} // verus!
