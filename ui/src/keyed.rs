//! Keyed list reconciliation: the moves that put a list's rows in order.
//!
//! A keyed list (`view::for_each`) keeps its rows' elements as one run of
//! its parent's children, ending just before the list's anchor. After a
//! change it keeps the rows of surviving keys, disposes the others, mounts
//! new rows before the anchor, and, when the run is out of order, sends the
//! moves `order_moves` lists: the wanted elements from last to first, each
//! moved before the one after it (the last before the anchor).
//!
//! Verified with Verus (`ui/proofs/repaint.rs`), over a model of the graph's
//! move (`moved`: take the element out, put it back before another child):
//!
//! * `order_moves` lists exactly those moves.
//! * `moves_order_run`: when the run holds exactly the wanted elements, in
//!   any order, the moves leave the children as the elements before the
//!   run, then the wanted elements in order, then the anchor and what
//!   follows it. Every other child keeps its place.
//! * `ordered_run_needs_no_move`: when the run's elements already appear in
//!   the wanted order, the run is the wanted order, so skipping the moves is
//!   right.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

use crate::memory::VecMemory;

#[cfg(verus_keep_ghost)]
verus! {
/// The moves for `wanted`: for each element from the last, the element and
/// the child to move it before (the anchor for the last).
pub open spec fn moves_for<E>(wanted: Seq<E>, anchor: E) -> Seq<(E, E)> {
    Seq::new(wanted.len(), |j: int| {
        let i = wanted.len() - 1 - j;
        (wanted[i], if j == 0 { anchor } else { wanted[i + 1] })
    })
}

/// The position of `x` in `s`.
pub open spec fn place<E>(s: Seq<E>, x: E) -> int {
    choose|i: int| 0 <= i < s.len() && s[i] == x
}

/// The graph's move: `x` leaves the children and is put back just before
/// `before`.
pub open spec fn moved<E>(children: Seq<E>, x: E, before: E) -> Seq<E> {
    let rest = children.remove(place(children, x));
    rest.insert(place(rest, before), x)
}

/// The children after `moves`, in order.
pub open spec fn apply<E>(children: Seq<E>, moves: Seq<(E, E)>) -> Seq<E>
    decreases moves.len(),
{
    if moves.len() == 0 { children } else { moved(apply(children, moves.drop_last()), moves.last().0, moves.last().1) }
}

proof fn place_found<E>(s: Seq<E>, x: E, i: int)
    requires s.no_duplicates(), 0 <= i < s.len(), s[i] == x,
    ensures place(s, x) == i,
{
    let p = place(s, x);
    assert(0 <= p < s.len() && s[p] == x);
}

/// One move: the next element of the wanted order joins the ordered tail of
/// the run.
proof fn move_step<E>(before: Seq<E>, rest: Seq<E>, tail: Seq<E>, after: Seq<E>, x: E, target: E)
    requires
        (before + rest + tail + after).no_duplicates(),
        rest.contains(x),
        // The tail's first element, or the anchor heading `after` when the
        // tail is empty.
        tail.len() > 0 ==> target == tail[0],
        tail.len() == 0 ==> after.len() > 0 && target == after[0],
    ensures ({
        let i = place(rest, x);
        let shorter = rest.remove(i);
        &&& 0 <= i < rest.len()
        &&& moved(before + rest + tail + after, x, target) == before + shorter + (seq![x] + tail) + after
        &&& (before + shorter + (seq![x] + tail) + after).no_duplicates()
    }),
{
    let all = before + rest + tail + after;
    let i = choose|i: int| 0 <= i < rest.len() && rest[i] == x;
    assert(all[before.len() + i] == x);
    place_found(all, x, before.len() + i);
    assert(rest.no_duplicates()) by {
        assert forall|a: int, b: int| 0 <= a < b < rest.len() implies rest[a] != rest[b] by {
            assert(all[before.len() + a] == rest[a] && all[before.len() + b] == rest[b]);
        }
    }
    place_found(rest, x, i);
    let shorter = rest.remove(i);
    let removed = all.remove(before.len() + i);
    assert(removed =~= before + shorter + tail + after);
    let at = (before.len() + shorter.len()) as int;
    assert(removed[at] == target);
    assert(removed.no_duplicates()) by {
        assert forall|a: int, b: int| 0 <= a < b < removed.len() implies removed[a] != removed[b] by {
            let pa = if a < before.len() + i { a } else { a + 1 };
            let pb = if b < before.len() + i { b } else { b + 1 };
            assert(removed[a] == all[pa] && removed[b] == all[pb]);
        }
    }
    place_found(removed, target, at);
    assert(removed.insert(at, x) =~= before + shorter + (seq![x] + tail) + after);
    let result = before + shorter + (seq![x] + tail) + after;
    assert(result.no_duplicates()) by {
        assert forall|a: int, b: int| 0 <= a < b < result.len() implies result[a] != result[b] by {
            // `result` is `removed` with `x` put back, and `x` is not in `removed`.
            let pa = if a < at { a } else if a == at { -1 } else { a - 1 };
            let pb = if b < at { b } else if b == at { -1 } else { b - 1 };
            if pa >= 0 && pb >= 0 {
                assert(result[a] == removed[pa] && result[b] == removed[pb]);
            } else {
                let other = if pa < 0 { pb } else { pa };
                let q = if other < before.len() + i { other } else { other + 1 };
                assert(removed[other] == all[q]);
                assert(q != before.len() + i);
            }
        }
    }
}

/// After the moves of the last `j` wanted elements, those elements end the
/// run in order, after the run's other elements in their order.
proof fn moves_suffix<E>(before: Seq<E>, run: Seq<E>, after: Seq<E>, wanted: Seq<E>, anchor: E, j: int)
    requires
        (before + run + after).no_duplicates(), wanted.no_duplicates(),
        after.len() > 0, after[0] == anchor,
        run.len() == wanted.len(),
        forall|x: E| run.contains(x) <==> wanted.contains(x),
        0 <= j <= wanted.len(),
    ensures exists|rest: Seq<E>| {
        &&& apply(before + run + after, moves_for(wanted, anchor).take(j))
            == before + rest + wanted.skip(wanted.len() - j) + after
        &&& (before + rest + wanted.skip(wanted.len() - j) + after).no_duplicates()
        &&& rest.len() == run.len() - j
        &&& forall|x: E| rest.contains(x) ==> run.contains(x) && !wanted.skip(wanted.len() - j).contains(x)
        &&& forall|x: E| run.contains(x) && !wanted.skip(wanted.len() - j).contains(x) ==> rest.contains(x)
    },
    decreases j,
{
    let n = wanted.len() as int;
    if j == 0 {
        assert(moves_for(wanted, anchor).take(0) =~= Seq::<(E, E)>::empty());
        assert(wanted.skip(n) =~= Seq::<E>::empty());
        assert(before + run + wanted.skip(n) + after =~= before + run + after);
        assert(apply(before + run + after, moves_for(wanted, anchor).take(0)) == before + run + after);
    } else {
        moves_suffix(before, run, after, wanted, anchor, j - 1);
        let tail = wanted.skip(n - (j - 1));
        let rest = choose|rest: Seq<E>| {
            &&& apply(before + run + after, moves_for(wanted, anchor).take(j - 1)) == before + rest + tail + after
            &&& (before + rest + tail + after).no_duplicates()
            &&& rest.len() == run.len() - (j - 1)
            &&& forall|x: E| rest.contains(x) ==> run.contains(x) && !tail.contains(x)
            &&& forall|x: E| run.contains(x) && !tail.contains(x) ==> rest.contains(x)
        };
        let i = n - j;
        let x = wanted[i];
        let target = if j == 1 { anchor } else { wanted[i + 1] };
        assert(!tail.contains(x)) by {
            if tail.contains(x) {
                let k = choose|k: int| 0 <= k < tail.len() && tail[k] == x;
                assert(wanted[n - (j - 1) + k] == x);
            }
        }
        assert(wanted.contains(x));
        assert(run.contains(x));
        assert(rest.contains(x));
        if j > 1 { assert(tail[0] == wanted[i + 1]); } else { assert(tail.len() == 0); }
        move_step(before, rest, tail, after, x, target);
        let shorter = rest.remove(place(rest, x));
        let moves = moves_for(wanted, anchor).take(j);
        assert(moves.drop_last() =~= moves_for(wanted, anchor).take(j - 1));
        assert(moves.last() == (x, target));
        assert(seq![x] + tail =~= wanted.skip(n - j));
        let longer = wanted.skip(n - j);
        assert forall|y: E| shorter.contains(y) implies run.contains(y) && !longer.contains(y) by {
            let k = choose|k: int| 0 <= k < shorter.len() && shorter[k] == y;
            let p = place(rest, x);
            let q = if k < p { k } else { k + 1 };
            assert(rest[q] == y);
            assert(rest.contains(y));
            assert(y != x) by {
                // `rest` has no duplicates and `x` sits at `p`, not at `q`.
                let all = before + rest + tail + after;
                assert(all[before.len() + q] == y && all[before.len() + p] == x);
            }
            if longer.contains(y) {
                let m = choose|m: int| 0 <= m < longer.len() && longer[m] == y;
                if m > 0 { assert(tail[m - 1] == y); }
            }
        }
        assert forall|y: E| run.contains(y) && !longer.contains(y) implies shorter.contains(y) by {
            assert(!tail.contains(y)) by {
                if tail.contains(y) {
                    let m = choose|m: int| 0 <= m < tail.len() && tail[m] == y;
                    assert(longer[m + 1] == y);
                }
            }
            assert(rest.contains(y));
            assert(y != x) by { assert(longer[0] == x); }
            let k = choose|k: int| 0 <= k < rest.len() && rest[k] == y;
            let p = place(rest, x);
            assert(k != p);
            let q = if k < p { k } else { k - 1 };
            assert(shorter[q] == y);
        }
        assert(before + shorter + (seq![x] + tail) + after =~= before + shorter + longer + after);
    }
}

/// The moves leave the wanted elements in order just before the anchor.
pub proof fn moves_order_run<E>(before: Seq<E>, run: Seq<E>, after: Seq<E>, wanted: Seq<E>, anchor: E)
    requires
        (before + run + after).no_duplicates(), wanted.no_duplicates(),
        after.len() > 0, after[0] == anchor,
        run.len() == wanted.len(),
        forall|x: E| run.contains(x) <==> wanted.contains(x),
    ensures apply(before + run + after, moves_for(wanted, anchor)) == before + wanted + after,
{
    let n = wanted.len() as int;
    moves_suffix(before, run, after, wanted, anchor, n);
    assert(moves_for(wanted, anchor).take(n) =~= moves_for(wanted, anchor));
    assert(wanted.skip(0) =~= wanted);
    let rest = choose|rest: Seq<E>| {
        &&& apply(before + run + after, moves_for(wanted, anchor).take(n)) == before + rest + wanted.skip(n - n) + after
        &&& (before + rest + wanted.skip(n - n) + after).no_duplicates()
        &&& rest.len() == run.len() - n
        &&& forall|x: E| rest.contains(x) ==> run.contains(x) && !wanted.skip(n - n).contains(x)
        &&& forall|x: E| run.contains(x) && !wanted.skip(n - n).contains(x) ==> rest.contains(x)
    };
    assert(rest.len() == 0);
    assert(rest =~= Seq::<E>::empty());
    assert(before + rest + wanted + after =~= before + wanted + after);
}

/// A run that holds exactly the wanted elements and lists them in the
/// wanted order is the wanted order: when the list sees its elements among
/// the children in order, it needs no move.
pub proof fn ordered_run_needs_no_move<E>(before: Seq<E>, run: Seq<E>, after: Seq<E>, wanted: Seq<E>)
    requires
        forall|x: E| run.contains(x) <==> wanted.contains(x),
        forall|x: E| #[trigger] before.contains(x) ==> !wanted.contains(x),
        forall|x: E| #[trigger] after.contains(x) ==> !wanted.contains(x),
        (before + run + after).filter(|x: E| wanted.contains(x)) == wanted,
    ensures run == wanted,
{
    let keep = |x: E| wanted.contains(x);
    Seq::<E>::filter_distributes_over_add(before + run, after, keep);
    Seq::<E>::filter_distributes_over_add(before, run, keep);
    assert(before.filter(keep) =~= Seq::<E>::empty()) by {
        before.filter_lemma(keep);
        if before.filter(keep).len() > 0 {
            let first = before.filter(keep)[0];
            assert(before.filter(keep).contains(first));
            before.lemma_filter_contains_rev(keep, first);
            assert(keep(first));
        }
    }
    assert(after.filter(keep) =~= Seq::<E>::empty()) by {
        after.filter_lemma(keep);
        if after.filter(keep).len() > 0 {
            let first = after.filter(keep)[0];
            assert(after.filter(keep).contains(first));
            after.lemma_filter_contains_rev(keep, first);
            assert(keep(first));
        }
    }
    filter_all(run, keep);
    assert(Seq::<E>::empty() + run.filter(keep) + Seq::<E>::empty() =~= run.filter(keep));
}

/// Filtering by a predicate every element meets keeps the sequence.
proof fn filter_all<E>(s: Seq<E>, keep: spec_fn(E) -> bool)
    requires forall|x: E| s.contains(x) ==> keep(x),
    ensures s.filter(keep) == s,
    decreases s.len(),
{
    reveal_with_fuel(Seq::filter, 1);
    if s.len() > 0 {
        let init = s.drop_last();
        assert forall|x: E| init.contains(x) implies keep(x) by {
            let k = choose|k: int| 0 <= k < init.len() && init[k] == x;
            assert(s[k] == x);
            assert(s.contains(x));
        }
        filter_all(init, keep);
        assert(s.contains(s.last())) by { assert(s[s.len() - 1] == s.last()); }
        assert(init.push(s.last()) =~= s);
    } else {
        assert(s =~= Seq::<E>::empty());
    }
}
}

/// The moves that order a keyed list's run: each wanted element from the
/// last, with the child to put it before (`moves_for`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures final(moves)@ == old(moves)@ + moves_for(wanted@, anchor),
    no_unwind
))]
pub fn order_moves<E: Copy, M: VecMemory>(wanted: &[E], anchor: E, moves: &mut Vec<(E, E)>) {
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost start = moves@; }
    let mut before = anchor;
    let mut j = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            j <= wanted@.len(),
            moves@ == start + moves_for(wanted@, anchor).take(j as int),
            j > 0 ==> before == wanted@[wanted@.len() - j],
            j == 0 ==> before == anchor,
        decreases wanted@.len() - j,
    ))]
    while j < wanted.len() {
        let el = wanted[wanted.len() - 1 - j];
        M::append(moves, (el, before));
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(moves_for(wanted@, anchor).take(j + 1) =~= moves_for(wanted@, anchor).take(j as int)
                .push(moves_for(wanted@, anchor)[j as int]));
        }
        before = el;
        j += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(moves_for(wanted@, anchor).take(wanted@.len() as int) =~= moves_for(wanted@, anchor)); }
}
