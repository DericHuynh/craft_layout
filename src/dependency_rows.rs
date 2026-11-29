//! The base dependency rows of a captured schedule.
//!
//! Capture counts each producer's edges as it records them (`count_edge`).
//! `pack` then turns the counts and the edge list into compressed rows: a
//! counting sort that keeps each producer's readers in capture order, followed
//! by an in-place pass that drops a reader repeated next to itself. Graphs with
//! a handful of edges keep sparse rows instead. Either way row `p` is the
//! readers of `p`'s captured edges with adjacent repeats removed, and `pack`
//! reports exactly the edges that do not rise in the old order, which is the
//! premise of the order repair (`rows_meet_repair_premise` in `proofs/robust_order.rs`).
//!
//! Verified with Verus (`proofs/robust_order.rs`).
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use alloc::vec::Vec;
use crate::vec_memory::{FallibleVecMemory, VecMemory};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

// Sparse rows are for graphs with a handful of captured edges and many
// isolated slots. Promote immediately when capture exceeds that budget.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SPARSE_EDGE_LIMIT: usize = 32;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SPARSE_VERTEX_MIN: usize = 256;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowsError {
    /// Storage could not be reserved.
    Capacity,
    /// Sparse rows were asked to pack more edges than they hold.
    InvalidGraph,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
#[derive(Clone, Copy)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug))]
pub struct SparseRow {
    pub vertex: usize,
    pub start: usize,
    pub end: usize,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug, Default))]
pub struct BaseRows {
    pub vertices: usize,
    pub offsets: Vec<usize>,
    pub readers: Vec<usize>,
    pub sparse: Vec<SparseRow>,
}

#[cfg(verus_keep_ghost)]
verus! {
/// The readers of `p`'s edges, in capture order.
pub open spec fn row(es: Seq<(usize, usize)>, p: int) -> Seq<usize>
    decreases es.len(),
{
    if es.len() == 0 {
        Seq::empty()
    } else {
        let init = row(es.drop_last(), p);
        if es.last().0 as int == p { init.push(es.last().1) } else { init }
    }
}

/// The number of edges whose producer is below `p`.
pub open spec fn below(es: Seq<(usize, usize)>, p: int) -> int
    decreases p,
{
    if p <= 0 { 0 } else { below(es, p - 1) + row(es, p - 1).len() }
}

/// `s` without an element that repeats the one before it.
pub open spec fn dedup(s: Seq<usize>) -> Seq<usize>
    decreases s.len(),
{
    if s.len() == 0 {
        s
    } else {
        let d = dedup(s.drop_last());
        if s.len() >= 2 && s[s.len() - 2] == s.last() { d } else { d.push(s.last()) }
    }
}

/// Where the packed row of `p` starts.
pub open spec fn packed_below(es: Seq<(usize, usize)>, p: int) -> int
    decreases p,
{
    if p <= 0 { 0 } else { packed_below(es, p - 1) + dedup(row(es, p - 1)).len() }
}

/// The graph that `pack` builds from the captured edges.
pub open spec fn packed_graph(es: Seq<(usize, usize)>, n: int) -> Seq<Seq<usize>> {
    Seq::new(n as nat, |p: int| dedup(row(es, p)))
}

/// A vertex's old rank. New vertices follow the old order in vertex order.
pub open spec fn ext(positions: Seq<usize>, v: int) -> int {
    if v < positions.len() { positions[v] as int } else { v }
}

/// `backward` lists exactly the edges of `g` that do not rise under `positions`.
pub open spec fn reports(g: Seq<Seq<usize>>, positions: Seq<usize>, backward: Seq<(usize, usize)>) -> bool {
    &&& forall|u: int, k: int| 0 <= u < g.len() && 0 <= k < g[u].len()
        && ext(positions, u) >= ext(positions, #[trigger] g[u][k] as int)
        ==> backward.contains((u as usize, g[u][k]))
    &&& forall|i: int| 0 <= i < backward.len() ==> {
        let e = #[trigger] backward[i];
        &&& (e.0 as int) < g.len() && g[e.0 as int].contains(e.1)
        &&& ext(positions, e.0 as int) >= ext(positions, e.1 as int)
    }
}

pub open spec fn edges_below(es: Seq<(usize, usize)>, n: int) -> bool {
    forall|i: int| 0 <= i < es.len() ==> (#[trigger] es[i].0 as int) < n && (es[i].1 as int) < n
}

pub open spec fn producers_below(es: Seq<(usize, usize)>, n: int) -> bool {
    forall|i: int| 0 <= i < es.len() ==> (#[trigger] es[i].0 as int) < n
}

/// The sparse row of `v`, or none.
pub open spec fn sparse_row(rows: Seq<SparseRow>, readers: Seq<usize>, v: int) -> Seq<usize> {
    if exists|i: int| 0 <= i < rows.len() && (#[trigger] rows[i]).vertex as int == v {
        let i = choose|i: int| 0 <= i < rows.len() && (#[trigger] rows[i]).vertex as int == v;
        readers.subrange(rows[i].start as int, rows[i].end as int)
    } else {
        Seq::empty()
    }
}

impl BaseRows {
    /// The counts agree with the captured edges `es`.
    pub open spec fn counted(&self, es: Seq<(usize, usize)>) -> bool {
        &&& producers_below(es, self.vertices as int)
        &&& if self.offsets@.len() == 0 {
            es.len() <= 32
        } else {
            &&& self.offsets@.len() == self.vertices + 1
            &&& forall|p: int| 0 <= p < self.vertices ==> #[trigger] self.offsets@[p] == row(es, p).len()
            &&& self.offsets@[self.vertices as int] == 0
        }
    }

    pub open spec fn well_formed(&self) -> bool {
        if self.offsets@.len() != 0 {
            &&& self.offsets@.len() == self.vertices + 1
            &&& self.offsets@[self.vertices as int] as int == self.readers@.len()
            &&& forall|p: int| 0 <= p < self.vertices ==> #[trigger] self.offsets@[p] <= self.offsets@[p + 1]
            &&& forall|p: int| 0 <= p <= self.vertices ==> (#[trigger] self.offsets@[p] as int) <= self.readers@.len()
        } else {
            &&& forall|i: int, j: int| 0 <= i < j < self.sparse@.len()
                ==> (#[trigger] self.sparse@[i]).vertex < (#[trigger] self.sparse@[j]).vertex
            &&& forall|i: int| 0 <= i < self.sparse@.len() ==> {
                let row = #[trigger] self.sparse@[i];
                &&& row.vertex < self.vertices && row.start <= row.end && (row.end as int) <= self.readers@.len()
            }
        }
    }

    /// The rows as a graph over `vertices`.
    pub open spec fn rows(&self) -> Seq<Seq<usize>> {
        if self.offsets@.len() != 0 {
            Seq::new(self.vertices as nat, |p: int| self.readers@.subrange(self.offsets@[p] as int, self.offsets@[p + 1] as int))
        } else {
            Seq::new(self.vertices as nat, |v: int| sparse_row(self.sparse@, self.readers@, v))
        }
    }
}

pub proof fn row_len(es: Seq<(usize, usize)>, p: int)
    ensures row(es, p).len() <= es.len(),
    decreases es.len(),
{
    if es.len() > 0 { row_len(es.drop_last(), p); }
}

/// Appending an edge appends its reader to its producer's row.
pub proof fn row_step(es: Seq<(usize, usize)>, j: int, p: int)
    requires 0 <= j < es.len(),
    ensures row(es.subrange(0, j + 1), p)
        == if es[j].0 as int == p { row(es.subrange(0, j), p).push(es[j].1) } else { row(es.subrange(0, j), p) },
{
    let s = es.subrange(0, j + 1);
    assert(s.drop_last() =~= es.subrange(0, j));
    assert(s.last() == es[j]);
}

/// A prefix's row is a prefix of the row.
pub proof fn row_prefix(es: Seq<(usize, usize)>, j: int, p: int)
    requires 0 <= j <= es.len(),
    ensures
        row(es.subrange(0, j), p).len() <= row(es, p).len(),
        row(es.subrange(0, j), p) == row(es, p).subrange(0, row(es.subrange(0, j), p).len() as int),
    decreases es.len(),
{
    if j == es.len() {
        assert(es.subrange(0, j) =~= es);
        assert(row(es, p).subrange(0, row(es, p).len() as int) =~= row(es, p));
    } else {
        let init = es.drop_last();
        assert(es.subrange(0, j) =~= init.subrange(0, j));
        row_prefix(init, j, p);
        let c = row(init.subrange(0, j), p).len() as int;
        if es.last().0 as int == p {
            assert(row(es, p).subrange(0, c) =~= row(init, p).subrange(0, c));
        }
    }
}

/// Edge `j`'s reader sits in its producer's row after the edges before it.
proof fn row_at(es: Seq<(usize, usize)>, j: int)
    requires 0 <= j < es.len(),
    ensures ({
        let p = es[j].0 as int;
        let c = row(es.subrange(0, j), p).len() as int;
        &&& c < row(es, p).len()
        &&& row(es, p)[c] == es[j].1
        &&& row(es.subrange(0, j + 1), p).len() == c + 1
    }),
{
    let p = es[j].0 as int;
    row_step(es, j, p);
    row_prefix(es, j + 1, p);
    let c = row(es.subrange(0, j), p).len() as int;
    assert(row(es.subrange(0, j + 1), p)[c] == es[j].1);
}

/// A row with no edge of its producer is empty.
pub proof fn row_absent(es: Seq<(usize, usize)>, p: int)
    requires forall|i: int| 0 <= i < es.len() ==> (#[trigger] es[i]).0 as int != p,
    ensures row(es, p).len() == 0,
    decreases es.len(),
{
    if es.len() > 0 {
        let init = es.drop_last();
        assert forall|i: int| 0 <= i < init.len() implies (#[trigger] init[i]).0 as int != p by { assert(init[i] == es[i]); }
        row_absent(init, p);
        assert(es.last() == es[es.len() - 1]);
    }
}

pub proof fn row_bounded(es: Seq<(usize, usize)>, p: int, n: int)
    requires edges_below(es, n),
    ensures forall|k: int| 0 <= k < row(es, p).len() ==> (#[trigger] row(es, p)[k] as int) < n,
    decreases es.len(),
{
    if es.len() > 0 {
        let init = es.drop_last();
        assert(edges_below(init, n)) by {
            assert forall|i: int| 0 <= i < init.len() implies (#[trigger] init[i].0 as int) < n && (init[i].1 as int) < n by {
                assert(init[i] == es[i]);
            }
        }
        row_bounded(init, p, n);
        assert(es.last() == es[es.len() - 1]);
        assert forall|k: int| 0 <= k < row(es, p).len() implies (#[trigger] row(es, p)[k] as int) < n by {
            if k < row(init, p).len() { assert(row(es, p)[k] == row(init, p)[k]); }
        }
    }
}

pub proof fn below_mono(es: Seq<(usize, usize)>, p: int, q: int)
    requires 0 <= p <= q,
    ensures below(es, p) <= below(es, q),
    decreases q - p,
{
    if p < q { below_mono(es, p, q - 1); }
}

proof fn below_push(es: Seq<(usize, usize)>, p: int)
    requires es.len() > 0, p >= 0,
    ensures below(es, p) == below(es.drop_last(), p) + (if (es.last().0 as int) < p { 1int } else { 0 }),
    decreases p,
{
    if p > 0 { below_push(es, p - 1); }
}

/// Every edge has a producer below `n`, so `below(n)` counts them all.
pub proof fn below_total(es: Seq<(usize, usize)>, n: int)
    requires producers_below(es, n), n >= 0,
    ensures below(es, n) == es.len(),
    decreases es.len(),
{
    if es.len() == 0 {
        below_zero(es, n);
    } else {
        let init = es.drop_last();
        assert(producers_below(init, n)) by {
            assert forall|i: int| 0 <= i < init.len() implies (#[trigger] init[i].0 as int) < n by { assert(init[i] == es[i]); }
        }
        below_total(init, n);
        below_push(es, n);
        assert(es.last() == es[es.len() - 1]);
    }
}

proof fn below_zero(es: Seq<(usize, usize)>, p: int)
    requires es.len() == 0,
    ensures below(es, p) == 0,
    decreases p,
{
    if p > 0 { below_zero(es, p - 1); }
}

proof fn dedup_len(s: Seq<usize>)
    ensures dedup(s).len() <= s.len(),
    decreases s.len(),
{
    if s.len() > 0 { dedup_len(s.drop_last()); }
}

/// Taking one more element keeps or appends it.
proof fn dedup_step(s: Seq<usize>, k: int)
    requires 0 <= k < s.len(),
    ensures dedup(s.subrange(0, k + 1))
        == if k >= 1 && s[k - 1] == s[k] { dedup(s.subrange(0, k)) } else { dedup(s.subrange(0, k)).push(s[k]) },
{
    let t = s.subrange(0, k + 1);
    assert(t.drop_last() =~= s.subrange(0, k));
    assert(t.last() == s[k]);
    if k >= 1 { assert(t[t.len() - 2] == s[k - 1]); }
}

proof fn dedup_bounded(s: Seq<usize>, n: int)
    requires forall|k: int| 0 <= k < s.len() ==> (#[trigger] s[k] as int) < n,
    ensures forall|k: int| 0 <= k < dedup(s).len() ==> (#[trigger] dedup(s)[k] as int) < n,
    decreases s.len(),
{
    if s.len() > 0 {
        let init = s.drop_last();
        assert forall|k: int| 0 <= k < init.len() implies (#[trigger] init[k] as int) < n by { assert(init[k] == s[k]); }
        dedup_bounded(init, n);
        assert(s.last() == s[s.len() - 1]);
        assert forall|k: int| 0 <= k < dedup(s).len() implies (#[trigger] dedup(s)[k] as int) < n by {
            if k < dedup(init).len() { assert(dedup(s)[k] == dedup(init)[k]); }
        }
    }
}

proof fn packed_le(es: Seq<(usize, usize)>, p: int)
    requires p >= 0,
    ensures packed_below(es, p) <= below(es, p), packed_below(es, p) >= 0,
    decreases p,
{
    if p > 0 {
        packed_le(es, p - 1);
        dedup_len(row(es, p - 1));
    }
}

}

#[cfg(verus_keep_ghost)]
verus! {
#[inline(always)]
fn rank(positions: &[usize], vertex: usize) -> (r: usize)
    ensures r as int == ext(positions@, vertex as int),
{
    if vertex < positions.len() { positions[vertex] } else { vertex }
}
}

#[cfg(not(verus_keep_ghost))]
#[inline(always)]
fn rank(positions: &[usize], vertex: usize) -> usize {
    positions.get(vertex).copied().unwrap_or(vertex)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        result is Ok ==> final(values)@.len() == len && forall|i: int| 0 <= i < len ==> #[trigger] final(values)@[i] == value,
))]
pub(crate) fn refill(values: &mut Vec<usize>, len: usize, value: usize) -> Result<(), RowsError> {
    values.clear();
    if values.try_reserve_exact(len).is_err() {
        return Err(RowsError::Capacity);
    }
    values.resize(len, value);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|i: int| 0 <= i < len implies #[trigger] values@[i] == value by {
            assert(vstd::pervasive::cloned(value, values@[i]));
        }
    }
    Ok(())
}

/// `refill` through the storage boundary, which cannot unwind.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        result is Ok ==> final(values)@.len() == len && forall|i: int| 0 <= i < len ==> #[trigger] final(values)@[i] == value,
    no_unwind
))]
pub(crate) fn refill_with<M: FallibleVecMemory + VecMemory>(values: &mut Vec<usize>, len: usize, value: usize) -> Result<(), RowsError> {
    M::clear(values);
    if !M::try_fill(values, len, value) {
        return Err(RowsError::Capacity);
    }
    Ok(())
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result is Ok ==> final(values)@ == old(values)@.push(value),
))]
#[inline(always)]
fn push<T>(values: &mut Vec<T>, value: T) -> Result<(), RowsError> {
    if values.try_reserve(1).is_err() {
        return Err(RowsError::Capacity);
    }
    values.push(value);
    Ok(())
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl BaseRows {
    /// Start counting a capture over `vertices` slots.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures
            final(self).vertices == vertices,
            result is Ok ==> final(self).counted(Seq::empty()),
        no_unwind
    ))]
    pub(crate) fn begin<M: FallibleVecMemory + VecMemory>(&mut self, vertices: usize) -> Result<(), RowsError> {
        self.vertices = vertices;
        M::clear(&mut self.offsets);
        M::clear(&mut self.sparse);
        if vertices < SPARSE_VERTEX_MIN {
            let count = match vertices.checked_add(1) {
                Some(count) => count,
                None => return Err(RowsError::Capacity),
            };
            if let Err(error) = refill_with::<M>(&mut self.offsets, count, 0) {
                return Err(error);
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|p: int| 0 <= p < vertices implies #[trigger] self.offsets@[p] == row(Seq::<(usize, usize)>::empty(), p).len() by {}
            }
        }
        Ok(())
    }

    /// Count the last edge of `captured`, which capture has just recorded.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires
            captured@.len() >= 1, captured@.last().0 == producer, (producer as int) < old(self).vertices,
            old(self).counted(captured@.drop_last()),
        ensures
            final(self).vertices == old(self).vertices,
            result is Ok ==> final(self).counted(captured@),
        no_unwind
    ))]
    pub(crate) fn count_edge<M: FallibleVecMemory + VecMemory>(&mut self, producer: usize, captured: &[(usize, usize)]) -> Result<(), RowsError> {
        #[cfg(verus_keep_ghost)]
        proof! {
            let es = captured@;
            assert(producers_below(es, self.vertices as int)) by {
                assert forall|i: int| 0 <= i < es.len() implies (#[trigger] es[i].0 as int) < self.vertices by {
                    if i < es.len() - 1 { assert(es.drop_last()[i] == es[i]); }
                }
            }
        }
        #[cfg(verus_keep_ghost)]
        let total = captured.len();
        if producer < self.offsets.len() {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(total as int == captured@.len());
                row_len(captured@.drop_last(), producer as int);
                assert(captured@.drop_last().len() < captured@.len());
                assert(self.offsets@.len() != 0);
                assert(self.offsets@[producer as int] == row(captured@.drop_last(), producer as int).len());
            }
            self.offsets[producer] = self.offsets[producer] + 1;
            #[cfg(verus_keep_ghost)]
            proof! {
                let es = captured@;
                assert forall|p: int| 0 <= p < self.vertices implies #[trigger] self.offsets@[p] == row(es, p).len() by {}
            }
        } else if captured.len() > SPARSE_EDGE_LIMIT {
            if let Err(error) = self.promote::<M>(captured) {
                return Err(error);
            }
        }
        Ok(())
    }

    /// Count `edges` afresh over `vertices` slots.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires producers_below(edges@, vertices as int),
        ensures
            final(self).vertices == vertices,
            result is Ok ==> final(self).counted(edges@),
    ))]
    pub(crate) fn recount<M: FallibleVecMemory + VecMemory>(&mut self, vertices: usize, edges: &[(usize, usize)])
        -> Result<(), RowsError>
    {
        if let Err(error) = self.begin::<M>(vertices) {
            return Err(error);
        }
        let mut index = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                index <= edges@.len(), self.vertices == vertices, producers_below(edges@, vertices as int),
                self.counted(edges@.subrange(0, index as int)),
            decreases edges@.len() - index,
        ))]
        while index < edges.len() {
            let producer = edges[index].0;
            #[cfg(verus_keep_ghost)]
            proof! {
                let prefix = edges@.subrange(0, index + 1);
                assert(prefix.drop_last() =~= edges@.subrange(0, index as int));
                assert(prefix.last() == edges@[index as int]);
                assert(edges@[index as int].0 as int == producer as int);
            }
            if let Err(error) = self.count_edge::<M>(producer, &edges[..index + 1]) {
                return Err(error);
            }
            index += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! { assert(edges@.subrange(0, edges@.len() as int) =~= edges@); }
        Ok(())
    }

    /// Count every captured edge once, before capture switches to rows.
    #[cold]
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires producers_below(captured@, old(self).vertices as int),
        ensures
            final(self).vertices == old(self).vertices,
            result is Ok ==> final(self).counted(captured@) && final(self).offsets@.len() != 0,
        no_unwind
    ))]
    fn promote<M: FallibleVecMemory + VecMemory>(&mut self, captured: &[(usize, usize)]) -> Result<(), RowsError> {
        // The prefix has no degree counts yet. Count it exactly once
        // before subsequent captures take the ordinary CSR path.
        let vertices = self.vertices;
        count_rows_with::<M>(&mut self.offsets, vertices, captured)
    }

    /// The readers of `vertex`.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(readers =>
        requires self.well_formed(), vertex < self.vertices,
        ensures readers@ == self.rows()[vertex as int],
    ))]
    pub(crate) fn successors(&self, vertex: usize) -> &[usize] {
        if !self.offsets.is_empty() {
            return &self.readers[self.offsets[vertex]..self.offsets[vertex + 1]];
        }
        match self.find_sparse(vertex) {
            Some(index) => {
                let row = &self.sparse[index];
                &self.readers[row.start..row.end]
            }
            None => {
                #[cfg(verus_keep_ghost)]
                proof! { assert(self.rows()[vertex as int] =~= Seq::<usize>::empty()); }
                &[]
            }
        }
    }

    /// The sparse row of `vertex`, by binary search over the rising vertices.
    #[cfg_attr(verus_keep_ghost, verus_spec(found =>
        requires self.offsets@.len() == 0, self.well_formed(),
        ensures
            found matches Some(i) ==> i < self.sparse@.len() && self.sparse@[i as int].vertex == vertex,
            found is None ==> forall|i: int| 0 <= i < self.sparse@.len() ==> (#[trigger] self.sparse@[i]).vertex != vertex,
    ))]
    fn find_sparse(&self, vertex: usize) -> Option<usize> {
        let mut low = 0;
        let mut high = self.sparse.len();
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                self.offsets@.len() == 0, self.well_formed(), low <= high <= self.sparse@.len(),
                forall|i: int| 0 <= i < low ==> (#[trigger] self.sparse@[i]).vertex < vertex,
                forall|i: int| high <= i < self.sparse@.len() ==> (#[trigger] self.sparse@[i]).vertex > vertex,
            decreases high - low,
        ))]
        while low < high {
            let middle = low + (high - low) / 2;
            let found = self.sparse[middle].vertex;
            if found == vertex {
                return Some(middle);
            }
            if found < vertex {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        None
    }

    /// Pack the counted capture into rows and report the edges that do not
    /// rise under `positions`, the old ranks.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires old(self).counted(edges@), edges_below(edges@, old(self).vertices as int),
        ensures
            final(self).vertices == old(self).vertices,
            result is Ok ==> {
                &&& final(self).well_formed()
                &&& final(self).rows() == packed_graph(edges@, old(self).vertices as int)
                &&& reports(final(self).rows(), positions@, final(backward)@)
                &&& forall|u: int, k: int| 0 <= u < final(self).rows().len() && 0 <= k < final(self).rows()[u].len()
                    ==> (#[trigger] final(self).rows()[u][k] as int) < old(self).vertices
            },
    ))]
    pub(crate) fn pack(
        &mut self,
        edges: &[(usize, usize)],
        positions: &[usize],
        backward: &mut Vec<(usize, usize)>,
    ) -> Result<(), RowsError> {
        if self.offsets.is_empty() {
            let result = self.pack_sparse(edges, positions, backward);
            #[cfg(verus_keep_ghost)]
            proof! { if result is Ok { packed_closed(edges@, self.vertices as int); } }
            return result;
        }
        let vertices = self.vertices;
        prefix_sums(&mut self.offsets, vertices, edges);
        refill(&mut self.readers, edges.len(), 0)?;
        // Capture records each producer's degree at its own index. The
        // prefix sum is its end; stable reverse scatter leaves its start.
        scatter(&mut self.offsets, &mut self.readers, vertices, edges);
        let result = compact(&mut self.offsets, &mut self.readers, vertices, edges, positions, backward);
        #[cfg(verus_keep_ghost)]
        proof! { if result is Ok { packed_closed(edges@, vertices as int); } }
        result
    }

    /// Sparse rows: visit the producers in rising order, each with its readers
    /// in capture order.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires old(self).offsets@.len() == 0, edges_below(edges@, old(self).vertices as int),
        ensures
            final(self).vertices == old(self).vertices && final(self).offsets@.len() == 0,
            result is Ok ==> {
                &&& final(self).well_formed()
                &&& final(self).rows() == packed_graph(edges@, old(self).vertices as int)
                &&& reports(final(self).rows(), positions@, final(backward)@)
            },
    ))]
    fn pack_sparse(
        &mut self,
        edges: &[(usize, usize)],
        positions: &[usize],
        backward: &mut Vec<(usize, usize)>,
    ) -> Result<(), RowsError> {
        if edges.len() > SPARSE_EDGE_LIMIT {
            return Err(RowsError::InvalidGraph);
        }
        self.readers.clear();
        if self.readers.try_reserve_exact(edges.len()).is_err() {
            return Err(RowsError::Capacity);
        }
        self.sparse.clear();
        if self.sparse.try_reserve_exact(edges.len()).is_err() {
            return Err(RowsError::Capacity);
        }
        backward.clear();
        let vertices = self.vertices;
        sparse_rows(&mut self.readers, &mut self.sparse, vertices, edges, positions, backward)
    }
}

#[cfg(verus_keep_ghost)]
verus! {
/// Sparse rows for the producers below `bound`, then row `v`'s readers among
/// the first `i` edges, written from `start` on.
#[verifier::opaque]
pub open spec fn sparse_progress(sparse: Seq<SparseRow>, readers: Seq<usize>, backward: Seq<(usize, usize)>,
    es: Seq<(usize, usize)>, positions: Seq<usize>, n: int, bound: int, v: int, i: int, start: int) -> bool
{
    let d = dedup(row(es.subrange(0, i), v));
    &&& 0 <= bound <= v <= n && 0 <= i <= es.len() && 0 <= start
    &&& readers.len() == start + d.len()
    &&& forall|m: int| 0 <= m < d.len() ==> readers[start + m] == #[trigger] d[m]
    &&& forall|a: int, b: int| 0 <= a < b < sparse.len() ==> (#[trigger] sparse[a]).vertex < (#[trigger] sparse[b]).vertex
    &&& forall|a: int| 0 <= a < sparse.len() ==> {
        let r = #[trigger] sparse[a];
        &&& (r.vertex as int) < bound && r.start <= r.end && (r.end as int) <= start
        &&& readers.subrange(r.start as int, r.end as int) == dedup(row(es, r.vertex as int))
    }
    &&& forall|q: int| 0 <= q < bound && row(es, q).len() > 0
        ==> exists|a: int| 0 <= a < sparse.len() && (#[trigger] sparse[a]).vertex as int == q
    &&& forall|q: int| bound <= q < v ==> #[trigger] row(es, q).len() == 0
    &&& forall|q: int, m: int| 0 <= q < bound && 0 <= m < dedup(row(es, q)).len()
        && ext(positions, q) >= ext(positions, #[trigger] dedup(row(es, q))[m] as int)
        ==> backward.contains((q as usize, dedup(row(es, q))[m]))
    &&& forall|m: int| 0 <= m < d.len() && ext(positions, v) >= ext(positions, #[trigger] d[m] as int)
        ==> backward.contains((v as usize, d[m]))
    &&& forall|j: int| 0 <= j < backward.len() ==> {
        let e = #[trigger] backward[j];
        &&& (e.0 as int) < n && ext(positions, e.0 as int) >= ext(positions, e.1 as int)
        &&& ((e.0 as int) < bound && dedup(row(es, e.0 as int)).contains(e.1)) || (e.0 as int == v && d.contains(e.1))
    }
}

proof fn sparse_begin(es: Seq<(usize, usize)>, positions: Seq<usize>, n: int)
    requires n >= 0,
    ensures sparse_progress(Seq::empty(), Seq::empty(), Seq::empty(), es, positions, n, 0, 0, 0, 0),
{
    reveal(sparse_progress);
    assert(es.subrange(0, 0) =~= Seq::<(usize, usize)>::empty());
}

/// Producers from `bound` up to `v` have no edges.
proof fn sparse_skip(sparse: Seq<SparseRow>, readers: Seq<usize>, backward: Seq<(usize, usize)>,
    es: Seq<(usize, usize)>, positions: Seq<usize>, n: int, bound: int, v: int)
    requires
        sparse_progress(sparse, readers, backward, es, positions, n, bound, bound, 0, readers.len() as int),
        bound <= v <= n,
        forall|j: int| 0 <= j < es.len() && bound <= (#[trigger] es[j]).0 ==> es[j].0 as int >= v,
    ensures sparse_progress(sparse, readers, backward, es, positions, n, bound, v, 0, readers.len() as int),
{
    reveal(sparse_progress);
    assert(es.subrange(0, 0) =~= Seq::<(usize, usize)>::empty());
    assert forall|q: int| bound <= q < v implies #[trigger] row(es, q).len() == 0 by {
        assert forall|j: int| 0 <= j < es.len() implies (#[trigger] es[j]).0 as int != q by {}
        row_absent(es, q);
    }
}

/// With no producer left at or above `bound`, every row is done.
proof fn sparse_all(sparse: Seq<SparseRow>, readers: Seq<usize>, backward: Seq<(usize, usize)>,
    es: Seq<(usize, usize)>, positions: Seq<usize>, n: int, bound: int)
    requires sparse_progress(sparse, readers, backward, es, positions, n, bound, n, 0, readers.len() as int),
    ensures sparse_progress(sparse, readers, backward, es, positions, n, n, n, 0, readers.len() as int),
{
    reveal(sparse_progress);
    assert(es.subrange(0, 0) =~= Seq::<(usize, usize)>::empty());
    assert forall|q: int| 0 <= q < n && row(es, q).len() > 0
        implies exists|a: int| 0 <= a < sparse.len() && (#[trigger] sparse[a]).vertex as int == q by {
        if q >= bound { assert(row(es, q).len() == 0); }
    }
    assert forall|q: int, m: int| 0 <= q < n && 0 <= m < dedup(row(es, q)).len()
        && ext(positions, q) >= ext(positions, #[trigger] dedup(row(es, q))[m] as int)
        implies backward.contains((q as usize, dedup(row(es, q))[m])) by {
        if q >= bound {
            assert(row(es, q).len() == 0);
            assert(row(es, q) =~= Seq::<usize>::empty());
        }
    }
    assert forall|j: int| 0 <= j < backward.len() implies {
        let e = #[trigger] backward[j];
        &&& (e.0 as int) < n && ext(positions, e.0 as int) >= ext(positions, e.1 as int)
        &&& ((e.0 as int) < n && dedup(row(es, e.0 as int)).contains(e.1))
            || (e.0 as int == n && dedup(row(es.subrange(0, 0), n)).contains(e.1))
    } by {}
}

/// Scanning edge `i` for row `v`.
proof fn sparse_scan(sparse: Seq<SparseRow>, readers: Seq<usize>, backward: Seq<(usize, usize)>,
    next_readers: Seq<usize>, next_backward: Seq<(usize, usize)>,
    es: Seq<(usize, usize)>, positions: Seq<usize>, n: int, bound: int, v: int, i: int, start: int,
    previous: Option<usize>)
    requires
        sparse_progress(sparse, readers, backward, es, positions, n, bound, v, i, start),
        0 <= i < es.len(), v < n,
        previous == (if row(es.subrange(0, i), v).len() == 0 { None } else { Some(row(es.subrange(0, i), v).last()) }),
        ({
            let keep = es[i].0 as int == v && previous != Some(es[i].1);
            &&& keep ==> next_readers == readers.push(es[i].1)
            &&& !keep ==> next_readers == readers
            &&& keep && ext(positions, v) >= ext(positions, es[i].1 as int) ==> next_backward == backward.push((v as usize, es[i].1))
            &&& !(keep && ext(positions, v) >= ext(positions, es[i].1 as int)) ==> next_backward == backward
        }),
    ensures
        sparse_progress(sparse, next_readers, next_backward, es, positions, n, bound, v, i + 1, start),
        ({
            let r = row(es.subrange(0, i + 1), v);
            (if es[i].0 as int == v && previous != Some(es[i].1) { Some(es[i].1) } else { previous })
                == (if r.len() == 0 { None } else { Some(r.last()) })
        }),
{
    reveal(sparse_progress);
    let r0 = row(es.subrange(0, i), v);
    let d0 = dedup(r0);
    row_step(es, i, v);
    let r1 = row(es.subrange(0, i + 1), v);
    let d1 = dedup(r1);
    let keep = es[i].0 as int == v && previous != Some(es[i].1);
    if es[i].0 as int == v {
        assert(r1 == r0.push(es[i].1));
        assert(r1.drop_last() =~= r0);
        if r0.len() >= 1 { assert(r1[r1.len() - 2] == r0.last()); }
        if keep { assert(d1 == d0.push(es[i].1)); } else { assert(d1 == d0); }
    } else {
        assert(d1 == d0);
    }
    assert forall|a: int| 0 <= a < sparse.len() implies {
        let r = #[trigger] sparse[a];
        &&& (r.vertex as int) < bound && r.start <= r.end && (r.end as int) <= start
        &&& next_readers.subrange(r.start as int, r.end as int) == dedup(row(es, r.vertex as int))
    } by {
        let r = sparse[a];
        assert(next_readers.subrange(r.start as int, r.end as int) =~= readers.subrange(r.start as int, r.end as int));
    }
    assert forall|m: int| 0 <= m < d1.len() implies next_readers[start + m] == #[trigger] d1[m] by {
        if m < d0.len() { assert(d1[m] == d0[m]); }
    }
    assert forall|m: int| 0 <= m < d1.len() && ext(positions, v) >= ext(positions, #[trigger] d1[m] as int)
        implies next_backward.contains((v as usize, d1[m])) by {
        if m < d0.len() {
            assert(d1[m] == d0[m]);
            let j = choose|j: int| 0 <= j < backward.len() && backward[j] == (v as usize, d0[m]);
            assert(next_backward[j] == backward[j]);
        } else {
            assert(next_backward[next_backward.len() - 1] == (v as usize, es[i].1));
        }
    }
    assert forall|q: int, m: int| 0 <= q < bound && 0 <= m < dedup(row(es, q)).len()
        && ext(positions, q) >= ext(positions, #[trigger] dedup(row(es, q))[m] as int)
        implies next_backward.contains((q as usize, dedup(row(es, q))[m])) by {
        let j = choose|j: int| 0 <= j < backward.len() && backward[j] == (q as usize, dedup(row(es, q))[m]);
        assert(next_backward[j] == backward[j]);
    }
    assert forall|j: int| 0 <= j < next_backward.len() implies {
        let e = #[trigger] next_backward[j];
        &&& (e.0 as int) < n && ext(positions, e.0 as int) >= ext(positions, e.1 as int)
        &&& ((e.0 as int) < bound && dedup(row(es, e.0 as int)).contains(e.1)) || (e.0 as int == v && d1.contains(e.1))
    } by {
        if j < backward.len() {
            assert(next_backward[j] == backward[j]);
            let e = backward[j];
            if e.0 as int == v && d0.contains(e.1) {
                let m = choose|m: int| 0 <= m < d0.len() && d0[m] == e.1;
                assert(d1[m] == d0[m]);
            }
        } else {
            assert(d1[d1.len() - 1] == es[i].1);
        }
    }
}

/// Close row `v` once every edge is scanned.
proof fn sparse_close(sparse: Seq<SparseRow>, readers: Seq<usize>, backward: Seq<(usize, usize)>,
    es: Seq<(usize, usize)>, positions: Seq<usize>, n: int, bound: int, v: int, start: int, row_entry: SparseRow)
    requires
        sparse_progress(sparse, readers, backward, es, positions, n, bound, v, es.len() as int, start),
        v < n, row_entry.vertex as int == v, row_entry.start as int == start, row_entry.end as int == readers.len(),
    ensures
        sparse_progress(sparse.push(row_entry), readers, backward, es, positions, n, v + 1, v + 1, 0, readers.len() as int),
{
    reveal(sparse_progress);
    assert(es.subrange(0, es.len() as int) =~= es);
    let d = dedup(row(es, v));
    assert(es.subrange(0, 0) =~= Seq::<(usize, usize)>::empty());
    let next = sparse.push(row_entry);
    assert(readers.subrange(start, readers.len() as int) =~= d);
    assert forall|q: int| 0 <= q < v + 1 && row(es, q).len() > 0
        implies exists|a: int| 0 <= a < next.len() && (#[trigger] next[a]).vertex as int == q by {
        if q < bound {
            let a = choose|a: int| 0 <= a < sparse.len() && (#[trigger] sparse[a]).vertex as int == q;
            assert(next[a] == sparse[a]);
        } else if q < v {
            assert(row(es, q).len() == 0);
        } else {
            assert(next[sparse.len() as int].vertex as int == q);
        }
    }
    assert forall|a: int, b: int| 0 <= a < b < next.len() implies (#[trigger] next[a]).vertex < (#[trigger] next[b]).vertex by {
        if b < sparse.len() { assert(next[a] == sparse[a] && next[b] == sparse[b]); } else { assert(next[a] == sparse[a]); }
    }
    assert forall|a: int| 0 <= a < next.len() implies {
        let r = #[trigger] next[a];
        &&& (r.vertex as int) < v + 1 && r.start <= r.end && (r.end as int) <= readers.len()
        &&& readers.subrange(r.start as int, r.end as int) == dedup(row(es, r.vertex as int))
    } by {
        if a < sparse.len() { assert(next[a] == sparse[a]); }
    }
    assert forall|q: int, m: int| 0 <= q < v + 1 && 0 <= m < dedup(row(es, q)).len()
        && ext(positions, q) >= ext(positions, #[trigger] dedup(row(es, q))[m] as int)
        implies backward.contains((q as usize, dedup(row(es, q))[m])) by {
        if bound <= q < v { assert(row(es, q).len() == 0); }
    }
    assert forall|j: int| 0 <= j < backward.len() implies {
        let e = #[trigger] backward[j];
        &&& (e.0 as int) < n && ext(positions, e.0 as int) >= ext(positions, e.1 as int)
        &&& ((e.0 as int) < v + 1 && dedup(row(es, e.0 as int)).contains(e.1))
            || (e.0 as int == v + 1 && dedup(row(es.subrange(0, 0), v + 1)).contains(e.1))
    } by {}
}

/// The finished sparse rows are the packed graph, with an exact report.
proof fn sparse_end(sparse: Seq<SparseRow>, readers: Seq<usize>, backward: Seq<(usize, usize)>,
    es: Seq<(usize, usize)>, positions: Seq<usize>, n: int, start: int)
    requires sparse_progress(sparse, readers, backward, es, positions, n, n, n, 0, start),
    ensures
        forall|a: int, b: int| 0 <= a < b < sparse.len() ==> (#[trigger] sparse[a]).vertex < (#[trigger] sparse[b]).vertex,
        forall|a: int| 0 <= a < sparse.len() ==> {
            let r = #[trigger] sparse[a];
            &&& (r.vertex as int) < n && r.start <= r.end && (r.end as int) <= readers.len()
        },
        Seq::new(n as nat, |v: int| sparse_row(sparse, readers, v)) == packed_graph(es, n),
        reports(packed_graph(es, n), positions, backward),
{
    reveal(sparse_progress);
    assert(es.subrange(0, 0) =~= Seq::<(usize, usize)>::empty());
    let g = packed_graph(es, n);
    let built = Seq::new(n as nat, |v: int| sparse_row(sparse, readers, v));
    assert forall|v: int| 0 <= v < n implies #[trigger] built[v] == g[v] by {
        if exists|a: int| 0 <= a < sparse.len() && (#[trigger] sparse[a]).vertex as int == v {
            let a = choose|a: int| 0 <= a < sparse.len() && (#[trigger] sparse[a]).vertex as int == v;
            assert(sparse[a].vertex as int == v);
        } else {
            assert(row(es, v).len() == 0);
            assert(row(es, v) =~= Seq::<usize>::empty());
            assert(dedup(row(es, v)) =~= Seq::<usize>::empty());
        }
    }
    assert(built =~= g);
    assert forall|u: int, k: int| 0 <= u < g.len() && 0 <= k < g[u].len()
        && ext(positions, u) >= ext(positions, #[trigger] g[u][k] as int)
        implies backward.contains((u as usize, g[u][k])) by {}
    assert forall|j: int| 0 <= j < backward.len() implies {
        let e = #[trigger] backward[j];
        &&& (e.0 as int) < g.len() && g[e.0 as int].contains(e.1)
        &&& ext(positions, e.0 as int) >= ext(positions, e.1 as int)
    } by {
        let e = backward[j];
        if e.0 as int == n { assert(dedup(row(es.subrange(0, 0), n)).len() == 0); }
    }
}
}

/// Build sparse rows producer by producer, in rising order. Each round finds
/// the least producer at or above `bound`, then takes its readers in capture
/// order without adjacent repeats.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires
        old(readers)@.len() == 0, old(sparse)@.len() == 0, old(backward)@.len() == 0,
        edges_below(edges@, vertices as int),
    ensures
        result is Ok ==> {
            &&& forall|a: int, b: int| 0 <= a < b < final(sparse)@.len()
                ==> (#[trigger] final(sparse)@[a]).vertex < (#[trigger] final(sparse)@[b]).vertex
            &&& forall|a: int| 0 <= a < final(sparse)@.len() ==> {
                let r = #[trigger] final(sparse)@[a];
                &&& r.vertex < vertices && r.start <= r.end && (r.end as int) <= final(readers)@.len()
            }
            &&& Seq::new(vertices as nat, |v: int| sparse_row(final(sparse)@, final(readers)@, v)) == packed_graph(edges@, vertices as int)
            &&& reports(packed_graph(edges@, vertices as int), positions@, final(backward)@)
        },
))]
#[cfg_attr(not(verus_keep_ghost), allow(unused_variables))]
fn sparse_rows(
    readers: &mut Vec<usize>,
    sparse: &mut Vec<SparseRow>,
    vertices: usize,
    edges: &[(usize, usize)],
    positions: &[usize],
    backward: &mut Vec<(usize, usize)>,
) -> Result<(), RowsError> {
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost es = edges@; let ghost n = vertices as int; }
    #[cfg(verus_keep_ghost)]
    proof! {
        sparse_begin(es, positions@, n);
        assert(sparse@ =~= Seq::<SparseRow>::empty());
        assert(readers@ =~= Seq::<usize>::empty());
        assert(backward@ =~= Seq::<(usize, usize)>::empty());
    }
    let mut bound = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            es == edges@, n == vertices, bound <= vertices, edges_below(es, n),
            sparse_progress(sparse@, readers@, backward@, es, positions@, n, bound as int, bound as int, 0, readers@.len() as int),
        decreases vertices - bound,
    ))]
    while bound < vertices {
        // The least producer at or above `bound`.
        let mut next: Option<usize> = None;
        let mut index = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                es == edges@, n == vertices, index <= es.len(), edges_below(es, n), bound < vertices,
                next is None ==> forall|j: int| 0 <= j < index ==> (#[trigger] es[j]).0 < bound,
                next matches Some(x) ==> bound <= x < vertices
                    && (exists|j: int| 0 <= j < index && (#[trigger] es[j]).0 == x)
                    && forall|j: int| 0 <= j < index && bound <= (#[trigger] es[j]).0 ==> es[j].0 >= x,
            decreases es.len() - index,
        ))]
        while index < edges.len() {
            let producer = edges[index].0;
            let better = match next {
                None => true,
                Some(least) => producer < least,
            };
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost prior = next; }
            if producer >= bound && better {
                next = Some(producer);
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(es[index as int].0 == producer && (producer as int) < n);
                let updated = producer >= bound && (prior is None || producer < prior->Some_0);
                if updated {
                    assert(next == Some(producer));
                    assert(exists|j: int| 0 <= j < index + 1 && (#[trigger] es[j]).0 == producer) by {
                        assert(es[index as int].0 == producer);
                    }
                    assert forall|j: int| 0 <= j < index + 1 && bound <= (#[trigger] es[j]).0 implies es[j].0 >= producer by {
                        if j < index && prior is Some { assert(es[j].0 >= prior->Some_0); }
                    }
                } else {
                    assert(next == prior);
                    if prior is Some {
                        let x = prior->Some_0;
                        let j = choose|j: int| 0 <= j < index && (#[trigger] es[j]).0 == x;
                        assert(es[j].0 == x);
                        assert(exists|j: int| 0 <= j < index + 1 && (#[trigger] es[j]).0 == x);
                        assert forall|j: int| 0 <= j < index + 1 && bound <= (#[trigger] es[j]).0 implies es[j].0 >= x by {}
                    } else {
                        assert forall|j: int| 0 <= j < index + 1 implies (#[trigger] es[j]).0 < bound by {}
                    }
                }
            }
            index += 1;
        }
        match next {
            None => {
                #[cfg(verus_keep_ghost)]
                proof! {
                    sparse_skip(sparse@, readers@, backward@, es, positions@, n, bound as int, n);
                    sparse_all(sparse@, readers@, backward@, es, positions@, n, bound as int);
                }
                bound = vertices;
            }
            Some(vertex) => {
                #[cfg(verus_keep_ghost)]
                proof! { sparse_skip(sparse@, readers@, backward@, es, positions@, n, bound as int, vertex as int); }
                let start = readers.len();
                let from = rank(positions, vertex);
                let mut previous: Option<usize> = None;
                let mut index = 0;
                #[cfg(verus_keep_ghost)]
                proof! { assert(es.subrange(0, 0) =~= Seq::<(usize, usize)>::empty()); }
                #[cfg_attr(verus_keep_ghost, verus_spec(
                    invariant
                        es == edges@, n == vertices, index <= es.len(), edges_below(es, n),
                        bound <= vertex < vertices, from == ext(positions@, vertex as int),
                        previous == (if row(es.subrange(0, index as int), vertex as int).len() == 0 { None }
                            else { Some(row(es.subrange(0, index as int), vertex as int).last()) }),
                        sparse_progress(sparse@, readers@, backward@, es, positions@, n, bound as int, vertex as int,
                            index as int, start as int),
                    decreases es.len() - index,
                ))]
                while index < edges.len() {
                    let (producer, reader) = edges[index];
                    #[cfg(verus_keep_ghost)]
                    proof_decl! { let ghost prior_readers = readers@; let ghost prior_backward = backward@; let ghost prior = previous; }
                    let keep = producer == vertex && previous != Some(reader);
                    if keep {
                        readers.push(reader);
                        previous = Some(reader);
                        if from >= rank(positions, reader) {
                            push(backward, (vertex, reader))?;
                        }
                    }
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        sparse_scan(sparse@, prior_readers, prior_backward, readers@, backward@, es, positions@, n,
                            bound as int, vertex as int, index as int, start as int, prior);
                    }
                    index += 1;
                }
                let end = readers.len();
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost prior_sparse = sparse@; }
                sparse.push(SparseRow { vertex, start, end });
                #[cfg(verus_keep_ghost)]
                proof! {
                    sparse_close(prior_sparse, readers@, backward@, es, positions@, n, bound as int, vertex as int,
                        start as int, SparseRow { vertex, start, end });
                }
                bound = vertex + 1;
            }
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! { sparse_end(sparse@, readers@, backward@, es, positions@, n, readers@.len() as int); }
    Ok(())
}

/// Count each producer's edges into `offsets`, with a trailing zero.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires producers_below(edges@, vertices as int),
    ensures result is Ok ==> {
        &&& final(offsets)@.len() == vertices + 1
        &&& forall|p: int| 0 <= p < vertices ==> #[trigger] final(offsets)@[p] == row(edges@, p).len()
        &&& final(offsets)@[vertices as int] == 0
    },
))]
pub(crate) fn count_rows(offsets: &mut Vec<usize>, vertices: usize, edges: &[(usize, usize)]) -> Result<(), RowsError> {
    let count = match vertices.checked_add(1) {
        Some(count) => count,
        None => return Err(RowsError::Capacity),
    };
    refill(offsets, count, 0)?;
    tally(offsets, vertices, edges);
    Ok(())
}

/// `count_rows` through the storage boundary, which cannot unwind.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires producers_below(edges@, vertices as int),
    ensures result is Ok ==> {
        &&& final(offsets)@.len() == vertices + 1
        &&& forall|p: int| 0 <= p < vertices ==> #[trigger] final(offsets)@[p] == row(edges@, p).len()
        &&& final(offsets)@[vertices as int] == 0
    },
    no_unwind
))]
pub(crate) fn count_rows_with<M: FallibleVecMemory + VecMemory>(offsets: &mut Vec<usize>, vertices: usize,
    edges: &[(usize, usize)]) -> Result<(), RowsError>
{
    let count = match vertices.checked_add(1) {
        Some(count) => count,
        None => return Err(RowsError::Capacity),
    };
    if let Err(error) = refill_with::<M>(offsets, count, 0) {
        return Err(error);
    }
    tally(offsets, vertices, edges);
    Ok(())
}

/// Count each producer's edges into zeroed `offsets`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires
        producers_below(edges@, vertices as int), old(offsets)@.len() == vertices + 1,
        forall|p: int| 0 <= p <= vertices ==> #[trigger] old(offsets)@[p] == 0,
    ensures
        final(offsets)@.len() == vertices + 1,
        forall|p: int| 0 <= p < vertices ==> #[trigger] final(offsets)@[p] == row(edges@, p).len(),
        final(offsets)@[vertices as int] == 0,
    no_unwind
))]
fn tally(offsets: &mut Vec<usize>, vertices: usize, edges: &[(usize, usize)]) {
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost es = edges@; let ghost n = vertices as int; }
    #[cfg(verus_keep_ghost)]
    proof! { assert(es.subrange(0, 0) =~= Seq::<(usize, usize)>::empty()); }
    let mut index = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            es == edges@, n == vertices, producers_below(es, n), index <= es.len(),
            offsets@.len() == n + 1,
            forall|p: int| 0 <= p <= n ==> #[trigger] offsets@[p] == row(es.subrange(0, index as int), p).len(),
        decreases es.len() - index,
    ))]
    while index < edges.len() {
        let producer = edges[index].0;
        #[cfg(verus_keep_ghost)]
        proof! {
            row_step(es, index as int, producer as int);
            row_len(es.subrange(0, index as int), producer as int);
        }
        offsets[producer] = offsets[producer] + 1;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|p: int| 0 <= p <= n implies #[trigger] offsets@[p] == row(es.subrange(0, index + 1), p).len() by {
                row_step(es, index as int, p);
            }
        }
        index += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(es.subrange(0, es.len() as int) =~= es);
        row_absent(es, n);
    }
}

/// Turn per-producer counts into row ends.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires
        old(offsets)@.len() == vertices + 1,
        forall|p: int| 0 <= p < vertices ==> #[trigger] old(offsets)@[p] == row(edges@, p).len(),
        old(offsets)@[vertices as int] == 0,
        producers_below(edges@, vertices as int),
    ensures
        final(offsets)@.len() == vertices + 1,
        forall|p: int| 0 <= p < vertices ==> #[trigger] final(offsets)@[p] == below(edges@, p + 1),
        final(offsets)@[vertices as int] == edges@.len(),
))]
#[cfg_attr(not(verus_keep_ghost), allow(unused_variables))]
pub(crate) fn prefix_sums(offsets: &mut Vec<usize>, vertices: usize, edges: &[(usize, usize)]) {
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost es = edges@; }
    #[cfg(verus_keep_ghost)]
    let total = edges.len();
    #[cfg(verus_keep_ghost)]
    proof! {
        below_total(es, vertices as int);
        assert(total as int == es.len());
        assert(below(es, 0) == 0);
        if vertices > 0 { assert(below(es, 1) == row(es, 0).len()); }
    }
    let mut vertex = 1;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            es == edges@, offsets@.len() == vertices + 1, 1 <= vertex <= vertices + 1,
            below(es, vertices as int) == es.len(), es.len() <= usize::MAX,
            forall|p: int| 0 <= p < vertex && p < vertices ==> #[trigger] offsets@[p] == below(es, p + 1),
            forall|p: int| vertex <= p < vertices ==> #[trigger] offsets@[p] == row(es, p).len(),
            vertex <= vertices ==> offsets@[vertices as int] == 0,
            vertex == vertices + 1 ==> offsets@[vertices as int] == es.len(),
            vertices == 0 ==> offsets@[0] == 0,
            vertices > 0 && vertex == 1 ==> offsets@[0] == row(es, 0).len(),
        decreases vertices + 1 - vertex,
    ))]
    while vertex < offsets.len() {
        #[cfg(verus_keep_ghost)]
        proof! {
            if vertex == 1 && vertices > 0 { assert(below(es, 1) == row(es, 0).len()); }
            below_mono(es, vertex as int, vertices as int);
            if vertex < vertices { below_mono(es, vertex + 1, vertices as int); }
        }
        offsets[vertex] = offsets[vertex] + offsets[vertex - 1];
        vertex += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        if vertices == 0 { below_zero_len(es); }
    }
}

#[cfg(verus_keep_ghost)]
verus! {
proof fn below_zero_len(es: Seq<(usize, usize)>)
    requires producers_below(es, 0),
    ensures es.len() == 0,
{
    if es.len() > 0 { assert((es[0].0 as int) < 0); }
}

proof fn packed_closed(es: Seq<(usize, usize)>, n: int)
    requires edges_below(es, n),
    ensures forall|u: int, k: int| 0 <= u < packed_graph(es, n).len() && 0 <= k < packed_graph(es, n)[u].len()
        ==> (#[trigger] packed_graph(es, n)[u][k] as int) < n,
{
    assert forall|u: int, k: int| 0 <= u < packed_graph(es, n).len() && 0 <= k < packed_graph(es, n)[u].len()
        implies (#[trigger] packed_graph(es, n)[u][k] as int) < n by {
        row_bounded(es, u, n);
        dedup_bounded(row(es, u), n);
    }
}
}

/// Place each edge's reader in its producer's row, keeping capture order.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires
        old(offsets)@.len() == vertices + 1, old(readers)@.len() == edges@.len(),
        forall|p: int| 0 <= p < vertices ==> #[trigger] old(offsets)@[p] == below(edges@, p + 1),
        old(offsets)@[vertices as int] == edges@.len(),
        producers_below(edges@, vertices as int),
    ensures
        final(offsets)@.len() == vertices + 1, final(readers)@.len() == edges@.len(),
        forall|p: int| 0 <= p < vertices ==> #[trigger] final(offsets)@[p] == below(edges@, p),
        final(offsets)@[vertices as int] == edges@.len(),
        forall|p: int, k: int| 0 <= p < vertices && 0 <= k < row(edges@, p).len()
            ==> final(readers)@[below(edges@, p) + k] == #[trigger] row(edges@, p)[k],
))]
#[cfg_attr(not(verus_keep_ghost), allow(unused_variables))]
pub(crate) fn scatter(offsets: &mut Vec<usize>, readers: &mut Vec<usize>, vertices: usize, edges: &[(usize, usize)]) {
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost es = edges@; }
    #[cfg(verus_keep_ghost)]
    proof! {
        below_total(es, vertices as int);
        assert(es.subrange(0, es.len() as int) =~= es);
    }
    let mut index = edges.len();
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            es == edges@, offsets@.len() == vertices + 1, readers@.len() == es.len(), index <= es.len(),
            producers_below(es, vertices as int), below(es, vertices as int) == es.len(),
            forall|p: int| 0 <= p < vertices
                ==> #[trigger] offsets@[p] == below(es, p) + row(es.subrange(0, index as int), p).len(),
            offsets@[vertices as int] == es.len(),
            forall|p: int| 0 <= p < vertices ==> row(es.subrange(0, index as int), p).len() <= #[trigger] row(es, p).len(),
            forall|p: int, k: int| 0 <= p < vertices && row(es.subrange(0, index as int), p).len() <= k < row(es, p).len()
                ==> readers@[below(es, p) + k] == #[trigger] row(es, p)[k],
        decreases index,
    ))]
    while index > 0 {
        index -= 1;
        let (producer, reader) = edges[index];
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost c = row(es.subrange(0, index as int), producer as int).len() as int; }
        #[cfg(verus_keep_ghost)]
        proof! {
            row_at(es, index as int);
            assert(es[index as int].0 == producer);
            assert(offsets@[producer as int] == below(es, producer as int) + row(es.subrange(0, index + 1), producer as int).len());
            assert(row(es.subrange(0, index + 1), producer as int).len() == c + 1);
            below_mono(es, 0, producer as int);
            assert(below(es, 0) == 0);
            below_mono(es, producer + 1, vertices as int);
            assert(below(es, producer + 1) == below(es, producer as int) + row(es, producer as int).len());
        }
        offsets[producer] = offsets[producer] - 1;
        readers[offsets[producer]] = reader;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|p: int| 0 <= p < vertices implies
                #[trigger] offsets@[p] == below(es, p) + row(es.subrange(0, index as int), p).len() by {
                row_step(es, index as int, p);
            }
            assert forall|p: int| 0 <= p < vertices implies
                row(es.subrange(0, index as int), p).len() <= #[trigger] row(es, p).len() by {
                row_prefix(es, index as int, p);
            }
            assert forall|p: int, k: int| 0 <= p < vertices && row(es.subrange(0, index as int), p).len() <= k < row(es, p).len()
                implies readers@[below(es, p) + k] == #[trigger] row(es, p)[k] by {
                row_step(es, index as int, p);
                if p != producer as int {
                    // Rows occupy disjoint ranges.
                    if p < producer { below_mono(es, p + 1, producer as int); } else { below_mono(es, producer + 1, p); }
                    assert(below(es, p + 1) == below(es, p) + row(es, p).len());
                }
            }
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(es.subrange(0, 0) =~= Seq::<(usize, usize)>::empty());
        assert forall|p: int| 0 <= p < vertices implies #[trigger] offsets@[p] == below(es, p) by {
            assert(row(es.subrange(0, 0), p).len() == 0);
        }
    }
}

#[cfg(verus_keep_ghost)]
verus! {
/// The facts `compact` keeps for rows below `p`, once row `p` has consumed
/// `k` of its readers and written `write` packed readers in all.
#[verifier::opaque]
pub open spec fn compacting(offsets: Seq<usize>, readers: Seq<usize>, backward: Seq<(usize, usize)>,
    es: Seq<(usize, usize)>, positions: Seq<usize>, n: int, p: int, k: int, write: int) -> bool
{
    let r = row(es, p);
    let d = dedup(r.subrange(0, k));
    &&& 0 <= p <= n && offsets.len() == n + 1 && readers.len() == es.len()
    &&& 0 <= k <= (if p < n { r.len() as int } else { 0 })
    &&& write == packed_below(es, p) + (if p < n { d.len() as int } else { 0 })
    // Finished rows are packed at their starts.
    &&& forall|q: int| 0 <= q < p ==> #[trigger] offsets[q] == packed_below(es, q)
    &&& forall|q: int, m: int| 0 <= q < p && 0 <= m < dedup(row(es, q)).len()
        ==> readers[packed_below(es, q) + m] == #[trigger] dedup(row(es, q))[m]
    // The current row's packed prefix.
    &&& p < n ==> forall|m: int| 0 <= m < d.len() ==> readers[packed_below(es, p) + m] == #[trigger] d[m]
    // Unread readers keep their scattered places, and so do later row starts.
    &&& forall|q: int| p < q < n ==> #[trigger] offsets[q] == below(es, q)
    &&& offsets[n] == es.len()
    &&& p < n ==> forall|m: int| k <= m < r.len() ==> readers[below(es, p) + m] == #[trigger] r[m]
    &&& forall|q: int, m: int| p < q < n && 0 <= m < row(es, q).len()
        ==> readers[below(es, q) + m] == #[trigger] row(es, q)[m]
    // Reported edges: every finished edge that does not rise, and only edges.
    &&& forall|q: int, m: int| 0 <= q < p && 0 <= m < dedup(row(es, q)).len()
        && ext(positions, q) >= ext(positions, #[trigger] dedup(row(es, q))[m] as int)
        ==> backward.contains((q as usize, dedup(row(es, q))[m]))
    &&& p < n ==> forall|m: int| 0 <= m < d.len() && ext(positions, p) >= ext(positions, #[trigger] d[m] as int)
        ==> backward.contains((p as usize, d[m]))
    &&& forall|i: int| 0 <= i < backward.len() ==> {
        let e = #[trigger] backward[i];
        &&& 0 <= e.0 <= p && (e.0 as int) < n
        &&& ext(positions, e.0 as int) >= ext(positions, e.1 as int)
        &&& (e.0 as int) < p ==> dedup(row(es, e.0 as int)).contains(e.1)
        &&& e.0 as int == p ==> d.contains(e.1)
    }
}
}

/// Drop each reader that repeats the one before it, packing the rows to the
/// front, and report the edges that do not rise under `positions`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::rlimit(80))]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires
        old(offsets)@.len() == vertices + 1, old(readers)@.len() == edges@.len(),
        forall|p: int| 0 <= p < vertices ==> #[trigger] old(offsets)@[p] == below(edges@, p),
        old(offsets)@[vertices as int] == edges@.len(),
        forall|p: int, k: int| 0 <= p < vertices && 0 <= k < row(edges@, p).len()
            ==> old(readers)@[below(edges@, p) + k] == #[trigger] row(edges@, p)[k],
        producers_below(edges@, vertices as int),
    ensures
        result is Ok ==> {
            &&& final(offsets)@.len() == vertices + 1
            &&& final(offsets)@[vertices as int] as int == final(readers)@.len()
            &&& forall|p: int| 0 <= p < vertices ==> #[trigger] final(offsets)@[p] <= final(offsets)@[p + 1]
            &&& forall|p: int| 0 <= p <= vertices ==> (#[trigger] final(offsets)@[p] as int) <= final(readers)@.len()
            &&& Seq::new(vertices as nat, |p: int| final(readers)@.subrange(final(offsets)@[p] as int, final(offsets)@[p + 1] as int))
                == packed_graph(edges@, vertices as int)
            &&& reports(packed_graph(edges@, vertices as int), positions@, final(backward)@)
        },
))]
#[cfg_attr(not(verus_keep_ghost), allow(unused_variables))]
fn compact(
    offsets: &mut Vec<usize>,
    readers: &mut Vec<usize>,
    vertices: usize,
    edges: &[(usize, usize)],
    positions: &[usize],
    backward: &mut Vec<(usize, usize)>,
) -> Result<(), RowsError> {
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost es = edges@; let ghost n = vertices as int; }
    #[cfg(verus_keep_ghost)]
    proof! { below_total(es, n); }
    backward.clear();
    let mut write = 0;
    let mut producer = 0;
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(backward@ =~= Seq::<(usize, usize)>::empty());
        compact_begin(offsets@, readers@, backward@, es, positions@, n);
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            es == edges@, n == vertices, producer <= vertices, below(es, n) == es.len(),
            producers_below(es, n), offsets@.len() == n + 1, readers@.len() == es.len(),
            compacting(offsets@, readers@, backward@, es, positions@, n, producer as int, 0, write as int),
            producer < vertices ==> offsets@[producer as int] == below(es, producer as int),
        decreases vertices - producer,
    ))]
    while producer < vertices {
        #[cfg(verus_keep_ghost)]
        proof! { compact_row_facts(offsets@, readers@, backward@, es, positions@, n, producer as int, write as int); }
        let start = offsets[producer];
        let end = offsets[producer + 1];
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost scattered = offsets@; }
        offsets[producer] = write;
        let from = rank(positions, producer);
        let mut previous: Option<usize> = None;
        let mut read = start;
        #[cfg(verus_keep_ghost)]
        proof! {
            compact_open(scattered, offsets@, readers@, backward@, es, positions@, n, producer as int, write as int);
        }
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                es == edges@, n == vertices, producer < vertices, below(es, n) == es.len(),
                producers_below(es, n), offsets@.len() == n + 1, readers@.len() == es.len(),
                start == below(es, producer as int), end == below(es, producer + 1),
                end == start + row(es, producer as int).len(), end <= es.len(),
                start <= read <= end, from == ext(positions@, producer as int),
                previous == (if read == start { None } else { Some(row(es, producer as int)[read - start - 1]) }),
                write <= read, offsets@[producer as int] == packed_below(es, producer as int),
                compacting(offsets@, readers@, backward@, es, positions@, n, producer as int, read - start, write as int),
            decreases end - read,
        ))]
        while read < end {
            let reader = readers[read];
            #[cfg(verus_keep_ghost)]
            proof_decl! {
                let ghost k = read - start;
                let ghost before_readers = readers@;
                let ghost before_backward = backward@;
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                compact_read(offsets@, readers@, backward@, es, positions@, n, producer as int, k, write as int);
                assert(reader == row(es, producer as int)[k]);
            }
            if previous != Some(reader) {
                if read != write {
                    readers[write] = reader;
                }
                if from >= rank(positions, reader) {
                    push(backward, (producer, reader))?;
                }
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(readers@ =~= before_readers.update(write as int, row(es, producer as int)[k]));
                    compact_keep(offsets@, before_readers, readers@, before_backward, backward@, es, positions@, n,
                        producer as int, k, write as int, read as int);
                }
                write += 1;
                previous = Some(reader);
            } else {
                #[cfg(verus_keep_ghost)]
                proof! {
                    compact_skip(offsets@, readers@, backward@, es, positions@, n, producer as int, k, write as int);
                }
            }
            read += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(read - start == row(es, producer as int).len());
            compact_close(offsets@, readers@, backward@, es, positions@, n, producer as int, write as int);
        }
        producer += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost loop_offsets = offsets@; let ghost loop_readers = readers@; }
    #[cfg(verus_keep_ghost)]
    proof! { compact_bound(offsets@, readers@, backward@, es, positions@, n, write as int); }
    offsets[vertices] = write;
    readers.truncate(write);
    #[cfg(verus_keep_ghost)]
    proof! {
        compact_end(loop_offsets, loop_readers, offsets@, readers@, backward@, es, positions@, n, write as int);
    }
    Ok(())
}

#[cfg(verus_keep_ghost)]
verus! {
proof fn compact_begin(offsets: Seq<usize>, readers: Seq<usize>, backward: Seq<(usize, usize)>,
    es: Seq<(usize, usize)>, positions: Seq<usize>, n: int)
    requires
        n >= 0, offsets.len() == n + 1, readers.len() == es.len(), backward.len() == 0,
        forall|p: int| 0 <= p < n ==> #[trigger] offsets[p] == below(es, p),
        offsets[n] == es.len(),
        forall|p: int, k: int| 0 <= p < n && 0 <= k < row(es, p).len() ==> readers[below(es, p) + k] == #[trigger] row(es, p)[k],
    ensures
        compacting(offsets, readers, backward, es, positions, n, 0, 0, 0),
{
    reveal(compacting);
    if n > 0 { assert(row(es, 0).subrange(0, 0) =~= Seq::<usize>::empty()); }
}

/// Before row `p` opens: its bounds are its scattered start and end.
proof fn compact_row_facts(offsets: Seq<usize>, readers: Seq<usize>, backward: Seq<(usize, usize)>,
    es: Seq<(usize, usize)>, positions: Seq<usize>, n: int, p: int, write: int)
    requires compacting(offsets, readers, backward, es, positions, n, p, 0, write), 0 <= p < n,
        below(es, n) == es.len(), offsets[p] as int == below(es, p),
    ensures
        offsets[p] as int == below(es, p), offsets[p + 1] as int == below(es, p + 1),
        below(es, p + 1) == below(es, p) + row(es, p).len(), below(es, p + 1) <= es.len(),
        write == packed_below(es, p), write <= below(es, p),
{
    reveal(compacting);
    assert(row(es, p).subrange(0, 0) =~= Seq::<usize>::empty());
    packed_le(es, p);
    below_mono(es, p + 1, n);
    if p + 1 == n { assert(offsets[n] as int == es.len()); }
}

/// Setting the row's packed start keeps the state.
proof fn compact_open(scattered: Seq<usize>, offsets: Seq<usize>, readers: Seq<usize>, backward: Seq<(usize, usize)>,
    es: Seq<(usize, usize)>, positions: Seq<usize>, n: int, p: int, write: int)
    requires
        0 <= p < n, write == packed_below(es, p), 0 <= write <= usize::MAX,
        compacting(scattered, readers, backward, es, positions, n, p, 0, write),
        offsets == scattered.update(p, write as usize),
    ensures compacting(offsets, readers, backward, es, positions, n, p, 0, write),
{
    reveal(compacting);
}

/// The reader at local index `k` of row `p` is still in its scattered place.
proof fn compact_read(offsets: Seq<usize>, readers: Seq<usize>, backward: Seq<(usize, usize)>,
    es: Seq<(usize, usize)>, positions: Seq<usize>, n: int, p: int, k: int, write: int)
    requires compacting(offsets, readers, backward, es, positions, n, p, k, write), 0 <= p < n, 0 <= k < row(es, p).len(),
    ensures readers[below(es, p) + k] == row(es, p)[k],
{
    reveal(compacting);
}

/// Keeping a reader that does not repeat its predecessor.
proof fn compact_keep(offsets: Seq<usize>, before: Seq<usize>, readers: Seq<usize>,
    before_backward: Seq<(usize, usize)>, backward: Seq<(usize, usize)>,
    es: Seq<(usize, usize)>, positions: Seq<usize>, n: int, p: int, k: int, write: int, read: int)
    requires
        compacting(offsets, before, before_backward, es, positions, n, p, k, write),
        0 <= p < n, n <= usize::MAX, 0 <= k < row(es, p).len(), read == below(es, p) + k, write <= read, read < before.len(),
        offsets[p] as int == packed_below(es, p),
        k == 0 || row(es, p)[k - 1] != row(es, p)[k],
        readers == before.update(write, row(es, p)[k]),
        ext(positions, p) >= ext(positions, row(es, p)[k] as int) ==> backward == before_backward.push((p as usize, row(es, p)[k])),
        ext(positions, p) < ext(positions, row(es, p)[k] as int) ==> backward == before_backward,
    ensures compacting(offsets, readers, backward, es, positions, n, p, k + 1, write + 1),
{
    reveal(compacting);
    let r = row(es, p);
    let d = dedup(r.subrange(0, k));
    let d1 = dedup(r.subrange(0, k + 1));
    dedup_step(r, k);
    assert(d1 == d.push(r[k]));
    packed_le(es, p);
    dedup_len(r.subrange(0, k));
    assert(write == packed_below(es, p) + d.len());
    assert forall|q: int, m: int| 0 <= q < p && 0 <= m < dedup(row(es, q)).len()
        implies readers[packed_below(es, q) + m] == #[trigger] dedup(row(es, q))[m] by {
        packed_mono(es, q + 1, p);
        dedup_len(row(es, q));
    }
    assert forall|m: int| 0 <= m < d1.len() implies readers[packed_below(es, p) + m] == #[trigger] d1[m] by {
        if m < d.len() {
            assert(d1[m] == d[m]);
            assert(packed_below(es, p) + m != write);
        } else {
            assert(m == d.len());
            assert(d1[m] == r[k]);
        }
    }
    assert forall|m: int| k + 1 <= m < r.len() implies readers[below(es, p) + m] == #[trigger] r[m] by {}
    assert forall|q: int, m: int| p < q < n && 0 <= m < row(es, q).len()
        implies readers[below(es, q) + m] == #[trigger] row(es, q)[m] by {
        below_mono(es, p + 1, q);
        assert(below(es, p + 1) == below(es, p) + r.len());
    }
    assert forall|m: int| 0 <= m < d1.len() && ext(positions, p) >= ext(positions, #[trigger] d1[m] as int)
        implies backward.contains((p as usize, d1[m])) by {
        if m < d.len() {
            assert(d1[m] == d[m]);
            let i = choose|i: int| 0 <= i < before_backward.len() && before_backward[i] == (p as usize, d[m]);
            assert(backward[i] == before_backward[i]);
        } else {
            assert(backward[backward.len() - 1] == (p as usize, r[k]));
        }
    }
    assert forall|q: int, m: int| 0 <= q < p && 0 <= m < dedup(row(es, q)).len()
        && ext(positions, q) >= ext(positions, #[trigger] dedup(row(es, q))[m] as int)
        implies backward.contains((q as usize, dedup(row(es, q))[m])) by {
        assert(before_backward.contains((q as usize, dedup(row(es, q))[m])));
        let i = choose|i: int| 0 <= i < before_backward.len() && before_backward[i] == (q as usize, dedup(row(es, q))[m]);
        if ext(positions, p) >= ext(positions, r[k] as int) {
            assert(backward == before_backward.push((p as usize, r[k])));
        }
        assert(backward[i] == before_backward[i]);
    }
    assert forall|i: int| 0 <= i < backward.len() implies {
        let e = #[trigger] backward[i];
        &&& 0 <= e.0 <= p && (e.0 as int) < n
        &&& ext(positions, e.0 as int) >= ext(positions, e.1 as int)
        &&& (e.0 as int) < p ==> dedup(row(es, e.0 as int)).contains(e.1)
        &&& e.0 as int == p ==> d1.contains(e.1)
    } by {
        let pushed = ext(positions, p) >= ext(positions, r[k] as int);
        if pushed { assert(backward == before_backward.push((p as usize, r[k]))); } else { assert(backward == before_backward); }
        if i < before_backward.len() {
            assert(backward[i] == before_backward[i]);
            let e = backward[i];
            if e.0 as int == p {
                let j = choose|j: int| 0 <= j < d.len() && d[j] == e.1;
                assert(d1[j] == d[j]);
            }
        } else {
            assert(backward[i] == (p as usize, r[k]));
            assert(d1[d.len() as int] == r[k]);
        }
    }
}

/// Skipping a reader that repeats its predecessor.
proof fn compact_skip(offsets: Seq<usize>, readers: Seq<usize>, backward: Seq<(usize, usize)>,
    es: Seq<(usize, usize)>, positions: Seq<usize>, n: int, p: int, k: int, write: int)
    requires
        compacting(offsets, readers, backward, es, positions, n, p, k, write),
        0 <= p < n, 1 <= k < row(es, p).len(), row(es, p)[k - 1] == row(es, p)[k],
    ensures compacting(offsets, readers, backward, es, positions, n, p, k + 1, write),
{
    reveal(compacting);
    dedup_step(row(es, p), k);
}

/// A finished row is packed at its start.
proof fn compact_close(offsets: Seq<usize>, readers: Seq<usize>, backward: Seq<(usize, usize)>,
    es: Seq<(usize, usize)>, positions: Seq<usize>, n: int, p: int, write: int)
    requires
        compacting(offsets, readers, backward, es, positions, n, p, row(es, p).len() as int, write),
        0 <= p < n, offsets[p] as int == packed_below(es, p),
    ensures
        compacting(offsets, readers, backward, es, positions, n, p + 1, 0, write),
        p + 1 < n ==> offsets[p + 1] as int == below(es, p + 1),
{
    reveal(compacting);
    let r = row(es, p);
    assert(r.subrange(0, r.len() as int) =~= r);
    if p + 1 < n { assert(row(es, p + 1).subrange(0, 0) =~= Seq::<usize>::empty()); }
    assert(write == packed_below(es, p + 1));
}

proof fn packed_mono(es: Seq<(usize, usize)>, p: int, q: int)
    requires 0 <= p <= q,
    ensures packed_below(es, p) <= packed_below(es, q),
    decreases q - p,
{
    if p < q { packed_mono(es, p, q - 1); }
}

proof fn compact_bound(offsets: Seq<usize>, readers: Seq<usize>, backward: Seq<(usize, usize)>,
    es: Seq<(usize, usize)>, positions: Seq<usize>, n: int, write: int)
    requires compacting(offsets, readers, backward, es, positions, n, n, 0, write), below(es, n) == es.len(),
    ensures write <= readers.len(), write == packed_below(es, n),
{
    reveal(compacting);
    packed_le(es, n);
}

/// After every row: the packed rows form the graph and the report is exact.
proof fn compact_end(offsets: Seq<usize>, readers: Seq<usize>, final_offsets: Seq<usize>, final_readers: Seq<usize>,
    backward: Seq<(usize, usize)>, es: Seq<(usize, usize)>, positions: Seq<usize>, n: int, write: int)
    requires
        compacting(offsets, readers, backward, es, positions, n, n, 0, write),
        0 <= write <= readers.len(), final_offsets == offsets.update(n, write as usize),
        final_readers == readers.subrange(0, write),
    ensures
        final_offsets.len() == n + 1,
        final_offsets[n] as int == final_readers.len(),
        forall|p: int| 0 <= p < n ==> #[trigger] final_offsets[p] <= final_offsets[p + 1],
        forall|p: int| 0 <= p <= n ==> (#[trigger] final_offsets[p] as int) <= final_readers.len(),
        Seq::new(n as nat, |p: int| final_readers.subrange(final_offsets[p] as int, final_offsets[p + 1] as int))
            == packed_graph(es, n),
        reports(packed_graph(es, n), positions, backward),
{
    reveal(compacting);
    assert(write == packed_below(es, n));
    assert forall|p: int| 0 <= p <= n implies #[trigger] final_offsets[p] as int == packed_below(es, p) by {}
    assert forall|p: int| 0 <= p < n implies #[trigger] final_offsets[p] <= final_offsets[p + 1] by {
        packed_mono(es, p, p + 1);
    }
    assert forall|p: int| 0 <= p <= n implies (#[trigger] final_offsets[p] as int) <= final_readers.len() by {
        packed_mono(es, p, n);
    }
    let g = packed_graph(es, n);
    let built = Seq::new(n as nat, |p: int| final_readers.subrange(final_offsets[p] as int, final_offsets[p + 1] as int));
    assert forall|p: int| 0 <= p < n implies #[trigger] built[p] == g[p] by {
        let lo = packed_below(es, p);
        let hi = packed_below(es, p + 1);
        packed_mono(es, p + 1, n);
        assert(final_offsets[p] as int == lo && final_offsets[p + 1] as int == hi);
        assert(built[p] =~= g[p]) by {
            assert forall|m: int| 0 <= m < hi - lo implies built[p][m] == g[p][m] by {
                assert(readers[lo + m] == dedup(row(es, p))[m]);
            }
        }
    }
    assert(built =~= g);
    assert forall|u: int, k: int| 0 <= u < g.len() && 0 <= k < g[u].len()
        && ext(positions, u) >= ext(positions, #[trigger] g[u][k] as int)
        implies backward.contains((u as usize, g[u][k])) by {
        assert(g[u] == dedup(row(es, u)));
    }
    assert forall|i: int| 0 <= i < backward.len() implies {
        let e = #[trigger] backward[i];
        &&& (e.0 as int) < g.len() && g[e.0 as int].contains(e.1)
        &&& ext(positions, e.0 as int) >= ext(positions, e.1 as int)
    } by {
        let e = backward[i];
        assert(g[e.0 as int] == dedup(row(es, e.0 as int)));
    }
}
}
