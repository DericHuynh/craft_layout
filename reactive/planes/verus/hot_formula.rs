//! Ordinary closure edits over immutable, named host inputs. The parser,
//! rustc's name resolution and the host reads themselves are outside this
//! proof. The assumptions here are exactly two u64 values for the original
//! binding names and one captured boolean result per row.
#![allow(unexpected_cfgs, dead_code)]
#![feature(proc_macro_hygiene)]
#![no_std]

#[path = "../src/hot/automatic/formula.rs"]
mod formula;

use vstd::prelude::*;

verus! {

/// Independent left-to-right model of the recompiled source expression.
/// The multiplication must itself succeed before the outer operator runs.
pub open spec fn fresh(left: u64, right: u64, factor: u64, add: bool) -> Option<u64> {
    let p = left * factor;
    if p > u64::MAX {
        None
    } else if add {
        if p + right > u64::MAX { None } else { Some((p + right) as u64) }
    } else {
        if p < right { None } else { Some((p - right) as u64) }
    }
}

/// The same edit must evaluate identically under either capture order.
/// Both successful results and failed operations are observable.
pub fn rebind(x: u64, y: u64, factor: u64, swap: bool, add: bool)
    -> (result: (Option<u64>, Option<u64>))
    ensures
        result.0 == if swap { fresh(y, x, factor, add) } else { fresh(x, y, factor, add) },
        result.0 == result.1,
{
    let original = formula::affine(x, y, factor, swap, add);
    let reordered = formula::affine(y, x, factor, !swap, add);
    (original, reordered)
}

/// A from-scratch filter over original boolean results. No previous polarity
/// is applied when feeding individual rows into the replacement.
pub open spec fn fresh_count(rows: Seq<bool>, invert: bool) -> nat {
    rows.filter(|value: bool| if invert { !value } else { value }).len()
}

proof fn append(rows: Seq<bool>, value: bool, invert: bool)
    ensures
        fresh_count(rows.push(value), invert) ==
            fresh_count(rows, invert) + if (if invert { !value } else { value }) { 1nat } else { 0nat },
{
    reveal(Seq::filter);
    assert(rows.push(value).drop_last() =~= rows);
}

/// Walk arbitrary immutable rows before and after a filter edit. Every
/// intermediate count fits in usize. Changing polarity partitions the rows.
pub fn refilter(rows: &[bool], old_invert: bool, new_invert: bool) -> (result: (usize, usize))
    ensures
        result.0 == fresh_count(rows@, old_invert),
        result.1 == fresh_count(rows@, new_invert),
        old_invert == new_invert ==> result.0 == result.1,
        old_invert != new_invert ==> result.0 + result.1 == rows.len(),
{
    let mut before = 0usize;
    let mut after = 0usize;
    let mut i = 0usize;
    while i < rows.len()
        invariant
            i <= rows.len(),
            before <= i, after <= i,
            before == fresh_count(rows@.take(i as int), old_invert),
            after == fresh_count(rows@.take(i as int), new_invert),
            old_invert == new_invert ==> before == after,
            old_invert != new_invert ==> before + after == i,
        decreases rows.len() - i,
    {
        let value = rows[i];
        proof {
            let prefix = rows@.take(i as int);
            append(prefix, value, old_invert);
            append(prefix, value, new_invert);
            assert(prefix.push(value) =~= rows@.take(i + 1));
        }
        if formula::predicate(value, old_invert) { before += 1; }
        if formula::predicate(value, new_invert) { after += 1; }
        i += 1;
    }
    assert(rows@.take(i as int) =~= rows@);
    (before, after)
}

}
