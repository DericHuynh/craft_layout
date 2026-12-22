//! Safe publication and adoption of automatic source generations.
//!
//! The imported generic methods mutate the actual loader and graph fields.
//! Their contracts cover all payload types, including the production Arc.
//! For interleavings, replay passes arbitrary values with a one-based origin
//! stamp through those same methods, zero for the initial program. A graph
//! can retain its snapshot while other graphs adopt newer ones.
//!
//! The boundary of this proof is the serialized order of the loader's
//! critical sections, immutable payloads and accurate compatibility and
//! graph-state flags. It does not verify the mutex, parser or host scheduling.
#![allow(unexpected_cfgs, dead_code)]
#![feature(proc_macro_hygiene)]
#![no_std]
extern crate alloc;

#[path = "../src/hot/automatic/epoch.rs"]
mod epoch;

use alloc::vec::Vec;
use vstd::prelude::*;

verus! {

#[derive(Copy, Clone)]
pub enum Event {
    Save,
    Finish { parent: u64, ticket: u64, compatible: bool },
    Poll { graph: u64, depth: u32, flushing: u32, building: bool, running: bool },
}

#[derive(Copy, Clone)]
pub struct Snapshot {
    pub generation: u64,
    pub origin: usize,
}

#[derive(Copy, Clone)]
pub struct State {
    pub latest: u64,
    pub head: Snapshot,
    pub local: Snapshot,
}

pub open spec fn initial() -> Snapshot {
    Snapshot { generation: 0, origin: 0 }
}

pub open spec fn accepts(s: State, e: Event) -> bool {
    match e {
        Event::Finish { parent, ticket, compatible } => {
            &&& compatible
            &&& parent == s.head.generation
            &&& s.head.generation < ticket
            &&& ticket == s.latest
        },
        _ => false,
    }
}

pub open spec fn boundary(e: Event, owner: u64) -> bool {
    match e {
        Event::Poll { graph, depth, flushing, building, running } => {
            graph == owner && depth == 0 && flushing == 0 && !building && !running
        },
        _ => false,
    }
}

/// Exact observational contract. At a safe boundary the local snapshot must
/// equal the complete head, even if the caller skipped earlier notifications.
pub open spec fn step(s: State, e: Event, owner: u64, k: int, r: State) -> bool {
    &&& r.latest as int == if e is Save && s.latest < u64::MAX {
        s.latest as int + 1
    } else { s.latest as int }
    &&& if accepts(s, e) {
        r.head.generation == s.latest && r.head.origin as int == k + 1
    } else { r.head == s.head }
    &&& r.local == if boundary(e, owner) { s.head } else { s.local }
}

pub open spec fn trace(events: Seq<Event>, owner: u64, t: Seq<State>) -> bool {
    &&& t.len() == events.len() + 1
    &&& t[0] == (State { latest: 0, head: initial(), local: initial() })
    &&& forall|k: int| 0 <= k < events.len() ==>
        #[trigger] step(t[k], events[k], owner, k, t[k + 1])
}

/// The loader stores the whole submitted value. Include an origin stamp
/// so even indistinguishable payloads can be traced to the right completion.
pub open spec fn matches_snapshot<T>(
    data: Option<(usize, &T)>, payloads: Seq<T>, snapshot: Snapshot,
) -> bool {
    match data {
        None => snapshot.origin == 0,
        Some((stamp, x)) => {
            &&& stamp == snapshot.origin
            &&& 0 < stamp <= payloads.len()
            &&& *x == payloads[stamp as int - 1]
        },
    }
}

/// Execute the production store and graph install over any sequence of
/// callbacks and arbitrary payloads. Only the witness needs a history and
/// a stamp. The application moves Arc<Table> through the same functions.
pub fn replay<'a, T>(
    events: &Vec<Event>, owner: u64, payloads: &'a Vec<T>,
) -> (out: (Vec<State>, Option<(usize, &'a T)>, Option<(usize, &'a T)>))
    requires payloads.len() == events.len(),
    ensures
        trace(events@, owner, out.0@),
        matches_snapshot(out.1, payloads@, out.0@.last().head),
        matches_snapshot(out.2, payloads@, out.0@.last().local),
{
    let mut store = epoch::Store { latest: 0, head: 0, data: None };
    let mut local = None;
    let first = Snapshot { generation: 0, origin: 0 };
    let mut s = State { latest: 0, head: first, local: first };
    let mut history = Vec::new();
    history.push(s);
    let mut k = 0usize;
    while k < events.len()
        invariant
            k <= events.len(),
            payloads.len() == events.len(),
            history.len() == k + 1,
            history[0] == (State { latest: 0, head: initial(), local: initial() }),
            history[k as int] == s,
            s.latest == store.latest,
            s.head.generation == store.head,
            matches_snapshot(store.data, payloads@, s.head),
            matches_snapshot(local, payloads@, s.local),
            s.local.generation <= s.head.generation <= s.latest,
            s.local.generation == s.head.generation ==> s.local == s.head,
            forall|j: int| 0 <= j < k ==>
                #[trigger] step(history[j], events[j], owner, j, history[j + 1]),
        decreases events.len() - k,
    {
        let e = events[k];
        let before = s;
        match e {
            Event::Save => {
                let _ = store.begin();
            },
            Event::Finish { parent, ticket, compatible } => {
                let candidate = if compatible { Some((k + 1, &payloads[k])) } else { None };
                let _ = store.finish((parent, ticket), candidate);
            },
            Event::Poll { graph, depth, flushing, building, running } => {
                if owner == graph && epoch::adopt(
                    s.local.generation, store.head, depth, flushing, building, running,
                ) {
                    let _ = epoch::install(
                        &mut s.local.generation, &mut local, store.head, store.data,
                    );
                }
            },
        }
        // Observe the resulting fields directly, independent of return codes.
        s.latest = store.latest;
        s.head.generation = store.head;
        s.head.origin = match store.data { Some((i, _)) => i, None => 0 };
        s.local.origin = match local { Some((i, _)) => i, None => 0 };
        assert(step(before, e, owner, k as int, s));
        let ghost prefix = history@;
        history.push(s);
        assert forall|j: int| 0 <= j <= k implies
            #[trigger] step(history[j], events[j], owner, j, history[j + 1]) by {
            if j < k { assert(step(prefix[j], events[j], owner, j, prefix[j + 1])); }
        }
        k += 1;
    }
    (history, store.data, local)
}

proof fn at(events: Seq<Event>, owner: u64, t: Seq<State>, k: int)
    requires trace(events, owner, t), 0 <= k < events.len(),
    ensures step(t[k], events[k], owner, k, t[k + 1]),
{}

/// Every non-initial snapshot identifies *one actual successful completion*
/// and its entire immutable payload. The completion can precede this
/// observation by arbitrarily many rejected or superseding saves.
pub open spec fn origin(events: Seq<Event>, t: Seq<State>, at: int, v: Snapshot) -> bool {
    let i = v.origin as int - 1;
    &&& v.origin <= at
    &&& if v.origin == 0 {
        v == initial()
    } else {
        &&& accepts(t[i], events[i])
        &&& v == t[i + 1].head
        &&& v.generation > 0
    }
}

pub proof fn snapshots_are_genuine(
    events: Seq<Event>, owner: u64, t: Seq<State>, k: int,
)
    requires trace(events, owner, t), 0 <= k <= events.len(),
    ensures
        t[k].local.generation <= t[k].head.generation <= t[k].latest,
        t[k].local.origin <= t[k].head.origin,
        origin(events, t, k, t[k].local),
        origin(events, t, k, t[k].head),
        t[k].local.generation == t[k].head.generation ==> t[k].local == t[k].head,
    decreases k,
{
    if k > 0 {
        snapshots_are_genuine(events, owner, t, k - 1);
        at(events, owner, t, k - 1);
    }
}

/// Ordering survives any interleaving of changes and polls, including
/// graphs which slept through every intervening save. Neither generation
/// can revert to an earlier payload without an increase of its ticket.
pub proof fn monotone(
    events: Seq<Event>, owner: u64, t: Seq<State>, i: int, j: int,
)
    requires trace(events, owner, t), 0 <= i <= j <= events.len(),
    ensures
        t[i].latest <= t[j].latest,
        t[i].head.generation <= t[j].head.generation,
        t[i].local.generation <= t[j].local.generation,
        t[i].head.generation == t[j].head.generation ==> t[i].head == t[j].head,
        t[i].local.generation == t[j].local.generation ==> t[i].local == t[j].local,
    decreases j - i,
{
    if i < j {
        monotone(events, owner, t, i, j - 1);
        snapshots_are_genuine(events, owner, t, j - 1);
        at(events, owner, t, j - 1);
    }
}

/// Even if completion callbacks can be replayed, two successes cannot
/// consume one ticket or replace the same parent. This also covers two
/// different compilations of a file with identical bytes.
pub proof fn no_double_publication(
    events: Seq<Event>, owner: u64, t: Seq<State>, i: int, j: int,
    parent1: u64, ticket1: u64, parent2: u64, ticket2: u64,
)
    requires
        trace(events, owner, t), 0 <= i < j < events.len(),
        events[i] == (Event::Finish { parent: parent1, ticket: ticket1, compatible: true }),
        events[j] == (Event::Finish { parent: parent2, ticket: ticket2, compatible: true }),
        t[i].head != t[i + 1].head, t[j].head != t[j + 1].head,
    ensures parent1 < ticket1 <= parent2 < ticket2,
{
    assert(step(t[i], events[i], owner, i, t[i + 1]));
    assert(step(t[j], events[j], owner, j, t[j + 1]));
    monotone(events, owner, t, i + 1, j);
}

/// If a ticket or parent was already stale at any point between scheduling
/// and a delayed completion, it remains invalid. Incompatible and duplicate
/// completions likewise leave both head and local snapshot untouched.
pub proof fn rejection_preserves_state(
    events: Seq<Event>, owner: u64, t: Seq<State>, i: int, j: int,
    parent: u64, ticket: u64, compatible: bool,
)
    requires
        trace(events, owner, t), 0 <= i <= j < events.len(),
        events[j] == (Event::Finish { parent, ticket, compatible }),
        !compatible || ticket < t[i].latest || parent < t[i].head.generation
            || ticket <= t[i].head.generation,
    ensures t[j + 1] == t[j],
{
    monotone(events, owner, t, i, j);
    assert(step(t[j], events[j], owner, j, t[j + 1]));
}

/// A still-current completion cannot be silently lost. Together with
/// rejection_preserves_state this rules out an implementation that simply
/// rejects every candidate, even though that would be safe in isolation.
pub proof fn compatible_build_publishes(
    events: Seq<Event>, owner: u64, t: Seq<State>, i: int,
)
    requires
        trace(events, owner, t), 0 <= i < events.len(),
        t[i].latest > t[i].head.generation,
        events[i] == (Event::Finish {
            parent: t[i].head.generation, ticket: t[i].latest, compatible: true,
        }),
    ensures
        t[i + 1].head.origin as int == i + 1,
        t[i + 1].head.generation == t[i].latest,
        t[i + 1].local == t[i].local,
{
    assert(step(t[i], events[i], owner, i, t[i + 1]));
}

/// No wrapped ticket can replace a snapshot at the end of the counter.
pub proof fn exhaustion_is_terminal(
    events: Seq<Event>, owner: u64, t: Seq<State>, i: int, j: int,
)
    requires trace(events, owner, t), 0 <= i <= j <= events.len(),
        t[i].head.generation == u64::MAX,
    ensures t[j].head == t[i].head, t[j].latest == u64::MAX,
{
    monotone(events, owner, t, i, j);
    snapshots_are_genuine(events, owner, t, j);
}

/// One graph's snapshot cannot change during its own protected operation,
/// no matter how many successful publications or other graphs' safe points
/// interleave its nested calls. Any two field reads from an immutable table
/// therefore address the same payload.
pub proof fn pinned(
    events: Seq<Event>, owner: u64, t: Seq<State>, i: int, j: int,
)
    requires
        trace(events, owner, t), 0 <= i <= j <= events.len(),
        forall|k: int| i <= k < j ==> !boundary(#[trigger] events[k], owner),
    ensures t[i].local == t[j].local,
    decreases j - i,
{
    if i < j {
        pinned(events, owner, t, i, j - 1);
        at(events, owner, t, j - 1);
    }
}

proof fn head_unchanged(events: Seq<Event>, owner: u64, t: Seq<State>, i: int, j: int)
    requires
        trace(events, owner, t), 0 <= i <= j <= events.len(),
        forall|k: int| i <= k < j ==> !accepts(t[k], #[trigger] events[k]),
    ensures t[j].head == t[i].head,
    decreases j - i,
{
    if i < j {
        head_unchanged(events, owner, t, i, j - 1);
        at(events, owner, t, j - 1);
    }
}

/// Catch-up is conditional only on reaching a safe poll. The graph sees
/// the latest successful completion before that poll, including when
/// another build has started but has yet to validate. A newer rejected
/// edit cannot hide a previous success.
pub proof fn caught_up(
    events: Seq<Event>, owner: u64, t: Seq<State>, completion: int, poll: int,
)
    requires
        trace(events, owner, t), 0 <= completion < poll < events.len(),
        accepts(t[completion], events[completion]),
        boundary(events[poll], owner),
        forall|k: int| completion < k < poll ==> !accepts(t[k], #[trigger] events[k]),
    ensures
        t[poll + 1].local == t[completion + 1].head,
        t[poll + 1].local.origin as int == completion + 1,
{
    head_unchanged(events, owner, t, completion + 1, poll);
    assert(step(t[completion], events[completion], owner, completion, t[completion + 1]));
    assert(step(t[poll], events[poll], owner, poll, t[poll + 1]));
}

/// An observation by one window never changes the result of the race
/// between compilers. The same saves and completions induce one shared
/// publication history regardless of which graph observes them.
pub proof fn shared_head(
    events: Seq<Event>,
    a: u64, left: Seq<State>, b: u64, right: Seq<State>, k: int,
)
    requires trace(events, a, left), trace(events, b, right), 0 <= k <= events.len(),
    ensures left[k].latest == right[k].latest, left[k].head == right[k].head,
    decreases k,
{
    if k > 0 {
        shared_head(events, a, left, b, right, k - 1);
        at(events, a, left, k - 1);
        at(events, b, right, k - 1);
    }
}

/// Across different windows and observation times, matching generations
/// refer to the same successful completion, not merely the same counter.
/// This is the condition for indexing a cache by generation alone.
pub proof fn no_alias_between_graphs(
    events: Seq<Event>,
    a: u64, left: Seq<State>, i: int,
    b: u64, right: Seq<State>, j: int,
)
    requires
        trace(events, a, left), trace(events, b, right),
        0 <= i <= events.len(), 0 <= j <= events.len(),
        left[i].local.generation == right[j].local.generation,
    ensures left[i].local == right[j].local,
{
    snapshots_are_genuine(events, a, left, i);
    snapshots_are_genuine(events, b, right, j);
    let x = left[i].local.origin as int;
    let y = right[j].local.origin as int;
    assert(left[x].head == left[i].local);
    assert(right[y].head == right[j].local);
    shared_head(events, a, left, b, right, x);
    if x <= y {
        monotone(events, b, right, x, y);
    } else {
        monotone(events, b, right, y, x);
    }
}

pub open spec fn issued(events: Seq<Event>, t: Seq<State>, i: int) -> bool {
    events[i] is Save && t[i].latest < u64::MAX
}

/// A positive ticket comes from exactly one issuing save. This matters if
/// an exception or failed parse interrupted an earlier preparation.
proof fn last_issue(events: Seq<Event>, owner: u64, t: Seq<State>, k: int) -> (i: int)
    requires trace(events, owner, t), 0 <= k <= events.len(), t[k].latest > 0,
    ensures
        0 <= i < k, issued(events, t, i), t[i + 1].latest == t[k].latest,
        forall|j: int| i < j < k ==> !#[trigger] issued(events, t, j),
    decreases k,
{
    assert(k > 0);
    at(events, owner, t, k - 1);
    if issued(events, t, k - 1) {
        k - 1
    } else {
        let index = last_issue(events, owner, t, k - 1);
        assert forall|j: int| index < j < k implies !#[trigger] issued(events, t, j) by {
            if j != k - 1 { assert(!issued(events, t, j)); }
        }
        index
    }
}

pub proof fn only_latest_save_can_win(
    events: Seq<Event>, owner: u64, t: Seq<State>, completion: int,
) -> (save: int)
    requires
        trace(events, owner, t), 0 <= completion < events.len(),
        t[completion + 1].head != t[completion].head,
    ensures
        0 <= save < completion,
        issued(events, t, save),
        t[save + 1].latest == t[completion + 1].head.generation,
        forall|j: int| save < j < completion ==> !#[trigger] issued(events, t, j),
        forall|j: int| 0 <= j < events.len() && #[trigger] issued(events, t, j)
            && t[j + 1].latest == t[completion + 1].head.generation ==> j == save,
{
    at(events, owner, t, completion);
    let i = last_issue(events, owner, t, completion);
    assert forall|j: int| 0 <= j < events.len() && #[trigger] issued(events, t, j)
        && t[j + 1].latest == t[completion + 1].head.generation implies j == i by {
        at(events, owner, t, i);
        at(events, owner, t, j);
        if j < i {
            monotone(events, owner, t, j + 1, i);
        } else if j > i {
            monotone(events, owner, t, i + 1, j);
        }
    }
    i
}

/// A successful build was checked against exactly the snapshot present
/// when its ticket was issued. No other publication, even one with identical
/// contents, could have changed the base at any intervening instant.
pub proof fn stable_build_base(
    events: Seq<Event>, owner: u64, t: Seq<State>, completion: int,
) -> (save: int)
    requires
        trace(events, owner, t), 0 <= completion < events.len(),
        t[completion + 1].head != t[completion].head,
    ensures
        0 <= save < completion,
        issued(events, t, save),
        events[completion] == (Event::Finish {
            parent: t[save].head.generation,
            ticket: t[save + 1].latest,
            compatible: true,
        }),
        forall|j: int| save <= j <= completion ==>
            (#[trigger] t[j]).head == t[save].head,
{
    let i = only_latest_save_can_win(events, owner, t, completion);
    at(events, owner, t, completion);
    assert forall|j: int| i <= j < completion implies
        !accepts(t[j], #[trigger] events[j]) by {
        if accepts(t[j], events[j]) {
            assert(j > i);
            at(events, owner, t, j);
            monotone(events, owner, t, i + 1, j);
            monotone(events, owner, t, j + 1, completion);
        }
    }
    assert forall|j: int| i <= j <= completion implies
        (#[trigger] t[j]).head == t[i].head by {
        head_unchanged(events, owner, t, i, j);
    }
    i
}

} // verus!
