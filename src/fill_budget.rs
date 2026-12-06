// Both full Fill solvers and the cached stack tail use these budget operations.
#![allow(unexpected_cfgs)]
#[allow(unused_imports)]
use crate::units::Lu;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
pub fn charge(space: Lu, cost: Lu) -> Lu {
    space.sub(cost)
}

/// A fully consumed budget is zero.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
pub fn nonnegative(space: Lu) -> Lu {
    if space.0 > 0 { space } else { Lu::ZERO }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
pub fn after_gaps(inner: Lu, gaps: Lu) -> Lu {
    nonnegative(charge(inner, gaps))
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
pub fn share(budget: Lu, frozen: Lu, weight: crate::units::Factor) -> crate::units::Factor {
    if weight.0 > 0 { budget.sub(frozen).per(weight) } else { crate::units::Factor::ZERO }
}
