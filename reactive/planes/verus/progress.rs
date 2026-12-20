//! craft_planes' holds finish (`src/tasks.rs`: `commit_ready`,
//! `poll_ready`; `src/actions.rs`: `affects`, `end_action`). The holds
//! model (`holds.rs`) proves which answers commit together; this one, that
//! holds end.
//!
//! Async cells are in flight (a fetch out), landed (an answer held, not
//! committed) or at rest. Cells whose downstreams meet are grouped (labels
//! at rest, as `holds.rs` computes and proves them). `commit_ready` commits every
//! landed cell whose group has none in flight. A fetch lands when the
//! server answers, unless it has to wait for a commit (`waits`): a cell
//! whose run stops on a held read restarts its fetch until that hold
//! commits. With first runs reading committed answers (the fix), no fetch
//! waits for a commit.
//!
//! Proved:
//! - once nothing is in flight, one `commit_ready` commits every landed
//!   answer (`lemma_commit_all`);
//! - with no fetch waiting on a commit, the server answering every fetch
//!   and then `commit_ready` leave nothing in flight and nothing held
//!   (`lemma_holds_end`), and then nothing is pending: `is_pending` holds
//!   only of cells under a fetch, a held answer or an `affects` of a live
//!   action, and every action, once it ends, has declared nothing
//!   (`lemma_nothing_pending`);
//! - with a fetch waiting on a commit in the group of a landed answer (the
//!   first attempt: a first run stopping on a held read), nothing can move
//!   (`lemma_old_deadlocks`): the bug the random async test found.
use vstd::prelude::*;

verus! {

/// A cell's group has one in flight.
pub open spec fn busy(label: Seq<usize>, flight: Seq<bool>, a: int) -> bool {
    exists|f: int| 0 <= f < label.len() && flight[f] && label[f] == label[a]
}

/// `commit_ready`: the landed answers of groups with none in flight
/// commit.
pub open spec fn commit_ready(label: Seq<usize>, flight: Seq<bool>, landed: Seq<bool>) -> Seq<bool> {
    Seq::new(landed.len(), |a: int| landed[a] && busy(label, flight, a))
}

/// The server answers every fetch that may land (one not waiting on a
/// commit): it lands (its answer held).
pub open spec fn land(flight: Seq<bool>, landed: Seq<bool>, waits: Seq<bool>) -> (Seq<bool>, Seq<bool>) {
    (Seq::new(flight.len(), |a: int| flight[a] && waits[a]), Seq::new(landed.len(), |a: int| landed[a] || (flight[a] && !waits[a])))
}

pub open spec fn none(s: Seq<bool>) -> bool { forall|a: int| 0 <= a < s.len() ==> !s[a] }

pub proof fn lemma_commit_all(label: Seq<usize>, flight: Seq<bool>, landed: Seq<bool>)
    requires label.len() == flight.len() && flight.len() == landed.len(), none(flight),
    ensures none(commit_ready(label, flight, landed)),
{
    assert forall|a: int| 0 <= a < landed.len() implies !commit_ready(label, flight, landed)[a] by {
        if busy(label, flight, a) { let f = choose|f: int| 0 <= f < label.len() && flight[f] && label[f] == label[a]; }
    }
}

pub proof fn lemma_holds_end(label: Seq<usize>, flight: Seq<bool>, landed: Seq<bool>, waits: Seq<bool>)
    requires label.len() == flight.len() && flight.len() == landed.len() && landed.len() == waits.len(), none(waits),
    ensures ({
        let (f2, l2) = land(flight, landed, waits);
        none(f2) && none(commit_ready(label, f2, l2))
    }),
{
    let (f2, l2) = land(flight, landed, waits);
    assert(none(f2));
    lemma_commit_all(label, f2, l2);
}

/// What `is_pending` says of cell `a`: under a fetch in flight, an answer
/// held (not asked silently), or what a live action declared (`under`
/// abstracts the walk over its sources: `a` reads cell `c`).
pub open spec fn pending(under: spec_fn(int, int) -> bool, flight: Seq<bool>, landed: Seq<bool>, silent: Seq<bool>, declared: Seq<bool>, a: int) -> bool {
    exists|c: int| 0 <= c < flight.len() && under(a, c) && (flight[c] || (landed[c] && !silent[c]) || declared[c])
}

/// An action's end (`end_action`) clears what it declared; once every
/// action has ended, nothing is declared.
pub open spec fn end_actions(declared: Seq<bool>) -> Seq<bool> { Seq::new(declared.len(), |c: int| false) }

pub proof fn lemma_nothing_pending(under: spec_fn(int, int) -> bool, label: Seq<usize>, flight: Seq<bool>, landed: Seq<bool>, waits: Seq<bool>, silent: Seq<bool>, declared: Seq<bool>, a: int)
    requires
        label.len() == flight.len() && flight.len() == landed.len() && landed.len() == waits.len()
            && waits.len() == silent.len() && silent.len() == declared.len(),
        none(waits),
    ensures ({
        let (f2, l2) = land(flight, landed, waits);
        !pending(under, f2, commit_ready(label, f2, l2), silent, end_actions(declared), a)
    }),
{
    lemma_holds_end(label, flight, landed, waits);
}

/// The first attempt: a landed answer `a`, and in its group a fetch `c`
/// waiting on a commit (a first run that stops on `a`'s held read and
/// restarts). `commit_ready` keeps `a` (its group is busy) and the server
/// cannot land `c`: the state stays as it was.
pub proof fn lemma_old_deadlocks()
    ensures ({
        let label = seq![0usize, 0usize];
        let flight = seq![false, true];
        let landed = seq![true, false];
        let waits = seq![false, true];
        let (f2, l2) = land(flight, landed, waits);
        f2 =~= flight && l2 =~= landed && commit_ready(label, flight, landed) =~= landed
    }),
{
    let label = seq![0usize, 0usize];
    let flight = seq![false, true];
    let landed = seq![true, false];
    assert(busy(label, flight, 0)) by { assert(flight[1] && label[1] == label[0]); }
    assert(commit_ready(label, flight, landed) =~= landed);
}

} // verus!
