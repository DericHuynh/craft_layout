//! A verified tree attribute: each node's depth from its parent's. Ranks
//! follow keys (`rank(n) = n + 1`), so the rule may read a parent only when
//! the parent's key is lower; the proof forces that check, and with it the
//! recursion cannot loop, whatever the data.
use vstd::prelude::*;
use crate::spec::{Cx, Family, Keyed, Reader};

verus! {

pub open spec fn by_key(n: u32) -> nat { n as nat + 1 }

pub fn depths<'a, 's, 'env>(cx: &mut Cx<'a, 's, 'env>, parent: Keyed<'s, u32, u32>) -> Family<'s, u32, u32> {
    cx.recursive_family(Ghost(|n: u32| by_key(n)), move |r: &Reader<'_, 's, 'env>, depth: Family<'s, u32, u32>, n: &u32| -> u32
        requires r.rank@ == by_key(*n), depth.rank@ == (|n: u32| by_key(n)),
    {
        match r.entry(parent, n) {
            Some(p) => if *p < *n {
                let d = *r.at(depth, p);
                if d < u32::MAX { d + 1 } else { d }
            } else { 0 },
            None => 0,
        }
    })
}

/// Without the check, a parent may have a higher key: rejected.
#[cfg(feature = "unchecked")]
pub fn unchecked<'a, 's, 'env>(cx: &mut Cx<'a, 's, 'env>, parent: Keyed<'s, u32, u32>) -> Family<'s, u32, u32> {
    cx.recursive_family(Ghost(|n: u32| by_key(n)), move |r: &Reader<'_, 's, 'env>, depth: Family<'s, u32, u32>, n: &u32| -> u32
        requires r.rank@ == by_key(*n), depth.rank@ == (|n: u32| by_key(n)),
    {
        match r.entry(parent, n) { Some(p) => *r.at(depth, p), None => 0 }
    })
}

} // verus!
