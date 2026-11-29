//! Transition progress and easing, verified with Verus (`ui/proofs/
//! repaint.rs` includes this file).
//!
//! Progress is fixed-point, `FULL` at the end. `progress` is 0 at the
//! start, exactly `FULL` once the duration has passed, and never goes back
//! (`progress_is_monotone`). `ease_out` keeps all three (`ease_out_is_monotone`),
//! so an animation built on them starts where it was, lands exactly on its
//! target, and never overshoots or reverses.
#![allow(unexpected_cfgs)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Progress at the end of a transition.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const FULL: u32 = 65536;

#[cfg(verus_keep_ghost)]
verus! {
pub open spec fn progress_spec(elapsed: u64, duration: u64) -> int {
    if duration == 0 || elapsed >= duration { FULL as int } else { (elapsed as int * FULL as int) / duration as int }
}

pub open spec fn ease_spec(p: int) -> int {
    (p * (2 * FULL as int - p)) / FULL as int
}

pub proof fn progress_is_monotone(a: u64, b: u64, duration: u64)
    requires a <= b,
    ensures progress_spec(a, duration) <= progress_spec(b, duration), 0 <= progress_spec(a, duration) <= FULL,
{
    if duration > 0 && a < duration {
        assert((a as int * FULL as int) / duration as int <= FULL as int) by (nonlinear_arith)
            requires a < duration, duration > 0;
        if b < duration {
            assert((a as int * FULL as int) / duration as int <= (b as int * FULL as int) / duration as int) by (nonlinear_arith)
                requires a <= b, duration > 0;
        }
    }
}

pub proof fn ease_out_is_monotone(p: int, q: int)
    requires 0 <= p <= q <= FULL,
    ensures ease_spec(p) <= ease_spec(q), 0 <= ease_spec(p) <= FULL, ease_spec(0) == 0, ease_spec(FULL as int) == FULL,
{
    let f = FULL as int;
    assert(p * (2 * f - p) <= q * (2 * f - q)) by (nonlinear_arith) requires 0 <= p <= q <= f;
    assert(0 <= p * (2 * f - p) <= f * f) by (nonlinear_arith) requires 0 <= p <= f;
    assert((p * (2 * f - p)) / f <= (q * (2 * f - q)) / f) by (nonlinear_arith)
        requires p * (2 * f - p) <= q * (2 * f - q), f > 0;
    assert((p * (2 * f - p)) / f <= f) by (nonlinear_arith) requires p * (2 * f - p) <= f * f, f > 0;
    assert(0 <= (p * (2 * f - p)) / f) by (nonlinear_arith) requires 0 <= p * (2 * f - p), f > 0;
    assert(ease_spec(f) == f) by (nonlinear_arith) requires f == 65536;
}
} // verus!

/// How far a transition of `duration` ms is after `elapsed` ms.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r as int == progress_spec(elapsed, duration), r <= FULL, no_unwind))]
pub fn progress(elapsed: u64, duration: u64) -> u32 {
    if duration == 0 || elapsed >= duration {
        return FULL;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert((elapsed as int * FULL as int) / duration as int <= FULL as int) by (nonlinear_arith)
            requires elapsed < duration, duration > 0;
    }
    if elapsed > u64::MAX / (FULL as u64) {
        // Too long to scale in 64 bits: scale in 128.
        return progress_wide(elapsed, duration);
    }
    ((elapsed * FULL as u64) / duration) as u32
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires elapsed < duration, elapsed > u64::MAX / (FULL as u64),
    ensures r as int == progress_spec(elapsed, duration),
    no_unwind
))]
fn progress_wide(elapsed: u64, duration: u64) -> u32 {
    let wide = (elapsed as u128 * FULL as u128) / duration as u128;
    #[cfg(verus_keep_ghost)]
    proof! {
        assert((elapsed as int * FULL as int) / duration as int <= FULL as int) by (nonlinear_arith)
            requires elapsed < duration, duration > 0;
    }
    wide as u32
}

/// Ease-out (quadratic): quick start, gentle landing.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => requires p <= FULL, ensures r as int == ease_spec(p as int), r <= FULL, no_unwind))]
pub fn ease_out(p: u32) -> u32 {
    #[cfg(verus_keep_ghost)]
    proof! { ease_out_is_monotone(p as int, p as int); }
    ((p as u64 * (2 * FULL as u64 - p as u64)) / FULL as u64) as u32
}
