//! craft_planes' consistency with dependencies that change from run to run
//! (`record`, `reconcile`: a rule's sources are what its last run read).
//! `consistency.rs` fixes each slot's sources; here a rule is a process:
//! given the values it has read so far, it reads another slot (one made
//! before it) or answers (`step`). Which slots it reads may depend on what
//! it read (`if cx[c] % 2 == 0 { cx[a] } else { cx[b] }`). Deterministic:
//! the same values read, the same next step.
//!
//! Each derived slot keeps its last run's trace: the slots it read, the
//! values it saw, in order (`reads`, `seen`). Invariants:
//! - `computed`: the trace is its rule's run fed those values, and the
//!   slot's value is what the run answered;
//! - `noticed`: a slot read whose value now differs from what was seen has
//!   the reader DIRTY;
//! - `inv`: no clean reader of a slot it read that is not clean.
//!
//! A from-scratch valuation: inputs their values, every derived slot the
//! answer of its rule run on the valuation's values (`from_scratch`).
//!
//! Proved:
//! - two runs of a rule fed the same valuation are the same run
//!   (`lemma_unique`): a from-scratch value is determined;
//! - **consistency**: a clean slot's value is its value in every
//!   from-scratch valuation (`lemma_consistent`), whichever slots its rule
//!   read: the slots it would read now are the ones it read, because what
//!   it read is unchanged;
//! - writes, runs (each read slot brought up to date before it is read:
//!   clean) and checks that find nothing changed keep the invariants;
//! - **no glitch**: a run whose reads are all of clean slots answers the
//!   from-scratch value (`lemma_run_is_from_scratch`).
use vstd::prelude::*;

verus! {

pub enum Step { Read(int), Answer(int) }

pub open spec fn clean() -> u8 { 0 }
pub open spec fn dirty() -> u8 { 2 }

pub struct G {
    /// A rule: given its slot and the values read so far, its next step.
    pub step: spec_fn(int, Seq<int>) -> Step,
    pub input: Seq<bool>,
    pub vals: Seq<int>,
    pub marks: Seq<u8>,
    pub reads: Seq<Seq<int>>,
    pub seen: Seq<Seq<int>>,
}

/// A rule reads only slots made before its own.
pub open spec fn reads_before(step: spec_fn(int, Seq<int>) -> Step) -> bool {
    forall|x: int, vs: Seq<int>| #![trigger step(x, vs)] match step(x, vs) { Step::Read(s) => 0 <= s < x, Step::Answer(_) => true }
}

/// `(reads, seen)` is a run of `x`'s rule answering `v`: each read the
/// step after the values before it, then the answer.
pub open spec fn run_of(step: spec_fn(int, Seq<int>) -> Step, x: int, reads: Seq<int>, seen: Seq<int>, v: int) -> bool {
    &&& reads.len() == seen.len()
    &&& forall|k: int| 0 <= k < reads.len() ==> #[trigger] step(x, seen.subrange(0, k)) == Step::Read(reads[k])
    &&& step(x, seen) == Step::Answer(v)
}

/// A run fed valuation `f`: each value seen is `f` of the slot read.
pub open spec fn fed(f: Seq<int>, reads: Seq<int>, seen: Seq<int>) -> bool {
    reads.len() == seen.len() && forall|k: int| 0 <= k < reads.len() ==> 0 <= #[trigger] reads[k] < f.len() && seen[k] == f[reads[k]]
}

pub open spec fn wf(g: G) -> bool {
    let n = g.vals.len();
    &&& reads_before(g.step)
    &&& g.input.len() == n && g.marks.len() == n && g.reads.len() == n && g.seen.len() == n
    &&& forall|x: int| 0 <= x < n ==> #[trigger] g.marks[x] <= 2
    &&& forall|x: int| 0 <= x < n && #[trigger] g.input[x] ==> g.reads[x].len() == 0 && g.marks[x] == clean()
}

pub open spec fn computed(g: G) -> bool {
    forall|x: int| 0 <= x < g.vals.len() && !#[trigger] g.input[x] ==> run_of(g.step, x, g.reads[x], g.seen[x], g.vals[x])
}

pub open spec fn noticed(g: G) -> bool {
    forall|x: int, k: int| 0 <= x < g.vals.len() && 0 <= k < g.reads[x].len() && #[trigger] g.seen[x][k] != g.vals[g.reads[x][k]] ==> g.marks[x] == dirty()
}

pub open spec fn inv(g: G) -> bool {
    forall|x: int, k: int| 0 <= x < g.vals.len() && 0 <= k < g.reads[x].len() && #[trigger] g.marks[g.reads[x][k]] != clean() ==> g.marks[x] != clean()
}

pub open spec fn ok(g: G) -> bool { wf(g) && computed(g) && noticed(g) && inv(g) }

/// A from-scratch valuation: inputs as they are, each derived slot what
/// its rule answers run on the valuation.
pub open spec fn from_scratch(g: G, f: Seq<int>) -> bool {
    &&& f.len() == g.vals.len()
    &&& forall|x: int| 0 <= x < f.len() && #[trigger] g.input[x] ==> f[x] == g.vals[x]
    &&& forall|x: int| 0 <= x < f.len() && !#[trigger] g.input[x] ==> exists|r: Seq<int>, s: Seq<int>| run_of(g.step, x, r, s, f[x]) && fed(f, r, s)
}

// ------------------------------------------------------------ runs are determined

/// Two runs of the same rule fed the same valuation agree on their first
/// `k` reads (and so on what they saw).
pub proof fn lemma_prefix(step: spec_fn(int, Seq<int>) -> Step, x: int, f: Seq<int>, r1: Seq<int>, s1: Seq<int>, v1: int, r2: Seq<int>, s2: Seq<int>, v2: int, k: int)
    requires run_of(step, x, r1, s1, v1), run_of(step, x, r2, s2, v2), fed(f, r1, s1), fed(f, r2, s2), 0 <= k <= r1.len(), k <= r2.len(),
    ensures s1.subrange(0, k) == s2.subrange(0, k), r1.subrange(0, k) == r2.subrange(0, k),
    decreases k
{
    if k > 0 {
        lemma_prefix(step, x, f, r1, s1, v1, r2, s2, v2, k - 1);
        assert(step(x, s1.subrange(0, k - 1)) == Step::Read(r1[k - 1]));
        assert(step(x, s2.subrange(0, k - 1)) == Step::Read(r2[k - 1]));
        assert(r1[k - 1] == r2[k - 1]);
        assert(s1[k - 1] == f[r1[k - 1]] && s2[k - 1] == f[r2[k - 1]]);
        assert(s1.subrange(0, k) =~= s1.subrange(0, k - 1).push(s1[k - 1]));
        assert(s2.subrange(0, k) =~= s2.subrange(0, k - 1).push(s2[k - 1]));
        assert(r1.subrange(0, k) =~= r1.subrange(0, k - 1).push(r1[k - 1]));
        assert(r2.subrange(0, k) =~= r2.subrange(0, k - 1).push(r2[k - 1]));
    }
}

/// So they are the same run, with the same answer.
pub proof fn lemma_unique(step: spec_fn(int, Seq<int>) -> Step, x: int, f: Seq<int>, r1: Seq<int>, s1: Seq<int>, v1: int, r2: Seq<int>, s2: Seq<int>, v2: int)
    requires run_of(step, x, r1, s1, v1), run_of(step, x, r2, s2, v2), fed(f, r1, s1), fed(f, r2, s2),
    ensures r1 == r2, s1 == s2, v1 == v2,
{
    let m = if r1.len() <= r2.len() { r1.len() as int } else { r2.len() as int };
    lemma_prefix(step, x, f, r1, s1, v1, r2, s2, v2, m);
    if r1.len() < r2.len() {
        // The first answered where the second read on: the same values.
        assert(s1 =~= s1.subrange(0, m));
        assert(step(x, s2.subrange(0, m)) == Step::Read(r2[m]));
        assert(step(x, s1) == Step::Answer(v1));
    } else if r2.len() < r1.len() {
        assert(s2 =~= s2.subrange(0, m));
        assert(step(x, s1.subrange(0, m)) == Step::Read(r1[m]));
        assert(step(x, s2) == Step::Answer(v2));
    }
    assert(s1 =~= s1.subrange(0, m) && s2 =~= s2.subrange(0, m));
    assert(r1 =~= r1.subrange(0, m) && r2 =~= r2.subrange(0, m));
}

// ------------------------------------------------------------ consistency

/// A clean slot's value is its value in every from-scratch valuation.
pub proof fn lemma_consistent(g: G, f: Seq<int>, x: int)
    requires ok(g), from_scratch(g, f), 0 <= x < g.vals.len(), g.marks[x] == clean(),
    ensures g.vals[x] == f[x],
    decreases x
{
    if !g.input[x] {
        let (r, s) = (g.reads[x], g.seen[x]);
        assert(run_of(g.step, x, r, s, g.vals[x]));
        // What it read is clean (`inv`), so from scratch; and it saw what is
        // there now (`noticed`, it is clean): its run is fed `f`.
        assert forall|k: int| 0 <= k < r.len() implies 0 <= #[trigger] r[k] < f.len() && s[k] == f[r[k]] by {
            assert((g.step)(x, s.subrange(0, k)) == Step::Read(r[k]));
            assert(0 <= r[k] < x);
            if g.marks[r[k]] != clean() { assert(g.marks[x] != clean()); }
            lemma_consistent(g, f, r[k]);
            if s[k] != g.vals[r[k]] { assert(g.marks[x] == dirty()); }
        }
        let (r2, s2) = choose|r2: Seq<int>, s2: Seq<int>| run_of(g.step, x, r2, s2, f[x]) && fed(f, r2, s2);
        lemma_unique(g.step, x, f, r, s, g.vals[x], r2, s2, f[x]);
    }
}

// ------------------------------------------------------------ transitions

/// Input `i` written `v`; `m` the marks after propagation: readers of `i`
/// DIRTY, marks only raised, inputs clean, `inv` kept (`pull.rs`).
pub open spec fn write(g: G, i: int, v: int, m: Seq<u8>) -> G { G { vals: g.vals.update(i, v), marks: m, ..g } }

pub open spec fn raised(g: G, m: Seq<u8>) -> bool {
    &&& m.len() == g.marks.len()
    &&& forall|x: int| 0 <= x < m.len() ==> #[trigger] m[x] <= 2 && (g.marks[x] != clean() ==> m[x] != clean()) && (g.marks[x] == dirty() ==> m[x] == dirty())
    &&& forall|x: int| 0 <= x < m.len() && #[trigger] g.input[x] ==> m[x] == clean()
}

pub open spec fn inv_of(reads: Seq<Seq<int>>, marks: Seq<u8>) -> bool {
    forall|x: int, k: int| 0 <= x < marks.len() && 0 <= k < reads[x].len() && #[trigger] marks[reads[x][k]] != clean() ==> marks[x] != clean()
}

pub proof fn lemma_write(g: G, i: int, v: int, m: Seq<u8>)
    requires ok(g), 0 <= i < g.vals.len(), g.input[i], raised(g, m),
        forall|x: int, k: int| 0 <= x < g.vals.len() && 0 <= k < g.reads[x].len() && #[trigger] g.reads[x][k] == i ==> m[x] == dirty(),
        inv_of(g.reads, m),
    ensures ok(write(g, i, v, m)),
{
    let h = write(g, i, v, m);
    assert(noticed(h)) by {
        assert forall|x: int, k: int| 0 <= x < h.vals.len() && 0 <= k < h.reads[x].len() && #[trigger] h.seen[x][k] != h.vals[h.reads[x][k]] implies h.marks[x] == dirty() by {
            if h.reads[x][k] != i { assert(g.seen[x][k] != g.vals[g.reads[x][k]]); }
        }
    }
}

/// Derived slot `y` runs: it reads `reads` (each brought up to date first:
/// clean), seeing their values now, and answers `v`; it records the run
/// (`reconcile`: its sources are what it read), CLEAN. `m`: the marks
/// after: if its value changed, the slots that read it DIRTY.
pub open spec fn run(g: G, y: int, reads: Seq<int>, seen: Seq<int>, v: int, m: Seq<u8>) -> G {
    G { vals: g.vals.update(y, v), reads: g.reads.update(y, reads), seen: g.seen.update(y, seen), marks: m, ..g }
}

pub proof fn lemma_run(g: G, y: int, reads: Seq<int>, seen: Seq<int>, v: int, m: Seq<u8>)
    requires ok(g), 0 <= y < g.vals.len(), !g.input[y],
        run_of(g.step, y, reads, seen, v), fed(g.vals, reads, seen),
        forall|k: int| 0 <= k < reads.len() ==> #[trigger] g.marks[reads[k]] == clean(),
        m.len() == g.marks.len(), m[y] == clean(),
        forall|x: int| 0 <= x < m.len() && x != y ==> #[trigger] m[x] <= 2 && (g.marks[x] != clean() ==> m[x] != clean()) && (g.marks[x] == dirty() ==> m[x] == dirty()),
        forall|x: int| 0 <= x < m.len() && #[trigger] g.input[x] ==> m[x] == clean(),
        v != g.vals[y] ==> forall|x: int, k: int| 0 <= x < g.vals.len() && 0 <= k < g.reads[x].len() && #[trigger] g.reads[x][k] == y ==> m[x] == dirty(),
        inv_of(g.reads.update(y, reads), m),
    ensures ok(run(g, y, reads, seen, v, m)),
{
    let h = run(g, y, reads, seen, v, m);
    assert(computed(h)) by {
        assert forall|x: int| 0 <= x < h.vals.len() && !#[trigger] h.input[x] implies run_of(h.step, x, h.reads[x], h.seen[x], h.vals[x]) by {
            if x != y { assert(run_of(g.step, x, g.reads[x], g.seen[x], g.vals[x])); }
        }
    }
    assert(noticed(h)) by {
        assert forall|x: int, k: int| 0 <= x < h.vals.len() && 0 <= k < h.reads[x].len() && #[trigger] h.seen[x][k] != h.vals[h.reads[x][k]] implies h.marks[x] == dirty() by {
            if x == y {
                // It saw them now; none of them is `y` (read before it).
                assert((g.step)(y, seen.subrange(0, k)) == Step::Read(reads[k]));
                assert(reads[k] < y);
            } else if g.reads[x][k] == y {
                if v == g.vals[y] { assert(g.seen[x][k] != g.vals[y]); }
            } else {
                assert(g.seen[x][k] != g.vals[g.reads[x][k]]);
            }
        }
    }
    assert(wf(h)) by {
        assert forall|x: int| 0 <= x < h.vals.len() && #[trigger] h.input[x] implies h.reads[x].len() == 0 && h.marks[x] == clean() by {}
    }
}

/// A slot whose reads are all clean and unchanged: CLEAN without running.
pub open spec fn settle_check(g: G, x: int) -> G { G { marks: g.marks.update(x, clean()), ..g } }

pub proof fn lemma_settle_check(g: G, x: int)
    requires ok(g), 0 <= x < g.vals.len(), g.marks[x] != dirty(),
        forall|k: int| 0 <= k < g.reads[x].len() ==> #[trigger] g.marks[g.reads[x][k]] == clean(),
    ensures ok(settle_check(g, x)),
{
    let h = settle_check(g, x);
    assert(noticed(h)) by {
        assert forall|z: int, k: int| 0 <= z < h.vals.len() && 0 <= k < h.reads[z].len() && #[trigger] h.seen[z][k] != h.vals[h.reads[z][k]] implies h.marks[z] == dirty() by {
            assert(g.marks[z] == dirty());
        }
    }
    assert(inv(h)) by {
        assert forall|z: int, k: int| 0 <= z < h.vals.len() && 0 <= k < h.reads[z].len() && #[trigger] h.marks[h.reads[z][k]] != clean() implies h.marks[z] != clean() by {
            if z == x { assert(g.marks[g.reads[x][k]] == clean()); }
            else { assert(g.marks[g.reads[z][k]] != clean()); }
        }
    }
}

// ------------------------------------------------------------ no glitch

/// A run whose reads are all of clean slots (each brought up to date
/// before it is read, and rules cannot write) answers the from-scratch
/// value: whatever slots it chose to read, it never sees old and new
/// values mixed.
pub proof fn lemma_run_is_from_scratch(g: G, f: Seq<int>, y: int, reads: Seq<int>, seen: Seq<int>, v: int)
    requires ok(g), from_scratch(g, f), 0 <= y < g.vals.len(), !g.input[y],
        run_of(g.step, y, reads, seen, v), fed(g.vals, reads, seen),
        forall|k: int| 0 <= k < reads.len() ==> #[trigger] g.marks[reads[k]] == clean(),
    ensures v == f[y],
{
    assert forall|k: int| 0 <= k < reads.len() implies 0 <= #[trigger] reads[k] < f.len() && seen[k] == f[reads[k]] by {
        lemma_consistent(g, f, reads[k]);
    }
    let (r2, s2) = choose|r2: Seq<int>, s2: Seq<int>| run_of(g.step, y, r2, s2, f[y]) && fed(f, r2, s2);
    lemma_unique(g.step, y, f, reads, seen, v, r2, s2, f[y]);
}

} // verus!
