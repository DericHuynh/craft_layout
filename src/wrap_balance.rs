//! Balanced wrap lines (`Lines::balance`, `ui/STYLING.md` §4.3.4): lines
//! of similar length, as `text-wrap: balance` makes them for words. The
//! share scan breaks a balanced wrap's lines at the narrowest width at which
//! the greedy break still makes as many lines as the full width does, found
//! by halving between the widest item and the full width a fixed number of
//! times; fill items still share the full width. The kernels are verified
//! against these specifications in the length type's model (`Length`),
//! operation by operation, and balancing is proved never to add a line. How
//! even the lines come out is tested (`tests/flow.rs`): the engine's
//! invariants only need the break width to be a function of the line's
//! items, which it is.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::units::Num;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
#[allow(unused_imports)]
use alloc::vec::Vec;
use crate::length::Length;
#[cfg(verus_keep_ghost)]
use crate::length::LengthSpec;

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
pub(crate) open spec fn greedy<L: LengthSpec>(ext: Seq<L>, limit: L, spacing: L, n: nat) -> (nat, L)
    decreases n,
{
    if n == 0 || n > ext.len() { (0, L::zero_spec()) } else {
        let prior = greedy::<L>(ext, limit, spacing, (n - 1) as nat);
        let e = ext[n - 1];
        if prior.0 == 0 { (1, e) } else {
            let extended = L::sum(L::sum(prior.1, spacing), e);
            if L::within(extended, limit) { (prior.0, extended) } else { (prior.0 + 1, e) }
        }
    }
}

pub(crate) open spec fn lines<L: LengthSpec>(ext: Seq<L>, limit: L, spacing: L) -> nat {
    greedy::<L>(ext, limit, spacing, ext.len()).0
}

/// The widest of `ext[..n]` (0 for none).
pub(crate) open spec fn widest<L: LengthSpec>(ext: Seq<L>, n: nat) -> L
    decreases n,
{
    if n == 0 || n > ext.len() { L::zero_spec() } else { L::larger(widest::<L>(ext, (n - 1) as nat), ext[n - 1]) }
}

/// The halving search: `hi` always breaks into at most `target` lines.
pub(crate) open spec fn search<L: LengthSpec>(ext: Seq<L>, spacing: L, target: nat, lo: L, hi: L, steps: nat) -> L
    decreases steps,
{
    if steps == 0 { hi } else {
        let mid = L::sum(lo, L::ratio(L::difference(hi, lo), 1, 2));
        if lines::<L>(ext, mid, spacing) <= target {
            search::<L>(ext, spacing, target, lo, mid, (steps - 1) as nat)
        } else {
            search::<L>(ext, spacing, target, mid, hi, (steps - 1) as nat)
        }
    }
}

/// Where the search starts from below: the widest item, or `limit` when an
/// item is wider than the line (the search never goes past `limit`).
pub(crate) open spec fn floor<L: LengthSpec>(ext: Seq<L>, limit: L) -> L {
    let w = widest::<L>(ext, ext.len());
    if L::within(w, limit) { w } else { limit }
}

/// The width a balanced wrap breaks at: `limit` itself when it makes one
/// line or none.
pub(crate) open spec fn balanced<L: LengthSpec>(ext: Seq<L>, limit: L, spacing: L) -> L {
    let target = lines::<L>(ext, limit, spacing);
    if target <= 1 { limit } else { search::<L>(ext, spacing, target, floor::<L>(ext, limit), limit, STEPS as nat) }
}

proof fn search_keeps_lines<L: LengthSpec>(ext: Seq<L>, spacing: L, target: nat, lo: L, hi: L, steps: nat)
    requires lines::<L>(ext, hi, spacing) <= target,
    ensures lines::<L>(ext, search::<L>(ext, spacing, target, lo, hi, steps), spacing) <= target,
    decreases steps,
{
    if steps > 0 {
        let mid = L::sum(lo, L::ratio(L::difference(hi, lo), 1, 2));
        if lines::<L>(ext, mid, spacing) <= target {
            search_keeps_lines::<L>(ext, spacing, target, lo, mid, (steps - 1) as nat);
        } else {
            search_keeps_lines::<L>(ext, spacing, target, mid, hi, (steps - 1) as nat);
        }
    }
}

/// Balancing never adds a line: the balanced width breaks into at most as
/// many lines as the full width.
pub(crate) proof fn balancing_keeps_lines<L: LengthSpec>(ext: Seq<L>, limit: L, spacing: L)
    ensures lines::<L>(ext, balanced::<L>(ext, limit, spacing), spacing) <= lines::<L>(ext, limit, spacing),
{
    let target = lines::<L>(ext, limit, spacing);
    if target > 1 {
        search_keeps_lines::<L>(ext, spacing, target, floor::<L>(ext, limit), limit, STEPS as nat);
    }
}

} // verus!

/// How many lines the greedy break of `ext` within `limit` makes.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures out as nat == lines::<L>(ext@, limit, spacing),
    no_unwind
))]
pub(crate) fn count_lines<L: Length>(ext: &Vec<L>, limit: L, spacing: L) -> usize {
    let mut count = 0usize;
    let mut main = L::zero();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= ext@.len(), count <= i, (count as nat, main) == greedy::<L>(ext@, limit, spacing, i as nat),
        decreases ext@.len() - i,
    ))]
    while i < ext.len() {
        let e = ext[i];
        if count == 0 {
            count = 1;
            main = e;
        } else {
            let extended = L::add(L::add(main, spacing), e);
            if L::at_most(extended, limit) {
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
    ensures out == widest::<L>(ext@, ext@.len()),
    no_unwind
))]
fn widest_extent<L: Length>(ext: &Vec<L>) -> L {
    let mut out = L::zero();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= ext@.len(), out == widest::<L>(ext@, i as nat),
        decreases ext@.len() - i,
    ))]
    while i < ext.len() {
        out = L::max(out, ext[i]);
        i += 1;
    }
    out
}

/// The width the share scan breaks a balanced wrap's lines at (`balanced`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    ensures out == balanced::<L>(ext@, limit, spacing),
    no_unwind
))]
pub(crate) fn balanced_limit<L: Length>(ext: &Vec<L>, limit: L, spacing: L) -> L {
    let target = count_lines::<L>(ext, limit, spacing);
    if target <= 1 {
        return limit;
    }
    let widest = widest_extent::<L>(ext);
    let mut lo = if L::at_most(widest, limit) { widest } else { limit };
    let mut hi = limit;
    let mut step = 0u32;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant step <= STEPS, target as nat == lines::<L>(ext@, limit, spacing),
            search::<L>(ext@, spacing, target as nat, lo, hi, (STEPS - step) as nat)
                == search::<L>(ext@, spacing, target as nat, floor::<L>(ext@, limit), limit, STEPS as nat),
        decreases STEPS - step,
    ))]
    while step < STEPS {
        let mid = L::add(lo, L::scale(L::sub(hi, lo), 1, 2));
        if count_lines::<L>(ext, mid, spacing) <= target {
            hi = mid;
        } else {
            lo = mid;
        }
        step += 1;
    }
    hi
}

#[cfg(all(test, not(verus_keep_ghost)))]
mod length_tests {
    use super::*;
    use crate::length::Fl;
    use crate::placement_geometry::RustFloat;
    use crate::units::Lu;

    /// The lines and balanced width of items in pixels, on any length type.
    fn run<L: Length>(items: &[f32], limit: f32, gap: f32) -> (usize, f32) {
        let ext: Vec<L> = items.iter().map(|&x| L::from_px(x)).collect();
        let lines = count_lines(&ext, L::from_px(limit), L::from_px(gap));
        (lines, L::to_px(balanced_limit(&ext, L::from_px(limit), L::from_px(gap))))
    }

    #[test]
    fn balancing_agrees_on_both_length_types_and_keeps_the_lines() {
        let items = [40.0, 30.0, 50.0, 20.0, 60.0, 10.0, 45.0];
        for (limit, gap) in [(120.0, 4.0), (200.0, 0.0), (75.5, 2.5)] {
            let float = run::<Fl<RustFloat>>(&items, limit, gap);
            let units = run::<Lu>(&items, limit, gap);
            assert_eq!(float.0, units.0, "the same lines at {limit}");
            assert!((float.1 - units.1).abs() <= 2.0 / crate::units::PER_PX as f32, "{limit}: {float:?} vs {units:?}");
            // Balanced: no more lines than at the full width.
            let ext: Vec<Lu> = items.iter().map(|&x| Lu::from_px(x)).collect();
            assert!(count_lines(&ext, Lu::from_px(units.1), Lu::from_px(gap)) <= units.0);
        }
    }
}
