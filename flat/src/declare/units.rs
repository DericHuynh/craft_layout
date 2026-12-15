//! Layout units: lengths as signed 64-bit counts of `1/PER_PX` px, the
//! units of craft_flat's [`Len`](crate::Len).
//!
//! Every length in the engine and its API is a `Lu`, and every factor (a
//! fraction, ratio, weight, flex factor, scale or angle) a [`Factor`], 16
//! fractional bits in an `i64`: the types and their arithmetic. A length meets a factor
//! only through typed products (`Lu::scale`, `Lu::unscale`, `Lu::ratio_to`,
//! `Factor::weigh`), each rounding once.
//!
//! The scale is one constant, `PER_PX` = 2^16 (48.16 fixed point: ±1.4·10^14
//! px, 1/65536 px precision). Nothing else names it: conversions go through
//! `from_px` and `to_px`, ratios through `scaled`, so changing the scale changes no other code.
//!
//! - Addition and subtraction saturate at the `i64` bounds (`clamp`),
//!   which layout never reaches: sums of in-range lengths stay exact and
//!   associative.
//! - `scaled` multiplies by a ratio, rounding half to even, in `i128`.
//! - `from_px` (rounding half to even) and `to_px` are the only conversions
//!   to and from floats, at the engine's edge. `to_px` gives `f64`, exact for every unit count below 2^53
//!   (2^37 px).

/// Units per CSS pixel: the one place the scale is named. 2^16 (48.16
/// fixed point): 16 bits of sub-pixel precision, conversions by shifts.
pub const PER_PX: i64 = 65536;

/// A layout length: a whole number of 1/65536 px in an `i64` (48.16 fixed
/// point). Sums are exact; products and quotients round half to even.
/// [`Lu::INFINITY`] stands for unbounded space and absorbs sums.
///
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Lu(pub(crate) i64);

/// `x` within the finite range (short of the infinities).
fn clamp_finite_i128(x: i128) -> i64 {
    if x > i64::MAX as i128 - 1 {
        i64::MAX - 1
    } else if x < -(i64::MAX as i128 - 1) {
        -(i64::MAX - 1)
    } else {
        x as i64
    }
}

impl Lu {
    pub const ZERO: Lu = Lu(0);
    /// +∞: unbounded space, a Max that is not set.
    pub const INFINITY: Lu = Lu(i64::MAX);
    /// −∞.
    pub const NEG_INFINITY: Lu = Lu(i64::MIN);

    /// Whether it is +∞ or −∞.
    #[inline(always)]
    pub fn is_infinite(self) -> bool {
        self.0 == i64::MAX || self.0 == i64::MIN
    }

    /// The sum, with infinities absorbing and finite results saturated
    /// short of them.
    #[inline(always)]
    pub fn add(self, other: Lu) -> Lu {
        // Both below 2^62 units: finite, and the sum is too.
        if -0x4000_0000_0000_0000 < self.0 && self.0 < 0x4000_0000_0000_0000
            && -0x4000_0000_0000_0000 < other.0 && other.0 < 0x4000_0000_0000_0000
        {
            return Lu(self.0 + other.0);
        }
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
    #[inline(always)]
    pub fn sub(self, other: Lu) -> Lu {
        // Both below 2^62 units: finite, and the difference is too.
        if -0x4000_0000_0000_0000 < self.0 && self.0 < 0x4000_0000_0000_0000
            && -0x4000_0000_0000_0000 < other.0 && other.0 < 0x4000_0000_0000_0000
        {
            return Lu(self.0 - other.0);
        }
        if self.0 == i64::MAX || other.0 == i64::MIN {
            Lu::INFINITY
        } else if self.0 == i64::MIN || other.0 == i64::MAX {
            Lu::NEG_INFINITY
        } else {
            Lu(clamp_finite_i128(self.0 as i128 - other.0 as i128))
        }
    }

    /// The larger.
    #[inline(always)]
    pub fn max(self, other: Lu) -> Lu {
        if self.0 >= other.0 { self } else { other }
    }

    /// The smaller.
    #[inline(always)]
    pub fn min(self, other: Lu) -> Lu {
        if self.0 <= other.0 { self } else { other }
    }

    /// Units per pixel.
    pub const PER_PX: i64 = PER_PX;

    /// A length of `units` units (1/65536 px each).
    pub const fn from_units(units: i64) -> Lu {
        Lu(units)
    }

    /// The length in units (1/65536 px each).
    pub const fn units(self) -> i64 {
        self.0
    }

    /// One pixel.
    pub const ONE: Lu = Lu(PER_PX);
    /// Half a pixel.
    pub const HALF: Lu = Lu(PER_PX / 2);
    /// Two pixels (the divisor that finds a centre).
    pub const TWO: Lu = Lu(2 * PER_PX);
    /// The largest finite length.
    pub const MAX: Lu = Lu(i64::MAX - 1);

    /// `n` whole pixels.
    pub const fn px(n: i32) -> Lu {
        Lu(n as i64 * PER_PX)
    }

    /// Whether it is neither infinity.
    pub const fn is_finite(self) -> bool {
        self.0 != i64::MAX && self.0 != i64::MIN
    }

    /// The magnitude (−∞ becomes +∞).
    pub const fn abs(self) -> Lu {
        if self.0 == i64::MIN { Lu::INFINITY } else if self.0 < 0 { Lu(-self.0) } else { self }
    }

    /// The fixed-point product `self · other / PER_PX`, rounded half to
    /// even and saturated short of the infinities. An infinity times a
    /// nonzero value is the infinity of the product's sign; times zero, zero.
    #[inline(always)]
    pub fn mul(self, other: Lu) -> Lu {
        Lu(mul_units(self.0, other.0, PER_PX))
    }

    /// The fixed-point quotient `self · PER_PX / other`, rounded half to
    /// even and saturated short of the infinities. A nonzero value over zero
    /// is the infinity of its sign, and zero over zero is zero. An infinity
    /// over a nonzero value is the infinity of the quotient's sign, and a
    /// finite value over an infinity is zero.
    #[inline(always)]
    pub fn div(self, other: Lu) -> Lu {
        Lu(div_units(self.0, PER_PX, other.0))
    }

}

impl core::ops::Add for Lu {
    type Output = Lu;
    #[inline(always)]
    fn add(self, other: Lu) -> Lu { Lu::add(self, other) }
}

impl core::ops::Sub for Lu {
    type Output = Lu;
    #[inline(always)]
    fn sub(self, other: Lu) -> Lu { Lu::sub(self, other) }
}

impl core::ops::Mul for Lu {
    type Output = Lu;
    #[inline(always)]
    fn mul(self, other: Lu) -> Lu { Lu::mul(self, other) }
}

impl core::ops::Div for Lu {
    type Output = Lu;
    #[inline(always)]
    fn div(self, other: Lu) -> Lu { Lu::div(self, other) }
}

impl core::ops::Neg for Lu {
    type Output = Lu;
    #[inline(always)]
    fn neg(self) -> Lu { Lu::ZERO.sub(self) }
}

impl core::iter::Sum for Lu {
    fn sum<I: Iterator<Item = Lu>>(iter: I) -> Lu { iter.fold(Lu::ZERO, Lu::add) }
}

impl<'a> core::iter::Sum<&'a Lu> for Lu {
    fn sum<I: Iterator<Item = &'a Lu>>(iter: I) -> Lu { iter.fold(Lu::ZERO, |a, b| a.add(*b)) }
}

impl core::ops::AddAssign for Lu {
    #[inline(always)]
    fn add_assign(&mut self, other: Lu) { *self = Lu::add(*self, other); }
}

/// The length in pixels, in the fewest decimal digits that read back as
/// the same length (at most five: a unit is 2⁻¹⁶ px); the infinities as
/// `inf` and `-inf`.
impl core::fmt::Display for Lu {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if self.0 == i64::MAX { return f.write_str("inf"); }
        if self.0 == i64::MIN { return f.write_str("-inf"); }
        let per = PER_PX as i128;
        let units = self.0 as i128;
        let (sign, magnitude) = if units < 0 { ("-", -units) } else { ("", units) };
        // `digits` decimal places, rounded to nearest (ties away from zero).
        let rounded = |digits: u32| (magnitude * 10i128.pow(digits) * 2 + per) / (per * 2);
        let mut digits = 0;
        while digits < 5 {
            let scale = 10i128.pow(digits);
            let r = rounded(digits);
            // Reading `r / 10^digits` back rounds half to even.
            let back = (r * per * 2 + scale) / (scale * 2);
            if back == magnitude { break; }
            digits += 1;
        }
        let r = rounded(digits);
        if r == 0 { return f.write_str("0"); }
        let scale = 10i128.pow(digits);
        if digits == 0 { return write!(f, "{sign}{r}"); }
        let frac = r % scale;
        if frac == 0 { return write!(f, "{sign}{}", r / scale); }
        write!(f, "{sign}{}.{:0width$}", r / scale, frac, width = digits as usize)
    }
}

impl core::ops::SubAssign for Lu {
    #[inline(always)]
    fn sub_assign(&mut self, other: Lu) { *self = Lu::sub(*self, other); }
}

/// `n / d` rounded half to even (`0 < d < 2^63`, `|n| <= 2^126`).
fn round_div_i128(n: i128, d: i128) -> i128 {
    // Euclidean quotient and remainder (0 <= r < d), as Verus's `/` and
    // `%` on `int`, from unsigned division of the magnitude.
    let m: u128 = if n >= 0 { n as u128 } else { (-n) as u128 };
    let du = d as u128;
    let q0 = m / du;
    let r0 = m % du;
    let (q, r): (i128, i128) = if n >= 0 {
        (q0 as i128, r0 as i128)
    } else if r0 == 0 {
        (-(q0 as i128), 0)
    } else {
        (-(q0 as i128) - 1, d - r0 as i128)
    };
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

/// `n / d` rounded half to even (`0 < d < 2^63`, `|n| <= 2^62`): the
/// `i64` form of `round_div_i128`, which the arithmetic takes when its
/// operands are small enough (all of layout's lengths are). With a constant
/// `d` (`PER_PX`) the division compiles to shifts.
#[inline(always)]
const fn round_div_i64(n: i64, d: i64) -> i64 {
    let m: u64 = if n >= 0 { n as u64 } else { (-n) as u64 };
    let du = d as u64;
    let q0 = m / du;
    let r0 = m % du;
    let (q, r): (i64, i64) = if n >= 0 {
        (q0 as i64, r0 as i64)
    } else if r0 == 0 {
        (-(q0 as i64), 0)
    } else {
        (-(q0 as i64) - 1, d - r0 as i64)
    };
    // `2r` against `d` without doubling: `r < d`, so `d - r` is positive.
    let rest = d - r;
    if r < rest {
        q
    } else if r > rest {
        q + 1
    } else if q % 2 == 0 {
        q
    } else {
        q + 1
    }
}

/// Units per whole factor: factors keep 16 fractional bits.
pub const PER_ONE: i64 = 65536;

/// A factor: a fraction, an aspect ratio, a weight, a flex factor, a
/// percentage over 100. A whole number of 1/65536 in an `i64` (16 fractional
/// bits, as Chrome's `LayoutUnit` keeps lengths at 1/64 px but its factors
/// as floats): lengths times factors round once, and sums of many weights
/// stay exact. [`Factor::INFINITY`] stands for an unbounded ratio.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Factor(pub(crate) i64);

/// [`product_units`]: `a · b / d`, rounded half to even and saturated short
/// of the infinities. Operands below 2^31 units multiply in `i64`.
#[inline(always)]
fn mul_units(a: i64, b: i64, d: i64) -> i64 {
    if a == i64::MAX || a == i64::MIN || b == i64::MAX || b == i64::MIN {
        return if a == 0 || b == 0 { 0 } else if (a > 0) == (b > 0) { i64::MAX } else { i64::MIN };
    }
    if -0x8000_0000 < a && a < 0x8000_0000 && -0x8000_0000 < b && b < 0x8000_0000 {
        let product = a * b;
        let r = round_div_i64(product, d);
        return r;
    }
    let product = a as i128 * b as i128;
    clamp_finite_i128(round_div_i128(product, d as i128))
}

/// [`quotient_units`]: `a · s / b`, rounded half to even and saturated
/// short of the infinities. A dividend small enough multiplies in `i64`.
#[inline(always)]
fn div_units(a: i64, s: i64, b: i64) -> i64 {
    if b == 0 {
        return if a == 0 { 0 } else if a > 0 { i64::MAX } else { i64::MIN };
    }
    if a == i64::MAX || a == i64::MIN {
        return if (a > 0) == (b > 0) { i64::MAX } else { i64::MIN };
    }
    if b == i64::MAX || b == i64::MIN {
        return 0;
    }
    // |a · s| below 2^62: in `i64`.
    if -0x4000_0000 < a && a < 0x4000_0000 {
        let (n, d) = if b > 0 { (a * s, b) } else { (-(a * s), -b) };
        let r = round_div_i64(n, d);
        return r;
    }
    let (n, d) = if b > 0 { (a as i128 * s as i128, b as i128) } else { (-(a as i128) * s as i128, -(b as i128)) };
    clamp_finite_i128(round_div_i128(n, d))
}

impl Factor {
    pub const ZERO: Factor = Factor(0);
    /// One: the whole.
    pub const ONE: Factor = Factor(PER_ONE);
    /// One half.
    pub const HALF: Factor = Factor(PER_ONE / 2);
    /// An unbounded factor (a ratio over zero).
    pub const INFINITY: Factor = Factor(i64::MAX);
    /// Units per whole factor.
    pub const PER_ONE: i64 = PER_ONE;

    /// A factor of `units` units (1/65536 each).
    pub const fn from_units(units: i64) -> Factor {
        Factor(units)
    }

    /// The factor in units (1/65536 each).
    pub const fn units(self) -> i64 {
        self.0
    }

    /// The whole number `n`.
    pub const fn whole(n: i32) -> Factor {
        Factor(n as i64 * PER_ONE)
    }

    /// The count `n` as a whole factor.
    pub const fn count(n: u32) -> Factor {
        Factor(n as i64 * PER_ONE)
    }

    /// The ratio `num / den` (`den > 0`), rounded half to even.
    pub const fn ratio(num: i32, den: i32) -> Factor {
        Factor(round_div_i64(num as i64 * PER_ONE, den as i64))
    }

    /// Whether it is neither infinity.
    #[inline(always)]
    pub const fn is_finite(self) -> bool {
        self.0 != i64::MAX && self.0 != i64::MIN
    }

    /// The sum, with infinities absorbing and finite results saturated
    /// short of them.
    #[inline(always)]
    pub fn add(self, other: Factor) -> Factor {
        Factor(Lu(self.0).add(Lu(other.0)).0)
    }

    /// The difference, with infinities absorbing and finite results
    /// saturated short of them.
    #[inline(always)]
    pub fn sub(self, other: Factor) -> Factor {
        Factor(Lu(self.0).sub(Lu(other.0)).0)
    }

    /// The larger.
    #[inline(always)]
    pub fn max(self, other: Factor) -> Factor {
        if self.0 >= other.0 { self } else { other }
    }

    /// The smaller.
    #[inline(always)]
    pub fn min(self, other: Factor) -> Factor {
        if self.0 <= other.0 { self } else { other }
    }

    /// The magnitude (−∞ becomes +∞).
    pub const fn abs(self) -> Factor {
        if self.0 == i64::MIN { Factor::INFINITY } else if self.0 < 0 { Factor(-self.0) } else { self }
    }

    /// The factor times a length, as a factor: `self · length` in pixels
    /// (a flex item's scaled shrink factor: its shrink factor times its
    /// basis).
    #[inline(always)]
    pub fn weigh(self, length: Lu) -> Factor {
        Factor(mul_units(self.0, length.0, PER_PX))
    }

    /// The product of two factors.
    #[inline(always)]
    pub fn mul(self, other: Factor) -> Factor {
        Factor(mul_units(self.0, other.0, PER_ONE))
    }

}

impl Lu {
    /// The length times a factor, rounded half to even.
    #[inline(always)]
    pub fn scale(self, factor: Factor) -> Lu {
        Lu(mul_units(self.0, factor.0, PER_ONE))
    }

    /// The length over a factor, rounded half to even.
    #[inline(always)]
    pub fn unscale(self, factor: Factor) -> Lu {
        Lu(div_units(self.0, PER_ONE, factor.0))
    }

    /// The ratio of two lengths, as a factor, rounded half to even.
    #[inline(always)]
    pub fn ratio_to(self, other: Lu) -> Factor {
        Factor(div_units(self.0, PER_ONE, other.0))
    }
}

impl Factor {
    /// The nearest factor to `x` (ties to even); NaN gives zero and values
    /// past the range give the infinities.
    pub const fn from_f64(x: f64) -> Factor {
        Factor(round_units(x * PER_ONE as f64).0)
    }

    /// The factor as `f64`: exact below 2^53 units.
    pub fn to_f64(self) -> f64 {
        match self.0 {
            i64::MAX => f64::INFINITY,
            i64::MIN => f64::NEG_INFINITY,
            units => units as f64 / PER_ONE as f64,
        }
    }
}

/// A factor written as a number (`"0.5"`, `"2"`, `"inf"`).
impl core::str::FromStr for Factor {
    type Err = core::num::ParseFloatError;

    fn from_str(text: &str) -> Result<Factor, Self::Err> {
        text.parse::<f64>().map(Factor::from_f64)
    }
}

impl core::fmt::Display for Factor {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}", self.to_f64())
    }
}

impl core::ops::Add for Factor {
    type Output = Factor;
    #[inline(always)]
    fn add(self, other: Factor) -> Factor { Factor::add(self, other) }
}

impl core::ops::Sub for Factor {
    type Output = Factor;
    #[inline(always)]
    fn sub(self, other: Factor) -> Factor { Factor::sub(self, other) }
}

impl core::ops::Mul<Factor> for Lu {
    type Output = Lu;
    #[inline(always)]
    fn mul(self, factor: Factor) -> Lu { Lu::scale(self, factor) }
}

impl core::ops::Mul<Lu> for Factor {
    type Output = Lu;
    #[inline(always)]
    fn mul(self, length: Lu) -> Lu { Lu::scale(length, self) }
}

impl core::ops::Neg for Factor {
    type Output = Factor;
    #[inline(always)]
    fn neg(self) -> Factor { Factor::ZERO.sub(self) }
}

impl core::ops::Div<Factor> for Lu {
    type Output = Lu;
    #[inline(always)]
    fn div(self, factor: Factor) -> Lu { Lu::unscale(self, factor) }
}

impl core::iter::Sum for Factor {
    fn sum<I: Iterator<Item = Factor>>(iter: I) -> Factor { iter.fold(Factor::ZERO, Factor::add) }
}

impl core::ops::AddAssign for Factor {
    #[inline(always)]
    fn add_assign(&mut self, other: Factor) { *self = Factor::add(*self, other); }
}

// Pixels as `f64`, for literals and for hosts that measure in floats: the
// engine itself never computes in floats.

impl Lu {
    /// The nearest length to `px` pixels (ties to even); NaN gives zero
    /// and values past the range give the infinities.
    pub const fn from_px(px: f64) -> Lu {
        round_units(px * PER_PX as f64)
    }

    /// The length in pixels: exact below 2^53 units, the infinities as
    /// the float infinities.
    pub fn to_px(self) -> f64 {
        match self.0 {
            i64::MAX => f64::INFINITY,
            i64::MIN => f64::NEG_INFINITY,
            units => units as f64 / PER_PX as f64,
        }
    }
}

/// Pixels written as a number (`"12.5"`, `"-3"`, `"1e3"`, `"inf"`), at the
/// nearest unit.
impl core::str::FromStr for Lu {
    type Err = core::num::ParseFloatError;

    fn from_str(text: &str) -> Result<Lu, Self::Err> {
        text.parse::<f64>().map(Lu::from_px)
    }
}

/// A count of units given as `f64`: rounded half to even, NaN to zero, and
/// values past the `i64` range to the infinities.
const fn round_units(scaled: f64) -> Lu {
    if scaled.is_nan() {
        return Lu::ZERO;
    }
    // Below 2^51, adding and taking away 1.5·2^52 rounds to the nearest
    // integer, ties to even (as `rint`).
    const MAGIC: f64 = 6_755_399_441_055_744.0;
    let rounded = if scaled.abs() < 2_251_799_813_685_248.0 { (scaled + MAGIC) - MAGIC } else { scaled };
    if rounded >= i64::MAX as f64 { Lu(i64::MAX) } else if rounded <= i64::MIN as f64 { Lu(i64::MIN) } else { Lu(rounded as i64) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(p: f64) -> Lu {
        Lu::from_px(p)
    }

    #[test]
    fn sums_saturate_and_infinities_absorb() {
        // Infinities absorb; finite results saturate short of them.
        assert_eq!(Lu::INFINITY.sub(px(10.0)), Lu::INFINITY);
        assert_eq!(Lu::INFINITY.add(px(-10.0)), Lu::INFINITY);
        assert_eq!(Lu(i64::MAX - 1).add(Lu(5)), Lu(i64::MAX - 1));
        assert!(!Lu(i64::MAX - 1).add(Lu(5)).is_infinite());
        assert_eq!(Lu::ZERO.sub(Lu::INFINITY), Lu::NEG_INFINITY);
    }

    #[test]
    fn pixels_round_trip() {
        assert_eq!(px(12.5).to_px(), 12.5);
        assert_eq!(px(-3.25).to_px(), -3.25);
        assert_eq!(px(1e30), Lu(i64::MAX));
        assert_eq!(px(f64::NAN), Lu::ZERO);
    }
}
