//! What each specialization claims: the rare parameters (`Extensions`) a
//! fast path of sizing or placement handles. A node with any other bit of
//! the path's phase takes the general, verified path, so a new parameter
//! is declined everywhere until a specialization here claims it.
//!
//! A claim lists what its path handles, by name; it never subtracts from
//! everything. Most claims below are what the path tolerated when the
//! claims were introduced (2026-12-04): bits it did not read because they
//! cannot matter to what it takes (a leaf has no children to keep off its
//! corners; an outline matters only under a transform or corner keeping),
//! or that its own shape checks decline already (a size rule where the path
//! takes only `Fill` or pixel sizes).
#![allow(unexpected_cfgs)]

use crate::declarations::Extensions;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A node's own children: corner keeping, contour gaps, clearance, balanced
/// lines. Nothing a leaf, or a node read only as a child, depends on.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const OWN_CHILDREN: u32 = Extensions::CORNERS | Extensions::CONTOUR | Extensions::CLEARANCE | Extensions::LINE_BREAKS;

/// A child read for its sizes by a sizing fast path that checks its size,
/// bounds and size rule itself (prepare pair, ratio and fill stacks, the
/// known axis, ready stack leaves).
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const SIZED_CHILD: u32 = OWN_CHILDREN | Extensions::OUTLINE | Extensions::SIZE_RULE;

/// A child of a fast path that also reads its Final as its Regular, so
/// declines a size rule (the bounded pair leaf, the ready stack leaf).
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const FIXED_CHILD: u32 = OWN_CHILDREN | Extensions::OUTLINE;

/// A `Fill` child sized locally from its parent's space (`sizing_fill`):
/// a corner-keeping child's Final is capped, so it is declined.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const LOCAL_FILL_CHILD: u32 = Extensions::CONTOUR | Extensions::CLEARANCE | Extensions::LINE_BREAKS
    | Extensions::OUTLINE | Extensions::SIZE_RULE;

/// `LOCAL_FILL_CHILD` without a size rule: a child whose share is computed
/// in pixels (`sizing_fill::local_child`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const LOCAL_SHARE_CHILD: u32 = Extensions::CONTOUR | Extensions::CLEARANCE | Extensions::LINE_BREAKS
    | Extensions::OUTLINE;

/// A batch frame's direct sizes (`Frame::direct_size`): a `Fill` Regular
/// read from its parent's space.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const DIRECT_SIZE: u32 = SIZED_CHILD;

/// A child of the batch stack shares (`stack_shares`): in pixels only.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const STACK_SHARE_CHILD: u32 = FIXED_CHILD | Extensions::TURNED | Extensions::TRANSFORM;

/// A warm program's Final shortcut (`warm`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const WARM_FINAL: u32 = FIXED_CHILD | Extensions::TURNED | Extensions::TRANSFORM;

/// A node of the batch stack placements (`stack_placement`): stacks of
/// in-flow children, whose own shape and corner keeping it reads from the
/// parent style; turned children are declined by the frame (`any_turned`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const STACK_PLACEMENT: u32 = Extensions::TURNED | Extensions::TRANSFORM | OWN_CHILDREN | Extensions::OUTLINE
    | Extensions::WINDOW_OVERFLOW | Extensions::FREE_MARGINS | Extensions::STATIC_POSITION | Extensions::LINE_ARRANGE;

/// A child of the full stack plan (`stack_placement::full_plan`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const FULL_PLAN: u32 = Extensions::TURNED | Extensions::TRANSFORM | OWN_CHILDREN | Extensions::OUTLINE
    | Extensions::WINDOW_OVERFLOW | Extensions::FREE_MARGINS | Extensions::STATIC_POSITION | Extensions::LINE_ARRANGE;

/// A child of the prepared wrap placement (`wrap_placement`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const WRAP_PLACEMENT_CHILD: u32 = Extensions::TURNED | Extensions::TRANSFORM | OWN_CHILDREN | Extensions::OUTLINE
    | Extensions::WINDOW_OVERFLOW | Extensions::FREE_MARGINS | Extensions::STATIC_POSITION | Extensions::AUTO_MARGINS
    | Extensions::SAFE_ARRANGE | Extensions::LINE_ARRANGE;

/// The wrap leaf roster (`wrap_leaves`) and the prepared wrap placement's
/// container: lines packed alike, broken greedily.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) const GREEDY_WRAP: u32 = Extensions::TURNED | Extensions::TRANSFORM | Extensions::CORNERS | Extensions::CONTOUR
    | Extensions::CLEARANCE | Extensions::OUTLINE | Extensions::OFFSET | Extensions::AUTO_MARGINS | Extensions::SAFE
    | Extensions::SAFE_ARRANGE | Extensions::STATIC_POSITION | Extensions::WINDOW_OVERFLOW | Extensions::FREE_MARGINS;

#[cfg(test)]
mod tests {
    use crate::declarations::{Extensions, LayoutParams};
    use crate::{Lu, Xy};
    use crate::{ChildrenParams, ItemParams, NodeParams};

    /// The default record uses no rare parameter, and each one sets its
    /// own bit and no other.
    #[test]
    fn each_rare_parameter_sets_its_bit() {
        let base = LayoutParams::DEFAULT;
        assert_eq!(base.extensions(), Extensions(0));
        let cases: [(LayoutParams, u32); 9] = [
            (LayoutParams { node: NodeParams { turned: true, ..base.node }, ..base }, Extensions::TURNED),
            (LayoutParams { layout: ChildrenParams { contour_spacing: true, ..base.layout }, ..base }, Extensions::CONTOUR),
            (LayoutParams { item: ItemParams { offset: Xy::new(Lu::px(1), Lu::ZERO), ..base.item }, ..base }, Extensions::OFFSET),
            (LayoutParams { item: ItemParams { auto_margins: Xy::new([false, true], [false, false]), ..base.item }, ..base }, Extensions::AUTO_MARGINS),
            (LayoutParams { item: ItemParams { safe: Xy::new(false, true), ..base.item }, ..base }, Extensions::SAFE),
            (LayoutParams { layout: ChildrenParams { safe_arrange: true, ..base.layout }, ..base }, Extensions::SAFE_ARRANGE),
            (LayoutParams { item: ItemParams { static_position: true, ..base.item }, ..base }, Extensions::STATIC_POSITION),
            (LayoutParams { item: ItemParams { free_margins: true, ..base.item }, ..base }, Extensions::FREE_MARGINS),
            (LayoutParams { layout: ChildrenParams { clearance: Xy::new([Lu::ZERO, Lu::px(2)], [Lu::ZERO; 2]), ..base.layout }, ..base }, Extensions::CLEARANCE),
        ];
        for (params, bit) in cases {
            assert_eq!(params.extensions(), Extensions(bit), "{bit:#x}");
        }
    }

    /// A claim takes the bits it lists and declines the rest of its phase;
    /// bits of the other phase never count.
    #[test]
    fn claims_decline_what_they_do_not_list() {
        let offset = Extensions(Extensions::OFFSET);
        assert!(offset.sizing_within(0), "an offset is placement only");
        assert!(!offset.placement_within(super::STACK_PLACEMENT));
        assert!(Extensions(Extensions::SIZE_RULE).placement_within(0), "a size rule is sizing only");
        assert!(!Extensions(Extensions::SIZE_RULE).sizing_within(super::FIXED_CHILD));
        assert!(Extensions(Extensions::SIZE_RULE).sizing_within(super::SIZED_CHILD));
    }
}
