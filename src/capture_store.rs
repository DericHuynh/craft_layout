//! The scheduler's capture storage: the implementation of `CaptureStore`.
//!
//! Verified with Verus (`proofs/view.rs`): each method meets the
//! `CaptureStore` contract over the frame's task, queue and edge vectors.
//! Each recorded edge is also counted into the dependency rows through
//! `EdgeCount`; `BaseRows::count_edge` is verified to keep that count in
//! `proofs/robust_order.rs`.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
use core::marker::PhantomData;
use super::capture_graph::{CaptureError, CaptureStore, CaptureView, Task};
use crate::vec_memory::{FallibleVecMemory, VecMemory, try_append};
use crate::dependency_rows::{BaseRows, RowsError};

/// Counts each recorded edge into the dependency rows.
#[cfg(not(verus_keep_ghost))]
pub(crate) trait EdgeCount {
    fn begin_count<M: FallibleVecMemory + VecMemory>(&mut self, vertices: usize) -> Result<(), CaptureError>;
    fn count<M: FallibleVecMemory + VecMemory>(&mut self, producer: usize, edges: &[(usize, usize)]) -> Result<(), CaptureError>;
}

#[cfg(verus_keep_ghost)]
verus! {
/// Counts each recorded edge into the dependency rows.
pub(crate) trait EdgeCount {
    /// The counts are those of `edges`.
    spec fn rows_hold(&self, edges: Seq<(usize, usize)>) -> bool;
    /// The vertices counted over.
    spec fn limit(&self) -> int;

    /// Start counting a capture over `vertices` vertices.
    fn begin_count<M: FallibleVecMemory + VecMemory>(&mut self, vertices: usize) -> (result: Result<(), CaptureError>)
        ensures final(self).limit() == vertices, result is Ok ==> final(self).rows_hold(Seq::empty()),
        no_unwind;

    /// Count the last of `edges`, which leaves `producer`.
    fn count<M: FallibleVecMemory + VecMemory>(&mut self, producer: usize, edges: &[(usize, usize)]) -> (result: Result<(), CaptureError>)
        requires
            edges@.len() >= 1, edges@.last().0 == producer, (producer as int) < old(self).limit(),
            old(self).rows_hold(edges@.drop_last()),
        ensures final(self).limit() == old(self).limit(), result is Ok ==> final(self).rows_hold(edges@),
        no_unwind;
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
#[inline(always)]
fn capture_rows_error(error: RowsError) -> CaptureError {
    match error {
        RowsError::Capacity => CaptureError::Capacity,
        RowsError::InvalidGraph => CaptureError::InvalidGraph,
    }
}

#[cfg(verus_keep_ghost)]
verus! {
impl EdgeCount for BaseRows {
    closed spec fn rows_hold(&self, edges: Seq<(usize, usize)>) -> bool { self.counted(edges) }
    closed spec fn limit(&self) -> int { self.vertices as int }

    fn begin_count<M: FallibleVecMemory + VecMemory>(&mut self, vertices: usize) -> (result: Result<(), CaptureError>) {
        match self.begin::<M>(vertices) {
            Ok(()) => Ok(()),
            Err(error) => Err(capture_rows_error(error)),
        }
    }

    fn count<M: FallibleVecMemory + VecMemory>(&mut self, producer: usize, edges: &[(usize, usize)]) -> (result: Result<(), CaptureError>) {
        match self.count_edge::<M>(producer, edges) {
            Ok(()) => Ok(()),
            Err(error) => Err(capture_rows_error(error)),
        }
    }
}

/// The counts a `BaseRows` store keeps are `counted`, the premise of `pack`.
pub(crate) proof fn rows_hold_counted(rows: &BaseRows, edges: Seq<(usize, usize)>)
    ensures EdgeCount::rows_hold(rows, edges) == rows.counted(edges), EdgeCount::limit(rows) == rows.vertices as int,
{
}
}

#[cfg(not(verus_keep_ghost))]
impl EdgeCount for BaseRows {
    #[inline]
    fn begin_count<M: FallibleVecMemory + VecMemory>(&mut self, vertices: usize) -> Result<(), CaptureError> {
        self.begin::<M>(vertices).map_err(capture_rows_error)
    }

    #[inline]
    fn count<M: FallibleVecMemory + VecMemory>(&mut self, producer: usize, edges: &[(usize, usize)]) -> Result<(), CaptureError> {
        self.count_edge::<M>(producer, edges).map_err(capture_rows_error)
    }
}

/// The capture's task per vertex, its queue and its edges.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct CaptureState<'a, B, M> {
    pub(crate) tasks: &'a mut Vec<Option<Task>>,
    pub(crate) pending: &'a mut Vec<usize>,
    pub(crate) edges: &'a mut Vec<(usize, usize)>,
    pub(crate) base: &'a mut B,
    pub(crate) memory: PhantomData<M>,
}

#[cfg(verus_keep_ghost)]
verus! {
impl<'a, B: EdgeCount, M: FallibleVecMemory + VecMemory> CaptureView for CaptureState<'a, B, M> {
    closed spec fn tasks(&self) -> Seq<Option<Task>> { (*self.tasks)@ }
    closed spec fn pending(&self) -> Seq<usize> { (*self.pending)@ }
    closed spec fn edges(&self) -> Seq<(usize, usize)> { (*self.edges)@ }
    closed spec fn counts(&self) -> bool {
        (*self.base).rows_hold((*self.edges)@) && (*self.base).limit() == (*self.tasks)@.len()
    }
}
}

#[cfg(not(verus_keep_ghost))]
impl<B: EdgeCount, M: FallibleVecMemory + VecMemory> CaptureView for CaptureState<'_, B, M> {}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<'a, B: EdgeCount, M: FallibleVecMemory + VecMemory> CaptureStore for CaptureState<'a, B, M> {
    fn begin(&mut self, vertices: usize) -> Result<(), CaptureError> {
        M::clear(self.tasks);
        if !M::try_fill(self.tasks, vertices, None) {
            return Err(CaptureError::Capacity);
        }
        #[cfg(verus_keep_ghost)]
        proof! { assert(self.tasks@ =~= Seq::new(vertices as nat, |i: int| None::<Task>)); }
        M::clear(self.pending);
        M::clear(self.edges);
        self.base.begin_count::<M>(vertices)
    }

    #[inline]
    fn vertex_count(&self) -> usize {
        self.tasks.len()
    }

    #[inline]
    fn task(&self, vertex: usize) -> Option<Task> {
        self.tasks[vertex]
    }

    #[inline]
    fn pending_len(&self) -> usize {
        self.pending.len()
    }

    #[inline]
    fn pending_at(&self, index: usize) -> usize {
        self.pending[index]
    }

    #[inline]
    fn queue(&mut self, vertex: usize, task: Task) -> Result<(), CaptureError> {
        if !try_append::<usize, M>(self.pending, vertex) {
            return Err(CaptureError::Capacity);
        }
        self.tasks[vertex] = Some(task);
        Ok(())
    }

    #[inline]
    fn record(&mut self, producer: usize, reader: usize) -> Result<(), CaptureError> {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = self.edges@; }
        if !try_append::<(usize, usize), M>(self.edges, (producer, reader)) {
            return Err(CaptureError::Capacity);
        }
        #[cfg(verus_keep_ghost)]
        proof! { assert(self.edges@.drop_last() =~= before); }
        self.base.count::<M>(producer, self.edges.as_slice())
    }
}
