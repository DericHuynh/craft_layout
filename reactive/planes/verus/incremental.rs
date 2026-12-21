//! Refinement of the sparse update algorithm to a fresh left-to-right fold.
//! Leaves include absent slots. The old tree supplies cached pairs. A queue
//! may have repeats, extra entries and arbitrary order. Its contract is
//! coverage of changed members. No commutativity or inverse is assumed.
#![allow(unexpected_cfgs, dead_code)]
#![feature(proc_macro_hygiene)]
#![no_std]
extern crate alloc;
#[path = "../src/fold_tree.rs"]
mod fold_tree;
use fold_tree::{assoc, fold, join_spec, lemma_pairs, lemma_pow2_pos, pairs, pow2};
use vstd::prelude::*;

verus! {

pub open spec fn covers<T>(old: Seq<Option<T>>, now: Seq<Option<T>>, dirty: ISet<int>) -> bool {
    old.len() == now.len() && forall|i: int| 0 <= i < old.len() && !dirty.contains(i)
        ==> #[trigger] old[i] == now[i]
}

/// The parent queue represented as a set after deduplication.
pub open spec fn parents(d: ISet<int>) -> ISet<int> {
    ISet::new(|i: int| d.contains(2*i) || d.contains(2*i+1))
}

pub proof fn parent_image(d: ISet<int>, i: int)
    ensures parents(d).contains(i) <==> exists|j: int| d.contains(j) && j/2 == i,
{
    if d.contains(2*i) { assert((2*i)/2 == i); }
    if d.contains(2*i+1) { assert((2*i+1)/2 == i); }
    if exists|j: int| d.contains(j) && j/2 == i {
        let j = choose|j: int| d.contains(j) && j/2 == i;
        assert(j == 2*i || j == 2*i+1);
    }
}

/// Only listed parents compute a join. The other branch reads the cache.
pub open spec fn repair<T>(f: spec_fn(T,T) -> T, cached: Seq<Option<T>>,
                           now: Seq<Option<T>>, dirty: ISet<int>) -> Seq<Option<T>> {
    Seq::new(cached.len(), |i: int| if dirty.contains(i) {
        join_spec(f, now[2*i], now[2*i+1])
    } else { cached[i] })
}

pub proof fn level<T>(f: spec_fn(T,T) -> T, old: Seq<Option<T>>, now: Seq<Option<T>>, d: ISet<int>)
    requires covers(old,now,d), old.len()%2 == 0,
    ensures
        repair(f,pairs(f,old),now,parents(d)) == pairs(f,now),
        covers(pairs(f,old),pairs(f,now),parents(d)),
{
    let next = parents(d);
    let before = pairs(f,old);
    let after = pairs(f,now);
    assert forall|i: int| 0 <= i < before.len() && !next.contains(i)
            implies #[trigger] before[i] == after[i] by {
        assert(!d.contains(2*i) && !d.contains(2*i+1));
        assert(old[2*i] == now[2*i] && old[2*i+1] == now[2*i+1]);
    }
    assert(repair(f,before,now,next) =~= after);
}

pub open spec fn incremental<T>(f: spec_fn(T,T) -> T, old: Seq<Option<T>>,
                                now: Seq<Option<T>>, d: ISet<int>, h: nat) -> Option<T>
    decreases h
{
    if h == 0 { now[0] } else {
        let cached = pairs(f, old);
        let next = parents(d);
        incremental(f,cached,repair(f,cached,now,next),next,(h-1) as nat)
    }
}

/// For any height, even if every key changed, the repaired root equals
/// a fresh ordered fold over the final leaves. All levels are reusable.
pub proof fn from_scratch<T>(f: spec_fn(T,T) -> T, old: Seq<Option<T>>,
                              now: Seq<Option<T>>, d: ISet<int>, h: nat)
    requires assoc(f), covers(old,now,d), now.len() == pow2(h),
    ensures incremental(f,old,now,d,h) == fold(f,now),
    decreases h
{
    if h == 0 {
        assert(now.len() == 1);
        assert(now.drop_last() =~= Seq::<Option<T>>::empty());
        assert(fold(f,now.drop_last()) == None::<T>);
        assert(now.last() == now[0]);
    } else {
        let k = (h-1) as nat;
        lemma_pow2_pos(k);
        assert(now.len() == 2*pow2(k));
        level(f,old,now,d);
        from_scratch(f,pairs(f,old),pairs(f,now),parents(d),k);
        lemma_pairs(f,now);
    }
}

/// Growth with absent leaves preserves the previous result, regardless
/// of the amount of padding between the old end and a new sparse slot.
pub proof fn padding<T>(f: spec_fn(T,T) -> T, a: Seq<Option<T>>, b: Seq<Option<T>>)
    requires a.len() <= b.len(), b.take(a.len() as int) == a,
        forall|i: int| a.len() <= i < b.len() ==> #[trigger] b[i] == None::<T>,
    ensures fold(f,b) == fold(f,a),
    decreases b.len()
{
    if a.len() == b.len() {
        assert(a =~= b);
    } else {
        assert(b.drop_last().take(a.len() as int) =~= a);
        assert(b[b.len()-1] == None::<T>);
        padding(f,a,b.drop_last());
    }
}

/// Apply a finite stream of replacements, including None for removals.
/// A slot written repeatedly keeps the final value. Ignore out-of-range
/// entries in this model (runtime grows the tree before this stage).
pub open spec fn write_all<T>(base: Seq<Option<T>>, edits: Seq<(int,Option<T>)>) -> Seq<Option<T>>
    decreases edits.len()
{
    if edits.len() == 0 { base } else {
        let prior = write_all(base,edits.drop_last());
        let (i,x) = edits.last();
        if 0 <= i < prior.len() { prior.update(i,x) } else { prior }
    }
}

pub open spec fn marks<T>(edits: Seq<(int,Option<T>)>) -> ISet<int>
    decreases edits.len()
{
    if edits.len() == 0 { ISet::empty() } else {
        marks(edits.drop_last()).insert(edits.last().0)
    }
}

pub proof fn writes_cover<T>(base: Seq<Option<T>>, edits: Seq<(int,Option<T>)>)
    ensures covers(base,write_all(base,edits),marks(edits)),
    decreases edits.len()
{
    if edits.len() != 0 {
        let prev = edits.drop_last();
        let before = write_all(base,prev);
        writes_cover(base,prev);
        assert forall|i: int| 0 <= i < base.len() && !marks(edits).contains(i)
                implies #[trigger] base[i] == write_all(base,edits)[i] by {
            assert(!marks(prev).contains(i));
            assert(i != edits.last().0);
            assert(base[i] == before[i]);
        }
    }
}

/// No coverage assumption on the caller. Compute the mark set from writes.
pub proof fn edits_from_scratch<T>(f: spec_fn(T,T) -> T, base: Seq<Option<T>>,
                                  edits: Seq<(int,Option<T>)>, h: nat)
    requires assoc(f), base.len() == pow2(h),
    ensures incremental(f,base,write_all(base,edits),marks(edits),h) == fold(f,write_all(base,edits)),
{
    writes_cover(base,edits);
    from_scratch(f,base,write_all(base,edits),marks(edits),h);
}

/// A tree replacement can skip the intermediate removal. For any
/// preceding batch, the leaf values and the dirty set are unchanged.
/// Hence both executions compute the same repair at every level.
pub proof fn overwrite_once<T>(base: Seq<Option<T>>, edits: Seq<(int,Option<T>)>,
                               i: int, value: Option<T>)
    requires 0 <= i < base.len(),
    ensures
        write_all(base, edits.push((i,value))) ==
            write_all(base, edits.push((i,None)).push((i,value))),
        marks(edits.push((i,value))) == marks(edits.push((i,None)).push((i,value))),
{
    let cleared = edits.push((i,None));
    let prior = write_all(base,edits);
    writes_cover(base,edits);
    assert(cleared.drop_last() =~= edits);
    assert(edits.push((i,value)).drop_last() =~= edits);
    assert(cleared.push((i,value)).drop_last() =~= cleared);
    assert(write_all(base,cleared) == prior.update(i,None));
    assert(prior.update(i,None).update(i,value) =~= prior.update(i,value));
    assert(marks(cleared) == marks(edits).insert(i));
    assert(marks(edits.push((i,value))) == marks(edits).insert(i));
    assert(marks(cleared.push((i,value))) == marks(cleared).insert(i));
    assert(marks(edits).insert(i).insert(i) =~= marks(edits).insert(i));
}

} // verus!
