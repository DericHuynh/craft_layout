//! Pending member notifications. A word stays marked during refresh, so a
//! nested notification on another lane must survive completion of the snapshot.
//! verus/map_folds.rs uses these same operations to verify batch repair.
#![allow(unexpected_cfgs)]

use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// ceil(n/64), including on targets where n+63 can overflow usize.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures r == (n + 63) / 64,
))]
pub(crate) fn word_count(n: u32) -> usize {
    (n / 64 + (n % 64 != 0) as u32) as usize
}

#[derive(Default)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct Pending {
    pub(crate) marked: Vec<u64>,
    // Only nonempty words. A million simultaneous edits enqueue 15,625
    // word indices, while a single edit still visits just one word.
    pub(crate) words: Vec<u32>,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Pending {
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires slot / 64 < old(self).marked.len(),
        ensures final(self).marked.len() == old(self).marked.len(),
            forall|active: Option<u32>| #[trigger] ok(*old(self), active) ==> ok(*final(self), active),
            forall|i: int| 0 <= i <= u32::MAX && i / 64 < old(self).marked.len()
                ==> #[trigger] dirty(*final(self), i) == (i == slot || dirty(*old(self), i)),
    ))]
    pub(crate) fn mark(&mut self, slot: u32) {
        let (w, bit) = crate::effect_bits::address(slot);
        #[cfg(verus_keep_ghost)]
        proof! { split_slot(slot); }
        let bits = self.marked[w as usize];
        self.marked[w as usize] = bits | bit;
        if bits == 0 {
            self.words.push(w);
        }
        #[cfg(verus_keep_ghost)]
        proof! { mark_preserves(*old(self), *self, slot, w); }
    }

    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        requires ok(*old(self), None), old(self).words.len() > 0,
        ensures ok(*final(self), Some(r.0)),
            final(self).marked@ == old(self).marked@,
            final(self).words.len() + 1 == old(self).words.len(),
            r.0 < final(self).marked.len(), r.1 == final(self).marked@[r.0 as int],
    ))]
    pub(crate) fn take(&mut self) -> (u32, u64) {
        let w = self.words.pop().unwrap();
        #[cfg(verus_keep_ghost)]
        proof! {
            let old_words = old(self).words@;
            assert forall|i:int| 0 <= i < self.marked.len() implies
                (#[trigger] self.marked@[i] != 0 <==>
                    self.words@.contains(i as u32) || w == i) by {
                let v = i as u32;
                if old_words.contains(v) {
                    let j = choose|j:int| 0 <= j < old_words.len() && old_words[j] == v;
                    if j < self.words.len() { assert(self.words@[j] == v); }
                }
                if self.words@.contains(v) {
                    let j = choose|j:int| 0 <= j < self.words.len() && self.words@[j] == v;
                    assert(old_words[j] == v);
                }
                assert(old_words[old_words.len()-1] == w);
            }
            assert(!self.words@.contains(w)) by {
                if self.words@.contains(w) {
                    let j = choose|j:int| 0 <= j < self.words.len() && self.words@[j] == w;
                    assert(old_words[j] != old_words[old_words.len()-1]);
                }
            }
        }
        (w, self.marked[w as usize])
    }

    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires ok(*old(self), Some(w)), w < old(self).marked.len(),
        ensures ok(*final(self), None), final(self).marked.len() == old(self).marked.len(),
            final(self).words.len() == old(self).words.len() +
                (if old(self).marked@[w as int] & !snapshot == 0 { 0int } else { 1int }),
            forall|i:int| 0 <= i <= u32::MAX && i / 64 < old(self).marked.len() ==>
                (#[trigger] dirty(*final(self), i) <==>
                    dirty(*old(self), i) && !included(w, snapshot, i)),
    ))]
    pub(crate) fn finish(&mut self, w: u32, snapshot: u64) {
        let rest = self.marked[w as usize] & !snapshot;
        self.marked[w as usize] = rest;
        if rest != 0 {
            self.words.push(w);
        }
        #[cfg(verus_keep_ghost)]
        proof! { finish_preserves(*old(self), *self, w, snapshot); }
    }
}

#[cfg(verus_keep_ghost)]
verus! {

use crate::effect_bits::{set, append_unique};

pub(crate) open spec fn dirty(p: Pending, i: int) -> bool {
    set(p.marked@[i / 64], (i % 64) as u32)
}

pub(crate) open spec fn included(w: u32, bits: u64, i: int) -> bool {
    i / 64 == w && set(bits, (i % 64) as u32)
}

/// The active word is off the stack while its snapshot is being refreshed.
/// Reordering the stack between runs does not change this invariant.
pub(crate) open spec fn ok(p: Pending, active: Option<u32>) -> bool {
    &&& p.marked.len() <= 0x0400_0000
    &&& forall|j:int| 0 <= j < p.words.len() ==> #[trigger] p.words@[j] < p.marked.len()
    &&& p.words@.no_duplicates()
    &&& forall|i:int| 0 <= i < p.marked.len() ==>
        (#[trigger] p.marked@[i] != 0 <==>
            p.words@.contains(i as u32) || active == Some(i as u32))
    &&& match active {
        None => true,
        Some(w) => w < p.marked.len() && !p.words@.contains(w),
    }
}

proof fn split_slot(s:u32)
    ensures s >> 6 == s / 64, s & 63 == s % 64,
{
    assert(s >> 6 == s / 64 && s & 63 == s % 64) by (bit_vector);
}

proof fn mark_preserves(p: Pending, q: Pending, slot:u32, w:u32)
    requires w == slot / 64, w < p.marked.len(), slot & 63 == slot % 64,
        q.marked@ == p.marked@.update(w as int, p.marked@[w as int] | (1u64 << (slot & 63))),
        q.words@ == (if p.marked@[w as int] == 0 { p.words@.push(w) } else { p.words@ }),
    ensures forall|a:Option<u32>| #[trigger] ok(p,a) ==> ok(q,a),
        forall|i:int| 0 <= i <= u32::MAX && i / 64 < p.marked.len()
            ==> #[trigger] dirty(q,i) == (i == slot || dirty(p,i)),
{
    let b = p.marked@[w as int];
    let lane = slot & 63;
    assert(b | (1u64 << lane) != 0) by (bit_vector) requires lane < 64;
    assert forall|i:int| 0 <= i <= u32::MAX && i / 64 < p.marked.len()
            implies #[trigger] dirty(q,i) == (i == slot || dirty(p,i)) by {
        if i / 64 == w {
            let j = (i % 64) as u32;
            assert((((b | (1u64 << lane)) >> j) & 1 == 1) <==> ((b >> j) & 1 == 1 || j == lane))
                by (bit_vector) requires j < 64, lane < 64;
            if j == lane { assert(i == slot); }
        }
    }
    assert forall|a:Option<u32>| #[trigger] ok(p,a) implies ok(q,a) by {
        if b == 0 {
            assert(!p.words@.contains(w));
            append_unique(p.words@,w);
        }
        assert forall|i:int| 0 <= i < q.marked.len() implies
            (#[trigger] q.marked@[i] != 0 <==>
                q.words@.contains(i as u32) || a == Some(i as u32)) by {
            assert(p.marked@[i] != 0 <==> p.words@.contains(i as u32) || a == Some(i as u32));
        }
    }
}

proof fn finish_preserves(p: Pending, q: Pending, w:u32, snapshot:u64)
    requires ok(p,Some(w)), w < p.marked.len(),
        q.marked@ == p.marked@.update(w as int, p.marked@[w as int] & !snapshot),
        q.words@ == (if p.marked@[w as int] & !snapshot != 0 { p.words@.push(w) } else { p.words@ }),
    ensures ok(q,None),
        forall|i:int| 0 <= i <= u32::MAX && i / 64 < p.marked.len() ==>
            (#[trigger] dirty(q,i) <==> dirty(p,i) && !included(w,snapshot,i)),
{
    let b = p.marked@[w as int];
    if b & !snapshot != 0 { append_unique(p.words@,w); }
    assert forall|i:int| 0 <= i < q.marked.len() implies
        (#[trigger] q.marked@[i] != 0 <==> q.words@.contains(i as u32)) by {
        assert(p.marked@[i] != 0 <==> p.words@.contains(i as u32) || w == i as u32);
    }
    assert forall|i:int| 0 <= i <= u32::MAX && i / 64 < p.marked.len() implies
        (#[trigger] dirty(q,i) <==> dirty(p,i) && !included(w,snapshot,i)) by {
        if i / 64 == w {
            let j = (i % 64) as u32;
            assert((((b & !snapshot) >> j) & 1 == 1) <==>
                ((b >> j) & 1 == 1 && (snapshot >> j) & 1 != 1)) by (bit_vector) requires j < 64;
        }
    }
}

} // verus!

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_coalesces_its_snapshot_but_requeues_new_lanes() {
        let mut p = Pending::default();
        p.marked.resize(word_count(129), 0);
        for s in [63, 0, 63] {
            p.mark(s);
        }
        let (w, bits) = p.take();
        assert_eq!((w, bits), (0, 1 | 1 << 63));
        // A nested pull signals both snapshot lanes again, plus new lanes
        // on the active word and two other words.
        for s in [0, 64, 63, 1, 128, 64, 62, 62] {
            p.mark(s);
        }
        p.finish(w, bits);
        let mut slots = Vec::new();
        while !p.words.is_empty() {
            let (w, bits) = p.take();
            crate::visit_bits(w, bits, |s| slots.push(s));
            p.finish(w, bits);
        }
        slots.sort_unstable();
        assert_eq!(slots, [1, 62, 64, 128]);
        assert_eq!(p.marked, [0, 0, 0]);
    }
}
