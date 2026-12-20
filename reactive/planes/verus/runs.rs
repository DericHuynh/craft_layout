//! craft_planes' sibling runs (`src/runs.rs`, `SlotRuns`): a parent's
//! children in runs, in order, each run with a shift its members' values
//! add; the holder keeps each member's base (its value less its run's
//! shift). Modelled over sequences: `runs[i]` is run `i`'s members, in
//! order, `shifts[i]` its shift, `base` each member's base.
//!
//! The law: every member's base plus its run's shift is its value
//! (`target`), and it stays so under the operations as the engine and its
//! caller do them:
//! - `shift_from` (the sibling at `(i, k)` and every one after it move by
//!   `by`): a run's shift where the whole run moves, the bases of its own
//!   run's members from `k` on otherwise.
//! - `insert` (a slot linked at `(i, k)`; its holder sets its base to its
//!   value less the run's shift).
//! - `remove` (the slot at `(i, k)` leaves; its shift is folded into its
//!   base, which is then its value), an emptied run dropped.
//! - `split` (a run cut in two, the back half a new run with the same
//!   shift, after it).
//! Members are distinct across runs (`wf`), which every operation keeps.
use vstd::prelude::*;

verus! {

pub struct Runs {
    pub runs: Seq<Seq<int>>,
    pub shifts: Seq<int>,
    pub base: Map<int, int>,
}

pub open spec fn member(r: Runs, i: int, k: int) -> bool { 0 <= i < r.runs.len() && 0 <= k < r.runs[i].len() }

pub open spec fn wf(r: Runs) -> bool {
    &&& r.shifts.len() == r.runs.len()
    &&& forall|i: int, k: int| #[trigger] member(r, i, k) ==> r.base.dom().contains(r.runs[i][k])
    &&& forall|i: int, k: int, j: int, m: int| member(r, i, k) && member(r, j, m) && (i != j || k != m) ==> r.runs[i][k] != r.runs[j][m]
}

/// The law: each member's base and its run's shift make its value.
pub open spec fn law(r: Runs, target: Map<int, int>) -> bool {
    forall|i: int, k: int| #[trigger] member(r, i, k) ==> target.dom().contains(r.runs[i][k]) && r.base[r.runs[i][k]] + r.shifts[i] == target[r.runs[i][k]]
}

/// Members are distinct: a slot is at one place.
pub proof fn unique(r: Runs, i: int, k: int, j: int, m: int)
    requires wf(r), member(r, i, k), member(r, j, m), r.runs[i][k] == r.runs[j][m],
    ensures i == j && k == m,
{}

/// At or after `(i, k)` in sibling order.
pub open spec fn from(i: int, k: int, j: int, m: int) -> bool { j > i || (j == i && m >= k) }

// ------------------------------------------------------------ shift_from

pub open spec fn shift_from(r: Runs, i: int, k: int, by: int) -> Runs {
    Runs {
        runs: r.runs,
        shifts: Seq::new(r.shifts.len(), |j: int| if j > i || (j == i && k == 0) { r.shifts[j] + by } else { r.shifts[j] }),
        base: Map::new(r.base.dom(), |c: int|
            if k > 0 && exists|m: int| k <= m < r.runs[i].len() && r.runs[i][m] == c { r.base[c] + by } else { r.base[c] }),
    }
}

/// The values after: every sibling from `(i, k)` on moved by `by`.
pub open spec fn moved(r: Runs, target: Map<int, int>, i: int, k: int, by: int) -> Map<int, int> {
    Map::new(target.dom(), |c: int|
        if exists|j: int, m: int| member(r, j, m) && from(i, k, j, m) && r.runs[j][m] == c { target[c] + by } else { target[c] })
}

pub proof fn shift_from_keeps_law(r: Runs, target: Map<int, int>, i: int, k: int, by: int)
    requires wf(r), law(r, target), member(r, i, k),
    ensures wf(shift_from(r, i, k, by)), law(shift_from(r, i, k, by), moved(r, target, i, k, by)),
{
    let s = shift_from(r, i, k, by);
    let t = moved(r, target, i, k, by);
    assert(s.shifts.len() == s.runs.len());
    assert forall|j: int, m: int| #[trigger] member(s, j, m) implies s.base.dom().contains(s.runs[j][m]) by {
        assert(member(r, j, m));
    }
    assert forall|j: int, m: int, j2: int, m2: int| member(s, j, m) && member(s, j2, m2) && (j != j2 || m != m2) implies s.runs[j][m] != s.runs[j2][m2] by {
        assert(member(r, j, m) && member(r, j2, m2));
    }
    assert forall|j: int, m: int| #[trigger] member(s, j, m) implies t.dom().contains(s.runs[j][m]) && s.base[s.runs[j][m]] + s.shifts[j] == t[s.runs[j][m]] by {
        assert(member(r, j, m));
        let c = r.runs[j][m];
        let in_run = exists|q: int| k <= q < r.runs[i].len() && r.runs[i][q] == c;
        let after = exists|j2: int, m2: int| member(r, j2, m2) && from(i, k, j2, m2) && r.runs[j2][m2] == c;
        if in_run {
            let q = choose|q: int| k <= q < r.runs[i].len() && r.runs[i][q] == c;
            unique(r, i, q, j, m);
        }
        if after {
            let (j2, m2) = choose|j2: int, m2: int| member(r, j2, m2) && from(i, k, j2, m2) && r.runs[j2][m2] == c;
            unique(r, j2, m2, j, m);
        }
        if from(i, k, j, m) {
            assert(member(r, j, m) && from(i, k, j, m) && r.runs[j][m] == c);
            assert(after);
            if j == i { assert(k <= m < r.runs[i].len() && r.runs[i][m] == c); assert(in_run); }
            assert(t[c] == target[c] + by);
        } else {
            assert(!after);
            assert(!in_run);
            assert(t[c] == target[c]);
        }
        assert(s.shifts[j] == (if j > i || (j == i && k == 0) { r.shifts[j] + by } else { r.shifts[j] }));
        assert(s.base[c] == (if k > 0 && in_run { r.base[c] + by } else { r.base[c] }));
    }
}

// ------------------------------------------------------------ insert

/// `slot` linked at `(i, k)` with value `v`: its base is `v` less the
/// run's shift (the holder's write, `base[0] = 0 - runs.shift_of(0)`).
pub open spec fn insert(r: Runs, i: int, k: int, slot: int, v: int) -> Runs {
    Runs {
        runs: r.runs.update(i, r.runs[i].insert(k, slot)),
        shifts: r.shifts,
        base: r.base.insert(slot, v - r.shifts[i]),
    }
}

pub proof fn insert_keeps_law(r: Runs, target: Map<int, int>, i: int, k: int, slot: int, v: int)
    requires
        wf(r), law(r, target), 0 <= i < r.runs.len(), 0 <= k <= r.runs[i].len(),
        forall|j: int, m: int| #[trigger] member(r, j, m) ==> r.runs[j][m] != slot,
    ensures wf(insert(r, i, k, slot, v)), law(insert(r, i, k, slot, v), target.insert(slot, v)),
{
    let s = insert(r, i, k, slot, v);
    let t = target.insert(slot, v);
    // Where a member of `s` was in `r`.
    let old = |j: int, m: int| -> (int, int) { if j == i && m > k { (j, m - 1) } else { (j, m) } };
    assert forall|j: int, m: int| #[trigger] member(s, j, m) && !(j == i && m == k) implies member(r, old(j, m).0, old(j, m).1) && s.runs[j][m] == r.runs[old(j, m).0][old(j, m).1] by {
        if j == i { assert(s.runs[j] == r.runs[i].insert(k, slot)); }
    }
    assert forall|j: int, m: int| #[trigger] member(s, j, m) implies s.base.dom().contains(s.runs[j][m]) by {
        if !(j == i && m == k) { assert(member(r, old(j, m).0, old(j, m).1)); }
    }
    assert forall|j: int, m: int, j2: int, m2: int| member(s, j, m) && member(s, j2, m2) && (j != j2 || m != m2) implies s.runs[j][m] != s.runs[j2][m2] by {
        let a = j == i && m == k;
        let b = j2 == i && m2 == k;
        if a && !b { assert(member(r, old(j2, m2).0, old(j2, m2).1)); }
        else if b && !a { assert(member(r, old(j, m).0, old(j, m).1)); }
        else if !a && !b {
            assert(member(r, old(j, m).0, old(j, m).1));
            assert(member(r, old(j2, m2).0, old(j2, m2).1));
        }
    }
    assert forall|j: int, m: int| #[trigger] member(s, j, m) implies t.dom().contains(s.runs[j][m]) && s.base[s.runs[j][m]] + s.shifts[j] == t[s.runs[j][m]] by {
        if !(j == i && m == k) {
            let (j0, m0) = old(j, m);
            assert(member(r, j0, m0));
            assert(j0 == j);
        }
    }
}

// ------------------------------------------------------------ remove

/// The slot at `(i, k)` leaves; its shift folded into its base. A run it
/// empties goes.
pub open spec fn remove(r: Runs, i: int, k: int) -> Runs {
    let c = r.runs[i][k];
    let left = r.runs[i].remove(k);
    Runs {
        runs: if left.len() == 0 { r.runs.remove(i) } else { r.runs.update(i, left) },
        shifts: if left.len() == 0 { r.shifts.remove(i) } else { r.shifts },
        base: r.base.insert(c, r.base[c] + r.shifts[i]),
    }
}

pub proof fn remove_keeps_law(r: Runs, target: Map<int, int>, i: int, k: int)
    requires wf(r), law(r, target), member(r, i, k),
    ensures
        wf(remove(r, i, k)), law(remove(r, i, k), target),
        // What the slot leaves with is its value.
        remove(r, i, k).base[r.runs[i][k]] == target[r.runs[i][k]],
        forall|j: int, m: int| #[trigger] member(remove(r, i, k), j, m) ==> remove(r, i, k).runs[j][m] != r.runs[i][k],
{
    let s = remove(r, i, k);
    let c = r.runs[i][k];
    assert(member(r, i, k));
    let gone = r.runs[i].len() == 1;
    // Where a member of `s` was in `r`.
    let old = |j: int, m: int| -> (int, int) {
        if gone { if j >= i { (j + 1, m) } else { (j, m) } }
        else if j == i && m >= k { (j, m + 1) } else { (j, m) }
    };
    assert forall|j: int, m: int| #[trigger] member(s, j, m) implies member(r, old(j, m).0, old(j, m).1) && s.runs[j][m] == r.runs[old(j, m).0][old(j, m).1] && s.shifts[j] == r.shifts[old(j, m).0] && !(old(j, m).0 == i && old(j, m).1 == k) by {
        if gone { assert(r.runs[i].remove(k).len() == 0); } else {
            assert(r.runs[i].remove(k).len() != 0);
            if j == i { assert(s.runs[j] == r.runs[i].remove(k)); }
        }
    }
    assert forall|j: int, m: int| #[trigger] member(s, j, m) implies s.base.dom().contains(s.runs[j][m]) by {
        assert(member(r, old(j, m).0, old(j, m).1));
    }
    assert forall|j: int, m: int, j2: int, m2: int| member(s, j, m) && member(s, j2, m2) && (j != j2 || m != m2) implies s.runs[j][m] != s.runs[j2][m2] by {
        assert(member(r, old(j, m).0, old(j, m).1));
        assert(member(r, old(j2, m2).0, old(j2, m2).1));
    }
    assert forall|j: int, m: int| #[trigger] member(s, j, m) implies target.dom().contains(s.runs[j][m]) && s.base[s.runs[j][m]] + s.shifts[j] == target[s.runs[j][m]] by {
        let (j0, m0) = old(j, m);
        assert(member(r, j0, m0));
        assert(r.runs[j0][m0] != c);
    }
    assert forall|j: int, m: int| #[trigger] member(s, j, m) implies s.runs[j][m] != c by {
        let (j0, m0) = old(j, m);
        assert(member(r, j0, m0));
    }
}

// ------------------------------------------------------------ split

/// Run `i` cut at `mid`: its back half a new run with its shift, after it.
pub open spec fn split(r: Runs, i: int, mid: int) -> Runs {
    Runs {
        runs: r.runs.update(i, r.runs[i].subrange(0, mid)).insert(i + 1, r.runs[i].subrange(mid, r.runs[i].len() as int)),
        shifts: r.shifts.insert(i + 1, r.shifts[i]),
        base: r.base,
    }
}

pub proof fn split_keeps_law(r: Runs, target: Map<int, int>, i: int, mid: int)
    requires wf(r), law(r, target), 0 <= i < r.runs.len(), 0 <= mid <= r.runs[i].len(),
    ensures wf(split(r, i, mid)), law(split(r, i, mid), target),
{
    let s = split(r, i, mid);
    let old = |j: int, m: int| -> (int, int) {
        if j <= i { (j, m) } else if j == i + 1 { (i, m + mid) } else { (j - 1, m) }
    };
    assert forall|j: int, m: int| #[trigger] member(s, j, m) implies member(r, old(j, m).0, old(j, m).1) && s.runs[j][m] == r.runs[old(j, m).0][old(j, m).1] && s.shifts[j] == r.shifts[old(j, m).0] by {}
    assert forall|j: int, m: int| #[trigger] member(s, j, m) implies s.base.dom().contains(s.runs[j][m]) by {
        assert(member(r, old(j, m).0, old(j, m).1));
    }
    assert forall|j: int, m: int, j2: int, m2: int| member(s, j, m) && member(s, j2, m2) && (j != j2 || m != m2) implies s.runs[j][m] != s.runs[j2][m2] by {
        assert(member(r, old(j, m).0, old(j, m).1));
        assert(member(r, old(j2, m2).0, old(j2, m2).1));
    }
    assert forall|j: int, m: int| #[trigger] member(s, j, m) implies target.dom().contains(s.runs[j][m]) && s.base[s.runs[j][m]] + s.shifts[j] == target[s.runs[j][m]] by {
        assert(member(r, old(j, m).0, old(j, m).1));
    }
}

} // verus!
