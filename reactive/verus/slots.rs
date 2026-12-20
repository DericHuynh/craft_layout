//! A stale id never answers.
//!
//! The model is the engine's slot tables for scopes and handlers
//! (`src/scope.rs`: `open_scope`, `stop_scope`, `free_ended`, `handler`):
//! an id is a slot and the slot's generation when it was issued; a slot is
//! live, ended (its memory not yet freed), free for reuse, or retired. An
//! id answers (`answers`) while its slot is live at its generation.
//! Ending a slot stops it answering; freeing it bumps its generation and
//! offers it again, unless the bumped generation is `u32::MAX`, which
//! retires it (no id is ever issued with `u32::MAX`). A handler's slot ends
//! and is freed in one step.
//!
//! Proved, over every sequence of `issue`, `end` and `free`:
//!
//! - `wf` is kept: each issued id's generation is at most its slot's, equal
//!   exactly for the slot's current id, which only a live or ended slot
//!   has; the free list holds distinct free slots, each below the last
//!   generation;
//! - `lemma_only_the_current_id_answers`: an issued id that answers is its
//!   slot's current id, so once its slot ends no id issued before answers
//!   again, whatever later reuses the slot.
use vstd::prelude::*;

verus! {

pub const LIVE: u8 = 0;
pub const ENDED: u8 = 1;
pub const FREE: u8 = 2;
pub const RETIRED: u8 = 3;

pub struct Slots {
    pub generation: Vec<u32>,
    pub state: Vec<u8>,
    pub free: Vec<u32>,
    /// Every id issued, in order: (slot, generation).
    pub issued: Ghost<Seq<(int, int)>>,
    /// Per slot, the index in `issued` of its current id, if it has one.
    pub current: Ghost<Seq<Option<int>>>,
}

impl Slots {
    pub open spec fn answers(&self, id: (int, int)) -> bool {
        0 <= id.0 < self.state@.len() && self.state@[id.0] == LIVE && self.generation@[id.0] as int == id.1
    }

    pub open spec fn wf(&self) -> bool {
        let n = self.state@.len();
        &&& self.generation@.len() == n
        &&& self.current@.len() == n
        &&& n < u32::MAX
        // A slot has a current id exactly while live or ended.
        &&& forall|s: int| 0 <= s < n ==> (self.current@[s] is Some <==> (self.state@[s] == LIVE || self.state@[s] == ENDED))
        &&& forall|s: int| 0 <= s < n ==> self.state@[s] <= RETIRED
        // Below the last generation unless retired.
        &&& forall|s: int| 0 <= s < n && self.state@[s] != RETIRED ==> self.generation@[s] < u32::MAX
        &&& forall|s: int| #![trigger self.current@[s]] 0 <= s < n && self.current@[s] is Some ==> {
            let k = self.current@[s]->Some_0;
            0 <= k < self.issued@.len() && self.issued@[k].0 == s
        }
        // Each issued id: its slot exists; its generation is the slot's
        // exactly when it is the current id, else lower.
        &&& forall|k: int| #![trigger self.issued@[k]] 0 <= k < self.issued@.len() ==> {
            let (s, g) = self.issued@[k];
            &&& 0 <= s < n
            &&& 0 <= g
            &&& (self.current@[s] == Some(k) ==> g == self.generation@[s] as int)
            &&& (self.current@[s] != Some(k) ==> g < self.generation@[s] as int)
        }
        // The free list: distinct free slots.
        &&& forall|i: int| #![trigger self.free@[i]] 0 <= i < self.free@.len() ==> {
            let s = self.free@[i] as int;
            0 <= s < n && self.state@[s] == FREE
        }
        &&& forall|i: int, j: int| 0 <= i < j < self.free@.len() ==> self.free@[i] != self.free@[j]
        &&& forall|s: int| 0 <= s < n && self.state@[s] == FREE ==> self.free@.contains(s as u32)
    }

    pub fn new() -> (out: Self)
        ensures out.wf(), out.issued@.len() == 0, out.state@.len() == 0,
    {
        Slots { generation: Vec::new(), state: Vec::new(), free: Vec::new(), issued: Ghost(Seq::empty()), current: Ghost(Seq::empty()) }
    }

    /// A new id: a free slot's, else a new slot's.
    pub fn issue(&mut self) -> (id: (u32, u32))
        requires old(self).wf(), old(self).state@.len() < u32::MAX - 1,
        ensures
            final(self).wf(),
            final(self).issued@ == old(self).issued@.push((id.0 as int, id.1 as int)),
            final(self).answers((id.0 as int, id.1 as int)),
            final(self).state@.len() <= old(self).state@.len() + 1,
            final(self).current@[id.0 as int] == Some(old(self).issued@.len() as int),
            forall|t: int| 0 <= t < old(self).state@.len() && t != id.0 as int ==> final(self).current@[t] == old(self).current@[t],
    {
        let ghost k = self.issued@.len() as int;
        if self.free.len() > 0 {
            let s = self.free.pop().unwrap();
            let ghost before = old(self).free@;
            proof {
                assert(before[before.len() - 1] == s);
                assert forall|i: int| 0 <= i < self.free@.len() implies self.free@[i] != s by {
                    assert(self.free@[i] == before[i]);
                }
            }
            self.state.set(s as usize, LIVE);
            let g = self.generation[s as usize];
            proof {
                self.issued@ = self.issued@.push((s as int, g as int));
                self.current@ = self.current@.update(s as int, Some(k));
                assert forall|t: int| 0 <= t < self.state@.len() && self.state@[t] == FREE implies self.free@.contains(t as u32) by {
                    assert(t != s as int);
                    assert(before.contains(t as u32));
                    let i = choose|i: int| 0 <= i < before.len() && before[i] == t as u32;
                    assert(i != before.len() - 1);
                    assert(self.free@[i] == t as u32);
                }
                assert forall|j: int| #![trigger self.issued@[j]] 0 <= j < self.issued@.len() implies {
                    let (t, h) = self.issued@[j];
                    &&& 0 <= t < self.state@.len()
                    &&& 0 <= h
                    &&& (self.current@[t] == Some(j) ==> h == self.generation@[t] as int)
                    &&& (self.current@[t] != Some(j) ==> h < self.generation@[t] as int)
                } by {
                    if j < k {
                        assert(self.issued@[j] == old(self).issued@[j]);
                        let (t, h) = self.issued@[j];
                        if t == s as int {
                            // The slot was free: it had no current id.
                            assert(old(self).current@[t] is None);
                        }
                    }
                }
            }
            (s, g)
        } else {
            let s = self.state.len() as u32;
            self.state.push(LIVE);
            self.generation.push(0);
            proof {
                self.issued@ = self.issued@.push((s as int, 0));
                self.current@ = self.current@.push(Some(k));
                assert forall|j: int| #![trigger self.issued@[j]] 0 <= j < self.issued@.len() implies {
                    let (t, h) = self.issued@[j];
                    &&& 0 <= t < self.state@.len()
                    &&& 0 <= h
                    &&& (self.current@[t] == Some(j) ==> h == self.generation@[t] as int)
                    &&& (self.current@[t] != Some(j) ==> h < self.generation@[t] as int)
                } by {
                    if j < k {
                        assert(self.issued@[j] == old(self).issued@[j]);
                    }
                }
                assert forall|t: int| 0 <= t < self.state@.len() && self.state@[t] == FREE implies self.free@.contains(t as u32) by {
                    assert(t < s as int);
                }
            }
            (s, 0)
        }
    }

    /// The slot's id stops answering (its scope ended; its memory is freed
    /// later).
    pub fn end(&mut self, s: u32)
        requires old(self).wf(), (s as int) < old(self).state@.len(), old(self).state@[s as int] == LIVE,
        ensures final(self).wf(), final(self).issued@ == old(self).issued@,
            forall|id: (int, int)| id.0 == s as int ==> !final(self).answers(id),
            final(self).state@.len() == old(self).state@.len(),
            final(self).state@[s as int] == ENDED,
    {
        self.state.set(s as usize, ENDED);
        proof {
            assert forall|t: int| 0 <= t < self.state@.len() && self.state@[t] == FREE implies self.free@.contains(t as u32) by {
                assert(t != s as int);
            }
        }
    }

    /// An ended slot's memory is freed: its generation moves on, and it is
    /// offered again unless that generation is the last.
    pub fn free(&mut self, s: u32)
        requires old(self).wf(), (s as int) < old(self).state@.len(), old(self).state@[s as int] == ENDED,
        ensures final(self).wf(), final(self).issued@ == old(self).issued@,
            final(self).state@.len() == old(self).state@.len(),
            final(self).current@[s as int] is None,
            forall|t: int| 0 <= t < old(self).state@.len() && t != s as int ==> final(self).current@[t] == old(self).current@[t],
    {
        let g = self.generation[s as usize] + 1;
        self.generation.set(s as usize, g);
        proof {
            self.current@ = self.current@.update(s as int, None);
        }
        if g != u32::MAX {
            self.state.set(s as usize, FREE);
            proof {
                assert(!old(self).free@.contains(s));
            }
            self.free.push(s);
            proof {
                assert forall|i: int, j: int| 0 <= i < j < self.free@.len() implies self.free@[i] != self.free@[j] by {
                    if j == self.free@.len() - 1 {
                        assert(old(self).free@.contains(self.free@[i]));
                    }
                }
                assert forall|t: int| 0 <= t < self.state@.len() && self.state@[t] == FREE implies self.free@.contains(t as u32) by {
                    if t == s as int {
                        assert(self.free@[self.free@.len() - 1] == s);
                    } else {
                        assert(old(self).free@.contains(t as u32));
                        let i = choose|i: int| 0 <= i < old(self).free@.len() && old(self).free@[i] == t as u32;
                        assert(self.free@[i] == t as u32);
                    }
                }
            }
        } else {
            self.state.set(s as usize, RETIRED);
            proof {
                assert forall|t: int| 0 <= t < self.state@.len() && self.state@[t] == FREE implies self.free@.contains(t as u32) by {
                    assert(t != s as int);
                }
            }
        }
        proof {
            assert forall|j: int| #![trigger self.issued@[j]] 0 <= j < self.issued@.len() implies {
                let (t, h) = self.issued@[j];
                &&& 0 <= t < self.state@.len()
                &&& 0 <= h
                &&& (self.current@[t] == Some(j) ==> h == self.generation@[t] as int)
                &&& (self.current@[t] != Some(j) ==> h < self.generation@[t] as int)
            } by {
                let (t, h) = self.issued@[j];
                if t == s as int {
                    assert(h <= old(self).generation@[t] as int);
                }
            }
        }
    }
}

/// An issued id that answers is its slot's current id: so once the slot
/// ends, no id issued before (or with it) answers again, whatever reuses the
/// slot later.
pub proof fn lemma_only_the_current_id_answers(slots: &Slots, k: int)
    requires slots.wf(), 0 <= k < slots.issued@.len(), slots.answers(slots.issued@[k]),
    ensures slots.current@[slots.issued@[k].0] == Some(k),
{
    let (s, g) = slots.issued@[k];
    if slots.current@[s] != Some(k) {
        assert(g < slots.generation@[s] as int);
    }
}

/// Handler slots: issue, then end and free together (as `stop_scope` does
/// for a scope's handlers). A stale id answers neither before nor after the
/// slot's reuse.
pub fn example() {
    let mut slots = Slots::new();
    let a = slots.issue();
    slots.end(a.0);
    slots.free(a.0);
    let b = slots.issue();
    assert(slots.answers((b.0 as int, b.1 as int)));
    proof {
        let k = 0int;
        assert(slots.issued@[k] == (a.0 as int, a.1 as int));
        // Freed, then at most reissued as the second id: never the first's.
        assert(slots.current@[a.0 as int] != Some(k));
        if slots.answers(slots.issued@[k]) {
            lemma_only_the_current_id_answers(&slots, k);
        }
    }
    assert(!slots.answers((a.0 as int, a.1 as int)));
}

} // verus!

fn main() {}
