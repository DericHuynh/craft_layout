//! craft_planes' pull (`src/lib.rs`: `changed`, `propagate`, `refresh`,
//! `check_in`, `run`), as a model over slots in creation order (a slot's
//! sources come before it: acyclic). A slot's mark is CLEAN, CHECK or
//! DIRTY (the engine's planes hold the same bits). The invariant the engine
//! relies on, the one its bugs broke (a reader checked past a source raised
//! later, a stopped cell left dirty under a clean reader):
//!
//! - **no clean reader of a source that is not clean** (`inv`).
//!
//! Proved:
//! - a write's propagation (`write`: direct readers DIRTY, their readers
//!   CHECK a worklist at a time, stopping at slots already marked) keeps it:
//!   the stop is sound because a marked slot's readers are marked (`inv`),
//!   and so is everything downstream (`lemma_downstream`);
//! - `refresh(x)` (a CHECK slot's sources looked at in order, each brought
//!   up to date; a DIRTY one's sources all brought up to date, then run, its
//!   value changed or not) leaves `x` CLEAN, keeps `inv`, and never makes a
//!   clean slot non-clean: so the sources a walk has passed stay clean.
use vstd::prelude::*;

verus! {

pub open spec fn clean() -> u8 { 0 }
pub open spec fn check() -> u8 { 1 }
pub open spec fn dirty() -> u8 { 2 }

/// Slot `x` reads `s`.
pub open spec fn reads(srcs: Seq<Seq<usize>>, x: int, s: int) -> bool {
    exists|k: int| 0 <= k < srcs[x].len() && srcs[x][k] == s
}

/// The graph: marks and sources, sources before their readers.
pub open spec fn wf(marks: Seq<u8>, srcs: Seq<Seq<usize>>) -> bool {
    &&& marks.len() == srcs.len()
    &&& forall|x: int| 0 <= x < marks.len() ==> marks[x] <= 2
    &&& forall|x: int, k: int| 0 <= x < srcs.len() && 0 <= k < srcs[x].len() ==> srcs[x][k] < x
}

/// No clean reader of a source that is not clean.
pub open spec fn inv(marks: Seq<u8>, srcs: Seq<Seq<usize>>) -> bool {
    forall|x: int, s: int| #![trigger reads(srcs, x, s), marks[s]] 0 <= x < marks.len() && 0 <= s < marks.len() && reads(srcs, x, s) && marks[s] != clean() ==> marks[x] != clean()
}

/// `x` reads `y` through a chain of `n` reads or fewer.
pub open spec fn reach(srcs: Seq<Seq<usize>>, x: int, y: int, n: nat) -> bool
    decreases n
{
    if n == 0 { false } else {
        reads(srcs, x, y) || exists|s: int| #![trigger reads(srcs, x, s)] reads(srcs, x, s) && reach(srcs, s, y, (n - 1) as nat)
    }
}

/// Under `inv`, everything downstream of a slot that is not clean is not
/// clean: a propagation may stop at a marked slot.
pub proof fn lemma_downstream(marks: Seq<u8>, srcs: Seq<Seq<usize>>, x: int, y: int, n: nat)
    requires
        wf(marks, srcs), inv(marks, srcs),
        0 <= x < marks.len(), 0 <= y < marks.len(),
        marks[y] != clean(), reach(srcs, x, y, n),
    ensures marks[x] != clean(),
    decreases n
{
    if reads(srcs, x, y) {
        assert(marks[x] != clean());
    } else {
        let s = choose|s: int| #![trigger reads(srcs, x, s)] reads(srcs, x, s) && reach(srcs, s, y, (n - 1) as nat);
        let k = choose|k: int| 0 <= k < srcs[x].len() && srcs[x][k] == s;
        assert(0 <= s < x);
        lemma_downstream(marks, srcs, s, y, (n - 1) as nat);
        assert(marks[x] != clean());
    }
}

/// Whether `x` reads `y`, computed.
fn reads_exec(srcs: &Vec<Vec<usize>>, x: usize, y: usize) -> (r: bool)
    requires x < srcs.len(),
    ensures r == reads(srcs@.map_values(|v: Vec<usize>| v@), x as int, y as int),
{
    let ghost s = srcs@.map_values(|v: Vec<usize>| v@);
    let mut k = 0;
    while k < srcs[x].len()
        invariant
            x < srcs.len(), s == srcs@.map_values(|v: Vec<usize>| v@), k <= srcs[x as int].len(),
            forall|j: int| 0 <= j < k ==> srcs[x as int][j] != y,
        decreases srcs[x as int].len() - k
    {
        if srcs[x][k] == y {
            assert(s[x as int][k as int] == y);
            return true;
        }
        k += 1;
    }
    assert forall|j: int| 0 <= j < s[x as int].len() implies s[x as int][j] != y by {
        assert(s[x as int] == srcs[x as int]@);
    }
    false
}

/// `y` runs (its sources all clean): it becomes CLEAN; if its value
/// changed, its readers DIRTY (they are marked already: `inv`, `y` was not
/// clean). No clean slot becomes non-clean.
fn run(marks: &mut Vec<u8>, srcs: &Vec<Vec<usize>>, y: usize, changed: bool)
    requires
        wf(old(marks)@, srcs@.map_values(|v: Vec<usize>| v@)), inv(old(marks)@, srcs@.map_values(|v: Vec<usize>| v@)),
        y < old(marks).len(), old(marks)[y as int] != clean(),
        forall|s: int| 0 <= s < old(marks).len() && reads(srcs@.map_values(|v: Vec<usize>| v@), y as int, s) ==> old(marks)[s] == clean(),
    ensures
        wf(final(marks)@, srcs@.map_values(|v: Vec<usize>| v@)), inv(final(marks)@, srcs@.map_values(|v: Vec<usize>| v@)),
        final(marks)[y as int] == clean(), final(marks).len() == old(marks).len(),
        forall|z: int| 0 <= z < final(marks).len() && old(marks)[z] == clean() ==> final(marks)[z] == clean(),
        forall|z: int| 0 <= z < final(marks).len() && z != y as int && old(marks)[z] != clean() ==> final(marks)[z] != clean(),
{
    let ghost s = srcs@.map_values(|v: Vec<usize>| v@);
    let ghost m0 = marks@;
    marks.set(y, 0);
    assert(inv(marks@, s)) by {
        assert forall|x: int, t: int| #![trigger reads(s, x, t), marks@[t]] 0 <= x < marks@.len() && 0 <= t < marks@.len() && reads(s, x, t) && marks@[t] != clean() implies marks@[x] != clean() by {
            if x == y as int {
                assert(m0[t] == clean());
                assert(t != y as int) by { let k = choose|k: int| 0 <= k < s[x].len() && s[x][k] == t; }
            } else {
                assert(t != y as int);
                assert(m0[x] != clean());
            }
        }
    }
    if changed {
        let mut x = 0;
        while x < marks.len()
            invariant
                s == srcs@.map_values(|v: Vec<usize>| v@), marks.len() == m0.len(), x <= marks.len(), y < marks.len(),
                wf(marks@, s), inv(marks@, s), marks[y as int] == clean(),
                wf(m0, s), inv(m0, s), m0[y as int] != clean(),
                forall|z: int| 0 <= z < marks.len() && m0[z] == clean() ==> marks[z] == clean(),
                forall|z: int| 0 <= z < marks.len() && z != y as int && marks[z] == clean() ==> m0[z] == clean(),
                forall|z: int| 0 <= z < marks.len() && z != y as int ==> (marks[z] != clean() <==> m0[z] != clean()),
            decreases marks.len() - x
        {
            if x != y && reads_exec(srcs, x, y) {
                // Marked already: `y` was not clean, and `x` reads it.
                assert(m0[x as int] != clean());
                let ghost before = marks@;
                marks.set(x, 2);
                assert(inv(marks@, s)) by {
                    assert forall|a: int, t: int| #![trigger reads(s, a, t), marks@[t]] 0 <= a < marks@.len() && 0 <= t < marks@.len() && reads(s, a, t) && marks@[t] != clean() implies marks@[a] != clean() by {
                        if a != x as int { assert(before[t] != clean()); }
                    }
                }
            }
            x += 1;
        }
    }
}

/// Brings `x` up to date: the engine's `refresh` and its check walk.
fn refresh(marks: &mut Vec<u8>, srcs: &Vec<Vec<usize>>, changes: &Vec<bool>, x: usize)
    requires
        wf(old(marks)@, srcs@.map_values(|v: Vec<usize>| v@)), inv(old(marks)@, srcs@.map_values(|v: Vec<usize>| v@)),
        x < old(marks).len(), changes.len() == old(marks).len(),
    ensures
        wf(final(marks)@, srcs@.map_values(|v: Vec<usize>| v@)), inv(final(marks)@, srcs@.map_values(|v: Vec<usize>| v@)),
        final(marks).len() == old(marks).len(),
        final(marks)[x as int] == clean(),
        old(marks)[x as int] == clean() ==> final(marks)@ == old(marks)@,
        // refresh_effect can clear CHECK directly for a single clean
        // source. The full walk produces exactly the same vector.
        old(marks)[x as int] == check() && srcs[x as int].len() == 1 &&
            old(marks)[srcs[x as int][0] as int] == clean()
            ==> final(marks)@ == old(marks)@.update(x as int, clean()),
        forall|z: int| 0 <= z < final(marks).len() && old(marks)[z] == clean() ==> final(marks)[z] == clean(),
        // A walk below `x` cleans nothing above it.
        forall|z: int| x < z < final(marks).len() && old(marks)[z] != clean() ==> final(marks)[z] != clean(),
    decreases x
{
    let ghost s = srcs@.map_values(|v: Vec<usize>| v@);
    let ghost m0 = marks@;
    if marks[x] == 0 { return; }
    let n = srcs[x].len();
    assert(s[x as int] == srcs[x as int]@);
    if marks[x] == 1 {
        // CHECK: its sources in order, each brought up to date, until one
        // that changed makes it DIRTY.
        let ghost fast = n == 1 && m0[srcs[x as int][0] as int] == clean();
        let mut k = 0;
        while k < n && marks[x] == 1
            invariant
                fast == (n == 1 && m0[srcs[x as int][0] as int] == clean()),
                m0[x as int] == check(), fast ==> marks@ == m0,
                s == srcs@.map_values(|v: Vec<usize>| v@), s[x as int] == srcs[x as int]@, n == srcs[x as int].len(),
                x < marks.len(), marks.len() == m0.len(), changes.len() == m0.len(), k <= n,
                wf(marks@, s), inv(marks@, s), marks[x as int] != clean(),
                forall|z: int| 0 <= z < marks.len() && m0[z] == clean() ==> marks[z] == clean(),
                forall|z: int| x <= z < marks.len() && m0[z] != clean() ==> marks[z] != clean(),
                forall|j: int| 0 <= j < k ==> marks[srcs[x as int][j] as int] == clean(),
            decreases n - k
        {
            let src = srcs[x][k];
            assert(src < x);
            assert(fast ==> marks[src as int] == clean());
            refresh(marks, srcs, changes, src);
            k += 1;
        }
        if marks[x] == 1 {
            // Every source stood: clean.
            assert forall|t: int| 0 <= t < marks.len() && reads(s, x as int, t) implies marks[t] == clean() by {
                let j = choose|j: int| 0 <= j < s[x as int].len() && s[x as int][j] == t;
            }
            let ghost before = marks@;
            marks.set(x, 0);
            assert(inv(marks@, s)) by {
                assert forall|a: int, t: int| #![trigger reads(s, a, t), marks@[t]] 0 <= a < marks@.len() && 0 <= t < marks@.len() && reads(s, a, t) && marks@[t] != clean() implies marks@[a] != clean() by {
                    if a == x as int { assert(before[t] == clean()); } else { assert(t != x as int); assert(before[t] != clean()); }
                }
            }
            return;
        }
    }
    // DIRTY: its rule reads every source (each brought up to date), then it
    // runs.
    let mut k = 0;
    while k < n
        invariant
            s == srcs@.map_values(|v: Vec<usize>| v@), s[x as int] == srcs[x as int]@, n == srcs[x as int].len(),
            x < marks.len(), marks.len() == m0.len(), changes.len() == m0.len(), k <= n,
            wf(marks@, s), inv(marks@, s), marks[x as int] != clean(),
            forall|z: int| 0 <= z < marks.len() && m0[z] == clean() ==> marks[z] == clean(),
            forall|z: int| x <= z < marks.len() && m0[z] != clean() ==> marks[z] != clean(),
            forall|j: int| 0 <= j < k ==> marks[srcs[x as int][j] as int] == clean(),
        decreases n - k
    {
        let src = srcs[x][k];
        assert(src < x);
        refresh(marks, srcs, changes, src);
        k += 1;
    }
    assert forall|t: int| 0 <= t < marks.len() && reads(s, x as int, t) implies marks[t] == clean() by {
        let j = choose|j: int| 0 <= j < s[x as int].len() && s[x as int][j] == t;
    }
    run(marks, srcs, x, changes[x]);
}

/// More fuel reaches as far.
pub proof fn lemma_fuel(srcs: Seq<Seq<usize>>, x: int, y: int, n: nat, m: nat)
    requires reach(srcs, x, y, n), n <= m,
    ensures reach(srcs, x, y, m),
    decreases n
{
    if !reads(srcs, x, y) {
        let s = choose|s: int| #![trigger reads(srcs, x, s)] reads(srcs, x, s) && reach(srcs, s, y, (n - 1) as nat);
        lemma_fuel(srcs, s, y, (n - 1) as nat, (m - 1) as nat);
    }
}

/// A write to slot `i`, as it ends: `i`'s readers DIRTY; every clean slot
/// downstream of it CHECK (the engine's propagation stops at slots marked
/// already: `lemma_downstream` says what is past them is marked too).
pub open spec fn written(marks: Seq<u8>, srcs: Seq<Seq<usize>>, i: int) -> Seq<u8> {
    Seq::new(marks.len(), |x: int| if reads(srcs, x, i) { dirty() } else if marks[x] == clean() && reach(srcs, x, i, x as nat) { check() } else { marks[x] })
}

/// A write keeps the invariant.
pub proof fn lemma_write(marks: Seq<u8>, srcs: Seq<Seq<usize>>, i: int)
    requires wf(marks, srcs), inv(marks, srcs), 0 <= i < marks.len(),
    ensures wf(written(marks, srcs, i), srcs), inv(written(marks, srcs, i), srcs),
{
    let w = written(marks, srcs, i);
    assert forall|x: int, t: int| #![trigger reads(srcs, x, t), w[t]] 0 <= x < w.len() && 0 <= t < w.len() && reads(srcs, x, t) && w[t] != clean() implies w[x] != clean() by {
        let k = choose|k: int| 0 <= k < srcs[x].len() && srcs[x][k] == t;
        assert(t < x);
        if marks[t] != clean() {
            assert(marks[x] != clean());
        } else if reads(srcs, t, i) {
            // `x` reaches `i` through `t`.
            assert(reach(srcs, t, i, 1));
            lemma_fuel(srcs, t, i, 1, (x - 1) as nat);
            assert(reach(srcs, x, i, x as nat));
        } else {
            assert(reach(srcs, t, i, t as nat));
            lemma_fuel(srcs, t, i, t as nat, (x - 1) as nat);
            assert(reach(srcs, x, i, x as nat));
        }
    }
}

} // verus!
