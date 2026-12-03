//! The number type layout computes in (`FRAMEWORK.md` §7.4, route A).
//!
//! Kernels move from concrete `f32` (`FrameFloat`) to this trait one module
//! at a time, while the engine still runs on `f32`. Two instances implement
//! it:
//!
//! - `f32`, today's arithmetic, whose specs are uninterpreted (Verus has no
//!   floats);
//! - `Lu` (`units`), integer layout units, whose specs are the integer
//!   arithmetic proved in `units.rs`.
//!
//! A ported kernel runs on both, and tests compare them. When every kernel
//! is ported, storage switches to `Lu` and the `f32` instance goes.
//!
//! Verified with Verus (`proofs/view.rs`): the `Lu` instance meets each
//! operation's spec.
#![allow(unexpected_cfgs)]

use crate::units::Lu;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {

/// A length type as the proofs see it.
pub(crate) trait LengthSpec: Sized {
    spec fn zero_spec() -> Self;
    spec fn infinity_spec() -> Self;
    spec fn sum(a: Self, b: Self) -> Self;
    spec fn difference(a: Self, b: Self) -> Self;
    spec fn larger(a: Self, b: Self) -> Self;
    spec fn smaller(a: Self, b: Self) -> Self;
    spec fn before(a: Self, b: Self) -> bool;
    spec fn bounded(a: Self) -> bool;
    spec fn ratio(a: Self, num: i64, den: i64) -> Self;
}

} // verus!

/// A length type: what layout kernels compute with.
#[cfg(verus_keep_ghost)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait Length: LengthSpec + Copy {
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == Self::zero_spec(), no_unwind))]
    fn zero() -> Self;
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == Self::infinity_spec(), no_unwind))]
    fn infinity() -> Self;
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == Self::sum(a, b), no_unwind))]
    fn add(a: Self, b: Self) -> Self;
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == Self::difference(a, b), no_unwind))]
    fn sub(a: Self, b: Self) -> Self;
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == Self::larger(a, b), no_unwind))]
    fn max(a: Self, b: Self) -> Self;
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == Self::smaller(a, b), no_unwind))]
    fn min(a: Self, b: Self) -> Self;
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == Self::before(a, b), no_unwind))]
    fn is_before(a: Self, b: Self) -> bool;
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == Self::bounded(a), no_unwind))]
    fn is_finite(a: Self) -> bool;
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        requires 0 < den <= u32::MAX as i64, -(u32::MAX as int) <= num <= u32::MAX as int,
        ensures r == Self::ratio(a, num, den),
        no_unwind
    ))]
    fn scale(a: Self, num: i64, den: i64) -> Self;
}

/// A length type: what layout kernels compute with.
#[cfg(not(verus_keep_ghost))]
pub(crate) trait Length: Copy + core::fmt::Debug + PartialEq {
    /// Zero.
    fn zero() -> Self;
    /// Positive infinity: unbounded space, an unset maximum.
    fn infinity() -> Self;
    fn add(a: Self, b: Self) -> Self;
    fn sub(a: Self, b: Self) -> Self;
    fn max(a: Self, b: Self) -> Self;
    fn min(a: Self, b: Self) -> Self;
    /// `a < b`.
    fn is_before(a: Self, b: Self) -> bool;
    /// Neither infinite nor (for `f32`) NaN.
    fn is_finite(a: Self) -> bool;
    /// `a · num / den` (`0 < den ≤ u32::MAX`, `|num| ≤ u32::MAX`): ratios,
    /// percentages, weights as rationals.
    fn scale(a: Self, num: i64, den: i64) -> Self;
    /// From `f32` pixels: the engine's edge.
    fn from_px(px: f32) -> Self;
    /// To `f32` pixels: the engine's edge.
    fn to_px(a: Self) -> f32;
}

#[cfg(verus_keep_ghost)]
verus! {

impl LengthSpec for Lu {
    open spec fn zero_spec() -> Lu { Lu(0) }
    open spec fn infinity_spec() -> Lu { Lu(i64::MAX) }
    open spec fn sum(a: Lu, b: Lu) -> Lu { Lu(crate::units::add_spec(a, b) as i64) }
    open spec fn difference(a: Lu, b: Lu) -> Lu { Lu(crate::units::sub_spec(a, b) as i64) }
    open spec fn larger(a: Lu, b: Lu) -> Lu { if a.0 >= b.0 { a } else { b } }
    open spec fn smaller(a: Lu, b: Lu) -> Lu { if a.0 <= b.0 { a } else { b } }
    open spec fn before(a: Lu, b: Lu) -> bool { a.0 < b.0 }
    open spec fn bounded(a: Lu) -> bool { !crate::units::is_inf(a) }
    open spec fn ratio(a: Lu, num: i64, den: i64) -> Lu {
        if crate::units::is_inf(a) {
            if num == 0 { Lu(0) } else if num > 0 { a } else if a.0 == i64::MAX { Lu(i64::MIN) } else { Lu(i64::MAX) }
        } else {
            Lu(crate::units::clamp_finite(crate::units::round_div(crate::units::value(a) * num, den as int)) as i64)
        }
    }
}

} // verus!

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Length for Lu {
    fn zero() -> Lu { Lu::ZERO }

    fn infinity() -> Lu { Lu::INFINITY }

    fn add(a: Lu, b: Lu) -> Lu { a.add(b) }

    fn sub(a: Lu, b: Lu) -> Lu { a.sub(b) }

    fn max(a: Lu, b: Lu) -> Lu { a.max(b) }

    fn min(a: Lu, b: Lu) -> Lu { a.min(b) }

    fn is_before(a: Lu, b: Lu) -> bool { a.0 < b.0 }

    fn is_finite(a: Lu) -> bool { !a.is_infinite() }

    fn scale(a: Lu, num: i64, den: i64) -> Lu { a.scaled(num, den) }

    #[cfg(not(verus_keep_ghost))]
    fn from_px(px: f32) -> Lu { crate::units::from_px(px) }

    #[cfg(not(verus_keep_ghost))]
    fn to_px(a: Lu) -> f32 {
        if a == Lu::INFINITY { f32::INFINITY } else if a == Lu::NEG_INFINITY { f32::NEG_INFINITY } else { crate::units::to_px(a) as f32 }
    }
}

/// Today's arithmetic: plain `f32` operations, as `RustFloat` performs them.
#[cfg(not(verus_keep_ghost))]
impl Length for f32 {
    #[inline(always)]
    fn zero() -> f32 { 0.0 }
    #[inline(always)]
    fn infinity() -> f32 { f32::INFINITY }
    #[inline(always)]
    fn add(a: f32, b: f32) -> f32 { a + b }
    #[inline(always)]
    fn sub(a: f32, b: f32) -> f32 { a - b }
    #[inline(always)]
    fn max(a: f32, b: f32) -> f32 { a.max(b) }
    #[inline(always)]
    fn min(a: f32, b: f32) -> f32 { a.min(b) }
    #[inline(always)]
    fn is_before(a: f32, b: f32) -> bool { a < b }
    #[inline(always)]
    fn is_finite(a: f32) -> bool { a.is_finite() }
    #[inline(always)]
    fn scale(a: f32, num: i64, den: i64) -> f32 { a * num as f32 / den as f32 }
    #[inline(always)]
    fn from_px(px: f32) -> f32 { px }
    #[inline(always)]
    fn to_px(a: f32) -> f32 { a }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A kernel written once, generic over the length type.
    fn padded<L: Length>(size: L, padding: [L; 2], at_least: L) -> L {
        L::max(L::add(L::add(size, padding[0]), padding[1]), at_least)
    }

    /// The two instances agree, within one unit, on a generic kernel.
    #[test]
    fn instances_agree_on_a_kernel() {
        let cases = [(12.5f32, [3.0, 4.25], 0.0), (100.0, [0.5, 0.5], 150.0), (7.0 / 3.0, [1.0 / 3.0, 0.0], 1.0)];
        for (size, padding, at_least) in cases {
            let float = padded::<f32>(size, padding, at_least);
            let units = padded::<Lu>(Lu::from_px(size), padding.map(Lu::from_px), Lu::from_px(at_least));
            let delta = (Lu::to_px(units) - float).abs();
            assert!(delta <= 2.0 / crate::units::PER_PX as f32, "{size} {padding:?}: {float} vs {}", Lu::to_px(units));
        }
        assert_eq!(padded::<Lu>(Lu::infinity(), [Lu::zero(); 2], Lu::zero()), Lu::infinity());
        assert_eq!(padded::<f32>(f32::infinity(), [0.0; 2], 0.0), f32::INFINITY);
    }
}
