//! The order a capture queues slots in, as the back-edge search needs it.
//!
//! `capture_graph::capture` (checked in `proofs/view.rs`) ensures
//! `reach_order` of its queue, and `cycle_cut::back_edges` (checked in
//! `proofs/robust_order.rs`) requires it. Both roots read the predicate from
//! this file, so the capture's postcondition is the search's premise.
#![allow(unexpected_cfgs)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
/// Every edge's endpoints are below `n`.
pub open spec fn endpoints_below(es: Seq<(usize, usize)>, n: int) -> bool {
    forall|i: int| 0 <= i < es.len() ==> (#[trigger] es[i].0 as int) < n && (es[i].1 as int) < n
}

/// `order[i]` is read by an earlier slot of the order that is not ready.
pub open spec fn has_parent(order: Seq<usize>, ready: Seq<bool>, es: Seq<(usize, usize)>, i: int) -> bool {
    exists|j: int| 0 <= j < i && !ready[order[j] as int] && es.contains((order[i], order[j]))
}

/// The capture's queue: the roots first, then slots each read by an earlier
/// queued slot that is not ready; every reader of an edge is queued and not
/// ready.
pub open spec fn reach_order(order: Seq<usize>, roots: Seq<usize>, ready: Seq<bool>, es: Seq<(usize, usize)>, n: int) -> bool {
    &&& roots.len() <= order.len()
    &&& forall|i: int| 0 <= i < roots.len() ==> #[trigger] order[i] == roots[i]
    &&& forall|i: int| 0 <= i < order.len() ==> (#[trigger] order[i] as int) < n
    &&& forall|i: int| roots.len() <= i < order.len() ==> #[trigger] has_parent(order, ready, es, i)
    &&& forall|k: int| 0 <= k < es.len() ==> !ready[(#[trigger] es[k]).1 as int] && order.contains(es[k].1)
}
}
