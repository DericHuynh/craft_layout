//! Graph-level consequences of the exact contract of the shipped grouping loop.
//! Compile the very same module as tasks::commit_ready uses.
#![allow(unexpected_cfgs, dead_code)]
#![feature(proc_macro_hygiene)]
#![no_std]
extern crate alloc;
#[path = "../src/hold_groups.rs"]
pub mod hold_groups;

use hold_groups::*;
use vstd::prelude::*;

verus! {

/// An explicit witness, including the length-zero walk [a].
pub open spec fn walk(pairs: Seq<(usize, usize)>, path: Seq<int>, a: int, b: int) -> bool {
    &&& path.len() > 0
    &&& path[0] == a && path.last() == b
    &&& forall|i: int| 0 <= i < path.len() - 1 ==> meets(pairs, #[trigger] path[i], path[i+1])
}

pub open spec fn reachable(pairs: Seq<(usize, usize)>, a: int, b: int) -> bool {
    exists|path: Seq<int>| walk(pairs, path, a, b)
}

proof fn extend(pairs: Seq<(usize, usize)>, a: int, b: int, c: int)
    requires reachable(pairs, a, b), meets(pairs, b, c),
    ensures reachable(pairs, a, c),
{
    let path = choose|path: Seq<int>| walk(pairs, path, a, b);
    let next = path.push(c);
    assert forall|i: int| 0 <= i < next.len() - 1 implies
        meets(pairs, #[trigger] next[i], next[i+1]) by {
        if i < path.len() - 1 { assert(meets(pairs, path[i], path[i+1])); }
    }
    assert(walk(pairs, next, a, c));
}

proof fn stays_in_cut(pairs: Seq<(usize, usize)>, path: Seq<int>, a: int, b: int, side: ISet<int>)
    requires walk(pairs, path, a, b), closed(pairs, side),
    ensures side.contains(a) == side.contains(b),
    decreases path.len(),
{
    if path.len() > 1 {
        let prefix = path.drop_last();
        let x = prefix.last();
        assert forall|i: int| 0 <= i < prefix.len() - 1 implies
            meets(pairs, #[trigger] prefix[i], prefix[i+1]) by {
            assert(meets(pairs, path[i], path[i+1]));
        }
        stays_in_cut(pairs, prefix, a, x, side);
        assert(meets(pairs, path[path.len() - 2], path[path.len() - 1]));
        let k = choose|k: int| 0 <= k < pairs.len() &&
            ((pairs[k].0 == x && pairs[k].1 == b) || (pairs[k].0 == b && pairs[k].1 == x));
        assert(side.contains(pairs[k].0 as int) == side.contains(pairs[k].1 as int));
    }
}

/// No bound on the number of hops. Neither edge direction nor pair
/// order matters. This also handles isolated vertices and self-loops.
pub proof fn cut_iff_walk(pairs: Seq<(usize, usize)>, a: int, b: int)
    ensures connected(pairs, a, b) <==> reachable(pairs, a, b),
{
    if reachable(pairs, a, b) {
        let path = choose|path: Seq<int>| walk(pairs, path, a, b);
        assert forall|side: ISet<int>| #[trigger] closed(pairs, side) implies
            side.contains(a) == side.contains(b) by {
            stays_in_cut(pairs, path, a, b, side);
        }
    } else {
        let side = ISet::new(|v: int| reachable(pairs, a, v));
        assert forall|k: int| 0 <= k < pairs.len() implies
            side.contains(#[trigger] pairs[k].0 as int) == side.contains(pairs[k].1 as int) by {
            let (u, v) = (pairs[k].0 as int, pairs[k].1 as int);
            if reachable(pairs, a, u) { extend(pairs, a, u, v); }
            if reachable(pairs, a, v) { extend(pairs, a, v, u); }
        }
        assert(closed(pairs, side));
        assert(walk(pairs, seq![a], a, a));
        assert(side.contains(a) && !side.contains(b));
    }
}

/// Finishing work can only release more answers on a fixed graph.
/// Changing the in-flight status of *any* unreachable set has no effect.
pub proof fn independent_progress(pairs: Seq<(usize, usize)>, before: Seq<bool>, after: Seq<bool>, i: int)
    requires
        before.len() == after.len(), 0 <= i < before.len(),
        forall|j: int| 0 <= j < after.len() && #[trigger] reachable(pairs, i, j) && after[j] ==> before[j],
    ensures !blocked(pairs, before, i) ==> !blocked(pairs, after, i),
{
    if blocked(pairs, after, i) {
        let j = choose|j: int| 0 <= j < after.len() && after[j] && connected(pairs, i, j);
        cut_iff_walk(pairs, i, j);
        assert(before[j]);
        assert(blocked(pairs, before, i));
    }
}

} // verus!
