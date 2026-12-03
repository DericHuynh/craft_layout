//! The number type layout computes in (`FRAMEWORK.md` §7.4, route A).
//!
//! Kernels move from concrete `f32` (`FrameFloat`) to this trait one module
//! at a time, while the engine still runs on `f32`. Two instances implement
//! it:
//!
//! - `Fl<F>`, today's `f32` arithmetic through a `FrameFloat` `F`, with
//!   `F`'s specs (uninterpreted: Verus has no floats). Unported modules call
//!   a ported kernel with `Fl<F>`, and their proofs still connect: its specs
//!   are theirs;
//! - `Lu` (`units`), integer layout units, whose specs are the integer
//!   arithmetic proved in `units.rs`.
//!
//! A ported kernel runs on both, and tests compare them. When every kernel
//! is ported, storage switches to `Lu` and the `f32` instance goes.
//!
//! Verified with Verus (`proofs/view.rs`): the `Lu` instance meets each
//! operation's spec.
#![allow(unexpected_cfgs)]

use crate::units::{Lu, Num};
use crate::prepare_frame::FrameFloat;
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
    spec fn within(a: Self, b: Self) -> bool;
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
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == Self::within(a, b), no_unwind))]
    fn at_most(a: Self, b: Self) -> bool;
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == Self::bounded(a), no_unwind))]
    fn is_finite(a: Self) -> bool;
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        requires 0 < den <= u32::MAX as i64, 0 <= num <= u32::MAX as i64,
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
    /// `a <= b`.
    fn at_most(a: Self, b: Self) -> bool;
    /// Neither infinite nor (for `f32`) NaN.
    fn is_finite(a: Self) -> bool;
    /// `a · num / den` (`0 < den ≤ u32::MAX`, `0 ≤ num ≤ u32::MAX`): ratios,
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
    open spec fn within(a: Lu, b: Lu) -> bool { a.0 <= b.0 }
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

    fn at_most(a: Lu, b: Lu) -> bool { a.0 <= b.0 }

    fn is_finite(a: Lu) -> bool { !a.is_infinite() }

    fn scale(a: Lu, num: i64, den: i64) -> Lu { a.scaled(num, den) }

    #[cfg(not(verus_keep_ghost))]
    fn from_px(px: f32) -> Lu { crate::units::from_px(px) }

    #[cfg(not(verus_keep_ghost))]
    fn to_px(a: Lu) -> f32 {
        if a == Lu::INFINITY { f32::INFINITY } else if a == Lu::NEG_INFINITY { f32::NEG_INFINITY } else { crate::units::to_px(a) as f32 }
    }
}

/// The engine's length computed through the `FrameFloat` `F`, whose
/// specs the unported callers' proofs are stated in.
#[repr(transparent)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct Fl<F>(pub(crate) Num, pub(crate) core::marker::PhantomData<F>);

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<F> Clone for Fl<F> {
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == *self))]
    fn clone(&self) -> Self { *self }
}

impl<F> Copy for Fl<F> {}

#[cfg(not(verus_keep_ghost))]
impl<F> PartialEq for Fl<F> {
    fn eq(&self, other: &Self) -> bool { self.0 == other.0 }
}

#[cfg(not(verus_keep_ghost))]
impl<F> core::fmt::Debug for Fl<F> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result { self.0.fmt(f) }
}

/// A length as an `Fl`.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r.0 == value, no_unwind))]
pub(crate) fn fl<F>(value: Num) -> Fl<F> {
    Fl(value, core::marker::PhantomData)
}

#[cfg(verus_keep_ghost)]
verus! {

pub(crate) open spec fn fl_spec<F>(value: Num) -> Fl<F> {
    Fl(value, core::marker::PhantomData)
}

impl<F: FrameFloat> LengthSpec for Fl<F> {
    open spec fn zero_spec() -> Fl<F> { fl_spec(Num::ZERO) }
    open spec fn infinity_spec() -> Fl<F> { fl_spec(F::decode(crate::units::WORD_INFINITY)) }
    open spec fn sum(a: Fl<F>, b: Fl<F>) -> Fl<F> { fl_spec(F::sum(a.0, b.0)) }
    open spec fn difference(a: Fl<F>, b: Fl<F>) -> Fl<F> { fl_spec(F::difference(a.0, b.0)) }
    open spec fn larger(a: Fl<F>, b: Fl<F>) -> Fl<F> { fl_spec(F::maximum(a.0, b.0)) }
    open spec fn smaller(a: Fl<F>, b: Fl<F>) -> Fl<F> { fl_spec(F::minimum(a.0, b.0)) }
    open spec fn before(a: Fl<F>, b: Fl<F>) -> bool { F::at_most(a.0, b.0) && !F::number_eq(a.0, b.0) }
    open spec fn within(a: Fl<F>, b: Fl<F>) -> bool { F::at_most(a.0, b.0) }
    open spec fn bounded(a: Fl<F>) -> bool { F::finite_word(a.0) }
    open spec fn ratio(a: Fl<F>, num: i64, den: i64) -> Fl<F> {
        fl_spec(F::quotient(F::product(a.0, F::count_value(num as u32)), F::count_value(den as u32)))
    }
}

} // verus!

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<F: FrameFloat> Length for Fl<F> {
    #[inline(always)]
    fn zero() -> Fl<F> { fl(Num::ZERO) }
    #[inline(always)]
    fn infinity() -> Fl<F> { fl(F::from_word(crate::units::WORD_INFINITY)) }
    #[inline(always)]
    fn add(a: Fl<F>, b: Fl<F>) -> Fl<F> { fl(F::add(a.0, b.0)) }
    #[inline(always)]
    fn sub(a: Fl<F>, b: Fl<F>) -> Fl<F> { fl(F::subtract(a.0, b.0)) }
    #[inline(always)]
    fn max(a: Fl<F>, b: Fl<F>) -> Fl<F> { fl(F::max(a.0, b.0)) }
    #[inline(always)]
    fn min(a: Fl<F>, b: Fl<F>) -> Fl<F> { fl(F::min(a.0, b.0)) }
    #[inline(always)]
    fn is_before(a: Fl<F>, b: Fl<F>) -> bool { F::less_than(a.0, b.0) }
    #[inline(always)]
    fn at_most(a: Fl<F>, b: Fl<F>) -> bool { F::less_or_equal(a.0, b.0) }
    #[inline(always)]
    fn is_finite(a: Fl<F>) -> bool { F::finite(a.0) }
    #[inline(always)]
    fn scale(a: Fl<F>, num: i64, den: i64) -> Fl<F> {
        fl(F::divide(F::multiply(a.0, F::from_count(num as u32)), F::from_count(den as u32)))
    }
    #[cfg(not(verus_keep_ghost))]
    #[inline(always)]
    fn from_px(px: f32) -> Fl<F> { fl(crate::units::from_px(px)) }
    #[cfg(not(verus_keep_ghost))]
    #[inline(always)]
    fn to_px(a: Fl<F>) -> f32 { crate::units::to_f32(a.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A kernel written once, generic over the length type.
    fn padded<L: Length>(size: L, padding: [L; 2], at_least: L) -> L {
        L::max(L::add(L::add(size, padding[0]), padding[1]), at_least)
    }

    /// The two instances agree, within one unit, on a generic kernel.
    type F32 = Fl<crate::placement_geometry::RustFloat>;

    #[test]
    fn instances_agree_on_a_kernel() {
        let cases = [(12.5f32, [3.0, 4.25], 0.0), (100.0, [0.5, 0.5], 150.0), (7.0 / 3.0, [1.0 / 3.0, 0.0], 1.0)];
        for (size, padding, at_least) in cases {
            let float = F32::to_px(padded::<F32>(F32::from_px(size), padding.map(F32::from_px), F32::from_px(at_least)));
            let units = padded::<Lu>(Lu::from_px(size), padding.map(Lu::from_px), Lu::from_px(at_least));
            let delta = (Lu::to_px(units) - float).abs();
            assert!(delta <= 2.0 / crate::units::PER_PX as f32, "{size} {padding:?}: {float} vs {}", Lu::to_px(units));
        }
        assert_eq!(padded::<Lu>(Lu::infinity(), [Lu::zero(); 2], Lu::zero()), Lu::infinity());
        assert_eq!(F32::to_px(padded::<F32>(F32::infinity(), [F32::zero(); 2], F32::zero())), f32::INFINITY);
    }
}

/// `values` as `Fl`s: where a ported kernel takes what an unported one
/// gathered.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures out@ == values@.map_values(|x: Num| fl_spec::<F>(x)),
    no_unwind
))]
pub(crate) fn fls<F, M: crate::vec_memory::VecMemory>(values: &alloc::vec::Vec<Num>) -> alloc::vec::Vec<Fl<F>> {
    let mut out: alloc::vec::Vec<Fl<F>> = M::empty();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= values@.len(), out@ == values@.take(i as int).map_values(|x: Num| fl_spec::<F>(x)),
        decreases values@.len() - i,
    ))]
    while i < values.len() {
        M::append(&mut out, fl(values[i]));
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(values@.take(i as int + 1).map_values(|x: Num| fl_spec::<F>(x))
                =~= values@.take(i as int).map_values(|x: Num| fl_spec::<F>(x)).push(fl_spec::<F>(values@[i as int])));
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(values@.take(values@.len() as int) =~= values@); }
    out
}
