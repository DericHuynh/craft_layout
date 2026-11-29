//! Bounds notifications within a frame, by depth, verified with Verus
//! (`ui/proofs/repaint.rs` includes this file).
//!
//! After a layout, elements whose bounds changed notify their watchers,
//! whose writes may change the layout again. As the web's ResizeObserver
//! does, each round within a frame delivers only to elements deeper than
//! the shallowest one the round before delivered to (`deliver`), so a frame
//! runs at most `max depth + 1` rounds (`rounds_are_bounded`). What a frame
//! cannot deliver waits for the next frame, with a warning.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::memory::VecMemory;
#[allow(unused_imports)]
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
/// Element `i` may be delivered to this round.
pub open spec fn eligible(depths: Seq<u32>, changed: Seq<bool>, floor: Option<u32>, i: int) -> bool {
    changed[i] && match floor { None => true, Some(f) => depths[i] > f }
}
} // verus!

/// The changed elements this round delivers to (those deeper than `floor`,
/// all of them in a frame's first round), and the next round's floor: the
/// shallowest delivered depth. `None` if nothing is delivered.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires depths@.len() == changed@.len(),
    ensures
        forall|k: int| 0 <= k < r.0@.len() ==> (#[trigger] r.0@[k]) < depths@.len() && eligible(depths@, changed@, floor, r.0@[k] as int),
        forall|i: int| 0 <= i < depths@.len() && eligible(depths@, changed@, floor, i) ==> #[trigger] r.0@.contains(i as usize),
        r.0@.len() == 0 <==> r.1 is None,
        r.1 matches Some(next) ==> (floor matches Some(f) ==> next > f)
            && forall|k: int| 0 <= k < r.0@.len() ==> depths@[#[trigger] r.0@[k] as int] >= next,
    no_unwind
))]
pub fn deliver<M: VecMemory>(depths: &[u32], changed: &[bool], floor: Option<u32>) -> (Vec<usize>, Option<u32>) {
    let mut out: Vec<usize> = M::empty();
    let mut next: Option<u32> = None;
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= depths@.len(), depths@.len() == changed@.len(),
            forall|k: int| 0 <= k < out@.len() ==> (#[trigger] out@[k]) < i && eligible(depths@, changed@, floor, out@[k] as int),
            forall|j: int| 0 <= j < i && eligible(depths@, changed@, floor, j) ==> #[trigger] out@.contains(j as usize),
            out@.len() == 0 <==> next is None,
            next matches Some(n) ==> (floor matches Some(f) ==> n > f)
                && forall|k: int| 0 <= k < out@.len() ==> depths@[#[trigger] out@[k] as int] >= n,
        decreases depths@.len() - i,
    ))]
    while i < depths.len() {
        let take = changed[i] && match floor { None => true, Some(f) => depths[i] > f };
        if take {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = out@; }
            M::append(&mut out, i);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|j: int| 0 <= j < i + 1 && eligible(depths@, changed@, floor, j) implies #[trigger] out@.contains(j as usize) by {
                    if j < i {
                        assert(before.contains(j as usize));
                        let k = choose|k: int| 0 <= k < before.len() && before[k] == j as usize;
                        assert(out@[k] == j as usize);
                    } else {
                        assert(out@[before.len() as int] == i);
                    }
                }
            }
            next = match next {
                Some(n) if n <= depths[i] => Some(n),
                _ => Some(depths[i]),
            };
        }
        i += 1;
    }
    (out, next)
}

#[cfg(verus_keep_ghost)]
verus! {
/// Rounds that each deliver something raise their floor every time, and no
/// depth exceeds `max`: so a frame has at most `max + 1` such rounds.
pub proof fn rounds_are_bounded(floors: Seq<u32>, max: u32)
    requires
        forall|k: int| 0 < k < floors.len() ==> #[trigger] floors[k] > floors[k - 1],
        forall|k: int| 0 <= k < floors.len() ==> #[trigger] floors[k] <= max,
    ensures floors.len() <= max as int + 1,
{
    if floors.len() > 0 {
        floor_at_least_round(floors, floors.len() - 1);
        assert(floors[floors.len() - 1] <= max);
    }
}

/// Each round's floor is at least its round number.
proof fn floor_at_least_round(floors: Seq<u32>, k: int)
    requires 0 <= k < floors.len(), forall|j: int| 0 < j < floors.len() ==> #[trigger] floors[j] > floors[j - 1],
    ensures floors[k] >= k,
    decreases k,
{
    if k > 0 { floor_at_least_round(floors, k - 1); }
}
} // verus!
