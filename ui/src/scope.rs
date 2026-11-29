//! The nearest ancestor that holds something, verified with Verus
//! (`ui/proofs/repaint.rs` includes this file): how a context lookup (and
//! so a theme scope) finds what applies to a node.
//!
//! `nearest` walks up from `start` and returns the first node that holds,
//! exactly `nearest_spec`: the node itself if it holds, else its parent's
//! answer. Ranks fall toward the root (an owner is born before what it
//! owns, `reactive::sched`'s well-formedness), so the walk ends.
#![allow(unexpected_cfgs)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
/// A chain of nodes toward a root.
pub trait Chain: Sized {
    type Id: Copy;
    spec fn up(&self, n: Self::Id) -> Option<Self::Id>;
    spec fn rank(&self, n: Self::Id) -> nat;
    spec fn holds(&self, n: Self::Id) -> bool;

    proof fn ranks_fall(&self)
        ensures forall|n: Self::Id| #[trigger] self.up(n) is Some ==> self.rank(self.up(n).unwrap()) < self.rank(n);

    fn up_of(&self, n: Self::Id) -> (r: Option<Self::Id>)
        ensures r == self.up(n),
        no_unwind;

    fn has(&self, n: Self::Id) -> (r: bool)
        ensures r == self.holds(n),
        no_unwind;
}

/// The nearest node from `n` up that holds.
pub open spec fn nearest_spec<C: Chain>(c: &C, n: Option<C::Id>) -> Option<C::Id>
    decreases (match n { Some(id) => c.rank(id) + 1, None => 0nat }),
{
    match n {
        None => None,
        Some(id) => if c.holds(id) { Some(id) } else {
            if c.up(id) is Some && c.rank(c.up(id).unwrap()) < c.rank(id) { nearest_spec(c, c.up(id)) } else { None }
        },
    }
}
} // verus!

#[cfg(not(verus_keep_ghost))]
pub trait Chain {
    type Id: Copy;
    fn up_of(&self, n: Self::Id) -> Option<Self::Id>;
    fn has(&self, n: Self::Id) -> bool;
}

/// The nearest node from `start` up that holds (`nearest_spec`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == nearest_spec(c, start), no_unwind))]
pub fn nearest<C: Chain>(c: &C, start: Option<C::Id>) -> Option<C::Id> {
    let mut at = start;
    #[cfg(verus_keep_ghost)]
    proof! { c.ranks_fall(); }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant nearest_spec(c, at) == nearest_spec(c, start),
        decreases (match at { Some(id) => c.rank(id) + 1, None => 0nat }),
    ))]
    loop {
        let Some(id) = at else { return None };
        if c.has(id) {
            return Some(id);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            c.ranks_fall();
            if c.up(id) is Some { assert(c.rank(c.up(id).unwrap()) < c.rank(id)); }
        }
        at = c.up_of(id);
    }
}
