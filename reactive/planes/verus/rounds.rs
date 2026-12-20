//! craft_planes' flush rounds (`src/lib.rs`: `flush`, `deliver_round`;
//! `src/inspect.rs`: `set_round_limit`, `rounds_exceeded`;
//! `src/bindings.rs`: `BindCol::apply`).
//!
//! A flush delivers rounds: the effects and bindings pending, sorted by
//! creation number (a binding's has `LATE` set, `1 << 63`: past every
//! effect's), each applied in order. An effect's apply may make effects
//! pending again (it wrote what one reads); a binding's apply delivers
//! only if no effect is pending, else it goes back to pending (`repend`).
//!
//! Proved:
//! - **the round limit**: `set_round_limit` keeps it at least 1; a flush
//!   delivers at most that many rounds, then stops; past it
//!   (`rounds_exceeded`) nothing is left pending and every dropped effect
//!   is brought up to date (clean, nothing to deliver), so the graph keeps
//!   `pull.rs`'s invariant (a later write reaches them);
//! - **binding order**: sorted by creation number, every effect of a round
//!   comes before every binding; a binding delivers only when no effect is
//!   pending, so in a round whose effects make effects pending, no binding
//!   delivers (all go to the next round), and in one whose effects make
//!   none, every binding delivers: bindings deliver once, after the effects
//!   have settled, and no effect sees what they delivered in its flush.
use vstd::prelude::*;

verus! {

pub const LATE: u64 = 0x8000_0000_0000_0000;

// ------------------------------------------------------------ round limit

/// `set_round_limit`: `rounds.max(1)`.
pub fn set_round_limit(rounds: u32) -> (r: u32)
    ensures r >= 1, rounds >= 1 ==> r == rounds,
{
    if rounds > 1 { rounds } else { 1 }
}

/// `flush`'s loop: `deliver` gives, per round, whether there was anything
/// to deliver (`deliver_round`). The flush stops when a round finds
/// nothing, or at the limit (then `rounds_exceeded`): whether it was
/// exceeded, and how many rounds delivered.
pub fn flush(limit: u32, deliver: &Vec<bool>) -> (r: (bool, u32))
    requires limit >= 1, deliver.len() >= limit,
    ensures
        r.1 <= limit,
        r.0 ==> r.1 == limit && forall|k: int| 0 <= k < limit ==> deliver[k],
        !r.0 ==> r.1 < limit && !deliver[r.1 as int] && forall|k: int| 0 <= k < r.1 ==> deliver[k],
{
    let mut rounds: u32 = 0;
    loop
        invariant rounds <= limit, deliver.len() >= limit, forall|k: int| 0 <= k < rounds ==> deliver[k],
        decreases limit - rounds
    {
        if rounds == limit { return (true, rounds); }
        if !deliver[rounds as usize] { return (false, rounds); }
        rounds += 1;
    }
}

/// An effect slot's state: pending (to look at), to deliver, its mark.
pub struct Fx { pub pending: bool, pub deliver: bool, pub clean: bool }

/// `rounds_exceeded`: every effect still pending is taken off, brought up
/// to date (`refresh`: clean) and not delivered.
pub open spec fn exceeded(fx: Seq<Fx>) -> Seq<Fx> {
    Seq::new(fx.len(), |e: int| if fx[e].pending { Fx { pending: false, deliver: false, clean: true } } else { fx[e] })
}

/// After it: nothing pending, nothing of what was pending to deliver, and
/// every effect clean that was clean or pending. (`refresh` keeps
/// `pull.rs`'s invariant, so a later write to what a dropped effect reads
/// marks it again: it is not left clean over a dirty source.)
pub proof fn lemma_exceeded(fx: Seq<Fx>)
    ensures
        forall|e: int| 0 <= e < fx.len() ==> !#[trigger] exceeded(fx)[e].pending,
        forall|e: int| 0 <= e < fx.len() && fx[e].pending ==> !#[trigger] exceeded(fx)[e].deliver && exceeded(fx)[e].clean,
        forall|e: int| 0 <= e < fx.len() && !fx[e].pending ==> #[trigger] exceeded(fx)[e] == fx[e],
{}

/// What it leaves wrong in the version before (dropping without bringing
/// up to date): a pending effect is dirty or checked, and dropped so it
/// stays so while nothing marks it again (its sources marked already:
/// propagation stops at marked slots), so a later write would not reach
/// it: the fix brings it up to date. Here: the fix's result differs.
pub open spec fn exceeded_old(fx: Seq<Fx>) -> Seq<Fx> {
    Seq::new(fx.len(), |e: int| if fx[e].pending { Fx { pending: false, deliver: false, ..fx[e] } } else { fx[e] })
}

pub proof fn lemma_old_left_marked(f: Fx)
    requires f.pending, !f.clean,
    ensures !exceeded_old(seq![f])[0].clean, exceeded(seq![f])[0].clean,
{}

// ------------------------------------------------------------ bindings

/// A round's entry: its creation number, whether it is a binding.
pub struct Entry { pub made: u64, pub binding: bool }

/// Creation numbers: an effect's below `LATE`, a binding's `LATE` set.
pub open spec fn numbered(round: Seq<Entry>) -> bool {
    forall|i: int| 0 <= i < round.len() ==> (#[trigger] round[i].binding <==> round[i].made >= LATE)
}

pub open spec fn sorted(round: Seq<Entry>) -> bool {
    forall|i: int, j: int| 0 <= i < j < round.len() ==> round[i].made <= round[j].made
}

/// Sorted by creation number, every effect comes before every binding.
pub proof fn lemma_effects_first(round: Seq<Entry>, i: int, j: int)
    requires numbered(round), sorted(round), 0 <= i < round.len(), 0 <= j < round.len(), !round[i].binding, round[j].binding,
    ensures i < j,
{
    if j <= i { if j < i { assert(round[j].made <= round[i].made); } }
}

/// A round delivered: `writes[i]`, the effect at `i` makes effects pending
/// (it wrote what one reads). Bindings deliver iff no effect is pending
/// when their turn comes (`effects_pending`), else go back to pending.
/// Gives which entries delivered.
pub fn deliver_round(round: &Vec<Entry>, writes: &Vec<bool>) -> (delivered: Vec<bool>)
    requires round.len() == writes.len(), numbered(round@), sorted(round@),
    ensures
        delivered.len() == round.len(),
        // Effects all deliver.
        forall|i: int| 0 <= i < round.len() && !round[i].binding ==> #[trigger] delivered[i],
        // A binding delivers iff no effect of the round made effects pending.
        forall|i: int| 0 <= i < round.len() && round[i].binding ==>
            (#[trigger] delivered[i] <==> forall|e: int| 0 <= e < round.len() && !round[e].binding ==> !writes[e]),
{
    let mut delivered: Vec<bool> = Vec::new();
    // Effects made pending by this round's applies so far.
    let mut pending = false;
    let mut i = 0;
    while i < round.len()
        invariant
            i <= round.len(), round.len() == writes.len(), numbered(round@), sorted(round@), delivered.len() == i,
            pending <==> exists|e: int| 0 <= e < i && !round[e].binding && writes[e],
            forall|k: int| 0 <= k < i && !round[k].binding ==> #[trigger] delivered[k],
            forall|k: int| 0 <= k < i && round[k].binding ==> (#[trigger] delivered[k] <==> !pending),
        decreases round.len() - i
    {
        if round[i].binding {
            // Every effect of the round came before it: `pending` is final.
            proof {
                assert forall|e: int| i < e < round.len() implies #[trigger] round[e].binding by {
                    if !round[e].binding { lemma_effects_first(round@, e, i as int); }
                }
            }
            delivered.push(!pending);
        } else {
            if writes[i] { pending = true; }
            delivered.push(true);
            proof {
                // No binding before an effect.
                assert forall|k: int| 0 <= k < i implies !#[trigger] round[k].binding by {
                    if round[k].binding { lemma_effects_first(round@, i as int, k); }
                }
            }
        }
        i += 1;
    }
    proof {
        assert forall|i: int| 0 <= i < round.len() && round[i].binding implies
            (#[trigger] delivered[i] <==> forall|e: int| 0 <= e < round.len() && !round[e].binding ==> !writes[e]) by {
            if pending {
                let e = choose|e: int| 0 <= e < round.len() && !round[e].binding && writes[e];
            }
        }
    }
    delivered
}

} // verus!
