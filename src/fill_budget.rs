// Both full Fill solvers and the cached stack tail use these budget operations.
#![allow(unexpected_cfgs)]
#[allow(unused_imports)]
use crate::units::Num;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
pub fn charge(space: Num, cost: Num) -> Num {
    space - cost
}

/// A fully consumed budget has a canonical positive-zero representation.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
pub fn nonnegative(space: Num) -> Num {
    if space > 0.0 { space } else { 0.0 }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
pub fn after_gaps(inner: Num, gaps: Num) -> Num {
    nonnegative(charge(inner, gaps))
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
pub fn share(budget: Num, frozen: Num, weight: Num) -> Num {
    if weight > 0.0 { (budget - frozen) / weight } else { 0.0 }
}
