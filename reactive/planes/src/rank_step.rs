//! Rank descent shared by point lookup and iteration. The Verus root
//! includes these exact functions. The proofs use mathematical integers
//! for the logical index, including out-of-range seeks.
#![allow(unexpected_cfgs)]
#[cfg(verus_keep_ghost)]
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) enum Step {
    Left,
    Item(usize),
    Right(usize),
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures match r {
        Step::Left => i < left,
        Step::Item(j) => j < width && i == left + j,
        Step::Right(j) => i == left + width + j,
    },
))]
pub(crate) fn step(i: usize, left: usize, width: usize) -> Step {
    if i < left {
        return Step::Left;
    }
    let offset = i - left;
    if offset < width {
        Step::Item(offset)
    } else {
        Step::Right(offset - width)
    }
}

#[cfg(verus_keep_ghost)]
verus! {

/// Looking up a rank in a subtree agrees with indexing its flat sequence.
/// These equations also give the starting position of a suffix iterator.
fn select<'a,T>(i: usize, left: &'a Vec<T>, items: &'a Vec<T>, right: &'a Vec<T>) -> (v: &'a T)
    requires i < left@.len() + items@.len() + right@.len(),
    ensures *v == (left@ + items@ + right@)[i as int],
{
    match step(i, left.len(), items.len()) {
        Step::Left => &left[i],
        Step::Item(j) => &items[j],
        Step::Right(j) => &right[j],
    }
}

/// A rotation with arbitrary payload blocks preserves every item's rank.
/// The reverse equality covers the opposite direction. Two applications
/// give either double rotation.
proof fn rotation<T>(a: Seq<T>, x: Seq<T>, b: Seq<T>, y: Seq<T>, c: Seq<T>)
    ensures ((a + x + b) + y + c) == (a + x + (b + y + c)),
{
    assert(((a + x + b) + y + c) =~= (a + x + (b + y + c)));
}

spec fn depth(a:int,b:int) -> int { if a > b { a+1 } else { b+1 } }
spec fn balanced(a:int,b:int) -> bool { a <= b+1 && b <= a+1 }

/// The two AVL repair cases, with the taller subtree on the left.
/// Heights are symmetric, so the mirror uses the same lemmas.
proof fn single(a:int,b:int,c:int)
    requires balanced(a,b), depth(a,b) == c+2, a >= b,
    ensures balanced(b,c), balanced(a,depth(b,c)),
        c+2 <= depth(a,depth(b,c)) <= c+3,
{}

proof fn double(a:int,b:int,c:int,d:int)
    requires balanced(b,c), balanced(a,depth(b,c)), depth(a,depth(b,c)) == d+2, a < depth(b,c),
    ensures balanced(a,b), balanced(c,d), balanced(depth(a,b),depth(c,d)),
        depth(depth(a,b),depth(c,d)) == d+2,
{}

} // verus!
