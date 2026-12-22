//! Packed retry first uses the shipped kernels on an arbitrary pending
//! word. The observer proof below then models one live, initialized effect.
//! The reference re-evaluates the latest resolved value on every visit.
//! Integer labels stand for equality classes of values. A possible change
//! has no new value until confirmation. A Visit is a successful refresh
//! after resolving sources, including a clean retry after interruption.
//! This models delivery decisions, not the side effects of user code.
use alloc::vec::Vec;
use crate::effect_bits::{
    DEAD, PENDING, address, append_unique, calls, enqueue_family, fold_bits, indexed,
    pend_word, pointwise, restore_families, scan, set, slot, take_pending, transition,
};
use vstd::prelude::*;

verus! {

// One word of Repend::drop. The accumulator contains just this mark block
// and the family's sparse word index. The callback replays Marks::pend on
// each slot emitted by the production fold. Callback writes already made
// (including those made immediately before an unwind) are arbitrary here.
type Queue = ([u64; 8], Vec<u32>);

spec fn replayed(before: Queue, s: u32, after: Queue) -> bool {
    let p = before.0[PENDING as int];
    let q = after.0[PENDING as int];
    &&& q == p | (1u64 << (s & 63u32))
    &&& after.0[DEAD as int] == before.0[DEAD as int]
    &&& indexed(s >> 6, p, before.1@) ==> indexed(s >> 6, q, after.1@)
}

fn replay(mut state: Queue, s: u32) -> (out: Queue)
    ensures replayed(state, s, out),
{
    let (word, bit) = address(s);
    pend_word(&mut state.0, &mut state.1, word, bit);
    state
}

proof fn replay_prefix(word:u32, seen:Seq<u32>, states:Seq<Queue>, n:nat)
    requires word <= 0x03ff_ffff, states.len() == seen.len() + 1, n <= seen.len(),
        indexed(word, states[0].0[PENDING as int], states[0].1@),
        forall|j:int| 0 <= j < seen.len() ==> #[trigger] seen[j] >> 6 == word,
        forall|j:int| 0 <= j < seen.len() ==> replayed(states[j], seen[j], states[j+1]),
    ensures
        indexed(word, states[n as int].0[PENDING as int], states[n as int].1@),
        states[n as int].0[DEAD as int] == states[0].0[DEAD as int],
        forall|i:u32| i < 64 ==> #[trigger] set(states[n as int].0[PENDING as int], i) ==
            (set(states[0].0[PENDING as int], i) || exists|j:int| 0 <= j < n && seen[j] == slot(word,i)),
    decreases n,
{
    if n > 0 {
        let k = n - 1;
        replay_prefix(word, seen, states, k as nat);
        let s = seen[k];
        let p = states[k].0[PENDING as int];
        let q = states[n as int].0[PENDING as int];
        assert(replayed(states[k], s, states[n as int]));
        assert forall|i:u32| i < 64 implies #[trigger] set(q,i) ==
            (set(states[0].0[PENDING as int], i) || exists|j:int| 0 <= j < n && seen[j] == slot(word,i)) by {
            assert(((q >> i) & 1u64 == 1) <==> ((p >> i) & 1u64 == 1 || s == (word << 6 | i)))
                by(bit_vector) requires i < 64, s >> 6 == word, q == p | (1u64 << (s & 63u32));
            assert(set(p,i) == (set(states[0].0[PENDING as int], i) ||
                exists|j:int| 0 <= j < k && seen[j] == slot(word,i)));
            if exists|j:int| 0 <= j < k && seen[j] == slot(word,i) {
                let j = choose|j:int| 0 <= j < k && seen[j] == slot(word,i);
                assert(0 <= j < n && seen[j] == slot(word,i));
            }
            if s == slot(word,i) { assert(0 <= k < n && seen[k] == slot(word,i)); }
            if exists|j:int| 0 <= j < n && seen[j] == slot(word,i) {
                let j = choose|j:int| 0 <= j < n && seen[j] == slot(word,i);
                if j < k { assert(exists|l:int| 0 <= l < k && seen[l] == slot(word,i)); }
            }
        }
    }
}

/// The next snapshot after unwinding requeues exactly the union of the
/// whole interrupted snapshot and the callback writes, minus disposed
/// slots. In particular, overlapping writes and retries create one turn
/// and a callback write outside the snapshot cannot be lost.
fn retry_snapshot(word:u32, interrupted:u64, writes:Queue) -> (retry:u64)
    requires word <= 0x03ff_ffff, indexed(word, writes.0[PENDING as int], writes.1@),
    ensures forall|i:u32| i < 64 ==> #[trigger] set(retry,i) ==
        ((set(writes.0[PENDING as int], i) || set(interrupted,i)) && !set(writes.0[DEAD as int],i)),
{
    let mut restored = fold_bits(word, interrupted, writes, replay);
    proof {
        let (seen, states) = choose|seen:Seq<u32>, states:Seq<Queue>|
            scan(word, interrupted, seen) && calls(replay, writes, restored, seen, states);
        assert forall|j:int| 0 <= j < seen.len() implies replayed(states[j], seen[j], states[j+1]) by {
            assert(replay.ensures((states[j], seen[j]), states[j+1]));
        }
        replay_prefix(word, seen, states, seen.len());
        assert(indexed(word, restored.0[PENDING as int], restored.1@));
    }
    take_pending(&mut restored.0)
}

// Above the per-word queue, a family can be visible to bindings or held
// for the next flush. The two lists must not overlap: queued remains true
// while a family is hidden. A newly written family may be in either list
// or in neither.
spec fn separate(pending:Seq<u32>, hidden:Seq<u32>) -> bool {
    &&& pending.no_duplicates()
    &&& hidden.no_duplicates()
    &&& forall|f:u32| #[trigger] pending.contains(f) ==> !hidden.contains(f)
}

proof fn joined(p:Seq<u32>, h:Seq<u32>)
    requires separate(p,h),
    ensures (p + h).no_duplicates(),
        forall|f:u32| #[trigger] (p + h).contains(f) == (p.contains(f) || h.contains(f)),
{
    let all = p + h;
    assert forall|i:int,j:int| 0 <= i < all.len() && 0 <= j < all.len() && i != j
        implies all[i] != all[j] by {
        if i < p.len() { assert(p.contains(all[i])); }
        else { assert(h[i - p.len()] == all[i]); assert(h.contains(all[i])); }
        if j < p.len() { assert(p.contains(all[j])); }
        else { assert(h[j - p.len()] == all[j]); assert(h.contains(all[j])); }
    }
    assert forall|f:u32| #[trigger] all.contains(f) == (p.contains(f) || h.contains(f)) by {
        if all.contains(f) {
            let i = choose|i:int| 0 <= i < all.len() && all[i] == f;
            if i < p.len() { assert(p[i] == f); } else { assert(h[i - p.len()] == f); }
        }
        if p.contains(f) {
            let i = choose|i:int| 0 <= i < p.len() && p[i] == f;
            assert(all[i] == f);
        }
        if h.contains(f) {
            let i = choose|i:int| 0 <= i < h.len() && h[i] == f;
            assert(all[p.len() + i] == f);
        }
    }
}

/// Any individual callback write preserves separation (hence repeated
/// writes do too). Restoring on normal return or unwind yields every
/// deferred and newly queued family exactly once, in particular if the
/// callback touched a family already hidden.
fn write_then_restore(mut p:Vec<u32>, mut h:Vec<u32>, f:u32, mut queued:bool) -> (out:Vec<u32>)
    requires separate(p@,h@), queued == (p@.contains(f) || h@.contains(f)),
    ensures out@.no_duplicates(),
        forall|g:u32| #[trigger] out@.contains(g) == (g == f || p@.contains(g) || h@.contains(g)),
{
    let ghost before = p@;
    enqueue_family(&mut queued, &mut p, f);
    proof {
        append_unique(before, f);
        assert(separate(p@, h@));
        joined(p@, h@);
    }
    restore_families(&mut p, &mut h);
    p
}

struct Slot {
    dirty: bool,
    check: bool,
    pending: bool,
    current: bool,
    waiting: bool,
    value: int,
    shown: int,
}

enum Event {
    Possible,
    Confirm(int),
    Begin,
    Visit,
    Park,
    Wake,
    Restore,
}

spec fn idle(v: int) -> Slot {
    Slot { dirty:false, check:false, pending:false, current:false, waiting:false, value:v, shown:v }
}

spec fn safe(s: Slot) -> bool {
    &&& !(s.dirty && s.check)
    &&& (s.dirty || s.check) ==> (s.pending || s.current || s.waiting)
    &&& !s.dirty ==> s.value == s.shown
}

spec fn notify(s: Slot, confirmed: bool, value: int) -> Slot {
    Slot {
        dirty: s.dirty || confirmed,
        check: !s.dirty && !confirmed,
        pending: s.pending || (!s.dirty && !s.check),
        value: if confirmed { value } else { s.value },
        ..s
    }
}

/// The production mask operation implements notify for any selected lane.
/// All other lanes may be in arbitrary states.
proof fn implements_notify(s: Slot, d:u64, c:u64, readers:u64, i:u32, confirmed:bool, v:int)
    requires safe(s), i < 64, set(readers,i), s.dirty == set(d,i), s.check == set(c,i),
    ensures ({
        let r = transition(d,c,readers,confirmed);
        let t = notify(s,confirmed,v);
        &&& set(r.0,i) == t.dirty
        &&& set(r.1,i) == t.check
        &&& (s.pending || set(r.2,i)) == t.pending
    }),
{
    pointwise(d,c,readers,confirmed,i);
}

spec fn legal(s: Slot, e: Event) -> bool {
    match e {
        Event::Begin => !s.current,
        Event::Visit | Event::Park => s.current,
        _ => true,
    }
}

spec fn step(s: Slot, e: Event) -> Slot {
    match e {
        Event::Possible => notify(s,false,s.value),
        Event::Confirm(v) => notify(s,true,v),
        Event::Begin => Slot { current:s.pending, pending:false, ..s },
        Event::Visit => Slot {
            current:false, dirty:false, check:false,
            shown: if s.dirty { s.value } else { s.shown }, ..s
        },
        Event::Park => Slot { current:false, waiting:true, ..s },
        Event::Wake => Slot { waiting:false, pending:s.waiting || s.pending, ..s },
        // The unwind guard restores every slot in its snapshot, including
        // one already visited. It never discards pending callback writes.
        Event::Restore => Slot { current:false, pending:true, ..s },
    }
}

spec fn emitted(s: Slot, e: Event) -> Seq<int> {
    if e == Event::Visit && s.dirty && s.value != s.shown { seq![s.value] } else { seq![] }
}

proof fn preserves(s: Slot, e: Event)
    requires safe(s), legal(s,e),
    ensures safe(step(s,e)),
{
    match e {
        Event::Possible => {}, Event::Confirm(_) => {}, Event::Begin => {},
        Event::Visit => {}, Event::Park => {}, Event::Wake => {}, Event::Restore => {},
    }
}

// Compare to a reference observer with no dirty flags or queue. This
// reference reads from scratch at each successful visit in the same trace.
spec fn reference(v:int, shown:int, events:Seq<Event>) -> (int,int,Seq<int>)
    decreases events.len()
{
    if events.len() == 0 { (v,shown,seq![]) } else {
        let e = events.first();
        let next = match e { Event::Confirm(x) => x, _ => v };
        let display = if e == Event::Visit { v } else { shown };
        let out = if shown != display { seq![display] } else { seq![] };
        let tail = reference(next,display,events.drop_first());
        (tail.0, tail.1, out + tail.2)
    }
}

spec fn run(s:Slot, events:Seq<Event>) -> (Slot,Seq<int>)
    decreases events.len()
{
    if events.len() == 0 { (s,seq![]) } else {
        let e = events.first();
        let tail = run(step(s,e), events.drop_first());
        (tail.0, emitted(s,e) + tail.1)
    }
}

spec fn valid(s:Slot, events:Seq<Event>) -> bool
    decreases events.len()
{
    events.len() == 0 || (legal(s,events.first()) &&
        valid(step(s,events.first()),events.drop_first()))
}

/// Every prefix preserves coverage of unresolved work. Both the final
/// value and the entire ordered emission trace match recomputation.
proof fn equivalent(s:Slot, events:Seq<Event>)
    requires safe(s), valid(s,events),
    ensures ({
        let r = run(s,events);
        let fresh = reference(s.value,s.shown,events);
        &&& safe(r.0)
        &&& r.0.value == fresh.0
        &&& r.0.shown == fresh.1
        &&& r.1 == fresh.2
        &&& (!r.0.pending && !r.0.current && !r.0.waiting) ==> r.0.shown == fresh.0
    }),
    decreases events.len()
{
    if events.len() > 0 {
        let e = events.first();
        preserves(s,e);
        equivalent(step(s,e),events.drop_first());
        match e {
            Event::Possible => {}, Event::Confirm(_) => {}, Event::Begin => {},
            Event::Visit => {}, Event::Park => {}, Event::Wake => {}, Event::Restore => {},
        }
    }
}

/// Regression: discovering a change during a pull consumes only the
/// scheduled turn. A write in apply schedules a new one. Retrying the
/// original snapshot alone cannot emit a second copy of the value.
proof fn one_turn(v:int, w:int, x:int)
    ensures ({
        let a = step(idle(v), Event::Possible);
        let b = step(a, Event::Begin);
        let c = step(b, Event::Confirm(w));
        let d = step(c, Event::Visit);
        let retry = step(step(d, Event::Restore), Event::Begin);
        &&& a.pending && b.current && c.current && !c.pending
        &&& d == idle(w)
        &&& step(d, Event::Confirm(x)).pending
        &&& retry.current && emitted(retry, Event::Visit) == Seq::<int>::empty()
    }),
{}
}
