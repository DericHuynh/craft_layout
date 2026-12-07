//! A settle level cut into one run per thread (`par.rs`, `run_level`):
//! thread `i`'s run is the level's blocks placed (`at`) in the `i`th of
//! `threads` equal parts of all blocks. Each cut is the first block of the
//! level placed at or past its part's edge.
//!
//! Verified as shipped (`verus/shipped.rs`): there are `threads + 1` cuts,
//! rising, from 0 to the level's length (the runs cover the level, each
//! block in exactly one); each cut is its edge's (the blocks before it are
//! placed before the edge, those from it on at or past it). These are the
//! premises of `verus/settle.rs`'s claims (`wf_claims`: rising cuts), whose
//! proofs give that no block is claimed twice and every block is claimed.
#![allow(unexpected_cfgs)]

use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A level's work: a derived family's block, and its slots dirty or check;
/// `at`, the block's place among all blocks of derived families (which
/// thread owns it).
#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct Work { pub(crate) fam: u32, pub(crate) block: u32, pub(crate) at: u32, pub(crate) bits: u64 }

/// The first block of `level` (sorted by place) placed at or past `edge`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires sorted(level@),
    ensures
        r <= level.len(),
        forall|k: int| 0 <= k < r ==> #[trigger] level[k].at < edge,
        forall|k: int| r <= k < level.len() ==> #[trigger] level[k].at >= edge,
))]
fn first_from(level: &[Work], edge: u32) -> usize {
    let (mut lo, mut hi) = (0usize, level.len());
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            lo <= hi <= level.len(), sorted(level@),
            forall|k: int| 0 <= k < lo ==> #[trigger] level[k].at < edge,
            forall|k: int| hi <= k < level.len() ==> #[trigger] level[k].at >= edge,
        decreases hi - lo,
    ))]
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if level[mid].at < edge { lo = mid + 1; } else { hi = mid; }
    }
    lo
}

/// The level's cuts for `threads` threads over `blocks` blocks in all:
/// thread `i` runs `level[cuts[i]..cuts[i + 1]]`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires
        sorted(level@), 1 <= threads <= u32::MAX as usize, threads < usize::MAX,
        forall|k: int| 0 <= k < level.len() ==> #[trigger] level[k].at < blocks,
    ensures
        r.len() == threads + 1,
        r[0] == 0, r[threads as int] == level.len(),
        forall|a: int, b: int| 0 <= a <= b < r.len() ==> r[a] <= r[b],
        forall|i: int| 0 <= i < r.len() ==> (#[trigger] r[i]) <= level.len(),
        forall|i: int, k: int| 0 <= i < r.len() && 0 <= k < r[i] ==> level[k].at < edge(blocks, i, threads as int),
        forall|i: int, k: int| 0 <= i < r.len() && r[i] <= k < level.len() ==> level[k].at >= edge(blocks, i, threads as int),
))]
pub(crate) fn cuts(level: &[Work], blocks: u32, threads: usize) -> Vec<usize> {
    let mut r: Vec<usize> = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= threads + 1, r.len() == i, sorted(level@), 1 <= threads <= u32::MAX as usize, threads < usize::MAX,
            forall|k: int| 0 <= k < level.len() ==> #[trigger] level[k].at < blocks,
            forall|j: int| 0 <= j < i ==> (#[trigger] r[j]) <= level.len(),
            forall|j: int, k: int| 0 <= j < i && 0 <= k < r[j] ==> level[k].at < edge(blocks, j, threads as int),
            forall|j: int, k: int| 0 <= j < i && r[j] <= k < level.len() ==> level[k].at >= edge(blocks, j, threads as int),
        decreases threads + 1 - i,
    ))]
    while i <= threads {
        #[cfg(verus_keep_ghost)]
        proof! { lemma_edge(blocks, i as int, threads as int); }
        let p = blocks as u64 * i as u64;
        let e = (p / threads as u64) as u32;
        r.push(first_from(level, e));
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        lemma_edge(blocks, 0, threads as int);
        lemma_edge(blocks, threads as int, threads as int);
        // The first cut: no block is placed below edge 0.
        if r[0] > 0 { assert(level[0].at < edge(blocks, 0, threads as int)); }
        // The last: every block is placed below `blocks`, edge `threads`.
        if r[threads as int] < level.len() { assert(level[r[threads as int] as int].at >= edge(blocks, threads as int, threads as int)); }
        assert forall|a: int, b: int| 0 <= a <= b < r.len() implies r[a] <= r[b] by {
            lemma_edges_rise(blocks, a, b, threads as int);
            if r[a] > r[b] {
                let k = r[b] as int;
                assert(level[k].at >= edge(blocks, b, threads as int));
                assert(level[k].at < edge(blocks, a, threads as int));
            }
        }
    }
    r
}

#[cfg(verus_keep_ghost)]
verus! {

/// The level's blocks in rising place.
pub(crate) open spec fn sorted(level: Seq<Work>) -> bool {
    forall|a: int, b: int| 0 <= a <= b < level.len() ==> level[a].at <= level[b].at
}

/// Part `i`'s edge: `blocks * i / threads`.
pub open spec fn edge(blocks: u32, i: int, threads: int) -> int { (blocks as int * i) / threads }

/// The edge's product fits in `u64` and the edge in `u32` (at most
/// `blocks`); edge 0 is 0, edge `threads` is `blocks`.
proof fn lemma_edge(blocks: u32, i: int, threads: int)
    requires 0 <= i <= threads, 1 <= threads <= u32::MAX as int,
    ensures
        blocks as int * i <= u64::MAX as int,
        0 <= edge(blocks, i, threads) <= blocks,
        edge(blocks, 0, threads) == 0, edge(blocks, threads, threads) == blocks,
{
    vstd::arithmetic::mul::lemma_mul_inequality(i, threads, blocks as int);
    vstd::arithmetic::mul::lemma_mul_inequality(blocks as int, u32::MAX as int, threads);
    vstd::arithmetic::mul::lemma_mul_is_commutative(blocks as int, i);
    vstd::arithmetic::mul::lemma_mul_is_commutative(blocks as int, threads);
    assert(u32::MAX as int * u32::MAX as int <= u64::MAX as int) by (nonlinear_arith);
    vstd::arithmetic::div_mod::lemma_div_is_ordered(blocks as int * i, blocks as int * threads, threads);
    vstd::arithmetic::div_mod::lemma_div_multiples_vanish(blocks as int, threads);
    vstd::arithmetic::div_mod::lemma_div_pos_is_pos(blocks as int * i, threads);
    assert(0int / threads == 0) by (nonlinear_arith) requires threads >= 1;
    assert(blocks as int * 0 == 0) by (nonlinear_arith);
}

/// The edges rise with the part.
proof fn lemma_edges_rise(blocks: u32, a: int, b: int, threads: int)
    requires 0 <= a <= b, 1 <= threads,
    ensures edge(blocks, a, threads) <= edge(blocks, b, threads),
{
    vstd::arithmetic::mul::lemma_mul_inequality(a, b, blocks as int);
    vstd::arithmetic::mul::lemma_mul_is_commutative(blocks as int, a);
    vstd::arithmetic::mul::lemma_mul_is_commutative(blocks as int, b);
    vstd::arithmetic::div_mod::lemma_div_is_ordered(blocks as int * a, blocks as int * b, threads);
}

} // verus!
