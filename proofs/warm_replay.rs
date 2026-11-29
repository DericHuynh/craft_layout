//! A change-pruned replay of a ranked slot program is exact.
//!
//! The warm sweep recomputes a slot only when it starts dirty or a producer
//! that changed notifies it (`src/dirty_sweep.rs`). Every other slot keeps its
//! settled value, and the grid memo may resolve a group of slots without
//! running them. This file states when the resulting values equal a fresh
//! evaluation of every slot: the settled values were a fixed point of the old
//! local inputs, every slot with an edited local input started dirty, every
//! slot whose value changed notified its readers, and every resolved slot holds
//! its fresh value and notified its readers if that value changed.
use vstd::prelude::*;

verus! {

pub type Datum = Seq<u32>;

/// Slots in rank order: each reads lower-ranked slots and its own local input.
pub struct Program {
    pub reads: Seq<Seq<int>>,
    pub finish: spec_fn(int, Datum, Seq<Datum>) -> Datum,
}

impl Program {
    pub open spec fn ranked(self) -> bool {
        forall|slot: int, k: int| 0 <= slot < self.reads.len() && 0 <= k < self.reads[slot].len()
            ==> 0 <= #[trigger] self.reads[slot][k] < slot
    }

    pub open spec fn inputs(self, slot: int, values: Seq<Datum>) -> Seq<Datum> {
        Seq::new(self.reads[slot].len(), |k: int| values[self.reads[slot][k]])
    }

    /// `reader` reads `producer`.
    pub open spec fn reads_from(self, reader: int, producer: int) -> bool {
        exists|k: int| 0 <= k < self.reads[reader].len() && #[trigger] self.reads[reader][k] == producer
    }
}

/// Evaluate every slot.
pub open spec fn fresh(program: Program, local: Seq<Datum>, count: nat) -> Seq<Datum>
    decreases count,
{
    if count == 0 { Seq::empty() } else {
        let slot = count - 1;
        let prior = fresh(program, local, slot as nat);
        prior.push((program.finish)(slot, local[slot], program.inputs(slot, prior)))
    }
}

/// Recompute the visited slots, take the resolved ones, keep the rest.
pub open spec fn pruned(program: Program, local: Seq<Datum>, settled: Seq<Datum>,
    visited: spec_fn(int) -> bool, resolved: spec_fn(int) -> bool, restored: Seq<Datum>, count: nat) -> Seq<Datum>
    decreases count,
{
    if count == 0 { Seq::empty() } else {
        let slot = count - 1;
        let prior = pruned(program, local, settled, visited, resolved, restored, slot as nat);
        let value = if visited(slot) {
            (program.finish)(slot, local[slot], program.inputs(slot, prior))
        } else if resolved(slot) {
            restored[slot]
        } else {
            settled[slot]
        };
        prior.push(value)
    }
}

proof fn fresh_len(program: Program, local: Seq<Datum>, count: nat)
    ensures fresh(program, local, count).len() == count,
    decreases count,
{
    if count > 0 { fresh_len(program, local, (count - 1) as nat); }
}

proof fn pruned_len(program: Program, local: Seq<Datum>, settled: Seq<Datum>,
    visited: spec_fn(int) -> bool, resolved: spec_fn(int) -> bool, restored: Seq<Datum>, count: nat)
    ensures pruned(program, local, settled, visited, resolved, restored, count).len() == count,
    decreases count,
{
    if count > 0 { pruned_len(program, local, settled, visited, resolved, restored, (count - 1) as nat); }
}

/// A prefix of an evaluation is the evaluation of the prefix.
proof fn fresh_prefix(program: Program, local: Seq<Datum>, count: nat, slot: int)
    requires 0 <= slot < count,
    ensures fresh(program, local, count)[slot] == fresh(program, local, (slot + 1) as nat)[slot],
    decreases count,
{
    fresh_len(program, local, (count - 1) as nat);
    if slot < count - 1 { fresh_prefix(program, local, (count - 1) as nat, slot); }
}

proof fn pruned_prefix(program: Program, local: Seq<Datum>, settled: Seq<Datum>,
    visited: spec_fn(int) -> bool, resolved: spec_fn(int) -> bool, restored: Seq<Datum>, count: nat, slot: int)
    requires 0 <= slot < count,
    ensures pruned(program, local, settled, visited, resolved, restored, count)[slot]
        == pruned(program, local, settled, visited, resolved, restored, (slot + 1) as nat)[slot],
    decreases count,
{
    pruned_len(program, local, settled, visited, resolved, restored, (count - 1) as nat);
    if slot < count - 1 { pruned_prefix(program, local, settled, visited, resolved, restored, (count - 1) as nat, slot); }
}

/// The pruned replay equals a fresh evaluation.
pub proof fn pruned_replay_is_fresh(program: Program, old_local: Seq<Datum>, local: Seq<Datum>, settled: Seq<Datum>,
    visited: spec_fn(int) -> bool, resolved: spec_fn(int) -> bool, notified: spec_fn(int) -> bool,
    restored: Seq<Datum>, count: nat)
    requires
        program.ranked(), count == program.reads.len(),
        old_local.len() == count, local.len() == count, settled.len() == count, restored.len() == count,
        // The settled values were a full evaluation of the old inputs.
        forall|slot: int| 0 <= slot < count
            ==> #[trigger] settled[slot] == (program.finish)(slot, old_local[slot], program.inputs(slot, settled)),
        // Edited slots were dirty, so the sweep ran or resolved them.
        forall|slot: int| 0 <= slot < count && old_local[slot] != local[slot]
            ==> #[trigger] visited(slot) || resolved(slot),
        // A slot whose value changed notified its readers.
        forall|slot: int| 0 <= slot < count && visited(slot)
            && #[trigger] pruned(program, local, settled, visited, resolved, restored, count)[slot] != settled[slot]
            ==> notified(slot),
        // Every reader of a notifying slot was run or resolved.
        forall|reader: int, producer: int| 0 <= reader < count && 0 <= producer < count
            && notified(producer) && #[trigger] program.reads_from(reader, producer)
            ==> visited(reader) || resolved(reader),
        // A resolved slot holds its fresh value and notified readers if it changed.
        forall|slot: int| 0 <= slot < count && !visited(slot) && #[trigger] resolved(slot)
            ==> restored[slot] == fresh(program, local, count)[slot]
                && (restored[slot] != settled[slot] ==> notified(slot)),
    ensures pruned(program, local, settled, visited, resolved, restored, count) == fresh(program, local, count),
{
    let final_values = pruned(program, local, settled, visited, resolved, restored, count);
    let values = fresh(program, local, count);
    fresh_len(program, local, count);
    pruned_len(program, local, settled, visited, resolved, restored, count);
    assert forall|slot: int| 0 <= slot < count implies #[trigger] final_values[slot] == values[slot] by {
        pruned_slot_is_fresh(program, old_local, local, settled, visited, resolved, notified, restored, count, slot);
    }
    assert(final_values =~= values);
}

proof fn pruned_slot_is_fresh(program: Program, old_local: Seq<Datum>, local: Seq<Datum>, settled: Seq<Datum>,
    visited: spec_fn(int) -> bool, resolved: spec_fn(int) -> bool, notified: spec_fn(int) -> bool,
    restored: Seq<Datum>, count: nat, slot: int)
    requires
        program.ranked(), count == program.reads.len(),
        old_local.len() == count, local.len() == count, settled.len() == count, restored.len() == count,
        forall|slot: int| 0 <= slot < count
            ==> #[trigger] settled[slot] == (program.finish)(slot, old_local[slot], program.inputs(slot, settled)),
        forall|slot: int| 0 <= slot < count && old_local[slot] != local[slot]
            ==> #[trigger] visited(slot) || resolved(slot),
        forall|slot: int| 0 <= slot < count && visited(slot)
            && #[trigger] pruned(program, local, settled, visited, resolved, restored, count)[slot] != settled[slot]
            ==> notified(slot),
        forall|reader: int, producer: int| 0 <= reader < count && 0 <= producer < count
            && notified(producer) && #[trigger] program.reads_from(reader, producer)
            ==> visited(reader) || resolved(reader),
        forall|slot: int| 0 <= slot < count && !visited(slot) && #[trigger] resolved(slot)
            ==> restored[slot] == fresh(program, local, count)[slot]
                && (restored[slot] != settled[slot] ==> notified(slot)),
        0 <= slot < count,
    ensures
        pruned(program, local, settled, visited, resolved, restored, count)[slot] == fresh(program, local, count)[slot],
    decreases slot,
{
    let final_values = pruned(program, local, settled, visited, resolved, restored, count);
    let values = fresh(program, local, count);
    fresh_len(program, local, count);
    pruned_len(program, local, settled, visited, resolved, restored, count);
    // Every input of `slot` already agrees.
    assert forall|k: int| 0 <= k < program.reads[slot].len()
        implies #[trigger] final_values[program.reads[slot][k]] == values[program.reads[slot][k]] by {
        pruned_slot_is_fresh(program, old_local, local, settled, visited, resolved, notified, restored, count,
            program.reads[slot][k]);
    }
    let prior_final = pruned(program, local, settled, visited, resolved, restored, slot as nat);
    let prior_fresh = fresh(program, local, slot as nat);
    pruned_len(program, local, settled, visited, resolved, restored, slot as nat);
    fresh_len(program, local, slot as nat);
    assert(program.inputs(slot, prior_final) =~= program.inputs(slot, prior_fresh)) by {
        assert forall|k: int| 0 <= k < program.reads[slot].len()
            implies prior_final[#[trigger] program.reads[slot][k]] == prior_fresh[program.reads[slot][k]] by {
            let input = program.reads[slot][k];
            pruned_prefix(program, local, settled, visited, resolved, restored, count, input);
            pruned_prefix(program, local, settled, visited, resolved, restored, slot as nat, input);
            fresh_prefix(program, local, count, input);
            fresh_prefix(program, local, slot as nat, input);
        }
    }
    pruned_prefix(program, local, settled, visited, resolved, restored, count, slot);
    fresh_prefix(program, local, count, slot);
    assert(final_values[slot] == pruned(program, local, settled, visited, resolved, restored, (slot + 1) as nat)[slot]);
    assert(values[slot] == fresh(program, local, (slot + 1) as nat)[slot]);
    if !visited(slot) && !resolved(slot) {
        // Untouched: same local input and every input kept its settled value.
        assert(old_local[slot] == local[slot]);
        assert(program.inputs(slot, prior_final) =~= program.inputs(slot, settled)) by {
            assert forall|k: int| 0 <= k < program.reads[slot].len()
                implies prior_final[#[trigger] program.reads[slot][k]] == settled[program.reads[slot][k]] by {
                let input = program.reads[slot][k];
                assert(0 <= input < slot);
                pruned_prefix(program, local, settled, visited, resolved, restored, count, input);
                pruned_prefix(program, local, settled, visited, resolved, restored, slot as nat, input);
                pruned_len(program, local, settled, visited, resolved, restored, input as nat);
                let at_input = pruned(program, local, settled, visited, resolved, restored, (input + 1) as nat);
                assert(final_values[input] == at_input[input]);
                assert(prior_final[input] == at_input[input]);
                assert(program.reads_from(slot, input));
                if final_values[input] != settled[input] {
                    if visited(input) {
                        assert(notified(input));
                        assert(visited(slot) || resolved(slot));
                    } else if resolved(input) {
                        assert(at_input[input] == restored[input]);
                        assert(restored[input] == values[input]);
                        assert(notified(input));
                        assert(visited(slot) || resolved(slot));
                    } else {
                        assert(at_input[input] == settled[input]);
                    }
                }
            }
        }
    }
}
}

verus! {
use crate::dirty_sweep::{SweepStep, dirty_at, vertex_of, visited};

/// Every reader of the slot at rank `producer` was run or resolved.
pub open spec fn covered(program: Program, runs: Seq<(int, bool)>, cleared: ISet<int>, producer: int) -> bool {
    forall|reader: int| 0 <= reader < program.reads.len() && #[trigger] program.reads_from(reader, producer)
        ==> visited(runs, reader) || cleared.contains(reader)
}

/// A warm sweep over a captured program computes the fresh values, given what
/// the rest of the frame guarantees. The capture premise: every read of a slot
/// is a graph edge from its producer's vertex to a vertex at the reader's rank.
/// The sweep premises are `sweep`'s postconditions. The remaining premises name
/// the seeding of edited slots, the change report of each run, and the grid
/// memo's resolution of the slots it clears.
pub proof fn warm_sweep_is_fresh<S: SweepStep>(
    program: Program, old_local: Seq<Datum>, local: Seq<Datum>, settled: Seq<Datum>, restored: Seq<Datum>,
    execution: Seq<S::Slot>, ranks: Seq<usize>, g: Seq<Seq<usize>>,
    initial: Seq<u64>, runs: Seq<(int, bool)>, cleared: ISet<int>,
)
    requires
        program.ranked(), program.reads.len() == execution.len(), execution.len() <= usize::MAX,
        old_local.len() == execution.len(), local.len() == execution.len(),
        settled.len() == execution.len(), restored.len() == execution.len(),
        // Capture: each read is a graph edge to the reader's rank.
        forall|reader: int, k: int| 0 <= reader < execution.len() && 0 <= k < program.reads[reader].len() ==> {
            let producer = #[trigger] program.reads[reader][k];
            let v = vertex_of(execution[producer]);
            &&& 0 <= v < g.len()
            &&& exists|j: int| 0 <= j < g[v].len() && #[trigger] ranks[g[v][j] as int] as int == reader
        },
        // The sweep's postconditions.
        forall|q: int| #[trigger] dirty_at(initial, q) ==> visited(runs, q) || cleared.contains(q),
        forall|a: int, k: int| 0 <= a < runs.len() && (#[trigger] runs[a]).1 && ({
                let v = vertex_of(execution[runs[a].0]);
                0 <= k < g[v].len()
            }) ==> {
            let r = #[trigger] g[vertex_of(execution[runs[a].0])][k] as int;
            ranks[r] == usize::MAX || visited(runs, ranks[r] as int) || cleared.contains(ranks[r] as int)
        },
        forall|a: int| 0 <= a < runs.len() ==> 0 <= (#[trigger] runs[a]).0 < execution.len(),
        // The settled values were a full evaluation of the old inputs.
        forall|slot: int| 0 <= slot < execution.len()
            ==> #[trigger] settled[slot] == (program.finish)(slot, old_local[slot], program.inputs(slot, settled)),
        // Seeding: every edited slot started dirty.
        forall|slot: int| 0 <= slot < execution.len() && old_local[slot] != local[slot] ==> #[trigger] dirty_at(initial, slot),
        // A run whose slot changed notified its readers, or they were covered anyway.
        forall|a: int| 0 <= a < runs.len() && !(#[trigger] runs[a]).1
            && pruned(program, local, settled, |q: int| visited(runs, q), |q: int| cleared.contains(q), restored,
                execution.len() as nat)[runs[a].0] != settled[runs[a].0]
            ==> covered(program, runs, cleared, runs[a].0),
        // The grid memo: a resolved slot holds its fresh value and covers its readers if it changed.
        forall|slot: int| 0 <= slot < execution.len() && !visited(runs, slot) && #[trigger] cleared.contains(slot)
            ==> restored[slot] == fresh(program, local, execution.len() as nat)[slot]
                && (restored[slot] != settled[slot] ==> covered(program, runs, cleared, slot)),
    ensures
        pruned(program, local, settled, |q: int| visited(runs, q), |q: int| cleared.contains(q), restored,
            execution.len() as nat) == fresh(program, local, execution.len() as nat),
{
    let count = execution.len() as nat;
    let was_visited = |q: int| visited(runs, q);
    let was_resolved = |q: int| cleared.contains(q);
    let notified = |q: int| covered(program, runs, cleared, q);
    // A notifying run covers its readers through the captured edges.
    assert forall|a: int| 0 <= a < runs.len() && (#[trigger] runs[a]).1 implies covered(program, runs, cleared, runs[a].0) by {
        let producer = runs[a].0;
        let v = vertex_of(execution[producer]);
        assert forall|reader: int| 0 <= reader < program.reads.len() && #[trigger] program.reads_from(reader, producer)
            implies visited(runs, reader) || cleared.contains(reader) by {
            let k = choose|k: int| 0 <= k < program.reads[reader].len() && #[trigger] program.reads[reader][k] == producer;
            assert(program.reads[reader][k] == producer);
            let j = choose|j: int| 0 <= j < g[v].len() && #[trigger] ranks[g[v][j] as int] as int == reader;
            let r = g[v][j] as int;
            assert(ranks[r] as int == reader);
            assert(ranks[r] != usize::MAX);
            assert(g[vertex_of(execution[runs[a].0])][j] as int == r);
            assert(visited(runs, ranks[r] as int) || cleared.contains(ranks[r] as int));
        }
    }
    assert forall|slot: int| 0 <= slot < count && was_visited(slot)
        && #[trigger] pruned(program, local, settled, was_visited, was_resolved, restored, count)[slot] != settled[slot]
        implies notified(slot) by {
        let a = choose|a: int| 0 <= a < runs.len() && (#[trigger] runs[a]).0 == slot;
        assert(runs[a].0 == slot);
    }
    assert forall|slot: int| 0 <= slot < count && old_local[slot] != local[slot]
        implies #[trigger] was_visited(slot) || was_resolved(slot) by {
        assert(dirty_at(initial, slot));
    }
    pruned_replay_is_fresh(program, old_local, local, settled, was_visited, was_resolved, notified, restored, count);
}
}

verus! {
/// A fresh evaluation is a fixed point of its local inputs.
pub proof fn fresh_is_fixed(program: Program, local: Seq<Datum>, count: nat, slot: int)
    requires program.ranked(), count == program.reads.len(), local.len() == count, 0 <= slot < count,
    ensures ({
        let values = fresh(program, local, count);
        values[slot] == (program.finish)(slot, local[slot], program.inputs(slot, values))
    }),
{
    let values = fresh(program, local, count);
    let prior = fresh(program, local, slot as nat);
    fresh_len(program, local, count);
    fresh_len(program, local, slot as nat);
    fresh_prefix(program, local, count, slot);
    assert(program.inputs(slot, values) =~= program.inputs(slot, prior)) by {
        assert forall|k: int| 0 <= k < program.reads[slot].len()
            implies values[#[trigger] program.reads[slot][k]] == prior[program.reads[slot][k]] by {
            let input = program.reads[slot][k];
            fresh_prefix(program, local, count, input);
            fresh_prefix(program, local, slot as nat, input);
        }
    }
}

/// A ranked program has one fixed point for given local inputs.
pub proof fn fixed_is_fresh(program: Program, local: Seq<Datum>, values: Seq<Datum>, count: nat, slot: int)
    requires
        program.ranked(), count == program.reads.len(), local.len() == count, values.len() == count,
        forall|s: int| 0 <= s < count
            ==> #[trigger] values[s] == (program.finish)(s, local[s], program.inputs(s, values)),
        0 <= slot < count,
    ensures values[slot] == fresh(program, local, count)[slot],
    decreases slot,
{
    let expected = fresh(program, local, count);
    fresh_len(program, local, count);
    fresh_is_fixed(program, local, count, slot);
    assert(program.inputs(slot, values) =~= program.inputs(slot, expected)) by {
        assert forall|k: int| 0 <= k < program.reads[slot].len()
            implies values[#[trigger] program.reads[slot][k]] == expected[program.reads[slot][k]] by {
            fixed_is_fresh(program, local, values, count, program.reads[slot][k]);
        }
    }
}

/// Warm frames compose: a frame that ends fresh leaves settled values that
/// satisfy the next frame's premise, so every frame of a sequence is exact.
pub proof fn fresh_settles(program: Program, local: Seq<Datum>, count: nat)
    requires program.ranked(), count == program.reads.len(), local.len() == count,
    ensures ({
        let values = fresh(program, local, count);
        forall|slot: int| 0 <= slot < count
            ==> #[trigger] values[slot] == (program.finish)(slot, local[slot], program.inputs(slot, values))
    }),
{
    let values = fresh(program, local, count);
    assert forall|slot: int| 0 <= slot < count
        implies #[trigger] values[slot] == (program.finish)(slot, local[slot], program.inputs(slot, values)) by {
        fresh_is_fixed(program, local, count, slot);
    }
}
}
