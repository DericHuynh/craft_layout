//! Families' bit planes and broadcast edges (FAMILIES.md §3.1–§3.4, steps
//! 1c–3): a slot's mark is two bits in its family's planes, `stale` (to
//! check or run) and `dirty` (to run), and the slots of a family that read
//! a cell whole are a subset of it behind one edge. The model keeps the
//! planes as sequences of bits (the engine's words of 64 are an encoding of
//! them: `Plane::or_word` sets the same bits as setting each one) and
//! proves, as `scheduler.rs` does for nodes, the invariant the engine
//! relies on:
//!
//! - a dirty slot is stale (`dirty ⊆ stale`);
//! - a stale slot's family driver is not clean, so reading the family runs
//!   it (`queue.rs`'s invariant, now over bits);
//! - a cell that is not clean has every slot of each subset reading it
//!   stale (a subset is an edge: "no clean subscriber" for it).
//!
//! `raise_subset` (a write to, or a mark of, the subset's cell) keeps it;
//! `mark` (a cell leaving the clean state, as `propagate` does) keeps it;
//! and `refresh` (the family's driver: its subsets' cells brought up to
//! date first, then each stale slot run if dirty or if a source it read
//! changed, else found clean) leaves no bit set and runs exactly those.
use vstd::prelude::*;

verus! {

pub const CLEAN: u8 = 0;
pub const CHECK: u8 = 1;
pub const DIRTY: u8 = 2;

pub struct Family {
    pub driver: usize,
    pub stale: Vec<bool>,
    pub dirty: Vec<bool>,
}

pub struct Subset {
    pub family: usize,
    pub source: usize,
    pub slots: Vec<usize>,
}

pub struct Model {
    pub marks: Vec<u8>,
    pub families: Vec<Family>,
    pub subsets: Vec<Subset>,
}

impl Model {
    pub open spec fn wf(&self) -> bool {
        &&& forall|n: int| 0 <= n < self.marks.len() ==> #[trigger] self.marks@[n] <= DIRTY
        &&& forall|f: int| 0 <= f < self.families.len() ==> (#[trigger] self.families@[f]).driver < self.marks.len()
            && self.families@[f].stale.len() == self.families@[f].dirty.len()
        &&& forall|k: int| 0 <= k < self.subsets.len() ==> (#[trigger] self.subsets@[k]).family < self.families.len()
            && self.subsets@[k].source < self.marks.len()
            && forall|j: int| 0 <= j < self.subsets@[k].slots.len()
                ==> #[trigger] self.subsets@[k].slots@[j] < self.families@[self.subsets@[k].family as int].stale.len()
        // A subset whose cell is a family's driver (slots reading a sink's
        // result) is raised when that driver is marked, by the propagation
        // `scheduler.rs` proves for every subscriber; this model leaves it
        // out, so marking a driver here needs no propagation.
        &&& forall|k: int, f: int| 0 <= k < self.subsets.len() && 0 <= f < self.families.len()
            ==> (#[trigger] self.subsets@[k]).source != (#[trigger] self.families@[f]).driver
    }

    /// A dirty slot is stale.
    pub open spec fn dirty_stale(&self) -> bool {
        forall|f: int, s: int| 0 <= f < self.families.len() && 0 <= s < self.families@[f].dirty.len()
            && #[trigger] self.families@[f].dirty@[s] ==> self.families@[f].stale@[s]
    }

    /// A stale slot's driver is not clean.
    pub open spec fn queued(&self) -> bool {
        forall|f: int, s: int| 0 <= f < self.families.len() && 0 <= s < self.families@[f].stale.len()
            && #[trigger] self.families@[f].stale@[s] ==> self.marks@[self.families@[f].driver as int] != CLEAN
    }

    /// A cell that is not clean has no clean slot among its subsets'.
    pub open spec fn closed(&self) -> bool {
        forall|k: int, j: int| 0 <= k < self.subsets.len() && 0 <= j < self.subsets@[k].slots.len()
            && self.marks@[self.subsets@[k].source as int] != CLEAN
            ==> self.families@[self.subsets@[k].family as int].stale@[#[trigger] self.subsets@[k].slots@[j] as int]
    }

    pub open spec fn inv(&self) -> bool { self.wf() && self.dirty_stale() && self.queued() && self.closed() }

    /// Marks only rise, and bits are only set.
    pub open spec fn rises(&self, before: &Model) -> bool {
        &&& self.marks.len() == before.marks.len()
        &&& self.families.len() == before.families.len()
        &&& forall|n: int| 0 <= n < before.marks.len() && before.marks@[n] != CLEAN ==> #[trigger] self.marks@[n] != CLEAN
        &&& forall|f: int| 0 <= f < before.families.len() ==> (#[trigger] self.families@[f]).driver == before.families@[f].driver
            && self.families@[f].stale.len() == before.families@[f].stale.len()
            && self.families@[f].dirty.len() == before.families@[f].dirty.len()
        &&& forall|f: int, s: int| 0 <= f < before.families.len() && 0 <= s < before.families@[f].stale.len() && before.families@[f].stale@[s]
            ==> #[trigger] self.families@[f].stale@[s]
        &&& forall|f: int, s: int| 0 <= f < before.families.len() && 0 <= s < before.families@[f].dirty.len() && before.families@[f].dirty@[s]
            ==> #[trigger] self.families@[f].dirty@[s]
    }

    /// Sets slot `s` of family `f` stale, and dirty if `dirty`.
    fn set_bits(&mut self, f: usize, s: usize, dirty: bool)
        requires old(self).wf(), f < old(self).families.len(), s < old(self).families@[f as int].stale.len(),
        ensures
            final(self).wf(),
            final(self).marks@ == old(self).marks@,
            final(self).subsets@ == old(self).subsets@,
            final(self).rises(old(self)),
            final(self).families@[f as int].stale@[s as int],
            dirty ==> final(self).families@[f as int].dirty@[s as int],
            forall|g: int, t: int| 0 <= g < final(self).families.len() && 0 <= t < final(self).families@[g].stale.len() && !(g == f && t == s)
                ==> (#[trigger] final(self).families@[g].stale@[t]) == old(self).families@[g].stale@[t],
            forall|g: int, t: int| 0 <= g < final(self).families.len() && 0 <= t < final(self).families@[g].dirty.len() && !(g == f && t == s)
                ==> (#[trigger] final(self).families@[g].dirty@[t]) == old(self).families@[g].dirty@[t],
    {
        let mut family = self.families.remove(f);
        family.stale.set(s, true);
        if dirty { family.dirty.set(s, true); }
        self.families.insert(f, family);
        assert(self.families@ =~= old(self).families@.update(f as int, self.families@[f as int]));
    }

    /// A write to subset `k`'s cell, or its marking (`raise_subset`): every
    /// slot of the subset stale (and dirty, for a write), its family's
    /// driver marked.
    pub fn raise_subset(&mut self, k: usize, dirty: bool)
        requires old(self).inv(), k < old(self).subsets.len(),
        ensures
            final(self).inv(),
            final(self).rises(old(self)),
            final(self).subsets@ == old(self).subsets@,
            forall|j: int| 0 <= j < old(self).subsets@[k as int].slots.len() ==>
                final(self).families@[old(self).subsets@[k as int].family as int].stale@[#[trigger] old(self).subsets@[k as int].slots@[j] as int]
                && (dirty ==> final(self).families@[old(self).subsets@[k as int].family as int].dirty@[old(self).subsets@[k as int].slots@[j] as int]),
            final(self).marks@[old(self).families@[old(self).subsets@[k as int].family as int].driver as int] != CLEAN,
    {
        let ghost start = *self;
        let f = self.subsets[k].family;
        let driver = self.families[f].driver;
        // The driver first: from here on a stale slot of `f` is queued.
        if self.marks[driver] == CLEAN { self.marks.set(driver, DIRTY); }
        assert(self.inv()) by {
            assert(self.closed()) by {
                assert forall|kk: int, j: int| 0 <= kk < self.subsets.len() && 0 <= j < self.subsets@[kk].slots.len()
                    && self.marks@[self.subsets@[kk].source as int] != CLEAN
                    implies self.families@[self.subsets@[kk].family as int].stale@[#[trigger] self.subsets@[kk].slots@[j] as int] by {
                    // No subset reads a driver: its cell's mark is unchanged.
                    assert(self.subsets@[kk].source != self.families@[f as int].driver);
                    assert(start.marks@[self.subsets@[kk].source as int] != CLEAN);
                };
            };
        };
        let n = self.subsets[k].slots.len();
        let mut i = 0;
        while i < n
            invariant
                self.inv(), self.rises(&start), self.subsets@ == start.subsets@,
                k < self.subsets.len(), f == start.subsets@[k as int].family, f < self.families.len(),
                driver == self.families@[f as int].driver, self.marks@[driver as int] != CLEAN,
                n == self.subsets@[k as int].slots.len(), i <= n,
                forall|j: int| 0 <= j < i ==> self.families@[f as int].stale@[#[trigger] self.subsets@[k as int].slots@[j] as int]
                    && (dirty ==> self.families@[f as int].dirty@[self.subsets@[k as int].slots@[j] as int]),
            decreases n - i,
        {
            let s = self.subsets[k].slots[i];
            let ghost before = *self;
            self.set_bits(f, s, dirty);
            assert(self.inv()) by {
                assert(self.dirty_stale()) by {
                    assert forall|g: int, t: int| 0 <= g < self.families.len() && 0 <= t < self.families@[g].dirty.len()
                        && #[trigger] self.families@[g].dirty@[t] implies self.families@[g].stale@[t] by {
                        if !(g == f as int && t == s as int) { assert(before.families@[g].dirty@[t]); }
                    };
                };
                assert(self.queued()) by {
                    assert forall|g: int, t: int| 0 <= g < self.families.len() && 0 <= t < self.families@[g].stale.len()
                        && #[trigger] self.families@[g].stale@[t] implies self.marks@[self.families@[g].driver as int] != CLEAN by {
                        if !(g == f as int && t == s as int) { assert(before.families@[g].stale@[t]); }
                    };
                };
                assert(self.closed()) by {
                    assert forall|kk: int, j: int| 0 <= kk < self.subsets.len() && 0 <= j < self.subsets@[kk].slots.len()
                        && self.marks@[self.subsets@[kk].source as int] != CLEAN
                        implies self.families@[self.subsets@[kk].family as int].stale@[#[trigger] self.subsets@[kk].slots@[j] as int] by {
                        assert(before.families@[self.subsets@[kk].family as int].stale@[self.subsets@[kk].slots@[j] as int]);
                    };
                };
            };
            assert(self.rises(&start)) by {
                assert forall|g: int, t: int| 0 <= g < start.families.len() && 0 <= t < start.families@[g].stale.len() && start.families@[g].stale@[t]
                    implies #[trigger] self.families@[g].stale@[t] by { assert(before.families@[g].stale@[t]); };
                assert forall|g: int, t: int| 0 <= g < start.families.len() && 0 <= t < start.families@[g].dirty.len() && start.families@[g].dirty@[t]
                    implies #[trigger] self.families@[g].dirty@[t] by { assert(before.families@[g].dirty@[t]); };
            };
            assert forall|j: int| 0 <= j < i + 1 implies self.families@[f as int].stale@[#[trigger] self.subsets@[k as int].slots@[j] as int]
                && (dirty ==> self.families@[f as int].dirty@[self.subsets@[k as int].slots@[j] as int]) by {
                if j < i { assert(before.families@[f as int].stale@[self.subsets@[k as int].slots@[j] as int]); }
            };
            i = i + 1;
        }
    }

    /// The family's driver run (`MapRule::recompute`, a binding family's
    /// delivery), with its subsets' cells up to date (`refresh_subsets`):
    /// every stale slot is taken; one that is dirty, or whose check finds a
    /// source changed (`changed`, from refreshing its own sources), runs;
    /// the rest are clean. Returns, per slot, whether it ran.
    pub fn refresh(&mut self, f: usize, changed: &Vec<bool>) -> (ran: Vec<bool>)
        requires
            old(self).inv(), f < old(self).families.len(),
            changed.len() == old(self).families@[f as int].stale.len(),
            // The subsets' cells were brought up to date first: a change
            // there marked their slots dirty, and they are clean now.
            forall|k: int| 0 <= k < old(self).subsets.len() && #[trigger] old(self).subsets@[k].family == f
                ==> old(self).marks@[old(self).subsets@[k].source as int] == CLEAN,
        ensures
            final(self).wf(), final(self).dirty_stale(), final(self).closed(),
            final(self).marks@ == old(self).marks@,
            final(self).subsets@ == old(self).subsets@,
            final(self).families.len() == old(self).families.len(),
            // No bit of the family is left.
            forall|s: int| 0 <= s < final(self).families@[f as int].stale.len() ==> !#[trigger] final(self).families@[f as int].stale@[s]
                && !final(self).families@[f as int].dirty@[s],
            // Exactly the stale slots that were dirty or whose source changed ran.
            ran.len() == old(self).families@[f as int].stale.len(),
            forall|s: int| 0 <= s < ran.len() ==> (#[trigger] ran@[s] <==> (old(self).families@[f as int].stale@[s]
                && (old(self).families@[f as int].dirty@[s] || changed@[s]))),
            // Other families are untouched.
            forall|g: int| 0 <= g < final(self).families.len() && g != f ==> #[trigger] final(self).families@[g] == old(self).families@[g],
    {
        let ghost start = *self;
        let mut family = self.families.remove(f);
        let ghost fam = family;
        let n = family.stale.len();
        let mut ran: Vec<bool> = Vec::new();
        let mut s = 0;
        while s < n
            invariant
                n == family.stale.len(), family.dirty.len() == n, s <= n, changed.len() == n, ran.len() == s,
                fam.stale.len() == n, fam.dirty.len() == n,
                family.driver == fam.driver,
                forall|t: int| 0 <= t < s ==> !#[trigger] family.stale@[t] && !family.dirty@[t],
                forall|t: int| s <= t < n ==> #[trigger] family.stale@[t] == fam.stale@[t],
                forall|t: int| s <= t < n ==> #[trigger] family.dirty@[t] == fam.dirty@[t],
                forall|t: int| 0 <= t < s ==> (#[trigger] ran@[t] <==> (fam.stale@[t] && (fam.dirty@[t] || changed@[t]))),
            decreases n - s,
        {
            let runs = family.stale[s] && (family.dirty[s] || changed[s]);
            ran.push(runs);
            family.stale.set(s, false);
            family.dirty.set(s, false);
            s = s + 1;
        }
        self.families.insert(f, family);
        assert(self.families@ =~= start.families@.update(f as int, self.families@[f as int]));
        assert(fam == start.families@[f as int]);
        assert(self.wf()) by {
            assert forall|k: int| 0 <= k < self.subsets.len() implies (#[trigger] self.subsets@[k]).family < self.families.len()
                && self.subsets@[k].source < self.marks.len()
                && forall|j: int| 0 <= j < self.subsets@[k].slots.len()
                    ==> #[trigger] self.subsets@[k].slots@[j] < self.families@[self.subsets@[k].family as int].stale.len() by {
                assert(start.subsets@[k] == self.subsets@[k]);
            };
            assert forall|k: int, g: int| 0 <= k < self.subsets.len() && 0 <= g < self.families.len()
                implies (#[trigger] self.subsets@[k]).source != (#[trigger] self.families@[g]).driver by {
                assert(self.families@[g].driver == start.families@[g].driver);
            };
        };
        assert(self.closed()) by {
            assert forall|k: int, j: int| 0 <= k < self.subsets.len() && 0 <= j < self.subsets@[k].slots.len()
                && self.marks@[self.subsets@[k].source as int] != CLEAN
                implies self.families@[self.subsets@[k].family as int].stale@[#[trigger] self.subsets@[k].slots@[j] as int] by {
                assert(self.subsets@[k].family != f);
                assert(start.families@[self.subsets@[k].family as int].stale@[self.subsets@[k].slots@[j] as int]);
            };
        };
        assert(self.dirty_stale()) by {
            assert forall|g: int, t: int| 0 <= g < self.families.len() && 0 <= t < self.families@[g].dirty.len()
                && #[trigger] self.families@[g].dirty@[t] implies self.families@[g].stale@[t] by {
                if g != f as int { assert(start.families@[g].dirty@[t]); }
            };
        };
        ran
    }
}

} // verus!
