//! craft_planes' values against evaluation from scratch, and the absence
//! of glitches. The graph is acyclic: each slot has a ghost rank above its
//! sources' (`rank`; creation order is not one, since `Cx::at` makes a
//! family member when an older rule reads it, and slots are reused; a cycle
//! panics through the COMPUTING bit, `Cx::run`); inputs hold values written, a derived slot's value is its
//! rule (`(g.rule)(x, args)`, any deterministic function) of its sources'
//! values. Each derived slot remembers what it saw of each source when it
//! last ran (`seen`). Marks are CLEAN, CHECK or DIRTY.
//!
//! Invariants:
//! - `computed`: a derived slot's value is its rule of what it saw;
//! - `noticed`: a source whose value differs from what a reader saw has
//!   that reader DIRTY (every change marks its readers: `changed`);
//! - `inv` (`pull.rs`): no clean reader of a source that is not clean.
//!
//! Proved:
//! - every transition keeps them: a write (its readers DIRTY, marks only
//!   raised, `pull.rs` proving the propagation keeps `inv`), a run (sources
//!   clean: it sees them, its value its rule of them; a changed value marks
//!   its readers DIRTY), a check that finds no source changed (CLEAN
//!   without running);
//! - **from-scratch consistency**: under them, a clean slot's value is its
//!   value evaluated from scratch over the inputs now (`scratch`);
//! - **glitch freedom**: a read in a rule brings the slot up to date first
//!   (`refresh`, which `pull.rs` proves leaves it CLEAN) and rules cannot
//!   write (`&Cx`), so every value a run reads is from scratch over one and
//!   the same inputs: no run sees a mix of old and new values, and an
//!   effect delivers what its compute gives over the inputs of its round.
use vstd::prelude::*;

verus! {

pub open spec fn clean() -> u8 { 0 }
pub open spec fn check() -> u8 { 1 }
pub open spec fn dirty() -> u8 { 2 }

pub struct G {
    /// A derived slot's rule: any deterministic function of its sources'
    /// values, in order (the proofs hold for every one).
    pub rule: spec_fn(int, Seq<int>) -> int,
    /// Inputs are the slots with no rule.
    pub input: Seq<bool>,
    pub srcs: Seq<Seq<int>>,
    /// Ghost: a rank above each source's (the graph is acyclic).
    pub rank: Seq<nat>,
    pub vals: Seq<int>,
    pub marks: Seq<u8>,
    /// What each derived slot saw of each source when it last ran.
    pub seen: Seq<Seq<int>>,
}

pub open spec fn wf(g: G) -> bool {
    let n = g.vals.len();
    &&& g.input.len() == n && g.srcs.len() == n && g.marks.len() == n && g.seen.len() == n && g.rank.len() == n
    &&& forall|x: int| 0 <= x < n ==> #[trigger] g.marks[x] <= 2
    &&& forall|x: int| 0 <= x < n ==> #[trigger] g.seen[x].len() == g.srcs[x].len()
    &&& forall|x: int, k: int| 0 <= x < n && 0 <= k < g.srcs[x].len() ==> 0 <= #[trigger] g.srcs[x][k] < n && g.rank[g.srcs[x][k]] < g.rank[x]
    // An input reads nothing and is always clean.
    &&& forall|x: int| 0 <= x < n && #[trigger] g.input[x] ==> g.srcs[x].len() == 0 && g.marks[x] == clean()
}

/// Slot `x`'s sources' values now.
pub open spec fn args(g: G, x: int) -> Seq<int> { Seq::new(g.srcs[x].len(), |k: int| g.vals[g.srcs[x][k]]) }

pub open spec fn computed(g: G) -> bool {
    forall|x: int| 0 <= x < g.vals.len() && !g.input[x] ==> #[trigger] g.vals[x] == (g.rule)(x, g.seen[x])
}

pub open spec fn noticed(g: G) -> bool {
    forall|x: int, k: int| 0 <= x < g.vals.len() && 0 <= k < g.srcs[x].len() && #[trigger] g.seen[x][k] != g.vals[g.srcs[x][k]] ==> g.marks[x] == dirty()
}

/// No clean reader of a source that is not clean (`pull.rs`'s `inv`).
pub open spec fn inv_of(srcs: Seq<Seq<int>>, marks: Seq<u8>) -> bool {
    forall|x: int, k: int| 0 <= x < marks.len() && 0 <= k < srcs[x].len() && #[trigger] marks[srcs[x][k]] != clean() ==> marks[x] != clean()
}
pub open spec fn inv(g: G) -> bool { inv_of(g.srcs, g.marks) }

pub open spec fn ok(g: G) -> bool { wf(g) && computed(g) && noticed(g) && inv(g) }

/// Slot `x` evaluated from scratch over the inputs now.
pub open spec fn scratch(g: G, x: int) -> int
    decreases (if 0 <= x < g.rank.len() { g.rank[x] } else { 0 }), 1int
{
    if !(0 <= x < g.vals.len()) || g.input[x] { g.vals[x] } else { (g.rule)(x, scratch_args(g, x)) }
}

/// Slot `x`'s sources from scratch.
pub open spec fn scratch_args(g: G, x: int) -> Seq<int>
    decreases (if 0 <= x < g.rank.len() { g.rank[x] } else { 0 }), 0int
{
    Seq::new(g.srcs[x].len(), |k: int| if 0 <= x < g.rank.len() && 0 <= g.srcs[x][k] < g.rank.len() && g.rank[g.srcs[x][k]] < g.rank[x] { scratch(g, g.srcs[x][k]) } else { 0 })
}

// ------------------------------------------------------------ from scratch

/// A clean slot's value is its value from scratch.
pub proof fn lemma_from_scratch(g: G, x: int)
    requires ok(g), 0 <= x < g.vals.len(), g.marks[x] == clean(),
    ensures g.vals[x] == scratch(g, x),
    decreases g.rank[x]
{
    if !g.input[x] {
        let fresh = scratch_args(g, x);
        assert(scratch(g, x) == (g.rule)(x, fresh));
        assert(g.vals[x] == (g.rule)(x, g.seen[x]));
        assert forall|k: int| 0 <= k < g.srcs[x].len() implies #[trigger] g.seen[x][k] == fresh[k] by {
            let s = g.srcs[x][k];
            assert(0 <= s < g.vals.len() && g.rank[s] < g.rank[x]);
            // Its source is clean (`inv`), so its own value is from scratch;
            // the reader is clean, so it saw that value (`noticed`).
            if g.marks[s] != clean() { assert(g.marks[x] != clean()); }
            lemma_from_scratch(g, s);
            if g.seen[x][k] != g.vals[s] { assert(g.marks[x] == dirty()); }
        }
        assert(g.seen[x] =~= fresh);
    } else {
        assert(scratch(g, x) == g.vals[x]);
    }
}

// ------------------------------------------------------------ transitions

/// Input `i` written `v`; `m` the marks after propagation: its readers
/// DIRTY, marks only raised, `inv` kept (what `pull.rs`'s `write` proves).
pub open spec fn write(g: G, i: int, v: int, m: Seq<u8>) -> G { G { vals: g.vals.update(i, v), marks: m, ..g } }

pub open spec fn raised(g: G, m: Seq<u8>) -> bool {
    &&& m.len() == g.marks.len()
    &&& forall|x: int| 0 <= x < m.len() ==> #[trigger] m[x] <= 2 && (g.marks[x] != clean() ==> m[x] != clean()) && (g.marks[x] == dirty() ==> m[x] == dirty())
    // Marking reaches readers only: an input (no reader of anything) stays
    // clean.
    &&& forall|x: int| 0 <= x < m.len() && #[trigger] g.input[x] ==> m[x] == clean()
}

pub proof fn lemma_write(g: G, i: int, v: int, m: Seq<u8>)
    requires ok(g), 0 <= i < g.vals.len(), g.input[i], raised(g, m), m[i] == clean(),
        forall|x: int, k: int| 0 <= x < g.vals.len() && 0 <= k < g.srcs[x].len() && #[trigger] g.srcs[x][k] == i ==> m[x] == dirty(),
        inv_of(g.srcs, m),
    ensures ok(write(g, i, v, m)),
{
    let h = write(g, i, v, m);
    assert(noticed(h)) by {
        assert forall|x: int, k: int| 0 <= x < h.vals.len() && 0 <= k < h.srcs[x].len() && #[trigger] h.seen[x][k] != h.vals[h.srcs[x][k]] implies h.marks[x] == dirty() by {
            if h.srcs[x][k] != i { assert(g.seen[x][k] != g.vals[g.srcs[x][k]]); }
        }
    }
    assert(inv(h));
}

/// Derived slot `y` runs, its sources clean: it sees them, its value its
/// rule of them, CLEAN; `m` the marks after: if its value changed, its
/// readers DIRTY (marks only raised elsewhere, `inv` kept).
pub open spec fn run(g: G, y: int, m: Seq<u8>) -> G {
    G { vals: g.vals.update(y, (g.rule)(y, args(g, y))), seen: g.seen.update(y, args(g, y)), marks: m, ..g }
}

pub proof fn lemma_run(g: G, y: int, m: Seq<u8>)
    requires ok(g), 0 <= y < g.vals.len(), !g.input[y],
        forall|k: int| 0 <= k < g.srcs[y].len() ==> #[trigger] g.marks[g.srcs[y][k]] == clean(),
        m.len() == g.marks.len(), m[y] == clean(),
        forall|x: int| 0 <= x < m.len() && x != y ==> #[trigger] m[x] <= 2 && (g.marks[x] != clean() ==> m[x] != clean()) && (g.marks[x] == dirty() ==> m[x] == dirty()),
        forall|x: int| 0 <= x < m.len() && #[trigger] g.input[x] ==> m[x] == clean(),
        (g.rule)(y, args(g, y)) != g.vals[y] ==> forall|x: int, k: int| 0 <= x < g.vals.len() && 0 <= k < g.srcs[x].len() && #[trigger] g.srcs[x][k] == y ==> m[x] == dirty(),
        inv_of(g.srcs, m),
    ensures ok(run(g, y, m)),
{
    let h = run(g, y, m);
    let a = args(g, y);
    assert(h.seen[y] =~= a);
    assert(wf(h)) by {
        assert forall|x: int| 0 <= x < h.vals.len() implies #[trigger] h.seen[x].len() == h.srcs[x].len() by {}
        assert forall|x: int| 0 <= x < h.vals.len() && #[trigger] h.input[x] implies h.srcs[x].len() == 0 && h.marks[x] == clean() by {
            assert(x != y);
        }
    }
    assert(computed(h)) by {
        assert forall|x: int| 0 <= x < h.vals.len() && !h.input[x] implies #[trigger] h.vals[x] == (g.rule)(x, h.seen[x]) by {
            if x != y { assert(g.vals[x] == (g.rule)(x, g.seen[x])); }
        }
    }
    assert(noticed(h)) by {
        assert forall|x: int, k: int| 0 <= x < h.vals.len() && 0 <= k < h.srcs[x].len() && #[trigger] h.seen[x][k] != h.vals[h.srcs[x][k]] implies h.marks[x] == dirty() by {
            let s = g.srcs[x][k];
            if x == y {
                // It saw its sources now (none is `y`: ranks rise).
                assert(g.rank[s] < g.rank[y]);
                assert(h.seen[y][k] == g.vals[s]);
            } else if s == y {
                if (g.rule)(y, a) == g.vals[y] { assert(g.seen[x][k] != g.vals[y]); } else {}
            } else {
                assert(g.seen[x][k] != g.vals[s]);
            }
        }
    }
    assert(inv(h));
}

/// A CHECK slot whose sources were all brought up to date (CLEAN) and none
/// changed: CLEAN without running (`check_in`).
pub open spec fn settle_check(g: G, x: int) -> G { G { marks: g.marks.update(x, clean()), ..g } }

pub proof fn lemma_settle_check(g: G, x: int)
    requires ok(g), 0 <= x < g.vals.len(), g.marks[x] == check(),
        forall|k: int| 0 <= k < g.srcs[x].len() ==> #[trigger] g.marks[g.srcs[x][k]] == clean(),
    ensures ok(settle_check(g, x)),
{
    let h = settle_check(g, x);
    assert(noticed(h)) by {
        assert forall|z: int, k: int| 0 <= z < h.vals.len() && 0 <= k < h.srcs[z].len() && #[trigger] h.seen[z][k] != h.vals[h.srcs[z][k]] implies h.marks[z] == dirty() by {
            assert(g.marks[z] == dirty());
            assert(z != x);
        }
    }
    assert(inv(h)) by {
        assert forall|z: int, k: int| 0 <= z < h.vals.len() && 0 <= k < h.srcs[z].len() && #[trigger] h.marks[h.srcs[z][k]] != clean() implies h.marks[z] != clean() by {
            if g.srcs[z][k] != x { assert(g.marks[g.srcs[z][k]] != clean()); assert(g.marks[z] != clean()); if z == x { assert(g.marks[g.srcs[x][k]] == clean()); } }
        }
    }
    assert(wf(h)) by {
        assert forall|z: int| 0 <= z < h.vals.len() && #[trigger] h.input[z] implies h.srcs[z].len() == 0 && h.marks[z] == clean() by {}
    }
}

// ------------------------------------------------------------ no glitches

/// A read in a rule: the slot brought up to date (`refresh`: CLEAN, which
/// `pull.rs` proves, keeping the invariants, which the transitions above
/// prove), then its value. Rules get `&Cx` and cannot write, so a run's
/// reads see one state: each value is from scratch over the same inputs.
pub proof fn lemma_reads_are_consistent(g: G, xs: Seq<int>)
    requires ok(g), forall|j: int| 0 <= j < xs.len() ==> 0 <= #[trigger] xs[j] < g.vals.len() && g.marks[xs[j]] == clean(),
    ensures forall|j: int| 0 <= j < xs.len() ==> #[trigger] g.vals[xs[j]] == scratch(g, xs[j]),
{
    assert forall|j: int| 0 <= j < xs.len() implies #[trigger] g.vals[xs[j]] == scratch(g, xs[j]) by {
        lemma_from_scratch(g, xs[j]);
    }
}

/// The diamond: `b` and `c` read input `a`, `d` reads `b` and `c`. Clean,
/// `d`'s value is its rule of `b`'s and `c`'s values from scratch: never
/// one from before a write of `a` with one from after.
pub proof fn lemma_diamond(g: G)
    requires ok(g), g.vals.len() == 4, g.input[0], !g.input[1], !g.input[2], !g.input[3],
        g.srcs[1] == seq![0int], g.srcs[2] == seq![0int], g.srcs[3] == seq![1int, 2int],
        g.marks[3] == clean(),
    ensures g.vals[3] == (g.rule)(3, seq![(g.rule)(1, seq![g.vals[0]]), (g.rule)(2, seq![g.vals[0]])]),
{
    lemma_from_scratch(g, 3);
    assert(scratch(g, 0) == g.vals[0]);
    let (a1, a2, a3) = (scratch_args(g, 1), scratch_args(g, 2), scratch_args(g, 3));
    assert(a1 =~= seq![g.vals[0]]);
    assert(a2 =~= seq![g.vals[0]]);
    assert(scratch(g, 1) == (g.rule)(1, a1));
    assert(scratch(g, 2) == (g.rule)(2, a2));
    assert(a3 =~= seq![scratch(g, 1), scratch(g, 2)]);
    assert(scratch(g, 3) == (g.rule)(3, a3));
}

} // verus!
