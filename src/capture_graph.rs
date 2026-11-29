//! Capture the sizing graph of a frame.
//!
//! The batch scheduler captures every slot that its visible nodes need, and
//! for each slot the slots it reads, by running the verified request
//! dispatcher (`sizing_requests::request_inputs`) for every slot that is not
//! solved yet. Starting from each visible node's Final slots, and its flow or
//! share slot, capture queues each requested slot once, in breadth-first
//! order.
//!
//! Verified with Verus (`proofs/view.rs`): when capture succeeds, its edges
//! are exactly, reader by reader in queue order, the inputs the dispatcher
//! requests for each unsolved reader, as `(producer, reader)` vertex pairs;
//! every producer is queued; and a queued slot is ready exactly when it is
//! solved. Every slot queued after the roots is an input of an earlier
//! queued slot that is not ready, and every reader of an edge is queued and
//! not ready, which is the order the back-edge search assumes
//! (`cycle_cut::reach_order`). The store and the source are reached through
//! the contracts of [`CaptureStore`] and [`CaptureSource`].
#![allow(unexpected_cfgs)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
#[cfg(not(verus_keep_ghost))]
use super::cycle_rules;
#[cfg(verus_keep_ghost)]
use crate::cycles::kernel as cycle_rules;
use super::sizing_requests::{self, Request, RequestAccess, RequestModel, RequestSource};
use cycle_rules::{Kind, N_SLOTS, slot_index};

/// Why capture stopped.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CaptureError {
    /// A request names a slot outside the frame or a disabled node, or two
    /// requests disagree about a slot.
    InvalidGraph,
    /// Storage could not be reserved.
    Capacity,
}

/// What a queued slot computes. Its node is its vertex divided by `N_SLOTS`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug))]
pub(crate) struct Task {
    pub(crate) kind: Kind,
    pub(crate) vertical: bool,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Task {
    /// The request of this task at `vertex`.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(request =>
        ensures request == sizing_requests::target(vertex / N_SLOTS, self.vertical, self.kind),
        no_unwind
    ))]
    pub(crate) fn request(self, vertex: usize) -> Request<usize> {
        sizing_requests::target(vertex / N_SLOTS, self.vertical, self.kind)
    }
}

/// The tree as capture reads it.
#[cfg(not(verus_keep_ghost))]
pub(crate) trait CaptureSource: RequestSource<Id = usize> {
    fn is_solved(&self, slot: Request<usize>) -> bool;
    fn is_disabled(&self, node: usize) -> bool;
    fn root_extra(&self, node: usize) -> Option<Request<usize>>;
}

/// The capture's storage as the proofs see it.
#[cfg(not(verus_keep_ghost))]
pub(crate) trait CaptureView {}

/// The capture's storage: a task per vertex, the queue, and the edges.
#[cfg(not(verus_keep_ghost))]
pub(crate) trait CaptureStore: CaptureView {
    fn begin(&mut self, vertices: usize) -> Result<(), CaptureError>;
    fn vertex_count(&self) -> usize;
    fn task(&self, vertex: usize) -> Option<Task>;
    fn pending_len(&self) -> usize;
    fn pending_at(&self, index: usize) -> usize;
    fn queue(&mut self, vertex: usize, task: Task) -> Result<(), CaptureError>;
    fn record(&mut self, producer: usize, reader: usize) -> Result<(), CaptureError>;
}

#[cfg(verus_keep_ghost)]
verus! {
/// The tree as capture reads it.
pub(crate) trait CaptureSource: RequestSource<Id = usize> {
    spec fn solved(&self, slot: Request<usize>) -> bool;
    spec fn disabled(&self, node: usize) -> bool;
    spec fn extra_root(&self, node: usize) -> Option<Request<usize>>;

    fn is_solved(&self, slot: Request<usize>) -> (solved: bool)
        ensures solved == self.solved(slot),
        no_unwind;

    fn is_disabled(&self, node: usize) -> (disabled: bool)
        ensures disabled == self.disabled(node),
        no_unwind;

    fn root_extra(&self, node: usize) -> (extra: Option<Request<usize>>)
        ensures extra == self.extra_root(node),
        no_unwind;
}

/// The capture's storage as the proofs see it: a task per vertex, the
/// queue, and the edges.
pub(crate) trait CaptureView {
    spec fn tasks(&self) -> Seq<Option<Task>>;
    spec fn pending(&self) -> Seq<usize>;
    spec fn edges(&self) -> Seq<(usize, usize)>;
    /// The store's own bookkeeping of its edges holds (for the scheduler,
    /// the dependency rows' counts are those of the edges).
    spec fn counts(&self) -> bool;
}

/// The capture's storage: a task per vertex, the queue, and the edges.
pub(crate) trait CaptureStore: CaptureView {

    /// Start over with `vertices` unqueued vertices.
    fn begin(&mut self, vertices: usize) -> (result: Result<(), CaptureError>)
        ensures result is Ok ==> {
            &&& final(self).tasks() == Seq::new(vertices as nat, |i: int| None::<Task>)
            &&& final(self).pending() == Seq::<usize>::empty()
            &&& final(self).edges() == Seq::<(usize, usize)>::empty()
            &&& final(self).counts()
        },
        no_unwind;

    fn vertex_count(&self) -> (count: usize)
        ensures count == self.tasks().len(),
        no_unwind;

    fn task(&self, vertex: usize) -> (task: Option<Task>)
        requires vertex < self.tasks().len(),
        ensures task == self.tasks()[vertex as int],
        no_unwind;

    fn pending_len(&self) -> (len: usize)
        ensures len == self.pending().len(),
        no_unwind;

    fn pending_at(&self, index: usize) -> (vertex: usize)
        requires index < self.pending().len(),
        ensures vertex == self.pending()[index as int],
        no_unwind;

    /// Queue `vertex`, which has no task yet.
    fn queue(&mut self, vertex: usize, task: Task) -> (result: Result<(), CaptureError>)
        requires vertex < old(self).tasks().len(),
        ensures result is Ok ==> {
            &&& final(self).tasks() == old(self).tasks().update(vertex as int, Some(task))
            &&& final(self).pending() == old(self).pending().push(vertex)
            &&& final(self).edges() == old(self).edges()
            &&& (old(self).counts() ==> final(self).counts())
        },
        no_unwind;

    /// Record that `reader` reads `producer`.
    fn record(&mut self, producer: usize, reader: usize) -> (result: Result<(), CaptureError>)
        requires old(self).counts(), (producer as int) < old(self).tasks().len(),
        ensures result is Ok ==> {
            &&& final(self).counts()
            &&& final(self).tasks() == old(self).tasks()
            &&& final(self).pending() == old(self).pending()
            &&& final(self).edges() == old(self).edges().push((producer, reader))
        },
        no_unwind;
}

pub(crate) open spec fn axis_index(vertical: bool) -> usize { if vertical { 1 } else { 0 } }

/// The vertex of a request: its node's slots, then the slot.
pub(crate) open spec fn vertex_of(q: Request<usize>) -> int {
    q.node as int * N_SLOTS as int + slot_index(axis_index(q.vertical), q.kind) as int
}

pub(crate) open spec fn task_of(q: Request<usize>) -> Task { Task { kind: q.kind, vertical: q.vertical } }

/// A task sits at a vertex of its own slot.
pub(crate) open spec fn fits(task: Task, v: int) -> bool {
    v % N_SLOTS as int == slot_index(axis_index(task.vertical), task.kind) as int
}

/// The request of the queued vertex `v`.
pub(crate) open spec fn request_of(tasks: Seq<Option<Task>>, v: int) -> Request<usize> {
    let task = tasks[v]->Some_0;
    sizing_requests::target((v / N_SLOTS as int) as usize, task.vertical, task.kind)
}

pub(crate) open spec fn edge_of(q: Request<usize>, reader: usize) -> (usize, usize) { (vertex_of(q) as usize, reader) }

/// The queue lists each vertex with a task once, and every task fits its vertex.
pub(crate) open spec fn queued_ok(tasks: Seq<Option<Task>>, pending: Seq<usize>) -> bool {
    &&& forall|i: int| 0 <= i < pending.len() ==> (#[trigger] pending[i] as int) < tasks.len() && tasks[pending[i] as int] is Some
    &&& forall|i: int, j: int| 0 <= i < j < pending.len() ==> #[trigger] pending[i] != #[trigger] pending[j]
    &&& forall|v: int| 0 <= v < tasks.len() && (#[trigger] tasks[v]) is Some
        ==> pending.contains(v as usize) && fits(tasks[v]->Some_0, v)
}

/// `q` is queued with its task.
pub(crate) open spec fn is_queued(tasks: Seq<Option<Task>>, q: Request<usize>) -> bool {
    0 <= vertex_of(q) < tasks.len() && tasks[vertex_of(q)] == Some(task_of(q))
}

/// The edges captured for `reader`: none if it is solved, else one from each
/// of its inputs, in request order.
pub(crate) open spec fn row(topology: sizing_requests::Topology<usize>, solved: spec_fn(Request<usize>) -> bool,
    tasks: Seq<Option<Task>>, reader: usize) -> Seq<(usize, usize)>
{
    let q = request_of(tasks, reader as int);
    if solved(q) {
        Seq::empty()
    } else {
        sizing_requests::inputs(topology, q).map_values(|input: Request<usize>| edge_of(input, reader))
    }
}

/// The edges captured for `readers`, in order.
pub(crate) open spec fn captured(topology: sizing_requests::Topology<usize>, solved: spec_fn(Request<usize>) -> bool,
    tasks: Seq<Option<Task>>, readers: Seq<usize>) -> Seq<(usize, usize)>
    decreases readers.len(),
{
    if readers.len() == 0 {
        Seq::empty()
    } else {
        captured(topology, solved, tasks, readers.drop_last()) + row(topology, solved, tasks, readers.last())
    }
}

/// The requests that start the capture, node by node.
pub(crate) open spec fn roots_of<S: CaptureSource>(source: &S, visible: Seq<usize>) -> Seq<Request<usize>>
    decreases visible.len(),
{
    if visible.len() == 0 {
        Seq::empty()
    } else {
        let node = visible.last();
        let finals = seq![sizing_requests::target(node, false, Kind::Final), sizing_requests::target(node, true, Kind::Final)];
        let own = match source.extra_root(node) { Some(extra) => finals.push(extra), None => finals };
        roots_of(source, visible.drop_last()) + own
    }
}

pub(crate) open spec fn solved_by<S: CaptureSource>(source: &S) -> spec_fn(Request<usize>) -> bool {
    |q: Request<usize>| source.solved(q)
}

/// Capture has handled the first `cursor` queued readers: the edges are
/// their rows in queue order, each is ready exactly when it is solved, and
/// every input of an unsolved one is queued, as is every root.
pub(crate) open spec fn bfs<S: CaptureSource>(source: &S, tasks: Seq<Option<Task>>, pending: Seq<usize>,
    edges: Seq<(usize, usize)>, ready: Seq<bool>, cursor: int, visible: Seq<usize>, roots: int) -> bool
{
    &&& queued_ok(tasks, pending)
    &&& 0 <= roots <= pending.len() && 0 <= cursor <= pending.len()
    &&& forall|i: int| roots <= i < pending.len() ==> #[trigger] parent_read(pending, edges, ready, cursor, i)
    &&& edges == captured(source.topology(), solved_by(source), tasks, pending.subrange(0, cursor))
    &&& forall|i: int| 0 <= i < cursor ==> #[trigger] ready[pending[i] as int] == source.solved(request_of(tasks, pending[i] as int))
    &&& forall|i: int, j: int| 0 <= i < cursor && !source.solved(request_of(tasks, pending[i] as int))
        && 0 <= j < sizing_requests::inputs(source.topology(), request_of(tasks, pending[i] as int)).len()
        ==> is_queued(tasks, #[trigger] sizing_requests::inputs(source.topology(), request_of(tasks, #[trigger] pending[i] as int))[j])
    &&& forall|i: int| 0 <= i < roots_of(source, visible).len() ==> is_queued(tasks, #[trigger] roots_of(source, visible)[i])
}

/// The queued slot `pending[i]` is an input of a handled earlier slot that
/// is not ready.
pub(crate) open spec fn parent_read(pending: Seq<usize>, edges: Seq<(usize, usize)>, ready: Seq<bool>, cursor: int, i: int) -> bool {
    exists|j: int| 0 <= j < cursor && j < i && !ready[pending[j] as int] && edges.contains((pending[i], pending[j]))
}

/// The capture's storage after it stops: every queued reader is handled, so
/// the queue is closed under the inputs of its unsolved readers.
pub(crate) open spec fn capture_done<S: CaptureSource>(source: &S, tasks: Seq<Option<Task>>, pending: Seq<usize>,
    edges: Seq<(usize, usize)>, ready: Seq<bool>, visible: Seq<usize>, roots: int) -> bool
{
    &&& bfs(source, tasks, pending, edges, ready, pending.len() as int, visible, roots)
    // Every reader of an edge is queued and not ready.
    &&& forall|k: int| 0 <= k < edges.len() ==> pending.contains((#[trigger] edges[k]).1) && !ready[edges[k].1 as int]
}

/// Each captured edge belongs to an unsolved reader.
proof fn captured_readers(topology: sizing_requests::Topology<usize>, solved: spec_fn(Request<usize>) -> bool,
    tasks: Seq<Option<Task>>, readers: Seq<usize>, k: int)
    requires 0 <= k < captured(topology, solved, tasks, readers).len(),
    ensures exists|i: int| 0 <= i < readers.len() && readers[i] == captured(topology, solved, tasks, readers)[k].1
        && !solved(request_of(tasks, readers[i] as int)),
    decreases readers.len(),
{
    let init = readers.drop_last();
    let before = captured(topology, solved, tasks, init);
    let last = row(topology, solved, tasks, readers.last());
    assert(captured(topology, solved, tasks, readers) == before + last);
    if k < before.len() {
        captured_readers(topology, solved, tasks, init, k);
        let i = choose|i: int| 0 <= i < init.len() && init[i] == before[k].1 && !solved(request_of(tasks, init[i] as int));
        assert(readers[i] == init[i]);
    } else {
        let r = readers.last();
        let q = request_of(tasks, r as int);
        assert(!solved(q));
        let inputs = sizing_requests::inputs(topology, q);
        assert(last == inputs.map_values(|input: Request<usize>| edge_of(input, r)));
        assert(last[k - before.len()].1 == r);
        assert(readers[readers.len() - 1] == r);
    }
}

/// Each captured edge runs from an input of an unsolved reader to it.
proof fn captured_edge(topology: sizing_requests::Topology<usize>, solved: spec_fn(Request<usize>) -> bool,
    tasks: Seq<Option<Task>>, readers: Seq<usize>, k: int)
    requires 0 <= k < captured(topology, solved, tasks, readers).len(),
    ensures exists|i: int, j: int| 0 <= i < readers.len() && !solved(request_of(tasks, readers[i] as int))
        && 0 <= j < sizing_requests::inputs(topology, request_of(tasks, readers[i] as int)).len()
        && captured(topology, solved, tasks, readers)[k]
            == edge_of(sizing_requests::inputs(topology, request_of(tasks, readers[i] as int))[j], readers[i]),
    decreases readers.len(),
{
    let init = readers.drop_last();
    let before = captured(topology, solved, tasks, init);
    let last = row(topology, solved, tasks, readers.last());
    assert(captured(topology, solved, tasks, readers) == before + last);
    if k < before.len() {
        captured_edge(topology, solved, tasks, init, k);
        let (i, j) = choose|i: int, j: int| 0 <= i < init.len() && !solved(request_of(tasks, init[i] as int))
            && 0 <= j < sizing_requests::inputs(topology, request_of(tasks, init[i] as int)).len()
            && before[k] == edge_of(sizing_requests::inputs(topology, request_of(tasks, init[i] as int))[j], init[i]);
        assert(readers[i] == init[i]);
    } else {
        let r = readers.last();
        let q = request_of(tasks, r as int);
        assert(!solved(q));
        let j = k - before.len();
        assert(readers[readers.len() - 1] == r);
        assert(last[j] == edge_of(sizing_requests::inputs(topology, q)[j], r));
    }
}

/// A finished capture's queue is the order the back-edge search needs
/// (`capture_order::reach_order`), and its edges stay within the vertices.
pub(crate) proof fn capture_reach<S: CaptureSource>(source: &S, tasks: Seq<Option<Task>>, pending: Seq<usize>,
    edges: Seq<(usize, usize)>, ready: Seq<bool>, visible: Seq<usize>, roots: int)
    requires capture_done(source, tasks, pending, edges, ready, visible, roots),
    ensures
        crate::capture_order::reach_order(pending, pending.subrange(0, roots), ready, edges, tasks.len() as int),
        crate::capture_order::endpoints_below(edges, tasks.len() as int),
{
    let n = tasks.len() as int;
    let cursor = pending.len() as int;
    assert(pending.subrange(0, cursor) =~= pending);
    assert forall|i: int| roots <= i < pending.len()
        implies #[trigger] crate::capture_order::has_parent(pending, ready, edges, i) by {
        assert(parent_read(pending, edges, ready, cursor, i));
    }
    assert forall|i: int| 0 <= i < edges.len()
        implies (#[trigger] edges[i].0 as int) < n && (edges[i].1 as int) < n by {
        captured_edge(source.topology(), solved_by(source), tasks, pending, i);
        let (a, j) = choose|a: int, j: int| 0 <= a < pending.len() && !solved_by(source)(request_of(tasks, pending[a] as int))
            && 0 <= j < sizing_requests::inputs(source.topology(), request_of(tasks, pending[a] as int)).len()
            && edges[i] == edge_of(sizing_requests::inputs(source.topology(), request_of(tasks, pending[a] as int))[j], pending[a]);
        let input = sizing_requests::inputs(source.topology(), request_of(tasks, pending[a] as int))[j];
        assert(is_queued(tasks, input));
        assert(pending.contains(edges[i].1));
        let b = choose|b: int| 0 <= b < pending.len() && pending[b] == edges[i].1;
        assert((pending[b] as int) < n);
    }
}

/// The rows of queued readers depend only on their own tasks.
proof fn captured_stable(topology: sizing_requests::Topology<usize>, solved: spec_fn(Request<usize>) -> bool,
    tasks0: Seq<Option<Task>>, tasks1: Seq<Option<Task>>, readers: Seq<usize>)
    requires forall|i: int| 0 <= i < readers.len() ==> (#[trigger] readers[i] as int) < tasks0.len()
        && tasks0[readers[i] as int] is Some && tasks1[readers[i] as int] == tasks0[readers[i] as int],
    ensures captured(topology, solved, tasks1, readers) == captured(topology, solved, tasks0, readers),
    decreases readers.len(),
{
    if readers.len() > 0 {
        let init = readers.drop_last();
        assert forall|i: int| 0 <= i < init.len() implies (#[trigger] init[i] as int) < tasks0.len()
            && tasks0[init[i] as int] is Some && tasks1[init[i] as int] == tasks0[init[i] as int] by {
            assert(init[i] == readers[i]);
        }
        captured_stable(topology, solved, tasks0, tasks1, init);
        assert(readers.last() == readers[readers.len() - 1]);
        assert(request_of(tasks1, readers.last() as int) == request_of(tasks0, readers.last() as int));
    }
}

/// Handling one more reader adds its row.
proof fn captured_step(topology: sizing_requests::Topology<usize>, solved: spec_fn(Request<usize>) -> bool,
    tasks: Seq<Option<Task>>, pending: Seq<usize>, cursor: int)
    requires 0 <= cursor < pending.len(),
    ensures captured(topology, solved, tasks, pending.subrange(0, cursor + 1))
        == captured(topology, solved, tasks, pending.subrange(0, cursor)) + row(topology, solved, tasks, pending[cursor]),
{
    let next = pending.subrange(0, cursor + 1);
    assert(next.drop_last() =~= pending.subrange(0, cursor));
    assert(next.last() == pending[cursor]);
}

/// Handling the reader at `cursor` keeps the capture's facts.
#[verifier::rlimit(40)]
proof fn close_reader<S: CaptureSource>(source: &S, tasks0: Seq<Option<Task>>, pending0: Seq<usize>,
    edges0: Seq<(usize, usize)>, ready0: Seq<bool>, tasks1: Seq<Option<Task>>, pending1: Seq<usize>,
    edges1: Seq<(usize, usize)>, ready1: Seq<bool>, cursor: int, visible: Seq<usize>, roots: int)
    requires
        bfs(source, tasks0, pending0, edges0, ready0, cursor, visible, roots), cursor < pending0.len(),
        ready0.len() == tasks0.len(),
        ({
            let reader = pending0[cursor];
            let q = request_of(tasks0, reader as int);
            &&& ready1 == ready0.update(reader as int, source.solved(q))
            &&& source.solved(q) ==> tasks1 == tasks0 && pending1 == pending0 && edges1 == edges0
            &&& !source.solved(q) ==> grown(tasks1, pending1, edges1, tasks0, pending0, edges0,
                sizing_requests::inputs(source.topology(), q), reader)
        }),
    ensures bfs(source, tasks1, pending1, edges1, ready1, cursor + 1, visible, roots),
{
    let reader = pending0[cursor];
    let q = request_of(tasks0, reader as int);
    let topology = source.topology();
    let solved = solved_by(source);
    assert(tasks0[reader as int] is Some);
    // The queue grows at its end and keeps every task.
    assert(tasks1.len() == tasks0.len());
    assert(pending1.len() >= pending0.len());
    assert forall|i: int| 0 <= i < pending0.len() implies #[trigger] pending1[i] == pending0[i] by {
        if !source.solved(q) {
            assert(pending1.subrange(0, pending0.len() as int)[i] == pending0[i]);
        }
    }
    assert forall|u: int| 0 <= u < tasks0.len() && (#[trigger] tasks0[u]) is Some implies tasks1[u] == tasks0[u] by {}
    assert(pending1.subrange(0, cursor + 1) =~= pending0.subrange(0, cursor + 1));
    // The edges gain the reader's row.
    captured_step(topology, solved, tasks0, pending0, cursor);
    assert forall|i: int| 0 <= i < pending0.subrange(0, cursor + 1).len() implies
        (#[trigger] pending0.subrange(0, cursor + 1)[i] as int) < tasks0.len()
        && tasks0[pending0.subrange(0, cursor + 1)[i] as int] is Some
        && tasks1[pending0.subrange(0, cursor + 1)[i] as int] == tasks0[pending0.subrange(0, cursor + 1)[i] as int] by {
        assert(pending0.subrange(0, cursor + 1)[i] == pending0[i]);
    }
    captured_stable(topology, solved, tasks0, tasks1, pending0.subrange(0, cursor + 1));
    if !source.solved(q) {
        let inputs = sizing_requests::inputs(topology, q);
        assert(inputs.map_values(|p: Request<usize>| edge_of(p, reader)) == row(topology, solved, tasks0, reader));
    } else {
        assert(row(topology, solved, tasks0, reader) =~= Seq::<(usize, usize)>::empty());
        assert(edges0 + Seq::<(usize, usize)>::empty() =~= edges0);
    }
    // Readiness and queued inputs of handled readers.
    assert forall|i: int| 0 <= i < cursor + 1 implies #[trigger] ready1[pending1[i] as int]
        == source.solved(request_of(tasks1, pending1[i] as int)) by {
        assert(pending1[i] == pending0[i]);
        assert(request_of(tasks1, pending0[i] as int) == request_of(tasks0, pending0[i] as int));
        if i < cursor { assert(pending0[i] != pending0[cursor]); }
    }
    assert forall|i: int, j: int| 0 <= i < cursor + 1 && !source.solved(request_of(tasks1, pending1[i] as int))
        && 0 <= j < sizing_requests::inputs(topology, request_of(tasks1, pending1[i] as int)).len()
        implies is_queued(tasks1, #[trigger] sizing_requests::inputs(topology, request_of(tasks1, #[trigger] pending1[i] as int))[j]) by {
        assert(pending1[i] == pending0[i]);
        assert(request_of(tasks1, pending0[i] as int) == request_of(tasks0, pending0[i] as int));
        let input = sizing_requests::inputs(topology, request_of(tasks0, pending0[i] as int))[j];
        if i < cursor {
            assert(is_queued(tasks0, input));
        } else {
            assert(is_queued(tasks1, sizing_requests::inputs(topology, q)[j]));
        }
    }
    assert forall|i: int| 0 <= i < roots_of(source, visible).len() implies is_queued(tasks1, #[trigger] roots_of(source, visible)[i]) by {
        assert(is_queued(tasks0, roots_of(source, visible)[i]));
    }
    // Earlier edges stay, and each newly queued slot is an input of this reader.
    assert forall|x: (usize, usize)| edges0.contains(x) implies edges1.contains(x) by {
        if !source.solved(q) {
            let k = choose|k: int| 0 <= k < edges0.len() && edges0[k] == x;
            let added = sizing_requests::inputs(topology, q).map_values(|p: Request<usize>| edge_of(p, reader));
            assert(edges1 == edges0 + added);
            assert(edges1[k] == x);
        }
    }
    assert forall|i: int| roots <= i < pending1.len() implies #[trigger] parent_read(pending1, edges1, ready1, cursor + 1, i) by {
        if i < pending0.len() {
            assert(parent_read(pending0, edges0, ready0, cursor, i));
            let j = choose|j: int| 0 <= j < cursor && j < i && !ready0[pending0[j] as int] && edges0.contains((pending0[i], pending0[j]));
            assert(pending1[i] == pending0[i] && pending1[j] == pending0[j]);
            assert(pending0[j] != pending0[cursor]);
            assert(ready1[pending1[j] as int] == ready0[pending0[j] as int]);
        } else {
            assert(!source.solved(q));
            assert(edges1.contains((pending1[i], reader)));
            assert(pending1[cursor] == reader);
            assert(ready1[reader as int] == false);
        }
    }
}

fn ghost_push(emitted: Ghost<Seq<Request<usize>>>, q: Request<usize>) -> (next: Ghost<Seq<Request<usize>>>)
    ensures next@ == emitted@.push(q),
    no_unwind
{
    Ghost(emitted@.push(q))
}

fn ghost_empty() -> (empty: Ghost<Seq<Request<usize>>>)
    ensures empty@ == Seq::<Request<usize>>::empty(),
    no_unwind
{
    Ghost(Seq::empty())
}

fn ghost_edges<St: CaptureStore>(store: &St) -> (edges: Ghost<Seq<(usize, usize)>>)
    ensures edges@ == store.edges(),
    no_unwind
{
    Ghost(store.edges())
}

fn ghost_pending<St: CaptureStore>(store: &St) -> (pending: Ghost<Seq<usize>>)
    ensures pending@ == store.pending(),
    no_unwind
{
    Ghost(store.pending())
}

fn ghost_tasks<St: CaptureStore>(store: &St) -> (tasks: Ghost<Seq<Option<Task>>>)
    ensures tasks@ == store.tasks(),
    no_unwind
{
    Ghost(store.tasks())
}

proof fn vertex_parts(q: Request<usize>)
    ensures
        vertex_of(q) >= 0,
        vertex_of(q) / N_SLOTS as int == q.node as int,
        vertex_of(q) % N_SLOTS as int == slot_index(axis_index(q.vertical), q.kind) as int,
{
    let s = slot_index(axis_index(q.vertical), q.kind) as int;
    assert(0 <= s < N_SLOTS as int);
    let n = q.node as int;
    assert(vertex_of(q) == n * 10 + s);
    assert((n * 10 + s) / 10 == n && (n * 10 + s) % 10 == s) by (nonlinear_arith)
        requires 0 <= s < 10, n >= 0;
}

/// A queued request's vertex gives back the request.
proof fn queued_request(tasks: Seq<Option<Task>>, q: Request<usize>)
    requires is_queued(tasks, q),
    ensures request_of(tasks, vertex_of(q)) == q,
{
    vertex_parts(q);
}

/// A queue of distinct vertices below `n` holds at most `n` of them.
proof fn distinct_bounded(s: Seq<usize>, n: int)
    requires
        forall|i: int| 0 <= i < s.len() ==> (#[trigger] s[i] as int) < n,
        forall|i: int, j: int| 0 <= i < j < s.len() ==> #[trigger] s[i] != #[trigger] s[j],
    ensures s.len() <= if n < 0 { 0 } else { n },
    decreases if n < 0 { 0 } else { n },
{
    if n <= 0 {
        if s.len() > 0 { assert((s[0] as int) < n); }
    } else if exists|k: int| 0 <= k < s.len() && s[k] as int == n - 1 {
        let k = choose|k: int| 0 <= k < s.len() && s[k] as int == n - 1;
        let t = s.subrange(0, k) + s.subrange(k + 1, s.len() as int);
        assert(t.len() == s.len() - 1);
        assert forall|i: int| 0 <= i < t.len() implies (#[trigger] t[i] as int) < n - 1 by {
            if i < k { assert(t[i] == s[i]); assert(s[i] != s[k]); }
            else { assert(t[i] == s[i + 1]); assert(s[k] != s[i + 1]); }
        }
        assert forall|i: int, j: int| 0 <= i < j < t.len() implies #[trigger] t[i] != #[trigger] t[j] by {
            let a = if i < k { i } else { i + 1 };
            let b = if j < k { j } else { j + 1 };
            assert(t[i] == s[a] && t[j] == s[b]);
            assert(a < b);
        }
        distinct_bounded(t, n - 1);
    } else {
        assert forall|i: int| 0 <= i < s.len() implies (#[trigger] s[i] as int) < n - 1 by {
            assert(s[i] as int != n - 1);
        }
        distinct_bounded(s, n - 1);
    }
}
}

/// Queue `request` if it is new, and return its vertex.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires queued_ok(old(store).tasks(), old(store).pending()),
    ensures
        result is Ok ==> {
            let v = result->Ok_0;
            &&& v as int == vertex_of(request)
            &&& queued_ok(final(store).tasks(), final(store).pending())
            &&& final(store).tasks().len() == old(store).tasks().len()
            &&& is_queued(final(store).tasks(), request)
            &&& forall|u: int| 0 <= u < old(store).tasks().len() && (#[trigger] old(store).tasks()[u]) is Some
                ==> final(store).tasks()[u] == old(store).tasks()[u]
            &&& final(store).pending().len() >= old(store).pending().len()
            &&& final(store).pending().subrange(0, old(store).pending().len() as int) == old(store).pending()
            &&& final(store).pending() == old(store).pending() || final(store).pending() == old(store).pending().push(v)
            &&& final(store).edges() == old(store).edges()
            &&& (old(store).counts() ==> final(store).counts())
        },
    no_unwind
))]
fn enqueue<St: CaptureStore>(store: &mut St, request: Request<usize>) -> Result<usize, CaptureError> {
    let axis = if request.vertical { 1 } else { 0 };
    let base = match request.node.checked_mul(N_SLOTS) {
        Some(base) => base,
        None => return Err(CaptureError::InvalidGraph),
    };
    let vertex = match base.checked_add(slot_index(axis, request.kind)) {
        Some(vertex) => vertex,
        None => return Err(CaptureError::InvalidGraph),
    };
    if vertex >= store.vertex_count() {
        return Err(CaptureError::InvalidGraph);
    }
    let queued = Task { kind: request.kind, vertical: request.vertical };
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost tasks = store.tasks(); let ghost pending = store.pending(); }
    match store.task(vertex) {
        Some(existing) => {
            if existing.vertical == queued.vertical && same_kind(existing.kind, queued.kind) {
                #[cfg(verus_keep_ghost)]
                proof! { assert(pending.subrange(0, pending.len() as int) =~= pending); }
                Ok(vertex)
            } else {
                Err(CaptureError::InvalidGraph)
            }
        }
        None => {
            if let Err(error) = store.queue(vertex, queued) {
                return Err(error);
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                vertex_parts(request);
                let after = store.tasks();
                let queue = store.pending();
                assert(queue.subrange(0, pending.len() as int) =~= pending);
                assert forall|i: int| 0 <= i < queue.len() implies
                    (#[trigger] queue[i] as int) < after.len() && after[queue[i] as int] is Some by {
                    if i < pending.len() { assert(queue[i] == pending[i]); }
                }
                assert forall|i: int, j: int| 0 <= i < j < queue.len() implies #[trigger] queue[i] != #[trigger] queue[j] by {
                    if j == pending.len() {
                        assert(queue[i] == pending[i]);
                        assert(tasks[pending[i] as int] is Some);
                    } else {
                        assert(queue[i] == pending[i] && queue[j] == pending[j]);
                    }
                }
                assert forall|u: int| 0 <= u < after.len() && (#[trigger] after[u]) is Some implies
                    queue.contains(u as usize) && fits(after[u]->Some_0, u) by {
                    if u == vertex as int {
                        assert(queue[pending.len() as int] == vertex);
                    } else {
                        assert(after[u] == tasks[u]);
                        let k = choose|k: int| 0 <= k < pending.len() && pending[k] == u as usize;
                        assert(queue[k] == pending[k]);
                    }
                }
            }
            Ok(vertex)
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(same => ensures same == (a == b), no_unwind))]
fn same_kind(a: Kind, b: Kind) -> bool {
    match (a, b) {
        (Kind::Regular, Kind::Regular)
        | (Kind::Final, Kind::Final)
        | (Kind::Min, Kind::Min)
        | (Kind::Max, Kind::Max)
        | (Kind::EvenShare, Kind::EvenShare)
        | (Kind::Flow, Kind::Flow) => true,
        _ => false,
    }
}

/// The mutable state of one reader's requests.
#[cfg_attr(verus_keep_ghost, verus_verify)]
struct Inner<'a, St> {
    store: &'a mut St,
    failed: Option<CaptureError>,
    #[cfg(verus_keep_ghost)]
    emitted: Ghost<Seq<Request<usize>>>,
}

/// The request access of one reader: each request queues its slot and
/// records an edge to the reader.
#[cfg_attr(verus_keep_ghost, verus_verify)]
struct Access<'a, S: CaptureSource, St: CaptureStore> {
    source: &'a S,
    inner: Inner<'a, St>,
    reader: usize,
    #[cfg(verus_keep_ghost)]
    start_tasks: Ghost<Seq<Option<Task>>>,
    #[cfg(verus_keep_ghost)]
    start_pending: Ghost<Seq<usize>>,
    #[cfg(verus_keep_ghost)]
    start_edges: Ghost<Seq<(usize, usize)>>,
}

#[cfg(verus_keep_ghost)]
verus! {
/// Until a request fails, the store holds the start state with each request
/// queued and its edge recorded.
pub(crate) open spec fn grown(tasks: Seq<Option<Task>>, pending: Seq<usize>, edges: Seq<(usize, usize)>,
    start_tasks: Seq<Option<Task>>, start_pending: Seq<usize>, start_edges: Seq<(usize, usize)>,
    emitted: Seq<Request<usize>>, reader: usize) -> bool
{
    &&& queued_ok(tasks, pending)
    &&& tasks.len() == start_tasks.len()
    &&& forall|u: int| 0 <= u < start_tasks.len() && (#[trigger] start_tasks[u]) is Some ==> tasks[u] == start_tasks[u]
    &&& pending.len() >= start_pending.len()
    &&& pending.subrange(0, start_pending.len() as int) == start_pending
    &&& edges == start_edges + emitted.map_values(|q: Request<usize>| edge_of(q, reader))
    &&& forall|i: int| 0 <= i < emitted.len() ==> is_queued(tasks, #[trigger] emitted[i])
    &&& forall|i: int| start_pending.len() <= i < pending.len() ==> edges.contains((#[trigger] pending[i], reader))
}

impl<'a, S: CaptureSource, St: CaptureStore> Access<'a, S, St> {
    #[verifier::type_invariant]
    spec fn inv(&self) -> bool {
        self.inner.failed is None ==> grown(self.inner.store.tasks(), self.inner.store.pending(),
            self.inner.store.edges(), self.start_tasks@, self.start_pending@, self.start_edges@,
            self.inner.emitted@, self.reader) && self.inner.store.counts()
    }
}

impl<'a, S: CaptureSource, St: CaptureStore> RequestModel for Access<'a, S, St> {
    type Id = usize;
    type Source = S;
    type Event = Request<usize>;
    type Context = (Seq<Option<Task>>, Seq<usize>, Seq<(usize, usize)>, usize, St);

    #[verifier::prophetic]
    closed spec fn context(&self) -> Self::Context {
        (self.start_tasks@, self.start_pending@, self.start_edges@, self.reader, *final(self.inner.store))
    }

    closed spec fn topology(&self) -> sizing_requests::Topology<usize> { self.source.topology() }

    closed spec fn projection(&self) -> spec_fn(Request<usize>) -> Request<usize> { |q: Request<usize>| q }

    closed spec fn requests(&self) -> Seq<Request<usize>> { self.inner.emitted@ }
}
}

#[cfg(not(verus_keep_ghost))]
impl<S: CaptureSource, St: CaptureStore> RequestModel for Access<'_, S, St> {
    type Id = usize;
    type Source = S;
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<'a, St: CaptureStore> Inner<'a, St> {
    /// Queue `slot` and record its edge to `reader`, unless a request failed.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires
            old(self).failed is None ==> grown(old(self).store.tasks(), old(self).store.pending(),
                old(self).store.edges(), start_tasks@, start_pending@, start_edges@, old(self).emitted@, reader)
                && old(self).store.counts(),
        ensures
            final(self).emitted@ == old(self).emitted@.push(slot),
            *final(final(self).store) == *final(old(self).store),
            final(self).failed is None ==> grown(final(self).store.tasks(), final(self).store.pending(),
                final(self).store.edges(), start_tasks@, start_pending@, start_edges@, final(self).emitted@, reader)
                && final(self).store.counts(),
        no_unwind
    ))]
    fn step<S: CaptureSource>(
        &mut self,
        source: &S,
        reader: usize,
        slot: Request<usize>,
        #[cfg(verus_keep_ghost)] start_tasks: Ghost<Seq<Option<Task>>>,
        #[cfg(verus_keep_ghost)] start_pending: Ghost<Seq<usize>>,
        #[cfg(verus_keep_ghost)] start_edges: Ghost<Seq<(usize, usize)>>,
    ) {
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost emitted = self.emitted@;
            let ghost tasks0 = self.store.tasks();
            let ghost pending0 = self.store.pending();
            let ghost edges0 = self.store.edges();
        }
        if self.failed.is_none() {
            if source.is_disabled(slot.node) {
                self.failed = Some(CaptureError::InvalidGraph);
            } else {
                match enqueue(&mut *self.store, slot) {
                    Err(error) => self.failed = Some(error),
                    Ok(producer) => {
                        #[cfg(verus_keep_ghost)]
                        proof_decl! { let ghost tasks1 = self.store.tasks(); let ghost pending1 = self.store.pending(); }
                        if let Err(error) = self.store.record(producer, reader) {
                            self.failed = Some(error);
                        }
                        #[cfg(verus_keep_ghost)]
                        proof! {
                            if self.failed is None {
                                let start = start_pending@;
                                let pending = self.store.pending();
                                assert(pending.subrange(0, start.len() as int) =~= start) by {
                                    assert forall|i: int| 0 <= i < start.len() implies pending[i] == start[i] by {
                                        assert(pending1.subrange(0, pending0.len() as int)[i] == pending0[i]);
                                        assert(pending0.subrange(0, start.len() as int)[i] == start[i]);
                                    }
                                }
                                let pushed = emitted.push(slot);
                                assert(pushed.map_values(|q: Request<usize>| edge_of(q, reader))
                                    =~= emitted.map_values(|q: Request<usize>| edge_of(q, reader)).push(edge_of(slot, reader)));
                                assert forall|i: int| 0 <= i < pushed.len() implies is_queued(self.store.tasks(), #[trigger] pushed[i]) by {
                                    if i < emitted.len() {
                                        assert(pushed[i] == emitted[i]);
                                        assert(is_queued(tasks0, emitted[i]));
                                    }
                                }
                                let edges = self.store.edges();
                                assert(edges == edges0.push((producer, reader)));
                                assert forall|i: int| start.len() <= i < pending.len()
                                    implies edges.contains((#[trigger] pending[i], reader)) by {
                                    if i < pending0.len() {
                                        assert(pending1.subrange(0, pending0.len() as int)[i] == pending0[i]);
                                        assert(edges0.contains((pending0[i], reader)));
                                        let k = choose|k: int| 0 <= k < edges0.len() && edges0[k] == (pending0[i], reader);
                                        assert(edges[k] == edges0[k]);
                                    } else {
                                        assert(pending1 == pending0.push(producer));
                                        assert(pending[i] == producer);
                                        assert(edges[edges0.len() as int] == (producer, reader));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        #[cfg(verus_keep_ghost)]
        {
            self.emitted = ghost_push(self.emitted, slot);
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<'a, S: CaptureSource, St: CaptureStore> RequestAccess for Access<'a, S, St> {
    #[inline(always)]
    fn source(&self) -> &S {
        self.source
    }

    #[inline(always)]
    fn emit(&mut self, slot: Request<usize>) {
        #[cfg(verus_keep_ghost)]
        proof! { use_type_invariant(&*self); }
        self.inner.step(
            self.source,
            self.reader,
            slot,
            #[cfg(verus_keep_ghost)]
            self.start_tasks,
            #[cfg(verus_keep_ghost)]
            self.start_pending,
            #[cfg(verus_keep_ghost)]
            self.start_edges,
        );
    }
}

/// Capture the graph of `visible`'s slots over `vertices` vertices. Returns
/// the number of root slots, which lead the queue.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires
        old(ready)@.len() == vertices,
        forall|slot: Request<usize>| sizing_requests::ordered_children(source.topology(), slot),
    ensures
        final(ready)@.len() == vertices,
        result is Ok ==> {
            &&& final(store).tasks().len() == vertices
            &&& result->Ok_0 <= final(store).pending().len()
            &&& capture_done(source, final(store).tasks(), final(store).pending(), final(store).edges(),
                final(ready)@, visible@, result->Ok_0 as int)
            // The back-edge search's premise (`cycle_cut::back_edges`).
            &&& crate::capture_order::reach_order(final(store).pending(),
                final(store).pending().subrange(0, result->Ok_0 as int), final(ready)@, final(store).edges(), vertices as int)
            &&& crate::capture_order::endpoints_below(final(store).edges(), vertices as int)
            &&& final(store).counts()
        },
))]
pub(crate) fn capture<S: CaptureSource, St: CaptureStore>(
    source: &S,
    store: &mut St,
    visible: &[usize],
    vertices: usize,
    ready: &mut [bool],
) -> Result<usize, CaptureError> {
    store.begin(vertices)?;
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|v: int| 0 <= v < store.tasks().len() && (#[trigger] store.tasks()[v]) is Some implies false by {}
    }
    let mut index = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            index <= visible@.len(), store.tasks().len() == vertices, ready@.len() == vertices,
            queued_ok(store.tasks(), store.pending()), store.counts(),
            store.edges() == Seq::<(usize, usize)>::empty(),
            forall|i: int| 0 <= i < roots_of(source, visible@.subrange(0, index as int)).len()
                ==> is_queued(store.tasks(), #[trigger] roots_of(source, visible@.subrange(0, index as int))[i]),
        decreases visible@.len() - index,
    ))]
    while index < visible.len() {
        let node = visible[index];
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost prior = roots_of(source, visible@.subrange(0, index as int));
            let ghost first_tasks = store.tasks();
        }
        enqueue(store, sizing_requests::target(node, false, Kind::Final))?;
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost second_tasks = store.tasks(); }
        enqueue(store, sizing_requests::target(node, true, Kind::Final))?;
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost third_tasks = store.tasks(); }
        let extra = source.root_extra(node);
        if let Some(extra) = extra {
            enqueue(store, extra)?;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            let next = visible@.subrange(0, index + 1);
            assert(next.drop_last() =~= visible@.subrange(0, index as int));
            assert(next.last() == node);
            let finals = seq![sizing_requests::target(node, false, Kind::Final), sizing_requests::target(node, true, Kind::Final)];
            let own = match source.extra_root(node) { Some(extra) => finals.push(extra), None => finals };
            assert(roots_of(source, next) == prior + own);
            let now = store.tasks();
            assert forall|i: int| 0 <= i < (prior + own).len() implies is_queued(now, #[trigger] (prior + own)[i]) by {
                if i < prior.len() {
                    let q = prior[i];
                    assert((prior + own)[i] == q);
                    assert(is_queued(first_tasks, q));
                    assert(is_queued(second_tasks, q));
                    assert(is_queued(third_tasks, q));
                } else {
                    let q = own[i - prior.len()];
                    assert((prior + own)[i] == q);
                    if i - prior.len() == 0 {
                        assert(is_queued(second_tasks, q));
                        assert(is_queued(third_tasks, q));
                    } else if i - prior.len() == 1 {
                        assert(is_queued(third_tasks, q));
                    }
                }
            }
        }
        index += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(visible@.subrange(0, visible@.len() as int) =~= visible@); }
    let roots = store.pending_len();
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(store.pending().subrange(0, 0) =~= Seq::<usize>::empty());
        distinct_bounded(store.pending(), vertices as int);
    }
    let mut cursor = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            cursor <= store.pending().len() <= vertices, roots <= store.pending().len(),
            store.tasks().len() == vertices, ready@.len() == vertices, store.counts(),
            forall|slot: Request<usize>| sizing_requests::ordered_children(source.topology(), slot),
            bfs(source, store.tasks(), store.pending(), store.edges(), ready@, cursor as int, visible@, roots as int),
        decreases vertices - cursor,
    ))]
    while cursor < store.pending_len() {
        let reader = store.pending_at(cursor);
        let Some(task) = store.task(reader) else {
            return Err(CaptureError::InvalidGraph);
        };
        let request = task.request(reader);
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost tasks0 = store.tasks();
            let ghost pending0 = store.pending();
            let ghost edges0 = store.edges();
            let ghost ready0 = ready@;
        }
        let solved = source.is_solved(request);
        ready[reader] = solved;
        if !solved {
            #[cfg(verus_keep_ghost)]
            let start_tasks = ghost_tasks(store);
            #[cfg(verus_keep_ghost)]
            let start_pending = ghost_pending(store);
            #[cfg(verus_keep_ghost)]
            let start_edges = ghost_edges(store);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(edges0 + Seq::<Request<usize>>::empty().map_values(|q: Request<usize>| edge_of(q, reader)) =~= edges0);
                assert(pending0.subrange(0, pending0.len() as int) =~= pending0);
            }
            let access = Access {
                source,
                inner: Inner {
                    store: &mut *store,
                    failed: None,
                    #[cfg(verus_keep_ghost)]
                    emitted: ghost_empty(),
                },
                reader,
                #[cfg(verus_keep_ghost)]
                start_tasks,
                #[cfg(verus_keep_ghost)]
                start_pending,
                #[cfg(verus_keep_ghost)]
                start_edges,
            };
            let access = sizing_requests::request_inputs(access, request);
            #[cfg(verus_keep_ghost)]
            proof! {
                use_type_invariant(&access);
                let inputs = sizing_requests::inputs(source.topology(), request);
                assert(inputs.map_values(|q: Request<usize>| q) =~= inputs);
                assert(Seq::<Request<usize>>::empty() + inputs =~= inputs);
            }
            let Access { inner: Inner { store: _back, failed, .. }, .. } = access;
            if let Some(error) = failed {
                return Err(error);
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            close_reader(source, tasks0, pending0, edges0, ready0, store.tasks(), store.pending(), store.edges(), ready@,
                cursor as int, visible@, roots as int);
            distinct_bounded(store.pending(), vertices as int);
        }
        cursor += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        let edges = store.edges();
        let pending = store.pending();
        assert(pending.subrange(0, pending.len() as int) =~= pending);
        assert forall|k: int| 0 <= k < edges.len() implies pending.contains((#[trigger] edges[k]).1) && !ready@[edges[k].1 as int] by {
            captured_readers(source.topology(), solved_by(source), store.tasks(), pending, k);
            let i = choose|i: int| 0 <= i < pending.len() && pending[i] == edges[k].1
                && !source.solved(request_of(store.tasks(), pending[i] as int));
            assert(ready@[pending[i] as int] == source.solved(request_of(store.tasks(), pending[i] as int)));
        }
        capture_reach(source, store.tasks(), pending, edges, ready@, visible@, roots as int);
    }
    Ok(roots)
}
