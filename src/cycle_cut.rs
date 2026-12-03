//! The back edges of the full solver's depth-first sizing search.
//!
//! The full solver sizes the tree by a depth-first search over slots: it
//! visits the roots in order and each slot's inputs in request order. A read
//! of a slot that is still open is a back edge. That reader sees the open
//! slot's fresh provisional value (zero, or infinity for a maximum), and the
//! open slot then finishes normally. Every cycle has a back edge, and the
//! graph without its back edges is acyclic.
//!
//! The batch scheduler finds the same back edges from the captured graph, so
//! a cyclic tree keeps the full solver's layout: the graph without the back
//! edges is scheduled as usual, and a back edge's reader reads the
//! provisional value.
//!
//! Verified with Verus (`proofs/robust_order.rs`): the search here takes the
//! same steps as the model of the full solver's search (`proofs/cycle_dfs.rs`)
//! from the same roots and inputs, so its transcript is that search's, and the
//! reported back edges are exactly the reads of slots still open when their
//! reader finishes. With them, the transcript is well formed in the sense of
//! `proofs/cycle_cut.rs`, so its replay is a fixed point of the cut system.
//! The rest of this file applies the cut and is verified in the same root:
//! `sort_by_reader` and `remove_cut` drop exactly the back edges from the
//! captured graph, and `inject` and `restore` give a reader the cut system's
//! reads and put the producers' values back afterwards. With the capture's
//! queue as the order of reachable slots, the search finishes every slot
//! with inputs, and the graph without its back edges rises in finish order,
//! so it has no cycle (`cut_graph_ranked`, `ranked_acyclic`).
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::units::Num;
#[allow(unused_imports)]
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
#[cfg(verus_keep_ghost)]
use crate::cycle_model::{Event, kernel, dfs::{self, Search, Task, Edges}, cut::{well_formed, is_begin, is_finish}};
#[cfg(verus_keep_ghost)]
use crate::dependency_rows::{row, below, producers_below, edges_below};
use crate::dependency_rows::{count_rows, prefix_sums, refill, scatter};

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const UNSEEN: u8 = 0;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const OPEN: u8 = 1;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const DONE: u8 = 2;

/// Why the search stopped.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CutError {
    /// Storage could not be reserved.
    Capacity,
}

/// A back edge `(producer, reader)` as a sort key: by reader, then producer.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug)]
pub struct Pair(pub usize, pub usize);

/// Pairs grouped by reader: the producers of reader `r`'s pairs, in order,
/// are `producers[offsets[r]..offsets[r + 1]]`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug, Default))]
pub struct ByReader {
    pub swapped: Vec<(usize, usize)>,
    pub offsets: Vec<usize>,
    pub producers: Vec<usize>,
}

/// The scratch of [`back_edges`], kept between captures.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug, Default))]
pub(crate) struct Scratch {
    rows: ByReader,
    state: Vec<u8>,
    stack: Vec<(usize, usize)>,
}

#[cfg(verus_keep_ghost)]
verus! {
/// The provisional value each slot's readers see on a back edge.
pub type Provisional = spec_fn(int) -> Seq<crate::units::Word>;

/// Each pair with its producer and reader exchanged.
pub open spec fn swap(es: Seq<(usize, usize)>) -> Seq<(usize, usize)> {
    Seq::new(es.len(), |i: int| (es[i].1, es[i].0))
}

pub open spec fn ints(s: Seq<usize>) -> Seq<int> {
    Seq::new(s.len(), |i: int| s[i] as int)
}

/// The search's inputs: each reader's producers, in request order.
pub open spec fn inputs_of(es: Seq<(usize, usize)>, n: int) -> Edges {
    |k: int| if 0 <= k < n { ints(row(swap(es), k)) } else { Seq::empty() }
}

/// Ready slots are solved before the search starts; the rest are unsolved.
pub open spec fn initial_state(ready: Seq<bool>) -> spec_fn(int) -> u32 {
    |k: int| if 0 <= k < ready.len() && ready[k] { kernel::SOLVED } else { kernel::UNSOLVED }
}

/// The full solver's search over the captured graph, from its roots.
pub open spec fn start(roots: Seq<usize>, ready: Seq<bool>) -> Search {
    Search { todo: dfs::requests(ints(roots)), state: initial_state(ready) }
}

pub open spec fn everything() -> dfs::Region { |k: int| true }

pub open spec fn gas(roots: Seq<usize>, ready: Seq<bool>, es: Seq<(usize, usize)>, n: int) -> nat {
    let s = start(roots, ready);
    (s.todo.len() + dfs::budget(s, inputs_of(es, n), n as nat)) as nat
}

/// The full solver's search transcript, and whether it ran to the end.
pub open spec fn transcript(roots: Seq<usize>, ready: Seq<bool>, es: Seq<(usize, usize)>, n: int,
    provisional: spec_fn(int) -> Seq<crate::units::Word>) -> (Seq<Event>, bool)
{
    dfs::drive(start(roots, ready), inputs_of(es, n), provisional, None, everything(), gas(roots, ready, es, n))
}

/// A read is cut when it is reported as a back edge.
pub open spec fn cut_by(out: Seq<(usize, usize)>) -> spec_fn(int, int) -> bool {
    |key: int, input: int| out.contains((input as usize, key as usize))
}

/// The exec search's state as the model's slot state.
pub open spec fn model_state(st: Seq<u8>, ready: Seq<bool>) -> spec_fn(int) -> u32 {
    |k: int| if 0 <= k < st.len() {
        if st[k] == OPEN { kernel::IN_PROGRESS }
        else if st[k] == DONE || ready[k] { kernel::SOLVED }
        else { kernel::UNSOLVED }
    } else if 0 <= k < ready.len() && ready[k] { kernel::SOLVED } else { kernel::UNSOLVED }
}

/// The model's pending tasks for an exec stack: the top frame's remaining
/// inputs and its finish, then the frames below, then `bottom`.
pub open spec fn frames(stack: Seq<(usize, usize)>, offsets: Seq<usize>, inputs: Seq<usize>, bottom: Seq<Task>) -> Seq<Task>
    decreases stack.len(),
{
    if stack.len() == 0 {
        bottom
    } else {
        let top = stack.last();
        dfs::requests(ints(inputs.subrange(top.1 as int, offsets[top.0 as int + 1] as int)))
            + seq![Task::Finish(top.0 as int)]
            + frames(stack.drop_last(), offsets, inputs, bottom)
    }
}


/// Rows of `inputs` by reader, as `inputs_of` names them.
#[verifier::opaque]
pub open spec fn rows_hold(offsets: Seq<usize>, inputs: Seq<usize>, g: Edges, n: int) -> bool {
    &&& offsets.len() == n + 1 && offsets[n] as int == inputs.len()
    &&& forall|k: int| 0 <= k < n ==> #[trigger] offsets[k] <= offsets[k + 1]
    &&& forall|k: int| 0 <= k <= n ==> (#[trigger] offsets[k] as int) <= inputs.len()
    &&& forall|k: int| 0 <= k < n ==> #[trigger] g(k) == ints(inputs.subrange(offsets[k] as int, offsets[k + 1] as int))
    &&& forall|k: int, j: int| #![trigger offsets[k], inputs[j]] 0 <= k < n && offsets[k] <= j < offsets[k + 1] ==> (inputs[j] as int) < n
    &&& forall|k: int, j: int| 0 <= k < n && 0 <= j < g(k).len() ==> 0 <= #[trigger] g(k)[j] < n
}

/// Every slot is unseen, open or done.
pub open spec fn values_ok(st: Seq<u8>) -> bool {
    forall|k: int| 0 <= k < st.len() ==> #[trigger] st[k] <= DONE
}

/// The exec stack: open slots once each, within their rows.
#[verifier::opaque]
pub open spec fn stack_shape(stack: Seq<(usize, usize)>, st: Seq<u8>, ready: Seq<bool>, offsets: Seq<usize>, n: int) -> bool {
    &&& forall|i: int| 0 <= i < stack.len() ==> {
        let frame = #[trigger] stack[i];
        &&& (frame.0 as int) < n && !ready[frame.0 as int] && st[frame.0 as int] == OPEN
        &&& offsets[frame.0 as int] <= frame.1 <= offsets[frame.0 as int + 1]
    }
    &&& forall|i: int, j: int| 0 <= i < j < stack.len() ==> (#[trigger] stack[i]).0 != (#[trigger] stack[j]).0
}

/// Each frame's inputs read so far were seen.
#[verifier::opaque]
pub open spec fn reads_seen(stack: Seq<(usize, usize)>, st: Seq<u8>, offsets: Seq<usize>, inputs: Seq<usize>) -> bool {
    forall|i: int, j: int| 0 <= i < stack.len() && offsets[(#[trigger] stack[i]).0 as int] <= j < stack[i].1
        ==> st[#[trigger] inputs[j] as int] != UNSEEN
}

/// Every open slot has a frame.
#[verifier::opaque]
pub open spec fn open_listed(stack: Seq<(usize, usize)>, st: Seq<u8>, n: int) -> bool {
    forall|k: int| 0 <= k < n && st[k] == OPEN ==> exists|i: int| 0 <= i < stack.len() && (#[trigger] stack[i]).0 as int == k
}

/// The transcript so far is well formed with the back edges reported so far.
#[verifier::opaque]
pub open spec fn formed(events: Seq<Event>, provisional: spec_fn(int) -> Seq<crate::units::Word>, out: Seq<(usize, usize)>) -> bool {
    well_formed(events, provisional, cut_by(out))
}

/// The transcript so far agrees with the slots' states.
#[verifier::opaque]
pub open spec fn transcript_ok(st: Seq<u8>, ready: Seq<bool>, n: int, g: Edges, events: Seq<Event>,
    out: Seq<(usize, usize)>) -> bool
{
    &&& forall|e: int| 0 <= e < events.len() ==> {
        let event = #[trigger] events[e];
        &&& 0 <= event.target() < n && !ready[event.target()] && st[event.target()] != UNSEEN
        &&& event is Finish ==> event->reads == g(event.target())
    }
    // A finished reader's inputs were all seen.
    &&& forall|e: int, j: int| 0 <= e < events.len() && (#[trigger] events[e]) is Finish && 0 <= j < events[e]->reads.len()
        ==> 0 <= #[trigger] events[e]->reads[j] < n && st[events[e]->reads[j]] != UNSEEN
    &&& forall|k: int| 0 <= k < n && #[trigger] st[k] == OPEN ==> {
        &&& exists|b: int| 0 <= b < events.len() && is_begin(#[trigger] events[b], k)
        &&& forall|f: int| 0 <= f < events.len() ==> !is_finish(#[trigger] events[f], k)
    }
    &&& forall|k: int| 0 <= k < n && #[trigger] st[k] == DONE && !ready[k]
        ==> exists|f: int| 0 <= f < events.len() && is_finish(#[trigger] events[f], k)
    &&& forall|k: int| 0 <= k < n && #[trigger] ready[k] ==> st[k] != OPEN
    // Only finished readers have reported back edges.
    &&& forall|i: int| 0 <= i < out.len() ==> {
        let pair = #[trigger] out[i];
        (pair.1 as int) < n && st[pair.1 as int] == DONE && !ready[pair.1 as int]
    }
}

#[verifier::opaque]
pub open spec fn states_agree(search: Search, st: Seq<u8>, ready: Seq<bool>) -> bool {
    forall|k: int| #[trigger] (search.state)(k) == model_state(st, ready)(k)
}

#[verifier::opaque]
pub open spec fn visits_only(bottom: Seq<Task>, n: int) -> bool {
    forall|i: int| 0 <= i < bottom.len() ==> (#[trigger] bottom[i]) is Visit && 0 <= bottom[i].key() < n
}

/// The search's facts between steps.
pub open spec fn searching(st: Seq<u8>, stack: Seq<(usize, usize)>, offsets: Seq<usize>, inputs: Seq<usize>,
    ready: Seq<bool>, n: int, g: Edges, bottom: Seq<Task>, search: Search, events: Seq<Event>,
    out: Seq<(usize, usize)>, provisional: spec_fn(int) -> Seq<crate::units::Word>) -> bool
{
    &&& st.len() == n && ready.len() == n && 0 <= n <= usize::MAX && values_ok(st) && rows_hold(offsets, inputs, g, n)
    &&& offsets.len() == n + 1
    &&& search.todo == frames(stack, offsets, inputs, bottom)
    &&& states_agree(search, st, ready)
    &&& visits_only(bottom, n)
    &&& stack_shape(stack, st, ready, offsets, n)
    &&& reads_seen(stack, st, offsets, inputs)
    &&& open_listed(stack, st, n)
    &&& transcript_ok(st, ready, n, g, events, out)
    &&& formed(events, provisional, out)
}
}

/// Find the back edges of the full solver's depth-first search over
/// `vertices` slots from `roots` in order. `edges` lists `(producer, reader)`
/// pairs, each reader's in request order. A `ready` slot is solved before the
/// search and has no inputs. Each back edge is reported as `(producer,
/// reader)`, once per reader.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires
        ready@.len() == vertices, vertices < usize::MAX,
        forall|i: int| 0 <= i < roots@.len() ==> (#[trigger] roots@[i] as int) < vertices,
        crate::capture_order::endpoints_below(edges@, vertices as int),
        reach_order(order@, roots@, ready@, edges@, vertices as int),
    ensures
        result is Ok ==> {
            let (events, done) = transcript(roots@, ready@, edges@, vertices as int, provisional@);
            &&& done
            &&& well_formed(events, provisional@, cut_by(final(out)@))
            &&& searched_all(events, edges@, vertices as int)
        },
))]
pub(crate) fn back_edges(
    search: &mut Scratch,
    vertices: usize,
    roots: &[usize],
    ready: &[bool],
    edges: &[(usize, usize)],
    out: &mut Vec<(usize, usize)>,
    #[cfg(verus_keep_ghost)] provisional: Ghost<Provisional>,
    #[cfg(verus_keep_ghost)] order: Ghost<Seq<usize>>,
) -> Result<(), CutError> {
    out.clear();
    #[cfg(verus_keep_ghost)]
    proof! { assert(edges_below(edges@, vertices as int)); }
    // Inputs by reader, in request order.
    group_by_reader(&mut search.rows, vertices, edges)?;
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost es = edges@;
        let ghost n = vertices as int;
        let ghost g = inputs_of(es, n);
    }
    search.state.clear();
    if search.state.try_reserve_exact(vertices).is_err() {
        return Err(CutError::Capacity);
    }
    search.state.resize(vertices, UNSEEN);
    search.stack.clear();
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost first = start(roots@, ready@);
        let ghost total = gas(roots@, ready@, es, n);
        let ghost mut model = first;
        let ghost mut events: Seq<Event> = Seq::empty();
        let ghost mut fuel = total;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        begin_search(search.state@, search.rows.offsets@, search.rows.producers@, ready@, roots@, n, g, out@, provisional@);
        assert(model.todo.len() + dfs::budget(model, g, n as nat) <= fuel);
    }
    let mut root_index = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            root_index <= roots@.len(), n == vertices, ready@.len() == n, es == edges@, g == inputs_of(es, n),
            search.stack@.len() == 0,
            forall|j: int| 0 <= j < root_index ==> search.state@[#[trigger] roots@[j] as int] != UNSEEN,
            forall|i: int| 0 <= i < roots@.len() ==> (#[trigger] roots@[i] as int) < vertices,
            searching(search.state@, search.stack@, search.rows.offsets@, search.rows.producers@, ready@, n, g,
                dfs::requests(ints(roots@.subrange(root_index as int, roots@.len() as int))), model, events, out@, provisional@),
            driving(first, model, g, provisional@, n, events, total, fuel),
        decreases roots@.len() - root_index,
    ))]
    while root_index < roots.len() {
        let root = roots[root_index];
        #[cfg(verus_keep_ghost)]
        proof! { assert(search.stack@ =~= Seq::<(usize, usize)>::empty()); }
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost rest = dfs::requests(ints(roots@.subrange(root_index + 1, roots@.len() as int)));
            let ghost before = search.state@;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            roots_split(roots@, root_index as int);
            take_step(first, model, g, provisional@, n, events, total, fuel);
        }
        if search.state[root] != UNSEEN {
            #[cfg(verus_keep_ghost)]
            proof! {
                root_reused(search.state@, search.rows.offsets@, search.rows.producers@, ready@, n, g,
                    dfs::requests(ints(roots@.subrange(root_index as int, roots@.len() as int))), rest,
                    model, events, out@, provisional@, root as int);
                model = dfs::step(model, g, provisional@, None).next;
                fuel = (fuel - 1) as nat;
            }
            root_index += 1;
            continue;
        }
        if ready[root] {
            search.state[root] = DONE;
            #[cfg(verus_keep_ghost)]
            proof! {
                root_ready(before, search.state@, search.rows.offsets@, search.rows.producers@, ready@, n, g,
                    dfs::requests(ints(roots@.subrange(root_index as int, roots@.len() as int))), rest,
                    model, events, out@, provisional@, root as int);
                model = dfs::step(model, g, provisional@, None).next;
                fuel = (fuel - 1) as nat;
            }
            root_index += 1;
            continue;
        }
        if search.stack.try_reserve(1).is_err() {
            return Err(CutError::Capacity);
        }
        search.state[root] = OPEN;
        let start_at = search.rows.offsets[root];
        search.stack.push((root, start_at));
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(search.stack@ =~= seq![(root, start_at)]);
            root_open(before, search.state@, search.stack@, search.rows.offsets@, search.rows.producers@, ready@, n, g,
                dfs::requests(ints(roots@.subrange(root_index as int, roots@.len() as int))), rest,
                model, events, out@, provisional@, root as int);
            events = events.push(dfs::step(model, g, provisional@, None).event->Some_0);
            model = dfs::step(model, g, provisional@, None).next;
            fuel = (fuel - 1) as nat;
        }
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                root_index < roots@.len(), n == vertices, ready@.len() == n, es == edges@, g == inputs_of(es, n),
                rest == dfs::requests(ints(roots@.subrange(root_index + 1, roots@.len() as int))),
                forall|i: int| 0 <= i < roots@.len() ==> (#[trigger] roots@[i] as int) < vertices,
                forall|j: int| 0 <= j <= root_index ==> search.state@[#[trigger] roots@[j] as int] != UNSEEN,
                searching(search.state@, search.stack@, search.rows.offsets@, search.rows.producers@, ready@, n, g, rest,
                    model, events, out@, provisional@),
                driving(first, model, g, provisional@, n, events, total, fuel),
            decreases fuel,
        ))]
        while search.stack.len() > 0 {
            let top = search.stack.len() - 1;
            let (reader, at) = search.stack[top];
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = search.state@; let ghost stack = search.stack@; let ghost reported = out@; }
            #[cfg(verus_keep_ghost)]
            proof! {
                stack_facts(search.state@, search.stack@, search.rows.offsets@, search.rows.producers@, ready@, n, g, rest, model, events, out@, provisional@);
                take_step(first, model, g, provisional@, n, events, total, fuel);
            }
            let end = search.rows.offsets[reader + 1];
            if at == end {
                // Every read of a slot that is still open is a back edge.
                let mut read = search.rows.offsets[reader];
                #[cfg_attr(verus_keep_ghost, verus_spec(
                    invariant
                        searching(search.state@, search.stack@, search.rows.offsets@, search.rows.producers@, ready@, n, g, rest,
                            model, events, reported, provisional@),
                        search.stack@ == stack, search.state@ == before, top == stack.len() - 1, stack[top as int] == (reader, at),
                        forall|i: int| 0 <= i < roots@.len() ==> (#[trigger] roots@[i] as int) < vertices,
                        forall|j: int| 0 <= j <= root_index ==> search.state@[#[trigger] roots@[j] as int] != UNSEEN,
                        root_index < roots@.len(),
                        (reader as int) < n, search.rows.offsets@.len() == n + 1, (end as int) <= search.rows.producers@.len(),
                        forall|j: int| search.rows.offsets@[reader as int] <= j < search.rows.offsets@[reader as int + 1]
                            ==> (#[trigger] search.rows.producers@[j] as int) < n,
                        at == end, end == search.rows.offsets@[reader as int + 1],
                        search.rows.offsets@[reader as int] <= read <= end,
                        recorded(reported, out@, search.rows.producers@, search.state@, reader as int,
                            search.rows.offsets@[reader as int] as int, read as int),
                    decreases end - read,
                ))]
                while read < end {
                    let producer = search.rows.producers[read];
                    #[cfg(verus_keep_ghost)]
                    proof_decl! { let ghost before_out = out@; }
                    if search.state[producer] == OPEN {
                        if out.try_reserve(1).is_err() {
                            return Err(CutError::Capacity);
                        }
                        out.push((producer, reader));
                    }
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        recorded_step(reported, before_out, out@, search.rows.producers@, search.state@, reader as int,
                            search.rows.offsets@[reader as int] as int, read as int);
                    }
                    read += 1;
                }
                search.state[reader] = DONE;
                search.stack.pop();
                #[cfg(verus_keep_ghost)]
                proof! {
                    finished(before, search.state@, stack, search.stack@, search.rows.offsets@, search.rows.producers@, ready@, n, g, rest,
                        model, events, reported, out@, provisional@, reader as int);
                    events = events.push(dfs::step(model, g, provisional@, None).event->Some_0);
                    model = dfs::step(model, g, provisional@, None).next;
                    fuel = (fuel - 1) as nat;
                }
                continue;
            }
            search.stack[top] = (reader, at + 1);
            let producer = search.rows.producers[at];
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost advanced = search.stack@; }
            if search.state[producer] == UNSEEN {
                if ready[producer] {
                    search.state[producer] = DONE;
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        input_ready(before, search.state@, stack, advanced, search.rows.offsets@, search.rows.producers@, ready@, n, g, rest,
                            model, events, out@, provisional@);
                        model = dfs::step(model, g, provisional@, None).next;
                        fuel = (fuel - 1) as nat;
                    }
                } else {
                    if search.stack.try_reserve(1).is_err() {
                        return Err(CutError::Capacity);
                    }
                    search.state[producer] = OPEN;
                    let start_at = search.rows.offsets[producer];
                    search.stack.push((producer, start_at));
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        input_open(before, search.state@, stack, advanced, search.stack@, search.rows.offsets@, search.rows.producers@, ready@, n, g, rest,
                            model, events, out@, provisional@);
                        events = events.push(dfs::step(model, g, provisional@, None).event->Some_0);
                        model = dfs::step(model, g, provisional@, None).next;
                        fuel = (fuel - 1) as nat;
                    }
                }
            } else {
                #[cfg(verus_keep_ghost)]
                proof! {
                    input_seen(search.state@, stack, advanced, search.rows.offsets@, search.rows.producers@, ready@, n, g, rest,
                        model, events, out@, provisional@);
                    model = dfs::step(model, g, provisional@, None).next;
                    fuel = (fuel - 1) as nat;
                }
            }
        }
        root_index += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(search.stack@ =~= Seq::<(usize, usize)>::empty()); }
    #[cfg(verus_keep_ghost)]
    proof! {
        search_done(first, model, g, provisional@, n, events, total, fuel, search.state@, search.rows.offsets@, search.rows.producers@, ready@, roots@, out@, es);
        order_done(search.state@, search.rows.offsets@, search.rows.producers@, ready@, n, g, model, events, out@, provisional@,
            roots@, es, order@);
    }
    Ok(())
}


#[cfg(verus_keep_ghost)]
verus! {

/// The reads of `reader` from `from` to `to` whose input is open.
pub open spec fn open_reads(inputs: Seq<usize>, st: Seq<u8>, reader: int, from: int, to: int) -> Seq<(usize, usize)>
    decreases to - from,
{
    if to <= from {
        Seq::empty()
    } else {
        let prior = open_reads(inputs, st, reader, from, to - 1);
        let input = inputs[to - 1];
        if st[input as int] == OPEN { prior.push((input, reader as usize)) } else { prior }
    }
}

pub open spec fn recorded(reported: Seq<(usize, usize)>, out: Seq<(usize, usize)>, inputs: Seq<usize>, st: Seq<u8>,
    reader: int, from: int, to: int) -> bool
{
    out == reported + open_reads(inputs, st, reader, from, to)
}

/// The exec search's transcript is a prefix of the model's, which runs to the end.
pub open spec fn driving(first: Search, model: Search, g: Edges, provisional: spec_fn(int) -> Seq<crate::units::Word>, n: int,
    events: Seq<Event>, total: nat, fuel: nat) -> bool
{
    let rest = dfs::drive(model, g, provisional, None, everything(), fuel);
    &&& dfs::drive(first, g, provisional, None, everything(), total) == (events + rest.0, rest.1)
    &&& model.todo.len() + dfs::budget(model, g, n as nat) <= fuel
    &&& dfs::bounded(model, g, n as nat)
    &&& dfs::active_finishes(model)
    &&& n >= 0
}

proof fn ints_subrange(s: Seq<usize>, from: int, to: int)
    requires 0 <= from <= to <= s.len(),
    ensures ints(s.subrange(from, to)).len() == to - from,
        forall|j: int| 0 <= j < to - from ==> #[trigger] ints(s.subrange(from, to))[j] == s[from + j] as int,
{}

proof fn rows_from_scatter(offsets: Seq<usize>, inputs: Seq<usize>, es: Seq<(usize, usize)>, n: int)
    requires
        n >= 0, edges_below(es, n),
        offsets.len() == n + 1, inputs.len() == es.len(),
        forall|p: int| 0 <= p < n ==> #[trigger] offsets[p] == below(swap(es), p),
        offsets[n] == es.len(),
        forall|p: int, k: int| 0 <= p < n && 0 <= k < row(swap(es), p).len()
            ==> inputs[below(swap(es), p) + k] == #[trigger] row(swap(es), p)[k],
    ensures rows_hold(offsets, inputs, inputs_of(es, n), n),
{
    reveal(rows_hold);
    let sw = swap(es);
    assert(edges_below(sw, n)) by {
        assert forall|i: int| 0 <= i < sw.len() implies (#[trigger] sw[i].0 as int) < n && (sw[i].1 as int) < n by {}
    }
    assert(producers_below(sw, n)) by {
        assert forall|i: int| 0 <= i < sw.len() implies (#[trigger] sw[i].0 as int) < n by {}
    }
    crate::dependency_rows::below_total(sw, n);
    assert forall|k: int| 0 <= k <= n implies (#[trigger] offsets[k] as int) <= inputs.len() by {
        if k < n { crate::dependency_rows::below_mono(sw, k, n); }
    }
    assert forall|k: int| 0 <= k < n implies #[trigger] offsets[k] <= offsets[k + 1] by {
        assert(below(sw, k + 1) == below(sw, k) + row(sw, k).len());
    }
    let g = inputs_of(es, n);
    assert forall|k: int| 0 <= k < n implies #[trigger] g(k) == ints(inputs.subrange(offsets[k] as int, offsets[k + 1] as int)) by {
        assert(below(sw, k + 1) == below(sw, k) + row(sw, k).len());
        crate::dependency_rows::below_mono(sw, k + 1, n);
        ints_subrange(inputs, offsets[k] as int, offsets[k + 1] as int);
        assert(g(k) =~= ints(inputs.subrange(offsets[k] as int, offsets[k + 1] as int)));
    }
    assert forall|k: int, j: int| 0 <= k < n && 0 <= j < g(k).len() implies 0 <= #[trigger] g(k)[j] < n by {
        crate::dependency_rows::row_bounded(sw, k, n);
    }
    assert forall|k: int, j: int| #![trigger offsets[k], inputs[j]] 0 <= k < n && offsets[k] <= j < offsets[k + 1]
        implies (inputs[j] as int) < n by {
        assert(below(sw, k + 1) == below(sw, k) + row(sw, k).len());
        crate::dependency_rows::row_bounded(sw, k, n);
        assert(inputs[below(sw, k) + (j - below(sw, k))] == row(sw, k)[j - below(sw, k)]);
    }
}

/// The first task of a nonempty stack, and the tasks after it.
proof fn frames_top(stack: Seq<(usize, usize)>, offsets: Seq<usize>, inputs: Seq<usize>, bottom: Seq<Task>)
    requires stack.len() > 0, ({
        let top = stack.last();
        &&& (top.0 as int) + 1 < offsets.len()
        &&& offsets[top.0 as int] <= top.1 <= offsets[top.0 as int + 1] && (offsets[top.0 as int + 1] as int) <= inputs.len()
    }),
    ensures ({
        let top = stack.last();
        let all = frames(stack, offsets, inputs, bottom);
        &&& all.len() > 0
        &&& top.1 < offsets[top.0 as int + 1] ==> {
            &&& all.first() == Task::Visit(inputs[top.1 as int] as int)
            &&& all.drop_first() == frames(stack.update(stack.len() - 1, (top.0, (top.1 + 1) as usize)), offsets, inputs, bottom)
        }
        &&& top.1 == offsets[top.0 as int + 1] ==> {
            &&& all.first() == Task::Finish(top.0 as int)
            &&& all.drop_first() == frames(stack.drop_last(), offsets, inputs, bottom)
        }
    }),
{
    let top = stack.last();
    let end = offsets[top.0 as int + 1] as int;
    let reads = dfs::requests(ints(inputs.subrange(top.1 as int, end)));
    let below = frames(stack.drop_last(), offsets, inputs, bottom);
    let all = frames(stack, offsets, inputs, bottom);
    assert(all == reads + seq![Task::Finish(top.0 as int)] + below);
    if top.1 < end {
        let moved = stack.update(stack.len() - 1, (top.0, (top.1 + 1) as usize));
        assert(moved.last() == (top.0, (top.1 + 1) as usize));
        assert(moved.drop_last() =~= stack.drop_last());
        let after = dfs::requests(ints(inputs.subrange(top.1 + 1, end)));
        assert(reads.first() == Task::Visit(inputs[top.1 as int] as int));
        assert(reads.drop_first() =~= after);
        assert(all.drop_first() =~= after + seq![Task::Finish(top.0 as int)] + below);
    } else {
        assert(reads.len() == 0);
        assert(all =~= seq![Task::Finish(top.0 as int)] + below);
        assert(all.drop_first() =~= below);
    }
}

proof fn begin_search(st: Seq<u8>, offsets: Seq<usize>, inputs: Seq<usize>, ready: Seq<bool>, roots: Seq<usize>,
    n: int, g: Edges, out: Seq<(usize, usize)>, provisional: spec_fn(int) -> Seq<crate::units::Word>)
    requires
        st.len() == n, ready.len() == n, 0 <= n <= usize::MAX, out.len() == 0, rows_hold(offsets, inputs, g, n),
        offsets.len() == n + 1,
        forall|k: int| 0 <= k < n ==> vstd::pervasive::cloned(UNSEEN, #[trigger] st[k]),
        forall|i: int| 0 <= i < roots.len() ==> (#[trigger] roots[i] as int) < n,
    ensures
        searching(st, Seq::empty(), offsets, inputs, ready, n, g, dfs::requests(ints(roots.subrange(0, roots.len() as int))),
            start(roots, ready), Seq::empty(), out, provisional),
        ({
            let first = start(roots, ready);
            let total = (first.todo.len() + dfs::budget(first, g, n as nat)) as nat;
            driving(first, first, g, provisional, n, Seq::empty(), total, total)
        }),
{
    reveal(states_agree); reveal(visits_only); reveal(stack_shape); reveal(reads_seen); reveal(open_listed);
    reveal(transcript_ok); reveal(formed); reveal(rows_hold);
    let first = start(roots, ready);
    assert(roots.subrange(0, roots.len() as int) =~= roots);
    assert forall|k: int| 0 <= k < n implies #[trigger] st[k] == UNSEEN by {}
    assert(values_ok(st));
    assert forall|k: int| #[trigger] (first.state)(k) == model_state(st, ready)(k) by {}
    let total = (first.todo.len() + dfs::budget(first, g, n as nat)) as nat;
    let rest = dfs::drive(first, g, provisional, None, everything(), total);
    assert(Seq::<Event>::empty() + rest.0 =~= rest.0);
    assert(dfs::bounded(first, g, n as nat)) by {
        assert forall|j: int| 0 <= j < first.todo.len() implies 0 <= (#[trigger] first.todo[j]).key() < n by {}
        assert forall|k: int, j: int| 0 <= k < n && 0 <= j < g(k).len() implies 0 <= #[trigger] g(k)[j] < n by {}
    }
    assert(dfs::active_finishes(first));
    assert(well_formed(Seq::empty(), provisional, cut_by(out)));
}

/// The search takes the model's next step.
proof fn take_step(first: Search, model: Search, g: Edges, provisional: spec_fn(int) -> Seq<crate::units::Word>, n: int,
    events: Seq<Event>, total: nat, fuel: nat)
    requires driving(first, model, g, provisional, n, events, total, fuel), model.todo.len() > 0,
    ensures
        fuel > 0,
        ({
            let it = dfs::step(model, g, provisional, None);
            match it.event {
                Some(event) => driving(first, it.next, g, provisional, n, events.push(event), total, (fuel - 1) as nat),
                None => driving(first, it.next, g, provisional, n, events, total, (fuel - 1) as nat),
            }
        }),
{
    let it = dfs::step(model, g, provisional, None);
    dfs::full_step_preserves_driver_invariants(model, g, provisional, n as nat);
    let tail = dfs::drive(it.next, g, provisional, None, everything(), (fuel - 1) as nat);
    match it.event {
        Some(event) => {
            assert(events + (seq![event] + tail.0) =~= events.push(event) + tail.0);
        }
        None => {}
    }
}

proof fn roots_split(roots: Seq<usize>, at: int)
    requires 0 <= at < roots.len(),
    ensures ({
        let all = dfs::requests(ints(roots.subrange(at, roots.len() as int)));
        &&& all.len() > 0 && all.first() == Task::Visit(roots[at] as int)
        &&& all.drop_first() == dfs::requests(ints(roots.subrange(at + 1, roots.len() as int)))
    }),
{
    let all = dfs::requests(ints(roots.subrange(at, roots.len() as int)));
    assert(all.drop_first() =~= dfs::requests(ints(roots.subrange(at + 1, roots.len() as int))));
}

proof fn rest_visits(bottom: Seq<Task>, rest: Seq<Task>, n: int)
    requires visits_only(bottom, n), bottom.len() > 0, bottom.drop_first() == rest,
    ensures visits_only(rest, n),
{
    reveal(visits_only);
    assert forall|i: int| 0 <= i < rest.len() implies (#[trigger] rest[i]) is Visit && 0 <= rest[i].key() < n by {
        assert(rest[i] == bottom[i + 1]);
    }
}

proof fn stack_facts(st: Seq<u8>, stack: Seq<(usize, usize)>, offsets: Seq<usize>, inputs: Seq<usize>, ready: Seq<bool>,
    n: int, g: Edges, bottom: Seq<Task>, model: Search, events: Seq<Event>, out: Seq<(usize, usize)>,
    provisional: spec_fn(int) -> Seq<crate::units::Word>)
    requires searching(st, stack, offsets, inputs, ready, n, g, bottom, model, events, out, provisional), stack.len() > 0,
    ensures ({
        let top = stack.last();
        &&& (top.0 as int) < n && offsets.len() == n + 1 && st.len() == n && ready.len() == n
        &&& !ready[top.0 as int] && st[top.0 as int] == OPEN
        &&& offsets[top.0 as int] <= top.1 <= offsets[top.0 as int + 1]
        &&& (offsets[top.0 as int + 1] as int) <= inputs.len()
        &&& model.todo.len() > 0
        &&& forall|j: int| offsets[top.0 as int] <= j < offsets[top.0 as int + 1] ==> (#[trigger] inputs[j] as int) < n
    }),
{
    reveal(stack_shape); reveal(rows_hold);
    let top = stack.last();
    assert(stack[stack.len() - 1] == top);
    frames_top(stack, offsets, inputs, bottom);
}

/// Taking a root that is open or done.
proof fn root_reused(st: Seq<u8>, offsets: Seq<usize>, inputs: Seq<usize>, ready: Seq<bool>, n: int, g: Edges,
    bottom: Seq<Task>, rest: Seq<Task>, model: Search, events: Seq<Event>, out: Seq<(usize, usize)>,
    provisional: spec_fn(int) -> Seq<crate::units::Word>, root: int)
    requires
        searching(st, Seq::empty(), offsets, inputs, ready, n, g, bottom, model, events, out, provisional),
        bottom.len() > 0, bottom.first() == Task::Visit(root), bottom.drop_first() == rest,
        0 <= root < n, st[root] != UNSEEN,
    ensures
        dfs::step(model, g, provisional, None).event is None,
        searching(st, Seq::empty(), offsets, inputs, ready, n, g, rest, dfs::step(model, g, provisional, None).next,
            events, out, provisional),
{
    reveal(states_agree);
    assert(model.todo == bottom);
    assert((model.state)(root) == model_state(st, ready)(root));
    assert(st[root] <= DONE);
    rest_visits(bottom, rest, n);
    let next = dfs::step(model, g, provisional, None).next;
    assert(next.todo == frames(Seq::<(usize, usize)>::empty(), offsets, inputs, rest));
}

/// Taking an unseen ready root.
proof fn root_ready(before: Seq<u8>, st: Seq<u8>, offsets: Seq<usize>, inputs: Seq<usize>, ready: Seq<bool>, n: int,
    g: Edges, bottom: Seq<Task>, rest: Seq<Task>, model: Search, events: Seq<Event>, out: Seq<(usize, usize)>,
    provisional: spec_fn(int) -> Seq<crate::units::Word>, root: int)
    requires
        searching(before, Seq::empty(), offsets, inputs, ready, n, g, bottom, model, events, out, provisional),
        bottom.len() > 0, bottom.first() == Task::Visit(root), bottom.drop_first() == rest,
        0 <= root < n, before[root] == UNSEEN, ready[root], st == before.update(root, DONE),
    ensures
        dfs::step(model, g, provisional, None).event is None,
        searching(st, Seq::empty(), offsets, inputs, ready, n, g, rest, dfs::step(model, g, provisional, None).next,
            events, out, provisional),
{
    reveal(states_agree); reveal(stack_shape); reveal(reads_seen); reveal(open_listed);
    assert(model.todo == bottom);
    assert((model.state)(root) == model_state(before, ready)(root));
    rest_visits(bottom, rest, n);
    let next = dfs::step(model, g, provisional, None).next;
    assert(next.todo == frames(Seq::<(usize, usize)>::empty(), offsets, inputs, rest));
    assert forall|k: int| #[trigger] (next.state)(k) == model_state(st, ready)(k) by {
        assert((model.state)(k) == model_state(before, ready)(k));
    }
    assert(values_ok(st)) by {
        assert forall|k: int| 0 <= k < st.len() implies #[trigger] st[k] <= DONE by { if k != root { assert(st[k] == before[k]); } }
    }
    assert forall|k: int| 0 <= k < n implies #[trigger] st[k] != OPEN by {
        if k != root { assert(st[k] == before[k]); }
    }
    settled(before, st, ready, n, g, events, out, root);
}

/// Marking an unseen ready slot done keeps the transcript's facts.
proof fn settled(before: Seq<u8>, st: Seq<u8>, ready: Seq<bool>, n: int, g: Edges, events: Seq<Event>,
    out: Seq<(usize, usize)>, key: int)
    requires
        transcript_ok(before, ready, n, g, events, out), before.len() == n, ready.len() == n,
        0 <= key < n, before[key] == UNSEEN, ready[key], st == before.update(key, DONE),
    ensures transcript_ok(st, ready, n, g, events, out),
{
    reveal(transcript_ok);
    assert forall|e: int| 0 <= e < events.len() implies {
        let event = #[trigger] events[e];
        &&& 0 <= event.target() < n && !ready[event.target()] && st[event.target()] != UNSEEN
        &&& event is Finish ==> event->reads == g(event.target())
    } by {
        assert(before[events[e].target()] != UNSEEN);
    }
    assert forall|e: int, j: int| 0 <= e < events.len() && (#[trigger] events[e]) is Finish && 0 <= j < events[e]->reads.len()
        implies 0 <= #[trigger] events[e]->reads[j] < n && st[events[e]->reads[j]] != UNSEEN by {
        assert(before[events[e]->reads[j]] != UNSEEN);
    }
    assert forall|k: int| 0 <= k < n && #[trigger] st[k] == OPEN implies {
        &&& exists|b: int| 0 <= b < events.len() && is_begin(#[trigger] events[b], k)
        &&& forall|f: int| 0 <= f < events.len() ==> !is_finish(#[trigger] events[f], k)
    } by {
        assert(k != key);
        assert(before[k] == OPEN);
    }
    assert forall|k: int| 0 <= k < n && #[trigger] st[k] == DONE && !ready[k]
        implies exists|f: int| 0 <= f < events.len() && is_finish(#[trigger] events[f], k) by {
        assert(k != key);
        assert(before[k] == DONE);
    }
    assert forall|k: int| 0 <= k < n && #[trigger] ready[k] implies st[k] != OPEN by {
        if k != key { assert(st[k] == before[k]); }
    }
    assert forall|i: int| 0 <= i < out.len() implies {
        let pair = #[trigger] out[i];
        (pair.1 as int) < n && st[pair.1 as int] == DONE && !ready[pair.1 as int]
    } by {
        let pair = out[i];
        assert(before[pair.1 as int] == DONE);
    }
}

/// Opening an unseen root that is not ready.
proof fn root_open(before: Seq<u8>, st: Seq<u8>, stack: Seq<(usize, usize)>, offsets: Seq<usize>, inputs: Seq<usize>,
    ready: Seq<bool>, n: int, g: Edges, bottom: Seq<Task>, rest: Seq<Task>, model: Search, events: Seq<Event>,
    out: Seq<(usize, usize)>, provisional: spec_fn(int) -> Seq<crate::units::Word>, root: int)
    requires
        searching(before, Seq::empty(), offsets, inputs, ready, n, g, bottom, model, events, out, provisional),
        bottom.len() > 0, bottom.first() == Task::Visit(root), bottom.drop_first() == rest,
        0 <= root < n, before[root] == UNSEEN, !ready[root], st == before.update(root, OPEN),
        stack == seq![(root as usize, offsets[root])],
    ensures ({
        let it = dfs::step(model, g, provisional, None);
        &&& it.event == Some(Event::Begin { key: root, provisional: provisional(root) })
        &&& searching(st, stack, offsets, inputs, ready, n, g, rest, it.next, events.push(it.event->Some_0), out, provisional)
    }),
{
    reveal(reads_seen);
    let under = Seq::<(usize, usize)>::empty();
    assert(model.todo == bottom);
    rest_visits(bottom, rest, n);
    assert(under.push((root as usize, offsets[root])) =~= stack);
    assert(model.todo.drop_first() == frames(under, offsets, inputs, rest));
    assert(reads_seen(under, st, offsets, inputs));
    opened(before, st, under, stack, offsets, inputs, ready, n, g, rest, model, events, out, provisional, root);
}

/// The tasks of a stack with a fresh frame for `key` on top.
proof fn opened_todo(stack: Seq<(usize, usize)>, under: Seq<(usize, usize)>, offsets: Seq<usize>, inputs: Seq<usize>,
    g: Edges, n: int, rest: Seq<Task>, key: int)
    requires rows_hold(offsets, inputs, g, n), 0 <= key < n, key <= usize::MAX,
        stack == under.push((key as usize, offsets[key])),
    ensures frames(stack, offsets, inputs, rest) == dfs::requests(g(key)) + seq![Task::Finish(key)] + frames(under, offsets, inputs, rest),
{
    reveal(rows_hold);
    assert(stack.drop_last() =~= under);
    assert(stack.last() == (key as usize, offsets[key]));
}

/// Opening an unseen slot that is not ready on top of `under`, whose tasks
/// follow the model's first.
proof fn opened(before: Seq<u8>, st: Seq<u8>, under: Seq<(usize, usize)>, stack: Seq<(usize, usize)>,
    offsets: Seq<usize>, inputs: Seq<usize>, ready: Seq<bool>, n: int, g: Edges, rest: Seq<Task>, model: Search,
    events: Seq<Event>, out: Seq<(usize, usize)>, provisional: spec_fn(int) -> Seq<crate::units::Word>, key: int)
    requires
        before.len() == n && ready.len() == n && 0 <= n <= usize::MAX && values_ok(before) && rows_hold(offsets, inputs, g, n),
        offsets.len() == n + 1, model.todo.len() > 0, model.todo.first() == Task::Visit(key),
        model.todo.drop_first() == frames(under, offsets, inputs, rest),
        states_agree(model, before, ready), visits_only(rest, n),
        stack_shape(under, before, ready, offsets, n), reads_seen(under, st, offsets, inputs), open_listed(under, before, n),
        transcript_ok(before, ready, n, g, events, out), formed(events, provisional, out),
        0 <= key < n, before[key] == UNSEEN, !ready[key], st == before.update(key, OPEN),
        stack == under.push((key as usize, offsets[key])),
    ensures ({
        let it = dfs::step(model, g, provisional, None);
        &&& it.event == Some(Event::Begin { key, provisional: provisional(key) })
        &&& searching(st, stack, offsets, inputs, ready, n, g, rest, it.next, events.push(it.event->Some_0), out, provisional)
    }),
{
    reveal(states_agree);
    let it = dfs::step(model, g, provisional, None);
    assert((model.state)(key) == model_state(before, ready)(key));
    assert((model.state)(key) == kernel::UNSOLVED);
    opened_todo(stack, under, offsets, inputs, g, n, rest, key);
    assert(it.next.todo == frames(stack, offsets, inputs, rest));
    assert forall|k: int| #[trigger] (it.next.state)(k) == model_state(st, ready)(k) by {
        assert((model.state)(k) == model_state(before, ready)(k));
    }
    assert(values_ok(st)) by {
        assert forall|k: int| 0 <= k < st.len() implies #[trigger] st[k] <= DONE by { if k != key { assert(st[k] == before[k]); } }
    }
    opened_stack(before, st, under, stack, offsets, inputs, ready, n, g, key);
    opened_events(before, st, ready, n, g, events, out, provisional, key);
}

proof fn opened_stack(before: Seq<u8>, st: Seq<u8>, under: Seq<(usize, usize)>, stack: Seq<(usize, usize)>,
    offsets: Seq<usize>, inputs: Seq<usize>, ready: Seq<bool>, n: int, g: Edges, key: int)
    requires
        before.len() == n, ready.len() == n, n <= usize::MAX, rows_hold(offsets, inputs, g, n),
        stack_shape(under, before, ready, offsets, n), reads_seen(under, st, offsets, inputs), open_listed(under, before, n),
        0 <= key < n, before[key] == UNSEEN, !ready[key], st == before.update(key, OPEN),
        stack == under.push((key as usize, offsets[key])),
    ensures
        stack_shape(stack, st, ready, offsets, n), reads_seen(stack, st, offsets, inputs), open_listed(stack, st, n),
{
    reveal(stack_shape); reveal(reads_seen); reveal(open_listed); reveal(rows_hold);
    assert(offsets[key] <= offsets[key + 1]);
    let top = (key as usize, offsets[key]);
    assert(stack[under.len() as int] == top);
    assert forall|i: int| 0 <= i < stack.len() implies {
        let frame = #[trigger] stack[i];
        &&& (frame.0 as int) < n && !ready[frame.0 as int] && st[frame.0 as int] == OPEN
        &&& offsets[frame.0 as int] <= frame.1 <= offsets[frame.0 as int + 1]
    } by {
        if i < under.len() {
            assert(stack[i] == under[i]);
            assert(before[under[i].0 as int] == OPEN);
        }
    }
    assert forall|i: int, j: int| 0 <= i < j < stack.len() implies (#[trigger] stack[i]).0 != (#[trigger] stack[j]).0 by {
        assert(stack[i] == under[i]);
        assert(before[under[i].0 as int] == OPEN);
        if j < under.len() { assert(stack[j] == under[j]); }
    }
    assert forall|i: int, j: int| 0 <= i < stack.len() && offsets[(#[trigger] stack[i]).0 as int] <= j < stack[i].1
        implies st[#[trigger] inputs[j] as int] != UNSEEN by {
        if i < under.len() { assert(stack[i] == under[i]); }
    }
    assert forall|k: int| 0 <= k < n && st[k] == OPEN implies exists|i: int| 0 <= i < stack.len() && (#[trigger] stack[i]).0 as int == k by {
        if k == key {
            assert(stack[under.len() as int].0 as int == k);
        } else {
            assert(before[k] == OPEN);
            let i = choose|i: int| 0 <= i < under.len() && (#[trigger] under[i]).0 as int == k;
            assert(stack[i] == under[i]);
        }
    }
}

proof fn opened_events(before: Seq<u8>, st: Seq<u8>, ready: Seq<bool>, n: int, g: Edges, events: Seq<Event>,
    out: Seq<(usize, usize)>, provisional: spec_fn(int) -> Seq<crate::units::Word>, key: int)
    requires
        transcript_ok(before, ready, n, g, events, out), formed(events, provisional, out),
        before.len() == n, ready.len() == n,
        0 <= key < n, before[key] == UNSEEN, !ready[key], st == before.update(key, OPEN),
    ensures ({
        let next_events = events.push(Event::Begin { key, provisional: provisional(key) });
        &&& transcript_ok(st, ready, n, g, next_events, out)
        &&& formed(next_events, provisional, out)
    }),
{
    reveal(transcript_ok);
    let event = Event::Begin { key, provisional: provisional(key) };
    let next_events = events.push(event);
    let i = events.len() as int;
    assert(next_events[i] == event);
    assert forall|a: int| 0 <= a < events.len() implies next_events[a] == events[a] by {}
    assert forall|e: int| 0 <= e < events.len() implies (#[trigger] events[e]).target() != key by {
        assert(before[events[e].target()] != UNSEEN);
    }
    assert forall|e: int, j: int| 0 <= e < events.len() && (#[trigger] events[e]) is Finish && 0 <= j < events[e]->reads.len()
        implies #[trigger] events[e]->reads[j] != key by {
        assert(before[events[e]->reads[j]] != UNSEEN);
    }
    begun_formed(events, provisional, out, key);
    assert forall|e: int| 0 <= e < next_events.len() implies {
        let event = #[trigger] next_events[e];
        &&& 0 <= event.target() < n && !ready[event.target()] && st[event.target()] != UNSEEN
        &&& event is Finish ==> event->reads == g(event.target())
    } by {
        if e < i {
            assert(next_events[e] == events[e]);
            assert(before[events[e].target()] != UNSEEN);
        }
    }
    assert forall|e: int, j: int| 0 <= e < next_events.len() && (#[trigger] next_events[e]) is Finish && 0 <= j < next_events[e]->reads.len()
        implies 0 <= #[trigger] next_events[e]->reads[j] < n && st[next_events[e]->reads[j]] != UNSEEN by {
        assert(e < i);
        assert(next_events[e] == events[e]);
        assert(before[events[e]->reads[j]] != UNSEEN);
    }
    assert forall|k: int| 0 <= k < n && #[trigger] st[k] == OPEN implies {
        &&& exists|b: int| 0 <= b < next_events.len() && is_begin(#[trigger] next_events[b], k)
        &&& forall|f: int| 0 <= f < next_events.len() ==> !is_finish(#[trigger] next_events[f], k)
    } by {
        if k == key {
            assert(is_begin(next_events[i], k));
            assert forall|f: int| 0 <= f < next_events.len() implies !is_finish(#[trigger] next_events[f], k) by {
                if f < i { assert(next_events[f] == events[f]); }
            }
        } else {
            assert(before[k] == OPEN);
            let b = choose|b: int| 0 <= b < events.len() && is_begin(#[trigger] events[b], k);
            assert(next_events[b] == events[b]);
            assert forall|f: int| 0 <= f < next_events.len() implies !is_finish(#[trigger] next_events[f], k) by {
                if f < i { assert(next_events[f] == events[f]); }
            }
        }
    }
    assert forall|k: int| 0 <= k < n && #[trigger] st[k] == DONE && !ready[k]
        implies exists|f: int| 0 <= f < next_events.len() && is_finish(#[trigger] next_events[f], k) by {
        assert(before[k] == DONE);
        let f = choose|f: int| 0 <= f < events.len() && is_finish(#[trigger] events[f], k);
        assert(next_events[f] == events[f]);
    }
    assert forall|k: int| 0 <= k < n && #[trigger] ready[k] implies st[k] != OPEN by {
        assert(k != key);
    }
    assert forall|x: int| 0 <= x < out.len() implies {
        let pair = #[trigger] out[x];
        (pair.1 as int) < n && st[pair.1 as int] == DONE && !ready[pair.1 as int]
    } by {
        assert(before[out[x].1 as int] == DONE);
    }
}

/// A begin of a key no event names keeps the transcript well formed.
proof fn begun_formed(events: Seq<Event>, provisional: spec_fn(int) -> Seq<crate::units::Word>, out: Seq<(usize, usize)>, key: int)
    requires
        formed(events, provisional, out),
        forall|e: int| 0 <= e < events.len() ==> (#[trigger] events[e]).target() != key,
        forall|e: int, j: int| 0 <= e < events.len() && (#[trigger] events[e]) is Finish && 0 <= j < events[e]->reads.len()
            ==> #[trigger] events[e]->reads[j] != key,
    ensures formed(events.push(Event::Begin { key, provisional: provisional(key) }), provisional, out),
{
    reveal(formed);
    let event = Event::Begin { key, provisional: provisional(key) };
    let next_events = events.push(event);
    let i = events.len() as int;
    let cut = cut_by(out);
    assert(next_events[i] == event);
    assert forall|a: int| 0 <= a < events.len() implies next_events[a] == events[a] by {}
    assert forall|a: int, b: int| 0 <= a < b < next_events.len() && next_events[a].target() == next_events[b].target()
        implies (#[trigger] next_events[a]) is Begin && (#[trigger] next_events[b]) is Finish by {
        assert(next_events[a] == events[a]);
        if b < i { assert(next_events[b] == events[b]); }
    }
    assert forall|a: int| 0 <= a < next_events.len() && (#[trigger] next_events[a]) is Begin
        implies next_events[a]->provisional == provisional(next_events[a].target()) by {
        if a < i { assert(next_events[a] == events[a]); }
    }
    assert forall|a: int| 0 <= a < next_events.len() && (#[trigger] next_events[a]) is Finish
        implies exists|b: int| 0 <= b < a && is_begin(#[trigger] next_events[b], next_events[a].target()) by {
        assert(a < i);
        assert(next_events[a] == events[a]);
        let b = choose|b: int| 0 <= b < a && is_begin(#[trigger] events[b], events[a].target());
        assert(next_events[b] == events[b]);
    }
    assert forall|a: int, j: int| 0 <= a < next_events.len() && (#[trigger] next_events[a]) is Finish
        && 0 <= j < next_events[a]->reads.len() implies {
        let k = next_events[a].target();
        let input = #[trigger] next_events[a]->reads[j];
        if cut(k, input) {
            &&& exists|b: int| 0 <= b < a && is_begin(#[trigger] next_events[b], input)
            &&& forall|f: int| 0 <= f < a ==> !is_finish(#[trigger] next_events[f], input)
        } else {
            ||| exists|f: int| 0 <= f < a && is_finish(#[trigger] next_events[f], input)
            ||| forall|e: int| 0 <= e < next_events.len() ==> (#[trigger] next_events[e]).target() != input
        }
    } by {
        assert(a < i);
        assert(next_events[a] == events[a]);
        let k = events[a].target();
        let input = events[a]->reads[j];
        assert(input != key);
        if cut(k, input) {
            let b = choose|b: int| 0 <= b < a && is_begin(#[trigger] events[b], input);
            assert(next_events[b] == events[b]);
            assert forall|f: int| 0 <= f < a implies !is_finish(#[trigger] next_events[f], input) by {
                assert(next_events[f] == events[f]);
            }
        } else if exists|f: int| 0 <= f < a && is_finish(#[trigger] events[f], input) {
            let f = choose|f: int| 0 <= f < a && is_finish(#[trigger] events[f], input);
            assert(next_events[f] == events[f]);
        } else {
            assert forall|e: int| 0 <= e < next_events.len() implies (#[trigger] next_events[e]).target() != input by {
                if e < i { assert(next_events[e] == events[e]); }
            }
        }
    }
}

/// Advancing past an input of the top frame, and the model's matching visit.
proof fn advanced_facts(before: Seq<u8>, stack: Seq<(usize, usize)>, advanced: Seq<(usize, usize)>, offsets: Seq<usize>,
    inputs: Seq<usize>, ready: Seq<bool>, n: int, g: Edges, rest: Seq<Task>, model: Search, events: Seq<Event>,
    out: Seq<(usize, usize)>, provisional: spec_fn(int) -> Seq<crate::units::Word>)
    requires
        searching(before, stack, offsets, inputs, ready, n, g, rest, model, events, out, provisional),
        stack.len() > 0, stack.last().1 < offsets[stack.last().0 as int + 1],
        advanced == stack.update(stack.len() - 1, (stack.last().0, (stack.last().1 + 1) as usize)),
    ensures ({
        let top = stack.last();
        let key = inputs[top.1 as int] as int;
        &&& 0 <= key < n
        &&& model.todo.len() > 0 && model.todo.first() == Task::Visit(key)
        &&& model.todo.drop_first() == frames(advanced, offsets, inputs, rest)
        &&& stack_shape(advanced, before, ready, offsets, n)
        &&& open_listed(advanced, before, n)
        &&& forall|i: int, j: int| #![trigger advanced[i], inputs[j]]
            0 <= i < advanced.len() && offsets[advanced[i].0 as int] <= j < advanced[i].1
            ==> (inputs[j] as int) < n && (before[inputs[j] as int] != UNSEEN || (i == stack.len() - 1 && j == top.1))
    }),
{
    reveal(stack_shape); reveal(open_listed); reveal(reads_seen); reveal(rows_hold);
    let top = stack.last();
    let last = stack.len() - 1;
    assert(stack[last] == top);
    assert(advanced[last] == (top.0, (top.1 + 1) as usize));
    frames_top(stack, offsets, inputs, rest);
    assert forall|i: int| 0 <= i < advanced.len() implies {
        let frame = #[trigger] advanced[i];
        &&& (frame.0 as int) < n && !ready[frame.0 as int] && before[frame.0 as int] == OPEN
        &&& offsets[frame.0 as int] <= frame.1 <= offsets[frame.0 as int + 1]
    } by { if i != last { assert(advanced[i] == stack[i]); } }
    assert forall|i: int, j: int| 0 <= i < j < advanced.len() implies (#[trigger] advanced[i]).0 != (#[trigger] advanced[j]).0 by {
        assert(advanced[i].0 == stack[i].0 && advanced[j].0 == stack[j].0);
    }
    assert forall|k: int| 0 <= k < n && before[k] == OPEN implies exists|i: int| 0 <= i < advanced.len() && (#[trigger] advanced[i]).0 as int == k by {
        let i = choose|i: int| 0 <= i < stack.len() && (#[trigger] stack[i]).0 as int == k;
        assert(advanced[i].0 == stack[i].0);
    }
    assert forall|i: int, j: int| #![trigger advanced[i], inputs[j]]
        0 <= i < advanced.len() && offsets[advanced[i].0 as int] <= j < advanced[i].1
        implies (inputs[j] as int) < n && (before[inputs[j] as int] != UNSEEN || (i == last && j == top.1)) by {
        let k = advanced[i].0 as int;
        assert(offsets[k] <= offsets[k + 1]);
        if i != last { assert(advanced[i] == stack[i]); }
    }
}

/// Reading an unseen ready input.
proof fn input_ready(before: Seq<u8>, st: Seq<u8>, stack: Seq<(usize, usize)>, advanced: Seq<(usize, usize)>,
    offsets: Seq<usize>, inputs: Seq<usize>, ready: Seq<bool>, n: int, g: Edges, rest: Seq<Task>, model: Search,
    events: Seq<Event>, out: Seq<(usize, usize)>, provisional: spec_fn(int) -> Seq<crate::units::Word>)
    requires
        searching(before, stack, offsets, inputs, ready, n, g, rest, model, events, out, provisional),
        stack.len() > 0, stack.last().1 < offsets[stack.last().0 as int + 1],
        advanced == stack.update(stack.len() - 1, (stack.last().0, (stack.last().1 + 1) as usize)),
        before[inputs[stack.last().1 as int] as int] == UNSEEN, ready[inputs[stack.last().1 as int] as int],
        st == before.update(inputs[stack.last().1 as int] as int, DONE),
    ensures
        dfs::step(model, g, provisional, None).event is None,
        searching(st, advanced, offsets, inputs, ready, n, g, rest, dfs::step(model, g, provisional, None).next,
            events, out, provisional),
{
    advanced_facts(before, stack, advanced, offsets, inputs, ready, n, g, rest, model, events, out, provisional);
    reveal(states_agree); reveal(stack_shape); reveal(reads_seen); reveal(open_listed);
    let key = inputs[stack.last().1 as int] as int;
    assert((model.state)(key) == model_state(before, ready)(key));
    let next = dfs::step(model, g, provisional, None).next;
    assert forall|k: int| #[trigger] (next.state)(k) == model_state(st, ready)(k) by {
        assert((model.state)(k) == model_state(before, ready)(k));
    }
    assert(values_ok(st)) by {
        assert forall|k: int| 0 <= k < st.len() implies #[trigger] st[k] <= DONE by { if k != key { assert(st[k] == before[k]); } }
    }
    assert forall|i: int| 0 <= i < advanced.len() implies {
        let frame = #[trigger] advanced[i];
        &&& (frame.0 as int) < n && !ready[frame.0 as int] && st[frame.0 as int] == OPEN
        &&& offsets[frame.0 as int] <= frame.1 <= offsets[frame.0 as int + 1]
    } by { assert(before[advanced[i].0 as int] == OPEN); }
    assert forall|i: int, j: int| 0 <= i < advanced.len() && offsets[(#[trigger] advanced[i]).0 as int] <= j < advanced[i].1
        implies st[#[trigger] inputs[j] as int] != UNSEEN by {
        assert((inputs[j] as int) < n);
        if inputs[j] as int != key { assert(st[inputs[j] as int] == before[inputs[j] as int]); }
    }
    assert forall|k: int| 0 <= k < n && st[k] == OPEN implies exists|i: int| 0 <= i < advanced.len() && (#[trigger] advanced[i]).0 as int == k by {
        assert(k != key);
        assert(before[k] == OPEN);
    }
    settled(before, st, ready, n, g, events, out, key);
}

/// Reading an input that is open or done.
proof fn input_seen(st: Seq<u8>, stack: Seq<(usize, usize)>, advanced: Seq<(usize, usize)>,
    offsets: Seq<usize>, inputs: Seq<usize>, ready: Seq<bool>, n: int, g: Edges, rest: Seq<Task>, model: Search,
    events: Seq<Event>, out: Seq<(usize, usize)>, provisional: spec_fn(int) -> Seq<crate::units::Word>)
    requires
        searching(st, stack, offsets, inputs, ready, n, g, rest, model, events, out, provisional),
        stack.len() > 0, stack.last().1 < offsets[stack.last().0 as int + 1],
        advanced == stack.update(stack.len() - 1, (stack.last().0, (stack.last().1 + 1) as usize)),
        st[inputs[stack.last().1 as int] as int] != UNSEEN,
    ensures
        dfs::step(model, g, provisional, None).event is None,
        searching(st, advanced, offsets, inputs, ready, n, g, rest, dfs::step(model, g, provisional, None).next,
            events, out, provisional),
{
    advanced_facts(st, stack, advanced, offsets, inputs, ready, n, g, rest, model, events, out, provisional);
    reveal(states_agree); reveal(reads_seen);
    let key = inputs[stack.last().1 as int] as int;
    assert((model.state)(key) == model_state(st, ready)(key));
    assert(st[key] <= DONE);
    assert forall|i: int, j: int| 0 <= i < advanced.len() && offsets[(#[trigger] advanced[i]).0 as int] <= j < advanced[i].1
        implies st[#[trigger] inputs[j] as int] != UNSEEN by {}
}

/// Opening an unseen input that is not ready.
proof fn input_open(before: Seq<u8>, st: Seq<u8>, stack: Seq<(usize, usize)>, advanced: Seq<(usize, usize)>,
    stack_after: Seq<(usize, usize)>, offsets: Seq<usize>, inputs: Seq<usize>, ready: Seq<bool>, n: int, g: Edges,
    rest: Seq<Task>, model: Search, events: Seq<Event>, out: Seq<(usize, usize)>, provisional: spec_fn(int) -> Seq<crate::units::Word>)
    requires
        searching(before, stack, offsets, inputs, ready, n, g, rest, model, events, out, provisional),
        stack.len() > 0, stack.last().1 < offsets[stack.last().0 as int + 1],
        advanced == stack.update(stack.len() - 1, (stack.last().0, (stack.last().1 + 1) as usize)),
        before[inputs[stack.last().1 as int] as int] == UNSEEN, !ready[inputs[stack.last().1 as int] as int],
        st == before.update(inputs[stack.last().1 as int] as int, OPEN),
        stack_after == advanced.push((inputs[stack.last().1 as int], offsets[inputs[stack.last().1 as int] as int])),
    ensures ({
        let it = dfs::step(model, g, provisional, None);
        let key = inputs[stack.last().1 as int] as int;
        &&& it.event == Some(Event::Begin { key, provisional: provisional(key) })
        &&& searching(st, stack_after, offsets, inputs, ready, n, g, rest, it.next, events.push(it.event->Some_0), out, provisional)
    }),
{
    advanced_facts(before, stack, advanced, offsets, inputs, ready, n, g, rest, model, events, out, provisional);
    reveal(reads_seen);
    let key = inputs[stack.last().1 as int] as int;
    assert forall|i: int, j: int| 0 <= i < advanced.len() && offsets[(#[trigger] advanced[i]).0 as int] <= j < advanced[i].1
        implies st[#[trigger] inputs[j] as int] != UNSEEN by {
        assert((inputs[j] as int) < n);
        if inputs[j] as int != key { assert(st[inputs[j] as int] == before[inputs[j] as int]); }
    }
    opened(before, st, advanced, stack_after, offsets, inputs, ready, n, g, rest, model, events, out, provisional, key);
}

/// Which reads of `reader` the open-read list holds.
proof fn open_reads_contains(inputs: Seq<usize>, st: Seq<u8>, reader: int, from: int, to: int, pair: (usize, usize))
    requires 0 <= reader <= usize::MAX, 0 <= from, to <= inputs.len(),
        forall|j: int| from <= j < to ==> (#[trigger] inputs[j] as int) < st.len(),
    ensures open_reads(inputs, st, reader, from, to).contains(pair)
        <==> (pair.1 as int == reader && st[pair.0 as int] == OPEN && exists|j: int| from <= j < to && #[trigger] inputs[j] == pair.0),
    decreases to - from,
{
    if to > from {
        open_reads_contains(inputs, st, reader, from, to - 1, pair);
        let prior = open_reads(inputs, st, reader, from, to - 1);
        let input = inputs[to - 1];
        if st[input as int] == OPEN {
            let all = prior.push((input, reader as usize));
            if all.contains(pair) {
                let i = choose|i: int| 0 <= i < all.len() && all[i] == pair;
                if i < prior.len() { assert(prior[i] == pair); }
            }
            if prior.contains(pair) {
                let i = choose|i: int| 0 <= i < prior.len() && prior[i] == pair;
                assert(all[i] == pair);
            }
            if pair.1 as int == reader && pair.0 == input { assert(all[prior.len() as int] == pair); }
        }
    }
}

proof fn recorded_step(reported: Seq<(usize, usize)>, before_out: Seq<(usize, usize)>, out: Seq<(usize, usize)>,
    inputs: Seq<usize>, st: Seq<u8>, reader: int, from: int, read: int)
    requires
        recorded(reported, before_out, inputs, st, reader, from, read), from <= read < inputs.len(),
        (inputs[read] as int) < st.len(),
        st[inputs[read] as int] == OPEN ==> out == before_out.push((inputs[read], reader as usize)),
        st[inputs[read] as int] != OPEN ==> out == before_out,
    ensures recorded(reported, out, inputs, st, reader, from, read + 1),
{
    let prior = open_reads(inputs, st, reader, from, read);
    if st[inputs[read] as int] == OPEN {
        assert((reported + prior).push((inputs[read], reader as usize)) =~= reported + prior.push((inputs[read], reader as usize)));
    }
}

/// Finishing the top slot: its open reads are its back edges.
proof fn finished(before: Seq<u8>, st: Seq<u8>, stack: Seq<(usize, usize)>, stack_after: Seq<(usize, usize)>,
    offsets: Seq<usize>, inputs: Seq<usize>, ready: Seq<bool>, n: int, g: Edges, rest: Seq<Task>, model: Search,
    events: Seq<Event>, reported: Seq<(usize, usize)>, out: Seq<(usize, usize)>, provisional: spec_fn(int) -> Seq<crate::units::Word>,
    reader: int)
    requires
        searching(before, stack, offsets, inputs, ready, n, g, rest, model, events, reported, provisional),
        stack.len() > 0, stack.last().0 as int == reader, stack.last().1 == offsets[reader + 1],
        recorded(reported, out, inputs, before, reader, offsets[reader] as int, offsets[reader + 1] as int),
        st == before.update(reader, DONE), stack_after == stack.drop_last(),
    ensures ({
        let it = dfs::step(model, g, provisional, None);
        &&& it.event == Some(Event::Finish { key: reader, reads: g(reader) })
        &&& searching(st, stack_after, offsets, inputs, ready, n, g, rest, it.next, events.push(it.event->Some_0), out, provisional)
    }),
{
    stack_facts(before, stack, offsets, inputs, ready, n, g, rest, model, events, reported, provisional);
    frames_top(stack, offsets, inputs, rest);
    reveal(states_agree);
    let it = dfs::step(model, g, provisional, None);
    assert(it.next.todo == frames(stack_after, offsets, inputs, rest));
    assert forall|k: int| #[trigger] (it.next.state)(k) == model_state(st, ready)(k) by {
        assert((model.state)(k) == model_state(before, ready)(k));
    }
    assert(values_ok(st)) by {
        assert forall|k: int| 0 <= k < st.len() implies #[trigger] st[k] <= DONE by { if k != reader { assert(st[k] == before[k]); } }
    }
    finished_stack(before, st, stack, stack_after, offsets, inputs, ready, n, g, reader);
    rows_bounded(offsets, inputs, g, n);
    finished_reported(before, ready, n, g, events, reported, reader);
    cut_facts(reported, out, inputs, offsets, before, g, n, reader);
    finished_formed(before, ready, n, g, events, reported, out, provisional, reader);
    finished_transcript(before, st, ready, n, g, events, reported, out, reader);
}

proof fn finished_stack(before: Seq<u8>, st: Seq<u8>, stack: Seq<(usize, usize)>, stack_after: Seq<(usize, usize)>,
    offsets: Seq<usize>, inputs: Seq<usize>, ready: Seq<bool>, n: int, g: Edges, reader: int)
    requires
        before.len() == n, rows_hold(offsets, inputs, g, n),
        stack_shape(stack, before, ready, offsets, n), reads_seen(stack, before, offsets, inputs), open_listed(stack, before, n),
        stack.len() > 0, stack.last().0 as int == reader, stack.last().1 == offsets[reader + 1], 0 <= reader < n,
        st == before.update(reader, DONE), stack_after == stack.drop_last(),
    ensures
        stack_shape(stack_after, st, ready, offsets, n), reads_seen(stack_after, st, offsets, inputs), open_listed(stack_after, st, n),
        forall|j: int| 0 <= j < g(reader).len() ==> before[#[trigger] g(reader)[j]] != UNSEEN,
{
    reveal(stack_shape); reveal(reads_seen); reveal(open_listed); reveal(rows_hold);
    let last = stack.len() - 1;
    let top = stack.last();
    assert(stack[last] == top);
    assert forall|a: int| 0 <= a < stack_after.len() implies {
        let frame = #[trigger] stack_after[a];
        &&& (frame.0 as int) < n && !ready[frame.0 as int] && st[frame.0 as int] == OPEN
        &&& offsets[frame.0 as int] <= frame.1 <= offsets[frame.0 as int + 1]
    } by {
        assert(stack_after[a] == stack[a]);
        assert(stack[a].0 != stack[last].0);
    }
    assert forall|a: int, b: int| 0 <= a < b < stack_after.len() implies (#[trigger] stack_after[a]).0 != (#[trigger] stack_after[b]).0 by {
        assert(stack_after[a] == stack[a] && stack_after[b] == stack[b]);
    }
    assert forall|a: int, j: int| 0 <= a < stack_after.len() && offsets[(#[trigger] stack_after[a]).0 as int] <= j < stack_after[a].1
        implies st[#[trigger] inputs[j] as int] != UNSEEN by {
        assert(stack_after[a] == stack[a]);
        let k = stack[a].0 as int;
        assert(offsets[k] <= offsets[k + 1]);
        assert((inputs[j] as int) < n);
        assert(before[inputs[j] as int] != UNSEEN);
    }
    assert forall|k: int| 0 <= k < n && st[k] == OPEN implies exists|a: int| 0 <= a < stack_after.len() && (#[trigger] stack_after[a]).0 as int == k by {
        assert(k != reader);
        assert(before[k] == OPEN);
        let a = choose|a: int| 0 <= a < stack.len() && (#[trigger] stack[a]).0 as int == k;
        assert(a != last);
        assert(stack_after[a] == stack[a]);
    }
    let from = offsets[reader] as int;
    let to = offsets[reader + 1] as int;
    assert(g(reader) == ints(inputs.subrange(from, to)));
    ints_subrange(inputs, from, to);
    assert forall|j: int| 0 <= j < g(reader).len() implies before[#[trigger] g(reader)[j]] != UNSEEN by {
        assert(g(reader)[j] == inputs[from + j] as int);
        assert(before[inputs[from + j] as int] != UNSEEN);
    }
}

proof fn rows_bounded(offsets: Seq<usize>, inputs: Seq<usize>, g: Edges, n: int)
    requires rows_hold(offsets, inputs, g, n),
    ensures forall|k: int, j: int| 0 <= k < n && 0 <= j < g(k).len() ==> 0 <= #[trigger] g(k)[j] < n,
{
    reveal(rows_hold);
}

/// The finishing reader has reported no back edge and has begun.
proof fn finished_reported(before: Seq<u8>, ready: Seq<bool>, n: int, g: Edges, events: Seq<Event>,
    reported: Seq<(usize, usize)>, reader: int)
    requires transcript_ok(before, ready, n, g, events, reported), 0 <= reader < n, before[reader] == OPEN,
    ensures
        forall|x: int| 0 <= x < reported.len() ==> (#[trigger] reported[x]).1 as int != reader,
{
    reveal(transcript_ok);
    assert forall|x: int| 0 <= x < reported.len() implies (#[trigger] reported[x]).1 as int != reader by {
        assert(before[reported[x].1 as int] == DONE);
    }
}

/// The back edges after the reader's finish differ from those before only in
/// the reader's own reads, which are cut exactly when the input is open.
pub open spec fn cut_changes(reported: Seq<(usize, usize)>, out: Seq<(usize, usize)>, before: Seq<u8>, g: Edges, n: int,
    reader: int) -> bool
{
    &&& forall|k: int, input: int| 0 <= k < n && 0 <= input < n && k != reader
        ==> #[trigger] cut_by(out)(k, input) == cut_by(reported)(k, input)
    &&& forall|j: int| 0 <= j < g(reader).len() ==> cut_by(out)(reader, #[trigger] g(reader)[j]) == (before[g(reader)[j]] == OPEN)
    &&& forall|x: int| 0 <= x < out.len() ==> {
        ||| x < reported.len() && #[trigger] out[x] == reported[x]
        ||| reported.len() <= x && out[x].1 as int == reader
    }
}

proof fn cut_facts(reported: Seq<(usize, usize)>, out: Seq<(usize, usize)>, inputs: Seq<usize>, offsets: Seq<usize>,
    before: Seq<u8>, g: Edges, n: int, reader: int)
    requires
        rows_hold(offsets, inputs, g, n), before.len() == n, 0 <= reader < n, n <= usize::MAX,
        recorded(reported, out, inputs, before, reader, offsets[reader] as int, offsets[reader + 1] as int),
        forall|x: int| 0 <= x < reported.len() ==> (#[trigger] reported[x]).1 as int != reader,
    ensures cut_changes(reported, out, before, g, n, reader),
{
    reveal(rows_hold);
    let from = offsets[reader] as int;
    let to = offsets[reader + 1] as int;
    let fresh = open_reads(inputs, before, reader, from, to);
    assert(out == reported + fresh);
    assert(g(reader) == ints(inputs.subrange(from, to)));
    ints_subrange(inputs, from, to);
    assert forall|q: int| from <= q < to implies (#[trigger] inputs[q] as int) < before.len() by {}
    assert forall|x: int| 0 <= x < fresh.len() implies (#[trigger] fresh[x]).1 as int == reader by {
        open_reads_contains(inputs, before, reader, from, to, fresh[x]);
        assert(fresh.contains(fresh[x]));
    }
    assert forall|k: int, input: int| 0 <= k < n && 0 <= input < n && k != reader
        implies #[trigger] cut_by(out)(k, input) == cut_by(reported)(k, input) by {
        let pair = (input as usize, k as usize);
        if out.contains(pair) {
            let x = choose|x: int| 0 <= x < out.len() && out[x] == pair;
            if x < reported.len() { assert(reported[x] == pair); } else { assert(fresh[x - reported.len()] == pair); }
        }
        if reported.contains(pair) {
            let x = choose|x: int| 0 <= x < reported.len() && reported[x] == pair;
            assert(out[x] == pair);
        }
    }
    assert forall|j: int| 0 <= j < g(reader).len() implies cut_by(out)(reader, #[trigger] g(reader)[j]) == (before[g(reader)[j]] == OPEN) by {
        let input = g(reader)[j];
        let pair = (input as usize, reader as usize);
        assert(input == inputs[from + j] as int);
        open_reads_contains(inputs, before, reader, from, to, pair);
        if out.contains(pair) {
            let x = choose|x: int| 0 <= x < out.len() && out[x] == pair;
            if x < reported.len() { assert(reported[x] == pair); } else { assert(fresh[x - reported.len()] == pair); }
        }
        if before[input] == OPEN {
            assert(inputs[from + j] == pair.0);
            assert(fresh.contains(pair));
            let x = choose|x: int| 0 <= x < fresh.len() && fresh[x] == pair;
            assert(out[reported.len() + x] == pair);
        }
    }
    assert forall|x: int| 0 <= x < out.len() implies {
        ||| x < reported.len() && #[trigger] out[x] == reported[x]
        ||| reported.len() <= x && out[x].1 as int == reader
    } by {
        if reported.len() <= x { assert(out[x] == fresh[x - reported.len()]); }
    }
}

/// The finish of the top slot keeps the transcript well formed.
proof fn finished_formed(before: Seq<u8>, ready: Seq<bool>, n: int, g: Edges, events: Seq<Event>,
    reported: Seq<(usize, usize)>, out: Seq<(usize, usize)>, provisional: spec_fn(int) -> Seq<crate::units::Word>, reader: int)
    requires
        transcript_ok(before, ready, n, g, events, reported), formed(events, provisional, reported),
        before.len() == n, ready.len() == n, values_ok(before),
        0 <= reader < n, before[reader] == OPEN, !ready[reader],
        forall|k: int, j: int| 0 <= k < n && 0 <= j < g(k).len() ==> 0 <= #[trigger] g(k)[j] < n,
        forall|j: int| 0 <= j < g(reader).len() ==> before[#[trigger] g(reader)[j]] != UNSEEN,
        cut_changes(reported, out, before, g, n, reader),
    ensures formed(events.push(Event::Finish { key: reader, reads: g(reader) }), provisional, out),
{
    reveal(formed); reveal(transcript_ok);
    let event = Event::Finish { key: reader, reads: g(reader) };
    let next_events = events.push(event);
    let i = events.len() as int;
    let cut = cut_by(out);
    let old_cut = cut_by(reported);
    assert(next_events[i] == event);
    assert forall|a: int| 0 <= a < events.len() implies next_events[a] == events[a] by {}
    let b0 = choose|b: int| 0 <= b < events.len() && is_begin(#[trigger] events[b], reader);
    assert forall|f: int| 0 <= f < events.len() implies !is_finish(#[trigger] events[f], reader) by {}
    assert forall|a: int, b: int| 0 <= a < b < next_events.len() && next_events[a].target() == next_events[b].target()
        implies (#[trigger] next_events[a]) is Begin && (#[trigger] next_events[b]) is Finish by {
        assert(next_events[a] == events[a]);
        if b < i { assert(next_events[b] == events[b]); } else { assert(!is_finish(events[a], reader)); }
    }
    assert forall|a: int| 0 <= a < next_events.len() && (#[trigger] next_events[a]) is Begin
        implies next_events[a]->provisional == provisional(next_events[a].target()) by {
        assert(a < i);
        assert(next_events[a] == events[a]);
    }
    assert forall|a: int| 0 <= a < next_events.len() && (#[trigger] next_events[a]) is Finish
        implies exists|b: int| 0 <= b < a && is_begin(#[trigger] next_events[b], next_events[a].target()) by {
        if a == i {
            assert(next_events[b0] == events[b0]);
        } else {
            assert(next_events[a] == events[a]);
            let b = choose|b: int| 0 <= b < a && is_begin(#[trigger] events[b], events[a].target());
            assert(next_events[b] == events[b]);
        }
    }
    assert forall|a: int, j: int| 0 <= a < next_events.len() && (#[trigger] next_events[a]) is Finish
        && 0 <= j < next_events[a]->reads.len() implies {
        let k = next_events[a].target();
        let input = #[trigger] next_events[a]->reads[j];
        if cut(k, input) {
            &&& exists|b: int| 0 <= b < a && is_begin(#[trigger] next_events[b], input)
            &&& forall|f: int| 0 <= f < a ==> !is_finish(#[trigger] next_events[f], input)
        } else {
            ||| exists|f: int| 0 <= f < a && is_finish(#[trigger] next_events[f], input)
            ||| forall|e: int| 0 <= e < next_events.len() ==> (#[trigger] next_events[e]).target() != input
        }
    } by {
        if a == i {
            let input = g(reader)[j];
            assert(0 <= input < n);
            assert(before[input] != UNSEEN);
            assert(before[input] <= DONE);
            if before[input] == OPEN {
                let b = choose|b: int| 0 <= b < events.len() && is_begin(#[trigger] events[b], input);
                assert(next_events[b] == events[b]);
                assert forall|f: int| 0 <= f < a implies !is_finish(#[trigger] next_events[f], input) by {
                    assert(next_events[f] == events[f]);
                }
            } else if ready[input] {
                assert forall|e: int| 0 <= e < next_events.len() implies (#[trigger] next_events[e]).target() != input by {
                    if e < i { assert(next_events[e] == events[e]); }
                }
            } else {
                let f = choose|f: int| 0 <= f < events.len() && is_finish(#[trigger] events[f], input);
                assert(next_events[f] == events[f]);
            }
        } else {
            assert(next_events[a] == events[a]);
            let k = events[a].target();
            let input = events[a]->reads[j];
            assert(events[a]->reads == g(k));
            assert(0 <= input < n);
            assert(k != reader) by { if k == reader { assert(is_finish(events[a], reader)); } }
            assert(cut(k, input) == old_cut(k, input));
            if old_cut(k, input) {
                let b = choose|b: int| 0 <= b < a && is_begin(#[trigger] events[b], input);
                assert(next_events[b] == events[b]);
                assert forall|f: int| 0 <= f < a implies !is_finish(#[trigger] next_events[f], input) by {
                    assert(next_events[f] == events[f]);
                }
            } else if exists|f: int| 0 <= f < a && is_finish(#[trigger] events[f], input) {
                let f = choose|f: int| 0 <= f < a && is_finish(#[trigger] events[f], input);
                assert(next_events[f] == events[f]);
            } else {
                assert(forall|e: int| 0 <= e < events.len() ==> (#[trigger] events[e]).target() != input);
                assert(events[b0].target() == reader);
                assert forall|e: int| 0 <= e < next_events.len() implies (#[trigger] next_events[e]).target() != input by {
                    if e < i { assert(next_events[e] == events[e]); }
                }
            }
        }
    }
}

/// The finish of the top slot keeps the transcript's facts.
proof fn finished_transcript(before: Seq<u8>, st: Seq<u8>, ready: Seq<bool>, n: int, g: Edges, events: Seq<Event>,
    reported: Seq<(usize, usize)>, out: Seq<(usize, usize)>, reader: int)
    requires
        transcript_ok(before, ready, n, g, events, reported),
        before.len() == n, ready.len() == n,
        0 <= reader < n, before[reader] == OPEN, !ready[reader], st == before.update(reader, DONE),
        forall|k: int, j: int| 0 <= k < n && 0 <= j < g(k).len() ==> 0 <= #[trigger] g(k)[j] < n,
        forall|j: int| 0 <= j < g(reader).len() ==> before[#[trigger] g(reader)[j]] != UNSEEN,
        cut_changes(reported, out, before, g, n, reader),
    ensures transcript_ok(st, ready, n, g, events.push(Event::Finish { key: reader, reads: g(reader) }), out),
{
    reveal(transcript_ok);
    let event = Event::Finish { key: reader, reads: g(reader) };
    let next_events = events.push(event);
    let i = events.len() as int;
    assert(next_events[i] == event);
    assert forall|a: int| 0 <= a < events.len() implies next_events[a] == events[a] by {}
    assert forall|e: int| 0 <= e < next_events.len() implies {
        let event = #[trigger] next_events[e];
        &&& 0 <= event.target() < n && !ready[event.target()] && st[event.target()] != UNSEEN
        &&& event is Finish ==> event->reads == g(event.target())
    } by {
        if e < i {
            assert(next_events[e] == events[e]);
            assert(before[events[e].target()] != UNSEEN);
        }
    }
    assert forall|e: int, j: int| 0 <= e < next_events.len() && (#[trigger] next_events[e]) is Finish && 0 <= j < next_events[e]->reads.len()
        implies 0 <= #[trigger] next_events[e]->reads[j] < n && st[next_events[e]->reads[j]] != UNSEEN by {
        if e < i {
            assert(next_events[e] == events[e]);
            assert(before[events[e]->reads[j]] != UNSEEN);
        } else {
            assert(before[g(reader)[j]] != UNSEEN);
        }
    }
    assert forall|k: int| 0 <= k < n && #[trigger] st[k] == OPEN implies {
        &&& exists|b: int| 0 <= b < next_events.len() && is_begin(#[trigger] next_events[b], k)
        &&& forall|f: int| 0 <= f < next_events.len() ==> !is_finish(#[trigger] next_events[f], k)
    } by {
        assert(k != reader);
        assert(before[k] == OPEN);
        let b = choose|b: int| 0 <= b < events.len() && is_begin(#[trigger] events[b], k);
        assert(next_events[b] == events[b]);
        assert forall|f: int| 0 <= f < next_events.len() implies !is_finish(#[trigger] next_events[f], k) by {
            if f < i { assert(next_events[f] == events[f]); }
        }
    }
    assert forall|k: int| 0 <= k < n && #[trigger] st[k] == DONE && !ready[k]
        implies exists|f: int| 0 <= f < next_events.len() && is_finish(#[trigger] next_events[f], k) by {
        if k == reader {
            assert(is_finish(next_events[i], k));
        } else {
            assert(before[k] == DONE);
            let f = choose|f: int| 0 <= f < events.len() && is_finish(#[trigger] events[f], k);
            assert(next_events[f] == events[f]);
        }
    }
    assert forall|k: int| 0 <= k < n && #[trigger] ready[k] implies st[k] != OPEN by {
        assert(k != reader);
    }
    assert forall|x: int| 0 <= x < out.len() implies {
        let pair = #[trigger] out[x];
        (pair.1 as int) < n && st[pair.1 as int] == DONE && !ready[pair.1 as int]
    } by {
        if x < reported.len() {
            assert(out[x] == reported[x]);
            assert(before[reported[x].1 as int] == DONE);
        }
    }
}

/// Every slot with inputs finished in the search, reading its inputs.
pub open spec fn searched_all(events: Seq<Event>, es: Seq<(usize, usize)>, n: int) -> bool {
    &&& forall|v: int| 0 <= v < n && (#[trigger] inputs_of(es, n)(v)).len() > 0
        ==> exists|f: int| 0 <= f < events.len() && is_finish(events[f], v)
    &&& forall|f: int| 0 <= f < events.len() && (#[trigger] events[f]) is Finish
        ==> events[f]->reads == inputs_of(es, n)(events[f].target())
}

pub use crate::capture_order::{has_parent, reach_order};

/// Every slot of the order is done when the search stops.
proof fn order_entry_done(st: Seq<u8>, ready: Seq<bool>, n: int, g: Edges, events: Seq<Event>, out: Seq<(usize, usize)>,
    roots: Seq<usize>, es: Seq<(usize, usize)>, order: Seq<usize>, i: int)
    requires
        transcript_ok(st, ready, n, g, events, out), values_ok(st), st.len() == n, ready.len() == n, 0 <= n <= usize::MAX,
        forall|k: int| 0 <= k < n ==> #[trigger] st[k] != OPEN,
        forall|j: int| 0 <= j < roots.len() ==> st[#[trigger] roots[j] as int] != UNSEEN,
        reach_order(order, roots, ready, es, n), g == inputs_of(es, n),
        0 <= i < order.len(),
    ensures st[order[i] as int] == DONE,
    decreases i,
{
    let v = order[i] as int;
    assert(0 <= v < n);
    if i < roots.len() {
        assert(order[i] == roots[i]);
        assert(st[v] != UNSEEN && st[v] != OPEN && st[v] <= DONE);
    } else {
        assert(has_parent(order, ready, es, i));
        let j = choose|j: int| 0 <= j < i && !ready[order[j] as int] && es.contains((order[i], order[j]));
        order_entry_done(st, ready, n, g, events, out, roots, es, order, j);
        let u = order[j] as int;
        assert(0 <= u < n);
        reveal(transcript_ok);
        let f = choose|f: int| 0 <= f < events.len() && is_finish(#[trigger] events[f], u);
        assert(events[f]->reads == g(u));
        let k = choose|k: int| 0 <= k < es.len() && es[k] == (order[i], order[j]);
        let sw = swap(es);
        assert(sw[k] == (order[j], order[i]));
        row_contains(sw, u, order[i]);
        let row_u = row(sw, u);
        let w = choose|w: int| 0 <= w < row_u.len() && row_u[w] == order[i];
        assert(g(u) == ints(row_u));
        assert(events[f]->reads[w] == v);
        assert(st[v] != UNSEEN);
        assert(st[v] != OPEN && st[v] <= DONE);
    }
}

/// The search stops with every slot that has inputs finished.
proof fn order_done(st: Seq<u8>, offsets: Seq<usize>, inputs: Seq<usize>, ready: Seq<bool>, n: int, g: Edges,
    model: Search, events: Seq<Event>, out: Seq<(usize, usize)>, provisional: spec_fn(int) -> Seq<crate::units::Word>,
    roots: Seq<usize>, es: Seq<(usize, usize)>, order: Seq<usize>)
    requires
        searching(st, Seq::empty(), offsets, inputs, ready, n, g,
            dfs::requests(ints(roots.subrange(roots.len() as int, roots.len() as int))), model, events, out, provisional),
        forall|j: int| 0 <= j < roots.len() ==> st[#[trigger] roots[j] as int] != UNSEEN,
        reach_order(order, roots, ready, es, n), g == inputs_of(es, n),
    ensures searched_all(events, es, n),
{
    reveal(open_listed);
    assert forall|k: int| 0 <= k < n implies #[trigger] st[k] != OPEN by {}
    reveal(transcript_ok);
    assert forall|v: int| 0 <= v < n && (#[trigger] inputs_of(es, n)(v)).len() > 0
        implies exists|f: int| 0 <= f < events.len() && is_finish(events[f], v) by {
        // A slot with inputs is the reader of an edge.
        let sw = swap(es);
        let r = row(sw, v);
        assert(r.len() > 0);
        assert(r.contains(r[0]));
        row_contains(sw, v, r[0]);
        let k = choose|k: int| 0 <= k < sw.len() && sw[k] == (v as usize, r[0]);
        assert(es[k].1 as int == v);
        assert(order.contains(es[k].1));
        let i = choose|i: int| 0 <= i < order.len() && order[i] == v as usize;
        order_entry_done(st, ready, n, g, events, out, roots, es, order, i);
        assert(st[v] == DONE && !ready[v]);
    }
}

/// The position of `v`'s finish in the search, or -1 if it never finished.
pub open spec fn finish_rank(events: Seq<Event>, v: int) -> int {
    if exists|f: int| 0 <= f < events.len() && is_finish(events[f], v) {
        choose|f: int| 0 <= f < events.len() && is_finish(events[f], v)
    } else {
        -1
    }
}

proof fn row_contains(es: Seq<(usize, usize)>, p: int, x: usize)
    requires 0 <= p <= usize::MAX,
    ensures row(es, p).contains(x) <==> exists|i: int| 0 <= i < es.len() && es[i] == (p as usize, x),
    decreases es.len(),
{
    if es.len() > 0 {
        let init = es.drop_last();
        row_contains(init, p, x);
        let r = row(es, p);
        let ri = row(init, p);
        if exists|i: int| 0 <= i < es.len() && es[i] == (p as usize, x) {
            let i = choose|i: int| 0 <= i < es.len() && es[i] == (p as usize, x);
            if i < init.len() {
                assert(init[i] == es[i]);
                let w = choose|w: int| 0 <= w < ri.len() && ri[w] == x;
                assert(r[w] == ri[w]);
            } else {
                assert(es.last() == es[i]);
                assert(r[ri.len() as int] == x);
            }
        }
        if r.contains(x) {
            let w = choose|w: int| 0 <= w < r.len() && r[w] == x;
            if w < ri.len() {
                assert(ri[w] == x);
                let i = choose|i: int| 0 <= i < init.len() && init[i] == (p as usize, x);
                assert(es[i] == init[i]);
            } else {
                assert(es.last().0 as int == p && es.last().1 == x);
                assert(es[es.len() - 1] == es.last());
            }
        }
    }
}

proof fn kept_sub(es: Seq<(usize, usize)>, cut: Seq<(usize, usize)>, i: int)
    requires 0 <= i < kept(es, cut).len(),
    ensures es.contains(kept(es, cut)[i]), !cut.contains(kept(es, cut)[i]),
    decreases es.len(),
{
    let init = kept(es.drop_last(), cut);
    if i < init.len() {
        kept_sub(es.drop_last(), cut, i);
        assert(kept(es, cut)[i] == init[i]);
        let k = choose|k: int| 0 <= k < es.drop_last().len() && es.drop_last()[k] == init[i];
        assert(es[k] == es.drop_last()[k]);
    } else {
        assert(kept(es, cut)[i] == es.last());
        assert(es[es.len() - 1] == es.last());
    }
}

/// A finish is unique in a well-formed transcript.
proof fn finish_unique(events: Seq<Event>, provisional: spec_fn(int) -> Seq<crate::units::Word>, cut: spec_fn(int, int) -> bool,
    v: int, f: int, g: int)
    requires well_formed(events, provisional, cut), 0 <= f < events.len(), 0 <= g < events.len(),
        is_finish(events[f], v), is_finish(events[g], v),
    ensures f == g,
{
    if f < g { assert(events[f] is Begin); } else if g < f { assert(events[g] is Begin); }
}

/// Without its back edges, the captured graph rises in the search's finish
/// order: every kept edge's producer finishes before its reader, or never
/// begins.
pub proof fn cut_graph_ranked(events: Seq<Event>, provisional: spec_fn(int) -> Seq<crate::units::Word>, out: Seq<(usize, usize)>,
    es: Seq<(usize, usize)>, n: int, cut: Seq<(usize, usize)>)
    requires
        well_formed(events, provisional, cut_by(out)), searched_all(events, es, n), edges_below(es, n), 0 <= n <= usize::MAX,
        forall|pair: (usize, usize)| #[trigger] cut.contains(pair) <==> out.contains(pair),
    ensures
        forall|i: int| 0 <= i < kept(es, cut).len()
            ==> finish_rank(events, (#[trigger] kept(es, cut)[i]).0 as int) < finish_rank(events, kept(es, cut)[i].1 as int),
{
    assert forall|i: int| 0 <= i < kept(es, cut).len() implies
        finish_rank(events, (#[trigger] kept(es, cut)[i]).0 as int) < finish_rank(events, kept(es, cut)[i].1 as int) by {
        let e = kept(es, cut)[i];
        kept_sub(es, cut, i);
        let k = choose|k: int| 0 <= k < es.len() && es[k] == e;
        let p = e.0 as int;
        let r = e.1 as int;
        assert(p < n && r < n);
        let sw = swap(es);
        assert(sw[k] == (e.1, e.0));
        row_contains(sw, r, e.0);
        let row_r = row(sw, r);
        assert(row_r.contains(e.0));
        let w = choose|w: int| 0 <= w < row_r.len() && row_r[w] == e.0;
        let reads = inputs_of(es, n)(r);
        assert(reads == ints(row_r));
        assert(reads[w] == p);
        assert(reads.len() > 0);
        let fr = finish_rank(events, r);
        assert(0 <= fr < events.len() && is_finish(events[fr], r));
        assert(events[fr]->reads == reads);
        assert(!out.contains(e));
        assert(!cut_by(out)(r, p));
        let input = events[fr]->reads[w];
        assert(input == p);
        if exists|f: int| 0 <= f < fr && is_finish(#[trigger] events[f], p) {
            let f0 = choose|f: int| 0 <= f < fr && is_finish(#[trigger] events[f], p);
            let fp = finish_rank(events, p);
            assert(0 <= fp < events.len() && is_finish(events[fp], p));
            finish_unique(events, provisional, cut_by(out), p, f0, fp);
        } else {
            assert(forall|x: int| 0 <= x < events.len() ==> (#[trigger] events[x]).target() != p);
            assert(!(exists|f: int| 0 <= f < events.len() && is_finish(events[f], p)));
        }
    }
}

proof fn rises(g: Seq<Seq<usize>>, rank: spec_fn(int) -> int, path: Seq<int>, k: int)
    requires
        forall|a: int, b: int| #[trigger] crate::pearce_kelly::edge(g, a, b) ==> rank(a) < rank(b),
        forall|i: int| 0 <= i < path.len() - 1 ==> crate::pearce_kelly::edge(g, #[trigger] path[i], path[i + 1]),
        0 <= k < path.len(),
    ensures rank(path[k]) >= rank(path[0]) + k,
    decreases k,
{
    if k > 0 {
        rises(g, rank, path, k - 1);
        assert(crate::pearce_kelly::edge(g, path[k - 1], path[k]));
    }
}

/// A graph whose edges all rise in some rank has no closed walk.
pub proof fn ranked_acyclic(g: Seq<Seq<usize>>, rank: spec_fn(int) -> int)
    requires forall|a: int, b: int| #[trigger] crate::pearce_kelly::edge(g, a, b) ==> rank(a) < rank(b),
    ensures !crate::batch_order::has_cycle(g),
{
    if crate::batch_order::has_cycle(g) {
        let path = choose|path: Seq<int>| path.len() >= 2 && #[trigger] crate::pearce_kelly::is_path(g, path, path[0], path[0]);
        rises(g, rank, path, path.len() - 1);
        assert(path[path.len() - 1] == path[0]);
    }
}

/// With every root taken and the stack empty, the model's search is over.
proof fn search_done(first: Search, model: Search, g: Edges, provisional: spec_fn(int) -> Seq<crate::units::Word>, n: int,
    events: Seq<Event>, total: nat, fuel: nat, st: Seq<u8>, offsets: Seq<usize>, inputs: Seq<usize>,
    ready: Seq<bool>, roots: Seq<usize>, out: Seq<(usize, usize)>, es: Seq<(usize, usize)>)
    requires
        driving(first, model, g, provisional, n, events, total, fuel),
        searching(st, Seq::empty(), offsets, inputs, ready, n, g,
            dfs::requests(ints(roots.subrange(roots.len() as int, roots.len() as int))), model, events, out, provisional),
        first == start(roots, ready), total == gas(roots, ready, es, n), g == inputs_of(es, n),
    ensures ({
        let (all, done) = transcript(roots, ready, es, n, provisional);
        &&& done
        &&& all == events
        &&& well_formed(all, provisional, cut_by(out))
    }),
{
    reveal(formed);
    assert(model.todo.len() == 0);
    assert(events + Seq::<Event>::empty() =~= events);
}
}

#[cfg(verus_keep_ghost)]
verus! {
/// `rows` groups `pairs` by reader over `n` slots.
pub open spec fn grouped(rows: ByReader, pairs: Seq<(usize, usize)>, n: int) -> bool {
    &&& rows_hold(rows.offsets@, rows.producers@, inputs_of(pairs, n), n)
    &&& rows.offsets@.len() == n + 1
}

/// The order of back edges: by reader, then producer.
pub open spec fn pair_lt(a: (usize, usize), b: (usize, usize)) -> bool {
    a.1 < b.1 || (a.1 == b.1 && a.0 < b.0)
}

/// Back edges sorted by reader, then producer.
pub open spec fn by_reader(cut: Seq<(usize, usize)>) -> bool {
    forall|i: int, j: int| 0 <= i < j < cut.len() ==> !pair_lt(#[trigger] cut[j], #[trigger] cut[i])
}

/// `cut[start..end]` holds exactly the pairs of `reader`.
pub open spec fn is_run(cut: Seq<(usize, usize)>, reader: int, start: int, end: int) -> bool {
    &&& 0 <= start <= end <= cut.len()
    &&& forall|i: int| 0 <= i < start ==> (#[trigger] cut[i]).1 < reader
    &&& forall|i: int| start <= i < end ==> (#[trigger] cut[i]).1 == reader
    &&& forall|i: int| end <= i < cut.len() ==> (#[trigger] cut[i]).1 > reader
}

/// Whether `k` is the producer of one of `cut[from..to]`.
pub open spec fn produces(cut: Seq<(usize, usize)>, from: int, to: int, k: int) -> bool {
    exists|i: int| from <= i < to && cut[i].0 as int == k
}

/// The pairs of `es` that `cut` does not hold, in order.
pub open spec fn kept(es: Seq<(usize, usize)>, cut: Seq<(usize, usize)>) -> Seq<(usize, usize)>
    decreases es.len(),
{
    if es.len() == 0 {
        es
    } else {
        let init = kept(es.drop_last(), cut);
        if cut.contains(es.last()) { init } else { init.push(es.last()) }
    }
}

/// The slot values a back edge's reader sees: the producer of each of its
/// back edges holds its provisional value.
pub open spec fn cut_view(values: Seq<Num>, cut: Seq<(usize, usize)>, reader: int, provisional: spec_fn(int) -> Num) -> Seq<Num> {
    Seq::new(values.len(), |k: int| if cut_by(cut)(reader, k) { provisional(k) } else { values[k] })
}

/// The slot values after the reader finished: the producers of its back
/// edges other than itself hold their values from before it started.
pub open spec fn restored(after: Seq<Num>, original: Seq<Num>, cut: Seq<(usize, usize)>, reader: int) -> Seq<Num> {
    Seq::new(after.len(), |k: int| if k != reader && cut_by(cut)(reader, k) { original[k] } else { after[k] })
}

/// `saved[j]` holds the value from before of the producer of `cut[from + j]`
/// wherever that pair is the producer's first in the run.
pub open spec fn saved_firsts(saved: Seq<Num>, cut: Seq<(usize, usize)>, from: int, to: int, original: Seq<Num>) -> bool {
    &&& saved.len() == to - from
    &&& forall|j: int| 0 <= j < saved.len() && !produces(cut, from, from + j, cut[from + j].0 as int)
        ==> #[trigger] saved[j] == original[cut[from + j].0 as int]
}

/// Slot values the cut reads go through.
pub trait SlotValues {
    spec fn values(&self) -> Seq<Num>;

    spec fn provisionals(&self) -> spec_fn(int) -> Num;

    fn value(&self, slot: usize) -> (value: Num)
        requires slot < self.values().len(),
        ensures value == self.values()[slot as int];

    fn set_value(&mut self, slot: usize, value: Num)
        requires slot < old(self).values().len(),
        ensures
            final(self).values() == old(self).values().update(slot as int, value),
            final(self).provisionals() == old(self).provisionals();

    fn provisional(&self, slot: usize) -> (value: Num)
        ensures value == (self.provisionals())(slot as int);
}

impl crate::batch_order::SortKey for Pair {
    open spec fn lt(self, other: Self) -> bool {
        pair_lt((self.0, self.1), (other.0, other.1))
    }

    fn less(self, other: Self) -> (result: bool) {
        self.1 < other.1 || (self.1 == other.1 && self.0 < other.0)
    }

    proof fn strict_total(a: Self, b: Self, c: Self) {}
}

/// Pairs as tuples.
pub open spec fn tuples(ps: Seq<Pair>) -> Seq<(usize, usize)> {
    Seq::new(ps.len(), |i: int| (ps[i].0, ps[i].1))
}

fn ghost_usize(value: usize) -> (out: Ghost<usize>)
    ensures out@ == value,
{
    Ghost(value)
}

proof fn reader_mono(cut: Seq<(usize, usize)>, i: int, j: int)
    requires by_reader(cut), 0 <= i <= j < cut.len(),
    ensures cut[i].1 <= cut[j].1,
{
    if i < j {
        assert(!pair_lt(cut[j], cut[i]));
    }
}

/// A run holds the pairs of its reader.
proof fn run_contains(cut: Seq<(usize, usize)>, reader: int, start: int, end: int, k: int)
    requires is_run(cut, reader, start, end), 0 <= k <= usize::MAX, 0 <= reader <= usize::MAX,
    ensures produces(cut, start, end, k) <==> cut_by(cut)(reader, k),
{
    if produces(cut, start, end, k) {
        let i = choose|i: int| start <= i < end && cut[i].0 as int == k;
        assert(cut[i] == (k as usize, reader as usize));
    }
    if cut_by(cut)(reader, k) {
        let i = choose|i: int| 0 <= i < cut.len() && cut[i] == (k as usize, reader as usize);
        assert(start <= i < end);
    }
}

/// Restoring `cut[at..end]`: each producer there other than the reader holds
/// the value saved for its first position at or after `at`, and every other
/// slot holds its value `after` the reader finished.
pub open spec fn restoring(now: Seq<Num>, after: Seq<Num>, saved: Seq<Num>, cut: Seq<(usize, usize)>, reader: int,
    start: int, at: int, end: int) -> bool
{
    &&& now.len() == after.len()
    &&& forall|k: int| #![trigger produces(cut, at, end, k)] 0 <= k < after.len() && k != reader && produces(cut, at, end, k) ==>
        exists|i: int| at <= i < end && cut[i].0 as int == k && !produces(cut, at, i, k) && now[k] == saved[i - start]
    &&& forall|k: int| #![trigger now[k]] 0 <= k < after.len() && !(k != reader && produces(cut, at, end, k)) ==>
        now[k] == after[k]
}

proof fn restore_begin(after: Seq<Num>, saved: Seq<Num>, cut: Seq<(usize, usize)>, reader: int, start: int, end: int)
    ensures restoring(after, after, saved, cut, reader, start, end, end),
{}

proof fn restore_step(before: Seq<Num>, now: Seq<Num>, after: Seq<Num>, saved: Seq<Num>, cut: Seq<(usize, usize)>,
    reader: int, start: int, at: int, end: int)
    requires
        restoring(before, after, saved, cut, reader, start, at + 1, end), 0 <= start <= at < end <= cut.len(),
        saved.len() == end - start, (cut[at].0 as int) < after.len(),
        now == if cut[at].0 as int != reader { before.update(cut[at].0 as int, saved[at - start]) } else { before },
    ensures restoring(now, after, saved, cut, reader, start, at, end),
{
    let p = cut[at].0 as int;
    assert forall|k: int| 0 <= k < after.len() && k != p implies
        produces(cut, at, end, k) == produces(cut, at + 1, end, k) by {
        if produces(cut, at, end, k) {
            let i = choose|i: int| at <= i < end && cut[i].0 as int == k;
            assert(i != at);
        }
    }
    assert forall|k: int| #![trigger produces(cut, at, end, k)] 0 <= k < after.len() && k != reader && produces(cut, at, end, k) implies
        exists|i: int| at <= i < end && cut[i].0 as int == k && !produces(cut, at, i, k) && now[k] == saved[i - start] by {
        if k == p {
            assert(cut[at].0 as int == k);
            assert(!produces(cut, at, at, k));
            assert(now[k] == saved[at - start]);
        } else {
            assert(produces(cut, at + 1, end, k));
            assert(before[k] == before[k]);
            let i = choose|i: int| at + 1 <= i < end && cut[i].0 as int == k && !produces(cut, at + 1, i, k)
                && before[k] == saved[i - start];
            assert(!produces(cut, at, i, k)) by {
                if produces(cut, at, i, k) {
                    let i2 = choose|i2: int| at <= i2 < i && cut[i2].0 as int == k;
                    if i2 == at { assert(cut[at].0 as int == p); } else { assert(produces(cut, at + 1, i, k)); }
                }
            }
            assert(now[k] == before[k]);
        }
    }
    assert forall|k: int| #![trigger now[k]] 0 <= k < after.len() && !(k != reader && produces(cut, at, end, k)) implies
        now[k] == after[k] by {
        if k == p {
            assert(cut[at].0 as int == k);
            assert(produces(cut, at, end, k));
            assert(k == reader);
            assert(now == before);
            assert(!(k != reader && produces(cut, at + 1, end, k)));
            assert(before[k] == after[k]);
        } else {
            assert(before[k] == after[k]);
        }
    }
    assert(now.len() == after.len());
}

proof fn restore_done(now: Seq<Num>, after: Seq<Num>, original: Seq<Num>, saved: Seq<Num>, cut: Seq<(usize, usize)>,
    reader: int, start: int, end: int)
    requires
        restoring(now, after, saved, cut, reader, start, start, end), is_run(cut, reader, start, end),
        0 <= reader <= usize::MAX, after.len() <= usize::MAX + 1,
        saved_firsts(saved, cut, start, end, original),
    ensures now == restored(after, original, cut, reader),
{
    assert forall|k: int| 0 <= k < after.len() implies #[trigger] now[k] == restored(after, original, cut, reader)[k] by {
        run_contains(cut, reader, start, end, k);
        if k != reader && produces(cut, start, end, k) {
            let i = choose|i: int| start <= i < end && cut[i].0 as int == k && !produces(cut, start, i, k)
                && now[k] == saved[i - start];
            assert(start + (i - start) == i);
            assert(saved[i - start] == original[cut[start + (i - start)].0 as int]);
        }
    }
    assert(now =~= restored(after, original, cut, reader));
}

proof fn kept_step(es: Seq<(usize, usize)>, cut: Seq<(usize, usize)>, read: int)
    requires 0 <= read < es.len(),
    ensures kept(es.subrange(0, read + 1), cut)
        == if cut.contains(es[read]) { kept(es.subrange(0, read), cut) } else { kept(es.subrange(0, read), cut).push(es[read]) },
{
    assert(es.subrange(0, read + 1).drop_last() =~= es.subrange(0, read));
}
}

/// Group `pairs` by reader over `vertices` slots: the verified counting sort
/// over the pairs with producer and reader exchanged.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires vertices < usize::MAX, edges_below(pairs@, vertices as int),
    ensures result is Ok ==> grouped(*final(rows), pairs@, vertices as int),
))]
fn group_by_reader(rows: &mut ByReader, vertices: usize, pairs: &[(usize, usize)]) -> Result<(), CutError> {
    rows.swapped.clear();
    if rows.swapped.try_reserve_exact(pairs.len()).is_err() {
        return Err(CutError::Capacity);
    }
    let mut index = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant index <= pairs@.len(), rows.swapped@ == swap(pairs@.subrange(0, index as int)),
        decreases pairs@.len() - index,
    ))]
    while index < pairs.len() {
        let (producer, reader) = pairs[index];
        rows.swapped.push((reader, producer));
        #[cfg(verus_keep_ghost)]
        proof! { assert(rows.swapped@ =~= swap(pairs@.subrange(0, index + 1))); }
        index += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost es = pairs@; let ghost sw = swap(es); let ghost n = vertices as int; }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(pairs@.subrange(0, pairs@.len() as int) =~= pairs@);
        assert(producers_below(sw, n));
        assert(edges_below(sw, n));
    }
    if count_rows(&mut rows.offsets, vertices, &rows.swapped).is_err() {
        return Err(CutError::Capacity);
    }
    prefix_sums(&mut rows.offsets, vertices, &rows.swapped);
    if refill(&mut rows.producers, rows.swapped.len(), 0).is_err() {
        return Err(CutError::Capacity);
    }
    scatter(&mut rows.offsets, &mut rows.producers, vertices, &rows.swapped);
    #[cfg(verus_keep_ghost)]
    proof! { rows_from_scatter(rows.offsets@, rows.producers@, es, n); }
    Ok(())
}

/// Sort back edges by reader, then producer, through `scratch`. The sorted
/// list holds the same pairs, so it cuts the same reads.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        final(cut)@.len() == old(cut)@.len(),
        result is Ok ==> by_reader(final(cut)@),
        result is Ok ==> forall|pair: (usize, usize)| #[trigger] final(cut)@.contains(pair) <==> old(cut)@.contains(pair),
))]
#[inline(never)]
pub(crate) fn sort_by_reader(cut: &mut Vec<(usize, usize)>, scratch: &mut Vec<Pair>) -> Result<(), CutError> {
    let len = cut.len();
    scratch.clear();
    if scratch.try_reserve_exact(len).is_err() {
        return Err(CutError::Capacity);
    }
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost original = cut@; }
    #[cfg(verus_keep_ghost)]
    proof! { assert(tuples(scratch@) =~= original.subrange(0, 0)); }
    let mut index = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant index <= len, len == original.len(), cut@ == original, scratch@.len() == index,
            tuples(scratch@) == original.subrange(0, index as int),
        decreases len - index,
    ))]
    while index < len {
        let (producer, reader) = cut[index];
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost prior = scratch@; }
        scratch.push(Pair(producer, reader));
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(original[index as int] == (producer, reader));
            assert forall|i: int| 0 <= i < index + 1 implies #[trigger] tuples(scratch@)[i] == original.subrange(0, index + 1)[i] by {
                if i < index {
                    assert(scratch@[i] == prior[i]);
                    assert(tuples(prior)[i] == original.subrange(0, index as int)[i]);
                }
            }
            assert(tuples(scratch@) =~= original.subrange(0, index + 1));
        }
        index += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost unsorted = scratch@; }
    #[cfg(verus_keep_ghost)]
    proof! { assert(tuples(unsorted) =~= original); }
    crate::batch_order::heap_sort(scratch, 0, len);
    let mut index = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant index <= len, len == original.len(), scratch@.len() == len, cut@.len() == len,
            forall|i: int| 0 <= i < index ==> #[trigger] cut@[i] == (scratch@[i].0, scratch@[i].1),
        decreases len - index,
    ))]
    while index < len {
        let pair = scratch[index];
        cut[index] = (pair.0, pair.1);
        index += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        let sorted = scratch@;
        assert(cut@ =~= tuples(sorted));
        assert forall|i: int, j: int| 0 <= i < j < cut@.len() implies !pair_lt(#[trigger] cut@[j], #[trigger] cut@[i]) by {
            assert(!<Pair as crate::batch_order::SortKey>::lt(sorted[j], sorted[i]));
        }
        let (f, g) = choose|f: Seq<int>, g: Seq<int>| crate::batch_order::permutes(sorted, unsorted, 0, len as int, f, g);
        assert forall|pair: (usize, usize)| #[trigger] cut@.contains(pair) <==> original.contains(pair) by {
            if cut@.contains(pair) {
                let i = choose|i: int| 0 <= i < cut@.len() && cut@[i] == pair;
                assert(unsorted[f[i]] == sorted[i]);
                assert(original[f[i]] == tuples(unsorted)[f[i]]);
            }
            if original.contains(pair) {
                let j = choose|j: int| 0 <= j < original.len() && original[j] == pair;
                assert(f[g[j]] == j);
                assert(sorted[g[j]] == unsorted[j]);
                assert(original[j] == tuples(unsorted)[j]);
                assert(cut@[g[j]] == pair);
            }
        }
    }
    Ok(())
}

/// The first position whose reader is `reader` or above (`above` false), or
/// above `reader` (`above` true).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(at =>
    requires by_reader(cut@),
    ensures
        at <= cut@.len(),
        forall|i: int| 0 <= i < at ==> if above { (#[trigger] cut@[i]).1 <= reader } else { cut@[i].1 < reader },
        forall|i: int| at <= i < cut@.len() ==> if above { (#[trigger] cut@[i]).1 > reader } else { cut@[i].1 >= reader },
))]
#[inline]
fn first_reader(cut: &[(usize, usize)], reader: usize, above: bool) -> usize {
    let mut low = 0;
    let mut high = cut.len();
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            by_reader(cut@), low <= high <= cut@.len(),
            forall|i: int| 0 <= i < low ==> if above { (#[trigger] cut@[i]).1 <= reader } else { cut@[i].1 < reader },
            forall|i: int| high <= i < cut@.len() ==> if above { (#[trigger] cut@[i]).1 > reader } else { cut@[i].1 >= reader },
        decreases high - low,
    ))]
    while low < high {
        let middle = low + (high - low) / 2;
        let at = cut[middle].1;
        let before = if above { at <= reader } else { at < reader };
        if before {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|i: int| 0 <= i < middle + 1 implies if above { (#[trigger] cut@[i]).1 <= reader } else { cut@[i].1 < reader } by {
                    reader_mono(cut@, i, middle as int);
                }
            }
            low = middle + 1;
        } else {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|i: int| middle <= i < cut@.len() implies if above { (#[trigger] cut@[i]).1 > reader } else { cut@[i].1 >= reader } by {
                    reader_mono(cut@, middle as int, i);
                }
            }
            high = middle;
        }
    }
    low
}

/// The positions of `reader`'s back edges.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(run =>
    requires by_reader(cut@),
    ensures is_run(cut@, reader as int, run.0 as int, run.1 as int),
))]
#[inline]
pub(crate) fn reader_range(cut: &[(usize, usize)], reader: usize) -> (usize, usize) {
    // Most slots read no back edge: answer readers outside the cut's span
    // without a search.
    let len = cut.len();
    if len == 0 || reader < cut[0].1 {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|i: int| 0 <= i < len implies (#[trigger] cut@[i]).1 > reader by { reader_mono(cut@, 0, i); }
        }
        return (0, 0);
    }
    if cut[len - 1].1 < reader {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|i: int| 0 <= i < len implies (#[trigger] cut@[i]).1 < reader by { reader_mono(cut@, i, len - 1); }
        }
        return (len, len);
    }
    let start = first_reader(cut, reader, false);
    let end = first_reader(cut, reader, true);
    #[cfg(verus_keep_ghost)]
    proof! {
        if end < start { assert(cut@[end as int].1 < reader); }
    }
    (start, end)
}

/// Whether `cut[start..end]`, the run of `reader`, holds `(producer, reader)`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(found =>
    requires is_run(cut@, reader@ as int, start as int, end as int),
    ensures found == cut@.contains((producer, reader@)),
))]
#[inline]
fn in_run(cut: &[(usize, usize)], start: usize, end: usize, producer: usize, #[cfg(verus_keep_ghost)] reader: Ghost<usize>) -> bool {
    let mut at = start;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            is_run(cut@, reader@ as int, start as int, end as int), start <= at <= end,
            !produces(cut@, start as int, at as int, producer as int),
        decreases end - at,
    ))]
    while at < end {
        if cut[at].0 == producer {
            #[cfg(verus_keep_ghost)]
            proof! { assert(cut@[at as int] == (producer, reader@)); }
            return true;
        }
        at += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { run_contains(cut@, reader@ as int, start as int, end as int, producer as int); }
    false
}

/// Drop from `edges` every pair that `cut` holds, keeping the rest in order.
/// A reader's edges are usually adjacent, so its run is found once for them.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires by_reader(cut@),
    ensures final(edges)@ == kept(old(edges)@, cut@),
))]
#[inline(never)]
pub(crate) fn remove_cut(edges: &mut Vec<(usize, usize)>, cut: &[(usize, usize)]) {
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost original = edges@; }
    #[cfg(verus_keep_ghost)]
    proof! { assert(original.subrange(0, 0) =~= Seq::<(usize, usize)>::empty()); }
    let mut read = 0;
    let mut write = 0;
    let mut run_reader = 0;
    let mut run = (0, 0);
    let mut have_run = false;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            by_reader(cut@), write <= read <= original.len(), edges@.len() == original.len(),
            edges@.subrange(0, write as int) == kept(original.subrange(0, read as int), cut@),
            forall|i: int| read <= i < original.len() ==> #[trigger] edges@[i] == original[i],
            have_run ==> is_run(cut@, run_reader as int, run.0 as int, run.1 as int),
        decreases original.len() - read,
    ))]
    while read < edges.len() {
        let pair = edges[read];
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = edges@; }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(pair == original[read as int]);
            kept_step(original, cut@, read as int);
        }
        if !have_run || run_reader != pair.1 {
            run = reader_range(cut, pair.1);
            run_reader = pair.1;
            have_run = true;
        }
        #[cfg(verus_keep_ghost)]
        proof! { assert(pair == (pair.0, run_reader)); }
        if !in_run(cut, run.0, run.1, pair.0, #[cfg(verus_keep_ghost)] ghost_usize(run_reader)) {
            edges[write] = pair;
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(edges@.subrange(0, write + 1) =~= before.subrange(0, write as int).push(pair));
            }
            write += 1;
        }
        read += 1;
    }
    edges.truncate(write);
    #[cfg(verus_keep_ghost)]
    proof! { assert(original.subrange(0, original.len() as int) =~= original); }
}

/// Give each back edge of `reader`, at `cut[start..end]`, its producer's
/// provisional value, saving the values from before in `saved`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires
        is_run(cut@, reader@ as int, start as int, end as int),
        old(values).values().len() <= usize::MAX,
        forall|i: int| 0 <= i < cut@.len() ==> ((#[trigger] cut@[i]).0 as int) < old(values).values().len(),
    ensures
        final(values).values() == cut_view(old(values).values(), cut@, reader@ as int, old(values).provisionals()),
        final(values).provisionals() == old(values).provisionals(),
        saved_firsts(final(saved)@, cut@, start as int, end as int, old(values).values()),
))]
pub(crate) fn inject<S: SlotValues>(
    values: &mut S,
    cut: &[(usize, usize)],
    start: usize,
    end: usize,
    saved: &mut Vec<Num>,
    #[cfg(verus_keep_ghost)] reader: Ghost<usize>,
) {
    saved.clear();
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost original = values.values();
        let ghost provisional = values.provisionals();
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(values.values() =~= Seq::new(original.len(), |k: int| if produces(cut@, start as int, start as int, k) { provisional(k) } else { original[k] }));
    }
    let mut at = start;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            is_run(cut@, reader@ as int, start as int, end as int), start <= at <= end,
            original.len() <= usize::MAX,
            forall|i: int| 0 <= i < cut@.len() ==> ((#[trigger] cut@[i]).0 as int) < original.len(),
            values.provisionals() == provisional,
            values.values() == Seq::new(original.len(), |k: int| if produces(cut@, start as int, at as int, k) { provisional(k) } else { original[k] }),
            saved_firsts(saved@, cut@, start as int, at as int, original),
        decreases end - at,
    ))]
    while at < end {
        let producer = cut[at].0;
        let value = values.value(producer);
        saved.push(value);
        let fresh = values.provisional(producer);
        values.set_value(producer, fresh);
        #[cfg(verus_keep_ghost)]
        proof! {
            let next = Seq::new(original.len(), |k: int| if produces(cut@, start as int, at + 1, k) { provisional(k) } else { original[k] });
            assert forall|k: int| 0 <= k < original.len() implies produces(cut@, start as int, at + 1, k)
                == (produces(cut@, start as int, at as int, k) || k == producer as int) by {
                if produces(cut@, start as int, at + 1, k) && !produces(cut@, start as int, at as int, k) {
                    let i = choose|i: int| start <= i < at + 1 && cut@[i].0 as int == k;
                    assert(i == at);
                }
                if k == producer as int { assert(cut@[at as int].0 as int == k); }
            }
            assert(values.values() =~= next);
            assert forall|j: int| 0 <= j < saved@.len() && !produces(cut@, start as int, start + j, cut@[start + j].0 as int)
                implies #[trigger] saved@[j] == original[cut@[start + j].0 as int] by {
                if j < at - start {} else { assert(j == at - start); }
            }
        }
        at += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|k: int| 0 <= k < original.len() implies
            #[trigger] values.values()[k] == cut_view(original, cut@, reader@ as int, provisional)[k] by {
            run_contains(cut@, reader@ as int, start as int, end as int, k);
        }
        assert(values.values() =~= cut_view(original, cut@, reader@ as int, provisional));
    }
}

/// Put back the values from before `inject` of the producers of `reader`'s
/// back edges, except the reader itself, which keeps the value it computed.
/// Restoring last to first leaves each producer with its first saved value.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires
        is_run(cut@, reader as int, start as int, end as int),
        old(values).values().len() <= usize::MAX,
        forall|i: int| 0 <= i < cut@.len() ==> ((#[trigger] cut@[i]).0 as int) < old(values).values().len(),
        original@.len() == old(values).values().len(),
        saved_firsts(saved@, cut@, start as int, end as int, original@),
    ensures
        final(values).values() == restored(old(values).values(), original@, cut@, reader as int),
        final(values).provisionals() == old(values).provisionals(),
))]
pub(crate) fn restore<S: SlotValues>(
    values: &mut S,
    cut: &[(usize, usize)],
    reader: usize,
    start: usize,
    end: usize,
    saved: &[Num],
    #[cfg(verus_keep_ghost)] original: Ghost<Seq<Num>>,
) {
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost after = values.values();
        let ghost provisional = values.provisionals();
    }
    let mut at = end;
    #[cfg(verus_keep_ghost)]
    proof! { restore_begin(values.values(), saved@, cut@, reader as int, start as int, end as int); }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            is_run(cut@, reader as int, start as int, end as int), start <= at <= end,
            saved@.len() == end - start, after.len() <= usize::MAX,
            forall|i: int| 0 <= i < cut@.len() ==> ((#[trigger] cut@[i]).0 as int) < after.len(),
            values.provisionals() == provisional,
            restoring(values.values(), after, saved@, cut@, reader as int, start as int, at as int, end as int),
        decreases at - start,
    ))]
    while at > start {
        at -= 1;
        let producer = cut[at].0;
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = values.values(); }
        if producer != reader {
            values.set_value(producer, saved[at - start]);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            restore_step(before, values.values(), after, saved@, cut@, reader as int, start as int, at as int, end as int);
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! { restore_done(values.values(), after, original@, saved@, cut@, reader as int, start as int, end as int); }

}

/// Slot values the cut reads go through.
#[cfg(not(verus_keep_ghost))]
pub(crate) trait SlotValues {
    fn value(&self, slot: usize) -> Num;
    fn set_value(&mut self, slot: usize, value: Num);
    fn provisional(&self, slot: usize) -> Num;
}

#[cfg(not(verus_keep_ghost))]
impl crate::batch_order::SortKey for Pair {
    #[inline(always)]
    fn less(self, other: Self) -> bool {
        self.1 < other.1 || (self.1 == other.1 && self.0 < other.0)
    }
}
