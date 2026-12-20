//! craft_planes' sinks by differences (`src/chain.rs`, `FoldCol`): a
//! collection's entries are slots, each present with a value or absent; a
//! write notes the entry's value before, once until the sink runs (the
//! first: later writes leave it). The sink then takes off what each noted
//! entry gave before and adds what it gives now.
//!
//! Proved: the total after applying the noted entries' differences is the
//! sum of the entries now, whatever was written how many times, given the
//! notes' invariant (every entry that differs from the last run is noted,
//! with its value then; none twice). Counts (`count`, `any`, `all`) are the
//! same sum over 0 and 1.
use vstd::prelude::*;

verus! {

pub open spec fn val(e: Option<i64>) -> int { match e { Some(v) => v as int, None => 0 } }

/// The sum of the entries present.
pub open spec fn total(v: Seq<Option<i64>>) -> int
    decreases v.len()
{
    if v.len() == 0 { 0 } else { total(v.drop_last()) + val(v.last()) }
}

/// One entry changed: the total moves by its difference.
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

/// A total of 64-bit values is within the count times their range.
pub proof fn lemma_bounds(v: Seq<Option<i64>>)
    ensures -(v.len() as int) * 0x8000_0000_0000_0000 <= total(v) <= (v.len() as int) * 0x8000_0000_0000_0000,
    decreases v.len()
{
    if v.len() > 0 { lemma_bounds(v.drop_last()); }
}

/// The sink's run: `noted` lists the entries changed since the last run
/// (distinct), each with its value then (`before`); every other entry is as
/// it was. Starting from the last total, the differences give the total of
/// the entries now.
pub fn fold_deltas(before: &Vec<Option<i64>>, now: &Vec<Option<i64>>, noted: &Vec<usize>, last: i128) -> (r: i128)
    requires
        before.len() == now.len(), before.len() < 1_000_000,
        last == total(before@),
        forall|q: int| 0 <= q < noted.len() ==> noted[q] < before.len(),
        forall|p: int, q: int| 0 <= p < q < noted.len() ==> noted[p] != noted[q],
        forall|s: int| 0 <= s < before.len() && before[s] != now[s] ==> exists|q: int| 0 <= q < noted.len() && noted[q] == s,
    ensures r == total(now@),
{
    let mut acc = last;
    let ghost mut cur = before@;
    let mut q = 0;
    while q < noted.len()
        invariant
            before.len() == now.len(), cur.len() == before.len(), q <= noted.len(),
            acc == total(cur), before.len() < 1_000_000,
            forall|j: int| 0 <= j < noted.len() ==> noted[j] < before.len(),
            forall|p: int, j: int| 0 <= p < j < noted.len() ==> noted[p] != noted[j],
            // Applied: the noted entries so far are now's; the rest before's.
            forall|s: int| 0 <= s < cur.len() && (forall|j: int| 0 <= j < q ==> noted[j] != s) ==> cur[s] == before[s],
            forall|j: int| 0 <= j < q ==> cur[noted[j] as int] == now[noted[j] as int],
        decreases noted.len() - q
    {
        let s = noted[q];
        // Not applied yet (distinct notes): it holds its value before.
        assert(cur[s as int] == before[s as int]);
        proof {
            lemma_update(cur, s as int, now@[s as int]);
            lemma_bounds(cur);
            lemma_bounds(cur.update(s as int, now@[s as int]));
        }
        let old_v: i128 = match before[s] { Some(v) => v as i128, None => 0 };
        let new_v: i128 = match now[s] { Some(v) => v as i128, None => 0 };
        let ghost next = cur.update(s as int, now@[s as int]);
        proof {
            if cur[s as int] == now[s as int] {
                assert(next =~= cur);
            }
        }
        if cur_is_before(&before, &now, s) {
            acc = acc - old_v + new_v;
        }
        proof { cur = next; }
        q += 1;
    }
    assert(cur =~= now@) by {
        assert forall|s: int| 0 <= s < cur.len() implies cur[s] == now@[s] by {
            if exists|j: int| 0 <= j < noted.len() && noted[j] == s {
                let j = choose|j: int| 0 <= j < noted.len() && noted[j] == s;
                assert(cur[noted[j] as int] == now[noted[j] as int]);
            } else {
                assert(cur[s] == before[s]);
            }
        }
    }
    acc
}

/// Whether entry `s` differs between the two (the difference to apply).
fn cur_is_before(before: &Vec<Option<i64>>, now: &Vec<Option<i64>>, s: usize) -> (r: bool)
    requires s < before.len(), s < now.len(),
    ensures r == (before[s as int] != now[s as int]),
{
    match (before[s], now[s]) {
        (Some(a), Some(b)) => a != b,
        (None, None) => false,
        _ => true,
    }
}

} // verus!
