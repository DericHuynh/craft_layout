//! Product folds and a trusted change stream over stable slots.
//! An absent slot models an insertion point or a deleted row. Reserve
//! enough slots for the trace. Empty slots contribute nothing.
#![allow(dead_code)]
use vstd::prelude::*;

verus! {

pub open spec fn fold<T,A>(xs: Seq<T>, init: A, step: spec_fn(A,T) -> A) -> A
    decreases xs.len()
{
    if xs.len() == 0 { init }
    else { step(fold(xs.drop_last(),init,step),xs.last()) }
}

pub open spec fn product<T,A,B>(f: spec_fn(A,T) -> A, g: spec_fn(B,T) -> B)
    -> spec_fn((A,B),T) -> (A,B)
{
    |s: (A,B), x: T| (f(s.0,x),g(s.1,x))
}

/// For any modeled sequence of accepted items, including empty sequences.
/// Neither commutativity nor an inverse is needed for this theorem.
pub proof fn projections<T,A,B>(xs: Seq<T>, a: A, b: B,
                               f: spec_fn(A,T) -> A, g: spec_fn(B,T) -> B)
    ensures fold(xs,(a,b),product(f,g)) == (fold(xs,a,f),fold(xs,b,g)),
    decreases xs.len()
{
    if xs.len() > 0 { projections(xs.drop_last(),a,b,f,g); }
}

type Stats = (int,int);
type Rows<T> = Seq<Option<T>>;
type Parse<T> = spec_fn(T) -> Option<i32>;
type Edit<T> = (int,Option<T>,Option<T>);

pub open spec fn accepted<T>(p: Parse<T>, x: Option<T>) -> Option<i32> {
    match x { None => None, Some(row) => p(row) }
}

pub open spec fn amount(x: Option<i32>) -> int {
    match x { None => 0, Some(v) => v as int }
}

pub open spec fn weight(x: Option<i32>) -> int {
    if x.is_some() { 1 } else { 0 }
}

pub open spec fn add<T>(p: Parse<T>) -> spec_fn(Stats,Option<T>) -> Stats {
    product(|s:int,x:Option<T>| s+amount(accepted(p,x)),
            |n:int,x:Option<T>| n+weight(accepted(p,x)))
}

pub open spec fn fresh<T>(p: Parse<T>, rows: Rows<T>) -> Stats {
    fold(rows,(0int,0int),add(p))
}

pub open spec fn remove(s: Stats, item: Option<i32>) -> Stats {
    (s.0-amount(item),s.1-weight(item))
}

pub open spec fn fits(s: Stats) -> bool {
    i64::MIN <= s.0 <= i64::MAX && 0 <= s.1 <= u32::MAX
}

/// Sufficient bounds for i64 sum and usize count on 32/64 bit targets.
pub proof fn bounded<T>(p: Parse<T>, rows: Rows<T>)
    requires rows.len() <= u32::MAX,
    ensures fits(fresh(p,rows)),
        -2147483648 * rows.len() <= fresh(p,rows).0 <= 2147483647 * rows.len(),
        0 <= fresh(p,rows).1 <= rows.len(),
    decreases rows.len()
{
    if rows.len() > 0 {
        bounded(p,rows.drop_last());
        let x = accepted(p,rows.last());
        assert(-2147483648 <= amount(x) <= 2147483647);
        assert(0 <= weight(x) <= 1);
    }
}

/// A replacement anywhere, including insertions, removals and filtering.
pub proof fn replace<T>(p: Parse<T>, rows: Rows<T>, i: int, new: Option<T>)
    requires 0 <= i < rows.len(),
    ensures fresh(p,rows.update(i,new)) == add(p)(remove(fresh(p,rows),accepted(p,rows[i])),new),
    decreases rows.len()
{
    let changed = rows.update(i,new);
    if i == rows.len()-1 {
        assert(changed.drop_last() =~= rows.drop_last());
        assert(rows.last() == rows[i]);
        assert(changed.last() == new);
    } else {
        replace(p,rows.drop_last(),i,new);
        assert(changed.drop_last() =~= rows.drop_last().update(i,new));
        assert(changed.last() == rows.last());
        assert(rows.drop_last()[i] == rows[i]);
    }
}

/// The caller's collection. The consumer below never reads these slots.
pub open spec fn updated<T>(rows: Rows<T>, edits: Seq<Edit<T>>) -> Rows<T>
    decreases edits.len()
{
    if edits.len() == 0 { rows } else {
        let (i,_,new) = edits.last();
        updated(rows,edits.drop_last()).update(i,new)
    }
}

pub open spec fn valid<T>(rows: Rows<T>, edits: Seq<Edit<T>>) -> bool
    decreases edits.len()
{
    if edits.len() == 0 { true } else {
        let (i,before,_) = edits.last();
        let prefix = edits.drop_last();
        let prior = updated(rows,prefix);
        valid(rows,prefix) && 0 <= i < prior.len() && prior[i] == before
    }
}

/// The reducer sees only signed rows. The slot number is a ghost witness.
pub open spec fn apply<T>(p: Parse<T>, start: Stats, edits: Seq<Edit<T>>) -> Stats
    decreases edits.len()
{
    if edits.len() == 0 { start } else {
        let (_,before,after) = edits.last();
        let prior = apply(p,start,edits.drop_last());
        add(p)(remove(prior,accepted(p,before)),after)
    }
}

/// Every prefix, including the intermediate removal, stays in range.
pub open spec fn safe_steps<T>(p: Parse<T>, start: Stats, edits: Seq<Edit<T>>) -> bool
    decreases edits.len()
{
    if edits.len() == 0 { fits(start) } else {
        let prefix = edits.drop_last();
        safe_steps(p,start,prefix)
            && fits(remove(apply(p,start,prefix),accepted(p,edits.last().1)))
            && fits(apply(p,start,edits))
    }
}

/// Reapply at each batch boundary. No restriction on batch length,
/// edit order or repeated edits to a slot. p is one fixed pure function.
pub proof fn batch<T>(p: Parse<T>, rows: Rows<T>, start: Stats, edits: Seq<Edit<T>>)
    requires rows.len() <= u32::MAX, valid(rows,edits), start == fresh(p,rows),
    ensures updated(rows,edits).len() == rows.len(),
        apply(p,start,edits) == fresh(p,updated(rows,edits)),
        safe_steps(p,start,edits),
    decreases edits.len()
{
    if edits.len() == 0 {
        bounded(p,rows);
    } else {
        let (i,before,after) = edits.last();
        let prefix = edits.drop_last();
        batch(p,rows,start,prefix);
        let prior = updated(rows,prefix);
        replace(p,prior,i,None);
        replace(p,prior,i,after);
        bounded(p,prior.update(i,None));
        bounded(p,prior.update(i,after));
        assert(remove(apply(p,start,prefix),accepted(p,before)) == fresh(p,prior.update(i,None)));
    }
}
/// Transform and filter before the reduction. The result is a logical
/// sequence for the proof only, never an intermediate runtime collection.
pub open spec fn values<T>(p: Parse<T>, rows: Rows<T>) -> Seq<i32>
    decreases rows.len()
{
    if rows.len() == 0 { Seq::empty() }
    else {
        let prior = values(p,rows.drop_last());
        match accepted(p,rows.last()) { None => prior, Some(v) => prior.push(v) }
    }
}

pub open spec fn plus() -> spec_fn(int,i32) -> int { |s:int,v:i32| s+v }
pub open spec fn increment() -> spec_fn(int,i32) -> int { |n:int,_v:i32| n+1 }

/// Relate the sparse slot representation to the actual accepted stream.
pub proof fn filter_fusion<T>(p: Parse<T>, rows: Rows<T>)
    ensures fresh(p,rows) == fold(values(p,rows),(0int,0int),product(plus(),increment())),
        fresh(p,rows).1 == values(p,rows).len(),
    decreases rows.len()
{
    if rows.len() != 0 {
        filter_fusion(p,rows.drop_last());
        if let Some(v) = accepted(p,rows.last()) {
            assert(values(p,rows).drop_last() =~= values(p,rows.drop_last()));
            assert(values(p,rows).last() == v);
        }
    }
}

/// Complete statement for one publication, starting from the preceding
/// publication. Rejections contribute neither to sum nor to count.
pub proof fn dashboard<T>(p: Parse<T>, rows: Rows<T>, start: Stats, edits: Seq<Edit<T>>)
    requires rows.len() <= u32::MAX, valid(rows,edits), start == fresh(p,rows),
    ensures
        apply(p,start,edits).0 == fold(values(p,updated(rows,edits)),0int,plus()),
        apply(p,start,edits).1 == values(p,updated(rows,edits)).len(),
        safe_steps(p,start,edits),
{
    batch(p,rows,start,edits);
    filter_fusion(p,updated(rows,edits));
    projections(values(p,updated(rows,edits)),0int,0int,plus(),increment());
}

} // verus!
