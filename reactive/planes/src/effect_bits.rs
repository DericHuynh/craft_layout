//! Word operations used by invalidation and packed effect delivery.
//! The shipped Verus root checks these functions in the runtime source.
#![allow(unexpected_cfgs)]
#[cfg(verus_keep_ghost)]
use vstd::{prelude::*, std_specs::bits::*};
use alloc::vec::Vec;

// Indices of the mark planes touched here. Keep the constants shared with
// Marks so the checked block operations write the runtime's actual planes.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const DIRTY: usize = 0;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const CHECK: usize = 1;
/// An effect to look at in the flush.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const PENDING: usize = 4;
/// A disposed slot, skipped even if already in the pending queue. Dead
/// readable cells also have DIRTY and CHECK set (never both otherwise).
/// Effects look clean so an in-flight snapshot has nothing to deliver.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const DEAD: usize = 7;

/// The same address is used to mark an individual reader and to enqueue
/// it again on retry. It is the inverse of the packed visitor's slot.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures r.0 == s >> 6, r.0 <= 0x03ff_ffff,
        r.1 == 1u64 << (s & 63u32), r.1 != 0,
        s & 63u32 < 64, slot(r.0, s & 63u32) == s,
))]
pub(crate) fn address(s: u32) -> (u32, u64) {
    #[cfg(verus_keep_ghost)]
    proof! {
        assert((s >> 6) <= 0x03ff_ffff && (s & 63u32) < 64 &&
            1u64 << (s & 63u32) != 0 && ((s >> 6) << 6 | (s & 63u32)) == s)
            by(bit_vector);
    }
    (s >> 6, 1u64 << (s & 63))
}

/// Single-edge fast path. A possible change already has a turn when
/// promoted to dirty. Other lanes and all auxiliary marks are preserved.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(fresh =>
    requires exists|i:u32| i < 64 && bit == 1u64 << i,
    ensures ({
        let t = transition(old(b)[DIRTY as int], old(b)[CHECK as int], bit, changed);
        &&& final(b)[DIRTY as int] == t.0
        &&& final(b)[CHECK as int] == t.1
        &&& t.2 == (if fresh { bit } else { 0u64 })
        &&& forall|j:int| 2 <= j < 8 ==> #[trigger] final(b)[j] == old(b)[j]
    }),
))]
pub(crate) fn raise_one(b: &mut [u64; 8], bit: u64, changed: bool) -> bool {
    #[cfg(verus_keep_ghost)]
    proof! {
        let i = choose|i:u32| i < 64 && bit == 1u64 << i;
        single_mask(b[DIRTY as int], b[CHECK as int], bit, i, changed);
    }
    if b[DIRTY] & bit != 0 { return false; }
    let was_check = b[CHECK] & bit != 0;
    if changed {
        b[DIRTY] |= bit;
        b[CHECK] &= !bit;
    } else if was_check {
        return false;
    } else {
        b[CHECK] |= bit;
    }
    !was_check
}

/// A queued flag covers both visible families and families temporarily
/// deferred by the round limit. Further writes must not insert the latter
/// while a binding round is in progress.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures *final(queued),
        final(pending)@ == (if *old(queued) { old(pending)@ } else { old(pending)@.push(f) }),
))]
pub(crate) fn enqueue_family(queued: &mut bool, pending: &mut Vec<u32>, f: u32) {
    if !*queued {
        *queued = true;
        pending.push(f);
    }
}

/// Called from DeferredEffects::drop on normal return and unwind.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures final(pending)@ == old(pending)@ + old(deferred)@, final(deferred)@.len() == 0,
))]
pub(crate) fn restore_families(pending: &mut Vec<u32>, deferred: &mut Vec<u32>) {
    pending.append(deferred);
}

/// Index a word on its first pending lane only. More lanes, including
/// retries on unwind, union into its mask without duplicating the index.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires bits != 0,
    ensures final(b)[PENDING as int] == old(b)[PENDING as int] | bits,
        final(b)[PENDING as int] != 0,
        forall|j:int| 0 <= j < 8 && j != PENDING ==> #[trigger] final(b)[j] == old(b)[j],
        final(words)@ == (if old(b)[PENDING as int] == 0 { old(words)@.push(word) } else { old(words)@ }),
        indexed(word, old(b)[PENDING as int], old(words)@) ==>
            indexed(word, final(b)[PENDING as int], final(words)@),
        forall|w:u32| w != word ==> #[trigger] final(words)@.contains(w) == old(words)@.contains(w),
))]
pub(crate) fn pend_word(b: &mut [u64; 8], words: &mut Vec<u32>, word: u32, bits: u64) {
    #[cfg(verus_keep_ghost)]
    proof! {
        let p = b[PENDING as int];
        assert(p | bits != 0) by (bit_vector) requires bits != 0;
        if p == 0 { append_unique(words@, word); }
    }
    if b[PENDING] == 0 { words.push(word); }
    b[PENDING] |= bits;
}

/// Snapshot and clear *all* queued lanes, including those disposed after
/// enqueue. Writes performed by callbacks start from an empty pending word.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(bits =>
    ensures final(b)[PENDING as int] == 0,
        forall|j:int| 0 <= j < 8 && j != PENDING ==> #[trigger] final(b)[j] == old(b)[j],
        bits == old(b)[PENDING as int] & !old(b)[DEAD as int],
        forall|i:u32| i < 64 ==> #[trigger] set(bits, i) ==
            (set(old(b)[PENDING as int], i) && !set(old(b)[DEAD as int], i)),
))]
pub(crate) fn take_pending(b: &mut [u64; 8]) -> u64 {
    let pending = b[PENDING];
    b[PENDING] = 0;
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|i:u32| i < 64 implies #[trigger] set(pending & !b[DEAD as int], i) ==
            (set(pending, i) && !set(b[DEAD as int], i)) by {
            live_snapshot(pending, b[DEAD as int], i);
        }
    }
    pending & !b[DEAD]
}

/// Return the dirty and check planes and the readers newly needing a turn.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures r == transition(dirty, check, readers, changed),
))]
pub(crate) fn raise(dirty: u64, check: u64, readers: u64, changed: bool) -> (u64, u64, u64) {
    let new = readers & !dirty;
    let clean = new & !check;
    if changed {
        (dirty | new, check & !new, clean)
    } else {
        (dirty, check | clean, clean)
    }
}

/// A nonempty mask yields its lowest slot and the remaining work.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires bits != 0,
    ensures r.0 < 64, set(bits, r.0), r.1 < bits,
        r.1 == bits & !(1u64 << r.0),
        forall|i:u32| i < r.0 ==> !set(bits, i),
))]
pub(crate) fn pop(bits: u64) -> (u32, u64) {
    let low = bits.trailing_zeros();
    #[cfg(verus_keep_ghost)]
    proof! { clear_low(bits, low); }
    (low, bits & (bits - 1))
}

/// Thread the callback by reference. The checked fold itself computes the
/// slot, calls the visitor and advances the pending mask. No runtime trace.
#[inline]
pub(crate) fn visit_bits(word: u32, bits: u64, mut visit: impl FnMut(u32)) {
    fold_bits(word, bits, &mut visit, |f, slot| { f(slot); f });
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires word <= 0x03ff_ffff,
        forall|s:S, i:u32| i < 64 && set(input,i) ==> #[trigger] visit.requires((s,slot(word,i))),
    ensures exists|seen:Seq<u32>, states:Seq<S>|
        scan(word, input, seen) && calls(visit, start, result, seen, states),
))]
pub(crate) fn fold_bits<S, F: Fn(S,u32) -> S>(word: u32, input: u64, start: S, visit: F) -> S {
    let mut bits = input;
    let mut state = start;
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost mut seen = Seq::<u32>::empty();
        let ghost mut states = seq![start];
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            word <= 0x03ff_ffff,
            forall|s:S, i:u32| i < 64 && set(input,i) ==> #[trigger] visit.requires((s,slot(word,i))),
            calls(visit, start, state, seen, states),
            forall|i:u32| i < 64 ==> (set(input,i) <==> seen.contains(slot(word,i)) || set(bits,i)),
            forall|j:int| 0 <= j < seen.len() ==> #[trigger] seen[j] >> 6 == word && set(input, seen[j] & 63u32),
            forall|j:int,k:int| 0 <= j < k < seen.len() ==> seen[j] < seen[k],
            forall|j:int,i:u32| 0 <= j < seen.len() && i < 64 && set(bits,i) ==> seen[j] < slot(word,i),
        decreases bits,
    ))]
    while bits != 0 {
        let (low, rest) = pop(bits);
        let next = word << 6 | low;
        #[cfg(verus_keep_ghost)]
        proof! { assert(visit.requires((state,slot(word,low)))); }
        state = visit(state, next);
        #[cfg(verus_keep_ghost)]
        proof! {
            let prev = seen;
            seen = seen.push(next);
            states = states.push(state);
            slot_parts(word, low);
            assert forall|j:int| 0 <= j < seen.len() implies
                #[trigger] visit.ensures((states[j],seen[j]), states[j+1]) by {
                if j < prev.len() { assert(seen[j] == prev[j]); }
            }
            assert forall|i:u32| i < 64 implies
                (set(input,i) <==> seen.contains(slot(word,i)) || set(rest,i)) by {
                removed(bits, low, i);
                slot_parts(word, i);
                if seen.contains(slot(word,i)) {
                    let j = choose|j:int| 0 <= j < seen.len() && seen[j] == slot(word,i);
                    if j < prev.len() { assert(prev[j] == slot(word,i)); }
                }
                if prev.contains(slot(word,i)) {
                    let j = choose|j:int| 0 <= j < prev.len() && prev[j] == slot(word,i);
                    assert(seen[j] == slot(word,i));
                }
                assert(seen[prev.len() as int] == next);
            }
            assert forall|j:int,i:u32| 0 <= j < seen.len() && i < 64 && set(rest,i)
                implies seen[j] < slot(word,i) by {
                removed(bits, low, i);
                if j == prev.len() { slot_order(word, word, low, i); }
            }
        }
        bits = rest;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|i:u32| i < 64 implies !set(bits,i) by {
            assert((0u64 >> i) & 1u64 == 0) by(bit_vector) requires i < 64;
        }
        assert(scan(word, input, seen));
        assert(calls(visit, start, state, seen, states));
    }
    state
}

#[cfg(verus_keep_ghost)]
verus! {
broadcast use axiom_u64_trailing_zeros;

pub open spec fn set(word: u64, i: u32) -> bool {
    ((word >> i) & 1u64) == 1
}

pub open spec fn transition(d: u64, c: u64, r: u64, changed: bool) -> (u64, u64, u64) {
    let new = r & !d;
    let clean = new & !c;
    if changed { (d | new, c & !new, clean) } else { (d, c | clean, clean) }
}

proof fn single_mask(d:u64, c:u64, bit:u64, i:u32, changed:bool)
    requires i < 64, bit == 1u64 << i,
    ensures ({
        let t = transition(d, c, bit, changed);
        let clean = d & bit == 0 && c & bit == 0;
        &&& t.0 == (if d & bit == 0 && changed { d | bit } else { d })
        &&& t.1 == (if d & bit != 0 { c } else if changed { c & !bit }
                        else if clean { c | bit } else { c })
        &&& t.2 == (if clean { bit } else { 0u64 })
    }),
{
    assert(
        ((d & bit != 0) ==> (bit & !d == 0 && d | (bit & !d) == d && c & !(bit & !d) == c))
        && ((d & bit == 0) ==> (bit & !d == bit))
        && ((d & bit != 0 || c & bit != 0) ==> (bit & !d & !c == 0 && c | (bit & !d & !c) == c))
        && ((d & bit == 0 && c & bit == 0) ==> (bit & !d & !c == bit))
    ) by(bit_vector) requires i < 64, bit == 1u64 << i;
}

pub(crate) open spec fn indexed(word:u32, pending:u64, words:Seq<u32>) -> bool {
    words.no_duplicates() && words.contains(word) == (pending != 0)
}

pub(crate) proof fn append_unique(words:Seq<u32>, word:u32)
    ensures words.no_duplicates() && !words.contains(word) ==> words.push(word).no_duplicates(),
        forall|w:u32| #[trigger] words.push(word).contains(w) == (w == word || words.contains(w)),
{
    let added = words.push(word);
    if words.no_duplicates() && !words.contains(word) {
        assert forall|j:int, k:int| 0 <= j < added.len() && 0 <= k < added.len() && j != k
            implies added[j] != added[k] by {
            if j == words.len() { assert(words.contains(words[k])); }
            if k == words.len() { assert(words.contains(words[j])); }
        }
    }
    assert forall|w:u32| #[trigger] added.contains(w) == (w == word || words.contains(w)) by {
        if added.contains(w) {
            let j = choose|j:int| 0 <= j < added.len() && added[j] == w;
            if j < words.len() { assert(words[j] == w); }
        }
        if words.contains(w) {
            let j = choose|j:int| 0 <= j < words.len() && words[j] == w;
            assert(added[j] == w);
        }
        assert(added[words.len() as int] == word);
    }
}

// Independent scalar contract for each of the 64 lanes. Includes lanes
// with both flags set (disposed sources), which must stay untouched.
pub(crate) proof fn pointwise(d: u64, c: u64, r: u64, changed: bool, i: u32)
    requires i < 64,
    ensures ({
        let next = transition(d,c,r,changed);
        let hit = set(r,i) && !set(d,i);
        &&& set(next.0,i) == (set(d,i) || (hit && changed))
        &&& set(next.1,i) == (if hit { !changed } else { set(c,i) })
        &&& set(next.2,i) == (hit && !set(c,i))
    }),
{
    assert(
        (((d | (r & !d)) >> i) & 1 == 1 <==> (d >> i) & 1 == 1 || (r >> i) & 1 == 1)
        && (((c & !(r & !d)) >> i) & 1 == 1 <==>
            (c >> i) & 1 == 1 && !((r >> i) & 1 == 1 && (d >> i) & 1 != 1))
        && (((c | (r & !d & !c)) >> i) & 1 == 1 <==>
            (c >> i) & 1 == 1 || ((r >> i) & 1 == 1 && (d >> i) & 1 != 1))
        && (((r & !d & !c) >> i) & 1 == 1 <==>
            (r >> i) & 1 == 1 && (d >> i) & 1 != 1 && (c >> i) & 1 != 1)
    ) by (bit_vector) requires i < 64;
}

proof fn clear_low(bits: u64, low: u32)
    requires bits != 0, low == u64_trailing_zeros(bits),
    ensures (bits & ((bits - 1) as u64)) < bits,
        (bits & ((bits - 1) as u64)) == bits & !(1u64 << low),
{
    let lower = bits & (((1u64 << low) - 1) as u64);
    if lower != 0 {
        let i = u64_trailing_zeros(lower);
        assert(i < low && ((bits >> i) & 1) == 1) by (bit_vector)
            requires low < 64, i < 64, (lower >> i) & 1 == 1,
                lower == bits & (((1u64 << low) - 1) as u64);
        assert((bits >> i) & 1 == 0);
    }
    assert((bits & ((bits - 1) as u64)) < bits) by (bit_vector) requires bits > 0;
    assert((bits & ((bits - 1) as u64)) == bits & !(1u64 << low)) by (bit_vector)
        requires low < 64, (bits >> low) & 1 == 1, lower == 0,
            lower == bits & (((1u64 << low) - 1) as u64);
}

/// The fast return for a wholly dirty group is an identity. A sum
/// rebuilding its GENERAL flags sees exactly the previously clean or
/// checked lanes on a confirmed write.
proof fn caller_masks(d: u64, c: u64, r: u64, changed: bool)
    ensures
        r & !d == 0 ==> transition(d,c,r,changed) == (d,c,0u64),
        changed ==> transition(d,c,r,changed).0 & !d == r & !d,
{
    assert((d | (r & !d)) & !d == r & !d) by (bit_vector);
    if r & !d == 0 {
        assert((d | 0u64) == d && (c & !0u64) == c &&
            (0u64 & !c) == 0 && (c | 0u64) == c) by (bit_vector);
    }
}

/// Resolving a possible change cannot queue any of the same readers
/// a second time. Additional readers still get their own turns.
proof fn promote(d: u64, c: u64, r: u64, confirmed: u64)
    ensures ({
        let first = transition(d,c,r,false);
        let next = transition(first.0, first.1, confirmed,true);
        &&& next.2 & r == 0
        &&& first.2 | next.2 == (r | confirmed) & !d & !c
        &&& next.0 == d | confirmed
        &&& next.1 == (c | (r & !d)) & !(confirmed & !d)
    }),
{
    assert((confirmed & !d & !(c | (r & !d & !c))) & r == 0
        && (r & !d & !c) | (confirmed & !d & !(c | (r & !d & !c))) == (r | confirmed) & !d & !c
        && d | (confirmed & !d) == d | confirmed
        && (c | (r & !d & !c)) & !(confirmed & !d) == (c | (r & !d)) & !(confirmed & !d)
    ) by (bit_vector);
}

/// A round visits the live subset of the snapshot, regardless of the
/// order in which these slots entered the pending queue.
proof fn live_snapshot(pending: u64, dead: u64, i: u32)
    requires i < 64,
    ensures set(pending & !dead, i) == (set(pending, i) && !set(dead, i)),
{
    assert((((pending & !dead) >> i) & 1 == 1)
        <==> ((pending >> i) & 1 == 1 && (dead >> i) & 1 != 1))
        by (bit_vector) requires i < 64;
}

proof fn removed(bits: u64, low: u32, i: u32)
    requires low < 64, i < 64,
    ensures set(bits & !(1u64 << low), i) == (i != low && set(bits, i)),
{
    assert((((bits & !(1u64 << low)) >> i) & 1 == 1)
        <==> (i != low && (bits >> i) & 1 == 1))
        by (bit_vector) requires low < 64, i < 64;
}

pub(crate) open spec fn slot(word:u32, i:u32) -> u32 {
    word << 6 | i
}

proof fn slot_parts(word:u32, i:u32)
    requires word <= 0x03ff_ffff, i < 64,
    ensures slot(word,i) >> 6 == word, slot(word,i) & 63u32 == i,
{
    assert(((word << 6 | i) >> 6) == word && (word << 6 | i) & 63u32 == i)
        by(bit_vector) requires word <= 0x03ff_ffff, i < 64;
}

/// The scalar reference visits each selected lane exactly once. Ordering
/// is on full slot numbers, including when bit 63 is set on the last word.
pub(crate) open spec fn scan(word:u32, bits:u64, seen:Seq<u32>) -> bool {
    &&& forall|i:u32| i < 64 ==> (seen.contains(slot(word,i)) <==> set(bits,i))
    &&& forall|j:int| 0 <= j < seen.len() ==> #[trigger] seen[j] >> 6 == word && set(bits, seen[j] & 63u32)
    &&& forall|j:int,k:int| 0 <= j < k < seen.len() ==> seen[j] < seen[k]
}

/// The accumulator goes through the visitor's actual postcondition at
/// every step. No purity, commutativity or order independence is needed.
#[verifier::prophetic]
pub(crate) open spec fn calls<S, F: Fn(S,u32) -> S>(
    visit:F, start:S, end:S, seen:Seq<u32>, states:Seq<S>,
) -> bool {
    &&& states.len() == seen.len() + 1
    &&& states[0] == start
    &&& states[seen.len() as int] == end
    &&& forall|j:int| 0 <= j < seen.len() ==> #[trigger] visit.ensures((states[j],seen[j]), states[j+1])
}

/// Different pending words are sorted by drain_words. Their slot ranges
/// are disjoint and ordered, including the final representable u32 slot.
proof fn slot_order(a:u32, b:u32, i:u32, j:u32)
    requires a <= b, b <= 0x03ff_ffff, i < 64, j < 64, a < b || i < j,
    ensures ((a << 6) | i) < ((b << 6) | j),
{
    assert(((a << 6) | i) < ((b << 6) | j)) by(bit_vector)
        requires a <= b, b <= 0x03ff_ffff, i < 64, j < 64, a < b || i < j;
}
}

#[cfg(test)]
mod tests {
    use crate::visit_bits;

    // Exercise the actual callback loop at both ends of the slot range.
    #[test]
    fn packed_visits_match_a_scalar_scan() {
        for word in [0u32, 1, 17, u32::MAX >> 6] {
            for bits in [0, 1, 1 << 63, 0x8100_0000_0000_0081, 0xaaaa_5555_aaaa_5555, u64::MAX] {
                let mut expected = (0..64)
                    .filter(|&lane| bits & (1u64 << lane) != 0)
                    .map(|lane| word * 64 + lane);
                visit_bits(word, bits, |slot| assert_eq!(expected.next(), Some(slot)));
                assert_eq!(expected.next(), None);
            }
        }
    }
}
