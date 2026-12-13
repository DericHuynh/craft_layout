//! Pearce–Kelly batch ordering for an existing directed acyclic graph.
//!
//! The caller owns adjacency storage and supplies the graph after deleting old
//! constraints and applying the complete batch of added edges. Vertex IDs are
//! dense and remain stable across batches. A failed repair leaves the order
//! intact, so the caller can discard or rebuild the rejected graph.
//!
//! Verified with Verus (`proofs/robust_order.rs`): when every edge that does
//! not rise in the old order is reported as an addition, an accepted
//! [`TopologicalOrder::repair_with_appended`] leaves a topological order of the
//! new graph; a rejection leaves the order unchanged; and with every reported
//! addition an edge of the graph, `Cycle` means the graph has a closed walk,
//! `OrderViolation` that an unreported edge goes backward, and `UnknownVertex`
//! that an edge leaves the graph.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum RepairError {
    InvalidOrder { vertex: usize, position: usize },
    WrongVertexCount { expected: usize, actual: usize },
    UnknownVertex(usize),
    OrderViolation { from: usize, to: usize },
    Cycle,
    Allocation,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct RepairStats {
    pub backward_edges: usize,
    pub regions: usize,
    pub interval_vertices: usize,
    pub discovered_vertices: usize,
    pub examined_edges: usize,
}

/// Read outgoing edges from either packed rows or an adjacency list.
#[cfg(not(verus_keep_ghost))]
pub trait Adjacency {
    fn vertex_count(&self) -> usize;
    fn successors(&self, vertex: usize) -> &[usize];
}

#[cfg(verus_keep_ghost)]
verus! {
/// Verification reads the graph through its successor lists.
pub trait Adjacency {
    spec fn graph(&self) -> Seq<Seq<usize>>;

    fn vertex_count(&self) -> (count: usize)
        ensures count == self.graph().len();

    fn successors(&self, vertex: usize) -> (successors: &[usize])
        requires vertex < self.graph().len(),
        ensures successors@ == self.graph()[vertex as int];
}
}

#[cfg(not(verus_keep_ghost))]
impl<R: AsRef<[usize]>> Adjacency for [R] {
    fn vertex_count(&self) -> usize {
        self.len()
    }

    fn successors(&self, vertex: usize) -> &[usize] {
        self[vertex].as_ref()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct TopologicalOrder {
    order: Vec<usize>,
    positions: Vec<usize>,
}

#[derive(Debug, Clone, Copy)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
struct Interval {
    first: usize,
    last: usize,
}

#[derive(Debug, Clone, Copy)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
struct Region {
    interval: Interval,
    replacement_start: usize,
}

#[derive(Debug, Clone, Copy)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
struct WalkFrame {
    vertex: usize,
    next_edge: usize,
}

#[derive(Debug, Clone, Copy)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
struct Shift {
    vertex: usize,
    destination: usize,
}

/// Search marks use two values per batch: `generation` for a finished vertex
/// and `generation + 1` for one still on the walk. The generation is even.
#[cfg_attr(not(verus_keep_ghost), derive(Debug, Default))]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct RepairScratch {
    backward: Vec<Interval>,
    regions: Vec<Region>,
    replacement: Vec<usize>,
    walk: Vec<WalkFrame>,
    shifts: Vec<Shift>,
    moved: Vec<usize>,
    marks: Vec<u32>,
    generation: u32,
    /// The destination rank of each finished vertex.
    #[cfg(verus_keep_ghost)]
    dest: Ghost<Seq<int>>,
    /// The position of each finished vertex in the batch's finish sequence.
    #[cfg(verus_keep_ghost)]
    fin: Ghost<Seq<int>>,
    /// The number of vertices finished in this batch.
    #[cfg(verus_keep_ghost)]
    count: Ghost<int>,
    /// The finishes before the current region.
    #[cfg(verus_keep_ghost)]
    base: Ghost<int>,
    /// The walk frame of each active vertex.
    #[cfg(verus_keep_ghost)]
    slot: Ghost<Seq<int>>,
    /// The replacement index of each vertex staged in the current region.
    #[cfg(verus_keep_ghost)]
    place: Ghost<Seq<int>>,
    /// The region that moved each finished vertex, as an index into `regions`.
    #[cfg(verus_keep_ghost)]
    zone: Ghost<Seq<int>>,
}

#[cfg(verus_keep_ghost)]
verus! {
/// `order` lists every vertex once and `positions` is its inverse.
pub open spec fn inverse(order: Seq<usize>, positions: Seq<usize>) -> bool {
    &&& order.len() == positions.len()
    &&& forall|i: int| 0 <= i < order.len()
        ==> (#[trigger] order[i] as int) < order.len() && positions[order[i] as int] == i
    &&& forall|v: int| 0 <= v < positions.len()
        ==> (#[trigger] positions[v] as int) < positions.len() && order[positions[v] as int] == v
}

/// Every edge of `g` goes from a lower position to a higher one.
pub open spec fn respects(g: Seq<Seq<usize>>, positions: Seq<usize>) -> bool {
    forall|u: int, k: int| 0 <= u < g.len() && 0 <= k < g[u].len() ==> {
        &&& (#[trigger] g[u][k] as int) < positions.len()
        &&& positions[u] < positions[g[u][k] as int]
    }
}

/// A sequence of `n` distinct values below `n` contains every value below `n`.
pub proof fn distinct_covers(s: Seq<usize>, n: int, v: int)
    requires s.len() == n, s.no_duplicates(), forall|i: int| 0 <= i < n ==> (#[trigger] s[i] as int) < n,
        0 <= v < n,
    ensures s.contains(v as usize),
{
    if !s.contains(v as usize) {
        let t = s.map_values(|x: usize| if (x as int) > v { (x - 1) as usize } else { x });
        assert forall|i: int, j: int| 0 <= i < t.len() && 0 <= j < t.len() && i != j implies t[i] != t[j] by {
            assert(s[i] != s[j]);
            assert(s[i] as int != v && s[j] as int != v);
        }
        assert(t.no_duplicates());
        assert forall|i: int| 0 <= i < t.len() implies (#[trigger] t[i]) < n - 1 by {
            assert(s[i] as int != v);
        }
        crate::pearce_kelly::distinct_bounded(t, n - 1);
    }
}

impl TopologicalOrder {
    pub closed spec fn order_view(&self) -> Seq<usize> { self.order@ }

    pub closed spec fn positions_view(&self) -> Seq<usize> { self.positions@ }

    pub open spec fn inv(&self) -> bool { inverse(self.order_view(), self.positions_view()) }

    pub open spec fn len(&self) -> int { self.order_view().len() as int }
}
}

#[cfg(verus_keep_ghost)]
verus! {
impl RepairScratch {
    /// Marks never exceed the current generation's active value, and the
    /// generation is even with room for that value.
    pub closed spec fn ready(&self) -> bool {
        &&& self.generation % 2 == 0
        &&& self.generation < u32::MAX
        &&& forall|v: int| 0 <= v < self.marks@.len() ==> #[trigger] self.marks@[v] <= self.generation + 1
    }

    spec fn is_done(&self, v: int) -> bool { self.marks@[v] == self.generation }

    spec fn is_active(&self, v: int) -> bool { self.marks@[v] == self.generation as int + 1 }

    spec fn is_seen(&self, v: int) -> bool { self.is_done(v) || self.is_active(v) }

    /// The facts the bounded searches of one region keep for `n` vertices with
    /// old positions `p` and successor lists `g`. The region spans `[lower,
    /// hi]` and the current search places its vertices after rank `cur`.
    /// Active vertices are on the walk; between searches the walk is empty.
    spec fn search(&self, n: int, p: Seq<usize>, g: Seq<Seq<usize>>, lower: int, hi: int, cur: int) -> bool {
        &&& self.ready()
        &&& self.marks@.len() >= n && p.len() == n && g.len() == n
        &&& self.dest@.len() == n && self.fin@.len() == n && self.slot@.len() == n
        &&& 0 <= lower <= cur <= hi < n
        &&& 0 <= self.base@ <= self.count@ && self.count@ == self.base@ + self.shifts@.len()
        // Finished vertices move after their destination.
        &&& forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) ==> {
            &&& (p[v] as int) < self.dest@[v] && self.dest@[v] >= cur
            &&& 0 <= self.fin@[v] < self.count@
        }
        // This region's finished vertices are the shifts, in finish order.
        &&& forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) && self.fin@[v] >= self.base@ ==> {
            &&& lower <= p[v] && self.dest@[v] <= hi
            &&& self.shifts@[self.fin@[v] - self.base@].vertex == v
        }
        // Earlier regions lie above this one.
        &&& forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) && self.fin@[v] < self.base@ ==> p[v] > hi
        &&& forall|i: int| 0 <= i < self.shifts@.len() ==> {
            let v = (#[trigger] self.shifts@[i]).vertex as int;
            &&& v < n && self.is_done(v) && self.fin@[v] == self.base@ + i
            &&& self.shifts@[i].destination == self.dest@[v]
        }
        &&& forall|i: int, j: int| 0 <= i < j < self.shifts@.len()
            ==> #[trigger] self.shifts@[i].destination >= #[trigger] self.shifts@[j].destination
        // Each edge out of a finished vertex reaches a vertex placed after it.
        &&& forall|x: int, k: int| 0 <= x < n && #[trigger] self.is_done(x) && 0 <= k < g[x].len() ==> {
            let y = #[trigger] g[x][k] as int;
            &&& y < n
            &&& (self.is_done(y) && (self.dest@[y] > self.dest@[x]
                    || (self.dest@[y] == self.dest@[x] && self.fin@[y] < self.fin@[x])))
                || (!self.is_seen(y) && p[y] as int > self.dest@[x])
        }
    }

    }

/// The vertices below `k` that no search has reached.
spec fn unseen_below(marks: Seq<u32>, generation: u32, k: int) -> nat
    decreases k,
{
    if k <= 0 { 0 } else {
        unseen_below(marks, generation, k - 1)
            + if marks[k - 1] == generation || marks[k - 1] == generation as int + 1 { 0nat } else { 1nat }
    }
}

/// The edges left on the walk, plus one per frame.
spec fn remaining(walk: Seq<WalkFrame>, g: Seq<Seq<usize>>) -> nat
    decreases walk.len(),
{
    if walk.len() == 0 { 0 } else {
        let top = walk.last();
        let left = g[top.vertex as int].len() - top.next_edge;
        remaining(walk.drop_last(), g) + (if left > 0 { left as nat } else { 0nat }) + 1
    }
}

proof fn remaining_pop(walk: Seq<WalkFrame>, g: Seq<Seq<usize>>)
    requires walk.len() > 0,
    ensures remaining(walk.drop_last(), g) < remaining(walk, g),
{
}

/// Activating an unseen vertex lowers the unseen count.
proof fn unseen_mark(marks: Seq<u32>, generation: u32, n: int, v: int)
    requires 0 <= v < n <= marks.len(), !(marks[v] == generation || marks[v] == generation as int + 1),
        generation < u32::MAX,
    ensures unseen_below(marks.update(v, (generation + 1) as u32), generation, n) < unseen_below(marks, generation, n),
    decreases n,
{
    let marked = marks.update(v, (generation + 1) as u32);
    if n - 1 > v {
        unseen_mark(marks, generation, n - 1, v);
    } else {
        unseen_same(marks, marked, generation, n - 1);
    }
}

/// Finishing an active vertex keeps the unseen count.
proof fn unseen_finish(marks: Seq<u32>, generation: u32, n: int, v: int)
    requires 0 <= v < n <= marks.len(), marks[v] == generation as int + 1,
    ensures unseen_below(marks.update(v, generation), generation, n) == unseen_below(marks, generation, n),
    decreases n,
{
    let finished = marks.update(v, generation);
    if n - 1 > v {
        unseen_finish(marks, generation, n - 1, v);
    } else {
        unseen_same(marks, finished, generation, n - 1);
    }
}

/// Counts below `k` agree when the marks do.
proof fn unseen_same(a: Seq<u32>, b: Seq<u32>, generation: u32, k: int)
    requires 0 <= k <= a.len(), k <= b.len(), forall|i: int| 0 <= i < k ==> a[i] == b[i],
    ensures unseen_below(a, generation, k) == unseen_below(b, generation, k),
    decreases k,
{
    if k > 0 { unseen_same(a, b, generation, k - 1); }
}

fn positions_of(order: &TopologicalOrder) -> (out: Ghost<Seq<usize>>)
    ensures out@ == order.positions_view(),
{
    Ghost(order.positions_view())
}

fn shifts_of(scratch: &RepairScratch) -> (out: Ghost<Seq<Shift>>)
    ensures out@ == scratch.shifts@,
{
    Ghost(scratch.shifts@)
}

fn trusted_of(g: Ghost<Seq<Seq<usize>>>, additions: Ghost<Seq<(usize, usize)>>) -> (out: Ghost<bool>)
    ensures out@ == additions_in(g@, additions@),
{
    Ghost(additions_in(g@, additions@))
}

fn additions_of(additions: &[(usize, usize)]) -> (out: Ghost<Seq<(usize, usize)>>)
    ensures out@ == additions@,
{
    Ghost(additions@)
}

fn graph_of<A: Adjacency + ?Sized>(outgoing: &A) -> (out: Ghost<Seq<Seq<usize>>>)
    ensures out@ == outgoing.graph(),
{
    Ghost(outgoing.graph())
}

fn ghost_of(value: usize) -> (out: Ghost<int>)
    ensures out@ == value as int,
{
    Ghost(value as int)
}

fn ghost_set(items: Ghost<Seq<int>>, index: usize, value: Ghost<int>) -> (out: Ghost<Seq<int>>)
    ensures out@ == items@.update(index as int, value@),
{
    Ghost(items@.update(index as int, value@))
}

fn ghost_zeros(len: usize) -> (out: Ghost<Seq<int>>)
    ensures out@ == Seq::new(len as nat, |i: int| 0int),
{
    Ghost(Seq::new(len as nat, |i: int| 0int))
}

fn ghost_zero() -> (out: Ghost<int>)
    ensures out@ == 0,
{
    Ghost(0int)
}

fn ghost_next(value: Ghost<int>) -> (out: Ghost<int>)
    ensures out@ == value@ + 1,
{
    Ghost(value@ + 1)
}

/// The scheduler's premise: every edge of `g` that respects no old position is
/// reported in `additions`.
pub open spec fn repair_premise(g: Seq<Seq<usize>>, p: Seq<usize>, additions: Seq<(usize, usize)>) -> bool {
    &&& g.len() == p.len()
    &&& forall|u: int, k: int| 0 <= u < g.len() && 0 <= k < g[u].len() ==> {
        let v = #[trigger] g[u][k];
        &&& (v as int) < g.len()
        &&& p[u] < p[v as int] || additions.contains((u as usize, v))
    }
}

/// The interval `x` records an addition: its tail and head are the vertices at its ranks.
spec fn from_addition(additions: Seq<(usize, usize)>, order: Seq<usize>, x: Interval) -> bool {
    exists|i: int| 0 <= i < additions.len() && #[trigger] additions[i] == (order[x.last as int], order[x.first as int])
}

/// Every reported addition is an edge of `g`.
pub open spec fn additions_in(g: Seq<Seq<usize>>, additions: Seq<(usize, usize)>) -> bool {
    forall|i: int| 0 <= i < additions.len()
        ==> crate::pearce_kelly::edge(g, (#[trigger] additions[i]).0 as int, additions[i].1 as int)
}

/// `g` has a closed walk.
pub open spec fn has_cycle(g: Seq<Seq<usize>>) -> bool {
    exists|path: Seq<int>| path.len() >= 2 && #[trigger] crate::pearce_kelly::is_path(g, path, path[0], path[0])
}

/// What a rejected repair says about its input. Allocation can fail anywhere.
pub open spec fn explains(error: RepairError, g: Seq<Seq<usize>>, p: Seq<usize>, additions: Seq<(usize, usize)>) -> bool {
    match error {
        RepairError::Cycle => !additions_in(g, additions) || has_cycle(g),
        RepairError::OrderViolation { .. } => !additions_in(g, additions) || !repair_premise(g, p, additions),
        RepairError::UnknownVertex(_) => !additions_in(g, additions) || !crate::pearce_kelly::closed(g),
        RepairError::WrongVertexCount { .. } => g.len() != p.len(),
        RepairError::Allocation => true,
        RepairError::InvalidOrder { .. } => false,
    }
}

/// The walk's frames from `s` to `t` follow edges of `g`.
proof fn frames_path(g: Seq<Seq<usize>>, walk: Seq<WalkFrame>, s: int, t: int)
    requires
        0 <= s <= t < walk.len(),
        forall|i: int| s <= i < t ==> {
            let w = (#[trigger] walk[i]).vertex as int;
            &&& 0 <= w < g.len() && 1 <= walk[i].next_edge <= g[w].len()
            &&& g[w][walk[i].next_edge - 1] == walk[i + 1].vertex
        },
    ensures
        crate::pearce_kelly::is_path(g, Seq::new((t - s + 1) as nat, |i: int| walk[s + i].vertex as int),
            walk[s].vertex as int, walk[t].vertex as int),
{
    let path = Seq::new((t - s + 1) as nat, |i: int| walk[s + i].vertex as int);
    assert forall|i: int| 0 <= i < path.len() - 1 implies crate::pearce_kelly::edge(g, #[trigger] path[i], path[i + 1]) by {
        let w = walk[s + i].vertex as int;
        assert(g[w][walk[s + i].next_edge - 1] as int == path[i + 1]);
    }
}

/// A path extended by an edge is a path.
proof fn path_push(g: Seq<Seq<usize>>, path: Seq<int>, a: int, b: int, c: int)
    requires crate::pearce_kelly::is_path(g, path, a, b), crate::pearce_kelly::edge(g, b, c),
    ensures crate::pearce_kelly::is_path(g, path.push(c), a, c),
{
    let q = path.push(c);
    assert forall|i: int| 0 <= i < q.len() - 1 implies crate::pearce_kelly::edge(g, #[trigger] q[i], q[i + 1]) by {
        if i < path.len() - 1 { assert(q[i] == path[i] && q[i + 1] == path[i + 1]); }
    }
}

/// A graph with a closed walk has no order that every edge rises in.
pub proof fn cycle_has_no_order(g: Seq<Seq<usize>>, positions: Seq<usize>)
    requires has_cycle(g), respects(g, positions), positions.len() == g.len(),
    ensures false,
{
    let path = choose|path: Seq<int>| path.len() >= 2 && #[trigger] crate::pearce_kelly::is_path(g, path, path[0], path[0]);
    assert(crate::pearce_kelly::topological(g, positions)) by {
        assert forall|u: int, k: int| 0 <= u < g.len() && 0 <= k < g[u].len()
            implies positions[u] < positions[#[trigger] g[u][k] as int] by {}
    }
    crate::pearce_kelly::path_ranks(g, positions, path, path[0], path[0]);
}

spec fn in_span(region: Region, p: Seq<usize>, v: int) -> bool {
    region.interval.first <= p[v] <= region.interval.last
}

spec fn width(region: Region) -> int { region.interval.last - region.interval.first + 1 }

impl RepairScratch {
    /// The staged regions: disjoint spans from the top down, each staged as a
    /// key-ordered permutation of its span.
    spec fn regions_ok(&self, n: int, p: Seq<usize>) -> bool {
        let regions = self.regions@;
        let r = self.replacement@;
        &&& self.place@.len() == n && p.len() == n
        &&& forall|k: int| 0 <= k < regions.len() ==> {
            let region = #[trigger] regions[k];
            &&& region.interval.first <= region.interval.last < n
            &&& region.replacement_start + width(region) <= r.len()
        }
        &&& forall|k: int, j: int| 0 <= k < j < regions.len()
            ==> (#[trigger] regions[j]).interval.last < (#[trigger] regions[k]).interval.first
        &&& forall|k: int, i: int| 0 <= k < regions.len()
            && (#[trigger] regions[k]).replacement_start <= i < regions[k].replacement_start + width(regions[k]) ==> {
            let v = #[trigger] r[i] as int;
            &&& v < n && in_span(regions[k], p, v) && self.place@[v] == i
        }
        &&& forall|k: int, v: int| 0 <= k < regions.len() && 0 <= v < n && in_span(#[trigger] regions[k], p, v) ==> {
            &&& regions[k].replacement_start <= #[trigger] self.place@[v] < regions[k].replacement_start + width(regions[k])
            &&& r[self.place@[v]] == v
        }
        &&& forall|k: int, i: int, j: int| 0 <= k < regions.len()
            && (#[trigger] regions[k]).replacement_start <= i < j < regions[k].replacement_start + width(regions[k])
            ==> key_lt(self.key(p, #[trigger] r[i] as int), self.key(p, #[trigger] r[j] as int))
    }

    /// Each moved vertex lies in the span of the region that moved it, below
    /// its destination.
    spec fn moved_ok(&self, n: int, p: Seq<usize>) -> bool {
        &&& self.zone@.len() == n && self.dest@.len() == n && self.fin@.len() == n
        &&& forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) ==> {
            let k = self.zone@[v];
            &&& 0 <= k < self.regions@.len() && in_span(self.regions@[k], p, v)
            &&& (p[v] as int) < self.dest@[v] <= self.regions@[k].interval.last
        }
    }

    /// The recorded edges of the moved vertices.
    spec fn edges_ok(&self, n: int, p: Seq<usize>, g: Seq<Seq<usize>>) -> bool {
        forall|x: int, k: int| 0 <= x < n && #[trigger] self.is_done(x) && 0 <= k < g[x].len() ==> {
            let y = #[trigger] g[x][k] as int;
            &&& y < n
            &&& (self.is_done(y) && (self.dest@[y] > self.dest@[x]
                    || (self.dest@[y] == self.dest@[x] && self.fin@[y] < self.fin@[x])))
                || (!self.is_done(y) && p[y] as int > self.dest@[x])
        }
    }

    /// Every addition is in range, is not a loop, and a backward one moved its head
    /// after its tail.
    spec fn heads_ok(&self, n: int, p: Seq<usize>, additions: Seq<(usize, usize)>) -> bool {
        forall|i: int| 0 <= i < additions.len() ==> {
            let (a, b) = #[trigger] additions[i];
            &&& (a as int) < n && (b as int) < n && p[a as int] != p[b as int]
            &&& p[b as int] < p[a as int] ==> self.is_done(b as int) && self.dest@[b as int] >= p[a as int]
        }
    }

    /// The published maps: each span holds its staged slice, the rest is unchanged.
    spec fn published(&self, n: int, order: Seq<usize>, p: Seq<usize>, new_order: Seq<usize>, new_p: Seq<usize>) -> bool {
        let regions = self.regions@;
        let r = self.replacement@;
        &&& new_order.len() == n && new_p.len() == n
        &&& forall|k: int, v: int| 0 <= k < regions.len() && 0 <= v < n && in_span(#[trigger] regions[k], p, v)
            ==> #[trigger] new_p[v] == regions[k].interval.first + (self.place@[v] - regions[k].replacement_start)
        &&& forall|v: int| 0 <= v < n && (forall|k: int| 0 <= k < regions.len() ==> !in_span(#[trigger] regions[k], p, v))
            ==> #[trigger] new_p[v] == p[v]
        &&& forall|k: int, i: int| 0 <= k < regions.len() && (#[trigger] regions[k]).interval.first <= i <= regions[k].interval.last
            ==> #[trigger] new_order[i] == r[regions[k].replacement_start + (i - regions[k].interval.first)]
        &&& forall|i: int| 0 <= i < n && (forall|k: int| 0 <= k < regions.len()
                ==> !((#[trigger] regions[k]).interval.first <= i <= regions[k].interval.last))
            ==> #[trigger] new_order[i] == order[i]
    }

    /// Two vertices in different spans, or outside every span, keep their order.
    proof fn apart_keep_order(&self, n: int, order: Seq<usize>, p: Seq<usize>,
        new_order: Seq<usize>, new_p: Seq<usize>, x: int, y: int)
        requires
            inverse(order, p), order.len() == n, self.regions_ok(n, p),
            self.published(n, order, p, new_order, new_p),
            0 <= x < n, 0 <= y < n, p[x] < p[y],
            forall|k: int| 0 <= k < self.regions@.len() ==> !(in_span(#[trigger] self.regions@[k], p, x) && in_span(self.regions@[k], p, y)),
        ensures new_p[x] < new_p[y],
    {
        let regions = self.regions@;
        if exists|k: int| 0 <= k < regions.len() && in_span(#[trigger] regions[k], p, x) {
            let a = choose|k: int| 0 <= k < regions.len() && in_span(#[trigger] regions[k], p, x);
            self.span_position(n, order, p, new_order, new_p, a, x);
            if exists|k: int| 0 <= k < regions.len() && in_span(#[trigger] regions[k], p, y) {
                let b = choose|k: int| 0 <= k < regions.len() && in_span(#[trigger] regions[k], p, y);
                self.span_position(n, order, p, new_order, new_p, b, y);
                assert(a != b);
                if a < b { assert(regions[b].interval.last < regions[a].interval.first); }
                else { assert(regions[a].interval.last < regions[b].interval.first); }
            } else {
                assert(new_p[y] == p[y]);
            }
        } else {
            assert(new_p[x] == p[x]);
            if exists|k: int| 0 <= k < regions.len() && in_span(#[trigger] regions[k], p, y) {
                let b = choose|k: int| 0 <= k < regions.len() && in_span(#[trigger] regions[k], p, y);
                self.span_position(n, order, p, new_order, new_p, b, y);
            } else {
                assert(new_p[y] == p[y]);
            }
        }
    }

    /// A vertex in a span is published inside it.
    proof fn span_position(&self, n: int, order: Seq<usize>, p: Seq<usize>,
        new_order: Seq<usize>, new_p: Seq<usize>, k: int, v: int)
        requires
            self.regions_ok(n, p), self.published(n, order, p, new_order, new_p),
            0 <= k < self.regions@.len(), 0 <= v < n, in_span(self.regions@[k], p, v),
        ensures
            self.regions@[k].interval.first <= new_p[v] <= self.regions@[k].interval.last,
    {
        let region = self.regions@[k];
        assert(region.replacement_start <= self.place@[v] < region.replacement_start + width(region));
    }

    /// In one span, the published order follows the keys.
    proof fn span_keep_key(&self, n: int, order: Seq<usize>, p: Seq<usize>,
        new_order: Seq<usize>, new_p: Seq<usize>, k: int, x: int, y: int)
        requires
            self.regions_ok(n, p), self.published(n, order, p, new_order, new_p),
            0 <= k < self.regions@.len(), 0 <= x < n, 0 <= y < n,
            in_span(self.regions@[k], p, x), in_span(self.regions@[k], p, y),
            key_lt(self.key(p, x), self.key(p, y)),
        ensures new_p[x] < new_p[y],
    {
        let region = self.regions@[k];
        let r = self.replacement@;
        let a = self.place@[x];
        let b = self.place@[y];
        assert(r[a] == x && r[b] == y);
        if a == b {
            assert(x == y);
        } else if a > b {
            assert(key_lt(self.key(p, r[b] as int), self.key(p, r[a] as int)));
        }
    }

    /// An accepted repair is a topological order of the new graph.
    #[verifier::rlimit(60)]
    proof fn repaired_respects(&self, n: int, order: Seq<usize>, p: Seq<usize>, g: Seq<Seq<usize>>,
        additions: Seq<(usize, usize)>, new_order: Seq<usize>, new_p: Seq<usize>)
        requires
            inverse(order, p), order.len() == n, g.len() == n,
            self.regions_ok(n, p), self.moved_ok(n, p), self.edges_ok(n, p, g),
            self.heads_ok(n, p, additions), repair_premise(g, p, additions),
            self.published(n, order, p, new_order, new_p),
        ensures respects(g, new_p),
    {
        let regions = self.regions@;
        assert forall|u: int, k: int| 0 <= u < g.len() && 0 <= k < g[u].len() implies {
            &&& (#[trigger] g[u][k] as int) < new_p.len()
            &&& new_p[u] < new_p[g[u][k] as int]
        } by {
            let w = g[u][k] as int;
            assert(w < n);
            if self.is_done(u) {
                let a = self.zone@[u];
                let d = self.dest@[u];
                self.span_position(n, order, p, new_order, new_p, a, u);
                if self.is_done(w) {
                    let b = self.zone@[w];
                    self.span_position(n, order, p, new_order, new_p, b, w);
                    if a == b {
                        self.span_keep_key(n, order, p, new_order, new_p, a, u, w);
                    } else if a < b {
                        // The later region lies below, so its destinations are smaller.
                        assert(regions[b].interval.last < regions[a].interval.first);
                        assert(false);
                    } else {
                        assert(regions[a].interval.last < regions[b].interval.first);
                    }
                } else {
                    assert(p[w] as int > d);
                    if in_span(regions[a], p, w) {
                        self.span_keep_key(n, order, p, new_order, new_p, a, u, w);
                    } else {
                        assert(p[w] > regions[a].interval.last);
                        if exists|j: int| 0 <= j < regions.len() && in_span(#[trigger] regions[j], p, w) {
                            let b = choose|j: int| 0 <= j < regions.len() && in_span(#[trigger] regions[j], p, w);
                            self.span_position(n, order, p, new_order, new_p, b, w);
                            if b < a { assert(regions[a].interval.last < regions[b].interval.first); }
                            else { assert(regions[b].interval.last < regions[a].interval.first); }
                        } else {
                            assert(new_p[w] == p[w]);
                        }
                    }
                }
            } else {
                assert(p[u] < p[w] || additions.contains((u as usize, w as usize)));
                if p[u] < p[w] {
                    if self.is_done(w) {
                        let b = self.zone@[w];
                        if in_span(regions[b], p, u) {
                            self.span_keep_key(n, order, p, new_order, new_p, b, u, w);
                        } else {
                            self.apart_keep_order(n, order, p, new_order, new_p, u, w);
                        }
                    } else {
                        if exists|j: int| 0 <= j < regions.len() && in_span(#[trigger] regions[j], p, u) && in_span(regions[j], p, w) {
                            let b = choose|j: int| 0 <= j < regions.len() && in_span(#[trigger] regions[j], p, u) && in_span(regions[j], p, w);
                            self.span_keep_key(n, order, p, new_order, new_p, b, u, w);
                        } else {
                            self.apart_keep_order(n, order, p, new_order, new_p, u, w);
                        }
                    }
                } else {
                    let i = choose|i: int| 0 <= i < additions.len() && additions[i] == (u as usize, w as usize);
                    assert(additions[i] == (u as usize, w as usize));
                    assert(p[u] != p[w]);
                    assert(self.is_done(w) && self.dest@[w] >= p[u]);
                    let b = self.zone@[w];
                    assert(in_span(regions[b], p, u));
                    self.span_keep_key(n, order, p, new_order, new_p, b, u, w);
                }
            }
        }
    }

    /// The published maps are inverse permutations.
    proof fn published_inverse(&self, n: int, order: Seq<usize>, p: Seq<usize>,
        new_order: Seq<usize>, new_p: Seq<usize>)
        requires
            inverse(order, p), order.len() == n, self.regions_ok(n, p),
            self.published(n, order, p, new_order, new_p),
        ensures inverse(new_order, new_p),
    {
        let regions = self.regions@;
        let r = self.replacement@;
        assert forall|i: int| 0 <= i < n implies
            (#[trigger] new_order[i] as int) < n && new_p[new_order[i] as int] == i by {
            if exists|k: int| 0 <= k < regions.len() && (#[trigger] regions[k]).interval.first <= i <= regions[k].interval.last {
                let k = choose|k: int| 0 <= k < regions.len() && (#[trigger] regions[k]).interval.first <= i <= regions[k].interval.last;
                let region = regions[k];
                let at = region.replacement_start + (i - region.interval.first);
                let v = r[at] as int;
                assert(new_order[i] == r[at]);
                assert(v < n && in_span(region, p, v) && self.place@[v] == at);
                assert(new_p[v] == region.interval.first + (self.place@[v] - region.replacement_start));
            } else {
                let v = order[i] as int;
                assert(new_order[i] == order[i]);
                assert(p[v] == i);
                assert forall|k: int| 0 <= k < regions.len() implies !in_span(#[trigger] regions[k], p, v) by {}
            }
        }
        assert forall|v: int| 0 <= v < n implies
            (#[trigger] new_p[v] as int) < n && new_order[new_p[v] as int] == v by {
            if exists|k: int| 0 <= k < regions.len() && in_span(#[trigger] regions[k], p, v) {
                let k = choose|k: int| 0 <= k < regions.len() && in_span(#[trigger] regions[k], p, v);
                let region = regions[k];
                let i = region.interval.first + (self.place@[v] - region.replacement_start);
                assert(new_p[v] == i);
                assert(region.interval.first <= i <= region.interval.last);
                assert(new_order[i] == r[region.replacement_start + (i - region.interval.first)]);
                assert(r[self.place@[v]] == v);
            } else {
                assert(new_p[v] == p[v]);
                let i = p[v] as int;
                assert(order[i] == v);
                assert forall|k: int| 0 <= k < regions.len()
                    implies !((#[trigger] regions[k]).interval.first <= i <= regions[k].interval.last) by {
                    assert(!in_span(regions[k], p, v));
                }
            }
        }
    }
}

/// Lexicographic order on repair keys.
pub open spec fn key_lt(a: (int, int, int), b: (int, int, int)) -> bool {
    a.0 < b.0 || (a.0 == b.0 && (a.1 < b.1 || (a.1 == b.1 && a.2 < b.2)))
}

pub open spec fn key_le(a: (int, int, int), b: (int, int, int)) -> bool { !key_lt(b, a) }

/// A sequence of distinct vertices ranked inside `[lo, hi]` that contains
/// every vertex ranked there has exactly one vertex per rank.
pub proof fn count_span(r: Seq<usize>, order: Seq<usize>, positions: Seq<usize>, place: Seq<int>, lo: int, hi: int)
    requires
        inverse(order, positions), 0 <= lo <= hi < order.len(), place.len() == order.len(),
        order.len() <= usize::MAX,
        forall|i: int| 0 <= i < r.len() ==> (#[trigger] r[i] as int) < order.len()
            && lo <= positions[r[i] as int] <= hi && place[r[i] as int] == i,
        forall|v: int| 0 <= v < order.len() && lo <= #[trigger] positions[v] <= hi
            ==> 0 <= place[v] < r.len() && r[place[v]] == v,
    ensures r.len() == hi - lo + 1,
{
    let width = hi - lo + 1;
    let ranks = r.map_values(|v: usize| (positions[v as int] - lo) as usize);
    assert forall|i: int, j: int| 0 <= i < ranks.len() && 0 <= j < ranks.len() && i != j implies ranks[i] != ranks[j] by {
        assert(place[r[i] as int] == i && place[r[j] as int] == j);
        assert(order[positions[r[i] as int] as int] == r[i] && order[positions[r[j] as int] as int] == r[j]);
    }
    assert(ranks.no_duplicates());
    assert forall|i: int| 0 <= i < ranks.len() implies (#[trigger] ranks[i]) < width by {}
    crate::pearce_kelly::distinct_bounded(ranks, width);
    assert(r.len() <= width);
    let slots = Seq::new(width as nat, |k: int| place[order[lo + k] as int] as usize);
    assert forall|k: int, l: int| 0 <= k < slots.len() && 0 <= l < slots.len() && k != l implies slots[k] != slots[l] by {
        let a = order[lo + k] as int;
        let b = order[lo + l] as int;
        assert(positions[a] == lo + k && positions[b] == lo + l);
        assert(r[place[a]] == a && r[place[b]] == b);
        assert(0 <= place[a] < r.len() && 0 <= place[b] < r.len());
        assert(a != b);
    }
    assert(slots.no_duplicates());
    assert forall|k: int| 0 <= k < slots.len() implies (#[trigger] slots[k]) < r.len() by {
        let a = order[lo + k] as int;
        assert(positions[a] == lo + k);
    }
    crate::pearce_kelly::distinct_bounded(slots, r.len() as int);
}

impl RepairScratch {
    /// The order of `v` after the repair: an unmoved vertex keeps its old rank;
    /// a moved one follows its destination, the latest finisher first.
    spec fn key(&self, p: Seq<usize>, v: int) -> (int, int, int) {
        if self.is_done(v) { (self.dest@[v], 1, -self.fin@[v]) } else { (p[v] as int, 0, 0) }
    }

    /// Staging the region `[lo, ..]` from replacement index `start`, with
    /// `orig` the region's shifts: the remaining shifts are a prefix of `orig`
    /// with destinations of at least `rank`; the popped ones are staged. Every
    /// unmoved vertex ranked in `[lo, rank)` is staged. The staged keys rise
    /// and stay at most `bound`.
    spec fn staging(&self, n: int, p: Seq<usize>, lo: int, start: int, rank: int,
        orig: Seq<Shift>, bound: (int, int, int)) -> bool
    {
        let r = self.replacement@;
        let m = self.shifts@.len();
        &&& start <= r.len() && self.place@.len() == n && p.len() == n
        &&& m <= orig.len() && self.shifts@ == orig.take(m as int)
        &&& forall|i: int| 0 <= i < m ==> (#[trigger] orig[i]).destination >= rank
        // A staged vertex is unmoved or one of the popped shifts.
        &&& forall|i: int| start <= i < r.len() ==> {
            let v = #[trigger] r[i] as int;
            &&& v < n && lo <= p[v] && self.place@[v] == i
            &&& key_le(self.key(p, v), bound)
            &&& !self.is_done(v) || self.fin@[v] >= self.base@ + m
        }
        &&& forall|i: int, j: int| start <= i < j < r.len()
            ==> key_lt(self.key(p, #[trigger] r[i] as int), self.key(p, #[trigger] r[j] as int))
        &&& forall|v: int| 0 <= v < n && !#[trigger] self.is_done(v) && lo <= p[v] && (p[v] as int) < rank ==> {
            &&& start <= self.place@[v] < r.len() && r[self.place@[v]] == v
        }
        &&& forall|i: int| m <= i < orig.len() ==> {
            let v = (#[trigger] orig[i]).vertex as int;
            &&& start <= self.place@[v] < r.len() && r[self.place@[v]] == v
        }
    }

    /// `stage_region`'s step at `rank`: `vertex`, ranked there, staged
    /// unless it moved (`moved`, then nothing changed), extends the
    /// staging's bound to the rank.
    #[verifier::spinoff_prover]
    proof fn stage_step(&self, before: &Self, n: int, p: Seq<usize>, lo: int, start0: int, rank: int,
        orig: Seq<Shift>, vertex: usize, moved: bool)
        requires
            before.staging(n, p, lo, start0, rank, orig, (rank - 1, 1, 0)),
            (vertex as int) < n, p[vertex as int] == rank, lo <= rank,
            !moved ==> !before.is_done(vertex as int),
            moved ==> *self == *before,
            !moved ==> self.replacement@ == before.replacement@.push(vertex)
                && self.place@ == before.place@.update(vertex as int, before.replacement@.len() as int)
                && self.marks@ == before.marks@ && self.generation == before.generation
                && self.shifts@ == before.shifts@ && self.dest@ == before.dest@
                && self.fin@ == before.fin@ && self.base@ == before.base@,
        ensures self.staging(n, p, lo, start0, rank, orig, (rank, 1, -(self.base@ + self.shifts@.len()))),
    {

        let m = self.shifts@.len() as int;
        let r = self.replacement@;
        assert(self.key(p, vertex as int) == if moved { self.key(p, vertex as int) } else { (rank as int, 0, 0) });
        if !moved {
            assert forall|i: int| start0 <= i < r.len() - 1 implies (#[trigger] r[i]) != vertex by {
                assert(r[i] == before.replacement@[i]);
                assert(key_le(before.key(p, r[i] as int), (rank - 1, 1, 0)));
            }
        }
        assert forall|i: int| start0 <= i < r.len() implies {
            let v = #[trigger] r[i] as int;
            &&& v < n && lo <= p[v] && self.place@[v] == i
            &&& key_le(self.key(p, v), (rank as int, 1, -(self.base@ + m)))
            &&& !self.is_done(v) || self.fin@[v] >= self.base@ + m
        } by {
            if i < before.replacement@.len() {
                assert(r[i] == before.replacement@[i]);
                if !moved { assert(r[i] != vertex); }
            }
        }
        assert forall|i: int, j: int| start0 <= i < j < r.len()
            implies key_lt(self.key(p, #[trigger] r[i] as int), self.key(p, #[trigger] r[j] as int)) by {
            assert(r[i] == before.replacement@[i]);
            if j < before.replacement@.len() { assert(r[j] == before.replacement@[j]); }
        }
        assert forall|w: int| 0 <= w < n && !#[trigger] self.is_done(w) && lo <= p[w] && (p[w] as int) < rank
            implies start0 <= self.place@[w] < r.len() && r[self.place@[w]] == w by {
            assert(!before.is_done(w));
            if !moved { assert(w != vertex as int); }
            assert(r[before.place@[w]] == before.replacement@[before.place@[w]]);
        }
        assert forall|i: int| m <= i < orig.len() implies {
            let w = (#[trigger] orig[i]).vertex as int;
            &&& start0 <= self.place@[w] < r.len() && r[self.place@[w]] == w
        } by {
            let w = orig[i].vertex as int;
            if !moved { assert(w != vertex as int); }
            assert(r[before.place@[w]] == before.replacement@[before.place@[w]]);
        }
        assert(self.staging(n, p, lo, start0, rank as int, orig, (rank as int, 1, -(self.base@ + m))));
    }

    /// `stage_region`'s step at `rank`, after its group popped
    /// (`pop_group`): the staging reaches `rank + 1` with bound
    /// `(rank, 1, 0)`, nothing active, and outside `[lo, hi]` every place is
    /// as on entry (`entry_place`). `staged` is the scratch before the pop,
    /// `before` the one before `vertex`, ranked at `rank`, was staged
    /// (unless it moved).
    #[verifier::spinoff_prover]
    proof fn pop_step(&self, staged: &Self, before: &Self, entry_place: Seq<int>, n: int, p: Seq<usize>,
        lo: int, hi: int, start0: int, rank: int, orig: Seq<Shift>, vertex: usize, moved: bool)
        requires
            0 <= start0, lo <= rank <= hi, (vertex as int) < n, p[vertex as int] == rank,
            forall|w: int| 0 <= w < n && p[w] == rank ==> w == vertex as int,
            moved == before.is_done(vertex as int), start0 <= before.replacement@.len(),
            before.place@.len() == n, 0 <= self.base@,
            forall|v: int| 0 <= v < n ==> !#[trigger] before.is_active(v),
            forall|v: int| 0 <= v < n && !(lo <= p[v] <= hi) ==> #[trigger] before.place@[v] == entry_place[v],
            moved ==> *staged == *before,
            !moved ==> staged.replacement@ == before.replacement@.push(vertex)
                && staged.place@ == before.place@.update(vertex as int, before.replacement@.len() as int)
                && staged.marks@ == before.marks@ && staged.generation == before.generation,
            self.staging(n, p, lo, start0, rank, orig, (rank, 1, -(self.base@ + self.shifts@.len()))),
            self.shifts@.len() > 0 ==> self.shifts@.last().destination != rank,
            forall|i: int, j: int| 0 <= i < j < orig.len() ==> #[trigger] orig[i].destination >= #[trigger] orig[j].destination,
            self.replacement@.len() >= staged.replacement@.len(),
            self.replacement@.subrange(0, staged.replacement@.len() as int) == staged.replacement@,
            self.marks@ == staged.marks@, self.generation == staged.generation,
            forall|v: int| 0 <= v < n && !(lo <= p[v] <= hi) ==> #[trigger] self.place@[v] == staged.place@[v],
            forall|v: int| 0 <= v < n && !#[trigger] staged.is_done(v) ==> self.place@[v] == staged.place@[v],
        ensures
            self.staging(n, p, lo, start0, rank + 1, orig, (rank, 1, 0)),
            forall|v: int| 0 <= v < n ==> !#[trigger] self.is_active(v),
            forall|v: int| 0 <= v < n && !(lo <= p[v] <= hi) ==> #[trigger] self.place@[v] == entry_place[v],
    {
        let m = self.shifts@.len() as int;
        let r = self.replacement@;
        // The remaining shifts all wait for later destinations.
        assert forall|i: int| 0 <= i < m implies (#[trigger] orig[i]).destination >= rank + 1 by {
            assert(orig[i].destination >= orig[m - 1].destination);
            assert(self.shifts@[m - 1] == orig[m - 1]);
        }
        assert forall|w: int| 0 <= w < n && !#[trigger] self.is_done(w) && lo <= p[w] && (p[w] as int) < rank + 1
            implies start0 <= self.place@[w] < r.len() && r[self.place@[w]] == w by {
            if p[w] == rank {
                assert(w == vertex as int);
                assert(!before.is_done(w));
                assert(!moved);
                assert(!staged.is_done(w));
                let k = before.replacement@.len() as int;
                assert(staged.place@[w] == k);
                assert(staged.replacement@[k] == vertex);
                assert(self.place@[w] == k);
                assert(r[k] == self.replacement@.subrange(0, staged.replacement@.len() as int)[k]);
            }
        }
        assert forall|i: int| start0 <= i < r.len() implies key_le(self.key(p, #[trigger] r[i] as int), (rank as int, 1, 0)) by {
            assert(key_le(self.key(p, r[i] as int), (rank as int, 1, -(self.base@ + m))));
        }
        assert forall|v: int| 0 <= v < n implies !#[trigger] self.is_active(v) by {
            assert(!before.is_active(v));
        }
        assert forall|v: int| 0 <= v < n && !(lo <= p[v] <= hi)
            implies #[trigger] self.place@[v] == entry_place[v] by {
            assert(v != vertex as int);
            assert(staged.place@[v] == before.place@[v]);
        }
    }

    /// `stage_region`'s close: staged up to `hi + 1` with no shift left,
    /// the region holds exactly the vertices ranked in `[lo, hi]`, each at
    /// its place, one per rank. `before` is the scratch the staging began
    /// from (its marks, finish times and destinations unchanged since).
    #[verifier::spinoff_prover]
    proof fn region_closes(&self, before: &Self, order: Seq<usize>, n: int, p: Seq<usize>, g: Seq<Seq<usize>>,
        lo: int, hi: int, cur: int, start0: int, orig: Seq<Shift>)
        requires
            inverse(order, p), order.len() == n, n <= usize::MAX, 0 <= lo <= hi < n, 0 <= start0,
            self.staging(n, p, lo, start0, hi + 1, orig, (hi, 1, 0)), self.shifts@.len() == 0,
            before.search(n, p, g, lo, hi, cur), before.idle(n),
            before.region_shifts(n, p, lo, hi, orig),
            self.marks@ == before.marks@, self.generation == before.generation,
            self.fin@ == before.fin@, self.base@ == before.base@, self.dest@ == before.dest@,
            forall|v: int| 0 <= v < n && #[trigger] before.is_done(v) && lo <= p[v] < hi + 1
                ==> before.fin@[v] >= before.base@ && before.fin@[v] - before.base@ < orig.len()
                && orig[before.fin@[v] - before.base@].vertex == v,
        ensures
            forall|v: int| 0 <= v < n && lo <= #[trigger] p[v] <= hi
                ==> start0 <= self.place@[v] < self.replacement@.len() && self.replacement@[self.place@[v]] == v,
            forall|i: int| start0 <= i < self.replacement@.len() ==> lo <= #[trigger] p[self.replacement@[i] as int] <= hi,
            self.replacement@.len() == start0 + hi - lo + 1,
    {
        let r = self.replacement@;
        assert forall|v: int| 0 <= v < n && lo <= #[trigger] p[v] <= hi
            implies start0 <= self.place@[v] < r.len() && r[self.place@[v]] == v by {
            if self.is_done(v) {
                assert(before.is_done(v));
                if before.fin@[v] < before.base@ { assert(p[v] > hi); }
                let i = self.fin@[v] - self.base@;
                assert(orig[i].vertex as int == v);
            } else {
                assert(!self.is_done(v));
            }
        }
        assert forall|i: int| start0 <= i < r.len() implies lo <= #[trigger] p[r[i] as int] <= hi by {
            let v = r[i] as int;
            assert(key_le(self.key(p, v), (hi, 1, 0)));
            if self.is_done(v) { assert(before.is_done(v)); }
        }
        let sub = r.subrange(start0, r.len() as int);
        let shifted = Seq::new(n as nat, |v: int| self.place@[v] - start0);
        assert forall|i: int| 0 <= i < sub.len() implies (#[trigger] sub[i] as int) < n
            && lo <= p[sub[i] as int] <= hi && shifted[sub[i] as int] == i by {
            assert(sub[i] == r[start0 + i]);
        }
        assert forall|v: int| 0 <= v < n && lo <= #[trigger] p[v] <= hi
            implies 0 <= shifted[v] < sub.len() && sub[shifted[v]] == v by {}
        count_span(sub, order, p, shifted, lo, hi);
    }

    /// A search state for a tail rank stays one for any lower tail rank in bounds.
    proof fn search_lower(&self, n: int, p: Seq<usize>, g: Seq<Seq<usize>>, lower: int, hi: int, cur: int, next: int)
        requires self.search(n, p, g, lower, hi, cur), lower <= next <= cur,
        ensures self.search(n, p, g, lower, hi, next),
    {
    }

    /// After a region's searches and staging, the between-region facts hold
    /// again with the region's lower bound as the floor.
    #[verifier::rlimit(40)]
    #[verifier::spinoff_prover]
    proof fn close_region(&self, head: &Self, searched: &Self, n: int, p: Seq<usize>, g: Seq<Seq<usize>>,
        floor: int, interval: Interval, cur: int)
        requires
            head.between(n, p, g, floor), head.place@.len() == n, head.zone@.len() == n,
            0 <= interval.first < interval.last < floor, floor <= n,
            head.regions@.len() > 0 ==> floor == head.regions@.last().interval.first,
            searched.search(n, p, g, interval.first as int, interval.last as int, cur), searched.idle(n),
            searched.extends(head, n), searched.base@ == head.base@, searched.zone@.len() == n,
            searched.place@ == head.place@, searched.regions@ == head.regions@,
            searched.replacement@ == head.replacement@,
            forall|v: int| 0 <= v < n && #[trigger] searched.is_done(v) && !head.is_done(v)
                ==> searched.fin@[v] >= head.count@ && searched.zone@[v] == head.regions@.len(),
            // What staging guarantees.
            self.marks@ == searched.marks@, self.generation == searched.generation,
            self.dest@ == searched.dest@, self.fin@ == searched.fin@, self.count@ == searched.count@,
            self.walk@ == searched.walk@, self.slot@ == searched.slot@, self.zone@ == searched.zone@,
            self.base@ == searched.count@, self.shifts@.len() == 0, self.ready(),
            self.place@.len() == n,
            self.regions@ == head.regions@.push(Region { interval, replacement_start: head.replacement@.len() as usize }),
            self.regions@.last().replacement_start as int == head.replacement@.len(),
            self.replacement@.len() == head.replacement@.len() + (interval.last - interval.first + 1),
            self.replacement@.subrange(0, head.replacement@.len() as int) == head.replacement@,
            forall|i: int| head.replacement@.len() <= i < self.replacement@.len() ==> {
                let v = #[trigger] self.replacement@[i] as int;
                &&& v < n && self.place@[v] == i && interval.first <= p[v] <= interval.last
            },
            forall|v: int| 0 <= v < n && interval.first <= #[trigger] p[v] <= interval.last
                ==> head.replacement@.len() <= self.place@[v] < self.replacement@.len()
                    && self.replacement@[self.place@[v]] == v,
            forall|v: int| 0 <= v < n && !(interval.first <= p[v] <= interval.last)
                ==> #[trigger] self.place@[v] == head.place@[v],
            forall|i: int, j: int| head.replacement@.len() <= i < j < self.replacement@.len()
                ==> key_lt(self.key(p, #[trigger] self.replacement@[i] as int), self.key(p, #[trigger] self.replacement@[j] as int)),
        ensures self.between(n, p, g, interval.first as int),
    {
        let lo = interval.first as int;
        let hi = interval.last as int;
        let regions = self.regions@;
        let k = head.regions@.len() as int;
        assert forall|j: int| 0 <= j < k implies #[trigger] regions[j] == head.regions@[j] by {}
        assert(regions[k] == Region { interval, replacement_start: head.replacement@.len() as usize });
        assert(regions[k].replacement_start as int == head.replacement@.len());
        assert forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) implies {
            &&& (p[v] as int) < self.dest@[v] && 0 <= self.fin@[v] < self.base@
            &&& (head.is_done(v) ==> p[v] >= floor && self.zone@[v] == head.zone@[v] && self.dest@[v] == head.dest@[v])
            &&& (!head.is_done(v) ==> lo <= p[v] && self.dest@[v] <= hi && self.zone@[v] == k)
        } by {
            assert(searched.is_done(v));
            if !head.is_done(v) {
                assert(searched.fin@[v] >= head.count@);
                assert(searched.fin@[v] >= searched.base@);
            }
        }
        assert forall|v: int| 0 <= v < n implies !#[trigger] self.is_active(v) by {
            assert(!searched.is_active(v));
        }
        assert forall|v: int| 0 <= v < n && p[v] >= floor implies #[trigger] self.key(p, v) == head.key(p, v) by {
            if self.is_done(v) && !head.is_done(v) { assert(p[v] <= hi); }
            if head.is_done(v) { assert(searched.is_done(v)); }
        }
        assert(self.moved_ok(n, p)) by {
            assert forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) implies {
                let z = self.zone@[v];
                &&& 0 <= z < self.regions@.len() && in_span(self.regions@[z], p, v)
                &&& (p[v] as int) < self.dest@[v] <= self.regions@[z].interval.last
            } by {
                if head.is_done(v) {
                    assert(head.zone@[v] < k);
                    assert(regions[head.zone@[v]] == head.regions@[head.zone@[v]]);
                }
            }
        }
        assert(self.edges_ok(n, p, g)) by {
            assert forall|x: int, e: int| 0 <= x < n && #[trigger] self.is_done(x) && 0 <= e < g[x].len() implies {
                let y = #[trigger] g[x][e] as int;
                &&& y < n
                &&& (self.is_done(y) && (self.dest@[y] > self.dest@[x]
                        || (self.dest@[y] == self.dest@[x] && self.fin@[y] < self.fin@[x])))
                    || (!self.is_done(y) && p[y] as int > self.dest@[x])
            } by {
                assert(searched.is_done(x));
            }
        }
        assert(self.regions_ok(n, p)) by {
            let r = self.replacement@;
            assert forall|a: int| 0 <= a < regions.len() implies {
                let region = #[trigger] regions[a];
                &&& region.interval.first <= region.interval.last < n
                &&& region.replacement_start + width(region) <= r.len()
            } by {
                if a < k { assert(regions[a] == head.regions@[a]); }
            }
            assert forall|a: int, b: int| 0 <= a < b < regions.len()
                implies (#[trigger] regions[b]).interval.last < (#[trigger] regions[a]).interval.first by {
                if b == k {
                    let last = head.regions@[k - 1];
                    assert(last.interval.first <= last.interval.last);
                    if a < k - 1 { assert(last.interval.last < head.regions@[a].interval.first); }
                }
            }
            assert forall|j: int| 0 <= j < k implies (#[trigger] regions[j]).interval.first >= floor by {
                let last = head.regions@[k - 1];
                if j < k - 1 {
                    assert(last.interval.last < head.regions@[j].interval.first);
                }
            }
            assert forall|j: int, i: int| 0 <= j < regions.len()
                && (#[trigger] regions[j]).replacement_start <= i < regions[j].replacement_start + width(regions[j]) implies {
                let v = #[trigger] r[i] as int;
                &&& v < n && in_span(regions[j], p, v) && self.place@[v] == i
            } by {
                if j < k {
                    assert(r[i] == head.replacement@[i]);
                    let v = r[i] as int;
                    assert(in_span(head.regions@[j], p, v));
                    assert(!(lo <= p[v] <= hi));
                }
            }
            assert forall|j: int, v: int| 0 <= j < regions.len() && 0 <= v < n && in_span(#[trigger] regions[j], p, v) implies {
                &&& regions[j].replacement_start <= #[trigger] self.place@[v] < regions[j].replacement_start + width(regions[j])
                &&& r[self.place@[v]] == v
            } by {
                if j < k {
                    assert(!(lo <= p[v] <= hi));
                    assert(self.place@[v] == head.place@[v]);
                    assert(r[head.place@[v]] == head.replacement@[head.place@[v]]);
                }
            }
            assert forall|j: int, i: int, l: int| 0 <= j < regions.len()
                && (#[trigger] regions[j]).replacement_start <= i < l < regions[j].replacement_start + width(regions[j])
                implies key_lt(self.key(p, #[trigger] r[i] as int), self.key(p, #[trigger] r[l] as int)) by {
                if j < k {
                    assert(r[i] == head.replacement@[i] && r[l] == head.replacement@[l]);
                    assert(key_lt(head.key(p, r[i] as int), head.key(p, r[l] as int)));
                    assert(p[r[i] as int] >= floor && p[r[l] as int] >= floor);
                }
            }
        }
    }

    /// The facts the region loop keeps between regions.
    spec fn between(&self, n: int, p: Seq<usize>, g: Seq<Seq<usize>>, floor: int) -> bool {
        &&& self.ready() && self.marks@.len() >= n && p.len() == n && g.len() == n
        &&& self.dest@.len() == n && self.fin@.len() == n && self.slot@.len() == n
        &&& self.idle(n) && self.shifts@.len() == 0 && self.count@ == self.base@ && 0 <= self.base@
        &&& forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) ==> {
            &&& p[v] >= floor && (p[v] as int) < self.dest@[v] && 0 <= self.fin@[v] < self.base@
        }
        &&& self.moved_ok(n, p) && self.edges_ok(n, p, g) && self.regions_ok(n, p)
    }

    /// The facts `search` records about the region's shifts `orig`.
    spec fn region_shifts(&self, n: int, p: Seq<usize>, lo: int, hi: int, orig: Seq<Shift>) -> bool {
        &&& forall|i: int| 0 <= i < orig.len() ==> {
            let v = (#[trigger] orig[i]).vertex as int;
            &&& 0 <= v < n && self.is_done(v) && self.fin@[v] == self.base@ + i
            &&& orig[i].destination == self.dest@[v]
            &&& lo <= p[v] && (p[v] as int) < self.dest@[v] && self.dest@[v] <= hi
        }
        &&& forall|i: int, j: int| 0 <= i < j < orig.len()
            ==> #[trigger] orig[i].destination >= #[trigger] orig[j].destination
    }

    /// The state of one bounded search, between steps. `start` is the state
    /// when the search began.
    #[verifier::opaque]
    spec fn walking(&self, start: &Self, n: int, p: Seq<usize>, g: Seq<Seq<usize>>, order: Seq<usize>,
        lower: int, hi: int, cur: int, head: int, tail: int, zone: int, additions: Seq<(usize, usize)>) -> bool
    {
        &&& self.ready() && self.generation == start.generation
        &&& self.marks@.len() == start.marks@.len() && self.marks@.len() >= n
        &&& self.dest@.len() == n && self.fin@.len() == n && self.slot@.len() == n && self.zone@.len() == n
        &&& self.replacement@ == start.replacement@ && self.regions@ == start.regions@
        &&& self.backward@ == start.backward@ && self.place@ == start.place@
        &&& forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) && self.fin@[v] >= self.base@ ==> self.zone@[v] == zone
        &&& forall|v: int| 0 <= v < n && #[trigger] start.is_done(v) ==> {
            &&& self.is_done(v) && self.dest@[v] == start.dest@[v] && self.fin@[v] == start.fin@[v]
            &&& self.zone@[v] == start.zone@[v]
        }
        &&& self.count@ >= start.count@
        &&& forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) && !start.is_done(v) ==> self.fin@[v] >= start.count@
        &&& self.base@ == start.base@ && 0 <= self.base@ && self.count@ == self.base@ + self.shifts@.len()
        &&& 0 <= lower <= cur <= hi < n && p.len() == n && g.len() == n && order.len() == n
        &&& 0 <= head < n && self.is_seen(head) && 0 <= tail < n && p[tail] == cur
        &&& forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) ==> {
            &&& (p[v] as int) < self.dest@[v] && self.dest@[v] >= cur
            &&& 0 <= self.fin@[v] < self.count@
        }
        &&& forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) && self.fin@[v] >= self.base@ ==> {
            &&& lower <= p[v] && self.dest@[v] <= hi
            &&& self.shifts@[self.fin@[v] - self.base@].vertex == v
        }
        &&& forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) && self.fin@[v] < self.base@ ==> p[v] > hi
        &&& forall|i: int| 0 <= i < self.shifts@.len() ==> {
            let v = (#[trigger] self.shifts@[i]).vertex as int;
            &&& v < n && self.is_done(v) && self.fin@[v] == self.base@ + i
            &&& self.shifts@[i].destination == self.dest@[v]
        }
        &&& forall|i: int, j: int| 0 <= i < j < self.shifts@.len()
            ==> #[trigger] self.shifts@[i].destination >= #[trigger] self.shifts@[j].destination
        &&& forall|i: int| 0 <= i < self.shifts@.len() ==> ((#[trigger] self.shifts@[i]).destination as int) < n
        &&& additions_in(g, additions) ==> !self.is_done(tail)
            && forall|i: int| 0 <= i < self.shifts@.len()
                ==> !self.is_done(order[(#[trigger] self.shifts@[i]).destination as int] as int)
        &&& forall|x: int, k: int| 0 <= x < n && #[trigger] self.is_done(x) && 0 <= k < g[x].len() ==> {
            let y = #[trigger] g[x][k] as int;
            &&& y < n
            &&& (self.is_done(y) && (self.dest@[y] > self.dest@[x]
                    || (self.dest@[y] == self.dest@[x] && self.fin@[y] < self.fin@[x])))
                || (!self.is_seen(y) && p[y] as int > self.dest@[x])
        }
        &&& self.walk@.len() > 0 ==> self.walk@[0].vertex == head
        &&& forall|i: int| 0 <= i < self.walk@.len() - 1 ==> {
            let w = (#[trigger] self.walk@[i]).vertex as int;
            &&& 1 <= self.walk@[i].next_edge
            &&& g[w][self.walk@[i].next_edge - 1] == self.walk@[i + 1].vertex
        }
        &&& forall|i: int| 0 <= i < self.walk@.len() ==> {
            let w = (#[trigger] self.walk@[i]).vertex as int;
            &&& w < n && self.is_active(w) && self.slot@[w] == i
            &&& lower <= p[w] && (p[w] as int) < cur
            &&& self.walk@[i].next_edge <= g[w].len()
        }
        &&& forall|v: int| 0 <= v < n && #[trigger] self.is_active(v) ==> {
            &&& 0 <= self.slot@[v] < self.walk@.len()
            &&& self.walk@[self.slot@[v]].vertex == v
        }
        &&& forall|i: int, j: int| 0 <= i < self.walk@.len() && 0 <= j < self.walk@[i].next_edge ==> {
            let y = #[trigger] g[self.walk@[i].vertex as int][j] as int;
            &&& y < n
            &&& (self.is_done(y) && self.dest@[y] >= cur)
                || (!self.is_seen(y) && p[y] as int > cur)
                || (i + 1 < self.walk@.len() && j == self.walk@[i].next_edge - 1
                    && self.walk@[i + 1].vertex as int == y)
        }
    }

    /// A search begins with its head on the walk.
    proof fn walk_begin(&self, start: &Self, n: int, p: Seq<usize>, g: Seq<Seq<usize>>, order: Seq<usize>,
        lower: int, hi: int, cur: int, head: int, tail: int, zone: int, additions: Seq<(usize, usize)>)
        requires
            inverse(order, p), order.len() == n, g.len() == n,
            start.search(n, p, g, lower, hi, cur), start.idle(n), start.zone@.len() == n,
            forall|v: int| 0 <= v < n && #[trigger] start.is_done(v) && start.fin@[v] >= start.base@ ==> start.zone@[v] == zone,
            additions_in(g, additions) ==> crate::pearce_kelly::edge(g, tail, head),
            additions_in(g, additions) ==> forall|i: int| 0 <= i < start.shifts@.len()
                ==> !start.is_done(order[(#[trigger] start.shifts@[i]).destination as int] as int),
            forall|i: int| 0 <= i < start.shifts@.len() ==> ((#[trigger] start.shifts@[i]).destination as int) < n,
            0 <= head < n, p[head] < cur, lower <= p[head], 0 <= tail < n, p[tail] == cur,
            !start.is_seen(head),
            // What `visit(head)` did.
            self.ready(), self.generation == start.generation, self.shifts@ == start.shifts@,
            self.replacement@ == start.replacement@, self.regions@ == start.regions@,
            self.backward@ == start.backward@, self.dest@ == start.dest@, self.fin@ == start.fin@,
            self.count@ == start.count@, self.base@ == start.base@, self.place@ == start.place@,
            self.zone@ == start.zone@,
            self.walk@ == start.walk@.push(WalkFrame { vertex: head as usize, next_edge: 0 }),
            self.marks@ == start.marks@.update(head, (start.generation + 1) as u32),
            self.slot@ == start.slot@.update(head, 0),
        ensures self.walking(start, n, p, g, order, lower, hi, cur, head, tail, zone, additions),
    {
        reveal(RepairScratch::walking);
        assert(self.walk@[0] == WalkFrame { vertex: head as usize, next_edge: 0 });
        assert forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) implies start.is_done(v) && v != head by {}
        assert forall|v: int| 0 <= v < n && #[trigger] start.is_done(v) implies self.is_done(v) by { assert(v != head); }
        assert forall|v: int| 0 <= v < n && #[trigger] self.is_active(v) implies v == head by {
            if v != head { assert(start.is_active(v)); }
        }
        if additions_in(g, additions) && start.is_done(tail) {
            // A moved tail moved its head before this search.
            let k = choose|k: int| 0 <= k < g[tail].len() && #[trigger] g[tail][k] as int == head;
            assert(g[tail][k] as int == head);
        }
        assert forall|x: int, k: int| 0 <= x < n && #[trigger] self.is_done(x) && 0 <= k < g[x].len() implies {
            let y = #[trigger] g[x][k] as int;
            &&& y < n
            &&& (self.is_done(y) && (self.dest@[y] > self.dest@[x]
                    || (self.dest@[y] == self.dest@[x] && self.fin@[y] < self.fin@[x])))
                || (!self.is_seen(y) && p[y] as int > self.dest@[x])
        } by {
            assert(start.is_done(x));
            let y = g[x][k] as int;
            if !start.is_seen(y) && p[y] as int > start.dest@[x] { assert(y != head); }
        }
        assert forall|i: int| 0 <= i < self.shifts@.len() implies {
            let v = (#[trigger] self.shifts@[i]).vertex as int;
            &&& v < n && self.is_done(v) && self.fin@[v] == self.base@ + i
            &&& self.shifts@[i].destination == self.dest@[v]
        } by {
            let v = self.shifts@[i].vertex as int;
            assert(start.is_done(v));
        }
        if additions_in(g, additions) {
            assert forall|i: int| 0 <= i < self.shifts@.len()
                implies !self.is_done(order[(#[trigger] self.shifts@[i]).destination as int] as int) by {
                let d = self.shifts@[i].destination as int;
                assert(!start.is_done(order[d] as int));
                assert(order[d] as int != head) by { assert(p[order[d] as int] == d); }
            }
        }
    }

    /// Descending to `to` keeps the search state.
    #[verifier::rlimit(60)]
    proof fn walk_descend(&self, before: &Self, start: &Self, n: int, p: Seq<usize>, g: Seq<Seq<usize>>, order: Seq<usize>,
        lower: int, hi: int, cur: int, head: int, tail: int, zone: int, additions: Seq<(usize, usize)>,
        from: int, next_edge: int, index: int, to: int)
        requires
            inverse(order, p), order.len() == n,
            before.walking(start, n, p, g, order, lower, hi, cur, head, tail, zone, additions),
            before.walk@.len() > 0, before.walk@.last().vertex as int == from,
            before.walk@.last().next_edge as int == next_edge,
            next_edge < index <= g[from].len(), g[from][index - 1] as int == to,
            0 <= to < n, !before.is_seen(to), lower <= p[to], (p[to] as int) < cur,
            to <= usize::MAX, from <= usize::MAX, 0 <= from, index <= usize::MAX,
            forall|j: int| next_edge <= j < index - 1 ==> {
                let y = #[trigger] g[from][j] as int;
                &&& y < n
                &&& (before.is_done(y) && before.dest@[y] >= cur) || (!before.is_seen(y) && p[y] as int > cur)
            },
            // The top frame advanced to `index`, then `visit(to)`.
            self.ready(), self.generation == before.generation, self.shifts@ == before.shifts@,
            self.replacement@ == before.replacement@, self.regions@ == before.regions@,
            self.backward@ == before.backward@, self.dest@ == before.dest@, self.fin@ == before.fin@,
            self.count@ == before.count@, self.base@ == before.base@, self.place@ == before.place@,
            self.zone@ == before.zone@,
            self.walk@ == before.walk@.update(before.walk@.len() - 1, WalkFrame { vertex: from as usize, next_edge: index as usize })
                .push(WalkFrame { vertex: to as usize, next_edge: 0 }),
            self.marks@ == before.marks@.update(to, (before.generation + 1) as u32),
            self.slot@ == before.slot@.update(to, before.walk@.len() as int),
        ensures self.walking(start, n, p, g, order, lower, hi, cur, head, tail, zone, additions),
    {
        reveal(RepairScratch::walking);
        let len = self.walk@.len() as int;
        let top = len - 2;
        assert(before.walk@[top] == before.walk@.last());
        assert forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) implies before.is_done(v) && v != to by {}
        assert forall|v: int| 0 <= v < n && #[trigger] before.is_done(v) implies self.is_done(v) by { assert(v != to); }
        assert forall|v: int| 0 <= v < n && #[trigger] start.is_done(v) implies self.is_done(v) by { assert(before.is_done(v)); }
        assert forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) && !start.is_done(v)
            implies self.fin@[v] >= start.count@ by { assert(before.is_done(v)); }
        assert forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) && self.fin@[v] >= self.base@
            implies self.zone@[v] == zone by { assert(before.is_done(v)); }
        assert forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) implies {
            &&& (p[v] as int) < self.dest@[v] && self.dest@[v] >= cur
            &&& 0 <= self.fin@[v] < self.count@
        } by { assert(before.is_done(v)); }
        assert forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) && self.fin@[v] >= self.base@ implies {
            &&& lower <= p[v] && self.dest@[v] <= hi
            &&& self.shifts@[self.fin@[v] - self.base@].vertex == v
        } by { assert(before.is_done(v)); }
        assert forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) && self.fin@[v] < self.base@
            implies p[v] > hi by { assert(before.is_done(v)); }
        assert forall|i: int| 0 <= i < self.shifts@.len() implies {
            let v = (#[trigger] self.shifts@[i]).vertex as int;
            &&& v < n && self.is_done(v) && self.fin@[v] == self.base@ + i
            &&& self.shifts@[i].destination == self.dest@[v]
        } by { assert(before.is_done(self.shifts@[i].vertex as int)); }
        if additions_in(g, additions) {
            assert(to != tail);
            assert forall|i: int| 0 <= i < self.shifts@.len()
                implies !self.is_done(order[(#[trigger] self.shifts@[i]).destination as int] as int) by {
                let d = self.shifts@[i].destination as int;
                assert(!before.is_done(order[d] as int));
            }
        }
        assert(head == before.walk@[0].vertex as int);
        assert(self.walk@[0].vertex as int == head);
        assert forall|i: int| 0 <= i < len - 1 implies {
            let w = (#[trigger] self.walk@[i]).vertex as int;
            &&& 1 <= self.walk@[i].next_edge
            &&& g[w][self.walk@[i].next_edge - 1] == self.walk@[i + 1].vertex
        } by {
            if i < top {
                assert(self.walk@[i] == before.walk@[i]);
                assert(self.walk@[i + 1].vertex == before.walk@[i + 1].vertex);
            } else {
                assert(i == top);
                assert(self.walk@[top] == WalkFrame { vertex: from as usize, next_edge: index as usize });
                assert(self.walk@[top + 1].vertex as int == to);
            }
        }
        assert forall|i: int| 0 <= i < len implies {
            let w = (#[trigger] self.walk@[i]).vertex as int;
            &&& w < n && self.is_active(w) && self.slot@[w] == i
            &&& lower <= p[w] && (p[w] as int) < cur
            &&& self.walk@[i].next_edge <= g[w].len()
        } by {
            if i < len - 1 {
                assert(self.walk@[i].vertex == before.walk@[i].vertex);
                let w = before.walk@[i].vertex as int;
                assert(before.is_active(w));
                assert(w != to);
            }
        }
        assert forall|v: int| 0 <= v < n && #[trigger] self.is_active(v) implies {
            &&& 0 <= self.slot@[v] < self.walk@.len()
            &&& self.walk@[self.slot@[v]].vertex == v
        } by {
            if v != to {
                assert(before.is_active(v));
                let i = before.slot@[v];
                assert(self.walk@[i].vertex == before.walk@[i].vertex);
            }
        }
        assert forall|i: int, j: int| 0 <= i < self.walk@.len() && 0 <= j < self.walk@[i].next_edge implies {
            let y = #[trigger] g[self.walk@[i].vertex as int][j] as int;
            &&& y < n
            &&& (self.is_done(y) && self.dest@[y] >= cur)
                || (!self.is_seen(y) && p[y] as int > cur)
                || (i + 1 < self.walk@.len() && j == self.walk@[i].next_edge - 1
                    && self.walk@[i + 1].vertex as int == y)
        } by {
            let y = g[self.walk@[i].vertex as int][j] as int;
            if i == top && j >= next_edge {
                assert(self.walk@[i].vertex as int == from);
                if j < index - 1 {
                    assert(y == g[from][j] as int);
                    assert(y != to);
                }
            } else if i < top {
                assert(self.walk@[i] == before.walk@[i]);
                assert(self.walk@[i + 1].vertex == before.walk@[i + 1].vertex);
                if (before.is_done(y) && before.dest@[y] >= cur) || (!before.is_seen(y) && p[y] as int > cur) {
                    if !before.is_done(y) { assert(y != to); }
                }
            } else if i == top {
                assert(self.walk@[i].vertex as int == from && j < next_edge);
                assert(before.walk@[top].next_edge as int == next_edge);
                if !before.is_done(y) { assert(y != to); }
            }
        }
        assert forall|x: int, k: int| 0 <= x < n && #[trigger] self.is_done(x) && 0 <= k < g[x].len() implies {
            let y = #[trigger] g[x][k] as int;
            &&& y < n
            &&& (self.is_done(y) && (self.dest@[y] > self.dest@[x]
                    || (self.dest@[y] == self.dest@[x] && self.fin@[y] < self.fin@[x])))
                || (!self.is_seen(y) && p[y] as int > self.dest@[x])
        } by {
            assert(before.is_done(x));
            let y = g[x][k] as int;
            if !before.is_seen(y) && p[y] as int > before.dest@[x] { assert(y != to); }
        }
    }

    /// Finishing the top vertex `x` keeps the search state.
    #[verifier::rlimit(60)]
    proof fn walk_finish(&self, before: &Self, start: &Self, n: int, p: Seq<usize>, g: Seq<Seq<usize>>, order: Seq<usize>,
        lower: int, hi: int, cur: int, head: int, tail: int, zone: int, additions: Seq<(usize, usize)>,
        x: int, next_edge: int)
        requires
            inverse(order, p), order.len() == n,
            before.walking(start, n, p, g, order, lower, hi, cur, head, tail, zone, additions),
            before.walk@.len() > 0, before.walk@.last().vertex as int == x,
            before.walk@.last().next_edge as int == next_edge,
            forall|j: int| next_edge <= j < g[x].len() ==> {
                let y = #[trigger] g[x][j] as int;
                &&& y < n
                &&& (before.is_done(y) && before.dest@[y] >= cur) || (!before.is_seen(y) && p[y] as int > cur)
            },
            // What `finish(cur)` did.
            self.ready(), self.generation == before.generation,
            self.replacement@ == before.replacement@, self.regions@ == before.regions@,
            self.backward@ == before.backward@, self.walk@ == before.walk@.drop_last(),
            self.marks@ == before.marks@.update(x, before.generation),
            self.slot@ == before.slot@, self.base@ == before.base@, self.place@ == before.place@,
            self.shifts@ == before.shifts@.push(Shift { vertex: x as usize, destination: cur as usize }),
            self.dest@ == before.dest@.update(x, cur), self.fin@ == before.fin@.update(x, before.count@),
            self.count@ == before.count@ + 1, self.zone@ == before.zone@.update(x, zone),
            0 <= cur <= usize::MAX,
        ensures self.walking(start, n, p, g, order, lower, hi, cur, head, tail, zone, additions),
    {
        reveal(RepairScratch::walking);
        let len = self.walk@.len() as int;
        let top = len;
        assert(before.walk@[top] == before.walk@.last());
        assert(before.is_active(x) && before.slot@[x] == top);
        assert(lower <= p[x] && (p[x] as int) < cur);
        assert(x != tail);
        assert forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) && v != x implies before.is_done(v) by {}
        assert forall|v: int| 0 <= v < n && #[trigger] before.is_done(v) implies self.is_done(v) && v != x by {}
        assert forall|v: int| 0 <= v < n && #[trigger] start.is_done(v) implies {
            &&& self.is_done(v) && self.dest@[v] == start.dest@[v] && self.fin@[v] == start.fin@[v]
            &&& self.zone@[v] == start.zone@[v]
        } by { assert(before.is_done(v)); }
        assert forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) && !start.is_done(v)
            implies self.fin@[v] >= start.count@ by { if v != x { assert(before.is_done(v)); } }
        assert forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) && self.fin@[v] >= self.base@
            implies self.zone@[v] == zone by { if v != x { assert(before.is_done(v)); } }
        assert forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) implies {
            &&& (p[v] as int) < self.dest@[v] && self.dest@[v] >= cur
            &&& 0 <= self.fin@[v] < self.count@
        } by { if v != x { assert(before.is_done(v)); } }
        assert forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) && self.fin@[v] >= self.base@ implies {
            &&& lower <= p[v] && self.dest@[v] <= hi
            &&& self.shifts@[self.fin@[v] - self.base@].vertex == v
        } by { if v != x { assert(before.is_done(v)); } }
        assert forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) && self.fin@[v] < self.base@
            implies p[v] > hi by { if v != x { assert(before.is_done(v)); } }
        assert forall|i: int| 0 <= i < self.shifts@.len() implies {
            let v = (#[trigger] self.shifts@[i]).vertex as int;
            &&& v < n && self.is_done(v) && self.fin@[v] == self.base@ + i
            &&& self.shifts@[i].destination == self.dest@[v]
        } by {
            if i < before.shifts@.len() {
                assert(self.shifts@[i] == before.shifts@[i]);
                assert(before.is_done(before.shifts@[i].vertex as int));
            }
        }
        assert forall|i: int, j: int| 0 <= i < j < self.shifts@.len()
            implies #[trigger] self.shifts@[i].destination >= #[trigger] self.shifts@[j].destination by {
            assert(self.shifts@[i] == before.shifts@[i]);
            if j == before.shifts@.len() {
                assert(before.is_done(before.shifts@[i].vertex as int));
            } else {
                assert(self.shifts@[j] == before.shifts@[j]);
            }
        }
        assert forall|i: int| 0 <= i < self.shifts@.len() implies ((#[trigger] self.shifts@[i]).destination as int) < n by {
            if i < before.shifts@.len() { assert(self.shifts@[i] == before.shifts@[i]); }
        }
        if additions_in(g, additions) {
            assert forall|i: int| 0 <= i < self.shifts@.len()
                implies !self.is_done(order[(#[trigger] self.shifts@[i]).destination as int] as int) by {
                let d = self.shifts@[i].destination as int;
                if i < before.shifts@.len() {
                    assert(self.shifts@[i] == before.shifts@[i]);
                    assert(!before.is_done(order[d] as int));
                    // The tail of an earlier shift ranks at its destination, above `x`.
                    assert(before.is_done(before.shifts@[i].vertex as int));
                    assert(p[order[d] as int] == d);
                } else {
                    assert(d == cur);
                    assert(order[d] as int == tail) by { assert(order[p[tail] as int] as int == tail); }
                }
            }
        }
        assert forall|x2: int, k: int| 0 <= x2 < n && #[trigger] self.is_done(x2) && 0 <= k < g[x2].len() implies {
            let y = #[trigger] g[x2][k] as int;
            &&& y < n
            &&& (self.is_done(y) && (self.dest@[y] > self.dest@[x2]
                    || (self.dest@[y] == self.dest@[x2] && self.fin@[y] < self.fin@[x2])))
                || (!self.is_seen(y) && p[y] as int > self.dest@[x2])
        } by {
            let y = g[x2][k] as int;
            if x2 == x {
                if k < next_edge {
                    assert(g[before.walk@[top].vertex as int][k] as int == y);
                }
                assert(y != x);
                if before.is_done(y) { assert(before.fin@[y] < before.count@); }
            } else {
                assert(before.is_done(x2));
                if !before.is_seen(y) && p[y] as int > before.dest@[x2] { assert(y != x); }
            }
        }
        assert forall|i: int| 0 <= i < len - 1 implies {
            let w = (#[trigger] self.walk@[i]).vertex as int;
            &&& 1 <= self.walk@[i].next_edge
            &&& g[w][self.walk@[i].next_edge - 1] == self.walk@[i + 1].vertex
        } by {
            assert(self.walk@[i] == before.walk@[i] && self.walk@[i + 1] == before.walk@[i + 1]);
        }
        if len > 0 { assert(self.walk@[0] == before.walk@[0]); }
        assert forall|i: int| 0 <= i < len implies {
            let w = (#[trigger] self.walk@[i]).vertex as int;
            &&& w < n && self.is_active(w) && self.slot@[w] == i
            &&& lower <= p[w] && (p[w] as int) < cur
            &&& self.walk@[i].next_edge <= g[w].len()
        } by {
            assert(self.walk@[i] == before.walk@[i]);
            let w = before.walk@[i].vertex as int;
            assert(before.slot@[w] == i);
            assert(w != x);
        }
        assert forall|v: int| 0 <= v < n && #[trigger] self.is_active(v) implies {
            &&& 0 <= self.slot@[v] < self.walk@.len()
            &&& self.walk@[self.slot@[v]].vertex == v
        } by {
            assert(v != x && before.is_active(v));
            assert(before.slot@[v] != top);
        }
        assert forall|i: int, j: int| 0 <= i < self.walk@.len() && 0 <= j < self.walk@[i].next_edge implies {
            let y = #[trigger] g[self.walk@[i].vertex as int][j] as int;
            &&& y < n
            &&& (self.is_done(y) && self.dest@[y] >= cur)
                || (!self.is_seen(y) && p[y] as int > cur)
                || (i + 1 < self.walk@.len() && j == self.walk@[i].next_edge - 1
                    && self.walk@[i + 1].vertex as int == y)
        } by {
            assert(self.walk@[i] == before.walk@[i]);
            let y = g[self.walk@[i].vertex as int][j] as int;
            if i + 1 < len { assert(self.walk@[i + 1] == before.walk@[i + 1]); }
            if y != x && before.is_done(y) {
            } else if y == x {
            } else if !before.is_seen(y) {
            } else {
                assert(before.is_active(y));
            }
        }
    }

    /// An empty walk ends the search with its head moved.
    proof fn walk_end(&self, start: &Self, n: int, p: Seq<usize>, g: Seq<Seq<usize>>, order: Seq<usize>,
        lower: int, hi: int, cur: int, head: int, tail: int, zone: int, additions: Seq<(usize, usize)>)
        requires
            self.walking(start, n, p, g, order, lower, hi, cur, head, tail, zone, additions),
            self.walk@.len() == 0,
        ensures
            self.search(n, p, g, lower, hi, cur), self.idle(n), self.extends(start, n),
            self.base@ == start.base@, self.is_done(head) && self.dest@[head] >= cur,
            self.zone@.len() == n,
            forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) && self.fin@[v] >= self.base@ ==> self.zone@[v] == zone,
            forall|v: int| 0 <= v < n && #[trigger] self.is_done(v) && !start.is_done(v) ==> self.fin@[v] >= start.count@,
            additions_in(g, additions) ==> forall|i: int| 0 <= i < self.shifts@.len()
                ==> !self.is_done(order[(#[trigger] self.shifts@[i]).destination as int] as int),
            forall|i: int| 0 <= i < self.shifts@.len() ==> ((#[trigger] self.shifts@[i]).destination as int) < n,
            self.ready(), self.marks@.len() == start.marks@.len(),
            self.replacement@ == start.replacement@, self.place@ == start.place@,
            self.regions@ == start.regions@, self.backward@ == start.backward@,
    {
        reveal(RepairScratch::walking);
        assert forall|v: int| 0 <= v < n implies !#[trigger] self.is_active(v) by {}
    }

    /// No vertex is on the walk.
    spec fn idle(&self, n: int) -> bool {
        &&& self.walk@.len() == 0
        &&& forall|v: int| 0 <= v < n ==> !#[trigger] self.is_active(v)
    }

    /// Finished vertices keep their marks, destinations and finish positions.
    spec fn extends(&self, old: &Self, n: int) -> bool {
        &&& self.generation == old.generation
        &&& self.marks@.len() == old.marks@.len()
        &&& forall|v: int| 0 <= v < n && #[trigger] old.is_done(v) ==> {
            &&& self.is_done(v) && self.dest@[v] == old.dest@[v] && self.fin@[v] == old.fin@[v]
            &&& self.zone@[v] == old.zone@[v]
        }
    }
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl TopologicalOrder {
    // Paper algorithm DISCOVER. A vertex first seen from the highest tail
    // that reaches it is assigned that destination. Postorder lets SHIFT
    // emit vertices assigned to the same destination in reverse postorder.
    // Each step examines one edge of the walk's top vertex or finishes it.
    //
    // The search starts at the head of `edge` and visits unseen vertices
    // ranked in `[lower, edge.last)`. Every vertex it finishes moves after
    // rank `edge.last` and records the edges it saw.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires
            self.inv(), outgoing.graph().len() == self.len(),
            IDENTITY ==> forall|i: int| 0 <= i < self.len() ==> #[trigger] self.order_view()[i] == i,
            lower <= edge.first < edge.last,
            old(scratch).search(self.len(), self.positions_view(), outgoing.graph(),
                lower as int, hi@, edge.last as int),
            old(scratch).idle(self.len()),
            old(scratch).zone@.len() == self.len(),
            forall|v: int| 0 <= v < self.len() && #[trigger] old(scratch).is_done(v)
                && old(scratch).fin@[v] >= old(scratch).base@ ==> old(scratch).zone@[v] == zone@,
            // With trusted additions, the seed edge is in the graph and no shift
            // waits behind a moved tail.
            additions_in(outgoing.graph(), additions@) ==> crate::pearce_kelly::edge(outgoing.graph(),
                self.order_view()[edge.last as int] as int, self.order_view()[edge.first as int] as int),
            additions_in(outgoing.graph(), additions@) ==> forall|i: int| 0 <= i < old(scratch).shifts@.len()
                ==> !old(scratch).is_done(self.order_view()[(#[trigger] old(scratch).shifts@[i]).destination as int] as int),
            forall|v: int| 0 <= v < old(scratch).shifts@.len() ==> ((#[trigger] old(scratch).shifts@[v]).destination as int) < self.len(),
            // A backward addition leaving the region from inside stays in it.
            forall|i: int| 0 <= i < additions@.len() ==> {
                let (a, b) = #[trigger] additions@[i];
                (a as int) < self.len() && (b as int) < self.len()
                    && self.positions_view()[b as int] < self.positions_view()[a as int]
                    && lower <= self.positions_view()[a as int] <= hi@
                    ==> lower <= self.positions_view()[b as int]
            },
        ensures
            result is Err ==> explains(result->Err_0, outgoing.graph(), self.positions_view(), additions@)
                && !(result->Err_0 is WrongVertexCount),
            result is Ok && additions_in(outgoing.graph(), additions@) ==> forall|i: int| 0 <= i < final(scratch).shifts@.len()
                ==> !final(scratch).is_done(self.order_view()[(#[trigger] final(scratch).shifts@[i]).destination as int] as int),
            result is Ok ==> forall|v: int| 0 <= v < final(scratch).shifts@.len()
                ==> ((#[trigger] final(scratch).shifts@[v]).destination as int) < self.len(),
            final(scratch).ready(), final(scratch).marks@.len() == old(scratch).marks@.len(),
            final(scratch).replacement@ == old(scratch).replacement@,
            final(scratch).place@ == old(scratch).place@,
            final(scratch).regions@ == old(scratch).regions@,
            final(scratch).regions@ == old(scratch).regions@,
            final(scratch).backward@ == old(scratch).backward@,
            result is Ok ==> {
                let head = self.order_view()[edge.first as int] as int;
                &&& final(scratch).search(self.len(), self.positions_view(), outgoing.graph(),
                    lower as int, hi@, edge.last as int)
                &&& final(scratch).idle(self.len())
                &&& final(scratch).extends(old(scratch), self.len())
                &&& final(scratch).base@ == old(scratch).base@
                &&& final(scratch).is_done(head) && final(scratch).dest@[head] >= edge.last
                &&& final(scratch).zone@.len() == self.len()
                &&& forall|v: int| 0 <= v < self.len() && #[trigger] final(scratch).is_done(v)
                    && final(scratch).fin@[v] >= final(scratch).base@ ==> final(scratch).zone@[v] == zone@
                &&& forall|v: int| 0 <= v < self.len() && #[trigger] final(scratch).is_done(v) && !old(scratch).is_done(v)
                    ==> final(scratch).fin@[v] >= old(scratch).count@
            },
    ))]
    #[cfg_attr(verus_keep_ghost, verifier::rlimit(150))]
    #[cfg_attr(verus_keep_ghost, verifier::spinoff_prover)]
    fn discover<const IDENTITY: bool>(
        &self,
        outgoing: &(impl Adjacency + ?Sized),
        lower: usize,
        edge: Interval,
        scratch: &mut RepairScratch,
        stats: &mut RepairStats,
        #[cfg(verus_keep_ghost)] hi: Ghost<int>,
        #[cfg(verus_keep_ghost)] zone: Ghost<int>,
        #[cfg(verus_keep_ghost)] additions: Ghost<Seq<(usize, usize)>>,
    ) -> Result<(), RepairError> {
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost n = self.len();
            let ghost p = self.positions_view();
            let ghost g = outgoing.graph();
            let ghost o = self.order_view();
            let ghost cur = edge.last as int;
            let ghost adds = additions@;
        }
        let head = if IDENTITY { edge.first } else { self.order[edge.first] };
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost tail = self.order_view()[edge.last as int] as int; }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(o[edge.first as int] == head);
            assert(p[head as int] == edge.first);
            assert(p[tail] == edge.last);
        }
        if scratch.seen(head) {
            return Ok(());
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost start = *scratch; }
        scratch.visit(head)?;
        #[cfg(verus_keep_ghost)]
        proof! {
            scratch.walk_begin(&start, n, p, g, o, lower as int, hi@, cur, head as int, tail, zone@, adds);
        }
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                self.inv(), n == self.len(), p == self.positions_view(), g == outgoing.graph(), g.len() == n,
                o == self.order_view(), adds == additions@, start == *old(scratch),
                IDENTITY ==> forall|i: int| 0 <= i < n ==> #[trigger] self.order_view()[i] == i,
                lower <= edge.first < edge.last, cur == edge.last as int, 0 <= lower <= cur <= hi@ < n,
                p[head as int] == edge.first, (head as int) < n,
                tail == o[edge.last as int] as int, p[tail] == edge.last,
                additions_in(g, adds) ==> crate::pearce_kelly::edge(g, tail, head as int),
                forall|i: int| 0 <= i < adds.len() ==> {
                    let (a, b) = #[trigger] adds[i];
                    (a as int) < n && (b as int) < n && p[b as int] < p[a as int] && lower <= p[a as int] <= hi@
                        ==> lower <= p[b as int]
                },
                scratch.walking(&start, n, p, g, o, lower as int, hi@, cur, head as int, tail, zone@, adds),
                scratch.ready(), scratch.marks@.len() == old(scratch).marks@.len(), scratch.marks@.len() >= n,
                scratch.replacement@ == old(scratch).replacement@, scratch.place@ == old(scratch).place@,
                scratch.regions@ == old(scratch).regions@, scratch.backward@ == old(scratch).backward@,
            decreases unseen_below(scratch.marks@, scratch.generation, n), remaining(scratch.walk@, g),
        ))]
        while scratch.walk.len() > 0 {
            let top = scratch.walk.len() - 1;
            let WalkFrame { vertex: from, next_edge } = scratch.walk[top];
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost scanning = *scratch; }
            #[cfg(verus_keep_ghost)]
            proof! {
                reveal(RepairScratch::walking);
                assert(scanning.walk@[top as int].vertex == from);
                assert(scanning.walk@[top as int] == scanning.walk@.last());
            }
            let successors = outgoing.successors(from);
            // Scan the top vertex's remaining edges up to the first one to descend.
            let mut index = next_edge;
            let mut descend = None;
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant
                    next_edge <= index <= successors@.len(), successors@ == g[from as int],
                    (from as int) < n, top == scratch.walk@.len() - 1, *scratch == scanning,
                    scanning.walk@[top as int].vertex == from, scanning.walk@[top as int].next_edge == next_edge,
                    scanning.walk@.last() == scanning.walk@[top as int],
                    self.inv(), n == self.len(), p == self.positions_view(), g == outgoing.graph(), g.len() == n,
                    o == self.order_view(), adds == additions@,
                    IDENTITY ==> forall|i: int| 0 <= i < n ==> #[trigger] self.order_view()[i] == i,
                    lower <= edge.first < edge.last, cur == edge.last as int, 0 <= lower <= cur <= hi@ < n,
                    tail == o[edge.last as int] as int, p[tail] == edge.last, (head as int) < n,
                    additions_in(g, adds) ==> crate::pearce_kelly::edge(g, tail, head as int),
                    forall|i: int| 0 <= i < adds.len() ==> {
                        let (a, b) = #[trigger] adds[i];
                        (a as int) < n && (b as int) < n && p[b as int] < p[a as int] && lower <= p[a as int] <= hi@
                            ==> lower <= p[b as int]
                    },
                    scanning.walking(&start, n, p, g, o, lower as int, hi@, cur, head as int, tail, zone@, adds),
                    scanning.ready(), scanning.marks@.len() == old(scratch).marks@.len(), scanning.marks@.len() >= n,
                    scanning.replacement@ == old(scratch).replacement@, scanning.place@ == old(scratch).place@,
                    scanning.regions@ == old(scratch).regions@, scanning.backward@ == old(scratch).backward@,
                    descend is None ==> forall|j: int| next_edge <= j < index ==> {
                        let y = #[trigger] g[from as int][j] as int;
                        &&& y < n
                        &&& (scratch.is_done(y) && scratch.dest@[y] >= cur) || (!scratch.is_seen(y) && p[y] as int > cur)
                    },
                invariant_except_break
                    descend is None,
                ensures
                    descend is None ==> index == successors@.len(),
                    descend is Some ==> {
                        let to = descend->Some_0;
                        &&& next_edge < index <= successors@.len() && successors@[index - 1] == to
                        &&& (to as int) < n && !scratch.is_seen(to as int)
                        &&& lower <= p[to as int] && (p[to as int] as int) < cur
                        &&& forall|j: int| next_edge <= j < index - 1 ==> {
                            let y = #[trigger] g[from as int][j] as int;
                            &&& y < n
                            &&& (scratch.is_done(y) && scratch.dest@[y] >= cur) || (!scratch.is_seen(y) && p[y] as int > cur)
                        }
                    },
                decreases successors@.len() - index,
            ))]
            while index < successors.len() {
                let to = successors[index];
                index += 1;
                stats.examined_edges = stats.examined_edges.saturating_add(1);
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(g[from as int][index - 1] == to);
                    if to >= n {
                        assert(!crate::pearce_kelly::closed(g)) by { assert(g[from as int][index - 1] as int >= g.len()); }
                    }
                }
                let rank = self.old_position::<IDENTITY>(to)?;
                if rank == edge.last || scratch.active(to) {
                    // The destination is excluded by the search bound. An
                    // edge reaching it closes a cycle through the seed edge.
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        reveal(RepairScratch::walking);
                        let walk = scanning.walk@;
                        let top = walk.len() - 1;
                        assert(crate::pearce_kelly::edge(g, from as int, to as int));
                        if scratch.is_active(to as int) {
                            // Back to a vertex on the walk.
                            let s = scanning.slot@[to as int];
                            frames_path(g, walk, s, top);
                            let path = Seq::new((top - s + 1) as nat, |i: int| walk[s + i].vertex as int);
                            path_push(g, path, to as int, from as int, to as int);
                            assert(path.push(to as int).len() >= 2 && path.push(to as int)[0] == to as int);
                        } else if additions_in(g, adds) {
                            // Head, along the walk, to the tail, and back by the seed edge.
                            assert(o[p[to as int] as int] == to);
                            assert(to as int == tail);
                            frames_path(g, walk, 0, top);
                            let path = Seq::new((top + 1) as nat, |i: int| walk[i].vertex as int);
                            path_push(g, path, head as int, from as int, tail);
                            path_push(g, path.push(tail), head as int, tail, head as int);
                            let cycle = path.push(tail).push(head as int);
                            assert(cycle.len() >= 2 && cycle[0] == head as int);
                        }
                    }
                    return Err(RepairError::Cycle);
                }
                if rank < lower {
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        // An unreported backward edge: the premise fails here.
                        reveal(RepairScratch::walking);
                        assert(lower <= p[from as int] && (p[from as int] as int) < cur);
                        if repair_premise(g, p, adds) {
                            assert(p[from as int] < p[to as int] || adds.contains((from, to)));
                            let i = choose|i: int| 0 <= i < adds.len() && adds[i] == (from, to);
                            assert(adds[i] == (from, to));
                        }
                    }
                    return Err(RepairError::OrderViolation { from, to });
                }
                if rank < edge.last && !scratch.seen(to) {
                    descend = Some(to);
                    break;
                }
                #[cfg(verus_keep_ghost)]
                proof! {
                    reveal(RepairScratch::walking);
                    if scratch.is_seen(to as int) { assert(scratch.is_done(to as int)); }
                }
            }
            if let Some(to) = descend {
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost before = *scratch; }
                scratch.walk[top] = WalkFrame { vertex: from, next_edge: index };
                #[cfg(verus_keep_ghost)]
                proof! {
                    unseen_mark(scratch.marks@, scratch.generation, n, to as int);
                }
                scratch.visit(to)?;
                #[cfg(verus_keep_ghost)]
                proof! {
                    scratch.walk_descend(&before, &start, n, p, g, o, lower as int, hi@, cur, head as int, tail, zone@, adds,
                        from as int, next_edge as int, index as int, to as int);
                }
            } else {
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost before = *scratch; }
                #[cfg(verus_keep_ghost)]
                proof! {
                    reveal(RepairScratch::walking);
                    assert(before.is_active(from as int));
                    remaining_pop(before.walk@, g);
                    unseen_finish(before.marks@, before.generation, n, from as int);
                }
                scratch.finish(edge.last, #[cfg(verus_keep_ghost)] zone)?;
                stats.discovered_vertices = stats.discovered_vertices.saturating_add(1);
                #[cfg(verus_keep_ghost)]
                proof! {
                    scratch.walk_finish(&before, &start, n, p, g, o, lower as int, hi@, cur, head as int, tail, zone@, adds,
                        from as int, next_edge as int);
                }
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            scratch.walk_end(&start, n, p, g, o, lower as int, hi@, cur, head as int, tail, zone@, adds);
        }
        Ok(())
    }

    // Paper algorithm SHIFT, staged in a separate contiguous buffer. Skipping
    // vacant rows and inserting each group at its old destination is equivalent
    // to tracking holes while shifting the interval in place.
    //
    // On success the region's replacement holds every vertex ranked in the
    // interval once, ordered by `key`: unmoved vertices by old rank, each
    // moved group right after its destination, the latest finisher first.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires
            self.inv(), self.len() <= usize::MAX,
            IDENTITY ==> forall|i: int| 0 <= i < self.len() ==> #[trigger] self.order_view()[i] == i,
            interval.first <= interval.last,
            old(scratch).search(self.len(), self.positions_view(), g@,
                interval.first as int, interval.last as int, cur@),
            old(scratch).idle(self.len()),
            old(scratch).place@.len() == self.len(),
            additions_in(g@, additions@) ==> forall|i: int| 0 <= i < old(scratch).shifts@.len()
                ==> !old(scratch).is_done(self.order_view()[(#[trigger] old(scratch).shifts@[i]).destination as int] as int),
        ensures
            final(scratch).ready(), final(scratch).marks@.len() == old(scratch).marks@.len(),
            final(scratch).backward@ == old(scratch).backward@,
            result is Err ==> result->Err_0 is Allocation || (result->Err_0 is OrderViolation && !additions_in(g@, additions@)),
            result is Ok ==> {
                let start = old(scratch).replacement@.len() as int;
                let r = final(scratch).replacement@;
                let width = interval.last - interval.first + 1;
                &&& r.len() == start + width
                &&& r.subrange(0, start) == old(scratch).replacement@
                &&& final(scratch).shifts@.len() == 0
                &&& final(scratch).regions@ == old(scratch).regions@.push(Region { interval, replacement_start: start as usize })
                &&& final(scratch).regions@.last().replacement_start as int == start
                &&& final(scratch).marks@ == old(scratch).marks@
                &&& final(scratch).generation == old(scratch).generation
                &&& final(scratch).dest@ == old(scratch).dest@ && final(scratch).fin@ == old(scratch).fin@
                &&& final(scratch).count@ == old(scratch).count@ && final(scratch).base@ == old(scratch).base@
                &&& final(scratch).walk@ == old(scratch).walk@ && final(scratch).slot@ == old(scratch).slot@
                &&& final(scratch).zone@ == old(scratch).zone@
                &&& final(scratch).place@.len() == self.len()
                &&& forall|i: int| start <= i < r.len() ==> {
                    let v = #[trigger] r[i] as int;
                    &&& v < self.len() && final(scratch).place@[v] == i
                    &&& interval.first <= self.positions_view()[v] <= interval.last
                }
                &&& forall|v: int| 0 <= v < self.len()
                    && interval.first <= #[trigger] self.positions_view()[v] <= interval.last
                    ==> start <= final(scratch).place@[v] < r.len() && r[final(scratch).place@[v]] == v
                &&& forall|v: int| 0 <= v < self.len() && !(interval.first <= self.positions_view()[v] <= interval.last)
                    ==> #[trigger] final(scratch).place@[v] == old(scratch).place@[v]
                &&& forall|i: int, j: int| start <= i < j < r.len()
                    ==> key_lt(final(scratch).key(self.positions_view(), #[trigger] r[i] as int),
                        final(scratch).key(self.positions_view(), #[trigger] r[j] as int))
            },
    ))]
    #[cfg_attr(verus_keep_ghost, verifier::rlimit(60))]
    #[cfg_attr(verus_keep_ghost, verifier::spinoff_prover)]
    fn stage_region<const IDENTITY: bool>(
        &self,
        interval: Interval,
        scratch: &mut RepairScratch,
        stats: &mut RepairStats,
        #[cfg(verus_keep_ghost)] g: Ghost<Seq<Seq<usize>>>,
        #[cfg(verus_keep_ghost)] cur: Ghost<int>,
        #[cfg(verus_keep_ghost)] additions: Ghost<Seq<(usize, usize)>>,
    ) -> Result<(), RepairError> {
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost n = self.len();
            let ghost p = self.positions_view();
            let ghost lo = interval.first as int;
            let ghost hi = interval.last as int;
            let ghost start0 = scratch.replacement@.len() as int;
            let ghost entry = *scratch;
        }
        #[cfg(verus_keep_ghost)]
        let saved = shifts_of(scratch);
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost orig = saved@; }
        let width = interval.last - interval.first + 1;
        let start = scratch.replacement.len();
        if scratch.replacement.try_reserve(width).is_err() {
            return Err(RepairError::Allocation);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(scratch.region_shifts(n, p, lo, hi, orig)) by {
                assert forall|i: int| 0 <= i < orig.len() implies {
                    let v = (#[trigger] orig[i]).vertex as int;
                    &&& 0 <= v < n && scratch.is_done(v) && scratch.fin@[v] == scratch.base@ + i
                    &&& orig[i].destination == scratch.dest@[v]
                    &&& lo <= p[v] && (p[v] as int) < scratch.dest@[v] && scratch.dest@[v] <= hi
                } by {
                    let v = orig[i].vertex as int;
                    assert(scratch.is_done(v));
                    assert(scratch.fin@[v] >= scratch.base@);
                }
            }
            assert(orig.take(orig.len() as int) =~= orig);
            assert forall|i: int| 0 <= i < orig.len() implies (#[trigger] orig[i]).destination >= lo by {
                let v = orig[i].vertex as int;
                assert(scratch.is_done(v) && scratch.fin@[v] >= scratch.base@);
            }
            assert(scratch.staging(n, p, lo, start0, lo, orig, (lo - 1, 1, 0)));
            assert forall|v: int| 0 <= v < n implies !#[trigger] scratch.is_active(v) by {
                assert(!old(scratch).is_active(v));
            }
        }
        #[cfg(verus_keep_ghost)]
        let ghost_n = ghost_of(self.order.len());
        #[cfg(verus_keep_ghost)]
        let ghost_p = positions_of(self);
        #[cfg(verus_keep_ghost)]
        let ghost_lo = ghost_of(interval.first);
        #[cfg(verus_keep_ghost)]
        let ghost_hi = ghost_of(interval.last);
        #[cfg(verus_keep_ghost)]
        let ghost_start = ghost_of(start);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(ghost_n@ == n && ghost_p@ == p && ghost_lo@ == lo && ghost_hi@ == hi && ghost_start@ == start0);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            // A finished vertex ranked in the interval is one of its shifts.
            assert forall|v: int| 0 <= v < n && #[trigger] scratch.is_done(v) && lo <= p[v] < lo + width
                implies scratch.fin@[v] >= scratch.base@ && scratch.fin@[v] - scratch.base@ < orig.len()
                && orig[scratch.fin@[v] - scratch.base@].vertex == v by {
                assert(old(scratch).is_done(v));
                if scratch.fin@[v] < scratch.base@ { assert(p[v] > hi); }
            }
            assert forall|v: int| IDENTITY && 0 <= v < n implies #[trigger] p[v] == v by {
                assert(self.order_view()[v] == v);
                assert(p[self.order_view()[v] as int] == v);
            }
            if IDENTITY && additions_in(g@, additions@) {
                assert forall|i: int| 0 <= i < orig.len() implies !scratch.is_done((#[trigger] orig[i]).destination as int) by {
                    let d = orig[i].destination as int;
                    assert(self.order_view()[d] == d);
                    assert(!old(scratch).is_done(self.order_view()[orig[i].destination as int] as int));
                }
            }
        }
        if IDENTITY && scratch.shifts.len() < width / 8 {
            scratch.stage_sparse_identity(interval.first, interval.first + width,
                #[cfg(verus_keep_ghost)] ghost_n, #[cfg(verus_keep_ghost)] ghost_p,
                #[cfg(verus_keep_ghost)] ghost_start, #[cfg(verus_keep_ghost)] saved,
                #[cfg(verus_keep_ghost)] trusted_of(g, additions))?;
        } else {
            let mut rank = interval.first;
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant
                    self.inv(), n == self.len(), p == self.positions_view(), n <= usize::MAX,
                    IDENTITY ==> forall|i: int| 0 <= i < n ==> #[trigger] self.order_view()[i] == i,
                    lo == interval.first, hi == interval.last, lo <= rank <= hi + 1, hi < n,
                    start == start0, saved@ == orig,
                    ghost_n@ == n, ghost_p@ == p, ghost_lo@ == lo, ghost_hi@ == hi, ghost_start@ == start0,
                    scratch.ready(), scratch.marks@.len() >= n, scratch.marks@ == old(scratch).marks@,
                    scratch.generation == old(scratch).generation,
                    scratch.dest@ == old(scratch).dest@, scratch.fin@ == old(scratch).fin@,
                    scratch.count@ == old(scratch).count@, scratch.base@ == old(scratch).base@, 0 <= scratch.base@,
                    scratch.walk@ == old(scratch).walk@, scratch.slot@ == old(scratch).slot@,
                    scratch.zone@ == old(scratch).zone@,
                    scratch.regions@ == old(scratch).regions@, scratch.backward@ == old(scratch).backward@,
                    scratch.replacement@.subrange(0, start0) == old(scratch).replacement@,
                    scratch.dest@.len() == n, scratch.fin@.len() == n,
                    forall|v: int| 0 <= v < n ==> !#[trigger] scratch.is_active(v),
                    scratch.region_shifts(n, p, lo, hi, orig),
                    scratch.staging(n, p, lo, start0, rank as int, orig, (rank - 1, 1, 0)),
                    forall|v: int| 0 <= v < n && !(lo <= p[v] <= hi)
                        ==> #[trigger] scratch.place@[v] == old(scratch).place@[v],
                    saved@ == orig, orig == old(scratch).shifts@,
                    additions_in(g@, additions@) ==> forall|i: int| 0 <= i < old(scratch).shifts@.len()
                        ==> !old(scratch).is_done(self.order_view()[(#[trigger] old(scratch).shifts@[i]).destination as int] as int),
                decreases hi + 1 - rank,
            ))]
            while rank <= interval.last {
                let vertex = if IDENTITY { rank } else { self.order[rank] };
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(self.order_view()[rank as int] == vertex);
                    assert(p[vertex as int] == rank);
                }
                let moved = scratch.seen(vertex);
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost before = *scratch; }
                if !moved {
                    scratch.stage_vertex(vertex);
                }
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(!moved ==> !before.is_done(vertex as int));
                    scratch.stage_step(&before, n, p, lo, start0, rank as int, orig, vertex, moved);
                }
                if moved && scratch.shifts.len() > 0 && scratch.shifts[scratch.shifts.len() - 1].destination == rank {
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        // A moved tail with a pending group: the additions were not all edges.
                        let m = scratch.shifts@.len() - 1;
                        assert(scratch.shifts@[m] == orig[m]);
                        assert(old(scratch).shifts@[m] == orig[m]);
                        assert(self.order_view()[rank as int] == vertex);
                        if additions_in(g@, additions@) {
                            assert(!old(scratch).is_done(self.order_view()[orig[m].destination as int] as int));
                        }
                    }
                    return Err(RepairError::OrderViolation {
                        from: vertex,
                        to: scratch.shifts[scratch.shifts.len() - 1].vertex,
                    });
                }
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost staged = *scratch; }
                scratch.pop_group(rank,
                    #[cfg(verus_keep_ghost)] ghost_n, #[cfg(verus_keep_ghost)] ghost_p,
                    #[cfg(verus_keep_ghost)] ghost_lo, #[cfg(verus_keep_ghost)] ghost_hi,
                    #[cfg(verus_keep_ghost)] ghost_start, #[cfg(verus_keep_ghost)] saved);
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert forall|w: int| 0 <= w < n && p[w] == rank implies w == vertex as int by {
                        assert(self.order_view()[p[w] as int] == w);
                    }
                    assert forall|i: int, j: int| 0 <= i < j < orig.len()
                        implies #[trigger] orig[i].destination >= #[trigger] orig[j].destination by {}
                    scratch.pop_step(&staged, &before, old(scratch).place@, n, p, lo, hi, start0, rank as int, orig, vertex, moved);
                }
                rank += 1;
            }
            #[cfg(verus_keep_ghost)]
            proof! { assert(rank == interval.last + 1); }
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(scratch.staging(n, p, lo, start0, hi + 1, orig, (hi, 1, 0)));
            // Every destination lies in the span, so every shift was staged.
            if scratch.shifts@.len() > 0 {
                assert(orig[0].destination >= hi + 1);
                let v = orig[0].vertex as int;
                assert(scratch.region_shifts(n, p, lo, hi, orig));
            }
        }
        if scratch.shifts.len() > 0 {
            let shift = scratch.shifts[scratch.shifts.len() - 1];
            return Err(RepairError::OrderViolation {
                from: self.order[shift.destination],
                to: shift.vertex,
            });
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost staged = *scratch; }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(staged.staging(n, p, lo, start0, hi + 1, orig, (hi, 1, 0)));
            staged.region_closes(&entry, self.order_view(), n, p, g@, lo, hi, cur@, start0, orig);
            assert(staged.replacement@.subrange(0, start0) == old(scratch).replacement@);
        }
        push(&mut scratch.regions, Region { interval, replacement_start: start })?;
        stats.regions = stats.regions.saturating_add(1);
        stats.interval_vertices = stats.interval_vertices.saturating_add(width);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(scratch.replacement@ == staged.replacement@ && scratch.place@ == staged.place@
                && scratch.marks@ == staged.marks@ && scratch.shifts@ == staged.shifts@
                && scratch.dest@ == staged.dest@ && scratch.fin@ == staged.fin@ && scratch.base@ == staged.base@
                && scratch.generation == staged.generation);
            let r = scratch.replacement@;
            assert forall|i: int, j: int| start0 <= i < j < r.len()
                implies key_lt(scratch.key(p, #[trigger] r[i] as int), scratch.key(p, #[trigger] r[j] as int)) by {
                assert(key_lt(staged.key(p, r[i] as int), staged.key(p, r[j] as int)));
            }
            assert forall|i: int| start0 <= i < r.len() implies {
                let v = #[trigger] r[i] as int;
                &&& v < self.len() && scratch.place@[v] == i
                &&& interval.first <= self.positions_view()[v] <= interval.last
            } by {}
        }
        Ok(())
    }

    /// Record the backward additions as old-rank intervals `[head, tail]`.
    /// Fails on an endpoint outside the graph or a loop.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires
            self.inv(),
            IDENTITY ==> forall|i: int| 0 <= i < self.len() ==> #[trigger] self.order_view()[i] == i,
            old(scratch).backward@.len() == 0, g@.len() == self.len(),
        ensures
            *final(scratch) == (RepairScratch { backward: final(scratch).backward, ..*old(scratch) }),
            result is Err ==> explains(result->Err_0, g@, self.positions_view(), additions@)
                && !(result->Err_0 is OrderViolation) && !(result->Err_0 is WrongVertexCount),
            result is Ok ==> {
                let backward = final(scratch).backward@;
                let p = self.positions_view();
                &&& backward.len() <= additions@.len()
                &&& forall|j: int| 0 <= j < backward.len()
                    ==> (#[trigger] backward[j]).first < backward[j].last && (backward[j].last as int) < self.len()
                &&& result->Ok_0 ==> forall|i: int, j: int| 0 <= i < j < backward.len()
                    ==> (#[trigger] backward[i]).last <= (#[trigger] backward[j]).last
                &&& forall|i: int| 0 <= i < additions@.len() ==> {
                    let (a, b) = #[trigger] additions@[i];
                    &&& (a as int) < self.len() && (b as int) < self.len() && p[a as int] != p[b as int]
                    &&& p[b as int] < p[a as int] ==> backward.contains(Interval { first: p[b as int], last: p[a as int] })
                }
                &&& forall|j: int| 0 <= j < backward.len() ==> from_addition(additions@, self.order_view(), #[trigger] backward[j])
            },
    ))]
    fn collect_backward<const IDENTITY: bool>(
        &self,
        additions: &[(usize, usize)],
        scratch: &mut RepairScratch,
        #[cfg(verus_keep_ghost)] g: Ghost<Seq<Seq<usize>>>,
    ) -> Result<bool, RepairError> {
        let mut ascending = true;
        let mut index = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                self.inv(), index <= additions@.len(), g@.len() == self.len(),
                IDENTITY ==> forall|i: int| 0 <= i < self.len() ==> #[trigger] self.order_view()[i] == i,
                *scratch == (RepairScratch { backward: scratch.backward, ..*old(scratch) }),
                scratch.backward@.len() <= index,
                forall|j: int| 0 <= j < scratch.backward@.len()
                    ==> (#[trigger] scratch.backward@[j]).first < scratch.backward@[j].last
                        && (scratch.backward@[j].last as int) < self.len(),
                ascending ==> forall|i: int, j: int| 0 <= i < j < scratch.backward@.len()
                    ==> (#[trigger] scratch.backward@[i]).last <= (#[trigger] scratch.backward@[j]).last,
                forall|i: int| 0 <= i < index ==> {
                    let (a, b) = #[trigger] additions@[i];
                    let p = self.positions_view();
                    &&& (a as int) < self.len() && (b as int) < self.len() && p[a as int] != p[b as int]
                    &&& p[b as int] < p[a as int]
                        ==> scratch.backward@.contains(Interval { first: p[b as int], last: p[a as int] })
                },
                forall|j: int| 0 <= j < scratch.backward@.len() ==> from_addition(additions@, self.order_view(), #[trigger] scratch.backward@[j]),
            decreases additions@.len() - index,
        ))]
        while index < additions.len() {
            let (from, to) = additions[index];
            #[cfg(verus_keep_ghost)]
            proof! {
                // An endpoint outside the graph cannot be an edge of a closed graph.
                assert(additions@[index as int] == (from, to));
                if !(from < self.order@.len()) || !(to < self.order@.len()) {
                    if additions_in(g@, additions@) {
                        assert(crate::pearce_kelly::edge(g@, additions@[index as int].0 as int, additions@[index as int].1 as int));
                        assert(from < self.order@.len());
                        let k = choose|k: int| 0 <= k < g@[from as int].len() && #[trigger] g@[from as int][k] as int == to;
                        assert(!crate::pearce_kelly::closed(g@)) by {
                            assert(g@[from as int][k] as int == to && to >= g@.len());
                        }
                    }
                }
            }
            let last = self.old_position::<IDENTITY>(from)?;
            let first = self.old_position::<IDENTITY>(to)?;
            if last == first {
                #[cfg(verus_keep_ghost)]
                proof! {
                    // Equal ranks name one vertex: the addition is a loop.
                    let o = self.order_view();
                    assert(o[last as int] == from && o[first as int] == to);
                    if additions_in(g@, additions@) {
                        assert(crate::pearce_kelly::edge(g@, additions@[index as int].0 as int, additions@[index as int].1 as int));
                        let path = seq![from as int, from as int];
                        assert(crate::pearce_kelly::is_path(g@, path, path[0], path[0]));
                    }
                }
                return Err(RepairError::Cycle);
            }
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = scratch.backward@; }
            if first < last {
                let count = scratch.backward.len();
                ascending = ascending && (count == 0 || scratch.backward[count - 1].last <= last);
                push(&mut scratch.backward, Interval { first, last })?;
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                let p = self.positions_view();
                assert(p[from as int] < self.len());
                assert forall|i: int| 0 <= i < index + 1 implies {
                    let (a, b) = #[trigger] additions@[i];
                    &&& (a as int) < self.len() && (b as int) < self.len() && p[a as int] != p[b as int]
                    &&& p[b as int] < p[a as int]
                        ==> scratch.backward@.contains(Interval { first: p[b as int], last: p[a as int] })
                } by {
                    if i < index && first < last {
                        let (a, b) = additions@[i];
                        if p[b as int] < p[a as int] {
                            let j = choose|j: int| 0 <= j < before.len() && before[j] == Interval { first: p[b as int], last: p[a as int] };
                            assert(scratch.backward@[j] == before[j]);
                        }
                    }
                    if i == index && first < last {
                        assert(scratch.backward@[before.len() as int] == Interval { first, last });
                    }
                }
                if first < last {
                    let o = self.order_view();
                    assert(o[last as int] == from && o[first as int] == to);
                    assert forall|j: int| 0 <= j < scratch.backward@.len() implies from_addition(additions@, o, #[trigger] scratch.backward@[j]) by {
                        if j < before.len() {
                            assert(scratch.backward@[j] == before[j]);
                        } else {
                            assert(additions@[index as int] == (o[scratch.backward@[j].last as int], o[scratch.backward@[j].first as int]));
                        }
                    }
                    assert forall|i: int, j: int| 0 <= i < j < scratch.backward@.len() && ascending
                        implies (#[trigger] scratch.backward@[i]).last <= (#[trigger] scratch.backward@[j]).last by {
                        if j < before.len() {
                        } else {
                            assert(scratch.backward@[i] == before[i]);
                            if i < before.len() - 1 {
                                assert(before[i].last <= before[before.len() - 1].last);
                            }
                        }
                    }
                }
            }
            index += 1;
        }
        Ok(ascending)
    }

    /// Order the backward intervals by tail rank, keeping the same intervals.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires
            ascending ==> forall|i: int, j: int| 0 <= i < j < old(scratch).backward@.len()
                ==> (#[trigger] old(scratch).backward@[i]).last <= (#[trigger] old(scratch).backward@[j]).last,
        ensures
            *final(scratch) == (RepairScratch { backward: final(scratch).backward, ..*old(scratch) }),
            final(scratch).backward@.len() == old(scratch).backward@.len(),
            forall|x: Interval| #[trigger] final(scratch).backward@.contains(x) <==> old(scratch).backward@.contains(x),
            forall|i: int, j: int| 0 <= i < j < final(scratch).backward@.len()
                ==> (#[trigger] final(scratch).backward@[i]).last <= (#[trigger] final(scratch).backward@[j]).last,
    ))]
    fn sort_backward(scratch: &mut RepairScratch, ascending: bool) {
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost origin = scratch.backward@;
            let ghost mut f = identity(origin.len() as int);
            let ghost mut g = identity(origin.len() as int);
        }
        #[cfg(verus_keep_ghost)]
        proof! { permutes_refl(origin, 0, origin.len() as int); }
        let count = scratch.backward.len();
        if ascending {
            // Graph capture emits adjacent groups in increasing old tail rank
            // on the initial identity order. Sort only the heads in each group.
            let mut start = 0;
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant
                    start <= count, count == origin.len(), scratch.backward@.len() == count,
                    *scratch == (RepairScratch { backward: scratch.backward, ..*old(scratch) }),
                    permutes(scratch.backward@, origin, 0, count as int, f, g),
                    forall|i: int, j: int| 0 <= i < j < count
                        ==> (#[trigger] scratch.backward@[i]).last <= (#[trigger] scratch.backward@[j]).last,
                decreases count - start,
            ))]
            while start < count {
                let tail = scratch.backward[start].last;
                let mut end = start + 1;
                #[cfg_attr(verus_keep_ghost, verus_spec(
                    invariant
                        start < end <= count, scratch.backward@.len() == count,
                        forall|i: int| start <= i < end ==> (#[trigger] scratch.backward@[i]).last == tail,
                    decreases count - end,
                ))]
                while end < count && scratch.backward[end].last == tail {
                    end += 1;
                }
                if end - start > 1 {
                    #[cfg(verus_keep_ghost)]
                    proof_decl! { let ghost before = scratch.backward@; }
                    sort_intervals(&mut scratch.backward, start, end);
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        let (f1, g1) = choose|f1: Seq<int>, g1: Seq<int>| #[trigger] permutes(scratch.backward@, before, start as int, end as int, f1, g1);
                        permutes_embed(scratch.backward@, before, start as int, end as int, f1, g1);
                        let f2 = Seq::new(count as nat, |i: int| if start <= i < end { f1[i] } else { i });
                        let g2 = Seq::new(count as nat, |j: int| if start <= j < end { g1[j] } else { j });
                        permutes_trans(scratch.backward@, before, origin, 0, count as int, f2, g2, f, g);
                        // The group keeps its tail, so tails stay nondecreasing.
                        assert forall|i: int| start <= i < end implies (#[trigger] scratch.backward@[i]).last == tail by {
                            assert(scratch.backward@[i] == before[f1[i]]);
                        }
                        assert forall|i: int, j: int| 0 <= i < j < count
                            implies (#[trigger] scratch.backward@[i]).last <= (#[trigger] scratch.backward@[j]).last by {
                            if i < start && start <= j < end { assert(before[i].last <= before[start as int].last); }
                            if start <= i < end && j >= end { assert(before[start as int].last <= before[j].last); }
                            if !(start <= i < end) && !(start <= j < end) { assert(before[i].last <= before[j].last); }
                            if !(start <= i < end) { assert(scratch.backward@[i] == before[i]); }
                            if !(start <= j < end) { assert(scratch.backward@[j] == before[j]); }
                        }
                        f = Seq::new(count as nat, |i: int| if 0 <= i < count { f[f2[i]] } else { i });
                        g = Seq::new(count as nat, |j: int| if 0 <= j < count { g2[g[j]] } else { j });
                    }
                }
                start = end;
            }
        } else {
            sort_intervals(&mut scratch.backward, 0, count);
            #[cfg(verus_keep_ghost)]
            proof! {
                let (f1, g1) = choose|f1: Seq<int>, g1: Seq<int>| #[trigger] permutes(scratch.backward@, origin, 0, count as int, f1, g1);
                f = f1;
                g = g1;
                assert forall|i: int, j: int| 0 <= i < j < count
                    implies (#[trigger] scratch.backward@[i]).last <= (#[trigger] scratch.backward@[j]).last by {
                    assert(!scratch.backward@[j].lt(scratch.backward@[i]));
                }
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            let b = scratch.backward@;
            assert forall|x: Interval| #[trigger] b.contains(x) <==> origin.contains(x) by {
                if b.contains(x) {
                    let i = choose|i: int| 0 <= i < b.len() && b[i] == x;
                    assert(origin[f[i]] == x);
                }
                if origin.contains(x) {
                    let j = choose|j: int| 0 <= j < origin.len() && origin[j] == x;
                    assert(b[g[j]] == x);
                }
            }
        }
    }

    /// Repair every region, from the highest tail rank down. Each region's
    /// bounded searches move the heads of its backward intervals, then its
    /// span is staged.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires
            self.inv(), self.len() <= usize::MAX, outgoing.graph().len() == self.len(),
            IDENTITY ==> forall|i: int| 0 <= i < self.len() ==> #[trigger] self.order_view()[i] == i,
            forall|j: int| 0 <= j < old(scratch).backward@.len()
                ==> (#[trigger] old(scratch).backward@[j]).first < old(scratch).backward@[j].last
                    && (old(scratch).backward@[j].last as int) < self.len(),
            forall|i: int, j: int| 0 <= i < j < old(scratch).backward@.len()
                ==> (#[trigger] old(scratch).backward@[i]).last <= (#[trigger] old(scratch).backward@[j]).last,
            old(scratch).ready(), old(scratch).marks@.len() >= self.len(),
            forall|v: int| 0 <= v < old(scratch).marks@.len() ==> !#[trigger] old(scratch).is_seen(v),
            old(scratch).dest@.len() == self.len() && old(scratch).fin@.len() == self.len(),
            old(scratch).slot@.len() == self.len() && old(scratch).place@.len() == self.len(),
            old(scratch).zone@.len() == self.len(),
            old(scratch).count@ == 0 && old(scratch).base@ == 0,
            old(scratch).regions@.len() == 0 && old(scratch).replacement@.len() == 0,
            old(scratch).walk@.len() == 0 && old(scratch).shifts@.len() == 0,
            // Every interval comes from an addition, and every backward addition has its interval.
            forall|j: int| 0 <= j < old(scratch).backward@.len() ==> from_addition(additions@, self.order_view(), #[trigger] old(scratch).backward@[j]),
            forall|i: int| 0 <= i < additions@.len() ==> {
                let (a, b) = #[trigger] additions@[i];
                let p = self.positions_view();
                &&& (a as int) < self.len() && (b as int) < self.len()
                &&& p[b as int] < p[a as int] ==> old(scratch).backward@.contains(Interval { first: p[b as int], last: p[a as int] })
            },
        ensures
            final(scratch).ready(), final(scratch).marks@.len() == old(scratch).marks@.len(),
            final(scratch).backward@ == old(scratch).backward@,
            result is Err ==> explains(result->Err_0, outgoing.graph(), self.positions_view(), additions@)
                && !(result->Err_0 is WrongVertexCount),
            result is Ok ==> {
                let n = self.len();
                let p = self.positions_view();
                &&& final(scratch).regions_ok(n, p) && final(scratch).moved_ok(n, p)
                &&& final(scratch).edges_ok(n, p, outgoing.graph())
                &&& forall|j: int| 0 <= j < final(scratch).backward@.len() ==> {
                    let h = self.order_view()[(#[trigger] final(scratch).backward@[j]).first as int] as int;
                    &&& final(scratch).is_done(h) && final(scratch).dest@[h] >= final(scratch).backward@[j].last
                }
            },
    ))]
    #[cfg_attr(verus_keep_ghost, verifier::rlimit(80))]
    #[cfg_attr(verus_keep_ghost, verifier::spinoff_prover)]
    fn repair_regions<const IDENTITY: bool>(
        &self,
        outgoing: &(impl Adjacency + ?Sized),
        scratch: &mut RepairScratch,
        stats: &mut RepairStats,
        #[cfg(verus_keep_ghost)] additions: Ghost<Seq<(usize, usize)>>,
    ) -> Result<(), RepairError> {
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost n = self.len();
            let ghost p = self.positions_view();
            let ghost g = outgoing.graph();
            let ghost backward = scratch.backward@;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(scratch.between(n, p, g, n)) by {
                assert forall|v: int| 0 <= v < n implies !#[trigger] scratch.is_active(v) by {
                    assert(!scratch.is_seen(v));
                }
                assert forall|v: int| 0 <= v < n implies !#[trigger] scratch.is_done(v) by {
                    assert(!scratch.is_seen(v));
                }
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|j: int| 0 <= j < backward.len() implies from_addition(additions@, self.order_view(), #[trigger] backward[j]) by {
                assert(backward[j] == old(scratch).backward@[j]);
            }
        }
        // Visit decreasing old tail rank and increasing head rank on ties.
        // No region publishes before every bounded search has succeeded.
        let mut end = scratch.backward.len();
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                self.inv(), n == self.len(), p == self.positions_view(), g == outgoing.graph(), n <= usize::MAX,
                IDENTITY ==> forall|i: int| 0 <= i < n ==> #[trigger] self.order_view()[i] == i,
                scratch.backward@ == backward, end <= backward.len(), backward == old(scratch).backward@,
                forall|j: int| 0 <= j < backward.len()
                    ==> (#[trigger] backward[j]).first < backward[j].last && (backward[j].last as int) < n,
                forall|i: int, j: int| 0 <= i < j < backward.len()
                    ==> (#[trigger] backward[i]).last <= (#[trigger] backward[j]).last,
                scratch.marks@.len() == old(scratch).marks@.len(),
                scratch.place@.len() == n && scratch.zone@.len() == n,
                scratch.between(n, p, g,
                    if scratch.regions@.len() == 0 { n } else { scratch.regions@.last().interval.first as int }),
                end > 0 && scratch.regions@.len() > 0
                    ==> backward[end - 1].last < scratch.regions@.last().interval.first,
                forall|j: int| end <= j < backward.len() ==> {
                    let h = self.order_view()[(#[trigger] backward[j]).first as int] as int;
                    &&& scratch.is_done(h) && scratch.dest@[h] >= backward[j].last
                },
                forall|j: int| end <= j < backward.len() ==> (#[trigger] backward[j]).first as int
                    >= if scratch.regions@.len() == 0 { n } else { scratch.regions@.last().interval.first as int },
                forall|j: int| 0 <= j < backward.len() ==> from_addition(additions@, self.order_view(), #[trigger] backward[j]),
                forall|i: int| 0 <= i < additions@.len() ==> {
                    let (a, b) = #[trigger] additions@[i];
                    &&& (a as int) < n && (b as int) < n
                    &&& p[b as int] < p[a as int] ==> backward.contains(Interval { first: p[b as int], last: p[a as int] })
                },
            decreases end,
        ))]
        while end > 0 {
            #[cfg(verus_keep_ghost)]
            proof_decl! {
                let ghost head = *scratch;
                let ghost floor = if scratch.regions@.len() == 0 { n } else { scratch.regions@.last().interval.first as int };
                let ghost zone = scratch.regions@.len() as int;
            }
            let mut start = end - 1;
            let mut interval = scratch.backward[start];
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant
                    start < end <= backward.len(), scratch.backward@ == backward,
                    interval.last == backward[end - 1].last, interval.first <= backward[end - 1].first,
                    forall|j: int| start <= j < end ==> interval.first <= (#[trigger] backward[j]).first,
                ensures
                    start == 0 || backward[start - 1].last < interval.first,
                decreases start,
            ))]
            while start > 0 {
                let next = scratch.backward[start - 1];
                if next.last < interval.first {
                    break;
                }
                if next.first < interval.first {
                    interval.first = next.first;
                }
                start -= 1;
            }
            #[cfg(verus_keep_ghost)]
            proof_decl! {
                let ghost lo = interval.first as int;
                let ghost hi = interval.last as int;
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(lo < hi < n && hi < floor);
                assert(start == 0 || backward[start - 1].last < lo);
                // A backward addition with its tail in this region has its head in it.
                assert forall|i: int| 0 <= i < additions@.len() implies {
                    let (a, b) = #[trigger] additions@[i];
                    (a as int) < n && (b as int) < n && p[b as int] < p[a as int] && lo <= p[a as int] <= hi
                        ==> lo <= p[b as int]
                } by {
                    let (a, b) = additions@[i];
                    if (a as int) < n && (b as int) < n && p[b as int] < p[a as int] && lo <= p[a as int] <= hi {
                        let x = Interval { first: p[b as int], last: p[a as int] };
                        assert(backward.contains(x));
                        let j = choose|j: int| 0 <= j < backward.len() && backward[j] == x;
                        if j < start {
                            assert(backward[j].last <= backward[start - 1].last);
                        } else if j >= end {
                            assert(backward[j].first >= floor);
                        }
                    }
                }
                assert(scratch.search(n, p, g, lo, hi, hi)) by {
                    assert forall|x: int, k: int| 0 <= x < n && #[trigger] scratch.is_done(x) && 0 <= k < g[x].len() implies {
                        let y = #[trigger] g[x][k] as int;
                        &&& y < n
                        &&& (scratch.is_done(y) && (scratch.dest@[y] > scratch.dest@[x]
                                || (scratch.dest@[y] == scratch.dest@[x] && scratch.fin@[y] < scratch.fin@[x])))
                            || (!scratch.is_seen(y) && p[y] as int > scratch.dest@[x])
                    } by {
                        let y = g[x][k] as int;
                        assert(!scratch.is_active(y) || y >= n);
                    }
                }
            }
            let mut index = end;
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant
                    self.inv(), n == self.len(), p == self.positions_view(), g == outgoing.graph(), n <= usize::MAX,
                    IDENTITY ==> forall|i: int| 0 <= i < n ==> #[trigger] self.order_view()[i] == i,
                    scratch.backward@ == backward, start <= index <= end, end <= backward.len(),
                    backward == old(scratch).backward@, zone == head.regions@.len(),
                    forall|j: int| 0 <= j < backward.len()
                        ==> (#[trigger] backward[j]).first < backward[j].last && (backward[j].last as int) < n,
                    forall|i: int, j: int| 0 <= i < j < backward.len()
                        ==> (#[trigger] backward[i]).last <= (#[trigger] backward[j]).last,
                    lo == interval.first, hi == interval.last, hi == backward[end - 1].last,
                    forall|j: int| start <= j < end ==> interval.first <= (#[trigger] backward[j]).first,
                    scratch.search(n, p, g, lo, hi, if index == end { hi } else { backward[index as int].last as int }),
                    scratch.idle(n),
                    scratch.marks@.len() == old(scratch).marks@.len(),
                    scratch.place@ == head.place@, scratch.regions@ == head.regions@,
                    scratch.replacement@ == head.replacement@,
                    scratch.zone@.len() == n, scratch.base@ == head.base@,
                    scratch.extends(&head, n),
                    forall|v: int| 0 <= v < n && #[trigger] scratch.is_done(v)
                        && scratch.fin@[v] >= scratch.base@ ==> scratch.zone@[v] == zone,
                    forall|v: int| 0 <= v < n && #[trigger] scratch.is_done(v) && !head.is_done(v)
                        ==> scratch.fin@[v] >= head.count@ && scratch.zone@[v] == zone,
                    head.count@ == head.base@,
                    additions_in(g, additions@) ==> forall|i: int| 0 <= i < scratch.shifts@.len()
                        ==> !scratch.is_done(self.order_view()[(#[trigger] scratch.shifts@[i]).destination as int] as int),
                    forall|i: int| 0 <= i < scratch.shifts@.len() ==> ((#[trigger] scratch.shifts@[i]).destination as int) < n,
                    forall|i: int| 0 <= i < additions@.len() ==> {
                        let (a, b) = #[trigger] additions@[i];
                        (a as int) < n && (b as int) < n && p[b as int] < p[a as int] && lo <= p[a as int] <= hi
                            ==> lo <= p[b as int]
                    },
                    forall|j: int| 0 <= j < backward.len() ==> from_addition(additions@, self.order_view(), #[trigger] backward[j]),
                    forall|j: int| index <= j < backward.len() ==> {
                        let h = self.order_view()[(#[trigger] backward[j]).first as int] as int;
                        &&& scratch.is_done(h) && scratch.dest@[h] >= backward[j].last
                    },
                decreases index,
            ))]
            while index > start {
                index -= 1;
                let edge = scratch.backward[index];
                #[cfg(verus_keep_ghost)]
                proof! {
                    let c = if index + 1 == end { hi } else { backward[index + 1].last as int };
                    assert(edge.last <= c);
                    scratch.search_lower(n, p, g, lo, hi, c, edge.last as int);
                    if additions_in(g, additions@) {
                        let i = choose|i: int| 0 <= i < additions@.len()
                            && #[trigger] additions@[i] == (self.order_view()[edge.last as int], self.order_view()[edge.first as int]);
                        assert(crate::pearce_kelly::edge(g, additions@[i].0 as int, additions@[i].1 as int));
                    }
                }
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost before = *scratch; }
                self.discover::<IDENTITY>(outgoing, interval.first, edge, scratch, stats,
                    #[cfg(verus_keep_ghost)] ghost_of(interval.last),
                    #[cfg(verus_keep_ghost)] ghost_of(scratch.regions.len()),
                    #[cfg(verus_keep_ghost)] additions)?;
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert forall|v: int| 0 <= v < n && #[trigger] head.is_done(v) implies {
                        &&& scratch.is_done(v) && scratch.dest@[v] == head.dest@[v] && scratch.fin@[v] == head.fin@[v]
                        &&& scratch.zone@[v] == head.zone@[v]
                    } by {
                        assert(before.is_done(v));
                    }
                    assert forall|v: int| 0 <= v < n && #[trigger] scratch.is_done(v) && !head.is_done(v)
                        implies scratch.fin@[v] >= head.count@ && scratch.zone@[v] == zone by {
                        if before.is_done(v) { } else { assert(scratch.fin@[v] >= before.count@); }
                    }
                    assert forall|j: int| index <= j < backward.len() implies {
                        let h = self.order_view()[(#[trigger] backward[j]).first as int] as int;
                        &&& scratch.is_done(h) && scratch.dest@[h] >= backward[j].last
                    } by {
                        if j > index {
                            let h = self.order_view()[backward[j].first as int] as int;
                            assert(before.is_done(h));
                        }
                    }
                }
            }
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost searched = *scratch; }
            self.stage_region::<IDENTITY>(interval, scratch, stats,
                #[cfg(verus_keep_ghost)] graph_of(outgoing), #[cfg(verus_keep_ghost)] ghost_of(scratch.backward[start].last),
                #[cfg(verus_keep_ghost)] additions)?;
            #[cfg(verus_keep_ghost)]
            {
                scratch.base = scratch.count;
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                scratch.close_region(&head, &searched, n, p, g, floor, interval, backward[start as int].last as int);
                assert forall|j: int| start <= j < backward.len() implies (#[trigger] backward[j]).first as int >= lo by {
                    if j >= end { assert(backward[j].first >= floor); }
                }
                assert forall|j: int| start <= j < backward.len() implies {
                    let h = self.order_view()[(#[trigger] backward[j]).first as int] as int;
                    &&& scratch.is_done(h) && scratch.dest@[h] >= backward[j].last
                } by {
                    let h = self.order_view()[backward[j].first as int] as int;
                    assert(searched.is_done(h));
                }
            }
            end = start;
        }
        Ok(())
    }

    /// Extend the old permutation with isolated slots before applying a batch.
    /// A rejected batch restores both maps to their pre-edit lengths.
    ///
    /// Verified: when every edge of the post-edit graph that does not rise in
    /// the extended old order is reported in `additions`, an accepted repair
    /// leaves a topological order of the graph. Any error leaves both maps
    /// unchanged.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires old(self).inv(), old(scratch).ready(),
        ensures
            final(scratch).ready(),
            result is Err ==> final(self).order_view() == old(self).order_view()
                && final(self).positions_view() == old(self).positions_view(),
            result is Err ==> {
                let g = outgoing.graph();
                let extended = old(self).positions_view()
                    + Seq::new((g.len() - old(self).len()) as nat, |i: int| (old(self).len() + i) as usize);
                ||| result->Err_0 is WrongVertexCount && g.len() < old(self).len()
                ||| result->Err_0 is Allocation
                ||| g.len() >= old(self).len() && explains(result->Err_0, g, extended, additions@)
            },
            result is Ok ==> {
                let g = outgoing.graph();
                let extended = old(self).positions_view()
                    + Seq::new((g.len() - old(self).len()) as nat, |i: int| (old(self).len() + i) as usize);
                &&& final(self).inv() && final(self).len() == g.len()
                &&& repair_premise(g, extended, additions@) ==> respects(g, final(self).positions_view())
            },
    ))]
    pub fn repair_with_appended(
        &mut self,
        outgoing: &(impl Adjacency + ?Sized),
        additions: &[(usize, usize)],
        scratch: &mut RepairScratch,
    ) -> Result<RepairStats, RepairError> {
        let before = self.order.len();
        let total = outgoing.vertex_count();
        if total < before {
            return Err(RepairError::WrongVertexCount { expected: before, actual: total });
        }
        let added = total - before;
        if self.order.try_reserve(added).is_err() || self.positions.try_reserve(added).is_err() {
            return Err(RepairError::Allocation);
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost order0 = self.order@;
            let ghost positions0 = self.positions@;
        }
        let mut vertex = before;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                before <= vertex <= total, order0.len() == before, positions0.len() == before,
                inverse(order0, positions0),
                self.order@ == order0 + Seq::new((vertex - before) as nat, |i: int| (before + i) as usize),
                self.positions@ == positions0 + Seq::new((vertex - before) as nat, |i: int| (before + i) as usize),
            decreases total - vertex,
        ))]
        while vertex < total {
            self.order.push(vertex);
            self.positions.push(vertex);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(self.order@ =~= order0 + Seq::new((vertex + 1 - before) as nat, |i: int| (before + i) as usize));
                assert(self.positions@ =~= positions0 + Seq::new((vertex + 1 - before) as nat, |i: int| (before + i) as usize));
            }
            vertex += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            let o = self.order@;
            let q = self.positions@;
            assert forall|i: int| 0 <= i < o.len() implies (#[trigger] o[i] as int) < o.len() && q[o[i] as int] == i by {
                if i < before { assert(o[i] == order0[i]); assert(q[o[i] as int] == positions0[order0[i] as int]); }
            }
            assert forall|v: int| 0 <= v < q.len() implies (#[trigger] q[v] as int) < q.len() && o[q[v] as int] == v by {
                if v < before { assert(q[v] == positions0[v]); assert(o[q[v] as int] == order0[positions0[v] as int]); }
            }
            assert(self.inv());
            assert(before == 0 ==> forall|i: int| 0 <= i < self.len() ==> #[trigger] self.order_view()[i] == i);
        }
        let result = if before == 0 {
            self.repair_graph::<true>(outgoing, additions, scratch)
        } else {
            self.repair_graph::<false>(outgoing, additions, scratch)
        };
        if result.is_err() {
            self.order.truncate(before);
            self.positions.truncate(before);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(self.order@ =~= order0);
                assert(self.positions@ =~= positions0);
            }
        }
        result
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires
            old(self).inv(), old(self).len() <= usize::MAX, old(scratch).ready(),
            IDENTITY ==> forall|i: int| 0 <= i < old(self).len() ==> #[trigger] old(self).order_view()[i] == i,
        ensures
            final(scratch).ready(),
            result is Err ==> final(self).order_view() == old(self).order_view()
                && final(self).positions_view() == old(self).positions_view()
                && explains(result->Err_0, outgoing.graph(), old(self).positions_view(), additions@),
            result is Ok ==> {
                let g = outgoing.graph();
                &&& final(self).inv() && final(self).len() == old(self).len()
                &&& repair_premise(g, old(self).positions_view(), additions@) ==> respects(g, final(self).positions_view())
            },
    ))]
    fn repair_graph<const IDENTITY: bool>(
        &mut self,
        outgoing: &(impl Adjacency + ?Sized),
        additions: &[(usize, usize)],
        scratch: &mut RepairScratch,
    ) -> Result<RepairStats, RepairError> {
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost n = self.len();
            let ghost order0 = self.order_view();
            let ghost p = self.positions_view();
            let ghost g = outgoing.graph();
        }
        self.check_vertex_count(outgoing.vertex_count())?;
        scratch.clear_batch();
        let ascending = self.collect_backward::<IDENTITY>(additions, scratch, #[cfg(verus_keep_ghost)] graph_of(outgoing))?;
        let mut stats = RepairStats {
            backward_edges: scratch.backward.len(),
            regions: 0,
            interval_vertices: 0,
            discovered_vertices: 0,
            examined_edges: 0,
        };
        if scratch.backward.len() == 0 {
            #[cfg(verus_keep_ghost)]
            proof! {
                // Without backward additions, the old order already respects every edge.
                if repair_premise(g, p, additions@) {
                    assert forall|u: int, k: int| 0 <= u < g.len() && 0 <= k < g[u].len() implies {
                        &&& (#[trigger] g[u][k] as int) < p.len()
                        &&& p[u] < p[g[u][k] as int]
                    } by {
                        let w = g[u][k];
                        if !(p[u] < p[w as int]) {
                            let i = choose|i: int| 0 <= i < additions@.len() && additions@[i] == (u as usize, w);
                            assert(additions@[i] == (u as usize, w));
                            assert(!scratch.backward@.contains(Interval { first: p[w as int], last: p[u] }));
                        }
                    }
                }
            }
            return Ok(stats);
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost collected = scratch.backward@; }
        scratch.begin_search(self.order.len())?;
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost searching = *scratch; }
        Self::sort_backward(scratch, ascending);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|v: int| 0 <= v < scratch.marks@.len() implies !#[trigger] scratch.is_seen(v) by {
                assert(!searching.is_seen(v));
            }
            assert forall|j: int| 0 <= j < scratch.backward@.len() implies
                (#[trigger] scratch.backward@[j]).first < scratch.backward@[j].last
                    && (scratch.backward@[j].last as int) < n by {
                let x = scratch.backward@[j];
                assert(scratch.backward@.contains(x));
                let i = choose|i: int| 0 <= i < collected.len() && collected[i] == x;
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            let o = self.order_view();
            assert forall|j: int| 0 <= j < scratch.backward@.len() implies from_addition(additions@, o, #[trigger] scratch.backward@[j]) by {
                let x = scratch.backward@[j];
                assert(scratch.backward@.contains(x));
                let k = choose|k: int| 0 <= k < collected.len() && collected[k] == x;
                assert(collected[k] == x);
            }
            assert forall|i: int| 0 <= i < additions@.len() implies {
                let (a, b) = #[trigger] additions@[i];
                &&& (a as int) < n && (b as int) < n
                &&& p[b as int] < p[a as int] ==> scratch.backward@.contains(Interval { first: p[b as int], last: p[a as int] })
            } by {
                let (a, b) = additions@[i];
                if p[b as int] < p[a as int] {
                    assert(collected.contains(Interval { first: p[b as int], last: p[a as int] }));
                }
            }
        }
        self.repair_regions::<IDENTITY>(outgoing, scratch, &mut stats,
            #[cfg(verus_keep_ghost)] additions_of(additions))?;
        #[cfg(verus_keep_ghost)]
        proof! {
            // Every backward addition moved its head after its tail.
            assert(scratch.heads_ok(n, p, additions@)) by {
                assert forall|i: int| 0 <= i < additions@.len() implies {
                    let (a, b) = #[trigger] additions@[i];
                    &&& (a as int) < n && (b as int) < n && p[a as int] != p[b as int]
                    &&& p[b as int] < p[a as int] ==> scratch.is_done(b as int) && scratch.dest@[b as int] >= p[a as int]
                } by {
                    let (a, b) = additions@[i];
                    if p[b as int] < p[a as int] {
                        let x = Interval { first: p[b as int], last: p[a as int] };
                        assert(collected.contains(x));
                        assert(scratch.backward@.contains(x));
                        let j = choose|j: int| 0 <= j < scratch.backward@.len() && scratch.backward@[j] == x;
                        assert(order0[p[b as int] as int] == b);
                        assert(scratch.backward@[j] == x);
                    }
                }
            }
        }
        // All allocation and rejection are over before the order is changed.
        self.publish(scratch);
        #[cfg(verus_keep_ghost)]
        proof! {
            scratch.published_inverse(n, order0, p, self.order_view(), self.positions_view());
            if repair_premise(g, p, additions@) {
                scratch.repaired_respects(n, order0, p, g, additions@, self.order_view(), self.positions_view());
            }
        }
        Ok(stats)
    }

    /// Write every staged region into the order and its positions.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires old(self).inv(), old(self).len() <= usize::MAX,
            scratch.regions_ok(old(self).len(), old(self).positions_view()),
        ensures
            scratch.published(old(self).len(), old(self).order_view(), old(self).positions_view(),
                final(self).order_view(), final(self).positions_view()),
            final(self).order_view().len() == old(self).len(),
            final(self).positions_view().len() == old(self).len(),
    ))]
    #[cfg_attr(verus_keep_ghost, verifier::rlimit(40))]
    fn publish(&mut self, scratch: &RepairScratch) {
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost n = self.len();
            let ghost o = self.order_view();
            let ghost p = self.positions_view();
            let ghost regions = scratch.regions@;
            let ghost r = scratch.replacement@;
        }
        #[cfg(verus_keep_ghost)]
        let total = scratch.replacement.len();
        let mut region = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                region <= regions.len(), regions == scratch.regions@, r == scratch.replacement@,
                total == r.len(), n <= usize::MAX,
                inverse(o, p), o.len() == n, scratch.regions_ok(n, p),
                self.order@.len() == n, self.positions@.len() == n,
                forall|k: int, i: int| 0 <= k < region && (#[trigger] regions[k]).interval.first <= i <= regions[k].interval.last
                    ==> #[trigger] self.order@[i] == r[regions[k].replacement_start + (i - regions[k].interval.first)],
                forall|i: int| 0 <= i < n && (forall|k: int| 0 <= k < region
                        ==> !((#[trigger] regions[k]).interval.first <= i <= regions[k].interval.last))
                    ==> #[trigger] self.order@[i] == o[i],
                forall|k: int, v: int| 0 <= k < region && 0 <= v < n && in_span(#[trigger] regions[k], p, v)
                    ==> #[trigger] self.positions@[v] == regions[k].interval.first + (scratch.place@[v] - regions[k].replacement_start),
                forall|v: int| 0 <= v < n && (forall|k: int| 0 <= k < region ==> !in_span(#[trigger] regions[k], p, v))
                    ==> #[trigger] self.positions@[v] == p[v],
            decreases regions.len() - region,
        ))]
        while region < scratch.regions.len() {
            let Region { interval, replacement_start } = scratch.regions[region];
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost current = regions[region as int]; }
            let mut rank = interval.first;
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant
                    region < regions.len(), regions == scratch.regions@, r == scratch.replacement@,
                    total == r.len(), n <= usize::MAX,
                    current == regions[region as int], current.interval == interval,
                    current.replacement_start == replacement_start,
                    interval.first <= rank <= interval.last + 1, interval.last < n,
                    inverse(o, p), o.len() == n, scratch.regions_ok(n, p),
                    self.order@.len() == n, self.positions@.len() == n,
                    forall|k: int, i: int| 0 <= k < region && (#[trigger] regions[k]).interval.first <= i <= regions[k].interval.last
                        ==> #[trigger] self.order@[i] == r[regions[k].replacement_start + (i - regions[k].interval.first)],
                    forall|i: int| interval.first <= i < rank
                        ==> #[trigger] self.order@[i] == r[replacement_start + (i - interval.first)],
                    forall|i: int| 0 <= i < n && !(interval.first <= i < rank) && (forall|k: int| 0 <= k < region
                            ==> !((#[trigger] regions[k]).interval.first <= i <= regions[k].interval.last))
                        ==> #[trigger] self.order@[i] == o[i],
                    forall|k: int, v: int| 0 <= k < region && 0 <= v < n && in_span(#[trigger] regions[k], p, v)
                        ==> #[trigger] self.positions@[v] == regions[k].interval.first + (scratch.place@[v] - regions[k].replacement_start),
                    forall|v: int| 0 <= v < n && in_span(current, p, v)
                        && scratch.place@[v] - replacement_start < rank - interval.first
                        ==> #[trigger] self.positions@[v] == interval.first + (scratch.place@[v] - replacement_start),
                    forall|v: int| 0 <= v < n && (forall|k: int| 0 <= k < region ==> !in_span(#[trigger] regions[k], p, v))
                        && !(in_span(current, p, v) && scratch.place@[v] - replacement_start < rank - interval.first)
                        ==> #[trigger] self.positions@[v] == p[v],
                decreases interval.last + 1 - rank,
            ))]
            while rank <= interval.last {
                #[cfg(verus_keep_ghost)]
                proof! {
                    let at = replacement_start + (rank - interval.first);
                    assert(current.replacement_start <= at < current.replacement_start + width(current));
                }
                let vertex = scratch.replacement[replacement_start + (rank - interval.first)];
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost before_order = self.order@; let ghost before_positions = self.positions@; }
                #[cfg(verus_keep_ghost)]
                proof! {
                    let at = replacement_start + (rank - interval.first);
                    assert(in_span(current, p, vertex as int) && scratch.place@[vertex as int] == at);
                    // Earlier regions do not contain this vertex.
                    assert forall|k: int| 0 <= k < region implies !in_span(#[trigger] regions[k], p, vertex as int) by {
                        assert(regions[region as int].interval.last < regions[k].interval.first);
                    }
                }
                self.order[rank] = vertex;
                self.positions[vertex] = rank;
                #[cfg(verus_keep_ghost)]
                proof! {
                    let at = replacement_start + (rank - interval.first);
                    let v = vertex as int;
                    assert forall|k: int, i: int| 0 <= k < region && (#[trigger] regions[k]).interval.first <= i <= regions[k].interval.last
                        implies #[trigger] self.order@[i] == r[regions[k].replacement_start + (i - regions[k].interval.first)] by {
                        assert(regions[region as int].interval.last < regions[k].interval.first);
                        assert(i != rank);
                    }
                    assert forall|i: int| 0 <= i < n && !(interval.first <= i < rank + 1) && (forall|k: int| 0 <= k < region
                            ==> !((#[trigger] regions[k]).interval.first <= i <= regions[k].interval.last))
                        implies #[trigger] self.order@[i] == o[i] by {
                        assert(i != rank);
                    }
                    assert forall|k: int, w: int| 0 <= k < region && 0 <= w < n && in_span(#[trigger] regions[k], p, w)
                        implies #[trigger] self.positions@[w] == regions[k].interval.first + (scratch.place@[w] - regions[k].replacement_start) by {
                        assert(w != v);
                    }
                    assert forall|w: int| 0 <= w < n && in_span(current, p, w)
                        && scratch.place@[w] - replacement_start < rank + 1 - interval.first
                        implies #[trigger] self.positions@[w] == interval.first + (scratch.place@[w] - replacement_start) by {
                        if w != v {
                            assert(r[scratch.place@[w]] == w);
                            assert(scratch.place@[w] != at);
                        }
                    }
                    assert forall|w: int| 0 <= w < n && (forall|k: int| 0 <= k < region ==> !in_span(#[trigger] regions[k], p, w))
                        && !(in_span(current, p, w) && scratch.place@[w] - replacement_start < rank + 1 - interval.first)
                        implies #[trigger] self.positions@[w] == p[w] by {
                        assert(w != v);
                    }
                }
                rank += 1;
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|k: int, i: int| 0 <= k < region + 1 && (#[trigger] regions[k]).interval.first <= i <= regions[k].interval.last
                    implies #[trigger] self.order@[i] == r[regions[k].replacement_start + (i - regions[k].interval.first)] by {}
                assert forall|i: int| 0 <= i < n && (forall|k: int| 0 <= k < region + 1
                        ==> !((#[trigger] regions[k]).interval.first <= i <= regions[k].interval.last))
                    implies #[trigger] self.order@[i] == o[i] by {
                    assert(!(current.interval.first <= i <= current.interval.last));
                }
                assert forall|k: int, v: int| 0 <= k < region + 1 && 0 <= v < n && in_span(#[trigger] regions[k], p, v)
                    implies #[trigger] self.positions@[v] == regions[k].interval.first + (scratch.place@[v] - regions[k].replacement_start) by {
                    if k == region {
                        assert(current.replacement_start <= scratch.place@[v] < current.replacement_start + width(current));
                    }
                }
                assert forall|v: int| 0 <= v < n && (forall|k: int| 0 <= k < region + 1 ==> !in_span(#[trigger] regions[k], p, v))
                    implies #[trigger] self.positions@[v] == p[v] by {
                    assert(!in_span(current, p, v));
                }
            }
            region += 1;
        }
    }

    /// The order of no vertices.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(order =>
        ensures order.inv(), order.len() == 0, order.positions_view().len() == 0,
    ))]
    pub fn empty() -> Self {
        Self { order: Vec::new(), positions: Vec::new() }
    }

    /// Install a permutation of `0..order.len()`. Call [Self::validate_graph]
    /// to check it against initial adjacency that does not already have a proof.
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures
            result is Ok ==> result->Ok_0.inv() && result->Ok_0.order_view() == order@,
            result is Err ==> result->Err_0 is Allocation || result->Err_0 is InvalidOrder,
    ))]
    pub fn new(order: Vec<usize>) -> Result<Self, RepairError> {
        let mut positions = Vec::new();
        if positions.try_reserve_exact(order.len()).is_err() {
            return Err(RepairError::Allocation);
        }
        positions.resize(order.len(), usize::MAX);
        let mut position = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                positions@.len() == order@.len(), position <= order@.len(),
                forall|i: int| 0 <= i < position ==> (#[trigger] order@[i] as int) < order@.len()
                    && positions@[order@[i] as int] == i,
                forall|v: int| 0 <= v < positions@.len() && positions@[v] != usize::MAX
                    ==> (#[trigger] positions@[v] as int) < position && order@[positions@[v] as int] == v,
            decreases order@.len() - position,
        ))]
        while position < order.len() {
            let vertex = order[position];
            if vertex >= positions.len() || positions[vertex] != usize::MAX {
                return Err(RepairError::InvalidOrder { vertex, position });
            }
            positions[vertex] = position;
            position += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            let n = order@.len() as int;
            assert(order@.no_duplicates()) by {
                assert forall|i: int, j: int| 0 <= i < n && 0 <= j < n && i != j implies order@[i] != order@[j] by {
                    assert(positions@[order@[i] as int] == i && positions@[order@[j] as int] == j);
                }
            }
            assert forall|v: int| 0 <= v < n implies (#[trigger] positions@[v] as int) < n && order@[positions@[v] as int] == v by {
                distinct_covers(order@, n, v);
                let i = choose|i: int| 0 <= i < n && order@[i] == v as usize;
                assert(positions@[order@[i] as int] == i);
            }
        }
        Ok(Self { order, positions })
    }

    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(order => ensures order@ == self.order_view()))]
    pub fn order(&self) -> &[usize] {
        self.order.as_slice()
    }

    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(positions => ensures positions@ == self.positions_view()))]
    pub fn positions(&self) -> &[usize] {
        self.positions.as_slice()
    }

    /// Check every edge against the current order in linear time.
    #[cfg(not(verus_keep_ghost))]
    pub fn validate_graph(&self, outgoing: &[impl AsRef<[usize]>]) -> Result<(), RepairError> {
        self.validate(outgoing)
    }

    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires self.inv(),
        ensures result is Ok <==> (outgoing.graph().len() == self.len() && respects(outgoing.graph(), self.positions_view())),
    ))]
    pub fn validate(&self, outgoing: &(impl Adjacency + ?Sized)) -> Result<(), RepairError> {
        self.check_vertex_count(outgoing.vertex_count())?;
        let mut position = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                self.inv(), outgoing.graph().len() == self.len(), position <= self.len(),
                forall|u: int, k: int| 0 <= u < outgoing.graph().len() && 0 <= k < outgoing.graph()[u].len()
                    && self.positions_view()[u] < position ==> {
                    &&& (#[trigger] outgoing.graph()[u][k] as int) < self.len()
                    &&& self.positions_view()[u] < self.positions_view()[outgoing.graph()[u][k] as int]
                },
            decreases self.len() - position,
        ))]
        while position < self.order.len() {
            let from = self.order[position];
            let successors = outgoing.successors(from);
            let mut index = 0;
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant
                    self.inv(), outgoing.graph().len() == self.len(), position < self.len(), index <= successors@.len(),
                    from == self.order_view()[position as int], successors@ == outgoing.graph()[from as int],
                    forall|u: int, k: int| 0 <= u < outgoing.graph().len() && 0 <= k < outgoing.graph()[u].len()
                        && (self.positions_view()[u] < position || (u == from && k < index)) ==> {
                        &&& (#[trigger] outgoing.graph()[u][k] as int) < self.len()
                        &&& self.positions_view()[u] < self.positions_view()[outgoing.graph()[u][k] as int]
                    },
                decreases successors@.len() - index,
            ))]
            while index < successors.len() {
                let to = successors[index];
                if self.position(to)? <= position {
                    return Err(RepairError::OrderViolation { from, to });
                }
                index += 1;
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|u: int, k: int| 0 <= u < outgoing.graph().len() && 0 <= k < outgoing.graph()[u].len()
                    && self.positions_view()[u] < position + 1 implies {
                    &&& (#[trigger] outgoing.graph()[u][k] as int) < self.len()
                    &&& self.positions_view()[u] < self.positions_view()[outgoing.graph()[u][k] as int]
                } by {
                    if self.positions_view()[u] == position { assert(u == from as int); }
                }
            }
            position += 1;
        }
        Ok(())
    }

    /// Repair the order after a batch of changes.
    ///
    /// `outgoing` must contain the complete post-edit graph. Its unreported
    /// edges must respect the old order, and every reported edge must exist
    /// in this graph. Duplicate reports are harmless. Out-of-range endpoints,
    /// self-loops and cycles encountered by the repair are errors.
    ///
    /// A forward-only batch checks only its endpoints. For a backward batch,
    /// searches visit the graph through bounded, merged old-order intervals.
    /// Ties use the old head rank and then the supplied adjacency order.
    #[cfg(not(verus_keep_ghost))]
    pub fn repair(
        &mut self,
        outgoing: &[impl AsRef<[usize]>],
        additions: &[(usize, usize)],
        scratch: &mut RepairScratch,
    ) -> Result<RepairStats, RepairError> {
        self.repair_graph::<false>(outgoing, additions, scratch)
    }

    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures result is Ok <==> actual == self.len(),
            result is Err ==> result->Err_0 is WrongVertexCount,
    ))]
    #[inline(always)]
    fn check_vertex_count(&self, actual: usize) -> Result<(), RepairError> {
        if actual != self.order.len() {
            return Err(RepairError::WrongVertexCount {
                expected: self.order.len(),
                actual,
            });
        }
        Ok(())
    }

    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures
            result is Ok <==> vertex < self.positions_view().len(),
            result is Ok ==> result->Ok_0 == self.positions_view()[vertex as int],
            result is Err ==> result == Err::<usize, RepairError>(RepairError::UnknownVertex(vertex)),
    ))]
    #[inline(always)]
    fn position(&self, vertex: usize) -> Result<usize, RepairError> {
        if vertex < self.positions.len() {
            Ok(self.positions[vertex])
        } else {
            Err(RepairError::UnknownVertex(vertex))
        }
    }

    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires self.inv(), IDENTITY ==> (forall|i: int| 0 <= i < self.len() ==> #[trigger] self.order_view()[i] == i),
        ensures
            result is Ok <==> vertex < self.len(),
            result is Ok ==> result->Ok_0 == self.positions_view()[vertex as int],
            result is Err ==> result == Err::<usize, RepairError>(RepairError::UnknownVertex(vertex)),
    ))]
    fn old_position<const IDENTITY: bool>(&self, vertex: usize) -> Result<usize, RepairError> {
        if IDENTITY {
            if vertex < self.order.len() {
                Ok(vertex)
            } else {
                Err(RepairError::UnknownVertex(vertex))
            }
        } else {
            self.position(vertex)
        }
    }

}




#[cfg_attr(verus_keep_ghost, verus_verify)]
impl RepairScratch {
    /// Stage an unmoved vertex.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires (vertex as int) < old(self).place@.len(),
        ensures
            final(self).replacement@ == old(self).replacement@.push(vertex),
            final(self).place@ == old(self).place@.update(vertex as int, old(self).replacement@.len() as int),
            final(self).marks@ == old(self).marks@, final(self).generation == old(self).generation,
            final(self).shifts@ == old(self).shifts@, final(self).walk@ == old(self).walk@,
            final(self).regions@ == old(self).regions@, final(self).backward@ == old(self).backward@,
            final(self).dest@ == old(self).dest@, final(self).fin@ == old(self).fin@,
            final(self).count@ == old(self).count@, final(self).base@ == old(self).base@,
            final(self).slot@ == old(self).slot@, final(self).moved@ == old(self).moved@,
            final(self).zone@ == old(self).zone@,
    ))]
    #[inline(always)]
    fn stage_vertex(&mut self, vertex: usize) {
        #[cfg(verus_keep_ghost)]
        let index = self.replacement.len();
        self.replacement.push(vertex);
        #[cfg(verus_keep_ghost)]
        {
            self.place = ghost_set(self.place, vertex, ghost_of(index));
        }
    }

    /// Stage every remaining shift whose destination is `rank`. They are on
    /// top of the stack, the latest finisher first.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires
            old(self).ready(),
            old(self).staging(n@, p@, lo@, start@, rank as int, orig@,
                (rank as int, 1, -(old(self).base@ + old(self).shifts@.len()))),
            old(self).region_shifts(n@, p@, lo@, hi@, orig@),
        ensures
            final(self).staging(n@, p@, lo@, start@, rank as int, orig@,
                (rank as int, 1, -(final(self).base@ + final(self).shifts@.len()))),
            final(self).shifts@.len() > 0 ==> final(self).shifts@.last().destination != rank,
            final(self).shifts@.len() <= old(self).shifts@.len(),
            old(self).shifts@.len() > 0 && old(self).shifts@.last().destination == rank
                ==> final(self).shifts@.len() < old(self).shifts@.len(),
            final(self).replacement@.len() >= old(self).replacement@.len(),
            final(self).replacement@.subrange(0, old(self).replacement@.len() as int) == old(self).replacement@,
            final(self).marks@ == old(self).marks@, final(self).generation == old(self).generation,
            final(self).walk@ == old(self).walk@,
            final(self).regions@ == old(self).regions@, final(self).backward@ == old(self).backward@,
            final(self).dest@ == old(self).dest@, final(self).fin@ == old(self).fin@,
            final(self).count@ == old(self).count@, final(self).base@ == old(self).base@,
            final(self).slot@ == old(self).slot@, final(self).moved@ == old(self).moved@,
            final(self).ready(),
            forall|v: int| 0 <= v < n@ && !(lo@ <= p@[v] <= hi@) ==> #[trigger] final(self).place@[v] == old(self).place@[v],
            forall|v: int| 0 <= v < n@ && !#[trigger] old(self).is_done(v) ==> final(self).place@[v] == old(self).place@[v],
            final(self).zone@ == old(self).zone@,
    ))]
    #[inline(always)]
    fn pop_group(
        &mut self,
        rank: usize,
        #[cfg(verus_keep_ghost)] n: Ghost<int>,
        #[cfg(verus_keep_ghost)] p: Ghost<Seq<usize>>,
        #[cfg(verus_keep_ghost)] lo: Ghost<int>,
        #[cfg(verus_keep_ghost)] hi: Ghost<int>,
        #[cfg(verus_keep_ghost)] start: Ghost<int>,
        #[cfg(verus_keep_ghost)] orig: Ghost<Seq<Shift>>,
    ) {
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                self.ready(), self.region_shifts(n@, p@, lo@, hi@, orig@),
                self.staging(n@, p@, lo@, start@, rank as int, orig@,
                    (rank as int, 1, -(self.base@ + self.shifts@.len()))),
                self.shifts@.len() <= old(self).shifts@.len(),
                old(self).shifts@.len() > 0 && old(self).shifts@.last().destination == rank
                    && self.shifts@.len() == old(self).shifts@.len()
                    ==> self.shifts@.len() > 0 && self.shifts@.last().destination == rank,
                self.replacement@.len() >= old(self).replacement@.len(),
                self.replacement@.subrange(0, old(self).replacement@.len() as int) == old(self).replacement@,
                self.marks@ == old(self).marks@, self.generation == old(self).generation,
                self.walk@ == old(self).walk@,
                self.regions@ == old(self).regions@, self.backward@ == old(self).backward@,
                self.dest@ == old(self).dest@, self.fin@ == old(self).fin@,
                self.count@ == old(self).count@, self.base@ == old(self).base@,
                self.slot@ == old(self).slot@, self.moved@ == old(self).moved@,
                forall|v: int| 0 <= v < n@ && !(lo@ <= p@[v] <= hi@) ==> #[trigger] self.place@[v] == old(self).place@[v],
                forall|v: int| 0 <= v < n@ && !#[trigger] old(self).is_done(v) ==> self.place@[v] == old(self).place@[v],
                self.zone@ == old(self).zone@,
            ensures
                self.shifts@.len() > 0 ==> self.shifts@.last().destination != rank,
            decreases self.shifts@.len(),
        ))]
        while self.shifts.len() > 0 {
            let top = self.shifts.len() - 1;
            let shift = self.shifts[top];
            if shift.destination != rank {
                break;
            }
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = *self; }
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(before.shifts@[top as int] == orig@[top as int]);
                let v = shift.vertex as int;
                assert(before.is_done(v) && before.fin@[v] == before.base@ + top);
                assert(before.key(p@, v) == (rank as int, 1, -(before.base@ + top)));
            }
            self.stage_vertex(shift.vertex);
            self.shifts.pop();
            #[cfg(verus_keep_ghost)]
            proof! {
                let m = top as int;
                let v = shift.vertex as int;
                let r = self.replacement@;
                let last = r.len() - 1;
                assert(self.shifts@ == orig@.take(m));
                assert(lo@ <= p@[v] <= hi@);
                assert forall|w: int| 0 <= w < n@ && !(lo@ <= p@[w] <= hi@)
                    implies #[trigger] self.place@[w] == old(self).place@[w] by {
                    assert(w != v);
                    assert(self.place@[w] == before.place@[w]);
                }
                assert forall|w: int| 0 <= w < n@ && !#[trigger] old(self).is_done(w)
                    implies self.place@[w] == old(self).place@[w] by {
                    assert(!before.is_done(w));
                    assert(w != v);
                    assert(self.place@[w] == before.place@[w]);
                }
                assert(self.replacement@.subrange(0, old(self).replacement@.len() as int)
                    == before.replacement@.subrange(0, old(self).replacement@.len() as int));
                // The new vertex was not staged before: staged moved vertices have later finishes.
                assert forall|i: int| start@ <= i < last implies (#[trigger] r[i]) as int != v by {
                    assert(r[i] == before.replacement@[i]);
                }
                assert forall|i: int| start@ <= i < r.len() implies {
                    let w = #[trigger] r[i] as int;
                    &&& w < n@ && lo@ <= p@[w] && self.place@[w] == i
                    &&& key_le(self.key(p@, w), (rank as int, 1, -(self.base@ + m)))
                    &&& !self.is_done(w) || self.fin@[w] >= self.base@ + m
                } by {
                    if i < last {
                        assert(r[i] == before.replacement@[i]);
                        assert(r[i] as int != v);
                    }
                }
                assert forall|i: int, j: int| start@ <= i < j < r.len()
                    implies key_lt(self.key(p@, #[trigger] r[i] as int), self.key(p@, #[trigger] r[j] as int)) by {
                    assert(r[i] == before.replacement@[i]);
                    if j < last { assert(r[j] == before.replacement@[j]); }
                }
                assert forall|w: int| 0 <= w < n@ && !#[trigger] self.is_done(w) && lo@ <= p@[w] && (p@[w] as int) < rank
                    implies start@ <= self.place@[w] < r.len() && r[self.place@[w]] == w by {
                    assert(w != v);
                    assert(!before.is_done(w));
                    assert(r[before.place@[w]] == before.replacement@[before.place@[w]]);
                }
                assert forall|i: int| m <= i < orig@.len() implies {
                    let w = (#[trigger] orig@[i]).vertex as int;
                    &&& start@ <= self.place@[w] < r.len() && r[self.place@[w]] == w
                } by {
                    let w = orig@[i].vertex as int;
                    if i > m {
                        assert(before.fin@[w] == before.base@ + i);
                        assert(w != v);
                        assert(r[before.place@[w]] == before.replacement@[before.place@[w]]);
                    }
                }
            }
        }
    }

    // A wide interval may contain only a few discovered vertices. The other
    // ranks are the identity permutation and can be emitted in contiguous runs.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires
            old(self).ready(), n@ <= usize::MAX, p@.len() == n@,
            forall|v: int| 0 <= v < n@ ==> #[trigger] p@[v] == v,
            0 <= first < end <= n@,
            old(self).shifts@ == orig@,
            old(self).region_shifts(n@, p@, first as int, end - 1, orig@),
            old(self).staging(n@, p@, first as int, start@, first as int, orig@, (first - 1, 1, 0)),
            forall|v: int| 0 <= v < n@ && #[trigger] old(self).is_done(v) && first <= p@[v] < end
                ==> old(self).fin@[v] >= old(self).base@ && old(self).fin@[v] - old(self).base@ < orig@.len()
                    && orig@[old(self).fin@[v] - old(self).base@].vertex == v,
            forall|v: int| 0 <= v < n@ ==> !#[trigger] old(self).is_active(v),
            old(self).marks@.len() >= n@, old(self).dest@.len() == n@, old(self).fin@.len() == n@,
            0 <= old(self).base@,
            trusted@ ==> forall|i: int| 0 <= i < orig@.len() ==> !old(self).is_done((#[trigger] orig@[i]).destination as int),
        ensures
            result is Err ==> result->Err_0 is Allocation || (result->Err_0 is OrderViolation && !trusted@),
            final(self).ready(), final(self).marks@ == old(self).marks@,
            final(self).generation == old(self).generation,
            final(self).dest@ == old(self).dest@, final(self).fin@ == old(self).fin@,
            final(self).count@ == old(self).count@, final(self).base@ == old(self).base@,
            final(self).walk@ == old(self).walk@, final(self).slot@ == old(self).slot@,
            final(self).zone@ == old(self).zone@,
            final(self).regions@ == old(self).regions@, final(self).backward@ == old(self).backward@,
            final(self).replacement@.len() >= old(self).replacement@.len(),
            final(self).replacement@.subrange(0, old(self).replacement@.len() as int) == old(self).replacement@,
            forall|v: int| 0 <= v < n@ && !(first <= p@[v] < end) ==> #[trigger] final(self).place@[v] == old(self).place@[v],
            result is Ok ==> {
                &&& final(self).shifts@.len() == 0
                &&& final(self).staging(n@, p@, first as int, start@, end as int, orig@, (end - 1, 1, 0))
            },
    ))]
    #[cfg_attr(verus_keep_ghost, verifier::rlimit(60))]
    #[cfg_attr(verus_keep_ghost, verifier::spinoff_prover)]
    fn stage_sparse_identity(
        &mut self,
        first: usize,
        end: usize,
        #[cfg(verus_keep_ghost)] n: Ghost<int>,
        #[cfg(verus_keep_ghost)] p: Ghost<Seq<usize>>,
        #[cfg(verus_keep_ghost)] start: Ghost<int>,
        #[cfg(verus_keep_ghost)] orig: Ghost<Seq<Shift>>,
        #[cfg(verus_keep_ghost)] trusted: Ghost<bool>,
    ) -> Result<(), RepairError> {
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost lo = first as int;
            let ghost hi = end - 1;
        }
        self.moved.clear();
        if self.moved.try_reserve(self.shifts.len()).is_err() {
            return Err(RepairError::Allocation);
        }
        let mut index = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                index <= self.shifts@.len(), self.moved@.len() == index,
                self.shifts@ == orig@, *self == (RepairScratch { moved: self.moved, ..*old(self) }),
                forall|k: int| 0 <= k < index ==> #[trigger] self.moved@[k] == orig@[k].vertex,
            decreases self.shifts@.len() - index,
        ))]
        while index < self.shifts.len() {
            self.moved.push(self.shifts[index].vertex);
            index += 1;
        }
        let count = self.moved.len();
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost copied = self.moved@; }
        sort_vertices(&mut self.moved, count);
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost (f, g) = choose|f: Seq<int>, g: Seq<int>| #[trigger] permutes(self.moved@, copied, 0, count as int, f, g);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            // The moved vertices are the region's shifts, distinct and rising.
            assert forall|i: int, j: int| 0 <= i < j < count implies #[trigger] self.moved@[i] < #[trigger] self.moved@[j] by {
                assert(!self.moved@[j].lt(self.moved@[i]));
                let a = f[i];
                let b = f[j];
                assert(self.moved@[i] == orig@[a].vertex && self.moved@[j] == orig@[b].vertex);
                assert(g[a] == i && g[b] == j);
                assert(self.fin@[orig@[a].vertex as int] == self.base@ + a);
                assert(self.fin@[orig@[b].vertex as int] == self.base@ + b);
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|k: int| 0 <= k < count implies
                first <= (#[trigger] self.moved@[k] as int) && (self.moved@[k] as int) < end by {
                let i = f[k];
                assert(self.moved@[k] == orig@[i].vertex);
                let v = orig@[i].vertex as int;
                assert(p@[v] == v);
            }
            assert forall|v: int| 0 <= v < n@ && #[trigger] self.is_done(v) && first <= p@[v] < end
                implies self.fin@[v] >= self.base@ && self.fin@[v] - self.base@ < orig@.len()
                        && orig@[self.fin@[v] - self.base@].vertex == v by {
                assert(old(self).is_done(v));
            }
        }
        let mut next_moved = 0;
        let mut cursor = first;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                lo == first, hi == end - 1, first <= cursor <= end, next_moved <= count,
                count == orig@.len(), self.moved@.len() == count, n@ <= usize::MAX, p@.len() == n@,
                forall|v: int| 0 <= v < n@ ==> #[trigger] p@[v] == v,
                0 <= first < end <= n@,
                f.len() == count && g.len() == count || count == 0 || true,
                forall|k: int| 0 <= k < count ==> 0 <= #[trigger] f[k] < count && self.moved@[k] == orig@[f[k]].vertex,
                forall|i: int| 0 <= i < count ==> 0 <= #[trigger] g[i] < count && self.moved@[g[i]] == orig@[i].vertex,
                forall|i: int, j: int| 0 <= i < j < count ==> #[trigger] self.moved@[i] < #[trigger] self.moved@[j],
                forall|k: int| 0 <= k < next_moved ==> (#[trigger] self.moved@[k] as int) < cursor,
                forall|k: int| next_moved <= k < count ==> (#[trigger] self.moved@[k] as int) >= cursor,
                self.ready(), self.marks@ == old(self).marks@, self.generation == old(self).generation,
                self.dest@ == old(self).dest@, self.fin@ == old(self).fin@,
                self.count@ == old(self).count@, self.base@ == old(self).base@, 0 <= self.base@,
                self.walk@ == old(self).walk@, self.slot@ == old(self).slot@, self.zone@ == old(self).zone@,
                self.regions@ == old(self).regions@, self.backward@ == old(self).backward@,
                self.replacement@.len() >= old(self).replacement@.len(),
                self.replacement@.subrange(0, old(self).replacement@.len() as int) == old(self).replacement@,
                forall|v: int| 0 <= v < n@ && !(first <= p@[v] < end) ==> #[trigger] self.place@[v] == old(self).place@[v],
                self.region_shifts(n@, p@, lo, hi, orig@),
                forall|v: int| 0 <= v < n@ && #[trigger] self.is_done(v) && first <= p@[v] < end
                    ==> self.fin@[v] >= self.base@ && self.fin@[v] - self.base@ < orig@.len()
                        && orig@[self.fin@[v] - self.base@].vertex == v,
                self.staging(n@, p@, lo, start@, cursor as int, orig@, (cursor - 1, 1, 0)),
                forall|k: int| 0 <= k < count ==> first <= (#[trigger] self.moved@[k] as int) && (self.moved@[k] as int) < end,
                trusted@ ==> forall|i: int| 0 <= i < orig@.len() ==> !old(self).is_done((#[trigger] orig@[i]).destination as int),
            decreases (count - next_moved) + self.shifts@.len(),
        ))]
        loop {
            let from = if next_moved < self.moved.len() { self.moved[next_moved] } else { end };
            let pending = self.shifts.len();
            let destination = if pending > 0 { self.shifts[pending - 1].destination } else { end };
            let next = if from < destination { from } else { destination };
            #[cfg(verus_keep_ghost)]
            proof! {
                if pending > 0 {
                    assert(self.shifts@[pending - 1] == orig@[pending - 1]);
                    assert forall|i: int| 0 <= i < pending implies (#[trigger] orig@[i]).destination >= destination by {
                        assert(orig@[i].destination >= orig@[pending - 1].destination);
                    }
                    assert(destination <= hi);
                }
                if next_moved < count { assert(self.moved@[next_moved as int] as int >= cursor); }
                assert(next >= cursor);
                assert(from < end ==> next_moved < count);
            }
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant
                    lo == first, hi == end - 1, first <= cursor <= next, next <= from, next <= destination,
                    next <= end, from <= end, destination <= end,
                    next_moved <= count, count == orig@.len(), self.moved@.len() == count,
                    next_moved < count ==> from == self.moved@[next_moved as int],
                    next_moved == count ==> from == end,
                    pending == self.shifts@.len(),
                    pending > 0 ==> destination == self.shifts@[pending - 1].destination && destination <= hi,
                    pending == 0 ==> destination == end,
                    forall|i: int| 0 <= i < pending ==> (#[trigger] orig@[i]).destination >= destination,
                    n@ <= usize::MAX, p@.len() == n@,
                    forall|v: int| 0 <= v < n@ ==> #[trigger] p@[v] == v,
                    0 <= first < end <= n@,
                    forall|k: int| 0 <= k < count ==> 0 <= #[trigger] f[k] < count && self.moved@[k] == orig@[f[k]].vertex,
                    forall|i: int| 0 <= i < count ==> 0 <= #[trigger] g[i] < count && self.moved@[g[i]] == orig@[i].vertex,
                    forall|i: int, j: int| 0 <= i < j < count ==> #[trigger] self.moved@[i] < #[trigger] self.moved@[j],
                    forall|k: int| 0 <= k < next_moved ==> (#[trigger] self.moved@[k] as int) < first
                        || (self.moved@[k] as int) < cursor,
                    forall|k: int| next_moved <= k < count ==> (#[trigger] self.moved@[k] as int) >= from,
                    self.ready(), self.marks@ == old(self).marks@, self.generation == old(self).generation,
                    self.dest@ == old(self).dest@, self.fin@ == old(self).fin@,
                    self.count@ == old(self).count@, self.base@ == old(self).base@, 0 <= self.base@,
                    self.walk@ == old(self).walk@, self.slot@ == old(self).slot@, self.zone@ == old(self).zone@, self.zone@ == old(self).zone@,
                    self.regions@ == old(self).regions@, self.backward@ == old(self).backward@,
                    self.replacement@.len() >= old(self).replacement@.len(),
                    self.replacement@.subrange(0, old(self).replacement@.len() as int) == old(self).replacement@,
                    forall|v: int| 0 <= v < n@ && !(first <= p@[v] < end) ==> #[trigger] self.place@[v] == old(self).place@[v],
                    self.region_shifts(n@, p@, lo, hi, orig@),
                    forall|k: int| 0 <= k < count ==> first <= (#[trigger] self.moved@[k] as int) && (self.moved@[k] as int) < end,
                    forall|v: int| 0 <= v < n@ && #[trigger] self.is_done(v) && first <= p@[v] < end
                        ==> self.fin@[v] >= self.base@ && self.fin@[v] - self.base@ < orig@.len()
                        && orig@[self.fin@[v] - self.base@].vertex == v,
                    self.staging(n@, p@, lo, start@, cursor as int, orig@, (cursor - 1, 1, 0)),
                    forall|k: int| 0 <= k < next_moved ==> (#[trigger] self.moved@[k] as int) < cursor,
                    trusted@ ==> forall|i: int| 0 <= i < orig@.len() ==> !old(self).is_done((#[trigger] orig@[i]).destination as int),
                decreases next - cursor,
            ))]
            while cursor < next {
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost before = *self; }
                #[cfg(verus_keep_ghost)]
                proof! {
                    // `cursor` lies between the skipped moved vertices and the next one.
                    assert(p@[cursor as int] == cursor);
                    if self.is_done(cursor as int) {
                        let i = self.fin@[cursor as int] - self.base@;
                        assert(orig@[i].vertex == cursor);
                        let k = g[i];
                        assert(self.moved@[k] == cursor);
                        if k < next_moved { } else { assert(self.moved@[k] as int >= from); }
                    }
                    let r = self.replacement@;
                    assert forall|i: int| start@ <= i < r.len() implies (#[trigger] r[i]) != cursor by {
                        assert(key_le(self.key(p@, r[i] as int), (cursor - 1, 1, 0)));
                    }
                }
                self.stage_vertex(cursor);
                #[cfg(verus_keep_ghost)]
                proof! {
                    let r = self.replacement@;
                    let m = self.shifts@.len() as int;
                    assert forall|i: int| start@ <= i < r.len() implies {
                        let v = #[trigger] r[i] as int;
                        &&& v < n@ && lo <= p@[v] && self.place@[v] == i
                        &&& key_le(self.key(p@, v), (cursor as int, 1, 0))
                        &&& !self.is_done(v) || self.fin@[v] >= self.base@ + m
                    } by {
                        if i < r.len() - 1 { assert(r[i] == before.replacement@[i]); assert(r[i] != cursor); }
                    }
                    assert forall|i: int, j: int| start@ <= i < j < r.len()
                        implies key_lt(self.key(p@, #[trigger] r[i] as int), self.key(p@, #[trigger] r[j] as int)) by {
                        assert(r[i] == before.replacement@[i]);
                        if j < r.len() - 1 { assert(r[j] == before.replacement@[j]); }
                    }
                    assert forall|w: int| 0 <= w < n@ && !#[trigger] self.is_done(w) && lo <= p@[w] && (p@[w] as int) < cursor + 1
                        implies start@ <= self.place@[w] < r.len() && r[self.place@[w]] == w by {
                        if w != cursor as int {
                            assert(!before.is_done(w));
                            assert(r[before.place@[w]] == before.replacement@[before.place@[w]]);
                        }
                    }
                    assert forall|i: int| m <= i < orig@.len() implies {
                        let w = (#[trigger] orig@[i]).vertex as int;
                        &&& start@ <= self.place@[w] < r.len() && r[self.place@[w]] == w
                    } by {
                        let w = orig@[i].vertex as int;
                        assert(before.is_done(w));
                        assert(w != cursor as int);
                        assert(r[before.place@[w]] == before.replacement@[before.place@[w]]);
                    }
                    assert forall|i: int| 0 <= i < m implies (#[trigger] orig@[i]).destination >= cursor + 1 by {}
                    assert forall|v: int| 0 <= v < n@ && !(first <= p@[v] < end)
                        implies #[trigger] self.place@[v] == old(self).place@[v] by {
                        assert(v != cursor as int);
                        assert(self.place@[v] == before.place@[v]);
                    }
                    assert forall|v: int| 0 <= v < n@ && #[trigger] self.is_done(v) && first <= p@[v] < end
                        implies self.fin@[v] >= self.base@ && self.fin@[v] - self.base@ < orig@.len()
                        && orig@[self.fin@[v] - self.base@].vertex == v by {
                        assert(before.is_done(v));
                    }
                }
                cursor += 1;
            }
            if next == end {
                return Ok(());
            }
            cursor = next + 1;
            if pending > 0 && destination == next {
                if from == next {
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        // A moved vertex at a pending destination: untrusted additions.
                        let i = f[next_moved as int];
                        assert(self.moved@[next_moved as int] == orig@[i].vertex);
                        assert(self.is_done(orig@[i].vertex as int));
                        assert(self.shifts@[pending - 1] == orig@[pending - 1]);
                        if trusted@ { assert(!old(self).is_done(orig@[pending - 1].destination as int)); }
                    }
                    return Err(RepairError::OrderViolation {
                        from,
                        to: self.shifts[pending - 1].vertex,
                    });
                }
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost before = *self; }
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(p@[next as int] == next);
                    if self.is_done(next as int) {
                        let i = self.fin@[next as int] - self.base@;
                        assert(orig@[i].vertex == next);
                        let k = g[i];
                        assert(self.moved@[k] == next);
                        if k < next_moved { } else { assert(self.moved@[k] as int >= from); }
                    }
                    let r = self.replacement@;
                    assert forall|i: int| start@ <= i < r.len() implies (#[trigger] r[i]) != next by {
                        assert(key_le(self.key(p@, r[i] as int), (next - 1, 1, 0)));
                    }
                }
                self.stage_vertex(next);
                #[cfg(verus_keep_ghost)]
                proof! {
                    let r = self.replacement@;
                    let m = self.shifts@.len() as int;
                    assert forall|i: int| start@ <= i < r.len() implies {
                        let v = #[trigger] r[i] as int;
                        &&& v < n@ && lo <= p@[v] && self.place@[v] == i
                        &&& key_le(self.key(p@, v), (next as int, 1, -(self.base@ + m)))
                        &&& !self.is_done(v) || self.fin@[v] >= self.base@ + m
                    } by {
                        if i < r.len() - 1 { assert(r[i] == before.replacement@[i]); assert(r[i] != next); }
                    }
                    assert forall|i: int, j: int| start@ <= i < j < r.len()
                        implies key_lt(self.key(p@, #[trigger] r[i] as int), self.key(p@, #[trigger] r[j] as int)) by {
                        assert(r[i] == before.replacement@[i]);
                        if j < r.len() - 1 { assert(r[j] == before.replacement@[j]); }
                    }
                    assert forall|w: int| 0 <= w < n@ && !#[trigger] self.is_done(w) && lo <= p@[w] && (p@[w] as int) < next
                        implies start@ <= self.place@[w] < r.len() && r[self.place@[w]] == w by {
                        assert(w != next as int);
                        assert(!before.is_done(w));
                        assert(r[before.place@[w]] == before.replacement@[before.place@[w]]);
                    }
                    assert forall|i: int| m <= i < orig@.len() implies {
                        let w = (#[trigger] orig@[i]).vertex as int;
                        &&& start@ <= self.place@[w] < r.len() && r[self.place@[w]] == w
                    } by {
                        let w = orig@[i].vertex as int;
                        assert(before.is_done(w));
                        assert(w != next as int);
                        assert(r[before.place@[w]] == before.replacement@[before.place@[w]]);
                    }
                    assert forall|v: int| 0 <= v < n@ && !(first <= p@[v] < end)
                        implies #[trigger] self.place@[v] == old(self).place@[v] by {
                        assert(v != next as int);
                        assert(self.place@[v] == before.place@[v]);
                    }
                    assert(self.staging(n@, p@, lo, start@, next as int, orig@, (next as int, 1, -(self.base@ + m))));
                }
                #[cfg(verus_keep_ghost)]
                proof_decl! { let ghost staged = *self; }
                self.pop_group(next, #[cfg(verus_keep_ghost)] n, #[cfg(verus_keep_ghost)] p,
                    #[cfg(verus_keep_ghost)] ghost_of(first), #[cfg(verus_keep_ghost)] ghost_of(end - 1),
                    #[cfg(verus_keep_ghost)] start, #[cfg(verus_keep_ghost)] orig);
                #[cfg(verus_keep_ghost)]
                proof! {
                    let m = self.shifts@.len() as int;
                    let r = self.replacement@;
                    assert forall|i: int| 0 <= i < m implies (#[trigger] orig@[i]).destination >= next + 1 by {
                        assert(orig@[i].destination >= orig@[m - 1].destination);
                        assert(self.shifts@[m - 1] == orig@[m - 1]);
                    }
                    assert forall|w: int| 0 <= w < n@ && !#[trigger] self.is_done(w) && lo <= p@[w] && (p@[w] as int) < next + 1
                        implies start@ <= self.place@[w] < r.len() && r[self.place@[w]] == w by {
                        assert(!staged.is_done(w));
                        if p@[w] == next {
                            assert(w == next as int);
                            assert(self.place@[w] == staged.place@[w]);
                            assert(r[staged.place@[w]] == staged.replacement@[staged.place@[w]]);
                        }
                    }
                    assert forall|i: int| start@ <= i < r.len() implies key_le(self.key(p@, #[trigger] r[i] as int), (next as int, 1, 0)) by {
                        assert(key_le(self.key(p@, r[i] as int), (next as int, 1, -(self.base@ + m))));
                    }
                    assert forall|v: int| 0 <= v < n@ && !(first <= p@[v] < end)
                        implies #[trigger] self.place@[v] == old(self).place@[v] by {
                        assert(self.place@[v] == staged.place@[v]);
                    }
                    assert forall|v: int| 0 <= v < n@ && #[trigger] self.is_done(v) && first <= p@[v] < end
                        implies self.fin@[v] >= self.base@ && self.fin@[v] - self.base@ < orig@.len()
                        && orig@[self.fin@[v] - self.base@].vertex == v by {
                        assert(staged.is_done(v));
                        assert(before.is_done(v));
                    }
                }
            } else {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(next == from && next_moved < count);
                    let r = self.replacement@;
                    let m = self.shifts@.len() as int;
                    assert forall|w: int| 0 <= w < n@ && !#[trigger] self.is_done(w) && lo <= p@[w] && (p@[w] as int) < next + 1
                        implies start@ <= self.place@[w] < r.len() && r[self.place@[w]] == w by {
                        if p@[w] == next {
                            let i = f[next_moved as int];
                            assert(self.moved@[next_moved as int] == orig@[i].vertex);
                            assert(w == next as int);
                            assert(self.is_done(orig@[i].vertex as int));
                        }
                    }
                    assert forall|i: int| start@ <= i < r.len() implies key_le(self.key(p@, #[trigger] r[i] as int), (next as int, 1, 0)) by {}
                    assert forall|i: int| 0 <= i < m implies (#[trigger] orig@[i]).destination >= next + 1 by {
                        assert(orig@[i].destination >= destination);
                    }
                }
                next_moved += 1;
            }
        }
    }

    /// Drop the buffers of the previous batch.
    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures
            final(self).backward@.len() == 0, final(self).regions@.len() == 0,
            final(self).replacement@.len() == 0, final(self).walk@.len() == 0,
            final(self).shifts@.len() == 0,
            final(self).marks@ == old(self).marks@, final(self).generation == old(self).generation,
            final(self).ready() == old(self).ready(),
    ))]
    #[inline(always)]
    fn clear_batch(&mut self) {
        self.backward.clear();
        self.regions.clear();
        self.replacement.clear();
        self.walk.clear();
        self.shifts.clear();
    }

    /// Start a batch's searches over `vertices` vertices with every mark clear.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires old(self).ready(),
        ensures
            final(self).ready(),
            final(self).walk@ == old(self).walk@, final(self).shifts@ == old(self).shifts@,
            final(self).replacement@ == old(self).replacement@, final(self).regions@ == old(self).regions@,
            final(self).backward@ == old(self).backward@,
            result is Ok ==> {
                &&& final(self).marks@.len() >= vertices
                &&& forall|v: int| 0 <= v < final(self).marks@.len() ==> !#[trigger] final(self).is_seen(v)
                &&& final(self).dest@.len() == vertices && final(self).fin@.len() == vertices
                &&& final(self).slot@.len() == vertices && final(self).place@.len() == vertices
                &&& final(self).zone@.len() == vertices
                &&& final(self).count@ == 0 && final(self).base@ == 0
            },
            result is Err ==> result == Err::<(), RepairError>(RepairError::Allocation),
    ))]
    fn begin_search(&mut self, vertices: usize) -> Result<(), RepairError> {
        if vertices > self.marks.len() {
            if self.marks.try_reserve(vertices - self.marks.len()).is_err() {
                return Err(RepairError::Allocation);
            }
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = self.marks@; }
            self.marks.resize(vertices, 0);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|v: int| 0 <= v < self.marks@.len() implies #[trigger] self.marks@[v] <= self.generation + 1 by {
                    if v < before.len() { assert(self.marks@[v] == before[v]); }
                }
            }
        }
        // Even generations below `u32::MAX - 1` advance; the last one wraps.
        if self.generation >= u32::MAX - 2 {
            let mut vertex = 0;
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant
                    vertex <= self.marks@.len(), self.marks@.len() >= vertices || vertices <= old(self).marks@.len(),
                    self.walk@ == old(self).walk@, self.shifts@ == old(self).shifts@,
                    self.replacement@ == old(self).replacement@, self.regions@ == old(self).regions@,
                    self.backward@ == old(self).backward@,
                    self.generation == old(self).generation, self.generation % 2 == 0, self.generation < u32::MAX,
                    vertices > old(self).marks@.len() ==> self.marks@.len() == vertices,
                    vertices <= old(self).marks@.len() ==> self.marks@.len() == old(self).marks@.len(),
                    forall|v: int| 0 <= v < vertex ==> #[trigger] self.marks@[v] == 0,
                    forall|v: int| 0 <= v < self.marks@.len() ==> #[trigger] self.marks@[v] <= self.generation + 1,
                decreases self.marks@.len() - vertex,
            ))]
            while vertex < self.marks.len() {
                self.marks[vertex] = 0;
                vertex += 1;
            }
            self.generation = 2;
        } else {
            self.generation += 2;
        }
        #[cfg(verus_keep_ghost)]
        {
            self.dest = ghost_zeros(vertices);
            self.fin = ghost_zeros(vertices);
            self.slot = ghost_zeros(vertices);
            self.place = ghost_zeros(vertices);
            self.zone = ghost_zeros(vertices);
            self.count = ghost_zero();
            self.base = ghost_zero();
        }
        Ok(())
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires (vertex as int) < self.marks@.len(), self.ready(),
        ensures result == self.is_seen(vertex as int),
    ))]
    #[inline(always)]
    fn seen(&self, vertex: usize) -> bool {
        let mark = self.marks[vertex];
        mark == self.generation || mark == self.generation + 1
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires (vertex as int) < self.marks@.len(), self.ready(),
        ensures result == self.is_active(vertex as int),
    ))]
    fn active(&self, vertex: usize) -> bool {
        self.marks[vertex] == self.generation + 1
    }

    /// Put `vertex` on the walk.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires (vertex as int) < old(self).marks@.len(), (vertex as int) < old(self).slot@.len(), old(self).ready(),
        ensures
            final(self).ready(),
            final(self).generation == old(self).generation,
            final(self).shifts@ == old(self).shifts@,
            final(self).replacement@ == old(self).replacement@, final(self).regions@ == old(self).regions@,
            final(self).backward@ == old(self).backward@,
            final(self).dest@ == old(self).dest@, final(self).fin@ == old(self).fin@,
            final(self).count@ == old(self).count@, final(self).base@ == old(self).base@,
            final(self).place@ == old(self).place@, final(self).zone@ == old(self).zone@,
            result is Ok ==> {
                &&& final(self).walk@ == old(self).walk@.push(WalkFrame { vertex, next_edge: 0 })
                &&& final(self).marks@ == old(self).marks@.update(vertex as int, (old(self).generation + 1) as u32)
                &&& final(self).slot@ == old(self).slot@.update(vertex as int, old(self).walk@.len() as int)
            },
            result is Err ==> result == Err::<(), RepairError>(RepairError::Allocation)
                && final(self).walk@ == old(self).walk@ && final(self).marks@ == old(self).marks@
                && final(self).slot@ == old(self).slot@,
    ))]
    #[inline(always)]
    fn visit(&mut self, vertex: usize) -> Result<(), RepairError> {
        #[cfg(verus_keep_ghost)]
        let depth = self.walk.len();
        push(&mut self.walk, WalkFrame { vertex, next_edge: 0 })?;
        self.marks[vertex] = self.generation + 1;
        #[cfg(verus_keep_ghost)]
        {
            self.slot = ghost_set(self.slot, vertex, ghost_of(depth));
        }
        Ok(())
    }

    /// Finish the walk's top vertex: it moves after rank `destination`.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires
            old(self).walk@.len() > 0, old(self).ready(),
            (old(self).walk@.last().vertex as int) < old(self).marks@.len(),
            (old(self).walk@.last().vertex as int) < old(self).dest@.len(),
            (old(self).walk@.last().vertex as int) < old(self).fin@.len(),
            (old(self).walk@.last().vertex as int) < old(self).zone@.len(),
        ensures
            final(self).ready(),
            final(self).generation == old(self).generation,
            final(self).replacement@ == old(self).replacement@, final(self).regions@ == old(self).regions@,
            final(self).backward@ == old(self).backward@,
            final(self).walk@ == old(self).walk@.drop_last(),
            final(self).marks@ == old(self).marks@.update(old(self).walk@.last().vertex as int, old(self).generation),
            final(self).slot@ == old(self).slot@, final(self).base@ == old(self).base@,
            final(self).place@ == old(self).place@,
            result is Ok ==> {
                let v = old(self).walk@.last().vertex;
                &&& final(self).shifts@ == old(self).shifts@.push(Shift { vertex: v, destination })
                &&& final(self).dest@ == old(self).dest@.update(v as int, destination as int)
                &&& final(self).fin@ == old(self).fin@.update(v as int, old(self).count@)
                &&& final(self).count@ == old(self).count@ + 1
                &&& final(self).zone@ == old(self).zone@.update(v as int, zone@)
            },
            result is Err ==> result == Err::<(), RepairError>(RepairError::Allocation),
    ))]
    #[inline(always)]
    fn finish(&mut self, destination: usize, #[cfg(verus_keep_ghost)] zone: Ghost<int>) -> Result<(), RepairError> {
        let top = self.walk.len() - 1;
        let vertex = self.walk[top].vertex;
        self.walk.pop();
        self.marks[vertex] = self.generation;
        push(&mut self.shifts, Shift { vertex, destination })?;
        #[cfg(verus_keep_ghost)]
        {
            self.dest = ghost_set(self.dest, vertex, ghost_of(destination));
            self.fin = ghost_set(self.fin, vertex, self.count);
            self.count = ghost_next(self.count);
            self.zone = ghost_set(self.zone, vertex, zone);
        }
        Ok(())
    }
}

/// A strict total order for the in-place sorts.
#[cfg(not(verus_keep_ghost))]
pub(crate) trait SortKey: Copy {
    fn less(self, other: Self) -> bool;
}

#[cfg(verus_keep_ghost)]
verus! {
pub trait SortKey: Copy + Sized {
    spec fn lt(self, other: Self) -> bool;

    fn less(self, other: Self) -> (result: bool)
        ensures result == self.lt(other);

    /// `lt` is irreflexive, transitive and total on distinct values.
    proof fn strict_total(a: Self, b: Self, c: Self)
        ensures
            !a.lt(a),
            a.lt(b) && b.lt(c) ==> a.lt(c),
            a != b ==> a.lt(b) || b.lt(a);
}

/// `f` maps each position of `s[start..end]` to the position of the same value
/// in `t[start..end]`, and `g` is its inverse.
pub open spec fn permutes<T>(s: Seq<T>, t: Seq<T>, start: int, end: int, f: Seq<int>, g: Seq<int>) -> bool {
    &&& 0 <= start <= end <= s.len() && s.len() == t.len() && f.len() == s.len() && g.len() == s.len()
    &&& forall|i: int| start <= i < end ==> start <= #[trigger] f[i] < end && s[i] == t[f[i]] && g[f[i]] == i
    &&& forall|j: int| start <= j < end ==> start <= #[trigger] g[j] < end && f[g[j]] == j
}

/// `s[start..end]` is a rearrangement of `t[start..end]`.
pub open spec fn same_values<T>(s: Seq<T>, t: Seq<T>, start: int, end: int) -> bool {
    exists|f: Seq<int>, g: Seq<int>| permutes(s, t, start, end, f, g)
}

/// `s[start..end]` is nondecreasing.
pub open spec fn sorted_range<T: SortKey>(s: Seq<T>, start: int, end: int) -> bool {
    forall|i: int, j: int| start <= i < j < end ==> !(#[trigger] s[j]).lt(#[trigger] s[i])
}

spec fn parent(i: int) -> int { (i - 1) / 2 }

/// Child `i` of the heap at `start` does not exceed its parent.
spec fn heap_edge<T: SortKey>(s: Seq<T>, start: int, i: int) -> bool {
    !s[start + parent(i)].lt(s[start + i])
}

/// Every child below `size` whose parent is at least `root` and is not `hole`
/// satisfies the heap order.
spec fn heap_except<T: SortKey>(s: Seq<T>, start: int, root: int, size: int, hole: int) -> bool {
    forall|i: int| 1 <= i < size && parent(i) >= root && parent(i) != hole ==> #[trigger] heap_edge(s, start, i)
}

spec fn le<T: SortKey>(a: T, b: T) -> bool { !b.lt(a) }

proof fn le_trans<T: SortKey>(a: T, b: T, c: T)
    requires le(a, b), le(b, c),
    ensures le(a, c),
{
    T::strict_total(a, b, c);
    T::strict_total(c, b, a);
    T::strict_total(b, c, a);
    T::strict_total(c, a, b);
    T::strict_total(a, c, b);
    T::strict_total(b, a, c);
}

/// In a heap, every element below `size` is at most the root.
proof fn heap_root_max<T: SortKey>(s: Seq<T>, start: int, size: int, i: int)
    requires heap_except(s, start, 0, size, -1), 0 <= i < size,
    ensures le(s[start + i], s[start]),
    decreases i,
{
    if i > 0 {
        assert(heap_edge(s, start, i));
        heap_root_max(s, start, size, parent(i));
        le_trans(s[start + i], s[start + parent(i)], s[start]);
    } else {
        T::strict_total(s[start], s[start], s[start]);
    }
}

pub open spec fn identity(len: int) -> Seq<int> { Seq::new(len as nat, |i: int| i) }

proof fn permutes_refl<T>(s: Seq<T>, start: int, end: int)
    requires 0 <= start <= end <= s.len(),
    ensures permutes(s, s, start, end, identity(s.len() as int), identity(s.len() as int)),
{
}

/// Swapping positions `a` and `b` of `s` swaps the same entries of `f`.
proof fn permutes_swap<T>(s: Seq<T>, t: Seq<T>, start: int, end: int, f: Seq<int>, g: Seq<int>, a: int, b: int)
    requires permutes(s, t, start, end, f, g), start <= a < end, start <= b < end,
    ensures permutes(s.update(a, s[b]).update(b, s[a]), t, start, end,
        f.update(a, f[b]).update(b, f[a]), g.update(f[a], b).update(f[b], a)),
{
    let s2 = s.update(a, s[b]).update(b, s[a]);
    let f2 = f.update(a, f[b]).update(b, f[a]);
    let g2 = g.update(f[a], b).update(f[b], a);
    assert forall|i: int| start <= i < end implies start <= #[trigger] f2[i] < end && s2[i] == t[f2[i]] && g2[f2[i]] == i by {
        if i == b { assert(f2[i] == f[a]); } else if i == a { assert(f2[i] == f[b]); } else {
            assert(f2[i] == f[i]);
            assert(f[i] != f[a] && f[i] != f[b]) by { assert(g[f[i]] == i && g[f[a]] == a && g[f[b]] == b); }
        }
    }
    assert forall|j: int| start <= j < end implies start <= #[trigger] g2[j] < end && f2[g2[j]] == j by {
        if j == f[b] { } else if j == f[a] { } else {
            assert(g2[j] == g[j]);
            assert(g[j] != a && g[j] != b) by { assert(f[g[j]] == j); }
        }
    }
}

proof fn permutes_trans<T>(a: Seq<T>, b: Seq<T>, c: Seq<T>, start: int, end: int,
    f1: Seq<int>, g1: Seq<int>, f2: Seq<int>, g2: Seq<int>)
    requires permutes(a, b, start, end, f1, g1), permutes(b, c, start, end, f2, g2),
    ensures permutes(a, c, start, end,
        Seq::new(a.len(), |i: int| if start <= i < end { f2[f1[i]] } else { i }),
        Seq::new(a.len(), |j: int| if start <= j < end { g1[g2[j]] } else { j })),
{
    let f = Seq::new(a.len(), |i: int| if start <= i < end { f2[f1[i]] } else { i });
    let g = Seq::new(a.len(), |j: int| if start <= j < end { g1[g2[j]] } else { j });
    assert forall|i: int| start <= i < end implies start <= #[trigger] f[i] < end && a[i] == c[f[i]] && g[f[i]] == i by {
        assert(start <= f1[i] < end);
        assert(start <= f2[f1[i]] < end);
    }
    assert forall|j: int| start <= j < end implies start <= #[trigger] g[j] < end && f[g[j]] == j by {
        assert(start <= g2[j] < end);
        assert(start <= g1[g2[j]] < end);
    }
}

/// Permuting `[start, mid)` and fixing `[mid, end)` permutes `[start, end)`.
proof fn permutes_widen<T>(a: Seq<T>, b: Seq<T>, start: int, mid: int, end: int, f: Seq<int>, g: Seq<int>)
    requires permutes(a, b, start, mid, f, g), mid <= end <= a.len(),
        forall|i: int| mid <= i < end ==> #[trigger] a[i] == b[i],
    ensures permutes(a, b, start, end,
        Seq::new(a.len(), |i: int| if i < mid { f[i] } else { i }),
        Seq::new(a.len(), |j: int| if j < mid { g[j] } else { j })),
{
}

/// Permuting `[lo, hi)` and fixing the rest permutes `[0, len)`.
proof fn permutes_embed<T>(a: Seq<T>, b: Seq<T>, lo: int, hi: int, f: Seq<int>, g: Seq<int>)
    requires permutes(a, b, lo, hi, f, g), forall|i: int| 0 <= i < a.len() && !(lo <= i < hi) ==> #[trigger] a[i] == b[i],
    ensures permutes(a, b, 0, a.len() as int,
        Seq::new(a.len(), |i: int| if lo <= i < hi { f[i] } else { i }),
        Seq::new(a.len(), |j: int| if lo <= j < hi { g[j] } else { j })),
{
}

proof fn same_values_from<T>(s: Seq<T>, t: Seq<T>, start: int, end: int, f: Seq<int>, g: Seq<int>)
    requires permutes(s, t, start, end, f, g),
    ensures same_values(s, t, start, end),
{
}
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result == (left.last < right.last || (left.last == right.last && left.first > right.first))
))]
fn interval_less(left: Interval, right: Interval) -> bool {
    left.last < right.last || (left.last == right.last && left.first > right.first)
}

#[cfg(not(verus_keep_ghost))]
impl SortKey for Interval {
    #[inline(always)]
    fn less(self, other: Self) -> bool { interval_less(self, other) }
}

#[cfg(not(verus_keep_ghost))]
impl SortKey for usize {
    #[inline(always)]
    fn less(self, other: Self) -> bool { self < other }
}

#[cfg(verus_keep_ghost)]
verus! {
impl SortKey for Interval {
    closed spec fn lt(self, other: Self) -> bool {
        self.last < other.last || (self.last == other.last && self.first > other.first)
    }

    fn less(self, other: Self) -> (result: bool) { interval_less(self, other) }

    proof fn strict_total(a: Self, b: Self, c: Self) {}
}

impl SortKey for usize {
    closed spec fn lt(self, other: Self) -> bool { self < other }

    fn less(self, other: Self) -> (result: bool) { self < other }

    proof fn strict_total(a: Self, b: Self, c: Self) {}
}
}

/// Sort `items[start..end]` by increasing tail rank, then decreasing head rank.
/// The key is the whole interval, so the result is unique.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires start <= end <= old(items).len(),
    ensures
        final(items)@.len() == old(items)@.len(),
        forall|i: int| 0 <= i < old(items)@.len() && !(start <= i < end) ==> final(items)@[i] == old(items)@[i],
        same_values(final(items)@, old(items)@, start as int, end as int),
        sorted_range(final(items)@, start as int, end as int),
))]
#[inline(always)]
fn sort_intervals(items: &mut Vec<Interval>, start: usize, end: usize) {
    heap_sort(items, start, end);
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires end <= old(items).len(),
    ensures
        final(items)@.len() == old(items)@.len(),
        forall|i: int| end <= i < old(items)@.len() ==> final(items)@[i] == old(items)@[i],
        same_values(final(items)@, old(items)@, 0, end as int),
        sorted_range(final(items)@, 0, end as int),
))]
#[inline(always)]
fn sort_vertices(items: &mut Vec<usize>, end: usize) {
    heap_sort(items, 0, end);
}

/// Insertion sort of a short range, with the contract of [heap_sort].
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires start <= end <= old(items).len(),
    ensures
        final(items)@.len() == old(items)@.len(),
        forall|i: int| 0 <= i < old(items)@.len() && !(start <= i < end) ==> final(items)@[i] == old(items)@[i],
        same_values(final(items)@, old(items)@, start as int, end as int),
        sorted_range(final(items)@, start as int, end as int),
))]
fn insertion_sort<T: SortKey>(items: &mut Vec<T>, start: usize, end: usize) {
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost origin = items@;
        let ghost mut f = identity(origin.len() as int);
        let ghost mut g = identity(origin.len() as int);
    }
    #[cfg(verus_keep_ghost)]
    proof! { permutes_refl(origin, start as int, end as int); }
    if end - start < 2 {
        #[cfg(verus_keep_ghost)]
        proof! { same_values_from(items@, origin, start as int, end as int, f, g); }
        return;
    }
    let mut i = start + 1;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            start < i <= end, end <= items@.len(), items@.len() == origin.len(), origin == old(items)@,
            forall|k: int| 0 <= k < origin.len() && !(start <= k < end) ==> items@[k] == origin[k],
            permutes(items@, origin, start as int, end as int, f, g),
            sorted_range(items@, start as int, i as int),
        decreases end - i,
    ))]
    while i < end {
        let mut j = i;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                start <= j <= i < end, end <= items@.len(), items@.len() == origin.len(), origin == old(items)@,
                forall|k: int| 0 <= k < origin.len() && !(start <= k < end) ==> items@[k] == origin[k],
                permutes(items@, origin, start as int, end as int, f, g),
                forall|a: int, b: int| start <= a < b <= i && a != j && b != j
                    ==> le(#[trigger] items@[a], #[trigger] items@[b]),
                forall|b: int| j < b <= i ==> le(items@[j as int], #[trigger] items@[b]),
            decreases j,
        ))]
        while j > start && items[j].less(items[j - 1]) {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = items@; }
            #[cfg(verus_keep_ghost)]
            proof! {
                permutes_swap(before, origin, start as int, end as int, f, g, j - 1, j as int);
                let fa = f[j - 1];
                let fb = f[j as int];
                g = g.update(fa, j as int).update(fb, j - 1);
                f = f.update(j - 1, fb).update(j as int, fa);
            }
            let low = items[j];
            let high = items[j - 1];
            items[j - 1] = low;
            items[j] = high;
            #[cfg(verus_keep_ghost)]
            proof! {
                let x = before[j as int];
                let y = before[j - 1];
                assert(items@ == before.update(j - 1, x).update(j as int, y));
                T::strict_total(x, y, x);
                assert forall|a: int, b: int| start <= a < b <= i && a != j - 1 && b != j - 1
                    implies le(#[trigger] items@[a], #[trigger] items@[b]) by {
                    if b == j {
                        assert(le(before[a], before[j - 1]));
                    } else if a == j {
                        assert(le(before[j - 1], before[b]));
                    } else {
                        assert(le(before[a], before[b]));
                    }
                }
                assert forall|b: int| j - 1 < b <= i implies le(items@[j - 1], #[trigger] items@[b]) by {
                    if b == j { } else { assert(le(before[j as int], before[b])); }
                }
            }
            j -= 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|a: int, b: int| start <= a < b < i + 1
                implies !(#[trigger] items@[b]).lt(#[trigger] items@[a]) by {
                if b == j && a < j {
                    assert(!items@[j as int].lt(items@[j - 1]));
                    if a < j - 1 {
                        assert(le(items@[a], items@[j - 1]));
                        le_trans(items@[a], items@[j - 1], items@[j as int]);
                    }
                } else if a == j {
                    assert(le(items@[j as int], items@[b]));
                } else {
                    assert(le(items@[a], items@[b]));
                }
            }
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { same_values_from(items@, origin, start as int, end as int, f, g); }
}

/// In-place heapsort of `items[start..end]`. Values outside the range stay put.
/// Short ranges use insertion sort.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires start <= end <= old(items).len(),
    ensures
        final(items)@.len() == old(items)@.len(),
        forall|i: int| 0 <= i < old(items)@.len() && !(start <= i < end) ==> final(items)@[i] == old(items)@[i],
        same_values(final(items)@, old(items)@, start as int, end as int),
        sorted_range(final(items)@, start as int, end as int),
))]
pub(crate) fn heap_sort<T: SortKey>(items: &mut Vec<T>, start: usize, end: usize) {
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost origin = items@;
        let ghost mut f = identity(origin.len() as int);
        let ghost mut g = identity(origin.len() as int);
    }
    #[cfg(verus_keep_ghost)]
    proof! { permutes_refl(origin, start as int, end as int); }
    let count = end - start;
    if count < 2 {
        #[cfg(verus_keep_ghost)]
        proof! { same_values_from(items@, origin, start as int, end as int, f, g); }
        return;
    }
    if count <= 16 {
        insertion_sort(items, start, end);
        return;
    }
    let mut node = count / 2;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            start <= end <= items@.len(), count == end - start, count >= 2, node <= count / 2,
            items@.len() == origin.len(), origin == old(items)@,
            forall|i: int| 0 <= i < origin.len() && !(start <= i < end) ==> items@[i] == origin[i],
            permutes(items@, origin, start as int, end as int, f, g),
            heap_except(items@, start as int, node as int, count as int, -1),
        decreases node,
    ))]
    while node > 0 {
        node -= 1;
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost mid = items@; }
        sift_down(items, start, node, node, count);
        #[cfg(verus_keep_ghost)]
        proof! {
            let (f1, g1) = choose|f1: Seq<int>, g1: Seq<int>| #[trigger] permutes(items@, mid, start as int, end as int, f1, g1);
            permutes_trans(items@, mid, origin, start as int, end as int, f1, g1, f, g);
            f = Seq::new(items@.len(), |i: int| if start <= i < end { f[f1[i]] } else { i });
            g = Seq::new(items@.len(), |j: int| if start <= j < end { g1[g[j]] } else { j });
        }
    }
    let mut size = count;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            start <= end <= items@.len(), count == end - start, 1 <= size <= count,
            items@.len() == origin.len(), origin == old(items)@,
            forall|i: int| 0 <= i < origin.len() && !(start <= i < end) ==> items@[i] == origin[i],
            permutes(items@, origin, start as int, end as int, f, g),
            heap_except(items@, start as int, 0, size as int, -1),
            sorted_range(items@, start + size, end as int),
            forall|i: int, j: int| 0 <= i < size && size <= j < count
                ==> le(#[trigger] items@[start + i], #[trigger] items@[start + j]),
        decreases size,
    ))]
    while size > 1 {
        size -= 1;
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = items@; }
        #[cfg(verus_keep_ghost)]
        proof! {
            permutes_swap(before, origin, start as int, end as int, f, g, start as int, start + size);
            let fa = f[start as int];
            let fb = f[start + size];
            g = g.update(fa, start + size).update(fb, start as int);
            f = f.update(start as int, fb).update(start + size, fa);
        }
        let top = items[start];
        let bottom = items[start + size];
        items[start] = bottom;
        items[start + size] = top;
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost after = items@; }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(after == before.update(start as int, before[start + size]).update(start + size, before[start as int]));
            assert(heap_except(after, start as int, 0, size as int, 0)) by {
                assert forall|i: int| 1 <= i < size && parent(i) >= 0 && parent(i) != 0
                    implies #[trigger] heap_edge(after, start as int, i) by {
                    assert(heap_edge(before, start as int, i));
                }
            }
            assert forall|i: int, j: int| 0 <= i < size && size <= j < count
                implies le(#[trigger] after[start + i], #[trigger] after[start + j]) by {
                if j == size {
                    if i == 0 {
                        heap_root_max(before, start as int, size + 1, size as int);
                    } else {
                        heap_root_max(before, start as int, size + 1, i);
                    }
                } else {
                    let k = if i == 0 { size as int } else { i };
                    assert(le(before[start + k], before[start + j]));
                }
            }
            assert(sorted_range(after, start + size, end as int)) by {
                assert forall|i: int, j: int| start + size <= i < j < end
                    implies !(#[trigger] after[j]).lt(#[trigger] after[i]) by {
                    if i == start + size {
                        assert(le(before[start + 0], before[start + (j - start)]));
                    } else {
                        assert(!before[j].lt(before[i]));
                    }
                }
            }
        }
        sift_down(items, start, 0, 0, size);
        #[cfg(verus_keep_ghost)]
        proof! {
            let (f1, g1) = choose|f1: Seq<int>, g1: Seq<int>| #[trigger] permutes(items@, after, start as int, start + size, f1, g1);
            permutes_widen(items@, after, start as int, start + size, end as int, f1, g1);
            let f2 = Seq::new(items@.len(), |i: int| if i < start + size { f1[i] } else { i });
            let g2 = Seq::new(items@.len(), |j: int| if j < start + size { g1[j] } else { j });
            assert forall|i: int, j: int| 0 <= i < size && size <= j < count
                implies le(#[trigger] items@[start + i], #[trigger] items@[start + j]) by {
                let k = f1[start + i];
                assert(items@[start + i] == after[k]);
                assert(items@[start + j] == after[start + j]);
                assert(le(after[start + (k - start)], after[start + j]));
            }
            assert(sorted_range(items@, start + size, end as int)) by {
                assert forall|i: int, j: int| start + size <= i < j < end
                    implies !(#[trigger] items@[j]).lt(#[trigger] items@[i]) by {
                    assert(items@[i] == after[i] && items@[j] == after[j]);
                }
            }
            permutes_trans(items@, after, origin, start as int, end as int, f2, g2, f, g);
            f = Seq::new(items@.len(), |i: int| if start <= i < end { f[f2[i]] } else { i });
            g = Seq::new(items@.len(), |j: int| if start <= j < end { g2[g[j]] } else { j });
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        same_values_from(items@, origin, start as int, end as int, f, g);
        assert forall|i: int, j: int| start <= i < j < end
            implies !(#[trigger] items@[j]).lt(#[trigger] items@[i]) by {
            if i == start as int {
                assert(le(items@[start + 0], items@[start + (j - start)]));
            }
        }
    }
}

/// Restore the heap order below `node`, the only parent whose children may
/// exceed it. Above `root`, the heap is left alone.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires
        start + size <= old(items).len(), root <= node < size,
        heap_except(old(items)@, start as int, root as int, size as int, node as int),
        node > root ==> forall|c: int| 1 <= c < size && parent(c) == node
            ==> le(#[trigger] old(items)@[start + c], old(items)@[start + parent(node as int)]),
    ensures
        final(items)@.len() == old(items)@.len(),
        forall|i: int| 0 <= i < old(items)@.len() && !(start <= i < start + size) ==> final(items)@[i] == old(items)@[i],
        same_values(final(items)@, old(items)@, start as int, start + size),
        heap_except(final(items)@, start as int, root as int, size as int, -1),
))]
// `root` bounds the heap only in the specification.
#[cfg_attr(not(verus_keep_ghost), allow(unused_variables))]
fn sift_down<T: SortKey>(items: &mut Vec<T>, start: usize, root: usize, node: usize, size: usize) {
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost origin = items@;
        let ghost mut f = identity(origin.len() as int);
        let ghost mut g = identity(origin.len() as int);
    }
    #[cfg(verus_keep_ghost)]
    proof! { permutes_refl(origin, start as int, start + size); }
    let mut node = node;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            start + size <= items@.len(), root <= node < size, items@.len() == origin.len(), origin == old(items)@,
            forall|i: int| 0 <= i < origin.len() && !(start <= i < start + size) ==> items@[i] == origin[i],
            permutes(items@, origin, start as int, start + size, f, g),
            heap_except(items@, start as int, root as int, size as int, node as int),
            node > root ==> forall|c: int| 1 <= c < size && parent(c) == node
                ==> le(#[trigger] items@[start + c], items@[start + parent(node as int)]),
        decreases size - node,
    ))]
    loop {
        if node >= size / 2 {
            #[cfg(verus_keep_ghost)]
            proof! {
                same_values_from(items@, origin, start as int, start + size, f, g);
                assert forall|i: int| 1 <= i < size && parent(i) >= root
                    implies #[trigger] heap_edge(items@, start as int, i) by {
                    assert(parent(i) != node);
                }
            }
            return;
        }
        #[cfg(verus_keep_ghost)]
        proof! { assert(2 * node + 2 <= size); assert(start + size <= items.len()); }
        let left = 2 * node + 1;
        let right = left + 1;
        let child = if right < size && items[start + left].less(items[start + right]) { right } else { left };
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(parent(left as int) == node && parent(right as int) == node);
            T::strict_total(items@[start + child], items@[start + child], items@[start + child]);
            T::strict_total(items@[start + left], items@[start + right], items@[start + left]);
            assert(right < size ==> le(items@[start + left], items@[start + child])
                && le(items@[start + right], items@[start + child]));
        }
        if !items[start + node].less(items[start + child]) {
            #[cfg(verus_keep_ghost)]
            proof! {
                same_values_from(items@, origin, start as int, start + size, f, g);
                assert forall|i: int| 1 <= i < size && parent(i) >= root
                    implies #[trigger] heap_edge(items@, start as int, i) by {
                    if parent(i) == node {
                        assert(i == left || i == right);
                        le_trans(items@[start + i], items@[start + child], items@[start + node]);
                    }
                }
            }
            return;
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = items@; }
        #[cfg(verus_keep_ghost)]
        proof! {
            permutes_swap(before, origin, start as int, start + size, f, g, start + node, start + child);
            let fa = f[start + node];
            let fb = f[start + child];
            g = g.update(fa, start + child).update(fb, start + node);
            f = f.update(start + node, fb).update(start + child, fa);
        }
        let high = items[start + child];
        let low = items[start + node];
        items[start + node] = high;
        items[start + child] = low;
        #[cfg(verus_keep_ghost)]
        proof! {
            let after = items@;
            assert(after == before.update(start + node, before[start + child]).update(start + child, before[start + node]));
            T::strict_total(before[start + node], before[start + child], before[start + node]);
            assert forall|i: int| 1 <= i < size && parent(i) >= root && parent(i) != child
                implies #[trigger] heap_edge(after, start as int, i) by {
                if parent(i) == node {
                    if i != child {
                        assert(i == left || i == right);
                        assert(le(before[start + i], before[start + child]));
                    }
                } else if i == node {
                    assert(le(before[start + child], before[start + parent(node as int)]));
                } else {
                    assert(i != child);
                    assert(heap_edge(before, start as int, i));
                    assert(parent(i) < i);
                }
            }
            assert forall|c: int| 1 <= c < size && parent(c) == child
                implies le(#[trigger] after[start + c], after[start + parent(child as int)]) by {
                assert(heap_edge(before, start as int, c));
                assert(c > child);
            }
        }
        node = child;
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        result is Ok ==> final(buffer)@ == old(buffer)@.push(value),
        result is Err ==> final(buffer)@ == old(buffer)@ && result == Err::<(), RepairError>(RepairError::Allocation),
))]
#[inline(always)]
fn push<T>(buffer: &mut Vec<T>, value: T) -> Result<(), RepairError> {
    if buffer.try_reserve(1).is_err() {
        return Err(RepairError::Allocation);
    }
    buffer.push(value);
    Ok(())
}

#[cfg(verus_keep_ghost)]
verus! {
/// The identity order over `n` vertices.
pub open spec fn identity_positions(n: int) -> Seq<usize> {
    Seq::new(n as nat, |v: int| v as usize)
}
}

#[cfg(verus_keep_ghost)]
verus! {
/// Compressed rows: row `u` of the graph is `readers[offsets[u]..offsets[u + 1]]`.
pub open spec fn rows_ok(vertices: int, offsets: Seq<u32>, readers: Seq<u32>) -> bool {
    &&& offsets.len() == vertices + 1
    &&& offsets[0] == 0
    &&& offsets[vertices] as int == readers.len()
    &&& forall|u: int| 0 <= u < vertices ==> offsets[u] <= #[trigger] offsets[u + 1] && (offsets[u + 1] as int) <= readers.len()
}

pub open spec fn rows_graph(vertices: int, offsets: Seq<u32>, readers: Seq<u32>) -> Seq<Seq<usize>> {
    Seq::new(vertices as nat, |u: int| Seq::new((offsets[u + 1] - offsets[u]) as nat,
        |k: int| readers[offsets[u] + k] as usize))
}

pub open spec fn widen(s: Seq<u32>) -> Seq<usize> { Seq::new(s.len(), |i: int| s[i] as usize) }

/// Well-formed rows whose edges all run forward in `order`, or in vertex
/// order when there is none.
pub open spec fn valid_rows(vertices: int, offsets: Seq<u32>, readers: Seq<u32>, order: Option<&[u32]>) -> bool {
    let g = rows_graph(vertices, offsets, readers);
    &&& rows_ok(vertices, offsets, readers)
    &&& match order {
        None => respects(g, identity_positions(vertices)),
        Some(order) => orders(widen(order@), g),
    }
}

/// `order` lists the vertices of a topological order of `g`.
pub open spec fn orders(order: Seq<usize>, g: Seq<Seq<usize>>) -> bool {
    &&& order.len() == g.len()
    &&& exists|positions: Seq<usize>| inverse(order, positions) && respects(g, positions)
}

/// An order has one inverse.
proof fn inverse_unique(order: Seq<usize>, p: Seq<usize>, q: Seq<usize>)
    requires inverse(order, p), inverse(order, q),
    ensures p == q,
{
    assert forall|v: int| 0 <= v < p.len() implies p[v] == q[v] by {
        let i = p[v] as int;
        assert(order[i] as int == v);
        assert(q[order[i] as int] as int == i);
    }
    assert(p =~= q);
}

/// The entries of an order with an inverse are distinct vertices in range.
proof fn inverse_distinct(order: Seq<usize>, p: Seq<usize>, i: int, j: int)
    requires inverse(order, p), 0 <= i < j < order.len(),
    ensures order[i] != order[j],
{
    if order[i] == order[j] {
        assert(p[order[i] as int] as int == i && p[order[j] as int] as int == j);
    }
}
}

/// Check a compiled graph and its order: the rows are well formed and every
/// edge runs forward in `order`, or in vertex order when `order` is `None`.
/// Only an allocation failure rejects a valid graph.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        result is Ok ==> valid_rows(vertices as int, offsets@, readers@, order),
        result is Err && !(result->Err_0 is Allocation) ==> !valid_rows(vertices as int, offsets@, readers@, order),
))]
pub fn validate_rows(vertices: usize, offsets: &[u32], readers: &[u32], order: Option<&[u32]>) -> Result<(), RepairError> {
    check_rows(vertices, offsets, readers)?;
    match order {
        None => validate_rows_in(vertices, offsets, readers, None),
        Some(order) => {
            let positions = order_positions(vertices, order)?;
            let result = validate_rows_in(vertices, offsets, readers, Some(&positions));
            #[cfg(verus_keep_ghost)]
            proof! {
                let g = rows_graph(vertices as int, offsets@, readers@);
                assert forall|p: Seq<usize>| inverse(widen(order@), p) implies p == positions@ by {
                    inverse_unique(widen(order@), p, positions@);
                }
                if result is Ok {
                    assert(inverse(widen(order@), positions@) && respects(g, positions@));
                }
            }
            result
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result is Ok <==> rows_ok(vertices as int, offsets@, readers@),
))]
fn check_rows(vertices: usize, offsets: &[u32], readers: &[u32]) -> Result<(), RepairError> {
    if offsets.len() != vertices.wrapping_add(1) || vertices == usize::MAX || offsets[0] != 0
        || offsets[vertices] as usize != readers.len()
    {
        return Err(RepairError::WrongVertexCount { expected: vertices, actual: offsets.len() });
    }
    let mut u = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            offsets@.len() == vertices + 1, u <= vertices,
            forall|w: int| 0 <= w < u ==> offsets@[w] <= #[trigger] offsets@[w + 1] && (offsets@[w + 1] as int) <= readers@.len(),
        decreases vertices - u,
    ))]
    while u < vertices {
        if offsets[u] > offsets[u + 1] || offsets[u + 1] as usize > readers.len() {
            return Err(RepairError::InvalidOrder { vertex: u, position: offsets[u] as usize });
        }
        u += 1;
    }
    Ok(())
}

/// The inverse of `order`, if it is a permutation of the vertices.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        result is Ok ==> inverse(widen(order@), result->Ok_0@) && result->Ok_0@.len() == vertices,
        result is Err && !(result->Err_0 is Allocation)
            ==> forall|p: Seq<usize>| !(inverse(widen(order@), p) && p.len() == vertices),
))]
fn order_positions(vertices: usize, order: &[u32]) -> Result<Vec<usize>, RepairError> {
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost o = widen(order@); }
    if order.len() != vertices {
        #[cfg(verus_keep_ghost)]
        proof! { assert forall|p: Seq<usize>| !(inverse(o, p) && p.len() == vertices) by {} }
        return Err(RepairError::WrongVertexCount { expected: vertices, actual: order.len() });
    }
    let mut positions: Vec<usize> = vec![usize::MAX; vertices];
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|w: int| 0 <= w < vertices implies #[trigger] positions@[w] == usize::MAX by {
            assert(vstd::pervasive::cloned(usize::MAX, positions@[w]));
        }
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            o == widen(order@), o.len() == vertices, positions@.len() == vertices, i <= vertices,
            forall|j: int| 0 <= j < i ==> (#[trigger] o[j] as int) < vertices && positions@[o[j] as int] as int == j,
            forall|w: int| 0 <= w < vertices && #[trigger] positions@[w] != usize::MAX
                ==> (positions@[w] as int) < i && o[positions@[w] as int] as int == w,
            forall|a: int, b: int| 0 <= a < b < i ==> #[trigger] o[a] != #[trigger] o[b],
        decreases vertices - i,
    ))]
    while i < vertices {
        let vertex = order[i] as usize;
        if vertex >= vertices || positions[vertex] != usize::MAX {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(o[i as int] == vertex);
                assert forall|p: Seq<usize>| !(inverse(o, p) && p.len() == vertices) by {
                    if inverse(o, p) && p.len() == vertices {
                        if vertex < vertices {
                            let j = positions@[vertex as int] as int;
                            assert(o[j] as int == vertex);
                            inverse_distinct(o, p, j, i as int);
                        }
                    }
                }
            }
            return Err(RepairError::InvalidOrder { vertex, position: i });
        }
        positions[vertex] = i;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(o[i as int] == vertex);
            assert forall|a: int, b: int| 0 <= a < b < i + 1 implies #[trigger] o[a] != #[trigger] o[b] by {
                if b == i { assert(positions@[o[a] as int] as int == a); }
            }
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(o.no_duplicates()) by {
            assert forall|a: int, b: int| 0 <= a < o.len() && 0 <= b < o.len() && a != b implies o[a] != o[b] by {
                if a < b { assert(o[a] != o[b]); } else { assert(o[b] != o[a]); }
            }
        }
        assert forall|w: int| 0 <= w < vertices implies
            (#[trigger] positions@[w] as int) < vertices && o[positions@[w] as int] as int == w by {
            distinct_covers(o, vertices as int, w);
            let j = choose|j: int| 0 <= j < o.len() && o[j] == w as usize;
            assert(positions@[o[j] as int] as int == j);
        }
    }
    Ok(positions)
}

/// Check every edge of well-formed rows against `positions`, or vertex order.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires
        rows_ok(vertices as int, offsets@, readers@),
        positions matches Some(p) ==> p@.len() == vertices,
    ensures result is Ok <==> respects(rows_graph(vertices as int, offsets@, readers@), match positions {
        None => identity_positions(vertices as int),
        Some(p) => p@,
    }),
))]
fn validate_rows_in(vertices: usize, offsets: &[u32], readers: &[u32], positions: Option<&Vec<usize>>) -> Result<(), RepairError> {
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost g = rows_graph(vertices as int, offsets@, readers@);
        let ghost p = match positions { None => identity_positions(vertices as int), Some(p) => p@ };
    }
    let mut from = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            rows_ok(vertices as int, offsets@, readers@), g == rows_graph(vertices as int, offsets@, readers@),
            p == match positions { None => identity_positions(vertices as int), Some(q) => q@ },
            p.len() == vertices, g.len() == vertices, from <= vertices,
            forall|u: int, k: int| 0 <= u < from && 0 <= k < g[u].len() ==> {
                &&& (#[trigger] g[u][k] as int) < p.len()
                &&& p[u] < p[g[u][k] as int]
            },
        decreases vertices - from,
    ))]
    while from < vertices {
        let own = match positions { None => from, Some(p) => p[from] };
        let end = offsets[from + 1] as usize;
        let mut edge = offsets[from] as usize;
        #[cfg(verus_keep_ghost)]
        proof! { assert(offsets@[from as int] <= offsets@[from + 1]); }
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                rows_ok(vertices as int, offsets@, readers@), g == rows_graph(vertices as int, offsets@, readers@),
                p == match positions { None => identity_positions(vertices as int), Some(q) => q@ },
                p.len() == vertices, g.len() == vertices, from < vertices, own == p[from as int],
                end == offsets@[from + 1], offsets@[from as int] <= edge <= end, end <= readers@.len(),
                g[from as int].len() == end - offsets@[from as int],
                forall|u: int, k: int| 0 <= u < g.len() && 0 <= k < g[u].len()
                    && (u < from || (u == from && k < edge - offsets@[from as int])) ==> {
                    &&& (#[trigger] g[u][k] as int) < p.len()
                    &&& p[u] < p[g[u][k] as int]
                },
            decreases end - edge,
        ))]
        while edge < end {
            let to = readers[edge] as usize;
            #[cfg(verus_keep_ghost)]
            proof! { assert(g[from as int][edge - offsets@[from as int]] == to); }
            if to >= vertices {
                return Err(RepairError::UnknownVertex(to));
            }
            let later = match positions { None => to, Some(p) => p[to] };
            if later <= own {
                return Err(RepairError::OrderViolation { from, to });
            }
            edge += 1;
        }
        from += 1;
    }
    Ok(())
}
