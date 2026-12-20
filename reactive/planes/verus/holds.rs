//! craft_planes' holds (`src/tasks.rs`, `commit_ready`): the async cells
//! of open holds (in flight, or holding an answer not committed) group by
//! meeting downstreams (one derivation reads both), and a group commits its
//! landed answers only when none of it is in flight.
//!
//! Proved, of a grouping by labels (each cell's label lowered to its
//! neighbours' until nothing changes):
//! - two cells whose downstreams meet get the same commit decision: answers
//!   read together reveal together (an effect over both never sees a mix);
//! - no cell commits while a cell of its group is in flight.
use vstd::prelude::*;

verus! {

/// Cells `a` and `b` meet (a derivation reads both): the pairs given.
pub open spec fn meets(pairs: Seq<(usize, usize)>, a: int, b: int) -> bool {
    exists|k: int| 0 <= k < pairs.len() && ((pairs[k].0 == a && pairs[k].1 == b) || (pairs[k].0 == b && pairs[k].1 == a))
}

/// Labels at rest: every meeting pair agrees.
pub open spec fn settled(label: Seq<usize>, pairs: Seq<(usize, usize)>) -> bool {
    forall|k: int| 0 <= k < pairs.len() ==> label[pairs[k].0 as int] == label[pairs[k].1 as int]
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

/// Groups the cells (`n` of them) by the meeting pairs: each starts with
/// its own label; a pair that disagrees lowers the higher to the lower.
pub fn group(n: usize, pairs: &Vec<(usize, usize)>) -> (label: Vec<usize>)
    requires forall|k: int| 0 <= k < pairs.len() ==> pairs[k].0 < n && pairs[k].1 < n,
    ensures label.len() == n, settled(label@, pairs@),
{
    let mut label: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < n
        invariant label.len() == i, i <= n,
        decreases n - i
    {
        label.push(i);
        i += 1;
    }
    let mut changed = true;
    while changed
        invariant
            label.len() == n,
            forall|k: int| 0 <= k < pairs.len() ==> pairs[k].0 < n && pairs[k].1 < n,
            !changed ==> settled(label@, pairs@),
        decreases weight(label@) + if changed { 1int } else { 0 }
    {
        changed = false;
        let ghost start = weight(label@);
        proof { lemma_weight_nonneg(label@); }
        let mut k = 0;
        while k < pairs.len()
            invariant
                label.len() == n, k <= pairs.len(),
                forall|q: int| 0 <= q < pairs.len() ==> pairs[q].0 < n && pairs[q].1 < n,
                !changed ==> weight(label@) == start,
                changed ==> weight(label@) < start,
                !changed ==> forall|q: int| 0 <= q < k ==> label[pairs[q].0 as int] == label[pairs[q].1 as int],
            decreases pairs.len() - k
        {
            let (a, b) = pairs[k];
            if label[a] < label[b] {
                proof { lemma_weight_lower(label@, b as int, label[a as int]); }
                let v = label[a];
                label.set(b, v);
                changed = true;
            } else if label[b] < label[a] {
                proof { lemma_weight_lower(label@, a as int, label[b as int]); }
                let v = label[b];
                label.set(a, v);
                changed = true;
            }
            k += 1;
        }
        proof { lemma_weight_nonneg(label@); }
    }
    label
}

/// Answers read together reveal together: meeting cells get the same
/// decision; none commits while its group has a cell in flight.
pub proof fn lemma_reveal_together(label: Seq<usize>, pairs: Seq<(usize, usize)>, flight: Seq<bool>, a: int, b: int)
    requires
        settled(label, pairs), flight.len() == label.len(),
        0 <= a < label.len(), 0 <= b < label.len(), meets(pairs, a, b),
    ensures
        busy(label, flight, a) == busy(label, flight, b),
        flight[a] ==> busy(label, flight, b),
{
    let k = choose|k: int| 0 <= k < pairs.len() && ((pairs[k].0 == a && pairs[k].1 == b) || (pairs[k].0 == b && pairs[k].1 == a));
    assert(label[a] == label[b]);
    if flight[a] { assert(busy(label, flight, b)); }
}

} // verus!
