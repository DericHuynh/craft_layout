//! Cutting the full solver's back edges preserves its cyclic layout.
//!
//! The full solver's depth-first search reads an open slot's provisional
//! value on a back edge (`cycles::replay`). The batch scheduler instead removes
//! the back edges from the graph, evaluates the rest in a topological order,
//! and gives each back edge's reader the provisional value. This file shows the
//! two agree: the search's final storage is a fixed point of the cut system,
//! and a ranked system has one fixed point (`warm_replay::fixed_is_fresh`).
use super::{Event, Storage, Compute, arguments, replay};
use vstd::prelude::*;

verus! {

/// The arguments of `key` in the cut system: a cut read takes the input's
/// provisional value, every other read the input's value in `storage`.
pub open spec fn cut_arguments(reads: Seq<int>, storage: Storage, cut: spec_fn(int) -> bool,
    provisional: spec_fn(int) -> Seq<crate::units::Word>) -> Seq<Seq<crate::units::Word>>
{
    Seq::new(reads.len(), |j: int| if cut(reads[j]) { provisional(reads[j]) } else { storage[reads[j]] })
}

pub open spec fn begun(events: Seq<Event>, key: int) -> bool {
    exists|i: int| 0 <= i < events.len() && (#[trigger] events[i]) == Event::Begin { key, provisional: events[i]->provisional }
}

pub open spec fn finished(events: Seq<Event>, key: int) -> bool {
    exists|i: int| 0 <= i < events.len() && (#[trigger] events[i]) is Finish && events[i].target() == key
}

pub open spec fn is_begin(event: Event, key: int) -> bool {
    event is Begin && event.target() == key
}

pub open spec fn is_finish(event: Event, key: int) -> bool {
    event is Finish && event.target() == key
}

/// A search transcript: each key begins at most once with its provisional
/// value and finishes at most once, after it began. When a key finishes, each
/// read is cut and still open, finished earlier, or never begun in the run.
pub open spec fn well_formed(events: Seq<Event>, provisional: spec_fn(int) -> Seq<crate::units::Word>,
    cut: spec_fn(int, int) -> bool) -> bool
{
    &&& forall|i: int, j: int| 0 <= i < j < events.len() && events[i].target() == events[j].target()
        ==> (#[trigger] events[i]) is Begin && (#[trigger] events[j]) is Finish
    &&& forall|i: int| 0 <= i < events.len() && (#[trigger] events[i]) is Begin
        ==> events[i]->provisional == provisional(events[i].target())
    &&& forall|i: int| 0 <= i < events.len() && (#[trigger] events[i]) is Finish
        ==> exists|b: int| 0 <= b < i && is_begin(#[trigger] events[b], events[i].target())
    &&& forall|i: int, j: int| 0 <= i < events.len() && (#[trigger] events[i]) is Finish
        && 0 <= j < events[i]->reads.len() ==> {
        let key = events[i].target();
        let input = #[trigger] events[i]->reads[j];
        if cut(key, input) {
            &&& exists|b: int| 0 <= b < i && is_begin(#[trigger] events[b], input)
            &&& forall|f: int| 0 <= f < i ==> !is_finish(#[trigger] events[f], input)
        } else {
            ||| exists|f: int| 0 <= f < i && is_finish(#[trigger] events[f], input)
            ||| forall|e: int| 0 <= e < events.len() ==> (#[trigger] events[e]).target() != input
        }
    }
}

/// The last write to `key` decides its replayed value.
proof fn replay_unwritten(events: Seq<Event>, initial: Storage, eval: Compute, key: int)
    requires forall|e: int| 0 <= e < events.len() ==> (#[trigger] events[e]).target() != key,
    ensures replay(events, initial, eval).contains_key(key) == initial.contains_key(key),
        replay(events, initial, eval)[key] == initial[key],
    decreases events.len(),
{
    if events.len() > 0 {
        let prefix = events.drop_last();
        assert forall|e: int| 0 <= e < prefix.len() implies (#[trigger] prefix[e]).target() != key by {
            assert(prefix[e] == events[e]);
        }
        replay_unwritten(prefix, initial, eval, key);
        assert(events.last() == events[events.len() - 1]);
    }
}

/// A key written at `at` and never after keeps the value written there.
proof fn replay_last_write(events: Seq<Event>, initial: Storage, eval: Compute, at: int)
    requires 0 <= at < events.len(),
        forall|e: int| at < e < events.len() ==> (#[trigger] events[e]).target() != events[at].target(),
    ensures ({
        let key = events[at].target();
        let prior = replay(events.subrange(0, at), initial, eval);
        let value = match events[at] {
            Event::Begin { provisional, .. } => provisional,
            Event::Finish { key, reads } => eval(key, arguments(reads, prior)),
        };
        &&& replay(events, initial, eval).contains_key(key)
        &&& replay(events, initial, eval)[key] == value
    }),
    decreases events.len(),
{
    let key = events[at].target();
    if at == events.len() - 1 {
        assert(events.drop_last() =~= events.subrange(0, at));
        assert(events.last() == events[at]);
    } else {
        let prefix = events.drop_last();
        assert forall|e: int| at < e < prefix.len() implies (#[trigger] prefix[e]).target() != key by {
            assert(prefix[e] == events[e]);
        }
        assert(prefix[at] == events[at]);
        assert(prefix.subrange(0, at) =~= events.subrange(0, at));
        replay_last_write(prefix, initial, eval, at);
        assert(events.last() == events[events.len() - 1]);
        assert(events.last().target() != key);
    }
}

/// The value of `key` before event `at`: provisional while it is open, its
/// final value once it has finished, and the initial value if it never began.
proof fn replay_prefix_value(events: Seq<Event>, initial: Storage, eval: Compute,
    provisional: spec_fn(int) -> Seq<crate::units::Word>, cut: spec_fn(int, int) -> bool, at: int, key: int)
    requires well_formed(events, provisional, cut), 0 <= at <= events.len(), initial.contains_key(key),
    ensures ({
        let before = replay(events.subrange(0, at), initial, eval);
        let after = replay(events, initial, eval);
        &&& (exists|f: int| 0 <= f < at && is_finish(#[trigger] events[f], key)) ==> before[key] == after[key]
        &&& (forall|e: int| 0 <= e < events.len() ==> (#[trigger] events[e]).target() != key) ==> before[key] == after[key]
        &&& ((exists|b: int| 0 <= b < at && is_begin(#[trigger] events[b], key))
            && (forall|f: int| 0 <= f < at ==> !is_finish(#[trigger] events[f], key)))
            ==> before[key] == provisional(key)
    }),
{
    let prefix = events.subrange(0, at);
    let before = replay(prefix, initial, eval);
    let after = replay(events, initial, eval);
    if exists|f: int| 0 <= f < at && is_finish(#[trigger] events[f], key) {
        let f = choose|f: int| 0 <= f < at && is_finish(#[trigger] events[f], key);
        // Nothing writes `key` after its finish.
        assert forall|e: int| f < e < events.len() implies (#[trigger] events[e]).target() != events[f].target() by {
            if events[e].target() == events[f].target() { assert(events[f] is Begin); }
        }
        assert forall|e: int| f < e < prefix.len() implies (#[trigger] prefix[e]).target() != prefix[f].target() by {
            assert(prefix[e] == events[e]);
            if events[e].target() == events[f].target() { assert(events[f] is Begin); }
        }
        assert(prefix[f] == events[f]);
        replay_last_write(events, initial, eval, f);
        replay_last_write(prefix, initial, eval, f);
        assert(prefix.subrange(0, f) =~= events.subrange(0, f));
    }
    if forall|e: int| 0 <= e < events.len() ==> (#[trigger] events[e]).target() != key {
        assert forall|e: int| 0 <= e < prefix.len() implies (#[trigger] prefix[e]).target() != key by {
            assert(prefix[e] == events[e]);
        }
        replay_unwritten(events, initial, eval, key);
        replay_unwritten(prefix, initial, eval, key);
    }
    if (exists|b: int| 0 <= b < at && is_begin(#[trigger] events[b], key))
        && (forall|f: int| 0 <= f < at ==> !is_finish(#[trigger] events[f], key))
    {
        let b = choose|b: int| 0 <= b < at && is_begin(#[trigger] events[b], key);
        // Before `at`, only the begin writes `key`.
        assert forall|e: int| b < e < prefix.len() implies (#[trigger] prefix[e]).target() != prefix[b].target() by {
            assert(prefix[e] == events[e]);
            assert(prefix[b] == events[b]);
            if events[e].target() == key {
                assert(events[e] is Finish);
                assert(is_finish(events[e], key));
            }
        }
        assert(prefix[b] == events[b]);
        replay_last_write(prefix, initial, eval, b);
    }
}

/// The search's final storage is a fixed point of the cut system: every
/// finished key holds its evaluation at the cut arguments.
pub proof fn search_storage_is_cut_fixed_point(events: Seq<Event>, initial: Storage, eval: Compute,
    provisional: spec_fn(int) -> Seq<crate::units::Word>, cut: spec_fn(int, int) -> bool, at: int)
    requires
        well_formed(events, provisional, cut), 0 <= at < events.len(), events[at] is Finish,
        forall|j: int| 0 <= j < events[at]->reads.len() ==> initial.contains_key(#[trigger] events[at]->reads[j]),
    ensures ({
        let storage = replay(events, initial, eval);
        let key = events[at].target();
        let reads = events[at]->reads;
        storage[key] == eval(key, cut_arguments(reads, storage, |input: int| cut(key, input), provisional))
    }),
{
    let storage = replay(events, initial, eval);
    let key = events[at].target();
    let reads = events[at]->reads;
    let prior = replay(events.subrange(0, at), initial, eval);
    assert forall|e: int| at < e < events.len() implies (#[trigger] events[e]).target() != events[at].target() by {
        if events[e].target() == events[at].target() { assert(events[at] is Begin); }
    }
    replay_last_write(events, initial, eval, at);
    let wanted = cut_arguments(reads, storage, |input: int| cut(key, input), provisional);
    assert(arguments(reads, prior) =~= wanted) by {
        assert forall|j: int| 0 <= j < reads.len() implies arguments(reads, prior)[j] == wanted[j] by {
            let input = reads[j];
            replay_prefix_value(events, initial, eval, provisional, cut, at, input);
            if cut(key, input) {
                assert(exists|b: int| 0 <= b < at && is_begin(#[trigger] events[b], input));
            }
        }
    }
}
}
