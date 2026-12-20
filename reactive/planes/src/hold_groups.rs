//! Which held answers commit (`commit_ready`): the cells of open holds,
//! some with a fetch in flight, grouped by meeting downstreams (`pairs`:
//! one derivation reads both). Each cell starts with its own label; a pair
//! that disagrees lowers the higher to the lower, until none does. A cell
//! commits when it is not in flight and no cell of its label is.
//!
//! Verified as shipped (`verus/shipped.rs`): two cells that meet get the
//! same decision (answers read together reveal together: an effect over
//! both never sees a mix), and so, step by step, do cells joined by a
//! chain of meetings; no cell commits while a cell it meets is in flight;
//! a cell in flight never commits; and with nothing in flight, every cell
//! commits.
#![allow(unexpected_cfgs)]

use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Whether each of `n` cells commits, `pairs` the cells that meet,
/// `flight` those with a fetch in flight.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires flight.len() == n, forall|k: int| 0 <= k < pairs.len() ==> #[trigger] pairs[k].0 < n && pairs[k].1 < n,
    ensures
        r.len() == n,
        forall|k: int| 0 <= k < pairs.len() ==> #[trigger] r[pairs[k].0 as int] == r[pairs[k].1 as int],
        forall|i: int| 0 <= i < n && #[trigger] r[i] ==> !flight[i],
        forall|k: int| 0 <= k < pairs.len() && #[trigger] flight[pairs[k].0 as int] ==> !r[pairs[k].1 as int],
        (forall|i: int| 0 <= i < n ==> !#[trigger] flight[i]) ==> forall|i: int| 0 <= i < n ==> #[trigger] r[i],
))]
pub(crate) fn commits(n: usize, pairs: &Vec<(usize, usize)>, flight: &Vec<bool>) -> Vec<bool> {
    let label = group(n, pairs);
    let mut r: Vec<bool> = Vec::new();
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= n, r.len() == i, label.len() == n, flight.len() == n,
            forall|j: int| 0 <= j < i ==> (#[trigger] r[j] <==> !busy(label@, flight@, j)),
        decreases n - i,
    ))]
    while i < n {
        // Busy: some cell of its label in flight.
        let mut busy_i = false;
        let mut f = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                f <= n, i < n, label.len() == n, flight.len() == n,
                busy_i <==> exists|g: int| 0 <= g < f && flight[g] && label[g] == label[i as int],
            decreases n - f,
        ))]
        while f < n {
            if flight[f] && label[f] == label[i] { busy_i = true; }
            f += 1;
        }
        r.push(!busy_i);
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|k: int| 0 <= k < pairs.len() implies #[trigger] r[pairs[k].0 as int] == r[pairs[k].1 as int] by {
            lemma_reveal_together(label@, pairs@, flight@, pairs[k].0 as int, pairs[k].1 as int);
        }
        assert forall|k: int| 0 <= k < pairs.len() && #[trigger] flight[pairs[k].0 as int] implies !r[pairs[k].1 as int] by {
            lemma_reveal_together(label@, pairs@, flight@, pairs[k].0 as int, pairs[k].1 as int);
        }
        assert forall|i: int| 0 <= i < n && #[trigger] r[i] implies !flight[i] by {
            if flight[i] { assert(busy(label@, flight@, i)); }
        }
    }
    r
}

/// The cells' labels: each its own at first; a meeting pair that
/// disagrees lowers the higher to the lower, rounds until none does.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(label =>
    requires forall|k: int| 0 <= k < pairs.len() ==> #[trigger] pairs[k].0 < n && pairs[k].1 < n,
    ensures label.len() == n, settled(label@, pairs@),
))]
fn group(n: usize, pairs: &Vec<(usize, usize)>) -> Vec<usize> {
    let mut label: Vec<usize> = Vec::new();
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant label.len() == i, i <= n,
        decreases n - i,
    ))]
    while i < n {
        label.push(i);
        i += 1;
    }
    let mut changed = true;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            label.len() == n,
            forall|k: int| 0 <= k < pairs.len() ==> #[trigger] pairs[k].0 < n && pairs[k].1 < n,
            !changed ==> settled(label@, pairs@),
        decreases weight(label@) + if changed { 1int } else { 0 },
    ))]
    while changed {
        changed = false;
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost start = weight(label@); }
        #[cfg(verus_keep_ghost)]
        proof! { lemma_weight_nonneg(label@); }
        let mut k = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                label.len() == n, k <= pairs.len(),
                forall|q: int| 0 <= q < pairs.len() ==> #[trigger] pairs[q].0 < n && pairs[q].1 < n,
                !changed ==> weight(label@) == start,
                changed ==> weight(label@) < start,
                !changed ==> forall|q: int| 0 <= q < k ==> label[#[trigger] pairs[q].0 as int] == label[pairs[q].1 as int],
            decreases pairs.len() - k,
        ))]
        while k < pairs.len() {
            let (a, b) = pairs[k];
            if label[a] < label[b] {
                #[cfg(verus_keep_ghost)]
                proof! { lemma_weight_lower(label@, b as int, label[a as int]); }
                let v = label[a];
                label[b] = v;
                changed = true;
            } else if label[b] < label[a] {
                #[cfg(verus_keep_ghost)]
                proof! { lemma_weight_lower(label@, a as int, label[b as int]); }
                let v = label[b];
                label[a] = v;
                changed = true;
            }
            k += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! { lemma_weight_nonneg(label@); }
    }
    label
}

#[cfg(verus_keep_ghost)]
verus! {

/// Cells `a` and `b` meet: the pairs given.
pub open spec fn meets(pairs: Seq<(usize, usize)>, a: int, b: int) -> bool {
    exists|k: int| 0 <= k < pairs.len() && ((pairs[k].0 == a && pairs[k].1 == b) || (pairs[k].0 == b && pairs[k].1 == a))
}

/// Labels at rest: every meeting pair agrees.
pub open spec fn settled(label: Seq<usize>, pairs: Seq<(usize, usize)>) -> bool {
    forall|k: int| 0 <= k < pairs.len() ==> label[#[trigger] pairs[k].0 as int] == label[pairs[k].1 as int]
}

/// A cell's group is busy: some cell with its label is in flight.
pub open spec fn busy(label: Seq<usize>, flight: Seq<bool>, a: int) -> bool {
    exists|f: int| 0 <= f < label.len() && flight[f] && label[f] == label[a]
}

/// The sum of the labels (each lowering takes it down).
pub open spec fn weight(label: Seq<usize>) -> int
    decreases label.len()
{
    if label.len() == 0 { 0 } else { weight(label.drop_last()) + label.last() as int }
}

proof fn lemma_weight_lower(label: Seq<usize>, i: int, v: usize)
    requires 0 <= i < label.len(), v < label[i],
    ensures weight(label.update(i, v)) < weight(label),
    decreases label.len()
{
    let u = label.update(i, v);
    if i == label.len() - 1 {
        assert(u.drop_last() =~= label.drop_last());
    } else {
        lemma_weight_lower(label.drop_last(), i, v);
        assert(u.drop_last() =~= label.drop_last().update(i, v));
    }
}

proof fn lemma_weight_nonneg(label: Seq<usize>)
    ensures weight(label) >= 0,
    decreases label.len()
{
    if label.len() > 0 { lemma_weight_nonneg(label.drop_last()); }
}

/// Meeting cells get the same decision; a cell in flight keeps the cells
/// it meets from committing.
proof fn lemma_reveal_together(label: Seq<usize>, pairs: Seq<(usize, usize)>, flight: Seq<bool>, a: int, b: int)
    requires
        settled(label, pairs), flight.len() == label.len(),
        0 <= a < label.len(), 0 <= b < label.len(), exists|k: int| 0 <= k < pairs.len() && pairs[k].0 == a && pairs[k].1 == b,
    ensures
        busy(label, flight, a) == busy(label, flight, b),
        flight[a] ==> busy(label, flight, b),
{
    let k = choose|k: int| 0 <= k < pairs.len() && pairs[k].0 == a && pairs[k].1 == b;
    assert(label[a] == label[b]);
    if flight[a] { assert(busy(label, flight, b)); }
}

} // verus!
