//! Balanced wrap lines (`Lines::balance`, `ui/STYLING.md` §4.3.4): lines
//! of similar length, as `text-wrap: balance` makes them for words. The
//! share scan breaks a balanced wrap's lines at the narrowest width at which
//! the greedy break still makes as many lines as the full width does, found
//! by halving between the widest item and the full width a fixed number of
//! times; fill items still share the full width. The kernels are verified
//! against these specifications in the engine's float model (`FrameFloat`),
//! operation by operation, and balancing is proved never to add a line. How
//! even the lines come out is tested (`tests/flow.rs`): the engine's
//! invariants only need the break width to be a function of the line's
//! items, which it is.
#![allow(unexpected_cfgs)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
#[allow(unused_imports)]
use alloc::vec::Vec;
use crate::prepare_frame::FrameFloat;

/// The halvings of the search: the result is within 2^-24 of the range of
/// the narrowest such width, finer than any pixel.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const STEPS: u32 = 24;

#[cfg(verus_keep_ghost)]
verus! {

/// The greedy break of `ext[..n]` within `limit`: how many lines, and the
/// open line's main extent. A line takes items while `main + spacing +
/// extent` stays within `limit` (`main + spacing + extent`, in that order,
/// as `scan_line` adds); its first item always fits.
pub(crate) open spec fn greedy<F: FrameFloat>(ext: Seq<f32>, limit: f32, spacing: f32, n: nat) -> (nat, f32)
    decreases n,
{
    if n == 0 || n > ext.len() { (0, 0.0f32) } else {
        let prior = greedy::<F>(ext, limit, spacing, (n - 1) as nat);
        let e = ext[n - 1];
        if prior.0 == 0 { (1, e) } else {
            let extended = F::sum(F::sum(prior.1, spacing), e);
            if F::at_most(extended, limit) { (prior.0, extended) } else { (prior.0 + 1, e) }
        }
    }
}

pub(crate) open spec fn lines<F: FrameFloat>(ext: Seq<f32>, limit: f32, spacing: f32) -> nat {
    greedy::<F>(ext, limit, spacing, ext.len()).0
}

/// The widest of `ext[..n]` (0 for none).
pub(crate) open spec fn widest<F: FrameFloat>(ext: Seq<f32>, n: nat) -> f32
    decreases n,
{
    if n == 0 || n > ext.len() { 0.0f32 } else { F::maximum(widest::<F>(ext, (n - 1) as nat), ext[n - 1]) }
}

/// The halving search: `hi` always breaks into at most `target` lines.
pub(crate) open spec fn search<F: FrameFloat>(ext: Seq<f32>, spacing: f32, target: nat, lo: f32, hi: f32, steps: nat) -> f32
    decreases steps,
{
    if steps == 0 { hi } else {
        let mid = F::sum(lo, F::product(F::difference(hi, lo), 0.5f32));
        if lines::<F>(ext, mid, spacing) <= target {
            search::<F>(ext, spacing, target, lo, mid, (steps - 1) as nat)
        } else {
            search::<F>(ext, spacing, target, mid, hi, (steps - 1) as nat)
        }
    }
}

/// Where the search starts from below: the widest item, or `limit` when an
/// item is wider than the line (the search never goes past `limit`).
pub(crate) open spec fn floor<F: FrameFloat>(ext: Seq<f32>, limit: f32) -> f32 {
    let w = widest::<F>(ext, ext.len());
    if F::at_most(w, limit) { w } else { limit }
}

/// The width a balanced wrap breaks at: `limit` itself when it makes one
/// line or none.
pub(crate) open spec fn balanced<F: FrameFloat>(ext: Seq<f32>, limit: f32, spacing: f32) -> f32 {
    let target = lines::<F>(ext, limit, spacing);
    if target <= 1 { limit } else { search::<F>(ext, spacing, target, floor::<F>(ext, limit), limit, STEPS as nat) }
}

proof fn search_keeps_lines<F: FrameFloat>(ext: Seq<f32>, spacing: f32, target: nat, lo: f32, hi: f32, steps: nat)
    requires lines::<F>(ext, hi, spacing) <= target,
    ensures lines::<F>(ext, search::<F>(ext, spacing, target, lo, hi, steps), spacing) <= target,
    decreases steps,
{
    if steps > 0 {
        let mid = F::sum(lo, F::product(F::difference(hi, lo), 0.5f32));
        if lines::<F>(ext, mid, spacing) <= target {
            search_keeps_lines::<F>(ext, spacing, target, lo, mid, (steps - 1) as nat);
        } else {
            search_keeps_lines::<F>(ext, spacing, target, mid, hi, (steps - 1) as nat);
        }
    }
}

/// Balancing never adds a line: the balanced width breaks into at most as
/// many lines as the full width.
pub(crate) proof fn balancing_keeps_lines<F: FrameFloat>(ext: Seq<f32>, limit: f32, spacing: f32)
    ensures lines::<F>(ext, balanced::<F>(ext, limit, spacing), spacing) <= lines::<F>(ext, limit, spacing),
{
    let target = lines::<F>(ext, limit, spacing);
    if target > 1 {
        search_keeps_lines::<F>(ext, spacing, target, floor::<F>(ext, limit), limit, STEPS as nat);
    }
}

} // verus!

/// How many lines the greedy break of `ext` within `limit` makes.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures out as nat == lines::<F>(ext@, limit, spacing),
    no_unwind
))]
pub(crate) fn count_lines<F: FrameFloat>(ext: &Vec<f32>, limit: f32, spacing: f32) -> usize {
    let mut count = 0usize;
    let mut main = 0.0f32;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= ext@.len(), count <= i, (count as nat, main) == greedy::<F>(ext@, limit, spacing, i as nat),
        decreases ext@.len() - i,
    ))]
    while i < ext.len() {
        let e = ext[i];
        if count == 0 {
            count = 1;
            main = e;
        } else {
            let extended = F::add(F::add(main, spacing), e);
            if F::less_or_equal(extended, limit) {
                main = extended;
            } else {
                count += 1;
                main = e;
            }
        }
        i += 1;
    }
    count
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures out == widest::<F>(ext@, ext@.len()),
    no_unwind
))]
fn widest_extent<F: FrameFloat>(ext: &Vec<f32>) -> f32 {
    let mut out = 0.0f32;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= ext@.len(), out == widest::<F>(ext@, i as nat),
        decreases ext@.len() - i,
    ))]
    while i < ext.len() {
        out = F::max(out, ext[i]);
        i += 1;
    }
    out
}

/// The width the share scan breaks a balanced wrap's lines at (`balanced`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures out == balanced::<F>(ext@, limit, spacing),
    no_unwind
))]
pub(crate) fn balanced_limit<F: FrameFloat>(ext: &Vec<f32>, limit: f32, spacing: f32) -> f32 {
    let target = count_lines::<F>(ext, limit, spacing);
    if target <= 1 {
        return limit;
    }
    let widest = widest_extent::<F>(ext);
    let mut lo = if F::less_or_equal(widest, limit) { widest } else { limit };
    let mut hi = limit;
    let mut step = 0u32;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant step <= STEPS, target as nat == lines::<F>(ext@, limit, spacing),
            search::<F>(ext@, spacing, target as nat, lo, hi, (STEPS - step) as nat)
                == search::<F>(ext@, spacing, target as nat, floor::<F>(ext@, limit), limit, STEPS as nat),
        decreases STEPS - step,
    ))]
    while step < STEPS {
        let mid = F::add(lo, F::multiply(F::subtract(hi, lo), 0.5));
        if count_lines::<F>(ext, mid, spacing) <= target {
            hi = mid;
        } else {
            lo = mid;
        }
        step += 1;
    }
    hi
}
