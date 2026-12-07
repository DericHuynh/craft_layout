//! craft_planes' present marks (`PRESENT`) against the values they guard:
//! every `assume_init_ref`, `assume_init_mut`, `assume_init_drop` of a
//! derived, member, sink or async slot trusts the mark. A slot's state is
//! its marks (present, computing, dead), whether its value is initialized,
//! the async extras (an answer held in its stash, being on the graph's
//! `stashed` list) and, once disposed, the present flag it was buried with.
//! Each transition is one of the engine's, named for its code:
//!
//! - `run_begin` (`Cx::run`: `had` read, present set before the rule runs);
//! - `run_keep` (`keep`: the value written or replaced);
//! - `run_absent` (`DerivedCol::absent`: a map member of an entry gone, its
//!   value dropped, the mark cleared);
//! - `run_no_answer` (`AsyncCol::poll_at`, pending or an answer held: no
//!   value unless it had one);
//! - `unwound` (a stop: the mark kept only if it had a value);
//! - `reset_frames` (a panic caught outside every rule: the mark cleared,
//!   the value leaked, never dropped);
//! - `settle_ran` (a slot `settle`'s threads ran: the value written there,
//!   the mark set after the block; a member of an entry gone is a conflict,
//!   run on the graph's thread, so it never takes this transition);
//! - `commit` (`commit_ready`: an answer held is kept, the mark set);
//! - `retire` (disposal: the marks cleared, the present flag kept for the
//!   burial, off the async lists), `bury` (the value dropped if the flag
//!   says so), `revive` (the slot reused).
//!
//! Proved: `inv` holds initially and after every transition, and under it
//! every read or drop the engine does finds what it expects: a slot marked
//! present, not computing, not dead, holds a value; a burial drops a value
//! exactly when there is one. Also proved: the transitions as they were
//! before two fixes break it (`commit` of a dead, reused slot whose held
//! answer was freed; a member of an entry gone on a thread, marked after
//! the block): the double free found by `tests/transitions.rs`
//! (`a_cell_disposed_while_held_is_not_committed`) and the `settle` bug.
use vstd::prelude::*;

verus! {

pub struct Slot {
    pub present: bool,
    pub init: bool,
    pub computing: bool,
    /// `present` when the run began (meaningful while computing).
    pub had: bool,
    pub dead: bool,
    /// Buried with this present flag, not yet dropped (`graveyard`).
    pub grave: Option<bool>,
    /// An answer held in the stash (`AsyncCol::stash`).
    pub stash: bool,
    /// On the graph's `stashed` list.
    pub listed: bool,
}

/// A slot made (pushed, or reused after `revive`): nothing yet.
pub open spec fn fresh() -> Slot {
    Slot { present: false, init: false, computing: false, had: false, dead: false, grave: None, stash: false, listed: false }
}

pub open spec fn inv(s: Slot) -> bool {
    // Live and at rest: marked present exactly when it holds a value.
    &&& (!s.computing && !s.dead) ==> (s.present == s.init)
    // Computing: marked present from the start; a value iff it had one.
    &&& s.computing ==> (s.present && s.had == s.init && !s.dead)
    // Disposed: unmarked, off the lists; buried with its flag, then empty.
    &&& s.dead ==> (!s.present && !s.listed && match s.grave { Some(p) => p == s.init, None => !s.init && !s.stash })
    &&& !s.dead ==> s.grave.is_none()
    // Listed only while live.
    &&& s.listed ==> !s.dead
}

pub proof fn lemma_fresh() ensures inv(fresh()) {}

// ------------------------------------------------------------ transitions

pub open spec fn run_begin(s: Slot) -> Slot { Slot { had: s.present, present: true, computing: true, ..s } }
pub open spec fn run_keep(s: Slot) -> Slot { Slot { init: true, computing: false, ..s } }
pub open spec fn run_absent(s: Slot) -> Slot { Slot { present: false, init: false, computing: false, ..s } }
pub open spec fn run_no_answer(s: Slot, held: bool) -> Slot {
    Slot { present: if s.had { s.present } else { false }, computing: false, stash: s.stash || held, listed: s.listed || held, ..s }
}
pub open spec fn unwound(s: Slot) -> Slot { Slot { present: if s.had { s.present } else { false }, computing: false, ..s } }
pub open spec fn reset_frames(s: Slot) -> Slot { Slot { present: false, init: false, computing: false, ..s } }
pub open spec fn settle_ran(s: Slot) -> Slot { Slot { init: true, present: true, ..s } }
/// `commit_ready` on a listed cell: off the list; an answer held is kept.
pub open spec fn commit(s: Slot) -> Slot {
    if s.stash { Slot { present: true, init: true, stash: false, listed: false, ..s } } else { Slot { listed: false, ..s } }
}
pub open spec fn retire(s: Slot) -> Slot { Slot { grave: Some(s.present), present: false, dead: true, listed: false, ..s } }
pub open spec fn bury(s: Slot) -> Slot { Slot { init: false, stash: false, grave: None, ..s } }
pub open spec fn revive(s: Slot) -> Slot { Slot { dead: false, ..s } }

pub proof fn lemma_run_begin(s: Slot) requires inv(s), !s.computing, !s.dead ensures inv(run_begin(s)) {}
pub proof fn lemma_run_keep(s: Slot) requires inv(s), s.computing ensures inv(run_keep(s)) {}
pub proof fn lemma_run_absent(s: Slot) requires inv(s), s.computing ensures inv(run_absent(s)) {}
pub proof fn lemma_run_no_answer(s: Slot, held: bool) requires inv(s), s.computing ensures inv(run_no_answer(s, held)) {}
pub proof fn lemma_unwound(s: Slot) requires inv(s), s.computing ensures inv(unwound(s)) {}
pub proof fn lemma_reset_frames(s: Slot) requires inv(s), s.computing ensures inv(reset_frames(s)) {}
pub proof fn lemma_settle_ran(s: Slot) requires inv(s), !s.computing, !s.dead ensures inv(settle_ran(s)) {}
pub proof fn lemma_commit(s: Slot) requires inv(s), s.listed, !s.computing ensures inv(commit(s)) {}
pub proof fn lemma_retire(s: Slot) requires inv(s), !s.computing, !s.dead ensures inv(retire(s)) {}
pub proof fn lemma_bury(s: Slot) requires inv(s), s.dead, s.grave.is_some() ensures inv(bury(s)) {}
pub proof fn lemma_revive(s: Slot) requires inv(s), s.dead, s.grave.is_none() ensures inv(revive(s)), revive(s) == fresh() || revive(s).stash == false {}

// ------------------------------------------------------------ what relies on it

/// A read (`derived_value`, `keep` with `had`) finds a value: marked
/// present, at rest, live.
pub proof fn lemma_read_is_initialized(s: Slot)
    requires inv(s), s.present, !s.computing, !s.dead,
    ensures s.init,
{}

/// A run's `keep` replaces a value only when there is one (`had`).
pub proof fn lemma_keep_replaces_a_value(s: Slot)
    requires inv(s), s.computing, s.had,
    ensures s.init,
{}

/// A burial (`free(s, present)`, `release(present, ..)`) drops exactly
/// when there is a value: never a double drop, never a leak of a value
/// marked present.
pub proof fn lemma_bury_drops_what_is_there(s: Slot)
    requires inv(s), s.dead, s.grave.is_some(),
    ensures s.grave == Some(s.init),
{}

/// A reused slot starts with nothing (no value, no held answer, unlisted):
/// whatever the cell before it left.
pub proof fn lemma_reuse_starts_empty(s: Slot)
    requires inv(s), s.dead, s.grave.is_none(),
    ensures !revive(s).present, !revive(s).init, !revive(s).stash, !revive(s).listed,
{}

// ------------------------------------------------------------ the bugs

/// Before the fix: `retire` left the cell on the `stashed` list, and
/// `commit_ready` marked a listed cell answered even when its stash was
/// empty. A cell disposed with an answer held, buried (stash freed),
/// reused, then committed: marked present with no value; the next run
/// replaces (`keep` with `had`) a value that is not there.
pub open spec fn retire_old(s: Slot) -> Slot { Slot { grave: Some(s.present), present: false, dead: true, ..s } }
pub open spec fn commit_old(s: Slot) -> Slot { Slot { present: true, stash: false, listed: false, init: s.init || s.stash, ..s } }

pub proof fn lemma_old_commit_breaks_it()
    ensures ({
        let held = run_no_answer(run_begin(fresh()), true);
        let reused = revive(bury(retire_old(held)));
        let committed = commit_old(reused);
        held.listed && reused.listed && committed.present && !committed.init && !inv(committed)
    }),
{}

/// Before the fix: on `settle`'s threads a member of an entry gone took
/// `run_absent` there (value dropped), and the block then marked every slot
/// it ran present.
pub proof fn lemma_old_settle_absent_breaks_it(s: Slot)
    requires inv(s), s.present, !s.computing, !s.dead,
    ensures ({
        let after = Slot { present: true, ..run_absent(run_begin(s)) };
        after.present && !after.init && !inv(after)
    }),
{}

} // verus!
