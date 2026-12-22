//! craft_planes' sinks by differences (`src/chain.rs`, `FoldCol`): a
//! collection's entries are slots, each present with a value or absent; a
//! write notes the entry's value before, once until the sink runs (the
//! first: later writes leave it). The sink then takes off what each noted
//! entry gave before and adds what it gives now.
//!
//! The model uses a logical flag for each slot in the note plane. It
//! derives the first-value and uniqueness invariants from the edits.
//! Slots contain accepted contributions after stable stages. Both sides
//! are processed even when equal. The arithmetic here is widened to i128.
//! See map_folds.rs for checked i64 arithmetic and packed notification work.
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

type Change = (u32, Option<i64>);

/// The sink's run: `noted` lists the entries changed since the last run
/// (distinct), each with its value then (`before`); every other entry is as
/// it was. Starting from the last total, the differences give the total of
/// the entries now.
pub fn fold_deltas(before: &Vec<Option<i64>>, now: &Vec<Option<i64>>, noted: &Vec<Change>, last: i128) -> (r: i128)
    requires
        before.len() == now.len(), before.len() <= u32::MAX,
        last == total(before@),
        forall|q: int| 0 <= q < noted.len() ==> noted[q].0 < before.len() && noted[q].1 == before[noted[q].0 as int],
        forall|p: int, q: int| 0 <= p < q < noted.len() ==> noted[p].0 != noted[q].0,
        forall|s: int| 0 <= s < before.len() && before[s] != now[s] ==> exists|q: int| 0 <= q < noted.len() && noted[q].0 == s,
    ensures r == total(now@),
{
    let mut acc = last;
    let ghost mut cur = before@;
    let mut q = 0;
    while q < noted.len()
        invariant
            before.len() == now.len(), cur.len() == before.len(), q <= noted.len(),
            acc == total(cur), before.len() <= u32::MAX,
            forall|j: int| 0 <= j < noted.len() ==> noted[j].0 < before.len() && noted[j].1 == before[noted[j].0 as int],
            forall|p: int, j: int| 0 <= p < j < noted.len() ==> noted[p].0 != noted[j].0,
            // Applied: the noted entries so far are now's; the rest before's.
            forall|s: int| 0 <= s < cur.len() && (forall|j: int| 0 <= j < q ==> noted[j].0 != s) ==> cur[s] == before[s],
            forall|j: int| 0 <= j < q ==> cur[noted[j].0 as int] == now[noted[j].0 as int],
        decreases noted.len() - q
    {
        let (slot, old) = noted[q];
        let s = slot as usize;
        // Not applied yet (distinct notes): it holds its value before.
        assert(cur[s as int] == before[s as int]);
        proof {
            lemma_update(cur, s as int, now@[s as int]);
            lemma_bounds(cur);
            lemma_bounds(cur.update(s as int, now@[s as int]));
        }
        // Direct chains visit both accepted sides, even when equal.
        // The old contribution is the first value actually saved in deltas.
        if let Some(x) = old { acc -= x as i128; }
        if let Some(y) = now[s] { acc += y as i128; }
        proof { cur = cur.update(s as int, now@[s as int]); }
        q += 1;
    }
    assert(cur =~= now@) by {
        assert forall|s: int| 0 <= s < cur.len() implies cur[s] == now@[s] by {
            if exists|j: int| 0 <= j < noted.len() && noted[j].0 == s {
                let j = choose|j: int| 0 <= j < noted.len() && noted[j].0 == s;
                assert(cur[noted[j].0 as int] == now[noted[j].0 as int]);
            } else {
                assert(cur[s] == before[s]);
            }
        }
    }
    acc
}

spec fn edited(v: Seq<Option<i64>>, edits: Seq<Change>) -> Seq<Option<i64>>
    decreases edits.len()
{
    if edits.len() == 0 { v } else {
        let (s,x) = edits.last();
        edited(v,edits.drop_last()).update(s as int,x)
    }
}

/// FoldCol::note saves the pre-write value on the first write only.
/// Any number of subsequent overwrites or delete/reinsert cycles are
/// covered by that one note. The final run consumes the saved values.
fn publish(before: &Vec<Option<i64>>, now: &mut Vec<Option<i64>>,
           edits: &Vec<Change>, last:i128) -> (r:i128)
    requires before.len() <= u32::MAX, old(now)@ == before@, last == total(before@),
        forall|i:int| 0 <= i < edits.len() ==> #[trigger] edits[i].0 < before.len(),
    ensures final(now)@ == edited(before@,edits@), r == total(edited(before@,edits@)),
{
    let mut marked = Vec::new();
    while marked.len() < before.len()
        invariant marked.len() <= before.len(),
            forall|i:int| 0 <= i < marked.len() ==> !#[trigger] marked[i],
        decreases before.len() - marked.len()
    {
        marked.push(false);
    }
    let mut noted: Vec<Change> = Vec::new();
    let mut k = 0;
    while k < edits.len()
        invariant
            k <= edits.len(), now.len() == before.len() <= u32::MAX,
            now@ == edited(before@,edits@.take(k as int)), marked.len() == before.len(),
            forall|i:int| 0 <= i < edits.len() ==> #[trigger] edits[i].0 < before.len(),
            forall|j:int| 0 <= j < noted.len() ==> noted[j].0 < before.len()
                && noted[j].1 == before[noted[j].0 as int],
            forall|p:int,j:int| 0 <= p < j < noted.len() ==> noted[p].0 != noted[j].0,
            forall|i:int| 0 <= i < marked.len() && !#[trigger] marked[i] ==> now[i] == before[i],
            forall|i:int| 0 <= i < marked.len() ==> (#[trigger] marked[i] <==>
                exists|j:int| 0 <= j < noted.len() && noted[j].0 == i),
        decreases edits.len() - k
    {
        let (slot,x) = edits[k];
        let s = slot as usize;
        if !marked[s] {
            let ghost prev = noted@;
            noted.push((slot,now[s]));
            marked.set(s,true);
            assert forall|i:int| 0 <= i < marked.len() implies (#[trigger] marked[i] <==>
                exists|j:int| 0 <= j < noted.len() && noted[j].0 == i) by {
                if exists|j:int| 0 <= j < prev.len() && prev[j].0 == i {
                    let j = choose|j:int| 0 <= j < prev.len() && prev[j].0 == i;
                    assert(noted[j].0 == i);
                }
                if exists|j:int| 0 <= j < noted.len() && noted[j].0 == i {
                    let j = choose|j:int| 0 <= j < noted.len() && noted[j].0 == i;
                    if j < prev.len() { assert(prev[j].0 == i); }
                }
                assert(noted[prev.len() as int].0 == slot);
            }
        }
        now.set(s,x);
        proof {
            assert(edits@.take(k+1).drop_last() =~= edits@.take(k as int));
            assert(edits@.take(k+1).last() == (slot,x));
        }
        k += 1;
    }
    assert(edits@.take(k as int) =~= edits@);
    assert forall|i:int| 0 <= i < before.len() && before[i] != now[i] implies
        exists|j:int| 0 <= j < noted.len() && noted[j].0 == i by {
        assert(marked[i]);
    }
    fold_deltas(before,now,&noted,last)
}

} // verus!
