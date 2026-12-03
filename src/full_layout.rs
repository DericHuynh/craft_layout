//! The full solve: a depth-first sizing search and placement of the whole
//! tree, without a dependency graph. `LayoutTree` frames all run on the batch
//! scheduler, which uses this search only for a frame whose cycle runs
//! through a grid. A custom `TreeAdapter` runs it from `solve_layout` and to
//! check `solve_layout_incremental_checked`.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::units::Num;
use crate::declarations::Xy;
use crate::sizing_pass;
use crate::vec_memory::VecMemory;
#[cfg(not(verus_keep_ghost))]
use crate::place::placement_entry::RootPlacement;
#[cfg(verus_keep_ghost)]
use crate::placement::{entry::RootPlacement, node::PlacementLinks};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait Access: sizing_pass::Access {
    #[cfg_attr(verus_keep_ghost, verus_spec(placement =>
        requires old(self).order().ordered(),
        ensures final(self).order() == old(self).order(), placement.evidence@.valid(),
            !placement.evidence@.partial, placement.evidence@.links == PlacementLinks::from_order(old(self).order()),
        no_unwind
    ))]
    fn place_full(&mut self) -> RootPlacement<Self::Id>;
}

/// Size and place the whole tree.
#[inline(never)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires old(tree).order().ordered(), old(tree).order().closed_subtrees(),
    ensures final(tree).order() == old(tree).order(),
    no_unwind
))]
pub(crate) fn run_owned<T: Access + ?Sized, M: VecMemory>(tree: &mut T, window: Xy<Num>) {
    tree.packed_stack_leaves().clear::<M>();
    sizing_pass::measure_full::<T, M>(tree, window);
    tree.place_full();
    tree.packed_stack_leaves().uniform_capture_open = false;
}
