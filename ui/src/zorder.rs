//! Paint order of siblings by z-index, verified with Verus (`ui/proofs/
//! repaint.rs` includes this file).
//!
//! craft_ui's z-index model is deliberately simpler than CSS's stacking
//! contexts: every element orders only its own children, and `z_index`
//! works on any element (CSS ignores it on non-positioned boxes). A child
//! with a higher z paints after its lower siblings, with its whole subtree;
//! siblings with equal z keep tree order. So a descendant can never escape
//! its parent's layer, and nothing reorders across the tree.
//!
//! `z_order` lists child indices strictly increasing by `(z, index)`
//! (`by_key`): sorted by z, ties in tree order, each index once, and every
//! index (`z_order_is_a_stable_sort`).
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::memory::VecMemory;
#[allow(unused_imports)]
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {

/// `(z[a], a)` comes before `(z[b], b)`.
pub open spec fn before(z: Seq<i32>, a: int, b: int) -> bool {
    z[a] < z[b] || (z[a] == z[b] && a < b)
}

/// `order` lists indices into `z` strictly increasing by `(z, index)`.
pub open spec fn by_key(z: Seq<i32>, order: Seq<usize>) -> bool {
    &&& forall|k: int| 0 <= k < order.len() ==> (#[trigger] order[k]) < z.len()
    &&& forall|i: int, j: int| 0 <= i < j < order.len() ==> before(z, order[i] as int, order[j] as int)
}

/// Sorted by z, and equal z in tree order.
pub proof fn z_order_is_a_stable_sort(z: Seq<i32>, order: Seq<usize>, i: int, j: int)
    requires by_key(z, order), 0 <= i < j < order.len(),
    ensures z[order[i] as int] <= z[order[j] as int],
        z[order[i] as int] == z[order[j] as int] ==> order[i] < order[j],
        order[i] != order[j],
{
    assert(before(z, order[i] as int, order[j] as int));
}

} // verus!

/// Child indices in paint order: by z, ties in tree order.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(order =>
    ensures
        order@.len() == z@.len(),
        by_key(z@, order@),
        forall|c: usize| c < z@.len() ==> #[trigger] order@.contains(c),
    no_unwind
))]
pub fn z_order<M: VecMemory>(z: &[i32]) -> Vec<usize> {
    let mut order: Vec<usize> = M::empty();
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= z@.len(), order@.len() == i, by_key(z@, order@),
            forall|c: usize| c < i ==> #[trigger] order@.contains(c),
            forall|k: int| 0 <= k < order@.len() ==> (#[trigger] order@[k]) < i,
        decreases z@.len() - i,
    ))]
    while i < z.len() {
        // Append `i`, then move it down past every entry with a larger z:
        // every entry so far has a smaller index, so equal z stays before.
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before_seq = order@; }
        M::append(&mut order, i);
        let mut at = order.len() - 1;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                i < z@.len(), at < order@.len(), order@.len() == i + 1, order@[at as int] == i,
                forall|k: int| 0 <= k < order@.len() ==> (#[trigger] order@[k]) <= i,
                at > 0 ==> order@[at - 1] < i,
                order@.remove(at as int) == before_seq,
                // Entries after `at` all come after `i`.
                forall|k: int| at < k < order@.len() ==> before(z@, i as int, #[trigger] order@[k] as int),
                by_key(z@, before_seq), forall|k: int| 0 <= k < before_seq.len() ==> (#[trigger] before_seq[k]) < i,
            decreases at,
        ))]
        while at > 0 && z[order[at - 1]] > z[i] {
            let prev = order[at - 1];
            M::replace(&mut order, at, prev);
            M::replace(&mut order, at - 1, i);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(order@[at - 1] == i);
                assert(before(z@, i as int, prev as int));
                assert(order@.remove(at - 1) =~= before_seq) by {
                    assert forall|k: int| 0 <= k < before_seq.len() implies order@.remove(at - 1)[k] == before_seq[k] by {
                        if k < at - 1 { } else { }
                    }
                }
                if at > 1 {
                    assert(order@.remove(at - 1)[at - 2] == order@[at - 2]);
                    assert(before_seq[at - 2] < i);
                }
            }
            at = at - 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            inserted(z@, before_seq, order@, at as int, i);
            assert forall|c: usize| c < i + 1 implies #[trigger] order@.contains(c) by {
                if c < i { assert(before_seq.contains(c)); }
            }
            assert forall|k: int| 0 <= k < order@.len() implies (#[trigger] order@[k]) < i + 1 by {}
        }
        i += 1;
    }
    order
}

#[cfg(verus_keep_ghost)]
verus! {
/// Inserting `i` (larger than every index so far) at `at`, where nothing
/// before it has a larger z and everything after it comes after `i`,
/// keeps the order by key and adds `i`.
proof fn inserted(z: Seq<i32>, before_seq: Seq<usize>, order: Seq<usize>, at: int, i: usize)
    requires
        by_key(z, before_seq), i < z.len(), 0 <= at < order.len(), order.len() == before_seq.len() + 1,
        order[at] == i, order.remove(at) == before_seq,
        forall|k: int| 0 <= k < before_seq.len() ==> (#[trigger] before_seq[k]) < i,
        forall|k: int| at < k < order.len() ==> before(z, i as int, #[trigger] order[k] as int),
        at > 0 ==> z[order[at - 1] as int] <= z[i as int],
    ensures by_key(z, order), order.contains(i),
        forall|c: usize| #[trigger] before_seq.contains(c) ==> order.contains(c),
{
    assert forall|k: int| 0 <= k < order.len() implies (#[trigger] order[k]) < z.len() by {
        if k < at { assert(order[k] == before_seq[k]); } else if k > at { assert(order[k] == before_seq[k - 1]); }
    }
    assert forall|a: int, b: int| 0 <= a < b < order.len() implies before(z, order[a] as int, order[b] as int) by {
        if a == at {
        } else if b == at {
            // order[a] is before i: a smaller index with z at most z[i].
            assert(order[a] == before_seq[a]);
            if a < at - 1 {
                assert(before(z, before_seq[a] as int, before_seq[at - 1] as int));
                assert(order[at - 1] == before_seq[at - 1]);
            }
        } else {
            let a2 = if a < at { a } else { a - 1 };
            let b2 = if b < at { b } else { b - 1 };
            assert(order[a] == before_seq[a2] && order[b] == before_seq[b2]);
        }
    }
    assert(order[at] == i);
    assert forall|c: usize| #[trigger] before_seq.contains(c) implies order.contains(c) by {
        let k = choose|k: int| 0 <= k < before_seq.len() && before_seq[k] == c;
        if k < at { assert(order[k] == c); } else { assert(order[k + 1] == c); }
    }
}
} // verus!
