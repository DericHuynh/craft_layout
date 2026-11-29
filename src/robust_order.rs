//! A Pearce–Kelly order that tolerates cycles, after J. Smith, "Robust
//! Topological Orderings for Directed Graphs" (arXiv:2306.05475).
//!
//! The order keeps the paper's two parts separately: an underlying DAG that is
//! maintained by ordinary Pearce–Kelly insertion, and the cyclic edges. An edge
//! is cyclic exactly when its insertion would close a cycle in the DAG; it is
//! then kept as-is instead of being rejected. Searches only ever traverse the
//! DAG. Removing an edge re-examines every cyclic edge and admits each one
//! that no longer closes a cycle.
//!
//! The verified properties are in `proofs/robust_order.rs`: an edge is only
//! classified as cyclic when the DAG already contains a path from its head
//! back to its tail, the ranks stay topological for the DAG, and the only
//! error is `UnknownVertex` for an endpoint outside the graph.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use super::*;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

use crate::batch_order::RepairError;

/// The underlying DAG with a topological ranking, plus the cyclic edges.
#[derive(Debug)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct RobustOrder {
    pub succ: Vec<Vec<usize>>,
    pub pred: Vec<Vec<usize>>,
    pub rank: Vec<usize>,
    /// Scratch marks, all clear between operations.
    pub mark: Vec<bool>,
    pub cyclic: Vec<(usize, usize)>,
    /// For each cyclic edge `u -> v`, a DAG path `v ~> u` that closes its cycle.
    pub witness: Vec<Vec<usize>>,
}

#[cfg(verus_keep_ghost)]
verus! {
impl RobustOrder {
    pub open spec fn dag(&self) -> Graph { rows(self.succ@) }

    pub open spec fn preds(&self) -> Graph { rows(self.pred@) }

    pub open spec fn vertices(&self) -> int { self.rank@.len() as int }

    pub open spec fn is_cyclic_edge(&self, u: int, v: int) -> bool {
        &&& 0 <= u <= usize::MAX && 0 <= v <= usize::MAX
        &&& exists|i: int| 0 <= i < self.cyclic@.len() && #[trigger] self.cyclic@[i] == (u as usize, v as usize)
    }

    /// The stored graph: the DAG edges and the cyclic edges.
    pub open spec fn stored(&self, u: int, v: int) -> bool {
        edge(self.dag(), u, v) || self.is_cyclic_edge(u, v)
    }

    pub open spec fn dag_inv(&self) -> bool {
        let g = self.dag();
        &&& g.len() <= usize::MAX
        &&& self.pred@.len() == g.len() && self.rank@.len() == g.len() && self.mark@.len() == g.len()
        &&& closed(g) && closed(self.preds()) && mirrors(g, self.preds())
        &&& ranking(self.rank@, g.len() as int) && topological(g, self.rank@)
        &&& none_marked(self.mark@)
    }

    /// Every cyclic edge `u -> v` stores a DAG path from `v` back to `u`, so
    /// it lies on a cycle of the stored graph.
    pub open spec fn inv(&self) -> bool {
        &&& self.dag_inv()
        &&& self.witness@.len() == self.cyclic@.len()
        &&& forall|i: int| 0 <= i < self.cyclic@.len() ==> {
            let (u, v) = #[trigger] self.cyclic@[i];
            &&& u < self.vertices() && v < self.vertices()
            &&& usize_path(self.dag(), self.witness@[i]@, v as int, u as int)
        }
    }
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl RobustOrder {
    /// `vertices` vertices, no edges, ranked by index.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(d =>
        ensures d.inv(), d.vertices() == vertices, d.cyclic@.len() == 0,
            forall|u: int| 0 <= u < vertices ==> (#[trigger] d.dag()[u]).len() == 0,
    ))]
    pub fn with_vertices(vertices: usize) -> Self {
        let mut succ: Vec<Vec<usize>> = Vec::new();
        let mut pred: Vec<Vec<usize>> = Vec::new();
        let mut rank: Vec<usize> = Vec::new();
        let mut mark: Vec<bool> = Vec::new();
        let mut i: usize = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                i <= vertices, succ@.len() == i, pred@.len() == i, rank@.len() == i, mark@.len() == i,
                forall|u: int| 0 <= u < i ==> (#[trigger] succ@[u])@.len() == 0,
                forall|u: int| 0 <= u < i ==> (#[trigger] pred@[u])@.len() == 0,
                forall|u: int| 0 <= u < i ==> #[trigger] rank@[u] == u,
                forall|u: int| 0 <= u < i ==> !(#[trigger] mark@[u]),
            decreases vertices - i,
        ))]
        while i < vertices {
            succ.push(Vec::new());
            pred.push(Vec::new());
            rank.push(i);
            mark.push(false);
            i += 1;
        }
        let d = RobustOrder { succ, pred, rank, mark, cyclic: Vec::new(), witness: Vec::new() };
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|u: int| 0 <= u < vertices implies (#[trigger] d.dag()[u]).len() == 0 by {
                assert(d.dag()[u] == d.succ@[u]@);
            }
            assert forall|u: int| 0 <= u < vertices implies (#[trigger] d.preds()[u]).len() == 0 by {
                assert(d.preds()[u] == d.pred@[u]@);
            }
            assert(closed(d.dag()) && closed(d.preds()) && mirrors(d.dag(), d.preds()));
            assert(topological(d.dag(), d.rank@));
            assert(ranking(d.rank@, vertices as int));
        }
        d
    }

    /// The number of vertices.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(n => ensures n == self.vertices()))]
    pub fn vertex_count(&self) -> usize {
        self.rank.len()
    }

    /// The cyclic edges, in the order they were classified.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(edges => ensures edges@ == self.cyclic@))]
    pub fn cyclic_edges(&self) -> &Vec<(usize, usize)> {
        &self.cyclic
    }

    /// The cycle witnesses: `witnesses()[i]` is a DAG path from the head of
    /// `cyclic_edges()[i]` back to its tail.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(paths => ensures paths@ == self.witness@))]
    pub fn witnesses(&self) -> &Vec<Vec<usize>> {
        &self.witness
    }

    /// Whether `from -> to` is stored as a cyclic edge.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(found =>
        ensures found == self.is_cyclic_edge(from as int, to as int),
    ))]
    pub fn is_cyclic(&self, from: usize, to: usize) -> bool {
        pair_contains(&self.cyclic, from, to)
    }

    /// Add an edge whether or not it closes a cycle. Returns whether the edge
    /// is in the DAG. A cyclic edge is kept and reported by
    /// [`Self::cyclic_edges`]. The only error is an endpoint outside the graph.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires old(self).inv(),
        ensures
            final(self).inv(),
            final(self).vertices() == old(self).vertices(),
            from as int >= old(self).vertices() ==> result == Err::<bool, RepairError>(RepairError::UnknownVertex(from))
                && *final(self) == *old(self),
            (from as int) < old(self).vertices() && to as int >= old(self).vertices()
                ==> result == Err::<bool, RepairError>(RepairError::UnknownVertex(to)) && *final(self) == *old(self),
            (from as int) < old(self).vertices() && (to as int) < old(self).vertices() ==> result.is_ok(),
            result.is_ok() ==> {
                &&& final(self).stored(from as int, to as int)
                &&& forall|u: int, v: int| old(self).stored(u, v) ==> #[trigger] final(self).stored(u, v)
                &&& forall|u: int, v: int| #[trigger] final(self).stored(u, v)
                    ==> old(self).stored(u, v) || (u == from && v == to)
            },
            result == Ok::<bool, RepairError>(true) ==> edge(final(self).dag(), from as int, to as int),
            result == Ok::<bool, RepairError>(false) ==> final(self).is_cyclic_edge(from as int, to as int)
                && reaches(final(self).dag(), to as int, from as int),
    ))]
    pub fn add_edge(&mut self, from: usize, to: usize) -> Result<bool, RepairError> {
        let vertices = self.rank.len();
        if from >= vertices {
            return Err(RepairError::UnknownVertex(from));
        }
        if to >= vertices {
            return Err(RepairError::UnknownVertex(to));
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = *self; }
        if row_contains(&self.succ[from], to) {
            #[cfg(verus_keep_ghost)]
            proof! {
                let k = choose|k: int| 0 <= k < self.succ@[from as int]@.len() && self.succ@[from as int]@[k] == to;
                assert(self.dag()[from as int] == self.succ@[from as int]@);
                assert(self.dag()[from as int][k] as int == to as int);
            }
            return Ok(true);
        }
        if pair_contains(&self.cyclic, from, to) {
            #[cfg(verus_keep_ghost)]
            proof! {
                let i = choose|i: int| 0 <= i < self.cyclic@.len() && #[trigger] self.cyclic@[i] == (from, to);
                usize_path_reaches(self.dag(), self.witness@[i]@, to as int, from as int);
            }
            return Ok(false);
        }
        match self.insert_edge(from, to) {
        Ok(()) => {
            #[cfg(verus_keep_ghost)]
            proof! {
                let g = before.dag();
                with_edge_edges(g, from as int, to as int);
                assert forall|i: int| 0 <= i < self.cyclic@.len() implies {
                    let (u, v) = #[trigger] self.cyclic@[i];
                    &&& u < self.vertices() && v < self.vertices()
                    &&& usize_path(self.dag(), self.witness@[i]@, v as int, u as int)
                } by {
                    let (u, v) = self.cyclic@[i];
                    assert(before.cyclic@[i] == (u, v));
                    usize_path_with_edge(g, from as int, to as int, self.witness@[i]@, v as int, u as int);
                }
                assert forall|u: int, v: int| before.is_cyclic_edge(u, v) implies #[trigger] self.is_cyclic_edge(u, v) by {}
            }
            Ok(true)
        }
        Err(path) => {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost path0 = path@; }
            self.cyclic.push((from, to));
            self.witness.push(path);
            #[cfg(verus_keep_ghost)]
            proof! {
                let n = before.cyclic@.len() as int;
                assert(self.cyclic@[n] == (from, to));
                assert(self.witness@[n]@ == path0);
                assert(self.is_cyclic_edge(from as int, to as int));
                usize_path_reaches(self.dag(), path0, to as int, from as int);
                assert forall|i: int| 0 <= i < self.cyclic@.len() implies {
                    let (u, v) = #[trigger] self.cyclic@[i];
                    &&& u < self.vertices() && v < self.vertices()
                    &&& usize_path(self.dag(), self.witness@[i]@, v as int, u as int)
                } by {
                    if i < n { assert(self.cyclic@[i] == before.cyclic@[i] && self.witness@[i] == before.witness@[i]); }
                }
                assert forall|u: int, v: int| before.is_cyclic_edge(u, v) implies #[trigger] self.is_cyclic_edge(u, v) by {
                    let i = choose|i: int| 0 <= i < before.cyclic@.len() && #[trigger] before.cyclic@[i] == (u as usize, v as usize);
                    assert(self.cyclic@[i] == before.cyclic@[i]);
                }
                assert forall|u: int, v: int| #[trigger] self.stored(u, v) implies before.stored(u, v) || (u == from && v == to) by {
                    if edge(self.dag(), u, v) { assert(self.dag() == before.dag()); }
                    if self.is_cyclic_edge(u, v) && !(u == from && v == to) {
                        let i = choose|i: int| 0 <= i < self.cyclic@.len() && #[trigger] self.cyclic@[i] == (u as usize, v as usize);
                        if i == n {
                            assert(u as usize == from && v as usize == to);
                        } else {
                            assert(before.cyclic@[i] == self.cyclic@[i]);
                        }
                    }
                }
            }
            Ok(false)
        }
        }
    }

    /// Insert `x -> y` into the DAG and repair the ranking, or return false
    /// without any change when `y` already reaches `x` in the DAG.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(inserted =>
        requires old(self).dag_inv(), x < old(self).dag().len(), y < old(self).dag().len(),
        ensures
            final(self).dag_inv(), final(self).cyclic@ == old(self).cyclic@,
            final(self).witness@ == old(self).witness@,
            inserted.is_ok() ==> final(self).dag() == with_edge(old(self).dag(), x as int, y as int),
            inserted matches Err(path) ==> final(self).dag() == old(self).dag()
                && final(self).preds() == old(self).preds() && final(self).rank@ == old(self).rank@
                && usize_path(old(self).dag(), path@, y as int, x as int),
    ))]
    fn insert_edge(&mut self, x: usize, y: usize) -> Result<(), Vec<usize>> {
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost g = self.dag();
            let ghost p = self.preds();
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(rows_are(self.succ@, g));
            assert(rows_are(self.pred@, p));
        }
        if x == y {
            let mut path: Vec<usize> = Vec::new();
            path.push(y);
            return Err(path);
        }
        if self.rank[x] < self.rank[y] {
            self.push_edge(x, y);
            #[cfg(verus_keep_ghost)]
            proof! {
                let h = with_edge(g, x as int, y as int);
                assert forall|u: int, k: int| 0 <= u < h.len() && 0 <= k < h[u].len()
                    implies self.rank@[u] < self.rank@[#[trigger] h[u][k] as int] by {
                    if !(u == x && k == g[x as int].len()) { assert(h[u][k] == g[u][k]); }
                }
            }
            return Ok(());
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost o0 = self.rank@; }
        let found = search_forward(&self.succ, &self.rank, &mut self.mark, x, y);
        let f = match found {
            Err(path) => {
                return Err(path);
            }
            Ok(f) => f,
        };
        let b = search_backward(&self.succ, &self.pred, &self.rank, &mut self.mark, x, y, &f);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|w: int| 0 <= w < self.mark@.len() && #[trigger] self.mark@[w]
                implies f@.contains(w as usize) || b@.contains(w as usize) by {}
        }
        let none: Vec<usize> = Vec::new();
        clear_marks(&mut self.mark, &f, &b);
        clear_marks(&mut self.mark, &b, &none);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|w: int| 0 <= w < self.mark@.len() implies !(#[trigger] self.mark@[w]) by {
                if self.mark@[w] { assert(none@.contains(w as usize)); }
            }
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost f0 = f@;
            let ghost b0 = b@;
        }
        let f = sort_by_rank(f, &self.rank);
        let b = sort_by_rank(b, &self.rank);
        #[cfg(verus_keep_ghost)]
        proof! { sorting_keeps_regions(g, p, o0, f0, b0, f@, b@, x as int, y as int); }
        let r = merge_ranks(&b, &f, &self.rank);
        assign_ranks(&mut self.rank, &b, &f, &r);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(reassigned(o0, self.rank@, f@, b@, r@));
            assert(merged(o0, f@, b@, r@));
            reorder_is_topological(g, p, o0, self.rank@, f@, b@, r@, x as int, y as int);
        }
        self.push_edge(x, y);
        Ok(())
    }

    /// Append `x -> y` to both adjacency lists, leaving the ranks unchanged.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires
            old(self).dag().len() <= usize::MAX, x < old(self).dag().len(), y < old(self).dag().len(),
            old(self).pred@.len() == old(self).dag().len(),
            closed(old(self).dag()), closed(old(self).preds()), mirrors(old(self).dag(), old(self).preds()),
        ensures
            final(self).dag() == with_edge(old(self).dag(), x as int, y as int),
            final(self).preds() == with_edge(old(self).preds(), y as int, x as int),
            final(self).rank@ == old(self).rank@, final(self).mark@ == old(self).mark@,
            final(self).cyclic@ == old(self).cyclic@, final(self).witness@ == old(self).witness@,
            final(self).pred@.len() == final(self).dag().len(),
            closed(final(self).dag()), closed(final(self).preds()),
            mirrors(final(self).dag(), final(self).preds()),
    ))]
    fn push_edge(&mut self, x: usize, y: usize) {
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost g = self.dag();
            let ghost p = self.preds();
            let ghost before = *self;
        }
        self.succ[x].push(y);
        self.pred[y].push(x);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(self.dag() =~= with_edge(g, x as int, y as int)) by {
                assert forall|u: int| 0 <= u < g.len() implies #[trigger] self.dag()[u] == with_edge(g, x as int, y as int)[u] by {
                    if u != x as int { assert(self.succ@[u] == before.succ@[u]); }
                }
            }
            assert(self.preds() =~= with_edge(p, y as int, x as int)) by {
                assert forall|u: int| 0 <= u < p.len() implies #[trigger] self.preds()[u] == with_edge(p, y as int, x as int)[u] by {
                    if u != y as int { assert(self.pred@[u] == before.pred@[u]); }
                }
            }
            insert_keeps_mirrors(g, p, x as int, y as int);
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(found =>
    ensures found == row@.contains(value),
))]
fn row_contains(row: &Vec<usize>, value: usize) -> bool {
    let mut i: usize = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= row@.len(), forall|j: int| 0 <= j < i ==> row@[j] != value,
        decreases row@.len() - i,
    ))]
    while i < row.len() {
        if row[i] == value {
            #[cfg(verus_keep_ghost)]
            proof! { assert(row@[i as int] == value); }
            return true;
        }
        i += 1;
    }
    false
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(found =>
    ensures found == exists|i: int| 0 <= i < pairs@.len() && #[trigger] pairs@[i] == (from, to),
))]
fn pair_contains(pairs: &Vec<(usize, usize)>, from: usize, to: usize) -> bool {
    let mut i: usize = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= pairs@.len(), forall|j: int| 0 <= j < i ==> pairs@[j] != (from, to),
        decreases pairs@.len() - i,
    ))]
    while i < pairs.len() {
        let (a, b) = pairs[i];
        if a == from && b == to {
            #[cfg(verus_keep_ghost)]
            proof! { assert(pairs@[i as int] == (from, to)); }
            return true;
        }
        i += 1;
    }
    false
}

/// Clear the marks of `s`. Marks outside `s` must belong to `rest`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires
        below(s@, old(mark)@.len() as int),
        forall|w: int| 0 <= w < old(mark)@.len() && #[trigger] old(mark)@[w]
            ==> s@.contains(w as usize) || rest@.contains(w as usize),
    ensures
        final(mark)@.len() == old(mark)@.len(),
        forall|w: int| 0 <= w < final(mark)@.len() && #[trigger] final(mark)@[w] ==> rest@.contains(w as usize),
))]
fn clear_marks(mark: &mut Vec<bool>, s: &Vec<usize>, rest: &Vec<usize>) {
    let mut i = 0;
    let len = mark.len();
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(mark@.len() == len as int);
        assert forall|w: int| 0 <= w < mark@.len() && #[trigger] mark@[w] && !rest@.contains(w as usize)
            implies exists|j: int| 0 <= j < s.len() && s@[j] as int == w by {
            assert(s@.contains(w as usize));
            let j = choose|j: int| 0 <= j < s@.len() && s@[j] == w as usize;
            assert(s@[j] as int == w);
        }
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            0 <= i <= s.len(), mark@.len() == old(mark)@.len(), below(s@, old(mark)@.len() as int),
            forall|w: int| 0 <= w < mark@.len() && #[trigger] mark@[w] && !rest@.contains(w as usize)
                ==> exists|j: int| i <= j < s.len() && s@[j] as int == w,
        decreases s.len() - i,
    ))]
    while i < s.len() {
        let w = s[i];
        mark[w] = false;
        i += 1;
    }
}

/// Insertion sort by rank, used for short runs.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires old(v)@.no_duplicates(), below(old(v)@, rank@.len() as int), ranking(rank@, rank@.len() as int),
    ensures
        final(v)@.len() == old(v)@.len(), final(v)@.no_duplicates(), below(final(v)@, rank@.len() as int),
        forall|w: usize| #[trigger] final(v)@.contains(w) <==> old(v)@.contains(w),
        sorted_by(final(v)@, rank@),
))]
fn insertion_sort_by_rank(v: &mut Vec<usize>, rank: &Vec<usize>) {
    if v.len() < 2 {
        return;
    }
    let mut i: usize = 1;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            1 <= i <= v@.len(), v@.len() == old(v)@.len(), v@.no_duplicates(),
            below(v@, rank@.len() as int), ranking(rank@, rank@.len() as int),
            forall|w: usize| #[trigger] v@.contains(w) <==> old(v)@.contains(w),
            forall|a: int, b: int| 0 <= a < b < i ==> rank@[#[trigger] v@[a] as int] < rank@[#[trigger] v@[b] as int],
        decreases v@.len() - i,
    ))]
    while i < v.len() {
        let mut j: usize = i;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                0 <= j <= i < v@.len(), v@.len() == old(v)@.len(), v@.no_duplicates(),
                below(v@, rank@.len() as int), ranking(rank@, rank@.len() as int),
                forall|w: usize| #[trigger] v@.contains(w) <==> old(v)@.contains(w),
                forall|a: int, b: int| 0 <= a < b <= i && b != j
                    ==> rank@[#[trigger] v@[a] as int] < rank@[#[trigger] v@[b] as int],
            decreases j,
        ))]
        while j > 0 && rank[v[j - 1]] > rank[v[j]] {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = v@; }
            #[cfg(verus_keep_ghost)]
            proof! { swap_keeps_elements(before, j - 1, j as int); }
            let low = v[j - 1];
            let high = v[j];
            v[j - 1] = high;
            v[j] = low;
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(v@ == before.update(j - 1, before[j as int]).update(j as int, before[j - 1]));
                assert forall|a: int, b: int| 0 <= a < b <= i && b != j - 1
                    implies rank@[#[trigger] v@[a] as int] < rank@[#[trigger] v@[b] as int] by {
                    if b == j {
                        if a < j - 1 { assert(rank@[before[a] as int] < rank@[before[j - 1] as int]); }
                    } else if b > j {
                        if a == j { assert(rank@[before[j - 1] as int] < rank@[before[b] as int]); }
                        else if a == j - 1 { assert(rank@[before[j as int] as int] < rank@[before[b] as int]); }
                        else { assert(rank@[before[a] as int] < rank@[before[b] as int]); }
                    } else {
                        assert(rank@[before[a] as int] < rank@[before[b] as int]);
                    }
                }
            }
            j -= 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|a: int, b: int| 0 <= a < b <= i
                implies rank@[#[trigger] v@[a] as int] < rank@[#[trigger] v@[b] as int] by {
                if b == j {
                    assert(v@[j - 1] != v@[j as int]);
                    assert(rank@[v@[j - 1] as int] != rank@[v@[j as int] as int]);
                    if a < j - 1 { assert(rank@[v@[a] as int] < rank@[v@[j - 1] as int]); }
                }
            }
        }
        i += 1;
    }
}

/// Merge two sorted sequences of distinct vertices.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires
        ranking(rank@, rank@.len() as int), below(a@, rank@.len() as int), below(b@, rank@.len() as int),
        sorted_by(a@, rank@), sorted_by(b@, rank@),
        forall|i: int, j: int| 0 <= i < a@.len() && 0 <= j < b@.len() ==> #[trigger] a@[i] != #[trigger] b@[j],
    ensures
        out@.len() == a@.len() + b@.len(), sorted_by(out@, rank@), out@.no_duplicates(),
        below(out@, rank@.len() as int),
        forall|w: usize| #[trigger] out@.contains(w) <==> (a@.contains(w) || b@.contains(w)),
))]
fn merge_sorted(a: &Vec<usize>, b: &Vec<usize>, rank: &Vec<usize>) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    let mut i: usize = 0;
    let mut j: usize = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            ranking(rank@, rank@.len() as int), below(a@, rank@.len() as int), below(b@, rank@.len() as int),
            sorted_by(a@, rank@), sorted_by(b@, rank@),
            forall|i: int, j: int| 0 <= i < a@.len() && 0 <= j < b@.len() ==> #[trigger] a@[i] != #[trigger] b@[j],
            i <= a@.len(), j <= b@.len(), out@.len() == i + j,
            sorted_by(out@, rank@), below(out@, rank@.len() as int),
            i < a@.len() ==> forall|p: int| 0 <= p < out@.len() ==> rank@[#[trigger] out@[p] as int] < rank@[a@[i as int] as int],
            j < b@.len() ==> forall|p: int| 0 <= p < out@.len() ==> rank@[#[trigger] out@[p] as int] < rank@[b@[j as int] as int],
            forall|p: int| 0 <= p < out@.len() ==> (exists|q: int| 0 <= q < i && a@[q] == #[trigger] out@[p])
                || (exists|q: int| 0 <= q < j && b@[q] == out@[p]),
            forall|q: int| 0 <= q < i ==> out@.contains(#[trigger] a@[q]),
            forall|q: int| 0 <= q < j ==> out@.contains(#[trigger] b@[q]),
        decreases a@.len() + b@.len() - i - j,
    ))]
    while i < a.len() || j < b.len() {
        let take_a = j == b.len() || (i < a.len() && rank[a[i]] < rank[b[j]]);
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = out@; }
        let e = if take_a { a[i] } else { b[j] };
        #[cfg(verus_keep_ghost)]
        proof! {
            if take_a && j < b@.len() { assert(rank@[a@[i as int] as int] < rank@[b@[j as int] as int]); }
            if !take_a && i < a@.len() {
                assert(a@[i as int] != b@[j as int]);
                assert(rank@[a@[i as int] as int] != rank@[b@[j as int] as int]);
            }
        }
        out.push(e);
        #[cfg(verus_keep_ghost)]
        proof! {
            push_contains(before, e);
            assert(out@[out@.len() - 1] == e);
            assert forall|p: int, q: int| 0 <= p < q < out@.len()
                implies rank@[#[trigger] out@[p] as int] < rank@[#[trigger] out@[q] as int] by {
                if q < before.len() { assert(out@[p] == before[p] && out@[q] == before[q]); }
                else { assert(out@[p] == before[p]); }
            }
            assert forall|p: int| 0 <= p < out@.len() implies (#[trigger] out@[p]) < rank@.len() by {
                if p < before.len() { assert(out@[p] == before[p]); }
            }
        }
        if take_a {
            #[cfg(verus_keep_ghost)]
            proof! {
                if i + 1 < a@.len() { assert(rank@[a@[i as int] as int] < rank@[a@[i + 1] as int]); }
                assert forall|p: int| 0 <= p < out@.len() implies (exists|q: int| 0 <= q < i + 1 && a@[q] == #[trigger] out@[p])
                    || (exists|q: int| 0 <= q < j && b@[q] == out@[p]) by {
                    if p < before.len() { assert(out@[p] == before[p]); } else { assert(a@[i as int] == out@[p]); }
                }
                assert forall|q: int| 0 <= q < i + 1 implies out@.contains(#[trigger] a@[q]) by {
                    if q < i { assert(before.contains(a@[q])); }
                }
                assert forall|q: int| 0 <= q < j implies out@.contains(#[trigger] b@[q]) by {
                    assert(before.contains(b@[q]));
                }
            }
            i += 1;
        } else {
            #[cfg(verus_keep_ghost)]
            proof! {
                if j + 1 < b@.len() { assert(rank@[b@[j as int] as int] < rank@[b@[j + 1] as int]); }
                assert forall|p: int| 0 <= p < out@.len() implies (exists|q: int| 0 <= q < i && a@[q] == #[trigger] out@[p])
                    || (exists|q: int| 0 <= q < j + 1 && b@[q] == out@[p]) by {
                    if p < before.len() { assert(out@[p] == before[p]); } else { assert(b@[j as int] == out@[p]); }
                }
                assert forall|q: int| 0 <= q < i implies out@.contains(#[trigger] a@[q]) by {
                    assert(before.contains(a@[q]));
                }
                assert forall|q: int| 0 <= q < j + 1 implies out@.contains(#[trigger] b@[q]) by {
                    if q < j { assert(before.contains(b@[q])); }
                }
            }
            j += 1;
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        sorted_distinct(out@, rank@);
        assert forall|w: usize| #[trigger] out@.contains(w) <==> (a@.contains(w) || b@.contains(w)) by {
            if out@.contains(w) {
                let p = choose|p: int| 0 <= p < out@.len() && out@[p] == w;
                if exists|q: int| 0 <= q < i && a@[q] == out@[p] {
                    let q = choose|q: int| 0 <= q < i && a@[q] == out@[p];
                    assert(a@.contains(a@[q]));
                } else {
                    let q = choose|q: int| 0 <= q < j && b@[q] == out@[p];
                    assert(b@.contains(b@[q]));
                }
            }
            if a@.contains(w) { let q = choose|q: int| 0 <= q < a@.len() && a@[q] == w; assert(out@.contains(a@[q])); }
            if b@.contains(w) { let q = choose|q: int| 0 <= q < b@.len() && b@[q] == w; assert(out@.contains(b@[q])); }
        }
    }
    out
}

/// Check for an ascending run in one pass, stopping at the first descent.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(ascending =>
    requires below(v@, rank@.len() as int),
    ensures ascending ==> sorted_by(v@, rank@),
))]
fn ascending_run(v: &Vec<usize>, rank: &Vec<usize>) -> bool {
    let mut i: usize = 1;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            1 <= i, below(v@, rank@.len() as int),
            forall|a: int, b: int| 0 <= a < b < i && b < v@.len() ==> rank@[#[trigger] v@[a] as int] < rank@[#[trigger] v@[b] as int],
        decreases v@.len() - i,
    ))]
    while i < v.len() {
        if rank[v[i - 1]] >= rank[v[i]] {
            return false;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|a: int, b: int| 0 <= a < b < i + 1 && b < v@.len()
                implies rank@[#[trigger] v@[a] as int] < rank@[#[trigger] v@[b] as int] by {
                if b == i && a < i - 1 { assert(rank@[v@[a] as int] < rank@[v@[i - 1] as int]); }
            }
        }
        i += 1;
    }
    true
}

/// Check for a strictly descending run in one pass, stopping at the first ascent.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(descending =>
    requires below(v@, rank@.len() as int),
    ensures descending ==> descending_by(v@, rank@),
))]
fn descending_run(v: &Vec<usize>, rank: &Vec<usize>) -> bool {
    let mut i: usize = 1;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            1 <= i, below(v@, rank@.len() as int),
            forall|a: int, b: int| 0 <= a < b < i && b < v@.len() ==> rank@[#[trigger] v@[a] as int] > rank@[#[trigger] v@[b] as int],
        decreases v@.len() - i,
    ))]
    while i < v.len() {
        if rank[v[i - 1]] <= rank[v[i]] {
            return false;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|a: int, b: int| 0 <= a < b < i + 1 && b < v@.len()
                implies rank@[#[trigger] v@[a] as int] > rank@[#[trigger] v@[b] as int] by {
                if b == i && a < i - 1 { assert(rank@[v@[a] as int] > rank@[v@[i - 1] as int]); }
            }
        }
        i += 1;
    }
    true
}

/// Reverse a descending run into an ascending one.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(s =>
    requires descending_by(v@, rank@),
    ensures
        s@.len() == v@.len(), sorted_by(s@, rank@),
        forall|k: int| 0 <= k < s@.len() ==> #[trigger] s@[k] == v@[v@.len() - 1 - k],
        forall|w: usize| #[trigger] s@.contains(w) <==> v@.contains(w),
))]
fn reverse_run(v: &Vec<usize>, rank: &Vec<usize>) -> Vec<usize> {
    let mut s: Vec<usize> = Vec::new();
    let mut i = v.len();
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= v@.len(), s@.len() == v@.len() - i,
            forall|k: int| 0 <= k < s@.len() ==> #[trigger] s@[k] == v@[v@.len() - 1 - k],
        decreases i,
    ))]
    while i > 0 {
        i -= 1;
        s.push(v[i]);
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        let n = v@.len() as int;
        assert forall|a: int, b: int| 0 <= a < b < s@.len() implies rank@[#[trigger] s@[a] as int] < rank@[#[trigger] s@[b] as int] by {
            assert(rank@[v@[n - 1 - b] as int] > rank@[v@[n - 1 - a] as int]);
        }
        assert forall|w: usize| #[trigger] s@.contains(w) <==> v@.contains(w) by {
            if s@.contains(w) { let k = choose|k: int| 0 <= k < s@.len() && s@[k] == w; assert(v@[n - 1 - k] == w); }
            if v@.contains(w) { let k = choose|k: int| 0 <= k < n && v@[k] == w; assert(s@[n - 1 - k] == w); }
        }
    }
    s
}

/// Runs this short are sorted by insertion.
#[cfg_attr(verus_keep_ghost, verus_verify)]
const SMALL_SORT: usize = 16;

/// Merge sort by rank, O(n log n) for the affected regions. Each level first
/// checks in one pass for an ascending or descending run.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(s =>
    requires v@.no_duplicates(), below(v@, rank@.len() as int), ranking(rank@, rank@.len() as int),
    ensures
        s@.len() == v@.len(), s@.no_duplicates(), below(s@, rank@.len() as int),
        forall|w: usize| #[trigger] s@.contains(w) <==> v@.contains(w),
        sorted_by(s@, rank@),
    decreases v@.len(),
))]
fn sort_by_rank(v: Vec<usize>, rank: &Vec<usize>) -> Vec<usize> {
    // Ordered input, common in search discovery order, takes one pass.
    if ascending_run(&v, rank) {
        #[cfg(verus_keep_ghost)]
        proof! { sorted_distinct(v@, rank@); }
        return v;
    }
    if descending_run(&v, rank) {
        let s = reverse_run(&v, rank);
        #[cfg(verus_keep_ghost)]
        proof! {
            sorted_distinct(s@, rank@);
            assert forall|k: int| 0 <= k < s@.len() implies (#[trigger] s@[k]) < rank@.len() by {
                assert(s@[k] == v@[v@.len() - 1 - k]);
            }
        }
        return s;
    }
    let mut v = v;
    if v.len() <= SMALL_SORT {
        insertion_sort_by_rank(&mut v, rank);
        return v;
    }
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost whole = v@; }
    let mid = v.len() / 2;
    let right = v.split_off(mid);
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost left0 = v@;
        let ghost right0 = right@;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(left0 =~= whole.subrange(0, mid as int));
        assert(right0 =~= whole.subrange(mid as int, whole.len() as int));
        assert forall|p: int, q: int| 0 <= p < left0.len() && 0 <= q < left0.len() && p != q implies left0[p] != left0[q] by {
            assert(left0[p] == whole[p] && left0[q] == whole[q]);
        }
        assert forall|p: int, q: int| 0 <= p < right0.len() && 0 <= q < right0.len() && p != q implies right0[p] != right0[q] by {
            assert(right0[p] == whole[p + mid] && right0[q] == whole[q + mid]);
        }
        assert forall|p: int| 0 <= p < left0.len() implies (#[trigger] left0[p]) < rank@.len() by { assert(left0[p] == whole[p]); }
        assert forall|p: int| 0 <= p < right0.len() implies (#[trigger] right0[p]) < rank@.len() by { assert(right0[p] == whole[p + mid]); }
    }
    let left = sort_by_rank(v, rank);
    let right = sort_by_rank(right, rank);
    #[cfg(verus_keep_ghost)]
    proof! {
        // The halves came from disjoint positions of a duplicate-free sequence.
        assert forall|i: int, j: int| 0 <= i < left@.len() && 0 <= j < right@.len() implies #[trigger] left@[i] != #[trigger] right@[j] by {
            assert(left@.contains(left@[i]) && right@.contains(right@[j]));
            assert(left0.contains(left@[i]) && right0.contains(right@[j]));
            let p = choose|p: int| 0 <= p < left0.len() && left0[p] == left@[i];
            let q = choose|q: int| 0 <= q < right0.len() && right0[q] == right@[j];
            assert(left0[p] == whole[p] && right0[q] == whole[q + mid]);
        }
    }
    let s = merge_sorted(&left, &right, rank);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|w: usize| #[trigger] s@.contains(w) <==> whole.contains(w) by {
            if whole.contains(w) {
                let p = choose|p: int| 0 <= p < whole.len() && whole[p] == w;
                if p < mid { assert(left0[p] == w); assert(left0.contains(w)); assert(left@.contains(w)); }
                else { assert(right0[p - mid] == w); assert(right0.contains(w)); assert(right@.contains(w)); }
            }
            if left@.contains(w) {
                assert(left0.contains(w));
                let p = choose|p: int| 0 <= p < left0.len() && left0[p] == w;
                assert(whole[p] == w);
            }
            if right@.contains(w) {
                assert(right0.contains(w));
                let p = choose|p: int| 0 <= p < right0.len() && right0[p] == w;
                assert(whole[p + mid] == w);
            }
        }
    }
    s
}

/// Merge the ranks of two disjoint sorted regions.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires
        ranking(rank@, rank@.len() as int), below(b@, rank@.len() as int), below(f@, rank@.len() as int),
        sorted_by(b@, rank@), sorted_by(f@, rank@),
        forall|i: int, j: int| 0 <= i < b@.len() && 0 <= j < f@.len() ==> #[trigger] b@[i] != #[trigger] f@[j],
    ensures
        r@.len() == b@.len() + f@.len(),
        forall|i: int, j: int| 0 <= i < j < r@.len() ==> #[trigger] r@[i] < #[trigger] r@[j],
        forall|k: int| 0 <= k < b@.len() ==> #[trigger] r@[k] <= rank@[b@[k] as int],
        forall|k: int| 0 <= k < f@.len() ==> rank@[f@[k] as int] <= #[trigger] r@[b@.len() + k],
        forall|k: int| 0 <= k < r@.len() ==> rank_of_region(b@, f@, rank@, #[trigger] r@[k]),
))]
fn merge_ranks(b: &Vec<usize>, f: &Vec<usize>, rank: &Vec<usize>) -> Vec<usize> {
    let mut r: Vec<usize> = Vec::new();
    let mut i: usize = 0;
    let mut j: usize = 0;
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost mut pb: Seq<int> = Seq::empty();
        let ghost mut pf: Seq<int> = Seq::empty();
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            ranking(rank@, rank@.len() as int), below(b@, rank@.len() as int), below(f@, rank@.len() as int),
            sorted_by(b@, rank@), sorted_by(f@, rank@),
            forall|i: int, j: int| 0 <= i < b@.len() && 0 <= j < f@.len() ==> #[trigger] b@[i] != #[trigger] f@[j],
            i <= b@.len(), j <= f@.len(), r@.len() == i + j,
            forall|p: int, q: int| 0 <= p < q < r@.len() ==> #[trigger] r@[p] < #[trigger] r@[q],
            i < b@.len() ==> forall|p: int| 0 <= p < r@.len() ==> #[trigger] r@[p] < rank@[b@[i as int] as int],
            j < f@.len() ==> forall|p: int| 0 <= p < r@.len() ==> #[trigger] r@[p] < rank@[f@[j as int] as int],
            pb.len() == i, pf.len() == j,
            forall|k: int| 0 <= k < i ==> k <= #[trigger] pb[k] < r@.len() && r@[pb[k]] == rank@[b@[k] as int],
            forall|k: int| 0 <= k < j ==> #[trigger] pf[k] <= k + b@.len() && 0 <= pf[k] < r@.len()
                && r@[pf[k]] == rank@[f@[k] as int],
            forall|k: int| 0 <= k < r@.len() ==> rank_of_region(b@, f@, rank@, #[trigger] r@[k]),
        decreases b@.len() + f@.len() - i - j,
    ))]
    while i < b.len() || j < f.len() {
        let take_b = j == f.len() || (i < b.len() && rank[b[i]] < rank[f[j]]);
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost old_r = r@; }
        if take_b {
            let a = b[i];
            #[cfg(verus_keep_ghost)]
            proof! {
                if j < f@.len() {
                    assert(b@[i as int] != f@[j as int]);
                    assert(rank@[a as int] != rank@[f@[j as int] as int]);
                }
                assert(b@.contains(a));
            }
            r.push(rank[a]);
            #[cfg(verus_keep_ghost)]
            proof! {
                pb = pb.push((i + j) as int);
                if i + 1 < b@.len() { assert(rank@[b@[i as int] as int] < rank@[b@[i + 1] as int]); }
                assert forall|k: int| 0 <= k < r@.len() implies rank_of_region(b@, f@, rank@, #[trigger] r@[k]) by {
                    if k < old_r.len() { assert(r@[k] == old_r[k]); } else { assert(r@[k] == rank@[a as int]); }
                }
            }
            i += 1;
        } else {
            let a = f[j];
            #[cfg(verus_keep_ghost)]
            proof! {
                if i < b@.len() {
                    assert(b@[i as int] != f@[j as int]);
                    assert(rank@[a as int] != rank@[b@[i as int] as int]);
                }
                assert(f@.contains(a));
            }
            r.push(rank[a]);
            #[cfg(verus_keep_ghost)]
            proof! {
                pf = pf.push((i + j) as int);
                if j + 1 < f@.len() { assert(rank@[f@[j as int] as int] < rank@[f@[j + 1] as int]); }
                assert forall|k: int| 0 <= k < r@.len() implies rank_of_region(b@, f@, rank@, #[trigger] r@[k]) by {
                    if k < old_r.len() { assert(r@[k] == old_r[k]); } else { assert(r@[k] == rank@[a as int]); }
                }
            }
            j += 1;
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|k: int| 0 <= k < b@.len() implies #[trigger] r@[k] <= rank@[b@[k] as int] by {
            if k < pb[k] { assert(r@[k] < r@[pb[k]]); }
        }
        assert forall|k: int| 0 <= k < f@.len() implies rank@[f@[k] as int] <= #[trigger] r@[b@.len() + k] by {
            if pf[k] < b@.len() + k { assert(r@[pf[k]] < r@[b@.len() + k]); }
        }
    }
    r
}

/// The vertices that `y` reaches in the DAG through ranks below `x`'s, or a
/// DAG path from `y` to `x` when the search reaches `x`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::loop_isolation(false))]
#[cfg_attr(verus_keep_ghost, verus_spec(found =>
    requires
        closed(rows(succ@)), ranking(rank@, rows(succ@).len() as int), topological(rows(succ@), rank@),
        old(mark)@.len() == rows(succ@).len(), none_marked(old(mark)@),
        x < rows(succ@).len(), y < rows(succ@).len(), rank@[y as int] < rank@[x as int],
    ensures
        final(mark)@.len() == rows(succ@).len(),
        match found {
            Err(path) => usize_path(rows(succ@), path@, y as int, x as int) && none_marked(final(mark)@),
            Ok(f) => forward_region(rows(succ@), rank@, f@, x as int, y as int) && marks_are(final(mark)@, f@),
        },
))]
fn search_forward(succ: &Vec<Vec<usize>>, rank: &Vec<usize>, mark: &mut Vec<bool>, x: usize, y: usize)
    -> Result<Vec<usize>, Vec<usize>> {
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost g = rows(succ@); }
    #[cfg(verus_keep_ghost)]
    proof! { assert(rows_are(succ@, g)); }
    let ub = rank[x];
    let len = mark.len();
    // `f` lists the discovered vertices; `parent[i]` is the index in `f` of the
    // vertex that discovered `f[i]`. The stack holds indices into `f`.
    let mut f: Vec<usize> = Vec::new();
    f.push(y);
    let mut parent: Vec<usize> = Vec::new();
    parent.push(0);
    mark[y] = true;
    let mut stack: Vec<usize> = Vec::new();
    stack.push(0);
    #[cfg(verus_keep_ghost)]
    proof! {
        reach_self(g, y as int);
        assert(mark@.len() == len as int);
        push_contains(Seq::empty(), y);
        assert(f@ =~= seq![y]);
        assert(f@[0] == y);
        assert(stack@[0] == 0usize);
        assert(stack@.contains(0usize));
        assert forall|i: int| 0 <= i < f@.len() implies #[trigger] stack@.contains(i as usize) by { assert(i == 0); }
        assert forall|w: int| 0 <= w < mark@.len() implies (#[trigger] mark@[w] <==> f@.contains(w as usize)) by {
            if w == y as int { assert(f@[0] == y); }
            else if f@.contains(w as usize) { assert(f@[0] == w as usize); }
        }
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            mark@.len() == g.len(), marks_are(mark@, f@),
            f@.no_duplicates(), f@.contains(y), below(f@, g.len() as int),
            f@.len() >= 1, f@[0] == y, parent@.len() == f@.len(), parent@[0] == 0,
            forall|i: int| 1 <= i < f@.len() ==> (#[trigger] parent@[i]) < i
                && edge(g, f@[parent@[i] as int] as int, f@[i] as int),
            forall|i: int| 0 <= i < f@.len() ==> rank@[y as int] <= rank@[#[trigger] f@[i] as int] < ub,
            forall|i: int| 0 <= i < f@.len() ==> reaches(g, y as int, #[trigger] f@[i] as int),
            forall|j: int| 0 <= j < stack@.len() ==> (#[trigger] stack@[j]) < f@.len(),
            forall|i: int| 0 <= i < f@.len() && !stack@.contains(i as usize)
                ==> forward_closed(g, rank@, mark@, #[trigger] f@[i] as int, x as int),
        decreases g.len() - f@.len(), stack@.len(),
    ))]
    while stack.len() > 0 {
        #[cfg(verus_keep_ghost)]
        proof! { distinct_bounded(f@, g.len() as int); }
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost f0 = f@.len();
            let ghost s0 = stack@.len();
            let ghost stack0 = stack@;
        }
        let idx = stack.pop().unwrap();
        let u = f[idx];
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(stack@ =~= stack0.drop_last());
            assert(stack0[stack0.len() - 1] == idx);
            assert(idx < f@.len());
            assert(u < g.len());
            assert forall|i: int| 0 <= i < f@.len() && !stack@.contains(i as usize) && i != idx
                implies forward_closed(g, rank@, mark@, #[trigger] f@[i] as int, x as int) by {
                if stack0.contains(i as usize) {
                    let t = choose|t: int| 0 <= t < stack0.len() && stack0[t] == i as usize;
                    if t < stack0.len() - 1 { assert(stack@[t] == i as usize); }
                }
            }
        }
        let row = &succ[u];
        #[cfg(verus_keep_ghost)]
        proof! { assert(row@ == g[u as int]); }
        let mut k: usize = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                0 <= k <= row@.len(), row@ == g[u as int], u < g.len(), idx < f@.len(), f@[idx as int] == u,
                mark@.len() == g.len(), marks_are(mark@, f@),
                f@.no_duplicates(), f@.contains(y), below(f@, g.len() as int),
                f@.len() >= 1, f@[0] == y, parent@.len() == f@.len(), parent@[0] == 0,
                forall|i: int| 1 <= i < f@.len() ==> (#[trigger] parent@[i]) < i
                    && edge(g, f@[parent@[i] as int] as int, f@[i] as int),
                forall|i: int| 0 <= i < f@.len() ==> rank@[y as int] <= rank@[#[trigger] f@[i] as int] < ub,
                forall|i: int| 0 <= i < f@.len() ==> reaches(g, y as int, #[trigger] f@[i] as int),
                forall|j: int| 0 <= j < stack@.len() ==> (#[trigger] stack@[j]) < f@.len(),
                forall|i: int| 0 <= i < f@.len() && !stack@.contains(i as usize) && i != idx
                    ==> forward_closed(g, rank@, mark@, #[trigger] f@[i] as int, x as int),
                forall|kk: int| 0 <= kk < k ==> {
                    let v = #[trigger] g[u as int][kk];
                    v != x && (rank@[v as int] < ub ==> mark@[v as int])
                },
                f@.len() >= f0, stack@.len() + f0 == s0 - 1 + f@.len(),
            decreases row@.len() - k,
        ))]
        while k < row.len() {
            let v = row[k];
            #[cfg(verus_keep_ghost)]
            proof! { assert(v == g[u as int][k as int]); assert(v < g.len()); }
            if v == x {
                let mut path = trace(succ, &f, &parent, idx);
                path.push(x);
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(edge(g, u as int, x as int));
                    usize_path_push(g, path@.drop_last(), y as int, u as int, x as int);
                    assert(path@ =~= path@.drop_last().push(x));
                }
                let none: Vec<usize> = Vec::new();
                clear_marks(mark, &f, &none);
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert forall|w: int| 0 <= w < mark@.len() implies !(#[trigger] mark@[w]) by {
                        if mark@[w] { assert(none@.contains(w as usize)); }
                    }
                }
                return Err(path);
            }
            if !mark[v] && rank[v] < ub {
                #[cfg(verus_keep_ghost)]
                proof_decl! {
                    let ghost before_mark = mark@;
                    let ghost before_f = f@;
                    let ghost before_parent = parent@;
                    let ghost before_stack = stack@;
                }
                let n = f.len();
                mark[v] = true;
                f.push(v);
                parent.push(idx);
                stack.push(n);
                #[cfg(verus_keep_ghost)]
                proof! {
                    push_contains(before_f, v);
                    assert(!before_f.contains(v));
                    let iu = idx as int;
                    assert(reaches(g, y as int, before_f[iu] as int));
                    assert(edge(g, u as int, v as int));
                    reach_step(g, y as int, u as int, v as int);
                    assert(f@[n as int] == v);
                    assert forall|a: int, c: int| 0 <= a < f@.len() && 0 <= c < f@.len() && a != c
                        implies f@[a] != f@[c] by {
                        if a < before_f.len() && c < before_f.len() { assert(f@[a] == before_f[a] && f@[c] == before_f[c]); }
                        else if a < before_f.len() { assert(f@[a] == before_f[a] && before_f.contains(f@[a])); }
                        else if c < before_f.len() { assert(f@[c] == before_f[c] && before_f.contains(f@[c])); }
                    }
                    assert forall|i: int| 1 <= i < f@.len() implies (#[trigger] parent@[i]) < i
                        && edge(g, f@[parent@[i] as int] as int, f@[i] as int) by {
                        if i < n {
                            assert(parent@[i] == before_parent[i] && f@[i] == before_f[i]);
                            assert(f@[parent@[i] as int] == before_f[before_parent[i] as int]);
                        } else {
                            assert(parent@[i] == idx && f@[idx as int] == u);
                        }
                    }
                    assert forall|i: int| 0 <= i < f@.len() implies rank@[y as int] <= rank@[#[trigger] f@[i] as int] < ub by {
                        if i < n { assert(f@[i] == before_f[i]); }
                    }
                    assert forall|i: int| 0 <= i < f@.len() implies reaches(g, y as int, #[trigger] f@[i] as int) by {
                        if i < n { assert(f@[i] == before_f[i]); }
                    }
                    assert forall|j: int| 0 <= j < stack@.len() implies (#[trigger] stack@[j]) < f@.len() by {
                        if j < before_stack.len() { assert(stack@[j] == before_stack[j]); }
                    }
                    assert forall|i: int| 0 <= i < f@.len() && !stack@.contains(i as usize) && i != idx
                        implies forward_closed(g, rank@, mark@, #[trigger] f@[i] as int, x as int) by {
                        if i == n { assert(stack@[stack@.len() - 1] == n); }
                        assert(i < n);
                        assert(f@[i] == before_f[i]);
                        if before_stack.contains(i as usize) {
                            let t = choose|t: int| 0 <= t < before_stack.len() && before_stack[t] == i as usize;
                            assert(stack@[t] == i as usize);
                        }
                        assert(forward_closed(g, rank@, before_mark, before_f[i] as int, x as int));
                    }
                }
            }
            k += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(forward_closed(g, rank@, mark@, u as int, x as int));
            distinct_bounded(f@, g.len() as int);
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|i: int, k: int| 0 <= i < f@.len() && 0 <= k < g[f@[i] as int].len() implies {
            let v = #[trigger] g[f@[i] as int][k];
            v as int != x && (rank@[v as int] < rank@[x as int] ==> f@.contains(v))
        } by {
            assert(!stack@.contains(i as usize));
            assert(forward_closed(g, rank@, mark@, f@[i] as int, x as int));
            let v = g[f@[i] as int][k];
            assert(v < g.len());
        }
    }
    Ok(f)
}

/// Follow the discovery links from `f[idx]` back to `f[0]` and return that
/// DAG path in forward order.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(path =>
    requires
        idx < f@.len(), parent@.len() == f@.len(), parent@[0] == 0,
        forall|i: int| 1 <= i < f@.len() ==> (#[trigger] parent@[i]) < i
            && edge(rows(succ@), f@[parent@[i] as int] as int, f@[i] as int),
    ensures usize_path(rows(succ@), path@, f@[0] as int, f@[idx as int] as int),
))]
fn trace(succ: &Vec<Vec<usize>>, f: &Vec<usize>, parent: &Vec<usize>, idx: usize) -> Vec<usize> {
    let _ = succ;
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost g = rows(succ@); }
    // Walk backward first, collecting the reversed path.
    let mut reversed: Vec<usize> = Vec::new();
    reversed.push(f[idx]);
    let mut i = idx;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i < f@.len(), idx < f@.len(), parent@.len() == f@.len(), parent@[0] == 0,
            forall|i: int| 1 <= i < f@.len() ==> (#[trigger] parent@[i]) < i
                && edge(g, f@[parent@[i] as int] as int, f@[i] as int),
            reversed@.len() >= 1, reversed@[0] == f@[idx as int],
            reversed@[reversed@.len() - 1] == f@[i as int],
            forall|k: int| 0 <= k < reversed@.len() - 1
                ==> edge(g, reversed@[k + 1] as int, (#[trigger] reversed@[k]) as int),
        decreases i,
    ))]
    while i != 0 {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = reversed@; }
        let from = parent[i];
        reversed.push(f[from]);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|k: int| 0 <= k < reversed@.len() - 1
                implies edge(g, reversed@[k + 1] as int, (#[trigger] reversed@[k]) as int) by {
                if k < before.len() - 1 { assert(reversed@[k] == before[k] && reversed@[k + 1] == before[k + 1]); }
                else { assert(reversed@[k] == f@[i as int] && reversed@[k + 1] == f@[from as int]); }
            }
        }
        i = from;
    }
    let mut path: Vec<usize> = Vec::new();
    let mut k = reversed.len();
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            k <= reversed@.len(), path@.len() == reversed@.len() - k,
            forall|j: int| 0 <= j < path@.len() ==> #[trigger] path@[j] == reversed@[reversed@.len() - 1 - j],
        decreases k,
    ))]
    while k > 0 {
        k -= 1;
        path.push(reversed[k]);
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        let n = reversed@.len() as int;
        assert(path@[0] == reversed@[n - 1]);
        assert(path@[n - 1] == reversed@[0]);
        assert forall|j: int| 0 <= j < path@.len() - 1
            implies edge(g, (#[trigger] path@[j]) as int, path@[j + 1] as int) by {
            assert(path@[j] == reversed@[n - 1 - j] && path@[j + 1] == reversed@[n - 2 - j]);
            assert(edge(g, reversed@[(n - 2 - j) + 1] as int, reversed@[n - 2 - j] as int));
        }
    }
    path
}

/// The vertices that reach `x` in the DAG through ranks above `y`'s.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::loop_isolation(false))]
#[cfg_attr(verus_keep_ghost, verus_spec(b =>
    requires
        closed(rows(pred@)), closed(rows(succ@)), mirrors(rows(succ@), rows(pred@)),
        ranking(rank@, rows(succ@).len() as int),
        topological(rows(succ@), rank@), old(mark)@.len() == rows(succ@).len(), marks_are(old(mark)@, f@),
        x < rows(succ@).len(), y < rows(succ@).len(), rank@[y as int] < rank@[x as int],
        forward_region(rows(succ@), rank@, f@, x as int, y as int),
    ensures
        final(mark)@.len() == rows(succ@).len(),
        backward_region(rows(pred@), rank@, f@, b@, x as int, y as int),
        marks_either(final(mark)@, f@, b@),
))]
fn search_backward(succ: &Vec<Vec<usize>>, pred: &Vec<Vec<usize>>, rank: &Vec<usize>, mark: &mut Vec<bool>,
    x: usize, y: usize, f: &Vec<usize>) -> Vec<usize> {
    let _ = succ;
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost g = rows(succ@);
        let ghost p = rows(pred@);
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(rows_are(pred@, p)); }
    let lb = rank[y];
    let len = mark.len();
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(mark@.len() == len as int);
        if f@.contains(x) {
            let i = choose|i: int| 0 <= i < f@.len() && f@[i] == x;
            assert(rank@[f@[i] as int] < rank@[x as int]);
        }
    }
    let mut b: Vec<usize> = Vec::new();
    b.push(x);
    mark[x] = true;
    let mut stack: Vec<usize> = Vec::new();
    stack.push(x);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(b@ =~= seq![x]);
        assert(b@[0] == x);
        assert forall|w: int| 0 <= w < mark@.len()
            implies (#[trigger] mark@[w] <==> (f@.contains(w as usize) || b@.contains(w as usize))) by {
            if b@.contains(w as usize) { let i = choose|i: int| 0 <= i < b@.len() && b@[i] == w as usize; assert(i == 0); }
            if w == x as int { assert(b@[0] == x); }
        }
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            mark@.len() == g.len(), marks_either(mark@, f@, b@),
            b@.no_duplicates(), b@.contains(x), below(b@, g.len() as int),
            forall|i: int| 0 <= i < b@.len() ==> lb < rank@[#[trigger] b@[i] as int] <= rank@[x as int]
                && !f@.contains(b@[i]),
            forall|i: int| 0 <= i < stack@.len() ==> b@.contains(#[trigger] stack@[i]),
            forall|i: int| 0 <= i < b@.len() && !stack@.contains(#[trigger] b@[i])
                ==> backward_closed(p, rank@, mark@, b@[i] as int, y as int),
        decreases g.len() - f@.len() - b@.len(), stack@.len(),
    ))]
    while stack.len() > 0 {
        #[cfg(verus_keep_ghost)]
        proof! { disjoint_union_bounded(f@, b@, g.len() as int); }
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost b0 = b@.len();
            let ghost s0 = stack@.len();
            let ghost stack0 = stack@;
        }
        let w = stack.pop().unwrap();
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(stack@ =~= stack0.drop_last());
            assert(stack0[stack0.len() - 1] == w);
            assert(b@.contains(w));
            assert forall|i: int| 0 <= i < b@.len() && !stack@.contains(#[trigger] b@[i]) && b@[i] != w
                implies backward_closed(p, rank@, mark@, b@[i] as int, y as int) by {
                if stack0.contains(b@[i]) {
                    let t = choose|t: int| 0 <= t < stack0.len() && stack0[t] == b@[i];
                    if t < stack0.len() - 1 { assert(stack@[t] == b@[i]); }
                }
            }
        }
        let row = &pred[w];
        #[cfg(verus_keep_ghost)]
        proof! { assert(row@ == p[w as int]); }
        let mut j: usize = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                0 <= j <= row@.len(), row@ == p[w as int], w < g.len(), b@.contains(w),
                mark@.len() == g.len(), marks_either(mark@, f@, b@),
                b@.no_duplicates(), b@.contains(x), below(b@, g.len() as int),
                forall|i: int| 0 <= i < b@.len() ==> lb < rank@[#[trigger] b@[i] as int] <= rank@[x as int]
                    && !f@.contains(b@[i]),
                forall|i: int| 0 <= i < stack@.len() ==> b@.contains(#[trigger] stack@[i]),
                forall|i: int| 0 <= i < b@.len() && !stack@.contains(#[trigger] b@[i]) && b@[i] != w
                    ==> backward_closed(p, rank@, mark@, b@[i] as int, y as int),
                forall|jj: int| 0 <= jj < j ==> {
                    let u = #[trigger] p[w as int][jj];
                    lb < rank@[u as int] ==> mark@[u as int]
                },
                b@.len() >= b0, stack@.len() + b0 == s0 - 1 + b@.len(),
            decreases row@.len() - j,
        ))]
        while j < row.len() {
            let u = row[j];
            #[cfg(verus_keep_ghost)]
            proof! { assert(u == p[w as int][j as int]); assert(u < g.len()); }
            if !mark[u] && rank[u] > lb {
                #[cfg(verus_keep_ghost)]
                proof_decl! {
                    let ghost before_mark = mark@;
                    let ghost before_b = b@;
                    let ghost before_stack = stack@;
                }
                mark[u] = true;
                b.push(u);
                stack.push(u);
                #[cfg(verus_keep_ghost)]
                proof! {
                    push_contains(before_b, u);
                    push_contains(before_stack, u);
                    assert(!before_b.contains(u) && !f@.contains(u));
                    assert(b@[b@.len() - 1] == u);
                    assert forall|a: int, c: int| 0 <= a < b@.len() && 0 <= c < b@.len() && a != c
                        implies b@[a] != b@[c] by {
                        if a < before_b.len() && c < before_b.len() { assert(b@[a] == before_b[a] && b@[c] == before_b[c]); }
                        else if a < before_b.len() { assert(b@[a] == before_b[a] && before_b.contains(b@[a])); }
                        else if c < before_b.len() { assert(b@[c] == before_b[c] && before_b.contains(b@[c])); }
                    }
                    assert forall|i: int| 0 <= i < b@.len() implies lb < rank@[#[trigger] b@[i] as int] <= rank@[x as int]
                        && !f@.contains(b@[i]) by {
                        if i < before_b.len() { assert(b@[i] == before_b[i]); }
                        else {
                            // A predecessor of a backward vertex is ranked below it.
                            assert(p[w as int][j as int] == u);
                            assert(edge(g, u as int, w as int));
                            let kk = choose|kk: int| 0 <= kk < g[u as int].len() && #[trigger] g[u as int][kk] as int == w as int;
                            assert(rank@[u as int] < rank@[g[u as int][kk] as int]);
                            let ib = choose|ib: int| 0 <= ib < before_b.len() && before_b[ib] == w;
                            assert(rank@[before_b[ib] as int] <= rank@[x as int]);
                            assert(b@[i] == u);
                        }
                    }
                    assert forall|i: int| 0 <= i < b@.len() && !stack@.contains(#[trigger] b@[i]) && b@[i] != w
                        implies backward_closed(p, rank@, mark@, b@[i] as int, y as int) by {
                        if i < before_b.len() {
                            assert(b@[i] == before_b[i]);
                            assert(!before_stack.contains(before_b[i]));
                            assert(backward_closed(p, rank@, before_mark, b@[i] as int, y as int));
                        }
                    }
                    assert forall|i: int| 0 <= i < stack@.len() implies b@.contains(#[trigger] stack@[i]) by {
                        if i < before_stack.len() { assert(stack@[i] == before_stack[i]); assert(before_b.contains(stack@[i])); }
                    }
                }
            }
            j += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(backward_closed(p, rank@, mark@, w as int, y as int));
            disjoint_union_bounded(f@, b@, g.len() as int);
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|i: int, j: int| 0 <= i < b@.len() && 0 <= j < p[b@[i] as int].len() implies {
            let u = #[trigger] p[b@[i] as int][j];
            rank@[y as int] < rank@[u as int] ==> (f@.contains(u) || b@.contains(u))
        } by {
            assert(!stack@.contains(b@[i]));
            assert(backward_closed(p, rank@, mark@, b@[i] as int, y as int));
            let u = p[b@[i] as int][j];
            assert(u < g.len());
        }
    }
    b
}

/// Give the backward block the first merged ranks and the forward block the rest.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires
        old(rank)@.len() <= usize::MAX, r@.len() == b@.len() + f@.len(),
        b@.no_duplicates(), f@.no_duplicates(), below(b@, old(rank)@.len() as int), below(f@, old(rank)@.len() as int),
        forall|a: int, c: int| 0 <= a < b@.len() && 0 <= c < f@.len() ==> #[trigger] b@[a] != #[trigger] f@[c],
    ensures reassigned(old(rank)@, final(rank)@, f@, b@, r@),
))]
fn assign_ranks(rank: &mut Vec<usize>, b: &Vec<usize>, f: &Vec<usize>, r: &Vec<usize>) {
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost o0 = rank@;
        let ghost n = rank@.len() as int;
    }
    let len = rank.len();
    #[cfg(verus_keep_ghost)]
    proof! { assert(rank@.len() == len as int); }
    let nb = b.len();
    let total = r.len();
    #[cfg(verus_keep_ghost)]
    proof! { assert(r@.len() == total as int); }
    let mut j: usize = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            j <= nb, nb == b@.len(), r@.len() == nb + f@.len(), rank@.len() == o0.len(),
            o0.len() == n, n <= usize::MAX, r@.len() <= usize::MAX,
            b@.no_duplicates(), below(b@, n), below(f@, n),
            forall|jj: int| 0 <= jj < j ==> rank@[#[trigger] b@[jj] as int] == r@[jj],
            forall|w: int| 0 <= w < o0.len() && !(exists|jj: int| 0 <= jj < j && b@[jj] as int == w)
                ==> #[trigger] rank@[w] == o0[w],
        decreases nb - j,
    ))]
    while j < nb {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = rank@; }
        let w = b[j];
        rank[w] = r[j];
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|jj: int| 0 <= jj < j + 1 implies rank@[#[trigger] b@[jj] as int] == r@[jj] by {
                if jj < j { assert(b@[jj] != b@[j as int]); assert(before[b@[jj] as int] == r@[jj]); }
            }
            assert forall|w2: int| 0 <= w2 < o0.len() && !(exists|jj: int| 0 <= jj < j + 1 && b@[jj] as int == w2)
                implies #[trigger] rank@[w2] == o0[w2] by {
                assert(w2 != w as int);
                assert(!(exists|jj: int| 0 <= jj < j && b@[jj] as int == w2));
            }
        }
        j += 1;
    }
    let mut i: usize = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= f@.len(), nb == b@.len(), r@.len() == nb + f@.len(), rank@.len() == o0.len(),
            o0.len() == n, n <= usize::MAX, r@.len() <= usize::MAX,
            f@.no_duplicates(), below(b@, n), below(f@, n),
            forall|a: int, c: int| 0 <= a < b@.len() && 0 <= c < f@.len() ==> #[trigger] b@[a] != #[trigger] f@[c],
            forall|jj: int| 0 <= jj < nb ==> rank@[#[trigger] b@[jj] as int] == r@[jj],
            forall|ii: int| 0 <= ii < i ==> rank@[#[trigger] f@[ii] as int] == r@[nb + ii],
            forall|w: int| 0 <= w < o0.len() && !b@.contains(w as usize)
                && !(exists|ii: int| 0 <= ii < i && f@[ii] as int == w)
                ==> #[trigger] rank@[w] == o0[w],
        decreases f@.len() - i,
    ))]
    while i < f.len() {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = rank@; }
        let w = f[i];
        rank[w] = r[nb + i];
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|jj: int| 0 <= jj < nb implies rank@[#[trigger] b@[jj] as int] == r@[jj] by {
                assert(b@[jj] != f@[i as int]);
            }
            assert forall|ii: int| 0 <= ii < i + 1 implies rank@[#[trigger] f@[ii] as int] == r@[nb + ii] by {
                if ii < i { assert(f@[ii] != f@[i as int]); }
            }
            assert forall|w2: int| 0 <= w2 < o0.len() && !b@.contains(w2 as usize)
                && !(exists|ii: int| 0 <= ii < i + 1 && f@[ii] as int == w2)
                implies #[trigger] rank@[w2] == o0[w2] by {
                assert(w2 != w as int);
                assert(!(exists|ii: int| 0 <= ii < i && f@[ii] as int == w2));
            }
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|w: int| 0 <= w < o0.len() && !f@.contains(w as usize) && !b@.contains(w as usize)
            implies #[trigger] rank@[w] == o0[w] by {
            if exists|ii: int| 0 <= ii < f@.len() && f@[ii] as int == w {
                let ii = choose|ii: int| 0 <= ii < f@.len() && f@[ii] as int == w;
                assert(f@.contains(f@[ii]));
            }
            if exists|jj: int| 0 <= jj < nb && b@[jj] as int == w {
                let jj = choose|jj: int| 0 <= jj < nb && b@[jj] as int == w;
                assert(b@.contains(b@[jj]));
            }
        }
    }
}

#[cfg(all(test, not(verus_keep_ghost)))]
mod tests {
    use super::RobustOrder;

    fn respects_dag(order: &RobustOrder) {
        for (from, successors) in order.succ.iter().enumerate() {
            for &to in successors {
                assert!(order.rank[from] < order.rank[to]);
            }
        }
        assert!(order.mark.iter().all(|&mark| !mark));
    }

    #[test]
    fn reorders_acyclic_edges() {
        let mut order = RobustOrder::with_vertices(4);
        assert!(order.add_edge(3, 2).unwrap());
        assert!(order.add_edge(2, 1).unwrap());
        assert!(order.add_edge(1, 0).unwrap());
        assert!(order.cyclic_edges().is_empty());
        respects_dag(&order);
    }

    #[test]
    fn keeps_the_closing_edge_as_cyclic() {
        let mut order = RobustOrder::with_vertices(5);
        for (a, b) in [(0, 1), (1, 2), (2, 0), (4, 3), (3, 1)] {
            order.add_edge(a, b).unwrap();
        }
        assert_eq!(order.cyclic_edges(), &vec![(2, 0)]);
        assert!(order.is_cyclic(2, 0));
        respects_dag(&order);
    }

    /// Each witness walks DAG edges from the cyclic edge's head to its tail.
    fn witnesses_close_cycles(order: &RobustOrder) {
        assert_eq!(order.witnesses().len(), order.cyclic_edges().len());
        for (&(u, v), path) in order.cyclic_edges().iter().zip(order.witnesses()) {
            assert_eq!(path.first(), Some(&v));
            assert_eq!(path.last(), Some(&u));
            for step in path.windows(2) {
                assert!(order.succ[step[0]].contains(&step[1]));
            }
        }
    }

    #[test]
    fn witnesses_are_the_cycle() {
        let mut order = RobustOrder::with_vertices(6);
        for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0), (5, 4), (4, 5), (2, 2)] {
            order.add_edge(a, b).unwrap();
        }
        assert_eq!(order.cyclic_edges(), &vec![(3, 0), (4, 5), (2, 2)]);
        assert_eq!(order.witnesses(), &vec![vec![0, 1, 2, 3], vec![5, 4], vec![2]]);
        witnesses_close_cycles(&order);
        // Later edges keep the witnesses valid.
        order.add_edge(1, 3).unwrap();
        order.add_edge(3, 1).unwrap();
        witnesses_close_cycles(&order);
    }

    #[test]
    fn random_graphs_have_valid_witnesses() {
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut next = |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % n as u64) as usize
        };
        for _ in 0..300 {
            let n = 1 + next(12);
            let mut order = RobustOrder::with_vertices(n);
            for _ in 0..next(4 * n) {
                order.add_edge(next(n), next(n)).unwrap();
                respects_dag(&order);
                witnesses_close_cycles(&order);
            }
        }
    }

    #[test]
    fn self_loops_are_cyclic_and_bad_vertices_are_errors() {
        let mut order = RobustOrder::with_vertices(2);
        assert!(!order.add_edge(1, 1).unwrap());
        assert_eq!(order.add_edge(2, 0), Err(crate::batch_order::RepairError::UnknownVertex(2)));
        assert_eq!(order.add_edge(0, 7), Err(crate::batch_order::RepairError::UnknownVertex(7)));
    }
}
