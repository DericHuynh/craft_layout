//! Map fold maintenance in src/map_fold.rs. The first two reference loops
//! establish the dense and sparse integer difference identities. The batch
//! proof below builds the pending masks from edits, exercises the production
//! word queue and bit traversal, and proves the resulting cache and i64 sum
//! equal a new fold. It also covers remove, pull, and reinsert of an equal
//! value across two publications.
//!
//! The boundary is resolved member changes. The graph must notify the fold
//! about changed subscribed members, and pulls must return stable final
//! values or absence. The reference models SumA and abstracts RefCell,
//! sorting (any queue order is allowed), and the graph's dependency edges.
#![allow(unexpected_cfgs, dead_code)]
#![feature(proc_macro_hygiene)]
extern crate alloc;

#[path = "../src/effect_bits.rs"]
mod effect_bits;
#[path = "../src/map_fold_pending.rs"]
mod pending;
use effect_bits::{calls, fold_bits, scan, slot};
use pending::{Pending, dirty, included, ok};
use vstd::prelude::*;

verus! {

pub open spec fn val(e: Option<i64>) -> int { match e { Some(v) => v as int, None => 0 } }

/// The sum of the values present.
pub open spec fn total(v: Seq<Option<i64>>) -> int
    decreases v.len()
{
    if v.len() == 0 { 0 } else { total(v.drop_last()) + val(v.last()) }
}

pub proof fn lemma_update(v: Seq<Option<i64>>, i: int, x: Option<i64>)
    requires 0 <= i < v.len(),
    ensures total(v.update(i, x)) == total(v) - val(v[i]) + val(x),
    decreases v.len()
{
    let u = v.update(i, x);
    if i == v.len() - 1 {
        assert(u.drop_last() =~= v.drop_last());
    } else {
        lemma_update(v.drop_last(), i, x);
        assert(u.drop_last() =~= v.drop_last().update(i, x));
    }
}

/// Copies grown by an absent member: the total stays.
pub proof fn lemma_push_none(v: Seq<Option<i64>>)
    ensures total(v.push(None)) == total(v),
{
    assert(v.push(None).drop_last() =~= v);
}

pub proof fn lemma_bounds(v: Seq<Option<i64>>)
    ensures -(v.len() as int) * 0x8000_0000_0000_0000 <= total(v) <= (v.len() as int) * 0x8000_0000_0000_0000,
    decreases v.len()
{
    if v.len() > 0 { lemma_bounds(v.drop_last()); }
}

/// The fold's run: `last` its copies (as long as the members were at the
/// last run, or shorter), `now` the members brought up to date, `acc` the
/// total of the copies. After: the copies are the members, the total
/// theirs.
pub fn fold_run(last: &mut Vec<Option<i64>>, now: &Vec<Option<i64>>, acc: i128) -> (r: i128)
    requires
        old(last).len() <= now.len(), now.len() <= u32::MAX,
        acc == total(old(last)@),
    ensures
        final(last)@ == now@, r == total(now@),
{
    let mut acc = acc;
    // Grown to the members: the new ones absent.
    while last.len() < now.len()
        invariant last.len() <= now.len(), acc == total(last@), now.len() <= u32::MAX,
        decreases now.len() - last.len()
    {
        proof { lemma_push_none(last@); }
        last.push(None);
    }
    let mut s = 0;
    while s < now.len()
        invariant
            last.len() == now.len(), s <= now.len(), now.len() <= u32::MAX,
            acc == total(last@),
            forall|j: int| #![trigger last@[j]] 0 <= j < s ==> last@[j] == now@[j],
        decreases now.len() - s
    {
        let before = last[s];
        let after = now[s];
        if !same(before, after) {
            proof {
                lemma_update(last@, s as int, after);
                lemma_bounds(last@);
                lemma_bounds(last@.update(s as int, after));
            }
            let b: i128 = match before { Some(v) => v as i128, None => 0 };
            let a: i128 = match after { Some(v) => v as i128, None => 0 };
            acc = acc - b + a;
            last.set(s, after);
        } else {
            assert(before == after);
        }
        s += 1;
    }
    assert(last@ =~= now@);
    acc
}

/// Whether two members' values are the same (the run's `before == now`).
fn same(a: Option<i64>, b: Option<i64>) -> (r: bool)
    ensures r == (a == b),
{
    match (a, b) {
        (Some(x), Some(y)) => x == y,
        (None, None) => true,
        _ => false,
    }
}

/// A sparse run after growing copies with None. The work list includes
/// newly allocated slots and any invalidations, in arbitrary order. The
/// coverage precondition permits duplicates and false positive marks.
/// Proved over exact arithmetic. Runtime reducers must additionally obey
/// their own overflow, equality and cancellation contracts.
pub fn sparse_run(last: &mut Vec<Option<i64>>, now: &Vec<Option<i64>>,
                  todo: &Vec<usize>, acc: i128) -> (r: i128)
    requires
        old(last).len() == now.len(), now.len() <= 0xffff_ffff,
        acc == total(old(last)@),
        forall|j: int| 0 <= j < todo.len() ==> #[trigger] todo@[j] < now.len(),
        forall|i: int| 0 <= i < now.len() && #[trigger] old(last)@[i] != now@[i]
            ==> exists|j: int| 0 <= j < todo.len() && todo@[j] == i,
    ensures
        final(last)@ == now@, r == total(now@),
{
    let mut k = todo.len();
    let mut sum = acc;
    while k > 0
        invariant
            k <= todo.len(), last.len() == now.len(), now.len() <= 0xffff_ffff,
            sum == total(last@),
            forall|j: int| 0 <= j < todo.len() ==> #[trigger] todo@[j] < now.len(),
            forall|i: int| 0 <= i < now.len() && #[trigger] last@[i] != now@[i]
                ==> exists|j: int| 0 <= j < k && todo@[j] == i,
        decreases k
    {
        let ghost prev = last@;
        k -= 1;
        let s = todo[k];
        let before = last[s];
        let after = now[s];
        proof {
            lemma_update(last@, s as int, after);
            lemma_bounds(last@);
        }
        let b = match before { Some(v) => v as i128, None => 0 };
        let a = match after { Some(v) => v as i128, None => 0 };
        sum = sum - b + a;
        last.set(s, after);
        assert forall|i: int| 0 <= i < now.len() && #[trigger] last@[i] != now@[i]
            implies exists|j: int| 0 <= j < k && todo@[j] == i by {
            assert(prev[i] != now@[i]);
            let j = choose|j: int| 0 <= j < k+1 && todo@[j] == i;
            assert(j != k as int);
        }
    }
    assert(last@ =~= now@);
    sum
}


// Refine the sparse proof above. Use the actual word queue and i64 addition
// and subtraction. This specialization accepts the entire i32 amount range
// (including negative amounts) in up to u32::MAX stable member slots.
type Slots = Seq<Option<i64>>;
type Edit = (u32, Option<i64>);

spec fn fits(x: Option<i64>) -> bool {
    i32::MIN <= val(x) <= i32::MAX
}

spec fn bounded(v: Slots) -> bool {
    forall|i:int| 0 <= i < v.len() ==> fits(#[trigger] v[i])
}

proof fn sum_fits(v: Slots)
    requires v.len() <= u32::MAX, bounded(v),
    ensures i32::MIN * v.len() <= total(v) <= i32::MAX * v.len(),
        i64::MIN <= total(v) <= i64::MAX,
    decreases v.len()
{
    if v.len() > 0 {
        assert(fits(v[v.len()-1]));
        sum_fits(v.drop_last());
    }
}

/// Independent reference semantics. Repeated edits to a slot are allowed.
/// None denotes removal, including removal of an already absent member.
spec fn edited(v: Slots, edits: Seq<Edit>) -> Slots
    decreases edits.len()
{
    if edits.len() == 0 { v } else {
        let (s, x) = edits.last();
        edited(v,edits.drop_last()).update(s as int,x)
    }
}

spec fn valid(edits: Seq<Edit>, n: nat) -> bool {
    forall|k:int| 0 <= k < edits.len() ==> #[trigger] edits[k].0 < n && fits(edits[k].1)
}

/// The graph supplies final member values and notifications for established
/// readers. New slots require no notification. The queue is initially empty.
fn record(p: &mut Pending, now: &mut Vec<Option<i64>>, seen: u32, edits: &Vec<Edit>)
    requires seen <= old(now).len() <= u32::MAX, bounded(old(now)@),
        valid(edits@, old(now).len() as nat), ok(*old(p),None),
        seen <= 64 * old(p).marked.len(),
    ensures final(now)@ == edited(old(now)@,edits@),
        final(now).len() == old(now).len(), bounded(final(now)@),
        ok(*final(p),None), final(p).marked.len() == old(p).marked.len(),
        forall|i:int| 0 <= i < seen && #[trigger] final(now)@[i] != old(now)@[i]
            ==> dirty(*final(p),i),
{
    let mut k = 0;
    while k < edits.len()
        invariant
            k <= edits.len(), seen <= now.len() <= u32::MAX,
            now.len() == old(now).len(), now@ == edited(old(now)@,edits@.take(k as int)),
            valid(edits@,now.len() as nat), bounded(now@), ok(*p,None),
            p.marked.len() == old(p).marked.len(), seen <= 64 * p.marked.len(),
            forall|i:int| 0 <= i < seen && #[trigger] now@[i] != old(now)@[i] ==> dirty(*p,i),
        decreases edits.len() - k
    {
        let (s,x) = edits[k];
        assert(fits(x));
        if s < seen { p.mark(s); }
        now.set(s as usize,x);
        proof {
            assert(edits@.take(k+1).drop_last() =~= edits@.take(k as int));
            assert(edits@.take(k+1).last() == (s,x));
        }
        k += 1;
    }
    assert(edits@.take(k as int) =~= edits@);
}

/// MapFoldCol::run's apply closure for SumA. The intermediate removal also
/// has to fit, even when the replacement makes the final sum smaller.
fn apply(last: &mut Vec<Option<i64>>, now: &Vec<Option<i64>>, s: usize, sum: i64) -> (r: i64)
    requires s < now.len() <= u32::MAX, old(last).len() == now.len(), bounded(now@),
        bounded(old(last)@), sum == total(old(last)@),
    ensures final(last)@ == old(last)@.update(s as int,now@[s as int]),
        bounded(final(last)@), r == total(final(last)@),
{
    let before = last[s];
    let after = now[s];
    if same(before,after) {
        assert(last@.update(s as int,after) =~= last@);
        return sum;
    }
    proof {
        lemma_update(last@,s as int,None);
        lemma_update(last@,s as int,after);
        sum_fits(last@.update(s as int,None));
        sum_fits(last@.update(s as int,after));
    }
    let mut sum = sum;
    if let Some(b) = before { sum -= b; }
    if let Some(a) = after { sum += a; }
    last.set(s,after);
    sum
}

// Collect a trace only in this verification harness. MapFoldCol sends the
// same fold_bits callbacks directly to apply without allocating a list.
fn capture(mut xs: Vec<u32>, s:u32) -> (r:Vec<u32>)
    ensures r@ == xs@.push(s),
{
    xs.push(s);
    xs
}

proof fn trace_prefix(xs: Seq<u32>, states: Seq<Vec<u32>>, n:nat)
    requires n <= xs.len(), states.len() == xs.len()+1, states[0]@.len() == 0,
        forall|j:int| 0 <= j < xs.len() ==> states[j+1]@ == states[j]@.push(xs[j]),
    ensures states[n as int]@ == xs.take(n as int),
    decreases n
{
    if n == 0 {
        assert(states[0]@ =~= xs.take(0));
    } else {
        trace_prefix(xs,states,(n-1) as nat);
        assert(xs.take(n as int) =~= xs.take(n-1).push(xs[n-1]));
    }
}

fn snapshot(w: u32, bits:u64) -> (r:Vec<u32>)
    requires w <= 0x03ff_ffff,
    ensures forall|i:int| 0 <= i <= u32::MAX ==>
        (#[trigger] included(w,bits,i) <==> r@.contains(i as u32)),
{
    let start = Vec::new();
    let r = fold_bits(w,bits,start,capture);
    proof {
        let (xs,states) = choose|xs:Seq<u32>, states:Seq<Vec<u32>>|
            scan(w,bits,xs) && calls(capture,start,r,xs,states);
        assert forall|j:int| 0 <= j < xs.len() implies states[j+1]@ == states[j]@.push(xs[j]) by {
            assert(capture.ensures((states[j],xs[j]),states[j+1]));
        }
        trace_prefix(xs,states,xs.len());
        assert(r@ =~= xs);
        assert forall|i:int| 0 <= i <= u32::MAX implies
            (#[trigger] included(w,bits,i) <==> xs.contains(i as u32)) by {
            let s = i as u32;
            let lane = s & 63u32;
            assert(s >> 6 == s / 64 && lane == s % 64 && ((s >> 6) << 6 | lane) == s)
                by(bit_vector) requires lane == s & 63u32;
            if xs.contains(s) {
                let j = choose|j:int| 0 <= j < xs.len() && xs[j] == s;
                assert(xs[j] >> 6 == w);
            }
            if i / 64 == w { assert(slot(w,lane) == s); }
        }
    }
    r
}

/// Visit the snapshot exactly as the runtime does. Bits outside the old
/// prefix, including padding lanes of the last word, cannot index the cache.
fn apply_word(last: &mut Vec<Option<i64>>, now: &Vec<Option<i64>>,
              seen: u32, w: u32, bits: u64, sum: i64) -> (r: i64)
    requires w <= 0x03ff_ffff, seen <= now.len() <= u32::MAX,
        old(last).len() == now.len(), bounded(now@), bounded(old(last)@),
        sum == total(old(last)@),
    ensures final(last).len() == now.len(), bounded(final(last)@), r == total(final(last)@),
        forall|i:int| 0 <= i < now.len() ==> #[trigger] final(last)@[i] ==
            (if i < seen && included(w,bits,i) { now@[i] } else { old(last)@[i] }),
{
    let visits = snapshot(w,bits);
    let mut k = 0;
    let mut sum = sum;
    while k < visits.len()
        invariant
            k <= visits.len(), seen <= now.len() <= u32::MAX, bounded(now@),
            last.len() == now.len(), bounded(last@), sum == total(last@),
            forall|i:int| 0 <= i < now.len() ==> #[trigger] last@[i] ==
                (if i < seen && (exists|j:int| 0 <= j < k && visits@[j] == i) { now@[i] }
                 else { old(last)@[i] }),
        decreases visits.len() - k
    {
        let ghost prev = last@;
        let s = visits[k];
        if s < seen { sum = apply(last,now,s as usize,sum); }
        assert forall|i:int| 0 <= i < now.len() implies #[trigger] last@[i] ==
            (if i < seen && (exists|j:int| 0 <= j < k+1 && visits@[j] == i) { now@[i] }
             else { old(last)@[i] }) by {
            if exists|j:int| 0 <= j < k+1 && visits@[j] == i {
                let j = choose|j:int| 0 <= j < k+1 && visits@[j] == i;
                if j < k && i < seen { assert(prev[i] == now@[i]); }
            }
        }
        k += 1;
    }
    sum
}

proof fn empty_mask()
    ensures forall|j:u32| j < 64 ==> !effect_bits::set(0,j),
{
    assert forall|j:u32| j < 64 implies !effect_bits::set(0,j) by {
        assert((0u64 >> j) & 1 == 0) by(bit_vector) requires j < 64;
    }
}

/// Refreshing a member can synchronously signal the same word or another
/// one. The active word has already been popped. Repeated hits must keep its
/// existing bits. This holds for arbitrary finite sequences of callbacks.
fn signal_during_refresh(p: &mut Pending, w:u32, signals: &Vec<u32>)
    requires ok(*old(p),Some(w)),
        forall|j:int| 0 <= j < signals.len() ==> #[trigger] signals@[j] / 64 < old(p).marked.len(),
    ensures ok(*final(p),Some(w)), final(p).marked.len() == old(p).marked.len(),
        forall|i:int| 0 <= i <= u32::MAX && i / 64 < old(p).marked.len()
            ==> #[trigger] dirty(*final(p),i) == (dirty(*old(p),i) || signals@.contains(i as u32)),
{
    let mut j = 0;
    while j < signals.len()
        invariant
            j <= signals.len(), ok(*p,Some(w)), p.marked.len() == old(p).marked.len(),
            forall|k:int| 0 <= k < signals.len() ==> #[trigger] signals@[k] / 64 < p.marked.len(),
            forall|i:int| 0 <= i <= u32::MAX && i / 64 < p.marked.len()
                ==> #[trigger] dirty(*p,i) == (dirty(*old(p),i) ||
                    exists|k:int| 0 <= k < j && signals@[k] == i),
        decreases signals.len() - j
    {
        let ghost prev = *p;
        p.mark(signals[j]);
        assert forall|i:int| 0 <= i <= u32::MAX && i / 64 < p.marked.len() implies
            #[trigger] dirty(*p,i) == (dirty(*old(p),i) ||
                exists|k:int| 0 <= k < j+1 && signals@[k] == i) by {
            assert(dirty(*p,i) == (dirty(prev,i) || signals@[j as int] == i));
            if exists|k:int| 0 <= k < j+1 && signals@[k] == i {
                let k = choose|k:int| 0 <= k < j+1 && signals@[k] == i;
                if k < j { assert(dirty(prev,i)); }
            }
        }
        j += 1;
    }
}

spec fn callbacks(nested: Seq<Vec<u32>>, words: nat) -> bool {
    forall|j:int,k:int| 0 <= j < nested.len() && 0 <= k < nested[j].len()
        ==> #[trigger] nested[j]@[k] / 64 < words
}

/// The production sort chooses one particular order. This proof works for
/// every ordering of pending words. A pull observes the resolved member
/// value, including when another reader has already refreshed that member.
fn drain(p: &mut Pending, last: &mut Vec<Option<i64>>, now: &Vec<Option<i64>>,
         seen: u32, sum: i64, nested: &Vec<Vec<u32>>) -> (r:i64)
    requires ok(*old(p),None), seen <= 64 * old(p).marked.len(),
        callbacks(nested@,old(p).marked.len() as nat),
        seen <= now.len() <= u32::MAX, bounded(now@),
        old(last).len() == now.len(), bounded(old(last)@), sum == total(old(last)@),
        forall|i:int| 0 <= i < seen && #[trigger] old(last)@[i] != now@[i] ==> dirty(*old(p),i),
    ensures ok(*final(p),None), final(p).words.len() == 0,
        final(last)@ == now@, r == total(now@),
{
    let mut sum = sum;
    let mut round = 0;
    while !p.words.is_empty()
        invariant
            round <= nested.len(), callbacks(nested@,p.marked.len() as nat),
            ok(*p,None), seen <= 64 * p.marked.len(),
            seen <= now.len() <= u32::MAX, bounded(now@),
            last.len() == now.len(), bounded(last@), sum == total(last@),
            forall|i:int| 0 <= i < seen && #[trigger] last@[i] != now@[i] ==> dirty(*p,i),
        decreases nested.len() - round, p.words.len()
    {
        let ghost prior = *p;
        let ghost prev = last@;
        let (w,bits) = p.take();
        sum = apply_word(last,now,seen,w,bits,sum);
        if round < nested.len() {
            signal_during_refresh(p,w,&nested[round]);
            round += 1;
        } else {
            assert(bits & !bits == 0) by (bit_vector);
        }
        let ghost refreshed = *p;
        p.finish(w,bits);
        assert forall|i:int| 0 <= i < seen && #[trigger] last@[i] != now@[i] implies dirty(*p,i) by {
            assert(prev[i] != now@[i] && !included(w,bits,i));
            assert(dirty(prior,i));
            assert(dirty(refreshed,i));
        }
    }
    proof {
        empty_mask();
        assert forall|i:int| 0 <= i < seen implies #[trigger] last@[i] == now@[i] by {
            assert(!p.words@.contains((i/64) as u32));
            assert(p.marked@[i/64] == 0);
        }
    }
    let mut s = seen;
    while s < now.len() as u32
        invariant
            ok(*p,None), p.words.len() == 0,
            s <= now.len() <= u32::MAX, bounded(now@),
            last.len() == now.len(), bounded(last@), sum == total(last@),
            forall|i:int| 0 <= i < s ==> #[trigger] last@[i] == now@[i],
        decreases now.len() - s
    {
        sum = apply(last,now,s as usize,sum);
        s += 1;
    }
    assert(last@ =~= now@);
    sum
}

/// Start at the preceding publication. No caller-provided coverage, word
/// queue or deduplication assumption. Empty and newly allocated slots start
/// absent. Every valid sequence of edits produces the fresh fold and cache,
/// even with extra notifications during the pull. Reapply at each boundary.
fn repaired_batch(last: &mut Vec<Option<i64>>, now: &mut Vec<Option<i64>>,
                  seen: u32, sum: i64, edits: &Vec<Edit>, nested: &Vec<Vec<u32>>) -> (r:i64)
    requires seen <= old(last).len() <= u32::MAX, bounded(old(last)@), old(now)@ == old(last)@,
        forall|i:int| seen <= i < old(last).len() ==> #[trigger] old(last)@[i] == None::<i64>,
        sum == total(old(last)@), valid(edits@,old(last).len() as nat),
        callbacks(nested@, ((old(last).len()+63)/64) as nat),
    ensures
        final(last)@ == edited(old(last)@,edits@),
        final(now)@ == final(last)@, bounded(final(last)@),
        r == total(edited(old(last)@,edits@)),
{
    let mut p = Pending { marked:Vec::new(), words:Vec::new() };
    let n = last.len();
    // Equivalent to reserve + zero-initialization, without usize n+63 overflow.
    while p.marked.len() < pending::word_count(n as u32)
        invariant
            n == last.len() <= u32::MAX, p.words.len() == 0,
            p.marked.len() <= (n+63)/64,
            forall|i:int| 0 <= i < p.marked.len() ==> #[trigger] p.marked@[i] == 0,
        decreases (n+63)/64 - p.marked.len()
    {
        p.marked.push(0);
    }
    assert(ok(p,None));
    record(&mut p,now,seen,edits);
    drain(&mut p,last,now,seen,sum,nested)
}

/// An equal-valued return must contribute again when a pull has already
/// observed the absence. Exercise both publications and the intermediate
/// cache, including the case v == 0 where the sum alone cannot detect loss.
fn remove_and_restore(last: &mut Vec<Option<i64>>, now: &mut Vec<Option<i64>>,
                      sum:i64, s:u32, v:i64) -> (r:(i64,i64))
    requires s < old(last).len() <= u32::MAX, bounded(old(last)@), old(now)@ == old(last)@,
        old(last)@[s as int] == Some(v), sum == total(old(last)@),
    ensures r.0 == sum - v, r.1 == sum,
        final(last)@ == old(last)@, final(now)@ == old(now)@,
{
    let n = last.len() as u32;
    let mut remove = Vec::new();
    remove.push((s,None));
    let mut restore = Vec::new();
    restore.push((s,Some(v)));
    let quiet = Vec::new();
    let removed = repaired_batch(last,now,n,sum,&remove,&quiet);
    proof {
        reveal_with_fuel(edited,2);
        lemma_update(old(last)@,s as int,None);
        assert(last@ == old(last)@.update(s as int,None));
        assert(last@[s as int] == None::<i64>);
    }
    let restored = repaired_batch(last,now,n,removed,&restore,&quiet);
    assert(last@ =~= old(last)@);
    (removed,restored)
}

} // verus!
