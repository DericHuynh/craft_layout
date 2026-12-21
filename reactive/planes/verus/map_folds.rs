//! craft_planes' folds over a map (`src/map_fold.rs`, `MapFoldCol::run`):
//! a map's members, each present with a value or absent (a member of an
//! entry gone has no value: `DerivedCol::absent` drops it), and the fold's
//! copy of each member's value as it last folded it. The reference run brings every
//! member up to date, grows the copies to the members (new ones absent),
//! and for each member whose value differs from its copy takes off the
//! copy and adds the value now.
//!
//! Proved: from a total that is the total of the copies, the run's total
//! is the total of the members now, and the copies are the members now,
//! whatever happened in between (writes, removals, entries coming back
//! with equal values, members added). The bug this rules out (an entry
//! coming back with its old value went unseen) came from a member keeping
//! its value while absent: the model's members are `None` when absent.
use vstd::prelude::*;

verus! {

pub open spec fn val(e: Option<i64>) -> int { match e { Some(v) => v as int, None => 0 } }

/// The sum of the values present.
pub open spec fn total(v: Seq<Option<i64>>) -> int
    decreases v.len()
{
    if v.len() == 0 { 0 } else { total(v.drop_last()) + val(v.last()) }
}

pub proof fn lemma_update(v: Seq<Option<i64>>, i: int, x: Option<i64>)
    requires 0 <= i < v.len(),
    ensures total(v.update(i, x)) == total(v) - val(v[i]) + val(x),
    decreases v.len()
{
    let u = v.update(i, x);
    if i == v.len() - 1 {
        assert(u.drop_last() =~= v.drop_last());
    } else {
        lemma_update(v.drop_last(), i, x);
        assert(u.drop_last() =~= v.drop_last().update(i, x));
    }
}

/// Copies grown by an absent member: the total stays.
pub proof fn lemma_push_none(v: Seq<Option<i64>>)
    ensures total(v.push(None)) == total(v),
{
    assert(v.push(None).drop_last() =~= v);
}

pub proof fn lemma_bounds(v: Seq<Option<i64>>)
    ensures -(v.len() as int) * 0x8000_0000_0000_0000 <= total(v) <= (v.len() as int) * 0x8000_0000_0000_0000,
    decreases v.len()
{
    if v.len() > 0 { lemma_bounds(v.drop_last()); }
}

/// The fold's run: `last` its copies (as long as the members were at the
/// last run, or shorter), `now` the members brought up to date, `acc` the
/// total of the copies. After: the copies are the members, the total
/// theirs.
pub fn fold_run(last: &mut Vec<Option<i64>>, now: &Vec<Option<i64>>, acc: i128) -> (r: i128)
    requires
        old(last).len() <= now.len(), now.len() < 1_000_000,
        acc == total(old(last)@),
    ensures
        final(last)@ == now@, r == total(now@),
{
    let mut acc = acc;
    // Grown to the members: the new ones absent.
    while last.len() < now.len()
        invariant last.len() <= now.len(), acc == total(last@), now.len() < 1_000_000,
        decreases now.len() - last.len()
    {
        proof { lemma_push_none(last@); }
        last.push(None);
    }
    let mut s = 0;
    while s < now.len()
        invariant
            last.len() == now.len(), s <= now.len(), now.len() < 1_000_000,
            acc == total(last@),
            forall|j: int| #![trigger last@[j]] 0 <= j < s ==> last@[j] == now@[j],
        decreases now.len() - s
    {
        let before = last[s];
        let after = now[s];
        if !same(before, after) {
            proof {
                lemma_update(last@, s as int, after);
                lemma_bounds(last@);
                lemma_bounds(last@.update(s as int, after));
            }
            let b: i128 = match before { Some(v) => v as i128, None => 0 };
            let a: i128 = match after { Some(v) => v as i128, None => 0 };
            acc = acc - b + a;
            last.set(s, after);
        } else {
            assert(before == after);
        }
        s += 1;
    }
    assert(last@ =~= now@);
    acc
}

/// Whether two members' values are the same (the run's `before == now`).
fn same(a: Option<i64>, b: Option<i64>) -> (r: bool)
    ensures r == (a == b),
{
    match (a, b) {
        (Some(x), Some(y)) => x == y,
        (None, None) => true,
        _ => false,
    }
}

/// A member's value at the run (`DerivedCol::run`): its entry present, the
/// map's function of it; absent, nothing (a value it had is dropped).
pub open spec fn member(present: bool, f_of_entry: i64) -> Option<i64> { if present { Some(f_of_entry) } else { None } }

/// An entry gone and back with an equal value is two changes of its
/// member (absent, then present again): the fold sees each, so its copy
/// follows (the case a member that kept its value while absent hid: from
/// its copy `Some(v)` to `Some(v)` with nothing in between, the fold kept
/// a copy of an entry it had taken off).
pub proof fn lemma_back_is_seen(v: i64)
    ensures
        member(false, v) != member(true, v),
        member(true, v) != member(false, v),
{
}

/// A sparse run after growing copies with None. The work list includes
/// newly allocated slots and any invalidations, in arbitrary order. The
/// coverage precondition permits duplicates and false positive marks.
/// Proved over exact arithmetic. Runtime reducers must additionally obey
/// their own overflow, equality and cancellation contracts.
pub fn sparse_run(last: &mut Vec<Option<i64>>, now: &Vec<Option<i64>>,
                  todo: &Vec<usize>, acc: i128) -> (r: i128)
    requires
        old(last).len() == now.len(), now.len() <= 0xffff_ffff,
        acc == total(old(last)@),
        forall|j: int| 0 <= j < todo.len() ==> #[trigger] todo@[j] < now.len(),
        forall|i: int| 0 <= i < now.len() && #[trigger] old(last)@[i] != now@[i]
            ==> exists|j: int| 0 <= j < todo.len() && todo@[j] == i,
    ensures
        final(last)@ == now@, r == total(now@),
{
    let mut k = todo.len();
    let mut sum = acc;
    while k > 0
        invariant
            k <= todo.len(), last.len() == now.len(), now.len() <= 0xffff_ffff,
            sum == total(last@),
            forall|j: int| 0 <= j < todo.len() ==> #[trigger] todo@[j] < now.len(),
            forall|i: int| 0 <= i < now.len() && #[trigger] last@[i] != now@[i]
                ==> exists|j: int| 0 <= j < k && todo@[j] == i,
        decreases k
    {
        let ghost prev = last@;
        k -= 1;
        let s = todo[k];
        let before = last[s];
        let after = now[s];
        proof {
            lemma_update(last@, s as int, after);
            lemma_bounds(last@);
        }
        let b = match before { Some(v) => v as i128, None => 0 };
        let a = match after { Some(v) => v as i128, None => 0 };
        sum = sum - b + a;
        last.set(s, after);
        assert forall|i: int| 0 <= i < now.len() && #[trigger] last@[i] != now@[i]
            implies exists|j: int| 0 <= j < k && todo@[j] == i by {
            assert(prev[i] != now@[i]);
            let j = choose|j: int| 0 <= j < k+1 && todo@[j] == i;
            assert(j != k as int);
        }
    }
    assert(last@ =~= now@);
    sum
}

} // verus!
