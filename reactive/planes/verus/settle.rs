//! craft_planes' `settle` (`src/par.rs`: `level`, `run_level`, `work`,
//! `ready`, `run_block`; reads on a thread go through `fetch`/`refresh`
//! with `running == PAR`, which stop (`wait_for`, `conflict`) at a cell not
//! fresh).
//!
//! Claims. A level is a list of blocks (each a family's block of 64 slots,
//! once: `level` walks the families' blocks once). The list is cut into
//! one run per thread at rising edges (`cuts`); each run has a cursor, at
//! its run's start. A thread claims by `fetch_add` on a run's cursor (its
//! own first, then the others'), the claim valid below the run's end.
//! Modelled as any interleaving of claims: claim `e` on run `r` returns the
//! run's start plus the number of claims on `r` before it (what an atomic
//! `fetch_add` gives).
//!
//! The cuts themselves (rising, from 0 to the level's length, each its
//! part's first block) are verified as shipped: `src/level_cuts.rs`,
//! through `shipped.rs`. They are this model's premise (`wf_claims`).
//!
//! Proved: no block is claimed twice (two threads never write one block's
//! values: the unsynchronized writes, and the block's line, are one
//! thread's); every valid claim is in its run; once every cursor has
//! passed its run's end, every block of the level was claimed.
//!
//! Freshness. During a level no mark changes (threads write only claimed
//! slots' values). The level is the slots marked dirty or check (not both:
//! disposed). A slot runs only if every source it read last time is fresh
//! (`ready`); a read on a thread of a derived cell not fresh stops the rule
//! (`wait_for`). Proved: a slot written in the level (claimed, run) is
//! never read in it; every value a rule reads in the level is of a fresh
//! cell (so, by `dynamic.rs`, the run answers the from-scratch value).
use vstd::prelude::*;

verus! {

// ------------------------------------------------------------ claims

/// Cut `r`'s start (`cuts` rising, `runs + 1` of them).
pub open spec fn rising(cuts: Seq<int>) -> bool { forall|a: int, b: int| 0 <= a <= b < cuts.len() ==> cuts[a] <= cuts[b] }

/// Claims before `e` on run `r`.
pub open spec fn before(claims: Seq<int>, e: int, r: int) -> nat
    decreases e
{
    if e <= 0 { 0 } else { before(claims, e - 1, r) + if claims[e - 1] == r { 1nat } else { 0nat } }
}

/// What claim `e` gets: its run's start plus the claims on it before.
pub open spec fn got(cuts: Seq<int>, claims: Seq<int>, e: int) -> int { cuts[claims[e]] + before(claims, e, claims[e]) }

/// It is valid: below its run's end.
pub open spec fn valid(cuts: Seq<int>, claims: Seq<int>, e: int) -> bool { got(cuts, claims, e) < cuts[claims[e] + 1] }

pub open spec fn wf_claims(cuts: Seq<int>, claims: Seq<int>) -> bool {
    &&& cuts.len() >= 2 && rising(cuts)
    &&& forall|e: int| 0 <= e < claims.len() ==> 0 <= #[trigger] claims[e] < cuts.len() - 1
}

pub proof fn lemma_before_mono(claims: Seq<int>, a: int, b: int, r: int)
    requires 0 <= a <= b <= claims.len(),
    ensures before(claims, a, r) <= before(claims, b, r),
    decreases b - a
{
    if a < b { lemma_before_mono(claims, a, b - 1, r); }
}

/// A later claim on the same run gets more.
pub proof fn lemma_later_gets_more(claims: Seq<int>, a: int, b: int)
    requires 0 <= a < b < claims.len(), claims[a] == claims[b],
    ensures before(claims, a, claims[a]) < before(claims, b, claims[b]),
{
    lemma_before_mono(claims, a + 1, b, claims[a]);
}

/// No block claimed twice, and each valid claim is in its run.
pub proof fn lemma_claims_disjoint(cuts: Seq<int>, claims: Seq<int>, a: int, b: int)
    requires wf_claims(cuts, claims), 0 <= a < b < claims.len(), valid(cuts, claims, a), valid(cuts, claims, b),
    ensures got(cuts, claims, a) != got(cuts, claims, b),
        cuts[claims[a]] <= got(cuts, claims, a) < cuts[claims[a] + 1],
{
    let (ra, rb) = (claims[a], claims[b]);
    if ra == rb { lemma_later_gets_more(claims, a, b); }
    else if ra < rb { assert(cuts[ra + 1] <= cuts[rb]); }
    else { assert(cuts[rb + 1] <= cuts[ra]); }
}

/// Once each run's claims reach its end, every block of the run was got:
/// block `i` of run `r` by the claim on `r` that came `i - start`th.
pub proof fn lemma_claims_complete(cuts: Seq<int>, claims: Seq<int>, r: int, i: int)
    requires wf_claims(cuts, claims), 0 <= r < cuts.len() - 1, cuts[r] <= i < cuts[r + 1],
        before(claims, claims.len() as int, r) >= cuts[r + 1] - cuts[r],
    ensures exists|e: int| 0 <= e < claims.len() && claims[e] == r && #[trigger] got(cuts, claims, e) == i,
{
    let e = lemma_nth(claims, claims.len() as int, r, (i - cuts[r]) as nat);
    assert(got(cuts, claims, e) == cuts[r] + (i - cuts[r]));
    assert(0 <= e < claims.len() && claims[e] == r && got(cuts, claims, e) == i);
}

/// The claim on `r` that had `n` claims on `r` before it (fewer than all
/// of them up to `upto`).
pub proof fn lemma_nth(claims: Seq<int>, upto: int, r: int, n: nat) -> (e: int)
    requires 0 <= upto <= claims.len(), n < before(claims, upto, r),
    ensures 0 <= e < upto, claims[e] == r, before(claims, e, r) == n,
    decreases upto
{
    if before(claims, upto - 1, r) > n { lemma_nth(claims, upto - 1, r, n) } else { upto - 1 }
}

// ------------------------------------------------------------ freshness

pub open spec fn clean() -> u8 { 0 }
pub open spec fn check() -> u8 { 1 }
pub open spec fn dirty() -> u8 { 2 }

/// The marks during the level (unchanged), whether each slot is an input,
/// each slot's sources (last run's).
pub struct L { pub marks: Seq<u8>, pub input: Seq<bool>, pub srcs: Seq<Seq<int>> }

/// In the level: marked dirty or check, not disposed (both).
pub open spec fn in_level(l: L, x: int) -> bool { !l.input[x] && l.marks[x] != clean() }

/// May be read on a thread: an input, or a fresh cell (`refresh` with
/// `running == PAR` stops at any other: `wait_for`).
pub open spec fn readable(l: L, y: int) -> bool { l.input[y] || l.marks[y] == clean() }

/// `ready`: every source it read last time readable.
pub open spec fn ready(l: L, x: int) -> bool { forall|k: int| 0 <= k < l.srcs[x].len() ==> readable(l, #[trigger] l.srcs[x][k]) }

/// A run on a thread: slot `x` of the level, ready, its reads `reads` (a
/// rule that read anything else stopped before keeping a value).
pub open spec fn ran(l: L, x: int, reads: Seq<int>) -> bool {
    in_level(l, x) && ready(l, x) && forall|k: int| 0 <= k < reads.len() ==> readable(l, #[trigger] reads[k])
}

/// No slot written in the level (one that ran) is read in it: the level's
/// writes and reads touch different cells, so the threads share no value
/// being written.
pub proof fn lemma_no_read_of_a_write(l: L, x: int, reads: Seq<int>, y: int, yreads: Seq<int>, k: int)
    requires ran(l, x, reads), ran(l, y, yreads), 0 <= k < yreads.len(),
    ensures yreads[k] != x,
{
    assert(readable(l, yreads[k]));
}

/// Every value a run reads is of a fresh cell or an input: what
/// `dynamic.rs`'s `lemma_run_is_from_scratch` asks.
pub proof fn lemma_reads_fresh(l: L, x: int, reads: Seq<int>, k: int)
    requires ran(l, x, reads), 0 <= k < reads.len(),
    ensures l.input[reads[k]] || l.marks[reads[k]] == clean(),
{}

/// A slot not ready waits for a later level (`Some(false)`): it is not run
/// over a source that is not fresh.
pub proof fn lemma_not_ready_waits(l: L, x: int, k: int)
    requires in_level(l, x), 0 <= k < l.srcs[x].len(), !readable(l, l.srcs[x][k]),
    ensures !ready(l, x),
{}

} // verus!
