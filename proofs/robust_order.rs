//! The cycle-tolerant order of `src/robust_order.rs` (Smith, arXiv:2306.05475).
//!
//! The production code is checked in place. The theorems here state what its
//! classification and errors mean:
//!
//! - An edge is cyclic only when it lies on a cycle: `add_edge` reports an
//!   edge as cyclic only with a DAG path from its head back to its tail, and
//!   every stored cyclic edge keeps such a path.
//! - Without cyclic edges the stored graph is acyclic, so the classification
//!   misses no cycle.
//! - The only error is `UnknownVertex`, returned exactly for an endpoint
//!   outside the graph, and it leaves the order unchanged.
//!
//! The same root also checks `src/batch_order.rs`, the batch repair the
//! scheduler uses, end to end: under the scheduler's premise an accepted
//! repair is a topological order of the new graph, a rejection leaves the
//! order unchanged, and each error names what is wrong with the input (see
//! `explains`). The contracts are in that file; `proofs/README.md` states them.
//! `validate_rows` accepts exactly the compiled graphs whose order is
//! topological, so a loaded program meets the same premise as a repair.
//!
//! `src/dependency_rows.rs` packs the captured edges into the rows the repair
//! and the sweep read, and reports exactly the edges that do not rise in the
//! old order, which discharges the repair's premise (`rows_meet_repair_premise`).
//!
//! The warm sweep is checked here too:
//!
//! - `src/dirty_sweep.rs`: `install` ranks an order's scheduled vertices, and
//!   `installed_order_ranks` shows that ranks installed from a topological
//!   order put every reader after its producers. `sweep` then visits dirty
//!   ranks in rising order, ends with no dirty rank, and runs or resolves every
//!   rank that started dirty and every reader of a run that notified.
//! - `warm_replay.rs`: a sweep with those guarantees computes the same values
//!   as a fresh evaluation of every slot (`warm_sweep_is_fresh`), given that
//!   the settled values were a fixed point, edited slots started dirty, each
//!   run reported its changes, and the grid memo restored fresh values. A fresh
//!   evaluation is the unique fixed point (`fresh_is_fixed`, `fixed_is_fresh`),
//!   so the premise carries from one warm frame to the next.
#![feature(proc_macro_hygiene)]
#![allow(unexpected_cfgs, dead_code, unused_imports)]
extern crate alloc;
use vstd::prelude::*;

#[path = "pearce_kelly.rs"]
pub mod pearce_kelly;
pub use pearce_kelly::*;

#[path = "../src/batch_order.rs"]
pub mod batch_order;
#[path = "../src/dirty_sweep.rs"]
pub mod dirty_sweep;
#[path = "../src/vec_memory.rs"]
pub mod vec_memory;
#[path = "../src/dependency_rows.rs"]
pub mod dependency_rows;
#[path = "warm_replay.rs"]
pub mod warm_replay;
#[path = "cycle_model.rs"]
pub mod cycle_model;
#[path = "../src/capture_order.rs"]
pub mod capture_order;
#[path = "../src/units.rs"]
pub mod units;
pub(crate) use units::Lu;
#[path = "../src/cycle_cut.rs"]
pub mod cycle_cut;
#[path = "../src/measurement.rs"]
pub mod measurement;
#[path = "../src/layout_tree/content_cache.rs"]
pub mod content_cache;
#[path = "../src/layout_tree/batch/order.rs"]
pub mod batch_frame_order;
#[path = "../src/layout_tree/batch/key_index.rs"]
pub mod key_index;
#[path = "../src/robust_order.rs"]
pub mod robust_order;

use batch_order::RepairError;
use robust_order::RobustOrder;

verus! {

/// The edges of `with_edge(g, x, y)` are the edges of `g` and `x -> y`.
pub proof fn with_edge_edges(g: Graph, x: int, y: int)
    requires 0 <= x < g.len(), 0 <= y <= usize::MAX,
    ensures forall|u: int, v: int| #[trigger] edge(with_edge(g, x, y), u, v) <==> (edge(g, u, v) || (u == x && v == y)),
{
    let h = with_edge(g, x, y);
    assert forall|u: int, v: int| #[trigger] edge(h, u, v) <==> (edge(g, u, v) || (u == x && v == y)) by {
        if edge(g, u, v) {
            let k = choose|k: int| 0 <= k < g[u].len() && #[trigger] g[u][k] as int == v;
            assert(h[u][k] == g[u][k]);
        }
        if u == x && v == y {
            assert(h[x][g[x].len() as int] as int == y);
        }
        if edge(h, u, v) && !(u == x && v == y) {
            let k = choose|k: int| 0 <= k < h[u].len() && #[trigger] h[u][k] as int == v;
            if u == x && k == g[x].len() { assert(h[u][k] as int == y); } else { assert(h[u][k] == g[u][k]); }
        }
    }
}

/// Adding an edge keeps every path.
pub proof fn reach_with_edge(g: Graph, x: int, y: int, a: int, b: int)
    requires 0 <= x < g.len(), 0 <= y <= usize::MAX, reaches(g, a, b),
    ensures reaches(with_edge(g, x, y), a, b),
{
    with_edge_edges(g, x, y);
    let h = with_edge(g, x, y);
    let p = choose|p: Seq<int>| is_path(g, p, a, b);
    assert forall|i: int| 0 <= i < p.len() - 1 implies edge(h, #[trigger] p[i], p[i + 1]) by {
        assert(edge(g, p[i], p[i + 1]));
    }
    assert(is_path(h, p, a, b));
}

/// A path as the production code returns it: consecutive vertices joined by
/// edges of `g`, from `a` to `b`.
pub open spec fn usize_path(g: Graph, p: Seq<usize>, a: int, b: int) -> bool {
    &&& p.len() >= 1
    &&& p[0] as int == a
    &&& p[p.len() - 1] as int == b
    &&& forall|i: int| 0 <= i < p.len() - 1 ==> edge(g, (#[trigger] p[i]) as int, p[i + 1] as int)
}

pub proof fn usize_path_reaches(g: Graph, p: Seq<usize>, a: int, b: int)
    requires usize_path(g, p, a, b),
    ensures reaches(g, a, b),
{
    let q = p.map_values(|w: usize| w as int);
    assert forall|i: int| 0 <= i < q.len() - 1 implies edge(g, #[trigger] q[i], q[i + 1]) by {
        assert(q[i] == p[i] as int && q[i + 1] == p[i + 1] as int);
    }
    assert(is_path(g, q, a, b));
}

pub proof fn usize_path_push(g: Graph, p: Seq<usize>, a: int, b: int, c: int)
    requires usize_path(g, p, a, b), edge(g, b, c), 0 <= c <= usize::MAX,
    ensures usize_path(g, p.push(c as usize), a, c),
{
    let q = p.push(c as usize);
    assert forall|i: int| 0 <= i < q.len() - 1 implies edge(g, (#[trigger] q[i]) as int, q[i + 1] as int) by {
        if i < p.len() - 1 { assert(q[i] == p[i] && q[i + 1] == p[i + 1]); }
        else { assert(q[i] == p[p.len() - 1]); }
    }
}

/// Adding an edge keeps every path.
pub proof fn usize_path_with_edge(g: Graph, x: int, y: int, p: Seq<usize>, a: int, b: int)
    requires 0 <= x < g.len(), 0 <= y <= usize::MAX, usize_path(g, p, a, b),
    ensures usize_path(with_edge(g, x, y), p, a, b),
{
    with_edge_edges(g, x, y);
    assert forall|i: int| 0 <= i < p.len() - 1 implies edge(with_edge(g, x, y), (#[trigger] p[i]) as int, p[i + 1] as int) by {
        assert(edge(g, p[i] as int, p[i + 1] as int));
    }
}

/// Every cyclic edge `u -> v` is stored, and its witness is a DAG path
/// `v ~> u`, so the edge followed by the witness is a cycle of the stored graph.
pub proof fn cyclic_edges_lie_on_cycles(o: RobustOrder, i: int)
    requires o.inv(), 0 <= i < o.cyclic@.len(),
    ensures ({
        let (u, v) = o.cyclic@[i];
        &&& o.stored(u as int, v as int)
        &&& usize_path(o.dag(), o.witness@[i]@, v as int, u as int)
        &&& forall|j: int| 0 <= j < o.witness@[i]@.len() - 1
            ==> #[trigger] o.stored(o.witness@[i]@[j] as int, o.witness@[i]@[j + 1] as int)
        &&& reaches(o.dag(), v as int, u as int)
    }),
{
    let (u, v) = o.cyclic@[i];
    assert(o.is_cyclic_edge(u as int, v as int));
    usize_path_reaches(o.dag(), o.witness@[i]@, v as int, u as int);
}

/// The ranks increase strictly along every DAG path, so with no cyclic edges
/// the stored graph has no cycle: a closed path has length one.
pub proof fn no_cyclic_edges_no_cycles(o: RobustOrder, p: Seq<int>, a: int)
    requires o.inv(), o.cyclic@.len() == 0, is_path(o.dag(), p, a, a),
    ensures
        p.len() == 1,
        forall|u: int, v: int| #[trigger] o.stored(u, v) <==> edge(o.dag(), u, v),
{
    path_ranks(o.dag(), o.rank@, p, a, a);
}

/// Every error is `UnknownVertex` for an endpoint outside the graph. In range,
/// `add_edge` always succeeds; an `Ok(false)` comes with a cycle witness.
pub proof fn add_edge_errors(old: RobustOrder, new: RobustOrder, from: usize, to: usize, result: Result<bool, RepairError>)
    requires
        old.inv(),
        // The postcondition of `RobustOrder::add_edge`.
        from as int >= old.vertices() ==> result == Err::<bool, RepairError>(RepairError::UnknownVertex(from)),
        (from as int) < old.vertices() && to as int >= old.vertices()
            ==> result == Err::<bool, RepairError>(RepairError::UnknownVertex(to)),
        (from as int) < old.vertices() && (to as int) < old.vertices() ==> result.is_ok(),
        result == Ok::<bool, RepairError>(false) ==> reaches(new.dag(), to as int, from as int),
    ensures
        result matches Err(e) ==> e == RepairError::UnknownVertex(from) || e == RepairError::UnknownVertex(to),
        result matches Err(RepairError::UnknownVertex(v)) ==> v as int >= old.vertices(),
        result != Err::<bool, RepairError>(RepairError::Cycle),
        result != Err::<bool, RepairError>(RepairError::Allocation),
        result == Ok::<bool, RepairError>(false) ==> reaches(new.dag(), to as int, from as int),
{
}

}

verus! {
/// Packed rows whose edges are reported meet the order repair's premise,
/// with the old order extended by the new vertices.
pub proof fn rows_meet_repair_premise(g: Seq<Seq<usize>>, positions: Seq<usize>, backward: Seq<(usize, usize)>)
    requires
        dependency_rows::reports(g, positions, backward), positions.len() <= g.len(), g.len() <= usize::MAX,
        forall|u: int, k: int| 0 <= u < g.len() && 0 <= k < g[u].len() ==> (#[trigger] g[u][k] as int) < g.len(),
    ensures ({
        let extended = positions + Seq::new((g.len() - positions.len()) as nat, |i: int| (positions.len() + i) as usize);
        &&& batch_order::repair_premise(g, extended, backward)
        &&& batch_order::additions_in(g, backward)
    }),
{
    let extended = positions + Seq::new((g.len() - positions.len()) as nat, |i: int| (positions.len() + i) as usize);
    assert forall|v: int| 0 <= v < g.len() implies #[trigger] extended[v] as int == dependency_rows::ext(positions, v) by {
        if v < positions.len() {
            assert(extended[v] == positions[v]);
        } else {
            assert(extended[v] == (positions.len() + (v - positions.len())) as usize);
        }
    }
    assert forall|u: int, k: int| 0 <= u < g.len() && 0 <= k < g[u].len() implies {
        let v = #[trigger] g[u][k];
        &&& (v as int) < g.len()
        &&& extended[u] < extended[v as int] || backward.contains((u as usize, v))
    } by {
        let v = g[u][k] as int;
        assert(extended[u] as int == dependency_rows::ext(positions, u) && extended[v] as int == dependency_rows::ext(positions, v));
    }
    assert forall|i: int| 0 <= i < backward.len()
        implies pearce_kelly::edge(g, (#[trigger] backward[i]).0 as int, backward[i].1 as int) by {
        let e = backward[i];
        let k = choose|k: int| 0 <= k < g[e.0 as int].len() && g[e.0 as int][k] == e.1;
        assert(g[e.0 as int][k] as int == e.1 as int);
    }
}
}
