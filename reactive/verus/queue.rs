//! The `filter_map` queue: a projection re-runs only the entries marked
//! since its last run, so it must never miss one.
//!
//! The model is `Graph::raise` with its owner hook (an entry leaving the
//! clean state is queued with its projection, whose driver becomes dirty)
//! and the driver's run (`MapRule::recompute`: drain the queue, refresh
//! each entry, then the driver is clean). Proved:
//!
//! - `raise` keeps the queue invariant `queued`: every entry that is not
//!   clean is in its driver's queue, and its driver is not clean.
//! - `drain` leaves the driver clean with the invariant kept.
//! - `lemma_clean_driver`: under `queued`, a clean driver's entries are all
//!   clean. Every read of a `filter_map` output refreshes the driver first,
//!   so it never finds an entry that is not clean, and entries run only
//!   inside their driver's run: the soundness argument of `EntryRule::run`.
//!
//! Refreshing an entry is modelled as making it clean. A refresh never makes
//! a clean cell unclean (`consistency.rs`, `Graph::refresh`), and the hook
//! fires only on a clean cell, so nothing is queued during a drain.
use vstd::prelude::*;

verus! {

pub const CLEAN: u8 = 0;
pub const CHECK: u8 = 1;
pub const DIRTY: u8 = 2;
pub const NONE: usize = usize::MAX;

pub struct Queues {
    pub marks: Vec<u8>,
    /// Per cell, its projection's driver, or `NONE`.
    pub owner: Vec<usize>,
    /// Per driver, its queued entries (`Graph::maps`).
    pub queue: Vec<Vec<usize>>,
}

impl Queues {
    pub open spec fn len(&self) -> int { self.marks.len() as int }

    pub open spec fn wf(&self) -> bool {
        &&& self.owner.len() == self.len() && self.queue.len() == self.len()
        &&& forall|n: int| 0 <= n < self.len() ==> #[trigger] self.marks@[n] <= DIRTY
        // An owner is a driver, which has no owner itself.
        &&& forall|n: int| 0 <= n < self.len() && #[trigger] self.owner@[n] != NONE
            ==> self.owner@[n] < self.len() && self.owner@[self.owner@[n] as int] == NONE
    }

    /// Every entry that is not clean is queued with its driver, and its
    /// driver is not clean.
    pub open spec fn queued(&self) -> bool {
        forall|n: int| 0 <= n < self.len() && #[trigger] self.owner@[n] != NONE && self.marks@[n] != CLEAN
            ==> self.queue@[self.owner@[n] as int]@.contains(n as usize) && self.marks@[self.owner@[n] as int] != CLEAN
    }

    pub open spec fn inv(&self) -> bool { self.wf() && self.queued() }

    /// Marks only rise.
    pub open spec fn rises(&self, before: &Queues) -> bool {
        &&& self.marks.len() == before.marks.len() && self.owner@ == before.owner@
        &&& forall|n: int| 0 <= n < before.len() && before.marks@[n] != CLEAN ==> #[trigger] self.marks@[n] != CLEAN
    }

    /// `Graph::raise`, with the owner hook. Returns whether the cell was
    /// clean, and whether its driver was (so the caller marks downstream of
    /// both).
    pub fn raise(&mut self, id: usize, to: u8) -> (r: (bool, bool))
        requires old(self).inv(), id < old(self).len(), to == CHECK || to == DIRTY,
        ensures
            final(self).inv(), final(self).rises(old(self)),
            r.0 == (old(self).marks@[id as int] == CLEAN),
            final(self).marks@[id as int] != CLEAN,
    {
        let ghost before = *self;
        let was = self.marks[id];
        if was == CLEAN { self.marks.set(id, to); }
        else if was == CHECK && to == DIRTY { self.marks.set(id, DIRTY); }
        let mut driver_was_clean = false;
        let owner = self.owner[id];
        if was == CLEAN && owner != NONE {
            // Queue the entry; its driver becomes dirty.
            let mut q = self.queue[owner].clone();
            q.push(id);
            self.queue.set(owner, q);
            driver_was_clean = self.marks[owner] == CLEAN;
            self.marks.set(owner, DIRTY);
        }
        proof {
            assert forall|n: int| 0 <= n < self.len() && #[trigger] self.owner@[n] != NONE && self.marks@[n] != CLEAN
                implies self.queue@[self.owner@[n] as int]@.contains(n as usize) && self.marks@[self.owner@[n] as int] != CLEAN by {
                let d = self.owner@[n] as int;
                if n == id as int && was == CLEAN {
                    assert(self.queue@[d]@.last() == id);
                } else {
                    assert(before.marks@[n] != CLEAN);
                    assert(before.queue@[d]@.contains(n as usize));
                    if was == CLEAN && owner != NONE && d == owner as int {
                        let i = choose|i: int| 0 <= i < before.queue@[d]@.len() && before.queue@[d]@[i] == n as usize;
                        assert(self.queue@[d]@[i] == n as usize);
                    }
                }
            };
        }
        (was == CLEAN, driver_was_clean)
    }

    /// The driver's run: takes its queue, refreshes each queued entry, and
    /// is clean.
    pub fn drain(&mut self, driver: usize)
        requires
            old(self).inv(), driver < old(self).len(), old(self).owner@[driver as int] == NONE,
            old(self).marks@[driver as int] != CLEAN,
        ensures
            final(self).inv(), final(self).marks@[driver as int] == CLEAN,
            final(self).owner@ == old(self).owner@,
            // Only the driver and its entries were cleaned.
            forall|n: int| 0 <= n < old(self).len() && n != driver as int && old(self).owner@[n] != driver
                ==> #[trigger] final(self).marks@[n] == old(self).marks@[n],
    {
        let ghost start = *self;
        let taken = self.queue[driver].clone();
        self.queue.set(driver, Vec::new());
        proof {
            assert(taken@ == start.queue@[driver as int]@);
            assert(taken@.subrange(0, taken.len() as int) =~= taken@);
            assert forall|n: int| 0 <= n < self.len() && #[trigger] self.owner@[n] != NONE && self.marks@[n] != CLEAN
                implies (self.queue@[self.owner@[n] as int]@.contains(n as usize)
                    || (self.owner@[n] == driver && taken@.subrange(0, taken.len() as int).contains(n as usize)))
                    && self.marks@[self.owner@[n] as int] != CLEAN by {
                assert(start.queue@[start.owner@[n] as int]@.contains(n as usize));
            };
        }
        let mut i = 0;
        while i < taken.len()
            invariant
                self.wf(), self.owner@ == start.owner@, self.marks.len() == start.marks.len(), driver < self.len(),
                self.owner@[driver as int] == NONE, self.marks@[driver as int] != CLEAN,
                self.queue@[driver as int]@.len() == 0, i <= taken.len(),
                // Queued, where the driver's entries may also wait in what was taken.
                forall|n: int| 0 <= n < self.len() && #[trigger] self.owner@[n] != NONE && self.marks@[n] != CLEAN
                    ==> (self.queue@[self.owner@[n] as int]@.contains(n as usize)
                        || (self.owner@[n] == driver && taken@.subrange(i as int, taken.len() as int).contains(n as usize)))
                        && self.marks@[self.owner@[n] as int] != CLEAN,
                forall|n: int| 0 <= n < start.len() && n != driver as int && start.owner@[n] != driver
                    ==> #[trigger] self.marks@[n] == start.marks@[n],
                forall|d: int| 0 <= d < self.len() && d != driver as int ==> #[trigger] self.queue@[d] == start.queue@[d],
            decreases taken.len() - i,
        {
            let entry = taken[i];
            let ghost before = *self;
            // Refreshing a queued entry makes it clean (one that is clean
            // already is left as it is).
            if entry < self.marks.len() && self.owner[entry] == driver { self.marks.set(entry, CLEAN); }
            proof {
                assert forall|n: int| 0 <= n < self.len() && #[trigger] self.owner@[n] != NONE && self.marks@[n] != CLEAN
                    implies (self.queue@[self.owner@[n] as int]@.contains(n as usize)
                        || (self.owner@[n] == driver && taken@.subrange(i + 1, taken.len() as int).contains(n as usize)))
                        && self.marks@[self.owner@[n] as int] != CLEAN by {
                    assert(before.marks@[n] != CLEAN);
                    if self.owner@[n] == driver && !self.queue@[driver as int]@.contains(n as usize) {
                        assert(taken@.subrange(i as int, taken.len() as int).contains(n as usize));
                        let j = choose|j: int| 0 <= j < taken.len() - i && taken@.subrange(i as int, taken.len() as int)[j] == n as usize;
                        assert(j != 0);
                        assert(taken@.subrange(i + 1, taken.len() as int)[j - 1] == n as usize);
                    }
                    let d = self.owner@[n] as int;
                    if d != driver as int { assert(self.marks@[d] == before.marks@[d]) by {
                        // An owner is a driver: it is not an entry being cleaned.
                        assert(self.owner@[d] == NONE);
                    }; }
                };
            }
            i = i + 1;
        }
        let ghost drained = *self;
        self.marks.set(driver, CLEAN);
        proof {
            // Nothing of the driver's is left: it can be clean.
            assert forall|n: int| 0 <= n < self.len() && #[trigger] self.owner@[n] != NONE && self.marks@[n] != CLEAN
                implies self.queue@[self.owner@[n] as int]@.contains(n as usize) && self.marks@[self.owner@[n] as int] != CLEAN by {
                assert(drained.marks@[n] != CLEAN) by { assert(self.owner@[driver as int] == NONE); };
                if self.owner@[n] == driver {
                    assert(taken@.subrange(taken.len() as int, taken.len() as int).len() == 0);
                    assert(false);
                }
            };
        }
    }
}

/// Under the invariant, a clean driver's entries are all clean: a read that
/// refreshed the driver never finds an entry left to run.
pub proof fn lemma_clean_driver(q: &Queues, driver: int, entry: int)
    requires q.inv(), 0 <= entry < q.len(), q.owner@[entry] as int == driver, q.owner@[entry] != NONE, q.marks@[driver] == CLEAN,
    ensures q.marks@[entry] == CLEAN,
{
    if q.marks@[entry] != CLEAN { assert(q.marks@[q.owner@[entry] as int] != CLEAN); }
}

} // verus!
