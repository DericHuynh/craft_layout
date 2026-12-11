//! craft_planes' in-place parallel writes (`src/par.rs`): `Pool::map`,
//! `each_sorted` and `each_distinct` cut `n` positions into runs of `per`
//! (the last shorter), run `k` holding positions `k*per .. min((k+1)*per, n)`,
//! and each run writes on its own thread.
//!
//! What their soundness rests on:
//! - `runs_partition`: every position is in exactly one run (`map` writes
//!   every place of its output once, so `set_len` reads only written ones).
//! - `distinct_runs_disjoint` (`each_distinct`'s safety): where the slots
//!   are pairwise distinct, two calls (of one run or two) are handed two
//!   places, so no two `&mut` alias.
//! - `sorted_parts` (`each_sorted`, safe code that would panic otherwise):
//!   where the slots go up strictly, run `k`'s slots are in
//!   `[first(k), end(k))`, and `end(k) <= first(k+1)`: the parts are cut
//!   from `out` in order, `split_at_mut` after `split_at_mut`, and no
//!   `checked_sub` fails.
use vstd::prelude::*;

verus! {

pub open spec fn runs(n: int, per: int) -> int { (n + per - 1) / per }

/// Run `k`'s positions: `[lo(k), hi(k))`.
pub open spec fn lo(k: int, per: int) -> int { k * per }
pub open spec fn hi(k: int, n: int, per: int) -> int { if (k + 1) * per < n { (k + 1) * per } else { n } }

pub open spec fn in_run(i: int, k: int, n: int, per: int) -> bool { lo(k, per) <= i < hi(k, n, per) }

/// Every position is in run `i / per`, and in no other.
pub proof fn runs_partition(n: int, per: int, i: int, k: int)
    requires per > 0, 0 <= i < n, 0 <= k,
    ensures
        in_run(i, i / per, n, per),
        0 <= i / per < runs(n, per),
        in_run(i, k, n, per) ==> k == i / per,
{
    let q = i / per;
    assert(q * per <= i < q * per + per) by (nonlinear_arith) requires per > 0, q == i / per, 0 <= i;
    assert((q + 1) * per == q * per + per) by (nonlinear_arith);
    assert(0 <= q) by (nonlinear_arith) requires per > 0, q == i / per, 0 <= i;
    // q < runs: q * per <= i < n, so q * per + 1 <= n, so q < (n + per - 1) / per.
    assert(q < (n + per - 1) / per) by (nonlinear_arith) requires per > 0, q * per <= i, i < n;
    if in_run(i, k, n, per) {
        assert(k * per <= i);
        assert(i < (k + 1) * per);
        assert((k + 1) * per == k * per + per) by (nonlinear_arith);
        if k < q {
            assert(k * per + per <= q * per) by (nonlinear_arith) requires k < q, per > 0;
        }
        if k > q {
            assert(q * per + per <= k * per) by (nonlinear_arith) requires k > q, per > 0;
        }
    }
}

pub open spec fn distinct(s: Seq<int>) -> bool {
    forall|i: int, j: int| 0 <= i < s.len() && 0 <= j < s.len() && i != j ==> s[i] != s[j]
}

/// Distinct slots: positions `i` of run `a` and `j` of run `b`, not the
/// same position, are handed different places, whether `a == b` (two calls
/// of one run) or not (two threads).
pub proof fn distinct_runs_disjoint(s: Seq<int>, per: int, i: int, j: int, a: int, b: int)
    requires
        per > 0, distinct(s),
        0 <= a, 0 <= b,
        0 <= i < s.len(), 0 <= j < s.len(),
        in_run(i, a, s.len() as int, per), in_run(j, b, s.len() as int, per),
        a != b || i != j,
    ensures s[i] != s[j],
{
    if i == j {
        runs_partition(s.len() as int, per, i, a);
        runs_partition(s.len() as int, per, i, b);
    }
}

pub open spec fn ascending(s: Seq<int>) -> bool {
    forall|i: int, j: int| 0 <= i < j < s.len() ==> s[i] < s[j]
}

/// Strictly ascending slots are distinct: `each_sorted`'s input meets
/// `each_distinct`'s condition.
pub proof fn ascending_distinct(s: Seq<int>)
    requires ascending(s),
    ensures distinct(s),
{
    assert forall|i: int, j: int| 0 <= i < s.len() && 0 <= j < s.len() && i != j implies s[i] != s[j] by {
        if i < j { assert(s[i] < s[j]); } else { assert(s[j] < s[i]); }
    }
}

/// Run `k`'s part of `out`: from its first slot to one past its last.
pub open spec fn first(s: Seq<int>, k: int, per: int) -> int { s[lo(k, per)] }
pub open spec fn end(s: Seq<int>, k: int, n: int, per: int) -> int { s[hi(k, n, per) - 1] + 1 }

/// Ascending slots: each slot of run `k` is in its part, the part is not
/// empty, and the next run's part starts at or after its end (so the cuts
/// go forward through `out`).
pub proof fn sorted_parts(s: Seq<int>, per: int, k: int, i: int)
    requires
        per > 0, ascending(s),
        0 <= k, lo(k, per) < s.len(),
        in_run(i, k, s.len() as int, per),
    ensures
        first(s, k, per) <= s[i] < end(s, k, s.len() as int, per),
        first(s, k, per) < end(s, k, s.len() as int, per),
        lo(k + 1, per) < s.len() ==> end(s, k, s.len() as int, per) <= first(s, k + 1, per),
{
    let n = s.len() as int;
    assert((k + 1) * per == k * per + per) by (nonlinear_arith);
    assert(0 <= k * per) by (nonlinear_arith) requires 0 <= k, per > 0;
    assert(lo(k, per) < hi(k, n, per));
    if lo(k, per) < i { assert(s[lo(k, per)] < s[i]); }
    if i < hi(k, n, per) - 1 { assert(s[i] < s[hi(k, n, per) - 1]); }
    if lo(k + 1, per) < n {
        assert(hi(k, n, per) == lo(k + 1, per));
        assert(s[hi(k, n, per) - 1] < s[lo(k + 1, per)]);
    }
}

} // verus!
