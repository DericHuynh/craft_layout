//! Which held answers commit (`commit_ready`): the cells of open holds,
//! some with a fetch in flight, grouped by meeting downstreams (`pairs`:
//! one derivation reads both). Each cell starts with its own label; a pair
//! that disagrees lowers the higher to the lower, until none does. A cell
//! commits when it is not in flight and no cell of its label is.
//!
//! Exactness matters for liveness too. Merging every cell into one group
//! would satisfy pair agreement but block unrelated answers. The spec
//! below uses arbitrary graph cuts, independent of the labels and loop.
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

/// Enumerate the overlap relation exactly once per unordered pair.
/// `commit_ready` finds the groups of meeting downstreams first and gives
/// as overlapping each cell and the next of its group: a chain a group,
/// joining the cells every meeting pair would. Its contract
/// has to hold only at valid distinct indices, in increasing index order.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(pairs =>
    requires forall|i: usize, j: usize| i < j < n ==> #[trigger] overlap.requires((i, j)),
    ensures
        pairs@.no_duplicates(),
        forall|k: int| 0 <= k < pairs.len() ==> #[trigger] pairs[k].0 < pairs[k].1 < n,
        forall|i: usize, j: usize| i < j < n ==>
            overlap.ensures((i, j), #[trigger] pairs@.contains((i, j))),
))]
pub(crate) fn meetings<F: Fn(usize, usize) -> bool>(n: usize, overlap: F) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= n, pairs@.no_duplicates(),
            forall|a: usize, b: usize| a < b < n ==> #[trigger] overlap.requires((a, b)),
            forall|k: int| 0 <= k < pairs.len() ==> #[trigger] pairs[k].0 < pairs[k].1 < n && pairs[k].0 < i,
            forall|a: usize, b: usize| a < i && a < b < n ==>
                overlap.ensures((a, b), #[trigger] pairs@.contains((a, b))),
        decreases n - i,
    ))]
    while i < n {
        let mut j = i + 1;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                i < j <= n, pairs@.no_duplicates(),
                forall|a: usize, b: usize| a < b < n ==> #[trigger] overlap.requires((a, b)),
                forall|k: int| 0 <= k < pairs.len() ==> #[trigger] pairs[k].0 < pairs[k].1 < n
                    && (pairs[k].0 < i || (pairs[k].0 == i && pairs[k].1 < j)),
                forall|a: usize, b: usize| a < b < n && (a < i || (a == i && b < j)) ==>
                    overlap.ensures((a, b), #[trigger] pairs@.contains((a, b))),
            decreases n - j,
        ))]
        while j < n {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = pairs@; }
            let hit = overlap(i, j);
            if hit { pairs.push((i, j)); }
            #[cfg(verus_keep_ghost)]
            proof! {
                if hit { lemma_push_membership(before, (i, j)); }
                assert(!before.contains((i, j))) by {
                    if before.contains((i, j)) {
                        let k = choose|k: int| 0 <= k < before.len() && before[k] == (i, j);
                        assert(before[k].0 < i || before[k].1 < j);
                    }
                }
                assert forall|a: usize, b: usize| a < b < n && (a < i || (a == i && b <= j)) implies
                    overlap.ensures((a, b), #[trigger] pairs@.contains((a, b))) by {
                    if (a, b) == (i, j) {
                        assert(pairs@.contains((i, j)) == hit);
                    } else {
                        assert(pairs@.contains((a, b)) == before.contains((a, b)));
                    }
                }
            }
            j += 1;
        }
        i += 1;
    }
    pairs
}

/// Whether each of `n` cells commits, `pairs` the cells that meet,
/// `flight` those with a fetch in flight.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires flight.len() == n, forall|k: int| 0 <= k < pairs.len() ==> #[trigger] pairs[k].0 < n && pairs[k].1 < n,
    ensures
        r.len() == n,
        forall|i: int| 0 <= i < n ==> (#[trigger] r[i] <==> !blocked(pairs@, flight@, i)),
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
        assert forall|i: int| 0 <= i < n implies (#[trigger] r[i] <==> !blocked(pairs@, flight@, i)) by {
            lemma_busy_exact(label@, pairs@, flight@, i);
        }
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
    ensures label.len() == n, settled(label@, pairs@), local(label@, pairs@),
        forall|a: int, b: int| 0 <= a < n && 0 <= b < n ==>
            (#[trigger] connected(pairs@, a, b) <==> label[a] == label[b]),
))]
fn group(n: usize, pairs: &Vec<(usize, usize)>) -> Vec<usize> {
    let mut label: Vec<usize> = Vec::new();
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant label.len() == i, i <= n,
            forall|j: int| 0 <= j < i ==> #[trigger] label[j] == j,
        decreases n - i,
    ))]
    while i < n {
        label.push(i);
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(local(label@, pairs@)); }
    let mut changed = true;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            label.len() == n, local(label@, pairs@),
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
                label.len() == n, local(label@, pairs@), k <= pairs.len(),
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
                proof! {
                    lemma_weight_lower(label@, b as int, label[a as int]);
                    lemma_copy_neighbor(label@, pairs@, k as int, a as int, b as int);
                }
                let v = label[a];
                label[b] = v;
                changed = true;
            } else if label[b] < label[a] {
                #[cfg(verus_keep_ghost)]
                proof! {
                    lemma_weight_lower(label@, a as int, label[b as int]);
                    lemma_copy_neighbor(label@, pairs@, k as int, b as int, a as int);
                }
                let v = label[b];
                label[a] = v;
                changed = true;
            }
            k += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! { lemma_weight_nonneg(label@); }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|a: int, b: int| 0 <= a < n && 0 <= b < n implies
            (#[trigger] connected(pairs@, a, b) <==> label[a] == label[b]) by {
            lemma_component(label@, pairs@, a, b);
        }
    }
    label
}

#[cfg(verus_keep_ghost)]
verus! {

proof fn lemma_push_membership<T>(s: Seq<T>, v: T)
    ensures
        s.no_duplicates() && !s.contains(v) ==> s.push(v).no_duplicates(),
        forall|x: T| #[trigger] s.push(v).contains(x) == (x == v || s.contains(x)),
{
    let appended = s.push(v);
    if s.no_duplicates() && !s.contains(v) {
        assert forall|j: int, k: int| 0 <= j < appended.len() && 0 <= k < appended.len() && j != k
            implies appended[j] != appended[k] by {
            if j == s.len() { assert(s.contains(s[k])); }
            if k == s.len() { assert(s.contains(s[j])); }
        }
    }
    assert forall|x: T| #[trigger] appended.contains(x) == (x == v || s.contains(x)) by {
        if appended.contains(x) {
            let j = choose|j: int| 0 <= j < appended.len() && appended[j] == x;
            if j < s.len() { assert(s[j] == x); }
        }
        if s.contains(x) {
            let j = choose|j: int| 0 <= j < s.len() && s[j] == x;
            assert(appended[j] == x);
        }
        assert(appended[s.len() as int] == v);
    }
}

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

/// No edge crosses the boundary of this set. Vertices are mathematical
/// integers. Isolated vertices count as their own connected components.
pub open spec fn closed(pairs: Seq<(usize, usize)>, side: ISet<int>) -> bool {
    forall|k: int| 0 <= k < pairs.len() ==>
        side.contains(#[trigger] pairs[k].0 as int) == side.contains(pairs[k].1 as int)
}

/// Undirected connectivity via cuts. verus/holds.rs proves this is equivalent
/// to existence of a finite walk along the input edges in either direction.
pub open spec fn connected(pairs: Seq<(usize, usize)>, a: int, b: int) -> bool {
    forall|side: ISet<int>| #[trigger] closed(pairs, side) ==> side.contains(a) == side.contains(b)
}

pub open spec fn blocked(pairs: Seq<(usize, usize)>, flight: Seq<bool>, a: int) -> bool {
    exists|b: int| 0 <= b < flight.len() && flight[b] && connected(pairs, a, b)
}

/// Every provisional label names a vertex in the same component. Even
/// before convergence, no assignment can merge disconnected components.
pub open spec fn local(label: Seq<usize>, pairs: Seq<(usize, usize)>) -> bool {
    forall|i: int| 0 <= i < label.len() ==> connected(pairs, i, #[trigger] label[i] as int)
}

proof fn lemma_copy_neighbor(label: Seq<usize>, pairs: Seq<(usize, usize)>, k: int, src: int, dst: int)
    requires
        local(label, pairs), 0 <= k < pairs.len(),
        0 <= src < label.len(), 0 <= dst < label.len(),
        (pairs[k].0 == src && pairs[k].1 == dst) || (pairs[k].1 == src && pairs[k].0 == dst),
    ensures local(label.update(dst, label[src]), pairs),
{
    assert(connected(pairs, src, label[src] as int));
    assert forall|side: ISet<int>| #[trigger] closed(pairs, side) implies
        side.contains(dst) == side.contains(label[src] as int) by {
        assert(side.contains(dst) == side.contains(src));
    }
    let next = label.update(dst, label[src]);
    assert forall|i: int| 0 <= i < next.len() implies connected(pairs, i, #[trigger] next[i] as int) by {
        if i != dst { assert(next[i] == label[i]); }
    }
}

proof fn lemma_component(label: Seq<usize>, pairs: Seq<(usize, usize)>, a: int, b: int)
    requires
        settled(label, pairs), local(label, pairs),
        0 <= a < label.len(), 0 <= b < label.len(),
        forall|k: int| 0 <= k < pairs.len() ==> #[trigger] pairs[k].0 < label.len() && pairs[k].1 < label.len(),
    ensures connected(pairs, a, b) <==> label[a] == label[b],
{
    if label[a] == label[b] {
        assert(connected(pairs, a, label[a] as int));
        assert(connected(pairs, b, label[b] as int));
        assert forall|side: ISet<int>| #[trigger] closed(pairs, side) implies
            side.contains(a) == side.contains(b) by { }
    } else {
        // The settled class itself witnesses a separating cut.
        let side = ISet::new(|i: int| 0 <= i < label.len() && label[i] == label[a]);
        assert(closed(pairs, side));
        assert(side.contains(a) && !side.contains(b));
    }
}

proof fn lemma_busy_exact(label: Seq<usize>, pairs: Seq<(usize, usize)>, flight: Seq<bool>, i: int)
    requires
        label.len() == flight.len(), 0 <= i < label.len(),
        forall|a: int, b: int| 0 <= a < label.len() && 0 <= b < label.len() ==>
            (#[trigger] connected(pairs, a, b) <==> label[a] == label[b]),
    ensures busy(label, flight, i) == blocked(pairs, flight, i),
{
    if busy(label, flight, i) {
        let f = choose|f: int| 0 <= f < label.len() && flight[f] && label[f] == label[i];
        assert(connected(pairs, i, f));
    }
    if blocked(pairs, flight, i) {
        let f = choose|f: int| 0 <= f < flight.len() && flight[f] && connected(pairs, i, f);
        assert(label[i] == label[f]);
    }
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
