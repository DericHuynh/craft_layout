//! Host-owned values in the order of the original bindings. Changes to
//! operand order are data. Never reinterpret another compilation's captures.
//! The implementation is checked directly by verus/hot_formula.rs.
#![allow(unexpected_cfgs)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Evaluate the edited expression with checked Rust u64 operations. Even
/// if subtracting the offset would bring the final answer back into range,
/// overflowing the intermediate product is an error.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        result.is_none() <==> !in_range(x, y, factor, swap, add),
        result matches Some(v) ==> v as int == answer(x, y, factor, swap, add),
))]
pub fn affine(x: u64, y: u64, factor: u64, swap: bool, add: bool) -> Option<u64> {
    let (base, offset) = if swap { (y, x) } else { (x, y) };
    let product = base.checked_mul(factor)?;
    if add {
        product.checked_add(offset)
    } else {
        product.checked_sub(offset)
    }
}

/// Apply the current polarity to one row's already evaluated boolean.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result == if invert { !value } else { value },
))]
pub fn predicate(value: bool, invert: bool) -> bool {
    value != invert
}

#[cfg(verus_keep_ghost)]
verus! {

pub open spec fn product(x: u64, y: u64, factor: u64, swap: bool) -> int {
    if swap { y * factor } else { x * factor }
}

pub open spec fn answer(x: u64, y: u64, factor: u64, swap: bool, add: bool) -> int {
    let p = product(x, y, factor, swap);
    let offset = if swap { x } else { y };
    if add { p + offset } else { p - offset }
}

pub open spec fn in_range(x: u64, y: u64, factor: u64, swap: bool, add: bool) -> bool {
    &&& 0 <= product(x, y, factor, swap) <= u64::MAX
    &&& 0 <= answer(x, y, factor, swap, add) <= u64::MAX
}

}

#[cfg(all(test, not(verus_keep_ghost)))]
mod tests {
    use super::*;

    #[test]
    fn affine_matches_wide_oracle_at_u64_boundaries() {
        let cases = [0, 1, 2, 1 << 32, 1 << 63, u64::MAX - 1, u64::MAX];
        for left in cases {
            for right in cases {
                for factor in cases {
                    let p = u128::from(left) * u128::from(factor);
                    let r = u128::from(right);
                    for add in [false, true] {
                        let expected = if p > u128::from(u64::MAX) {
                            None
                        } else if add {
                            u64::try_from(p + r).ok()
                        } else {
                            p.checked_sub(r).map(|n| n as u64)
                        };
                        assert_eq!(affine(left, right, factor, false, add), expected);
                        assert_eq!(affine(right, left, factor, true, add), expected);
                    }
                }
            }
        }
        // Even if the subtraction would cancel the excess, u64
        // multiplication has already failed in the source expression.
        assert_eq!(affine(u64::MAX, u64::MAX, 2, false, false), None);
    }

    #[test]
    fn changing_filter_reuses_the_original_values() {
        let rows = [true, false, true, true];
        let count = |invert| rows.iter().filter(|&&v| predicate(v, invert)).count();
        assert_eq!(count(false), 3);
        assert_eq!(count(true), 1);
        assert_eq!(count(false), 3);
    }
}
