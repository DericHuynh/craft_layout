//! Layout units (`FRAMEWORK.md` §7.4): lengths as signed 64-bit counts of
//! `1/PER_PX` px, verified with Verus (`proofs/view.rs`).
//!
//! The engine is moving from `f32` to integers throughout (stages U0–U5).
//! This module is U0: the type and its arithmetic, each operation's result
//! stated over `int` and proved. Verus models integers exactly, so later
//! proofs about layout values reason about the numbers themselves.
//!
//! The scale is one constant, `PER_PX` = 2^16 (48.16 fixed point: ±1.4·10^14
//! px, 1/65536 px precision). Nothing else names it: conversions go through
//! `from_px` and `to_px`, ratios through `scaled`, and proofs state bounds
//! in terms of the type, so changing the scale changes no other code.
//!
//! - Addition and subtraction saturate at the `i64` bounds (`clamp`),
//!   which layout never reaches: sums of in-range lengths stay exact and
//!   associative.
//! - `scaled` multiplies by a ratio, rounding half to even, in `i128`.
//! - `split` divides a budget into weighted shares that sum to it exactly.
//! - `from_px` (rounding half to even) and `to_px` are the only conversions
//!   to and from floats, at the engine's edge; they are trusted (Verus has
//!   no floats). `to_px` gives `f64`, exact for every unit count below 2^53
//!   (2^37 px).
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The engine's internal length type (`FRAMEWORK.md` §7.4).
pub(crate) type Num = Lu;

/// A length's bit word, for exact comparison and packing: its unit count.
pub(crate) type Word = u64;

#[cfg(verus_keep_ghost)]
verus! {
/// The word of a zero length.
pub(crate) open spec fn word_zero(word: Word) -> bool { word == 0 }
/// The word of a positive length, infinity included.
pub(crate) open spec fn word_positive(word: Word) -> bool { 0u64 < word < 0x8000_0000_0000_0000u64 }
}

/// The word of +∞.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const WORD_INFINITY: Word = 0x7fff_ffff_ffff_ffff;

/// Units per CSS pixel: the one place the scale is named. 2^16 (48.16
/// fixed point): 16 bits of sub-pixel precision, conversions by shifts.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const PER_PX: i64 = 65536;

/// A length in units of `1/PER_PX` px.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct Lu(pub(crate) i64);

#[cfg(verus_keep_ghost)]
verus! {

/// `x` within the `i64` bounds.
pub(crate) open spec fn clamp(x: int) -> int {
    if x > i64::MAX as int { i64::MAX as int } else if x < i64::MIN as int { i64::MIN as int } else { x }
}

/// A length's value.
pub(crate) open spec fn value(l: Lu) -> int {
    l.0 as int
}

/// +∞ and −∞: the `i64` extremes, which finite lengths never reach (they
/// stay within `±FINITE`).
pub(crate) open spec fn is_inf(l: Lu) -> bool {
    l.0 == i64::MAX || l.0 == i64::MIN
}

/// The bound finite lengths keep: one below the infinities.
pub(crate) open spec fn finite_bound() -> int {
    i64::MAX as int - 1
}

/// `x` within the finite range.
pub(crate) open spec fn clamp_finite(x: int) -> int {
    if x > finite_bound() { finite_bound() } else if x < -finite_bound() { -finite_bound() } else { x }
}

/// The sum with infinities absorbing, as floats do: an infinite operand
/// gives its infinity (+∞ + −∞ gives +∞, where a float gives NaN: layout
/// never adds opposite infinities, and a defined answer keeps it total).
pub(crate) open spec fn add_spec(a: Lu, b: Lu) -> int {
    if a.0 == i64::MAX || b.0 == i64::MAX { i64::MAX as int }
    else if a.0 == i64::MIN || b.0 == i64::MIN { i64::MIN as int }
    else { clamp_finite(value(a) + value(b)) }
}

/// The difference with infinities absorbing: `a − b` is `a + (−b)`.
pub(crate) open spec fn sub_spec(a: Lu, b: Lu) -> int {
    if a.0 == i64::MAX || b.0 == i64::MIN { i64::MAX as int }
    else if a.0 == i64::MIN || b.0 == i64::MAX { i64::MIN as int }
    else { clamp_finite(value(a) - value(b)) }
}

/// `n / d` rounded to the nearest integer, ties to even (`d > 0`).
pub(crate) open spec fn round_div(n: int, d: int) -> int
    recommends d > 0,
{
    let q = n / d;
    let r = n % d;
    if 2 * r < d { q } else if 2 * r > d { q + 1 } else if q % 2 == 0 { q } else { q + 1 }
}

/// Addition is associative and commutative: what sums need.
pub(crate) proof fn sums_regroup(a: int, b: int, c: int)
    ensures (a + b) + c == a + (b + c), a + b == b + a,
{
}

/// The sum of the lengths.
pub(crate) open spec fn sum(s: Seq<Lu>) -> int
    decreases s.len(),
{
    if s.len() == 0 { 0 } else { sum(s.drop_last()) + value(s.last()) }
}

/// The sum of the weights.
pub(crate) open spec fn weight(w: Seq<u32>) -> int
    decreases w.len(),
{
    if w.len() == 0 { 0 } else { weight(w.drop_last()) + w.last() as int }
}

/// The sum of the floors.
pub(crate) open spec fn floor_total(s: Seq<i64>) -> int
    decreases s.len(),
{
    if s.len() == 0 { 0 } else { floor_total(s.drop_last()) + s.last() as int }
}

proof fn sum_push(s: Seq<Lu>, x: Lu)
    ensures sum(s.push(x)) == sum(s) + value(x),
{
    assert(s.push(x).drop_last() =~= s);
}

proof fn weight_take(w: Seq<u32>, i: int)
    requires 0 <= i < w.len(),
    ensures weight(w.take(i + 1)) == weight(w.take(i)) + w[i] as int,
{
    assert(w.take(i + 1).drop_last() =~= w.take(i));
}

proof fn weight_bounds(w: Seq<u32>, i: int)
    requires 0 <= i <= w.len(),
    ensures 0 <= weight(w.take(i)) <= i * (u32::MAX as int),
    decreases i,
{
    if i > 0 {
        weight_bounds(w, i - 1);
        weight_take(w, i - 1);
    }
}

proof fn weight_monotone(w: Seq<u32>, i: int)
    requires 0 <= i <= w.len(),
    ensures weight(w.take(i)) <= weight(w),
    decreases w.len() - i,
{
    if i < w.len() {
        weight_take(w, i);
        weight_monotone(w, i + 1);
    } else {
        assert(w.take(i) =~= w);
    }
}

proof fn floor_total_push(s: Seq<i64>, x: i64)
    ensures floor_total(s.push(x)) == floor_total(s) + x as int,
{
    assert(s.push(x).drop_last() =~= s);
}

/// A run's total is its first element plus the rest's.
proof fn floor_total_front(s: Seq<i64>, j: int, n: int)
    requires 0 <= j < n <= s.len(),
    ensures floor_total(s.subrange(j, n)) == s[j] as int + floor_total(s.subrange(j + 1, n)),
    decreases n - j,
{
    if j + 1 == n {
        assert(s.subrange(j, n).drop_last() =~= Seq::<i64>::empty());
        assert(s.subrange(j + 1, n) =~= Seq::<i64>::empty());
    } else {
        floor_total_front(s, j, n - 1);
        assert(s.subrange(j, n).drop_last() =~= s.subrange(j, n - 1));
        assert(s.subrange(j + 1, n).drop_last() =~= s.subrange(j + 1, n - 1));
        assert(s.subrange(j, n).last() == s[n - 1]);
        assert(s.subrange(j + 1, n).last() == s[n - 1]);
    }
}

proof fn floor_total_nonneg(s: Seq<i64>)
    requires forall |m: int| 0 <= m < s.len() ==> s[m] >= 0,
    ensures floor_total(s) >= 0,
    decreases s.len(),
{
    if s.len() > 0 {
        floor_total_nonneg(s.drop_last());
    }
}

} // verus!

/// `x` within the finite range (short of the infinities).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures r as int == clamp_finite(x as int),
    no_unwind
))]
fn clamp_finite_i128(x: i128) -> i64 {
    if x > i64::MAX as i128 - 1 {
        i64::MAX - 1
    } else if x < -(i64::MAX as i128 - 1) {
        -(i64::MAX - 1)
    } else {
        x as i64
    }
}

/// `x` within the `i64` bounds.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures r as int == clamp(x as int),
    no_unwind
))]
fn clamp_i128(x: i128) -> i64 {
    if x > i64::MAX as i128 {
        i64::MAX
    } else if x < i64::MIN as i128 {
        i64::MIN
    } else {
        x as i64
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Lu {
    pub(crate) const ZERO: Lu = Lu(0);
    /// +∞: unbounded space, a Max that is not set.
    pub(crate) const INFINITY: Lu = Lu(i64::MAX);
    /// −∞.
    pub(crate) const NEG_INFINITY: Lu = Lu(i64::MIN);

    /// Whether it is +∞ or −∞.
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == is_inf(self), no_unwind))]
    pub(crate) fn is_infinite(self) -> bool {
        self.0 == i64::MAX || self.0 == i64::MIN
    }

    /// The sum, with infinities absorbing and finite results saturated
    /// short of them.
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures value(r) == add_spec(self, other),
        no_unwind
    ))]
    pub(crate) fn add(self, other: Lu) -> Lu {
        if self.0 == i64::MAX || other.0 == i64::MAX {
            Lu::INFINITY
        } else if self.0 == i64::MIN || other.0 == i64::MIN {
            Lu::NEG_INFINITY
        } else {
            Lu(clamp_finite_i128(self.0 as i128 + other.0 as i128))
        }
    }

    /// The difference, with infinities absorbing and finite results
    /// saturated short of them.
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures value(r) == sub_spec(self, other),
        no_unwind
    ))]
    pub(crate) fn sub(self, other: Lu) -> Lu {
        if self.0 == i64::MAX || other.0 == i64::MIN {
            Lu::INFINITY
        } else if self.0 == i64::MIN || other.0 == i64::MAX {
            Lu::NEG_INFINITY
        } else {
            Lu(clamp_finite_i128(self.0 as i128 - other.0 as i128))
        }
    }

    /// The larger.
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures value(r) == if value(self) >= value(other) { value(self) } else { value(other) },
        no_unwind
    ))]
    pub(crate) fn max(self, other: Lu) -> Lu {
        if self.0 >= other.0 { self } else { other }
    }

    /// The smaller.
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures value(r) == if value(self) <= value(other) { value(self) } else { value(other) },
        no_unwind
    ))]
    pub(crate) fn min(self, other: Lu) -> Lu {
        if self.0 <= other.0 { self } else { other }
    }

    /// `self · num / den`, rounded half to even and saturated short of the
    /// infinities: ratios, percentages, weights. An infinity times a
    /// positive ratio stays itself, times a negative one flips, times zero
    /// is zero.
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        requires 0 < den <= u32::MAX as i64, -(u32::MAX as int) <= num <= u32::MAX as int,
        ensures
            !is_inf(self) ==> value(r) == clamp_finite(round_div(value(self) * num, den as int)),
            is_inf(self) && num == 0 ==> value(r) == 0,
            is_inf(self) && num > 0 ==> r == self,
            is_inf(self) && num < 0 ==> is_inf(r) && r != self,
        no_unwind
    ))]
    pub(crate) fn scaled(self, num: i64, den: i64) -> Lu {
        if self.0 == i64::MAX || self.0 == i64::MIN {
            return if num == 0 { Lu::ZERO } else if num > 0 { self } else if self.0 == i64::MAX { Lu::NEG_INFINITY } else { Lu::INFINITY };
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(-0x8000_0000_0000_0000_0000_0000 <= (self.0 as int) * (num as int) <= 0x8000_0000_0000_0000_0000_0000) by (nonlinear_arith)
                requires i64::MIN <= self.0 <= i64::MAX, -0x1_0000_0000 <= num <= 0x1_0000_0000;
        }
        let product = self.0 as i128 * num as i128;
        Lu(clamp_finite_i128(round_div_i128(product, den as i128)))
    }

    /// One pixel.
    pub(crate) const ONE: Lu = Lu(PER_PX);
    /// Half a pixel.
    pub(crate) const HALF: Lu = Lu(PER_PX / 2);
    /// The largest finite length.
    pub(crate) const MAX: Lu = Lu(i64::MAX - 1);

    /// `n` whole pixels.
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures value(r) == n as int * PER_PX as int, no_unwind))]
    pub(crate) const fn px(n: i32) -> Lu {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(-0x8000_0000_0000 <= (n as int) * 65536 <= 0x8000_0000_0000) by (nonlinear_arith)
                requires -0x8000_0000 <= n <= 0x7fff_ffff;
        }
        Lu(n as i64 * PER_PX)
    }

    /// A count of whole pixels (as a count of items, lines or gaps).
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures value(r) == n as int * PER_PX as int, no_unwind))]
    pub(crate) const fn count(n: u32) -> Lu {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(0 <= (n as int) * 65536 <= 0x1_0000_0000_0000) by (nonlinear_arith)
                requires 0 <= n <= 0xffff_ffff;
        }
        Lu(n as i64 * PER_PX)
    }

    /// A count of whole pixels that may be past the finite range, where it
    /// saturates at [`Lu::MAX`].
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures n as int * PER_PX as int <= i64::MAX - 1 ==> value(r) == n as int * PER_PX as int,
            n as int * PER_PX as int > i64::MAX - 1 ==> r == Lu::MAX,
        no_unwind
    ))]
    pub(crate) const fn count_wide(n: u128) -> Lu {
        if n > ((i64::MAX - 1) / PER_PX) as u128 { Lu::MAX } else { Lu(n as i64 * PER_PX) }
    }

    /// The whole pixels at or below it (a count stored as a length, such as
    /// a grid line); the infinities give the `i64` extremes over `PER_PX`.
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r as int == value(self) / PER_PX as int, no_unwind))]
    pub(crate) const fn whole(self) -> i64 {
        self.0.div_euclid(PER_PX)
    }

    /// Whether it is neither infinity.
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == !is_inf(self), no_unwind))]
    pub(crate) const fn is_finite(self) -> bool {
        self.0 != i64::MAX && self.0 != i64::MIN
    }

    /// The magnitude (−∞ becomes +∞).
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures value(r) == if value(self) < 0 { if self.0 == i64::MIN { i64::MAX as int } else { -value(self) } } else { value(self) },
        no_unwind
    ))]
    pub(crate) const fn abs(self) -> Lu {
        if self.0 == i64::MIN { Lu::INFINITY } else if self.0 < 0 { Lu(-self.0) } else { self }
    }

    /// The fixed-point product `self · other / PER_PX`, rounded half to
    /// even and saturated short of the infinities. An infinity times a
    /// nonzero value is the infinity of the product's sign; times zero, zero.
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            !is_inf(self) && !is_inf(other) ==> value(r) == clamp_finite(round_div(value(self) * value(other), PER_PX as int)),
            (is_inf(self) || is_inf(other)) && (self.0 == 0 || other.0 == 0) ==> r.0 == 0,
            (is_inf(self) || is_inf(other)) && self.0 != 0 && other.0 != 0 ==> is_inf(r) && ((r.0 > 0) == ((self.0 > 0) == (other.0 > 0))),
        no_unwind
    ))]
    pub(crate) fn mul(self, other: Lu) -> Lu {
        if !self.is_finite() || !other.is_finite() {
            return if self.0 == 0 || other.0 == 0 { Lu::ZERO }
                else if (self.0 > 0) == (other.0 > 0) { Lu::INFINITY } else { Lu::NEG_INFINITY };
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(-0x4000_0000_0000_0000_0000_0000_0000_0000 <= (self.0 as int) * (other.0 as int) <= 0x4000_0000_0000_0000_0000_0000_0000_0000) by (nonlinear_arith)
                requires -0x7fff_ffff_ffff_ffff <= self.0 <= 0x7fff_ffff_ffff_ffff, -0x7fff_ffff_ffff_ffff <= other.0 <= 0x7fff_ffff_ffff_ffff;
        }
        let product = self.0 as i128 * other.0 as i128;
        Lu(clamp_finite_i128(round_div_i128(product, PER_PX as i128)))
    }

    /// The fixed-point quotient `self · PER_PX / other`, rounded half to
    /// even and saturated short of the infinities. A nonzero value over zero
    /// is the infinity of its sign, and zero over zero is zero. An infinity
    /// over a nonzero value is the infinity of the quotient's sign, and a
    /// finite value over an infinity is zero.
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            !is_inf(self) && !is_inf(other) && other.0 > 0 ==> value(r) == clamp_finite(round_div(value(self) * PER_PX as int, value(other))),
            !is_inf(self) && !is_inf(other) && other.0 < 0 ==> value(r) == clamp_finite(round_div(-value(self) * PER_PX as int, -value(other))),
            other.0 == 0 ==> (self.0 == 0 ==> r.0 == 0) && (self.0 > 0 ==> r == Lu::INFINITY) && (self.0 < 0 ==> r == Lu::NEG_INFINITY),
            !is_inf(self) && is_inf(other) ==> r.0 == 0,
        no_unwind
    ))]
    pub(crate) fn div(self, other: Lu) -> Lu {
        if other.0 == 0 {
            return if self.0 == 0 { Lu::ZERO } else if self.0 > 0 { Lu::INFINITY } else { Lu::NEG_INFINITY };
        }
        if !self.is_finite() {
            return if (self.0 > 0) == (other.0 > 0) { Lu::INFINITY } else { Lu::NEG_INFINITY };
        }
        if !other.is_finite() {
            return Lu::ZERO;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(-0x8000_0000_0000_0000_0000 <= (self.0 as int) * 65536 <= 0x8000_0000_0000_0000_0000) by (nonlinear_arith)
                requires -0x8000_0000_0000_0000 <= self.0 <= 0x7fff_ffff_ffff_ffff;
        }
        let (n, d) = if other.0 > 0 { (self.0 as i128 * PER_PX as i128, other.0 as i128) }
            else { (-(self.0 as i128) * PER_PX as i128, -(other.0 as i128)) };
        Lu(clamp_finite_i128(round_div_i128(n, d)))
    }

    /// The raw unit count as a word, for exact comparison and packing.
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == self.0 as u64, no_unwind))]
    pub(crate) const fn to_bits(self) -> u64 {
        self.0 as u64
    }

    /// The inverse of [`Lu::to_bits`].
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r.0 == word as i64, no_unwind))]
    pub(crate) const fn from_bits(word: u64) -> Lu {
        Lu(word as i64)
    }
}

#[cfg(not(verus_keep_ghost))]
impl core::ops::Add for Lu {
    type Output = Lu;
    #[inline(always)]
    fn add(self, other: Lu) -> Lu { Lu::add(self, other) }
}

#[cfg(not(verus_keep_ghost))]
impl core::ops::Sub for Lu {
    type Output = Lu;
    #[inline(always)]
    fn sub(self, other: Lu) -> Lu { Lu::sub(self, other) }
}

#[cfg(not(verus_keep_ghost))]
impl core::ops::Mul for Lu {
    type Output = Lu;
    #[inline(always)]
    fn mul(self, other: Lu) -> Lu { Lu::mul(self, other) }
}

#[cfg(not(verus_keep_ghost))]
impl core::ops::Div for Lu {
    type Output = Lu;
    #[inline(always)]
    fn div(self, other: Lu) -> Lu { Lu::div(self, other) }
}

#[cfg(not(verus_keep_ghost))]
impl core::ops::Neg for Lu {
    type Output = Lu;
    #[inline(always)]
    fn neg(self) -> Lu { Lu::ZERO.sub(self) }
}

/// Tests compare lengths with pixel literals.
#[cfg(all(test, not(verus_keep_ghost)))]
impl PartialEq<f32> for Lu {
    fn eq(&self, other: &f32) -> bool { *self == from_px(*other) }
}

#[cfg(all(test, not(verus_keep_ghost)))]
impl PartialOrd<f32> for Lu {
    fn partial_cmp(&self, other: &f32) -> Option<core::cmp::Ordering> { self.partial_cmp(&from_px(*other)) }
}

#[cfg(not(verus_keep_ghost))]
impl core::iter::Sum for Lu {
    fn sum<I: Iterator<Item = Lu>>(iter: I) -> Lu { iter.fold(Lu::ZERO, Lu::add) }
}

#[cfg(not(verus_keep_ghost))]
impl<'a> core::iter::Sum<&'a Lu> for Lu {
    fn sum<I: Iterator<Item = &'a Lu>>(iter: I) -> Lu { iter.fold(Lu::ZERO, |a, b| a.add(*b)) }
}

/// A length times an `f32` factor ([`scale`]).
#[cfg(not(verus_keep_ghost))]
impl core::ops::Mul<f32> for Lu {
    type Output = Lu;
    #[inline(always)]
    fn mul(self, factor: f32) -> Lu { scale(self, factor) }
}

/// An `f32` factor times a length ([`scale`]).
#[cfg(not(verus_keep_ghost))]
impl core::ops::Mul<Lu> for f32 {
    type Output = Lu;
    #[inline(always)]
    fn mul(self, value: Lu) -> Lu { scale(value, self) }
}

/// A length over an `f32` divisor ([`divide_by`]).
#[cfg(not(verus_keep_ghost))]
impl core::ops::Div<f32> for Lu {
    type Output = Lu;
    #[inline(always)]
    fn div(self, divisor: f32) -> Lu { divide_by(self, divisor) }
}

#[cfg(not(verus_keep_ghost))]
impl core::ops::AddAssign for Lu {
    #[inline(always)]
    fn add_assign(&mut self, other: Lu) { *self = Lu::add(*self, other); }
}

#[cfg(not(verus_keep_ghost))]
impl core::ops::SubAssign for Lu {
    #[inline(always)]
    fn sub_assign(&mut self, other: Lu) { *self = Lu::sub(*self, other); }
}

/// `n / d` rounded half to even (`0 < d < 2^63`, `|n| <= 2^126`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires 0 < d <= 0x7fff_ffff_ffff_ffff, -0x4000_0000_0000_0000_0000_0000_0000_0000 <= n <= 0x4000_0000_0000_0000_0000_0000_0000_0000,
    ensures r as int == round_div(n as int, d as int),
    no_unwind
))]
fn round_div_i128(n: i128, d: i128) -> i128 {
    // Euclidean quotient and remainder (0 <= r < d), as Verus's `/` and
    // `%` on `int`, from unsigned division of the magnitude.
    let m: u128 = if n >= 0 { n as u128 } else { (-n) as u128 };
    let du = d as u128;
    let q0 = m / du;
    let r0 = m % du;
    #[cfg(verus_keep_ghost)]
    proof! {
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod(m as int, du as int);
        vstd::arithmetic::div_mod::lemma_mod_bound(m as int, du as int);
        assert(q0 <= m) by (nonlinear_arith) requires m as int == du as int * q0 as int + r0 as int, du >= 1, r0 >= 0;
    }
    let (q, r): (i128, i128) = if n >= 0 {
        (q0 as i128, r0 as i128)
    } else if r0 == 0 {
        (-(q0 as i128), 0)
    } else {
        (-(q0 as i128) - 1, d - r0 as i128)
    };
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(q as int * d as int + r as int == n as int) by (nonlinear_arith)
            requires
                m as int == du as int * q0 as int + r0 as int,
                du as int == d as int,
                (n as int) >= 0 ==> (m as int) == (n as int) && (q as int) == (q0 as int) && (r as int) == (r0 as int),
                (n as int) < 0 && (r0 as int) == 0 ==> (m as int) == -(n as int) && (q as int) == -(q0 as int) && (r as int) == 0,
                (n as int) < 0 && (r0 as int) != 0 ==> (m as int) == -(n as int) && (q as int) == -(q0 as int) - 1 && (r as int) == (d as int) - (r0 as int);
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(n as int, d as int, q as int, r as int);
        assert(0 <= r < d);
    }
    if 2 * r < d {
        q
    } else if 2 * r > d {
        q + 1
    } else if q % 2 == 0 {
        q
    } else {
        q + 1
    }
}

/// Divide `budget` into shares by `weights`: each the floor of its weighted
/// part, then the remainder one unit at a time to the positive weights in
/// order (any left over to the last of them). With a positive budget and a
/// positive total weight, the shares are at least zero and sum to `budget`
/// exactly; otherwise all are zero.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(shares =>
    requires weights@.len() <= u32::MAX as int,
    ensures
        shares@.len() == weights@.len(),
        forall |i: int| 0 <= i < shares@.len() ==> value(#[trigger] shares@[i]) >= 0,
        value(budget) > 0 && weight(weights@) > 0 ==> sum(shares@) == value(budget),
    no_unwind
))]
pub(crate) fn split<M: crate::vec_memory::VecMemory>(budget: Lu, weights: &[u32]) -> Vec<Lu> {
    let n = weights.len();
    // The total weight, and the last positive weight.
    let mut total: u64 = 0;
    let mut last: usize = n;
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= n, n == weights@.len(), n <= u32::MAX as int,
            total as int == weight(weights@.take(i as int)),
            last <= n, last == n ==> weight(weights@.take(i as int)) == 0,
            last < n ==> last < i && weights@[last as int] > 0,
        decreases n - i
    ))]
    while i < n {
        #[cfg(verus_keep_ghost)]
        proof! {
            weight_take(weights@, i as int);
            weight_bounds(weights@, i as int + 1);
            assert((i as int + 1) * (u32::MAX as int) <= (u32::MAX as int) * (u32::MAX as int)) by (nonlinear_arith)
                requires i < u32::MAX;
        }
        total = total + weights[i] as u64;
        if weights[i] > 0 {
            last = i;
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(weights@.take(n as int) =~= weights@); }
    let mut shares: Vec<Lu> = M::empty();
    if budget.0 <= 0 || total == 0 {
        let mut k = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant k <= n, n == weights@.len(), shares@.len() == k,
                forall |j: int| 0 <= j < shares@.len() ==> value(#[trigger] shares@[j]) >= 0,
            decreases n - k
        ))]
        while k < n {
            M::append(&mut shares, Lu::ZERO);
            k += 1;
        }
        return shares;
    }
    // A positive total has a last positive weight.
    #[cfg(verus_keep_ghost)]
    proof! { assert(last < n); }
    // The floors, in one pass; their total never exceeds the budget.
    let b = budget.0 as i128;
    let t = total as i128;
    let mut given: i128 = 0;
    let mut floors: Vec<i64> = M::empty();
    let mut k = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant k <= n, n == weights@.len(), floors@.len() == k, last < n,
            0 < b <= i64::MAX, t as int == weight(weights@), t > 0,
            0 <= given <= b, (given as int) * (t as int) <= (b as int) * weight(weights@.take(k as int)),
            given as int == floor_total(floors@),
            forall |j: int| 0 <= j < k ==> 0 <= #[trigger] floors@[j] <= b,
        decreases n - k
    ))]
    while k < n {
        let w = weights[k] as i128;
        #[cfg(verus_keep_ghost)]
        proof! {
            weight_take(weights@, k as int);
            weight_monotone(weights@, k as int + 1);
            weight_bounds(weights@, k as int);
            assert(w as int <= t as int);
            assert(0 <= (b as int) * (w as int) <= 0x8000_0000_0000_0000_0000_0000) by (nonlinear_arith)
                requires 0 < b <= i64::MAX, 0 <= w <= u32::MAX;
        }
        let f = b * w / t;
        #[cfg(verus_keep_ghost)]
        proof! {
            vstd::arithmetic::div_mod::lemma_fundamental_div_mod((b * w) as int, t as int);
            vstd::arithmetic::div_mod::lemma_mod_bound((b * w) as int, t as int);
            assert(0 <= f && (f as int) * (t as int) <= (b as int) * (w as int)) by (nonlinear_arith)
                requires (b * w) as int == (t as int) * (f as int) + ((b * w) as int) % (t as int),
                    0 <= ((b * w) as int) % (t as int) < t, (b * w) as int == (b as int) * (w as int),
                    (b as int) * (w as int) >= 0, t > 0;
            assert(f <= b) by (nonlinear_arith)
                requires (f as int) * (t as int) <= (b as int) * (w as int), w as int <= t as int, b > 0, t > 0, f >= 0;
            assert(((given as int) + (f as int)) * (t as int) <= (b as int) * weight(weights@.take(k as int + 1))) by (nonlinear_arith)
                requires (given as int) * (t as int) <= (b as int) * weight(weights@.take(k as int)),
                    (f as int) * (t as int) <= (b as int) * (w as int),
                    weight(weights@.take(k as int + 1)) == weight(weights@.take(k as int)) + w as int;
            assert((given as int) + (f as int) <= b as int) by (nonlinear_arith)
                requires ((given as int) + (f as int)) * (t as int) <= (b as int) * weight(weights@.take(k as int + 1)),
                    weight(weights@.take(k as int + 1)) <= t as int, b > 0, t > 0;
            floor_total_push(floors@, f as i64);
        }
        given = given + f;
        M::append(&mut floors, f as i64);
        k += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(weights@.take(n as int) =~= weights@);
        assert(floors@.subrange(0, n as int) =~= floors@);
    }
    // The remainder, a unit at a time; what is left, to the last positive
    // weight.
    let mut left = b - given;
    let mut j = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant j <= n, n == weights@.len(), floors@.len() == n, shares@.len() == j,
            last < n, 0 <= left <= b, 0 < b <= i64::MAX,
            j > last ==> left == 0,
            sum(shares@) >= 0,
            sum(shares@) + left + floor_total(floors@.subrange(j as int, n as int)) == b,
            forall |m: int| 0 <= m < n ==> 0 <= #[trigger] floors@[m] <= b,
            forall |m: int| 0 <= m < shares@.len() ==> value(#[trigger] shares@[m]) >= 0,
        decreases n - j
    ))]
    while j < n {
        let mut extra: i128 = 0;
        if weights[j] > 0 && left > 0 {
            extra = 1;
        }
        if j == last {
            extra = left;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            floor_total_front(floors@, j as int, n as int);
            assert forall |m: int| 0 <= m < floors@.subrange(j as int + 1, n as int).len()
                implies #[trigger] floors@.subrange(j as int + 1, n as int)[m] >= 0 by {
                assert(floors@.subrange(j as int + 1, n as int)[m] == floors@[j as int + 1 + m]);
            }
            floor_total_nonneg(floors@.subrange(j as int + 1, n as int));
        }
        let share = floors[j] as i128 + extra;
        left = left - extra;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(0 <= share <= b);
            sum_push(shares@, Lu(share as i64));
        }
        M::append(&mut shares, Lu(share as i64));
        j += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(floors@.subrange(n as int, n as int) =~= Seq::<i64>::empty());
    }
    shares
}

#[cfg(verus_keep_ghost)]
verus! {
/// A declared `f32` length in units: rounded half to even (trusted, at the
/// engine's edge; native tests check it).
pub(crate) uninterp spec fn of_px(px: f32) -> Lu;
/// A length times a declared `f32` factor (a fraction, ratio or weight),
/// rounded to the nearest unit (trusted, see `scale`).
pub(crate) uninterp spec fn scaled_by(value: Lu, factor: f32) -> Lu;
}

/// From `f32` pixels at the engine's edge, rounding half to even;
/// saturated, and zero for NaN.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(external_body))]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == of_px(px), no_unwind))]
#[cfg_attr(verus_keep_ghost, verifier::when_used_as_spec(of_px))]
pub(crate) fn from_px(px: f32) -> Lu {
    from_f64(px as f64)
}

#[cfg(verus_keep_ghost)]
verus! {
/// A declared `f32`'s bit pattern (trusted: Rust's `f32::to_bits`).
pub(crate) uninterp spec fn f32_word(value: f32) -> u32;
/// The `f32` with a bit pattern.
pub(crate) uninterp spec fn f32_decode(word: u32) -> f32;

/// `f32::to_bits` and `f32::from_bits` are inverse on every value.
pub(crate) proof fn f32_word_roundtrip(value: f32)
    ensures f32_decode(f32_word(value)) == value,
{
    admit();
}

/// Declarations with the same bits are the same value.
pub(crate) proof fn same_f32_word(left: f32, right: f32)
    requires f32_word(left) == f32_word(right),
    ensures left == right,
{
    f32_word_roundtrip(left);
    f32_word_roundtrip(right);
}
}

/// A declared `f32`'s bit pattern, for exact comparison of declarations.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(external_body))]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == f32_word(value), no_unwind))]
#[cfg_attr(verus_keep_ghost, verifier::when_used_as_spec(f32_word))]
pub(crate) fn f32_bits(value: f32) -> u32 {
    value.to_bits()
}

/// A pair of declared `f32` lengths (a node's two paddings or margins on
/// an axis) in units.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == px_pair(pair), no_unwind))]
pub(crate) fn px_pair(pair: [f32; 2]) -> [Lu; 2] {
    [from_px(pair[0]), from_px(pair[1])]
}

/// From `f32` pixels, rounded up to the unit: where a length must hold
/// what the `f32` holds (a footprint, a containing extent).
#[cfg(not(verus_keep_ghost))]
pub(crate) fn from_px_up(px: f32) -> Lu {
    let units = from_px(px);
    if units.is_finite() && to_px(units) < px as f64 { Lu(units.0 + 1) } else { units }
}

/// From `f32` pixels, rounded down to the unit: where a length must stay
/// within what the `f32` allows (a region, a fitting box).
#[cfg(not(verus_keep_ghost))]
pub(crate) fn from_px_down(px: f32) -> Lu {
    let units = from_px(px);
    if units.is_finite() && to_px(units) > px as f64 { Lu(units.0 - 1) } else { units }
}

/// From `f64` pixels: rounded half to even, NaN to zero, and values past
/// the `i64` range (the infinities included) to the infinities.
#[cfg_attr(verus_keep_ghost, verus_verify(external_body))]
pub(crate) fn from_f64(px: f64) -> Lu {
    round_units(px * PER_PX as f64)
}

/// A count of units given as `f64`: rounded half to even, NaN to zero, and
/// values past the `i64` range to the infinities.
#[cfg_attr(verus_keep_ghost, verus_verify(external_body))]
fn round_units(scaled: f64) -> Lu {
    if scaled.is_nan() {
        return Lu::ZERO;
    }
    // Below 2^51, adding and taking away 1.5·2^52 rounds to the nearest
    // integer, ties to even (as `rint`).
    const MAGIC: f64 = 6_755_399_441_055_744.0;
    let rounded = if scaled.abs() < 2_251_799_813_685_248.0 { (scaled + MAGIC) - MAGIC } else { scaled };
    if rounded >= i64::MAX as f64 { Lu(i64::MAX) } else if rounded <= i64::MIN as f64 { Lu(i64::MIN) } else { Lu(rounded as i64) }
}

/// A length times a declared `f32` factor (a fraction, ratio or weight),
/// rounded to the nearest unit. Exact to the unit while the length is below
/// 2^29 units (8192 px); beyond, within one part in 2^53. An infinity times
/// a nonzero factor is the infinity of the product's sign; times zero or
/// NaN, zero.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(external_body))]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == scaled_by(value, factor), no_unwind))]
#[cfg_attr(verus_keep_ghost, verifier::when_used_as_spec(scaled_by))]
pub(crate) fn scale(value: Lu, factor: f32) -> Lu {
    if !value.is_finite() {
        return if factor == 0.0 || factor.is_nan() { Lu::ZERO }
            else if (value.0 > 0) == (factor > 0.0) { Lu::INFINITY } else { Lu::NEG_INFINITY };
    }
    let product = round_units(value.0 as f64 * factor as f64);
    if product.is_finite() || !factor.is_finite() { product } else if product.0 > 0 { Lu::MAX } else { Lu(-Lu::MAX.0) }
}

/// A length over a declared `f32` divisor (a sum of weights), rounded to
/// the nearest unit. Over zero: the infinity of the length's sign, or zero.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(external_body))]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == divided_by(value, divisor), no_unwind))]
#[cfg_attr(verus_keep_ghost, verifier::when_used_as_spec(divided_by))]
pub(crate) fn divide_by(value: Lu, divisor: f32) -> Lu {
    if divisor == 0.0 || divisor.is_nan() {
        // IEEE: the zero's sign counts.
        return if divisor.is_nan() || value.0 == 0 { Lu::ZERO }
            else if (value.0 > 0) == divisor.is_sign_positive() { Lu::INFINITY } else { Lu::NEG_INFINITY };
    }
    if !value.is_finite() {
        return if (value.0 > 0) == (divisor > 0.0) { Lu::INFINITY } else { Lu::NEG_INFINITY };
    }
    let quotient = round_units(value.0 as f64 / divisor as f64);
    if quotient.is_finite() || !divisor.is_finite() { quotient } else if quotient.0 > 0 { Lu::MAX } else { Lu(-Lu::MAX.0) }
}

#[cfg(verus_keep_ghost)]
verus! {
/// A length over a declared `f32` divisor (trusted, see `divide_by`).
pub(crate) uninterp spec fn divided_by(value: Lu, divisor: f32) -> Lu;
}

/// To pixels at the engine's edge, exact below 2^53 units; the infinities
/// to the float infinities.
#[cfg(not(verus_keep_ghost))]
pub(crate) fn to_px(l: Lu) -> f64 {
    if l.0 == i64::MAX { f64::INFINITY } else if l.0 == i64::MIN { f64::NEG_INFINITY } else { l.0 as f64 / PER_PX as f64 }
}

/// To `f32` pixels at the engine's edge (the API's published values).
#[cfg(not(verus_keep_ghost))]
pub(crate) fn to_f32(l: Lu) -> f32 {
    to_px(l) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vec_memory::RustVec;

    fn px(p: f64) -> Lu {
        from_px(p as f32)
    }

    #[test]
    fn splits_sum_to_the_budget() {
        for budget in [0i64, 1, 7, 64, 1000, 12_345, i64::MAX] {
            for weights in [&[1u32, 1, 1][..], &[1, 2, 3], &[0, 5, 0, 7], &[3], &[u32::MAX, u32::MAX, 1]] {
                let shares = split::<RustVec>(Lu(budget), weights);
                let sum: i128 = shares.iter().map(|s| s.0 as i128).sum();
                assert_eq!(sum, budget as i128, "{budget} {weights:?} {shares:?}");
                assert!(shares.iter().all(|s| s.0 >= 0));
            }
        }
    }

    #[test]
    fn ratios_round_half_to_even() {
        // In pixels, so a change of scale changes no assertion.
        let unit = 1.0 / PER_PX as f64;
        assert_eq!(to_px(Lu(3).scaled(1, 2)), 2.0 * unit);
        assert_eq!(to_px(Lu(5).scaled(1, 2)), 2.0 * unit);
        assert_eq!(to_px(Lu(-3).scaled(1, 2)), -2.0 * unit);
        assert_eq!(to_px(px(30.0).scaled(1, 3)), 10.0);
        // Infinities absorb; finite results saturate short of them.
        assert_eq!(Lu::INFINITY.sub(px(10.0)), Lu::INFINITY);
        assert_eq!(Lu::INFINITY.add(px(-10.0)), Lu::INFINITY);
        assert_eq!(Lu(i64::MAX - 1).add(Lu(5)), Lu(i64::MAX - 1));
        assert!(!Lu(i64::MAX - 1).add(Lu(5)).is_infinite());
        assert_eq!(Lu::ZERO.sub(Lu::INFINITY), Lu::NEG_INFINITY);
        assert_eq!(Lu::INFINITY.scaled(1, 2), Lu::INFINITY);
        assert_eq!(Lu::INFINITY.scaled(0, 2), Lu::ZERO);
    }

    #[test]
    fn pixels_round_trip() {
        assert_eq!(to_px(px(12.5)), 12.5);
        assert_eq!(to_px(px(-3.25)), -3.25);
        assert_eq!(px(1e30), Lu(i64::MAX));
        assert_eq!(px(f64::NAN), Lu::ZERO);
    }
}
