//! The warm sweep's dirty-slot scheduler.
//!
//! A frame's dirty slots are a bit set over execution ranks. The sweep visits
//! set bits from the lowest rank up and runs each slot once; when a step
//! reports that its readers must be notified, their ranks join the set. Readers
//! always rank after their producers, so a notified reader is still ahead of
//! the scan, even in the word being scanned.
//!
//! Verified with Verus (`proofs/robust_order.rs`): the visited ranks rise
//! strictly; the set ends empty; and every rank that started dirty, and every
//! reader of a step that notified, was visited or was cleared by a step (the
//! grid memo resolves a group's slots without running them).
//!
//! `install` assigns the ranks. Installed from a topological order, they put
//! every reader after its producers, which is the sweep's precondition
//! (`installed_order_ranks`).
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
#[cfg(verus_keep_ghost)]
use vstd::std_specs::bits::*;

use crate::batch_order::Adjacency;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const WORD_BITS: usize = 64;

/// A scheduled slot, which names its vertex.
#[cfg(not(verus_keep_ghost))]
pub(crate) trait Scheduled {
    fn vertex(&self) -> usize;
}

/// Builds the slot of each vertex an install visits.
#[cfg(not(verus_keep_ghost))]
pub(crate) trait Plan {
    type Slot: Scheduled + Copy;
    /// The slot to schedule for `vertex`, if it has a request.
    fn slot(&self, vertex: usize) -> Option<Self::Slot>;
}

/// One step of the sweep: run the slot at a rank.
#[cfg(not(verus_keep_ghost))]
pub(crate) trait SweepStep {
    type Slot: Scheduled + Copy;
    /// Run `slot`. Returns the number of computed slots and whether the
    /// slot's readers must be notified. The step may change dirty bits only
    /// at later ranks.
    fn run(&mut self, slot: Self::Slot, dirty: &mut Vec<u64>) -> (usize, bool);
}

#[cfg(verus_keep_ghost)]
verus! {
pub open spec fn bit(word: u64, j: u64) -> bool { (word >> j) & 1u64 == 1u64 }

/// Rank `q` is dirty.
pub open spec fn dirty_at(dirty: Seq<u64>, q: int) -> bool {
    &&& 0 <= q && q / 64 < dirty.len()
    &&& bit(dirty[q / 64], (q % 64) as u64)
}

/// `q` was run by one of `visits`.
pub open spec fn visited(visits: Seq<(int, bool)>, q: int) -> bool {
    exists|i: int| 0 <= i < visits.len() && (#[trigger] visits[i]).0 == q
}

pub trait Scheduled {
    spec fn spec_vertex(&self) -> int;

    fn vertex(&self) -> (vertex: usize)
        ensures vertex as int == self.spec_vertex();
}

pub open spec fn vertex_of<T: Scheduled>(slot: T) -> int { slot.spec_vertex() }

pub trait Plan {
    type Slot: Scheduled + Copy;

    /// `vertex` has a request.
    spec fn scheduled(&self, vertex: int) -> bool;

    fn slot(&self, vertex: usize) -> (out: Option<Self::Slot>)
        ensures
            out.is_some() == self.scheduled(vertex as int),
            out matches Some(slot) ==> vertex_of(slot) == vertex as int;
}

pub trait SweepStep {
    type Slot: Scheduled + Copy;

    /// The ranks run so far, each with whether its readers were notified.
    spec fn visits(&self) -> Seq<(int, bool)>;

    /// Later ranks a step resolved without running them.
    spec fn cleared(&self) -> ISet<int>;

    fn run(&mut self, slot: Self::Slot, dirty: &mut Vec<u64>, rank: Ghost<int>, count: Ghost<int>) -> (out: (usize, bool))
        ensures
            final(dirty)@.len() == old(dirty)@.len(),
            forall|q: int| q <= rank@ ==> #[trigger] dirty_at(final(dirty)@, q) == dirty_at(old(dirty)@, q),
            forall|q: int| #[trigger] dirty_at(final(dirty)@, q) && !dirty_at(old(dirty)@, q) ==> rank@ < q < count@,
            final(self).visits() == old(self).visits().push((rank@, out.1)),
            final(self).cleared() == old(self).cleared().union(
                ISet::new(|q: int| dirty_at(old(dirty)@, q) && !dirty_at(final(dirty)@, q)));
}

fn ghost_int(value: usize) -> (out: Ghost<int>)
    ensures out@ == value as int,
{
    Ghost(value as int)
}

proof fn set_bit(x: u64, k: u64, j: u64)
    requires k < 64, j < 64,
    ensures bit(x | (1u64 << k), j) == (j == k || bit(x, j)),
{
    assert(((x | (1u64 << k)) >> j) & 1u64 == 1u64 <==> (j == k || (x >> j) & 1u64 == 1u64)) by (bit_vector)
        requires k < 64, j < 64;
}

proof fn clear_lowest(x: u64, j: u64)
    requires x != 0, j < 64,
    ensures
        u64_trailing_zeros(x) < 64,
        bit(x, u64_trailing_zeros(x) as u64),
        j < u64_trailing_zeros(x) ==> !bit(x, j),
        bit(x & sub(x, 1), j) == (j != u64_trailing_zeros(x) as u64 && bit(x, j)),
{
    broadcast use axiom_u64_trailing_zeros;
    let t = u64_trailing_zeros(x) as u64;
    assert(x << sub(64, t) == 0);
    assert(((x & sub(x, 1)) >> j) & 1u64 == 1u64 <==> (j != t && (x >> j) & 1u64 == 1u64)) by (bit_vector)
        requires x != 0, t < 64, j < 64, (x >> t) & 1u64 == 1u64, x << sub(64, t) == 0u64;
}

proof fn zero_word(j: u64)
    requires j < 64,
    ensures !bit(0u64, j),
{
    assert((0u64 >> j) & 1u64 == 0u64) by (bit_vector);
}

proof fn nonzero_has_bit(x: u64)
    requires forall|j: u64| j < 64 ==> !#[trigger] bit(x, j),
    ensures x == 0,
{
    if x != 0 {
        clear_lowest(x, 0);
        assert(bit(x, u64_trailing_zeros(x) as u64));
    }
}
}

/// Add `rank` to the dirty set. `usize::MAX` names an unscheduled slot.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires rank == usize::MAX || (rank as int) < 64 * old(dirty)@.len(),
    ensures
        final(dirty)@.len() == old(dirty)@.len(),
        forall|q: int| #[trigger] dirty_at(final(dirty)@, q)
            == ((q == rank as int && rank != usize::MAX) || dirty_at(old(dirty)@, q)),
))]
pub(crate) fn mark_dirty(dirty: &mut Vec<u64>, rank: usize) {
    if rank != usize::MAX {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = dirty@; }
        let word = rank / WORD_BITS;
        let updated = dirty[word] | (1 << (rank % WORD_BITS));
        dirty[word] = updated;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|q: int| #[trigger] dirty_at(dirty@, q) == (q == rank as int || dirty_at(before, q)) by {
                if 0 <= q && q / 64 < dirty@.len() {
                    set_bit(before[word as int], (rank % 64) as u64, (q % 64) as u64);
                    if q / 64 != word as int { assert(dirty@[q / 64] == before[q / 64]); }
                }
            }
        }
    }
}

/// Visit the dirty slots in rank order. `execution[rank]` is the slot at a
/// rank, `ranks[vertex]` the rank of a vertex or `usize::MAX`, and `graph`
/// lists each vertex's readers. Returns the number of computed slots.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(computed =>
    requires
        64 * old(dirty)@.len() <= usize::MAX, execution@.len() <= 64 * old(dirty)@.len(),
        forall|q: int| #[trigger] dirty_at(old(dirty)@, q) ==> q < execution@.len(),
        ranks@.len() == graph.graph().len(),
        forall|v: int| 0 <= v < ranks@.len() ==> #[trigger] ranks@[v] == usize::MAX || (ranks@[v] as int) < execution@.len(),
        // Readers rank after their producers.
        forall|i: int| 0 <= i < execution@.len() ==> {
            let v = vertex_of(#[trigger] execution@[i]);
            &&& 0 <= v < graph.graph().len()
            &&& forall|k: int| 0 <= k < graph.graph()[v].len() ==> {
                let r = #[trigger] graph.graph()[v][k] as int;
                &&& r < ranks@.len()
                &&& ranks@[r] == usize::MAX || i < ranks@[r] as int
            }
        },
    ensures
        final(dirty)@.len() == old(dirty)@.len(),
        forall|q: int| !#[trigger] dirty_at(final(dirty)@, q),
        final(step).visits().subrange(0, old(step).visits().len() as int) == old(step).visits(),
        old(step).cleared().subset_of(final(step).cleared()),
        ({
            let runs = final(step).visits().subrange(old(step).visits().len() as int, final(step).visits().len() as int);
            &&& forall|a: int, b: int| 0 <= a < b < runs.len() ==> (#[trigger] runs[a]).0 < (#[trigger] runs[b]).0
            &&& forall|a: int| 0 <= a < runs.len() ==> 0 <= (#[trigger] runs[a]).0 < execution@.len()
            // Every dirty rank was run or resolved.
            &&& forall|q: int| #[trigger] dirty_at(old(dirty)@, q) ==> visited(runs, q) || final(step).cleared().contains(q)
            // Every reader of a notifying run was run or resolved.
            &&& forall|a: int, k: int| 0 <= a < runs.len() && (#[trigger] runs[a]).1 && ({
                    let v = vertex_of(execution@[runs[a].0]);
                    0 <= k < graph.graph()[v].len()
                }) ==> {
                let r = #[trigger] graph.graph()[vertex_of(execution@[runs[a].0])][k] as int;
                ranks@[r] == usize::MAX || visited(runs, ranks@[r] as int)
                    || final(step).cleared().contains(ranks@[r] as int)
            }
        }),
))]
pub(crate) fn sweep<S: SweepStep>(
    dirty: &mut Vec<u64>,
    execution: &[S::Slot],
    ranks: &[usize],
    graph: &(impl Adjacency + ?Sized),
    step: &mut S,
) -> usize {
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost initial = dirty@;
        let ghost start = step.visits().len() as int;
        let ghost g = graph.graph();
        let ghost count = execution@.len() as int;
        let ghost mut position: int = 0;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        sweep_begin::<S>(dirty@, *step, initial, execution@, ranks@, g, start, count);
    }
    let mut computed: usize = 0;
    let mut word = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            dirty@.len() == initial.len(), 64 * dirty@.len() <= usize::MAX, count <= 64 * dirty@.len(),
            word <= dirty@.len(), position == 64 * word,
            g == graph.graph(), count == execution@.len(), ranks@.len() == g.len(),
            forall|v: int| 0 <= v < ranks@.len() ==> #[trigger] ranks@[v] == usize::MAX || (ranks@[v] as int) < count,
            forall|i: int| 0 <= i < count ==> {
                let v = vertex_of(#[trigger] execution@[i]);
                &&& 0 <= v < g.len()
                &&& forall|k: int| 0 <= k < g[v].len() ==> {
                    let r = #[trigger] g[v][k] as int;
                    &&& r < ranks@.len()
                    &&& ranks@[r] == usize::MAX || i < ranks@[r] as int
                }
            },
            sweep_state::<S>(dirty@, *step, *old(step), initial, execution@, ranks@, g, start, position, count, 0),
        decreases dirty@.len() - word,
    ))]
    while word < dirty.len() {
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                dirty@.len() == initial.len(), 64 * dirty@.len() <= usize::MAX, count <= 64 * dirty@.len(),
                word < dirty@.len(), 64 * word <= position <= 64 * word + 64,
                g == graph.graph(), count == execution@.len(), ranks@.len() == g.len(),
                forall|v: int| 0 <= v < ranks@.len() ==> #[trigger] ranks@[v] == usize::MAX || (ranks@[v] as int) < count,
                forall|i: int| 0 <= i < count ==> {
                    let v = vertex_of(#[trigger] execution@[i]);
                    &&& 0 <= v < g.len()
                    &&& forall|k: int| 0 <= k < g[v].len() ==> {
                        let r = #[trigger] g[v][k] as int;
                        &&& r < ranks@.len()
                        &&& ranks@[r] == usize::MAX || i < ranks@[r] as int
                    }
                },
                sweep_state::<S>(dirty@, *step, *old(step), initial, execution@, ranks@, g, start, position, count, 0),
            decreases 64 * word + 64 - position,
        ))]
        while dirty[word] != 0 {
            let bits = dirty[word];
            let bit = bits.trailing_zeros() as usize;
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = dirty@; }
            dirty[word] = bits & (bits - 1);
            let rank = word * WORD_BITS + bit;
            #[cfg(verus_keep_ghost)]
            proof! {
                sweep_take::<S>(before, dirty@, *step, *old(step), initial, execution@, ranks@, g, start,
                    position, count, word as int, bits);
                assert(rank as int == 64 * word + u64_trailing_zeros(bits));
            }
            let slot = execution[rank];
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost taken = dirty@; let ghost ready = *step; }
            let (ran, notify) = step.run(slot, dirty, #[cfg(verus_keep_ghost)] ghost_int(rank),
                #[cfg(verus_keep_ghost)] ghost_int(execution.len()));
            #[cfg(verus_keep_ghost)]
            proof! {
                sweep_ran::<S>(taken, dirty@, ready, *step, *old(step), initial, execution@, ranks@, g, start,
                    rank as int, count, notify);
                assert(execution@[rank as int] == slot);
            }
            if notify {
                let readers = graph.successors(slot.vertex());
                let mut index = 0;
                #[cfg_attr(verus_keep_ghost, verus_spec(
                    invariant
                        index <= readers@.len(), readers@ == g[vertex_of(slot)],
                        0 <= vertex_of(slot) < g.len(), slot == execution@[rank as int],
                        dirty@.len() == initial.len(), 64 * dirty@.len() <= usize::MAX, count <= 64 * dirty@.len(),
                        0 <= rank < count, ranks@.len() == g.len(),
                        forall|v: int| 0 <= v < ranks@.len() ==> #[trigger] ranks@[v] == usize::MAX || (ranks@[v] as int) < count,
                        forall|k: int| 0 <= k < g[vertex_of(slot)].len() ==> {
                            let r = #[trigger] g[vertex_of(slot)][k] as int;
                            &&& r < ranks@.len()
                            &&& ranks@[r] == usize::MAX || rank < ranks@[r] as int
                        },
                        sweep_state::<S>(dirty@, *step, *old(step), initial, execution@, ranks@, g, start, rank + 1, count, 1),
                        forall|k: int| 0 <= k < index ==> {
                            let r = #[trigger] g[vertex_of(slot)][k] as int;
                            ranks@[r] == usize::MAX || dirty_at(dirty@, ranks@[r] as int)
                                || step.cleared().contains(ranks@[r] as int)
                                || visited(step.visits().subrange(start, step.visits().len() as int), ranks@[r] as int)
                        },
                        step.visits().len() > start && step.visits().last() == (rank as int, true),
                        step.visits().len() == ready.visits().len() + 1,
                    decreases readers@.len() - index,
                ))]
                while index < readers.len() {
                    #[cfg(verus_keep_ghost)]
                    proof_decl! { let ghost marking = dirty@; }
                    mark_dirty(dirty, ranks[readers[index]]);
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        let r0 = g[vertex_of(slot)][index as int] as int;
                        assert(readers@[index as int] as int == r0);
                        sweep_mark::<S>(marking, dirty@, *step, *old(step), initial, execution@, ranks@, g, start,
                            rank as int + 1, count, ranks@[readers@[index as int] as int]);
                        let r = g[vertex_of(slot)][index as int] as int;
                        assert(readers@[index as int] as int == r);
                        assert forall|k: int| 0 <= k < index + 1 implies {
                            let r = #[trigger] g[vertex_of(slot)][k] as int;
                            ranks@[r] == usize::MAX || dirty_at(dirty@, ranks@[r] as int)
                                || step.cleared().contains(ranks@[r] as int)
                                || visited(step.visits().subrange(start, step.visits().len() as int), ranks@[r] as int)
                        } by {
                            let r = g[vertex_of(slot)][k] as int;
                            if ranks@[r] != usize::MAX { assert(dirty_at(marking, ranks@[r] as int) ==> dirty_at(dirty@, ranks@[r] as int)); }
                        }
                    }
                    index += 1;
                }
                #[cfg(verus_keep_ghost)]
                proof! {
                    sweep_notified::<S>(dirty@, *step, *old(step), initial, execution@, ranks@, g, start,
                        rank as int + 1, count, rank as int);
                }
            }
            computed = computed.saturating_add(ran);
            #[cfg(verus_keep_ghost)]
            proof! { position = rank as int + 1; }
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            sweep_word_done::<S>(dirty@, *step, *old(step), initial, execution@, ranks@, g, start, position, count, word as int);
            position = 64 * (word as int + 1);
        }
        word += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        sweep_end::<S>(dirty@, *step, *old(step), initial, execution@, ranks@, g, start, position, count);
        assert(runs_since(*step, start) == step.visits().subrange(old(step).visits().len() as int, step.visits().len() as int));
    }
    computed
}

#[cfg(verus_keep_ghost)]
verus! {
/// The runs since `start`.
pub open spec fn runs_since<S: SweepStep>(step: S, start: int) -> Seq<(int, bool)> {
    step.visits().subrange(start, step.visits().len() as int)
}

/// Every reader of the notifying runs before index `upto` is run, resolved, or dirty.
pub open spec fn readers_owed<S: SweepStep>(dirty: Seq<u64>, step: S, execution: Seq<S::Slot>, ranks: Seq<usize>,
    g: Seq<Seq<usize>>, runs: Seq<(int, bool)>, upto: int) -> bool
{
    forall|a: int, k: int| 0 <= a < upto && (#[trigger] runs[a]).1 && ({
            let v = vertex_of(execution[runs[a].0]);
            0 <= k < g[v].len()
        }) ==> {
        let r = #[trigger] g[vertex_of(execution[runs[a].0])][k] as int;
        ranks[r] == usize::MAX || visited(runs, ranks[r] as int)
            || step.cleared().contains(ranks[r] as int) || dirty_at(dirty, ranks[r] as int)
    }
}

/// The sweep's facts at scan position `position`: bits below it are clear,
/// every set bit is a scheduled rank, the runs since `start` rise and precede
/// the position, and every rank owed a run is run, resolved, or still dirty.
/// The last `skip` runs may still be notifying their readers.
#[verifier::opaque]
pub open spec fn sweep_state<S: SweepStep>(dirty: Seq<u64>, step: S, first: S, initial: Seq<u64>,
    execution: Seq<S::Slot>, ranks: Seq<usize>, g: Seq<Seq<usize>>, start: int, position: int, count: int,
    skip: int) -> bool
{
    let runs = runs_since(step, start);
    &&& 0 <= start <= step.visits().len() && start == first.visits().len()
    &&& step.visits().subrange(0, start) == first.visits()
    &&& first.cleared().subset_of(step.cleared())
    &&& count == execution.len() && 0 <= skip <= runs.len()
    &&& forall|q: int| q < position ==> !#[trigger] dirty_at(dirty, q)
    &&& forall|q: int| #[trigger] dirty_at(dirty, q) ==> q < count
    &&& forall|a: int, b: int| 0 <= a < b < runs.len() ==> (#[trigger] runs[a]).0 < (#[trigger] runs[b]).0
    &&& forall|a: int| 0 <= a < runs.len() ==> 0 <= (#[trigger] runs[a]).0 < position && runs[a].0 < count
    &&& forall|q: int| #[trigger] dirty_at(initial, q) ==> visited(runs, q) || step.cleared().contains(q) || dirty_at(dirty, q)
    &&& readers_owed(dirty, step, execution, ranks, g, runs, runs.len() - skip)
}

/// Between taking the bit at `rank` and running its slot.
#[verifier::opaque]
pub open spec fn sweep_taken<S: SweepStep>(dirty: Seq<u64>, step: S, first: S, initial: Seq<u64>,
    execution: Seq<S::Slot>, ranks: Seq<usize>, g: Seq<Seq<usize>>, start: int, rank: int, count: int) -> bool
{
    let runs = runs_since(step, start);
    &&& 0 <= start <= step.visits().len() && start == first.visits().len()
    &&& step.visits().subrange(0, start) == first.visits()
    &&& first.cleared().subset_of(step.cleared())
    &&& count == execution.len() && 0 <= rank < count
    &&& forall|q: int| q <= rank ==> !#[trigger] dirty_at(dirty, q)
    &&& forall|q: int| #[trigger] dirty_at(dirty, q) ==> q < count
    &&& forall|a: int, b: int| 0 <= a < b < runs.len() ==> (#[trigger] runs[a]).0 < (#[trigger] runs[b]).0
    &&& forall|a: int| 0 <= a < runs.len() ==> 0 <= (#[trigger] runs[a]).0 < rank
    &&& forall|q: int| #[trigger] dirty_at(initial, q) ==> visited(runs, q) || step.cleared().contains(q)
        || dirty_at(dirty, q) || q == rank
    &&& forall|a: int, k: int| 0 <= a < runs.len() && (#[trigger] runs[a]).1 && ({
            let v = vertex_of(execution[runs[a].0]);
            0 <= k < g[v].len()
        }) ==> {
        let r = #[trigger] g[vertex_of(execution[runs[a].0])][k] as int;
        ranks[r] == usize::MAX || visited(runs, ranks[r] as int)
            || step.cleared().contains(ranks[r] as int) || dirty_at(dirty, ranks[r] as int) || ranks[r] == rank
    }
}

/// Before the first word, nothing has run.
proof fn sweep_begin<S: SweepStep>(dirty: Seq<u64>, step: S, initial: Seq<u64>,
    execution: Seq<S::Slot>, ranks: Seq<usize>, g: Seq<Seq<usize>>, start: int, count: int)
    requires
        dirty == initial, start == step.visits().len(), count == execution.len(),
        forall|q: int| #[trigger] dirty_at(dirty, q) ==> q < count,
    ensures sweep_state(dirty, step, step, initial, execution, ranks, g, start, 0, count, 0),
{
    reveal(sweep_state);
    let runs = runs_since(step, start);
    assert(runs.len() == 0);
    assert(step.visits().subrange(0, start) =~= step.visits());
    assert forall|q: int| q < 0 implies !#[trigger] dirty_at(dirty, q) by {}
}

/// Taking the lowest set bit of `word` finds the next rank past `position`.
proof fn sweep_take<S: SweepStep>(before: Seq<u64>, after: Seq<u64>, step: S, first: S, initial: Seq<u64>,
    execution: Seq<S::Slot>, ranks: Seq<usize>, g: Seq<Seq<usize>>, start: int, position: int, count: int,
    word: int, bits: u64)
    requires
        sweep_state(before, step, first, initial, execution, ranks, g, start, position, count, 0),
        0 <= word < before.len(), 64 * word <= position <= 64 * word + 64,
        bits == before[word], bits != 0,
        after == before.update(word, bits & sub(bits, 1)),
    ensures ({
        let rank = 64 * word + u64_trailing_zeros(bits);
        &&& u64_trailing_zeros(bits) < 64
        &&& position <= rank < count && rank < 64 * word + 64
        &&& sweep_taken(after, step, first, initial, execution, ranks, g, start, rank, count)
    }),
{
    reveal(sweep_state);
    reveal(sweep_taken);
    let t = u64_trailing_zeros(bits);
    clear_lowest(bits, 0);
    let rank = 64 * word + t;
    clear_lowest(bits, t as u64);
    assert((rank % 64) == t && rank / 64 == word);
    assert(dirty_at(before, rank));
    assert forall|q: int| q != rank implies #[trigger] dirty_at(after, q) == dirty_at(before, q) by {
        if 0 <= q && q / 64 == word {
            clear_lowest(bits, (q % 64) as u64);
        }
    }
    assert(!dirty_at(after, rank)) by { clear_lowest(bits, t as u64); }
    assert(rank >= position) by {
        if rank < position { assert(!dirty_at(before, rank)); }
    }
    assert forall|q: int| q <= rank implies !#[trigger] dirty_at(after, q) by {
        if q != rank && 0 <= q && q / 64 == word && q >= position {
            clear_lowest(bits, (q % 64) as u64);
        }
    }
    let runs = runs_since(step, start);
    assert forall|a: int, k: int| 0 <= a < runs.len() && (#[trigger] runs[a]).1 && ({
            let v = vertex_of(execution[runs[a].0]);
            0 <= k < g[v].len()
        }) implies {
        let r = #[trigger] g[vertex_of(execution[runs[a].0])][k] as int;
        ranks[r] == usize::MAX || visited(runs, ranks[r] as int)
            || step.cleared().contains(ranks[r] as int) || dirty_at(after, ranks[r] as int) || ranks[r] == rank
    } by {
        let r = g[vertex_of(execution[runs[a].0])][k] as int;
        assert(readers_owed(before, step, execution, ranks, g, runs, runs.len() as int));
    }
}

/// Running the slot at `rank` records the run and moves the position past it.
proof fn sweep_ran<S: SweepStep>(taken: Seq<u64>, after: Seq<u64>, ready: S, step: S, first: S, initial: Seq<u64>,
    execution: Seq<S::Slot>, ranks: Seq<usize>, g: Seq<Seq<usize>>, start: int, rank: int, count: int, notify: bool)
    requires
        sweep_taken(taken, ready, first, initial, execution, ranks, g, start, rank, count),
        after.len() == taken.len(),
        forall|q: int| q <= rank ==> #[trigger] dirty_at(after, q) == dirty_at(taken, q),
        forall|q: int| #[trigger] dirty_at(after, q) && !dirty_at(taken, q) ==> rank < q < count,
        step.visits() == ready.visits().push((rank, notify)),
        step.cleared() == ready.cleared().union(ISet::new(|q: int| dirty_at(taken, q) && !dirty_at(after, q))),
    ensures
        sweep_state(after, step, first, initial, execution, ranks, g, start, rank + 1, count, if notify { 1 } else { 0 }),
        step.visits().len() > start, step.visits().last() == (rank, notify),
{
    reveal(sweep_state);
    reveal(sweep_taken);
    let before_runs = runs_since(ready, start);
    let runs = runs_since(step, start);
    assert(runs =~= before_runs.push((rank, notify)));
    assert(step.visits().subrange(0, start) =~= ready.visits().subrange(0, start));
    assert forall|q: int| visited(before_runs, q) implies visited(runs, q) by {
        let i = choose|i: int| 0 <= i < before_runs.len() && (#[trigger] before_runs[i]).0 == q;
        assert(runs[i] == before_runs[i]);
    }
    assert(visited(runs, rank)) by { assert(runs[runs.len() - 1].0 == rank); }
    assert forall|q: int| #[trigger] dirty_at(taken, q) implies step.cleared().contains(q) || dirty_at(after, q) by {}
    assert forall|a: int, b: int| 0 <= a < b < runs.len() implies (#[trigger] runs[a]).0 < (#[trigger] runs[b]).0 by {
        if b < before_runs.len() { assert(runs[a] == before_runs[a] && runs[b] == before_runs[b]); }
        else { assert(runs[a] == before_runs[a]); }
    }
    assert forall|a: int| 0 <= a < runs.len() implies 0 <= (#[trigger] runs[a]).0 < rank + 1 && runs[a].0 < count by {
        if a < before_runs.len() { assert(runs[a] == before_runs[a]); }
    }
    assert forall|q: int| q < rank + 1 implies !#[trigger] dirty_at(after, q) by {}
    assert forall|q: int| #[trigger] dirty_at(after, q) implies q < count by {}
    assert forall|q: int| #[trigger] dirty_at(initial, q) implies visited(runs, q) || step.cleared().contains(q) || dirty_at(after, q) by {}
    let upto = runs.len() - (if notify { 1int } else { 0 });
    assert forall|a: int, k: int| 0 <= a < upto && (#[trigger] runs[a]).1 && ({
            let v = vertex_of(execution[runs[a].0]);
            0 <= k < g[v].len()
        }) implies {
        let r = #[trigger] g[vertex_of(execution[runs[a].0])][k] as int;
        ranks[r] == usize::MAX || visited(runs, ranks[r] as int)
            || step.cleared().contains(ranks[r] as int) || dirty_at(after, ranks[r] as int)
    } by {
        if a < before_runs.len() {
            assert(runs[a] == before_runs[a]);
        }
    }
    assert(readers_owed(after, step, execution, ranks, g, runs, upto));
}

proof fn sweep_mark<S: SweepStep>(marking: Seq<u64>, after: Seq<u64>, step: S, first: S, initial: Seq<u64>,
    execution: Seq<S::Slot>, ranks: Seq<usize>, g: Seq<Seq<usize>>, start: int, position: int, count: int, rank: usize)
    requires
        sweep_state(marking, step, first, initial, execution, ranks, g, start, position, count, 1),
        rank == usize::MAX || position <= rank < count,
        after.len() == marking.len(),
        forall|q: int| #[trigger] dirty_at(after, q) == ((q == rank as int && rank != usize::MAX) || dirty_at(marking, q)),
    ensures
        sweep_state(after, step, first, initial, execution, ranks, g, start, position, count, 1),
        forall|q: int| #[trigger] dirty_at(marking, q) ==> dirty_at(after, q),
        rank != usize::MAX ==> dirty_at(after, rank as int),
{
    reveal(sweep_state);
    let runs = runs_since(step, start);
    assert(readers_owed(marking, step, execution, ranks, g, runs, runs.len() - 1));
    assert forall|a: int, k: int| 0 <= a < runs.len() - 1 && (#[trigger] runs[a]).1 && ({
            let v = vertex_of(execution[runs[a].0]);
            0 <= k < g[v].len()
        }) implies {
        let r = #[trigger] g[vertex_of(execution[runs[a].0])][k] as int;
        ranks[r] == usize::MAX || visited(runs, ranks[r] as int)
            || step.cleared().contains(ranks[r] as int) || dirty_at(after, ranks[r] as int)
    } by {}
}

/// Once every reader of the last run is dirty, run, or resolved, no run is skipped.
proof fn sweep_notified<S: SweepStep>(dirty: Seq<u64>, step: S, first: S, initial: Seq<u64>,
    execution: Seq<S::Slot>, ranks: Seq<usize>, g: Seq<Seq<usize>>, start: int, position: int, count: int, rank: int)
    requires
        sweep_state(dirty, step, first, initial, execution, ranks, g, start, position, count, 1),
        step.visits().len() > start, step.visits().last() == (rank, true),
        0 <= rank < execution.len(),
        0 <= vertex_of(execution[rank]) < g.len(),
        forall|k: int| 0 <= k < g[vertex_of(execution[rank])].len() ==> {
            let r = #[trigger] g[vertex_of(execution[rank])][k] as int;
            ranks[r] == usize::MAX || dirty_at(dirty, ranks[r] as int)
                || step.cleared().contains(ranks[r] as int)
                || visited(runs_since(step, start), ranks[r] as int)
        },
    ensures sweep_state(dirty, step, first, initial, execution, ranks, g, start, position, count, 0),
{
    reveal(sweep_state);
    let runs = runs_since(step, start);
    assert(runs[runs.len() - 1] == step.visits().last());
    assert(readers_owed(dirty, step, execution, ranks, g, runs, runs.len() - 1));
    assert forall|a: int, k: int| 0 <= a < runs.len() && (#[trigger] runs[a]).1 && ({
            let v = vertex_of(execution[runs[a].0]);
            0 <= k < g[v].len()
        }) implies {
        let r = #[trigger] g[vertex_of(execution[runs[a].0])][k] as int;
        ranks[r] == usize::MAX || visited(runs, ranks[r] as int)
            || step.cleared().contains(ranks[r] as int) || dirty_at(dirty, ranks[r] as int)
    } by {
        if a == runs.len() - 1 { assert(runs[a].0 == rank); }
    }
}

proof fn sweep_word_done<S: SweepStep>(dirty: Seq<u64>, step: S, first: S, initial: Seq<u64>,
    execution: Seq<S::Slot>, ranks: Seq<usize>, g: Seq<Seq<usize>>, start: int, position: int, count: int, word: int)
    requires
        sweep_state(dirty, step, first, initial, execution, ranks, g, start, position, count, 0),
        0 <= word < dirty.len(), dirty[word] == 0u64, 64 * word <= position <= 64 * word + 64,
    ensures sweep_state(dirty, step, first, initial, execution, ranks, g, start, 64 * (word + 1), count, 0),
{
    reveal(sweep_state);
    assert forall|q: int| q < 64 * (word + 1) implies !#[trigger] dirty_at(dirty, q) by {
        if q >= position && 0 <= q && q / 64 == word {
            zero_word((q % 64) as u64);
        }
    }
    let runs = runs_since(step, start);
    assert forall|a: int| 0 <= a < runs.len() implies 0 <= (#[trigger] runs[a]).0 < 64 * (word + 1) && runs[a].0 < count by {}
}

proof fn sweep_end<S: SweepStep>(dirty: Seq<u64>, step: S, first: S, initial: Seq<u64>,
    execution: Seq<S::Slot>, ranks: Seq<usize>, g: Seq<Seq<usize>>, start: int, position: int, count: int)
    requires
        sweep_state(dirty, step, first, initial, execution, ranks, g, start, position, count, 0),
        position == 64 * dirty.len(),
    ensures
        forall|q: int| !#[trigger] dirty_at(dirty, q),
        ({
            let runs = runs_since(step, start);
            &&& step.visits().subrange(0, start) == first.visits()
            &&& first.cleared().subset_of(step.cleared())
            &&& forall|a: int, b: int| 0 <= a < b < runs.len() ==> (#[trigger] runs[a]).0 < (#[trigger] runs[b]).0
            &&& forall|a: int| 0 <= a < runs.len() ==> 0 <= (#[trigger] runs[a]).0 < count
            &&& forall|q: int| #[trigger] dirty_at(initial, q) ==> visited(runs, q) || step.cleared().contains(q)
            &&& forall|a: int, k: int| 0 <= a < runs.len() && (#[trigger] runs[a]).1 && ({
                    let v = vertex_of(execution[runs[a].0]);
                    0 <= k < g[v].len()
                }) ==> {
                let r = #[trigger] g[vertex_of(execution[runs[a].0])][k] as int;
                ranks[r] == usize::MAX || visited(runs, ranks[r] as int) || step.cleared().contains(ranks[r] as int)
            }
        }),
{
    reveal(sweep_state);
    assert forall|q: int| !#[trigger] dirty_at(dirty, q) by {
        if dirty_at(dirty, q) { assert(q / 64 < dirty.len()); }
    }
    let runs = runs_since(step, start);
    assert(readers_owed(dirty, step, execution, ranks, g, runs, runs.len() as int));
}
}

#[cfg(verus_keep_ghost)]
verus! {
use crate::batch_order::{inverse, respects};

/// The vertices an install visits: `start..end`, then `order`.
pub open spec fn visit_sequence(start: int, end: int, order: Seq<usize>) -> Seq<usize> {
    Seq::new((end - start) as nat, |i: int| (start + i) as usize) + order
}

/// After visiting `seq`, the slots from `base` on are the scheduled vertices of
/// `seq` in visit order, and `ranks` maps each of them to its slot. Other ranks
/// keep their values from `before`.
pub open spec fn installed<P: Plan>(plan: P, seq: Seq<usize>, base: int, before: Seq<usize>,
    ranks: Seq<usize>, execution: Seq<P::Slot>) -> bool
{
    &&& ranks.len() == before.len()
    &&& 0 <= base <= execution.len()
    &&& forall|v: int| 0 <= v < ranks.len() && !(seq.contains(v as usize) && plan.scheduled(v))
        ==> #[trigger] ranks[v] == before[v]
    &&& forall|i: int| 0 <= i < seq.len() && plan.scheduled(#[trigger] seq[i] as int) ==> {
        &&& base <= ranks[seq[i] as int] < execution.len()
        &&& vertex_of(execution[ranks[seq[i] as int] as int]) == seq[i] as int
    }
    &&& forall|i: int, j: int| 0 <= i < j < seq.len() && plan.scheduled(#[trigger] seq[i] as int)
        && plan.scheduled(#[trigger] seq[j] as int) ==> ranks[seq[i] as int] < ranks[seq[j] as int]
    &&& forall|j: int| base <= j < execution.len() ==> {
        let v = vertex_of(#[trigger] execution[j]);
        &&& 0 <= v < ranks.len() && ranks[v] as int == j
        &&& seq.contains(v as usize) && plan.scheduled(v)
    }
}

proof fn install_begin<P: Plan>(plan: P, seq: Seq<usize>, ranks: Seq<usize>, execution: Seq<P::Slot>)
    ensures installed(plan, seq.subrange(0, 0), execution.len() as int, ranks, ranks, execution),
{
    assert(seq.subrange(0, 0).len() == 0);
    assert forall|v: usize| !#[trigger] seq.subrange(0, 0).contains(v) by {}
}

/// Visiting one more vertex extends the install.
proof fn install_step<P: Plan>(plan: P, seq: Seq<usize>, p: int, base: int, before: Seq<usize>,
    ranks: Seq<usize>, execution: Seq<P::Slot>, next_ranks: Seq<usize>, next_execution: Seq<P::Slot>)
    requires
        0 <= p < seq.len(), seq.no_duplicates(),
        forall|i: int| 0 <= i < seq.len() ==> (#[trigger] seq[i] as int) < before.len(),
        installed(plan, seq.subrange(0, p), base, before, ranks, execution),
        execution.len() < usize::MAX,
        plan.scheduled(seq[p] as int) ==> {
            &&& next_ranks == ranks.update(seq[p] as int, execution.len() as usize)
            &&& next_execution.len() == execution.len() + 1
            &&& next_execution.subrange(0, execution.len() as int) == execution
            &&& vertex_of(next_execution[execution.len() as int]) == seq[p] as int
        },
        !plan.scheduled(seq[p] as int) ==> next_ranks == ranks && next_execution == execution,
    ensures installed(plan, seq.subrange(0, p + 1), base, before, next_ranks, next_execution),
{
    let prefix = seq.subrange(0, p);
    let next = seq.subrange(0, p + 1);
    let v0 = seq[p];
    assert(next =~= prefix.push(v0));
    // The new vertex is not in the prefix.
    assert(!prefix.contains(v0)) by {
        if prefix.contains(v0) {
            let i = choose|i: int| 0 <= i < prefix.len() && prefix[i] == v0;
            assert(seq[i] == seq[p]);
        }
    }
    assert forall|v: usize| #[trigger] next.contains(v) == (prefix.contains(v) || v == v0) by {
        if prefix.contains(v) {
            let i = choose|i: int| 0 <= i < prefix.len() && prefix[i] == v;
            assert(next[i] == v);
        }
        if v == v0 { assert(next[p] == v0); }
        if next.contains(v) {
            let i = choose|i: int| 0 <= i < next.len() && next[i] == v;
            if i < p { assert(prefix[i] == v); }
        }
    }
    if plan.scheduled(v0 as int) {
        let len = execution.len() as int;
        assert forall|j: int| 0 <= j < len implies next_execution[j] == execution[j] by {
            assert(next_execution.subrange(0, len)[j] == next_execution[j]);
        }
        assert forall|v: int| 0 <= v < next_ranks.len() && !(next.contains(v as usize) && plan.scheduled(v))
            implies #[trigger] next_ranks[v] == before[v] by {
            assert(v != v0 as int);
            assert(next_ranks[v] == ranks[v]);
        }
        assert forall|i: int| 0 <= i < next.len() && plan.scheduled(#[trigger] next[i] as int) implies {
            &&& base <= next_ranks[next[i] as int] < next_execution.len()
            &&& vertex_of(next_execution[next_ranks[next[i] as int] as int]) == next[i] as int
        } by {
            if i < p {
                assert(next[i] == prefix[i]);
                assert(prefix.contains(prefix[i]));
                assert(prefix[i] != v0);
                assert(next_ranks[next[i] as int] == ranks[prefix[i] as int]);
            }
        }
        assert forall|i: int, j: int| 0 <= i < j < next.len() && plan.scheduled(#[trigger] next[i] as int)
            && plan.scheduled(#[trigger] next[j] as int) implies next_ranks[next[i] as int] < next_ranks[next[j] as int] by {
            assert(next[i] == prefix[i]);
            assert(prefix.contains(prefix[i]));
            assert(prefix[i] != v0);
            if j < p {
                assert(next[j] == prefix[j]);
                assert(prefix.contains(prefix[j]));
                assert(prefix[j] != v0);
            }
        }
        assert forall|j: int| base <= j < next_execution.len() implies {
            let v = vertex_of(#[trigger] next_execution[j]);
            &&& 0 <= v < next_ranks.len() && next_ranks[v] as int == j
            &&& next.contains(v as usize) && plan.scheduled(v)
        } by {
            if j < len {
                let v = vertex_of(execution[j]);
                assert(next_execution[j] == execution[j]);
                assert(prefix.contains(v as usize));
                assert(v as usize != v0);
            }
        }
    } else {
        assert forall|i: int| 0 <= i < next.len() && plan.scheduled(#[trigger] next[i] as int) implies {
            &&& base <= next_ranks[next[i] as int] < next_execution.len()
            &&& vertex_of(next_execution[next_ranks[next[i] as int] as int]) == next[i] as int
        } by {
            assert(i < p);
            assert(next[i] == prefix[i]);
        }
        assert forall|i: int, j: int| 0 <= i < j < next.len() && plan.scheduled(#[trigger] next[i] as int)
            && plan.scheduled(#[trigger] next[j] as int) implies next_ranks[next[i] as int] < next_ranks[next[j] as int] by {
            assert(j < p);
            assert(next[i] == prefix[i] && next[j] == prefix[j]);
        }
        assert forall|j: int| base <= j < next_execution.len() implies {
            let v = vertex_of(#[trigger] next_execution[j]);
            &&& 0 <= v < next_ranks.len() && next_ranks[v] as int == j
            &&& next.contains(v as usize) && plan.scheduled(v)
        } by {}
    }
}

/// Installing a full topological order from empty ranks meets the sweep's
/// precondition: every rank is unscheduled or names a slot, and each reader of
/// a slot is unscheduled or ranks after it.
pub proof fn installed_order_ranks<P: Plan>(plan: P, g: Seq<Seq<usize>>, seq: Seq<usize>, positions: Seq<usize>,
    before: Seq<usize>, ranks: Seq<usize>, execution: Seq<P::Slot>)
    requires
        inverse(seq, positions), respects(g, positions), g.len() == seq.len(), before.len() == g.len(),
        installed(plan, seq, 0, before, ranks, execution),
        forall|v: int| 0 <= v < before.len() ==> #[trigger] before[v] == usize::MAX,
    ensures
        ranks.len() == g.len(),
        forall|v: int| 0 <= v < ranks.len() ==> #[trigger] ranks[v] == usize::MAX || (ranks[v] as int) < execution.len(),
        forall|i: int| 0 <= i < execution.len() ==> {
            let v = vertex_of(#[trigger] execution[i]);
            &&& 0 <= v < g.len()
            &&& forall|k: int| 0 <= k < g[v].len() ==> {
                let r = #[trigger] g[v][k] as int;
                &&& r < ranks.len()
                &&& ranks[r] == usize::MAX || i < ranks[r] as int
            }
        },
{
    assert forall|v: int| 0 <= v < ranks.len() implies #[trigger] ranks[v] == usize::MAX || (ranks[v] as int) < execution.len() by {
        if seq.contains(v as usize) && plan.scheduled(v) {
            assert(seq[positions[v] as int] as int == v);
            assert(plan.scheduled(seq[positions[v] as int] as int));
        }
    }
    assert forall|i: int| 0 <= i < execution.len() implies {
        let v = vertex_of(#[trigger] execution[i]);
        &&& 0 <= v < g.len()
        &&& forall|k: int| 0 <= k < g[v].len() ==> {
            let r = #[trigger] g[v][k] as int;
            &&& r < ranks.len()
            &&& ranks[r] == usize::MAX || i < ranks[r] as int
        }
    } by {
        let v = vertex_of(execution[i]);
        assert(0 <= v < ranks.len() && ranks[v] as int == i);
        assert forall|k: int| 0 <= k < g[v].len() implies {
            let r = #[trigger] g[v][k] as int;
            &&& r < ranks.len()
            &&& ranks[r] == usize::MAX || i < ranks[r] as int
        } by {
            let r = g[v][k] as int;
            assert(positions[v] < positions[r]);
            let pv = positions[v] as int;
            let pr = positions[r] as int;
            assert(seq[pv] as int == v && seq[pr] as int == r);
            if seq.contains(r as usize) && plan.scheduled(r) {
                assert(plan.scheduled(seq[pv] as int) && plan.scheduled(seq[pr] as int));
                assert(ranks[seq[pv] as int] < ranks[seq[pr] as int]);
            } else {
                assert(ranks[r] == before[r]);
            }
        }
    }
}
}

/// Rank the scheduled vertices of `start..end`, then of `order`, after the
/// existing slots. Each scheduled vertex's slot joins `execution` and its
/// rank is set to that slot; other ranks are unchanged.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires
        start <= end,
        visit_sequence(start as int, end as int, order@).no_duplicates(),
        forall|i: int| 0 <= i < visit_sequence(start as int, end as int, order@).len()
            ==> (#[trigger] visit_sequence(start as int, end as int, order@)[i] as int) < old(ranks)@.len(),
        old(execution)@.len() + (end - start) + order@.len() < usize::MAX,
    ensures
        installed(*plan, visit_sequence(start as int, end as int, order@), old(execution)@.len() as int,
            old(ranks)@, final(ranks)@, final(execution)@),
        final(execution)@.subrange(0, old(execution)@.len() as int) == old(execution)@,
))]
pub(crate) fn install<P: Plan>(
    plan: &P,
    start: usize,
    end: usize,
    order: &[usize],
    ranks: &mut Vec<usize>,
    execution: &mut Vec<P::Slot>,
) {
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost seq = visit_sequence(start as int, end as int, order@);
        let ghost base = execution@.len() as int;
        let ghost before = ranks@;
        let ghost first = execution@;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        install_begin(*plan, seq, ranks@, execution@);
        assert(execution@.subrange(0, base) =~= first);
    }
    let identity = end - start;
    let total = identity + order.len();
    let mut index = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            seq == visit_sequence(start as int, end as int, order@), seq.len() == total,
            identity == end - start, start <= end, index <= total,
            seq.no_duplicates(),
            forall|i: int| 0 <= i < seq.len() ==> (#[trigger] seq[i] as int) < before.len(),
            base + total < usize::MAX, execution@.len() <= base + index,
            installed(*plan, seq.subrange(0, index as int), base, before, ranks@, execution@),
            execution@.subrange(0, base) == first,
        decreases total - index,
    ))]
    while index < total {
        let vertex = if index < identity { start + index } else { order[index - identity] };
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost prior_ranks = ranks@; let ghost prior = execution@; }
        #[cfg(verus_keep_ghost)]
        proof! { assert(vertex == seq[index as int]); }
        if let Some(slot) = plan.slot(vertex) {
            let rank = execution.len();
            ranks[vertex] = rank;
            execution.push(slot);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(execution@.subrange(0, prior.len() as int) =~= prior);
                assert(ranks@ =~= prior_ranks.update(vertex as int, rank));
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            install_step(*plan, seq, index as int, base, before, prior_ranks, prior, ranks@, execution@);
            assert(execution@.subrange(0, base) =~= first) by {
                assert forall|j: int| 0 <= j < base implies execution@[j] == first[j] by {
                    if execution@.len() > prior.len() {
                        assert(execution@.subrange(0, prior.len() as int)[j] == prior[j]);
                    }
                    assert(prior.subrange(0, base)[j] == first[j]);
                }
            }
        }
        index += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(seq.subrange(0, total as int) =~= seq); }
}
