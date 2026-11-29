//! Retain the identity permutation implicitly until an edge moves a slot.
//!
//! Verified with Verus (`proofs/robust_order.rs`): the order is the identity
//! or the verified [`TopologicalOrder`], and its repair has the contract of
//! [`TopologicalOrder::repair_with_appended`], including the shortcut that
//! keeps the identity when capture reports no edge that fails to rise.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use alloc::vec::Vec;
use crate::batch_order::{Adjacency, RepairError, RepairScratch, RepairStats, TopologicalOrder};
#[cfg(verus_keep_ghost)]
use crate::batch_order::{explains, identity_positions, repair_premise, respects};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug, Default))]
pub(super) struct Order {
    vertices: usize,
    ranked: Option<TopologicalOrder>,
}

#[cfg(verus_keep_ghost)]
verus! {
impl Order {
    pub(crate) closed spec fn inv(&self) -> bool {
        match self.ranked {
            None => true,
            Some(ranked) => ranked.inv() && ranked.len() == self.vertices,
        }
    }

    pub(crate) closed spec fn is_identity(&self) -> bool { self.ranked is None }

    pub(crate) closed spec fn view_len(&self) -> int { self.vertices as int }

    /// Each vertex's position in the order.
    pub(crate) closed spec fn positions_view(&self) -> Seq<usize> {
        match self.ranked {
            None => identity_positions(self.vertices as int),
            Some(ranked) => ranked.positions_view(),
        }
    }

    /// The vertices in order.
    pub(crate) closed spec fn order_view(&self) -> Seq<usize> {
        match self.ranked {
            None => identity_positions(self.vertices as int),
            Some(ranked) => ranked.order_view(),
        }
    }
}

/// The old positions extended by the appended vertices in their own order.
pub(crate) open spec fn appended(positions: Seq<usize>, old_len: int, total: int) -> Seq<usize> {
    positions + Seq::new((total - old_len) as nat, |i: int| (old_len + i) as usize)
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Order {
    #[cfg_attr(verus_keep_ghost, verus_spec(len => ensures len as int == self.view_len()))]
    pub(super) fn len(&self) -> usize {
        self.vertices
    }

    /// Packing interprets an empty rank slice as the identity permutation.
    #[cfg_attr(verus_keep_ghost, verus_spec(positions =>
        ensures
            self.is_identity() ==> positions@.len() == 0,
            !self.is_identity() ==> positions@ == self.positions_view(),
    ))]
    pub(super) fn positions(&self) -> &[usize] {
        match &self.ranked {
            Some(ranked) => ranked.positions(),
            None => &[],
        }
    }

    /// Repair the order for `graph`, whose vertices extend the order's. The
    /// contract is that of [`TopologicalOrder::repair_with_appended`].
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires old(self).inv(), old(scratch).ready(),
        ensures
            final(scratch).ready(),
            result is Err ==> final(self).positions_view() == old(self).positions_view()
                && final(self).view_len() == old(self).view_len() && final(self).inv(),
            result is Err ==> {
                let g = graph.graph();
                let extended = appended(old(self).positions_view(), old(self).view_len(), g.len() as int);
                ||| result->Err_0 is WrongVertexCount && g.len() < old(self).view_len()
                ||| result->Err_0 is Allocation
                ||| g.len() >= old(self).view_len() && explains(result->Err_0, g, extended, backward@)
            },
            result is Ok ==> {
                let g = graph.graph();
                let extended = appended(old(self).positions_view(), old(self).view_len(), g.len() as int);
                &&& final(self).inv() && final(self).view_len() == g.len()
                &&& repair_premise(g, extended, backward@) ==> respects(g, final(self).positions_view())
            },
    ))]
    pub(super) fn repair_with_appended(
        &mut self,
        graph: &impl Adjacency,
        backward: &[(usize, usize)],
        scratch: &mut RepairScratch,
    ) -> Result<RepairStats, RepairError> {
        let total = graph.vertex_count();
        if total < self.vertices {
            return Err(RepairError::WrongVertexCount {
                expected: self.vertices,
                actual: total,
            });
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost old_len = self.vertices as int; let ghost g = graph.graph(); }
        let stats = match &mut self.ranked {
            Some(order) => match order.repair_with_appended(graph, backward, scratch) {
                Ok(stats) => stats,
                Err(error) => return Err(error),
            },
            // Capture has already checked every endpoint and collected every
            // edge whose old tail does not precede its old head.
            None if backward.is_empty() => {
                #[cfg(verus_keep_ghost)]
                proof! {
                    let extended = appended(identity_positions(old_len), old_len, total as int);
                    assert(extended =~= identity_positions(total as int));
                }
                RepairStats::default()
            }
            None => {
                let mut order = TopologicalOrder::empty();
                #[cfg(verus_keep_ghost)]
                proof! {
                    let none = Seq::<usize>::empty();
                    assert(appended(none, 0, total as int) =~= appended(identity_positions(old_len), old_len, total as int));
                }
                let stats = match order.repair_with_appended(graph, backward, scratch) {
                    Ok(stats) => stats,
                    Err(error) => return Err(error),
                };
                self.ranked = Some(order);
                stats
            }
        };
        self.vertices = total;
        Ok(stats)
    }
}

#[cfg(not(verus_keep_ghost))]
impl Order {
    /// The order from position `start`: an identity run, then ranked vertices.
    /// One of the two is empty.
    pub(super) fn parts(&self, start: usize) -> (core::ops::Range<usize>, &[usize]) {
        match &self.ranked {
            Some(ranked) => (0..0, &ranked.order()[start..]),
            None => (start..self.vertices, &[][..]),
        }
    }
}
