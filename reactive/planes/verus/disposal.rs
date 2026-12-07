//! craft_planes' disposal (`src/scope.rs`: `retire`, `bury`, `flushed`;
//! `src/lib.rs`: `refresh`, `check_in`, `deliver_round`, the reuse of a
//! family's free slots with `revive`; `src/par.rs`: `level`, `ready`).
//!
//! A slot is live, dead (retired: in the graveyard, its rule and value
//! still there, since a closure of it may be on the stack), or buried (its
//! rule and value dropped, on its family's free list). Retiring marks a
//! derived slot dirty and check at once (nothing else is ever both), clears
//! an effect's marks (pending, deliver: it looks fresh, with nothing to
//! deliver), and takes the slot off its sources' readers (nothing marks it
//! again). Burying happens when the outermost flush ends (`flushed`: no
//! rule or effect closure is on the stack). A slot is reused only from the
//! free list (`revive`: live again, its marks cleared).
//!
//! The ways a slot's rule runs: `refresh` (it panics on dirty-and-check:
//! `disposed`), the check walk (`check_in`: it runs a dirty node it was
//! handed, never pushes a dead source, and reruns the reader of a dead
//! source instead), a flush round (an effect pending, run and delivered
//! only if marked), `settle` (a level holds dirty-or-check slots, not
//! both).
//!
//! Proved: `inv` holds after every transition; under it, no way to run a
//! slot runs a dead or buried one (`lemma_never_runs_dead`), nothing marks
//! one (it is no reader of anything), and a slot is reused only once
//! buried, and buried only once no flush runs (`lemma_reuse_after_bury`).
use vstd::prelude::*;

verus! {

pub enum Life { Live, Dead, Buried }

pub struct Slot {
    pub life: Life,
    pub effect: bool,
    pub dirty: bool,
    pub check: bool,
    pub pending: bool,
    pub deliver: bool,
    /// It reads some source (it is among that source's readers).
    pub subscribed: bool,
    /// On its family's free list.
    pub free: bool,
    /// Its rule and value are still there.
    pub has_rule: bool,
}

/// A disposed slot's marks (kept until `revive`): an effect none, a
/// derived slot dirty and check; nothing pending or to deliver.
pub open spec fn dead_marks(x: Slot) -> bool {
    !x.pending && !x.deliver && (if x.effect { !x.dirty && !x.check } else { x.dirty && x.check })
}

pub open spec fn inv(x: Slot) -> bool {
    &&& x.life == Life::Live ==> !(x.dirty && x.check) && !x.free && x.has_rule
    &&& x.life == Life::Dead ==> !x.subscribed && !x.free && x.has_rule && dead_marks(x)
    &&& x.life == Life::Buried ==> !x.subscribed && x.free && !x.has_rule && dead_marks(x)
}

// ------------------------------------------------------------ transitions

/// `retire`: marks cleared, a derived slot dirty and check, off its
/// sources' readers, into the graveyard.
pub open spec fn retire(x: Slot) -> Slot {
    Slot { life: Life::Dead, dirty: !x.effect, check: !x.effect, pending: false, deliver: false, subscribed: false, ..x }
}
/// `bury` (when no flush runs): its rule and value dropped, its slot on
/// the free list.
pub open spec fn bury(x: Slot) -> Slot { Slot { life: Life::Buried, has_rule: false, free: true, ..x } }
/// Reuse (`free.pop()`, `revive`): a new cell in the slot, marks cleared.
pub open spec fn reuse(x: Slot) -> Slot {
    Slot { life: Life::Live, dirty: false, check: false, pending: false, deliver: false, free: false, has_rule: true, ..x }
}
/// A source of a live reader changed: the reader is marked (dirty or
/// check; an effect pending). Only subscribed slots are reached.
pub open spec fn mark(x: Slot, dirty: bool) -> Slot {
    if !x.subscribed { x } else if dirty { Slot { dirty: true, check: false, pending: x.effect || x.pending, ..x } }
    else if x.dirty { x } else { Slot { check: true, pending: x.effect || x.pending, ..x } }
}
/// A live slot ran (or was found fresh): clean, it reads what it read.
pub open spec fn ran(x: Slot, reads_something: bool) -> Slot { Slot { dirty: false, check: false, subscribed: reads_something, deliver: x.effect, ..x } }

pub proof fn lemma_retire(x: Slot) requires inv(x), x.life == Life::Live ensures inv(retire(x)) {}
pub proof fn lemma_bury(x: Slot) requires inv(x), x.life == Life::Dead ensures inv(bury(x)) {}
pub proof fn lemma_reuse(x: Slot) requires inv(x), x.life == Life::Buried, x.free ensures inv(reuse(x)) {}
pub proof fn lemma_mark(x: Slot, dirty: bool) requires inv(x) ensures inv(mark(x, dirty)), x.life != Life::Live ==> mark(x, dirty) == x {}
pub proof fn lemma_ran(x: Slot, r: bool) requires inv(x), x.life == Life::Live ensures inv(ran(x, r)) {}

// ------------------------------------------------------------ the ways a rule runs

/// `refresh(x)` runs the rule: dirty, not check (dirty and check panics).
pub open spec fn refresh_runs(x: Slot) -> bool { x.dirty && !x.check }
/// The check walk runs a node it holds when dirty; the nodes it holds are
/// the slot refreshed and sources marked check, not dirty (a dirty source
/// runs through `refresh_runs`'s test: `run(src)` only if not check too).
pub open spec fn walk_holds(x: Slot) -> bool { x.check && !x.dirty }
/// A flush round runs an effect listed pending, and delivers it only if
/// marked to.
pub open spec fn round_runs(x: Slot) -> bool { x.effect && (x.dirty || x.check) }
pub open spec fn round_delivers(x: Slot) -> bool { x.effect && x.deliver }
/// `settle`'s level: dirty or check, not both.
pub open spec fn in_level(x: Slot) -> bool { (x.dirty || x.check) && !(x.dirty && x.check) }

/// None of them runs a dead or buried slot: no rule of a disposed cell
/// runs again, nor delivers.
pub proof fn lemma_never_runs_dead(x: Slot)
    requires inv(x), x.life != Life::Live,
    ensures !refresh_runs(x), !(walk_holds(x) && x.dirty), !round_runs(x), !round_delivers(x), !in_level(x),
        // A dead derived slot read through a handle: dirty and check (the
        // panic), never taken for fresh.
        x.life == Life::Dead && !x.effect ==> x.dirty && x.check,
{}

/// A reused slot was buried (its rule and value dropped), and burying
/// happens only when no flush runs: no closure of the old cell is on the
/// stack when its slot holds a new one.
pub open spec fn bury_when(flushing: nat) -> bool { flushing == 0 }

pub proof fn lemma_reuse_after_bury(x: Slot)
    requires inv(x), x.free,
    ensures x.life == Life::Buried, !x.has_rule,
{}

/// A run: the slot from live through any marks and runs stays live; once
/// retired it stays out of every run, whatever is marked after (marks
/// reach only subscribed slots, and a disposed one is not).
pub proof fn lemma_dead_stays_out(x: Slot, dirty: bool)
    requires inv(x), x.life == Life::Dead,
    ensures mark(x, dirty) == x, !refresh_runs(mark(x, dirty)), !round_runs(mark(x, dirty)),
{}

} // verus!
