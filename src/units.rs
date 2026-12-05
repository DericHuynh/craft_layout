//! Layout units (`FRAMEWORK.md` §7.4): lengths as signed 64-bit counts of
//! `1/PER_PX` px, verified with Verus (`proofs/view.rs`).
//!
//! Every length and factor in the engine and its API is a `Lu`: the type
//! and its arithmetic, each operation's result stated over `int` and
//! proved. Verus models integers exactly, so proofs about layout values
//! reason about the numbers themselves.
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
pub const PER_PX: i64 = 65536;

/// A layout length: a whole number of 1/65536 px in an `i64` (48.16 fixed
/// point). Sums are exact; products and quotients round half to even.
/// [`Lu::INFINITY`] stands for unbounded space and absorbs sums.
///
/// Factors (fractions, aspect ratios, weights, scales) use the same
/// representation, with [`Lu::ONE`] as 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg(not(verus_keep_ghost))]
pub struct Lu(pub(crate) i64);

/// The proofs' view of [`Lu`]: Verus reads the public specs of its public
/// methods, so the units are public to them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg(verus_keep_ghost)]
#[verus_verify]
pub struct Lu(pub i64);

#[cfg(verus_keep_ghost)]
verus! {

/// `x` within the `i64` bounds.
pub(crate) open spec fn clamp(x: int) -> int {
    if x > i64::MAX as int { i64::MAX as int } else if x < i64::MIN as int { i64::MIN as int } else { x }
}

/// A length's value.
pub open spec fn value(l: Lu) -> int {
    l.0 as int
}

/// +∞ and −∞: the `i64` extremes, which finite lengths never reach (they
/// stay within `±FINITE`).
pub open spec fn is_inf(l: Lu) -> bool {
    l.0 == i64::MAX || l.0 == i64::MIN
}

/// The bound finite lengths keep: one below the infinities.
pub open spec fn finite_bound() -> int {
    i64::MAX as int - 1
}

/// `x` within the finite range.
pub open spec fn clamp_finite(x: int) -> int {
    if x > finite_bound() { finite_bound() } else if x < -finite_bound() { -finite_bound() } else { x }
}

/// The sum with infinities absorbing, as floats do: an infinite operand
/// gives its infinity (+∞ + −∞ gives +∞, where a float gives NaN: layout
/// never adds opposite infinities, and a defined answer keeps it total).
pub open spec fn add_spec(a: Lu, b: Lu) -> int {
    if a.0 == i64::MAX || b.0 == i64::MAX { i64::MAX as int }
    else if a.0 == i64::MIN || b.0 == i64::MIN { i64::MIN as int }
    else { clamp_finite(value(a) + value(b)) }
}

/// The difference with infinities absorbing: `a − b` is `a + (−b)`.
pub open spec fn sub_spec(a: Lu, b: Lu) -> int {
    if a.0 == i64::MAX || b.0 == i64::MIN { i64::MAX as int }
    else if a.0 == i64::MIN || b.0 == i64::MAX { i64::MIN as int }
    else { clamp_finite(value(a) - value(b)) }
}

/// `n / d` rounded to the nearest integer, ties to even (`d > 0`).
pub open spec fn round_div(n: int, d: int) -> int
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
    pub const ZERO: Lu = Lu(0);
    /// +∞: unbounded space, a Max that is not set.
    pub const INFINITY: Lu = Lu(i64::MAX);
    /// −∞.
    pub const NEG_INFINITY: Lu = Lu(i64::MIN);

    /// Whether it is +∞ or −∞.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == is_inf(self), no_unwind))]
    pub fn is_infinite(self) -> bool {
        self.0 == i64::MAX || self.0 == i64::MIN
    }

    /// The sum, with infinities absorbing and finite results saturated
    /// short of them.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures value(r) == add_spec(self, other),
        no_unwind
    ))]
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
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures value(r) == sub_spec(self, other),
        no_unwind
    ))]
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
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures value(r) == if value(self) >= value(other) { value(self) } else { value(other) },
        no_unwind
    ))]
    pub fn max(self, other: Lu) -> Lu {
        if self.0 >= other.0 { self } else { other }
    }

    /// The smaller.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures value(r) == if value(self) <= value(other) { value(self) } else { value(other) },
        no_unwind
    ))]
    pub fn min(self, other: Lu) -> Lu {
        if self.0 <= other.0 { self } else { other }
    }

    /// `self · num / den`, rounded half to even and saturated short of the
    /// infinities: ratios, percentages, weights. An infinity times a
    /// positive ratio stays itself, times a negative one flips, times zero
    /// is zero.
    #[inline(always)]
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
        if -0x4000_0000 < self.0 && self.0 < 0x4000_0000 {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(-0x4000_0000_0000_0000 <= (self.0 as int) * (num as int) <= 0x4000_0000_0000_0000) by (nonlinear_arith)
                    requires -0x4000_0000 < self.0 < 0x4000_0000, -0x1_0000_0000 <= num <= 0x1_0000_0000;
            }
            let r = round_div_i64(self.0 * num, den);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(-0x4000_0000_0000_0000 <= r <= 0x4000_0000_0000_0000) by (nonlinear_arith)
                    requires r as int == round_div(self.0 as int * num as int, den as int), -0x4000_0000_0000_0000 <= self.0 as int * num as int <= 0x4000_0000_0000_0000, den >= 1;
            }
            return Lu(r);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(-0x8000_0000_0000_0000_0000_0000 <= (self.0 as int) * (num as int) <= 0x8000_0000_0000_0000_0000_0000) by (nonlinear_arith)
                requires i64::MIN <= self.0 <= i64::MAX, -0x1_0000_0000 <= num <= 0x1_0000_0000;
        }
        let product = self.0 as i128 * num as i128;
        Lu(clamp_finite_i128(round_div_i128(product, den as i128)))
    }

    /// Units per pixel.
    pub const PER_PX: i64 = PER_PX;

    /// A length of `units` units (1/65536 px each).
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r.0 == units, no_unwind))]
    pub const fn from_units(units: i64) -> Lu {
        Lu(units)
    }

    /// The length in units (1/65536 px each).
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == self.0, no_unwind))]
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
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec))]
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures value(r) == n as int * PER_PX as int, no_unwind))]
    pub const fn px(n: i32) -> Lu {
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
        let a = self.0;
        #[cfg(verus_keep_ghost)]
        proof! {
            vstd::arithmetic::div_mod::lemma_fundamental_div_mod(a as int, 65536);
            vstd::arithmetic::div_mod::lemma_mod_bound(a as int, 65536);
        }
        if a >= 0 { a / PER_PX } else {
            let q = -((-(a + 1)) / PER_PX) - 1;
            #[cfg(verus_keep_ghost)]
            proof! {
                let m = -(a as int + 1);
                vstd::arithmetic::div_mod::lemma_fundamental_div_mod(m, 65536);
                vstd::arithmetic::div_mod::lemma_mod_bound(m, 65536);
                vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(a as int, 65536, q as int, (a as int) - 65536 * (q as int));
            }
            q
        }
    }

    /// Whether it is neither infinity.
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == !is_inf(self), no_unwind))]
    pub const fn is_finite(self) -> bool {
        self.0 != i64::MAX && self.0 != i64::MIN
    }

    /// The magnitude (−∞ becomes +∞).
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures value(r) == if value(self) < 0 { if self.0 == i64::MIN { i64::MAX as int } else { -value(self) } } else { value(self) },
        no_unwind
    ))]
    pub const fn abs(self) -> Lu {
        if self.0 == i64::MIN { Lu::INFINITY } else if self.0 < 0 { Lu(-self.0) } else { self }
    }

    /// The fixed-point product `self · other / PER_PX`, rounded half to
    /// even and saturated short of the infinities. An infinity times a
    /// nonzero value is the infinity of the product's sign; times zero, zero.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            !is_inf(self) && !is_inf(other) ==> value(r) == clamp_finite(round_div(value(self) * value(other), PER_PX as int)),
            (is_inf(self) || is_inf(other)) && (self.0 == 0 || other.0 == 0) ==> r.0 == 0,
            (is_inf(self) || is_inf(other)) && self.0 != 0 && other.0 != 0 ==> is_inf(r) && ((r.0 > 0) == ((self.0 > 0) == (other.0 > 0))),
        no_unwind
    ))]
    pub fn mul(self, other: Lu) -> Lu {
        if !self.is_finite() || !other.is_finite() {
            return if self.0 == 0 || other.0 == 0 { Lu::ZERO }
                else if (self.0 > 0) == (other.0 > 0) { Lu::INFINITY } else { Lu::NEG_INFINITY };
        }
        // Lengths below 2^31 units (32,768 px), the usual case: in `i64`.
        if -0x8000_0000 < self.0 && self.0 < 0x8000_0000 && -0x8000_0000 < other.0 && other.0 < 0x8000_0000 {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(-0x4000_0000_0000_0000 <= (self.0 as int) * (other.0 as int) <= 0x4000_0000_0000_0000) by (nonlinear_arith)
                    requires -0x8000_0000 < self.0 < 0x8000_0000, -0x8000_0000 < other.0 < 0x8000_0000;
            }
            let product = self.0 * other.0;
            let r = round_div_i64(product, PER_PX);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(-0x4000_0000_0000 <= r <= 0x4000_0000_0000) by (nonlinear_arith)
                    requires r as int == round_div(product as int, 65536), -0x4000_0000_0000_0000 <= product <= 0x4000_0000_0000_0000;
            }
            return Lu(r);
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
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            !is_inf(self) && !is_inf(other) && other.0 > 0 ==> value(r) == clamp_finite(round_div(value(self) * PER_PX as int, value(other))),
            !is_inf(self) && !is_inf(other) && other.0 < 0 ==> value(r) == clamp_finite(round_div(-value(self) * PER_PX as int, -value(other))),
            other.0 == 0 ==> (self.0 == 0 ==> r.0 == 0) && (self.0 > 0 ==> r == Lu::INFINITY) && (self.0 < 0 ==> r == Lu::NEG_INFINITY),
            !is_inf(self) && is_inf(other) ==> r.0 == 0,
        no_unwind
    ))]
    pub fn div(self, other: Lu) -> Lu {
        if other.0 == 0 {
            return if self.0 == 0 { Lu::ZERO } else if self.0 > 0 { Lu::INFINITY } else { Lu::NEG_INFINITY };
        }
        if !self.is_finite() {
            return if (self.0 > 0) == (other.0 > 0) { Lu::INFINITY } else { Lu::NEG_INFINITY };
        }
        if !other.is_finite() {
            return Lu::ZERO;
        }
        // A dividend below 2^46 units (2^30 px): in `i64`.
        if -0x4000_0000_0000 < self.0 && self.0 < 0x4000_0000_0000 {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(-0x4000_0000_0000_0000 <= (self.0 as int) * 65536 <= 0x4000_0000_0000_0000) by (nonlinear_arith)
                    requires -0x4000_0000_0000 < self.0 < 0x4000_0000_0000;
            }
            let (n, d) = if other.0 > 0 { (self.0 * PER_PX, other.0) } else { (-(self.0 * PER_PX), -other.0) };
            let r = round_div_i64(n, d);
            #[cfg(verus_keep_ghost)]
            proof! {
                vstd::arithmetic::div_mod::lemma_fundamental_div_mod(n as int, d as int);
                assert(-0x4000_0000_0000_0001 <= r <= 0x4000_0000_0000_0001) by (nonlinear_arith)
                    requires r as int == round_div(n as int, d as int), -0x4000_0000_0000_0000 <= n <= 0x4000_0000_0000_0000, d >= 1,
                        n as int == d as int * (n as int / d as int) + (n as int % d as int), 0 <= (n as int % d as int) < (d as int);
            }
            return Lu(r);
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

#[cfg(not(verus_keep_ghost))]
impl core::iter::Sum for Lu {
    fn sum<I: Iterator<Item = Lu>>(iter: I) -> Lu { iter.fold(Lu::ZERO, Lu::add) }
}

#[cfg(not(verus_keep_ghost))]
impl<'a> core::iter::Sum<&'a Lu> for Lu {
    fn sum<I: Iterator<Item = &'a Lu>>(iter: I) -> Lu { iter.fold(Lu::ZERO, |a, b| a.add(*b)) }
}

#[cfg(not(verus_keep_ghost))]
impl core::ops::AddAssign for Lu {
    #[inline(always)]
    fn add_assign(&mut self, other: Lu) { *self = Lu::add(*self, other); }
}

/// The length in pixels, in the fewest decimal digits that read back as
/// the same length (at most five: a unit is 2⁻¹⁶ px); the infinities as
/// `inf` and `-inf`.
#[cfg(not(verus_keep_ghost))]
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

/// `n / d` rounded half to even (`0 < d < 2^63`, `|n| <= 2^62`): the
/// `i64` form of `round_div_i128`, which the arithmetic takes when its
/// operands are small enough (all of layout's lengths are). With a constant
/// `d` (`PER_PX`) the division compiles to shifts.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires 0 < d <= 0x7fff_ffff_ffff_ffff, -0x4000_0000_0000_0000 <= n <= 0x4000_0000_0000_0000,
    ensures r as int == round_div(n as int, d as int),
    no_unwind
))]
fn round_div_i64(n: i64, d: i64) -> i64 {
    let m: u64 = if n >= 0 { n as u64 } else { (-n) as u64 };
    let du = d as u64;
    let q0 = m / du;
    let r0 = m % du;
    #[cfg(verus_keep_ghost)]
    proof! {
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod(m as int, du as int);
        vstd::arithmetic::div_mod::lemma_mod_bound(m as int, du as int);
        assert(q0 <= m) by (nonlinear_arith) requires m as int == du as int * q0 as int + r0 as int, du >= 1, r0 >= 0;
    }
    let (q, r): (i64, i64) = if n >= 0 {
        (q0 as i64, r0 as i64)
    } else if r0 == 0 {
        (-(q0 as i64), 0)
    } else {
        (-(q0 as i64) - 1, d - r0 as i64)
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

// Pixels as `f64`, for literals and for hosts that measure in floats: the
// engine itself never computes in floats.

#[cfg(not(verus_keep_ghost))]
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
#[cfg(not(verus_keep_ghost))]
impl core::str::FromStr for Lu {
    type Err = core::num::ParseFloatError;

    fn from_str(text: &str) -> Result<Lu, Self::Err> {
        text.parse::<f64>().map(Lu::from_px)
    }
}

/// A count of units given as `f64`: rounded half to even, NaN to zero, and
/// values past the `i64` range to the infinities.
#[cfg(not(verus_keep_ghost))]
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
    use crate::vec_memory::RustVec;

    fn px(p: f64) -> Lu {
        Lu::from_px(p)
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
        assert_eq!(Lu(3).scaled(1, 2).to_px(), 2.0 * unit);
        assert_eq!(Lu(5).scaled(1, 2).to_px(), 2.0 * unit);
        assert_eq!(Lu(-3).scaled(1, 2).to_px(), -2.0 * unit);
        assert_eq!(px(30.0).scaled(1, 3).to_px(), 10.0);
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
        assert_eq!(px(12.5).to_px(), 12.5);
        assert_eq!(px(-3.25).to_px(), -3.25);
        assert_eq!(px(1e30), Lu(i64::MAX));
        assert_eq!(px(f64::NAN), Lu::ZERO);
    }
}
