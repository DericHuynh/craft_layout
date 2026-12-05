//! Preparation of leaf slots that need no further read from the solver.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::units::{Factor, Lu};
use crate::declarations::{Axis, LayoutParams, Size, X, Y};
use crate::node_data::NodeLayoutData;
use crate::prepare_frame::FrameFloat;
#[cfg(not(verus_keep_ghost))]
use crate::solve::sizing_finish::inside_margins;
#[cfg(verus_keep_ghost)]
use crate::{prepare_frame::FrameWords, placement::geometry::FloatClassification,
    dependencies::sizing_finish::{inside_margins, margin_pair, subtract_margins}};

#[cfg(not(verus_keep_ghost))]
use crate::solve::cycle_rules;
#[cfg(verus_keep_ghost)]
use crate::{cycles::kernel as cycle_rules, dependencies::rules::Form,
    wrap_metrics::kernel as wrap_metrics};
#[cfg(verus_keep_ghost)]
use crate::node_flags::{NodeFlags, slot_index};
use cycle_rules::{Kind, SOLVED};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) open spec fn on_axis<T>(pair: crate::declarations::Xy<T>, axis: Axis) -> T {
    if axis is X { pair.x } else { pair.y }
}

pub(crate) open spec fn other_axis(axis: Axis) -> Axis {
    if axis is X { Y } else { X }
}

pub(crate) open spec fn aspect<F: FrameFloat>(main: Axis, cross: Lu, ratio: Factor) -> Lu {
    if main is X { crate::units::scaled(cross, ratio) } else { crate::units::unscaled(cross, ratio) }
}

pub(crate) open spec fn cross_regular<F: FrameFloat>(params: LayoutParams, cross: Axis, inner: Lu) -> Option<Lu> {
    // A turned leaf reads its stack on its other axis: no shortcut.
    if params.reframed() || !params.extensions().sizing_within(crate::specializations::SIZED_CHILD) { None } else {
    match on_axis(params.rules.size, cross) {
        Size::Fill => Some(subtract_margins::<F>(inner, margin_pair::<F>(params, cross))),
        Size::Frac(fraction) => Some(crate::units::scaled(inner, fraction)),
        _ => None,
    }
    }
}

pub(crate) open spec fn stack_regular<F: FrameFloat>(params: LayoutParams, main: Axis, cross: Lu) -> Option<(Lu, bool)> {
    match on_axis(params.rules.size, main) {
        Size::Pixels(size) => Some(((size), true)),
        Size::AspectRatio(ratio) => Some((aspect::<F>(main, cross, ratio), false)),
        _ => None,
    }
}

pub(crate) open spec fn solved_axis_pair(data: NodeLayoutData, axis: Axis, size: Lu, level: u16) -> bool {
    let regular = cycle_rules::slot_index(axis.index(), Kind::Regular) as int;
    let resolved = cycle_rules::slot_index(axis.index(), Kind::Final) as int;
    &&& data.values@[regular] == size && data.values@[resolved] == size
    &&& cycle_rules::read_state(data.flags.0, regular as u32) == SOLVED
    &&& cycle_rules::read_state(data.flags.0, resolved as u32) == SOLVED
}

pub(crate) open spec fn publish_stack_pairs(flags: u32) -> u32 {
    cycle_rules::phase_word(cycle_rules::phase_word(
        cycle_rules::phase_word(cycle_rules::phase_word(flags, 0, SOLVED), 2, SOLVED), 1, SOLVED), 3, SOLVED)
}

pub(crate) open spec fn no_bounds(params: LayoutParams, axis: Axis) -> bool {
    on_axis(params.rules.min, axis).is_none() && on_axis(params.rules.max, axis).is_none()
}

pub(crate) open spec fn axis_lane(axis: Axis, kind: Kind) -> int {
    cycle_rules::slot_index(axis.index(), kind) as int
}

pub(crate) open spec fn solved_axis_bits(axis: Axis) -> u32 {
    cycle_rules::phase_word(cycle_rules::phase_word(0, axis_lane(axis, Kind::Regular) as u32, SOLVED),
        axis_lane(axis, Kind::Final) as u32, SOLVED)
}







}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(size =>
    ensures size == match cross_regular::<F>(*params, cross, inner) {
        Some(value) if F::finite_word(value) => Some(value), _ => None,
    },
    no_unwind
))]
fn stack_leaf_cross<F: FrameFloat>(params: &LayoutParams, cross: Axis, inner: Lu) -> Option<Lu> {
    if params.reframed() || !params.extensions().sizing_within(crate::specializations::SIZED_CHILD) { return None; }
    let size = match *params.rules.size.component(cross) {
        // In or out of the flow, a Fill is the parent's box less its
        // margins.
        Size::Fill => {
            let [start, end] = *params.item.margin.component(cross);
            inside_margins::<F>(inner, [F::margin(start), F::margin(end)])
        }
        Size::Frac(fraction) => inner.scale(fraction),
        _ => return None,
    };
    if F::finite(size) { Some(size) } else { None }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures result == aspect::<F>(main, cross, ratio), no_unwind))]
pub(crate) fn aspect_size<F: FrameFloat>(main: Axis, cross: Lu, ratio: Factor) -> Lu {
    if matches!(main, X) { cross.scale(ratio) } else { cross.unscale(ratio) }
}

impl NodeLayoutData {
    /// Prepare both axes of a leaf in a stack with a fixed cross extent.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(out =>
        ensures match out {
            None => *final(self) == *old(self),
            Some((size, pixel)) => ({
                let main = other_axis(cross);
                let resolved_cross = cross_regular::<F>(*params, cross, inner_cross);
                &&& no_bounds(*params, main) && no_bounds(*params, cross)
                &&& resolved_cross.is_some() && F::finite_word(resolved_cross.unwrap())
                &&& stack_regular::<F>(*params, main, resolved_cross.unwrap()) == Some((size, pixel))
                &&& F::finite_word(size)
                &&& ({
                    let x = if cross is X { resolved_cross.unwrap() } else { size };
                    let y = if cross is X { size } else { resolved_cross.unwrap() };
                    let regular = if pixel { 0u16 } else { 4u16 };
                    let rx = if cross is X { 2u16 } else { regular };
                    let ry = if cross is X { regular } else { 2u16 };
                    &&& final(self).values@ == old(self).values@.update(0, x).update(2, x).update(1, y).update(3, y)
                    &&& final(self).flags.0 == publish_stack_pairs(old(self).flags.0)
                })
            }),
        },
        no_unwind
    ))]
    pub(crate) fn seed_ready_stack_leaf<F: FrameFloat>(
        &mut self, params: &LayoutParams, cross: Axis, inner_cross: Lu,
    ) -> Option<(Lu, bool)> {
        let main = cross.other();
        let main_size = *params.rules.size.component(main);
        if !matches!(main_size, Size::Pixels(_) | Size::AspectRatio(_))
            || params.rules.min.x.is_some() || params.rules.min.y.is_some()
            || params.rules.max.x.is_some() || params.rules.max.y.is_some()
            // A flex item's Final adds its share to its Regular.
            || params.custom_size_rule()
            || !params.extensions().sizing_within(crate::specializations::FIXED_CHILD)
        {
            return None;
        }
        let cross_size = stack_leaf_cross::<F>(params, cross, inner_cross)?;
        let (size, level, pixel) = match main_size {
            Size::Pixels(size) => ((size), 0, true),
            Size::AspectRatio(ratio) => {
                let size = aspect_size::<F>(main, cross_size, ratio);
                (size, 4, false)
            }
            _ => return None,
        };
        if !F::finite(size) { return None; }
        let (x, y, x_level, y_level) = match cross {
            X => (cross_size, size, 2, level),
            Y => (size, cross_size, level, 2),
        };
        self.publish_axis(X, x, x, x_level);
        self.publish_axis(Y, y, y, y_level);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(main == other_axis(cross));
            assert(no_bounds(*params, main) && no_bounds(*params, cross));
            assert(cross_regular::<F>(*params, cross, inner_cross) == Some(cross_size));
            assert(stack_regular::<F>(*params, main, cross_size) == Some((size, pixel)));
            assert(F::finite_word(cross_size) && F::finite_word(size));
            assert(level == if pixel { 0u16 } else { 4u16 });
            assert(cycle_rules::slot_index(0, Kind::Regular) == 0 && cycle_rules::slot_index(0, Kind::Final) == 2
                && cycle_rules::slot_index(1, Kind::Regular) == 1 && cycle_rules::slot_index(1, Kind::Final) == 3) by (compute_only);
        }
        Some((size, pixel))
    }

    /// Resolve a leaf against its stack's fixed cross-axis extent.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    pub(crate) fn seed_stack_leaf<F: FrameFloat>(&mut self, params: &LayoutParams, cross: Axis, inner_cross: Lu) -> bool {
        if params.rules.min.component(cross).is_some() || params.rules.max.component(cross).is_some() { return false; }
        let Some(cross_size) = stack_leaf_cross::<F>(params, cross, inner_cross) else { return false; };
        // The parent's pixel Regular and Final have levels zero and one.
        self.publish_axis(cross, cross_size, cross_size, 2);
        let main = cross.other();
        if let Size::AspectRatio(ratio) = *params.rules.size.component(main) {
            if params.rules.min.component(main).is_none() && params.rules.max.component(main).is_none() {
                let size = aspect_size::<F>(main, cross_size, ratio);
                if F::finite(size) { self.publish_axis(main, size, size, 4); }
            }
        }
        self.flags.check_state(main, Kind::Final) == SOLVED
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl NodeLayoutData {

}

#[cfg(test)]
mod tests {
    use crate::Lu;
    use super::*;
    use crate::{Margin, placement_geometry::RustFloat, prepare_nodes::seed_pixels};

    #[test]
    fn pixel_stack_leaf_matches_general_sizing_slots() {
        let margins = [Margin::px(Lu::from_px(0.25)).unwrap(), Margin::px(Lu::from_px(3.5)).unwrap()];
        for cross in [X, Y] {
            for (rule, free) in [(Size::Fill, false), (Size::Fill, true), (Size::Frac(Factor::ZERO), false)] {
                let mut params = LayoutParams::DEFAULT;
                params.rules.size[cross] = rule;
                params.rules.size[cross.other()] = Size::Pixels(Lu::ZERO);
                params.item.margin[cross] = margins;
                params.item.free_placement = free;

                let mut expected = NodeLayoutData::new();
                assert!(!seed_pixels::<RustFloat>(&mut expected, &params, None));
                assert!(expected.seed_stack_leaf::<RustFloat>(&params, cross, Lu::px(3)));

                let mut actual = NodeLayoutData::new();
                let (pixels, independent) = actual.seed_ready_stack_leaf::<RustFloat>(&params, cross, Lu::px(3)).unwrap();
                assert!(independent);
                assert_eq!(pixels.to_bits(), (-Lu::ZERO).to_bits());
                assert_eq!(actual.flags, expected.flags);
                assert_eq!(actual.values.map(Lu::to_bits), expected.values.map(Lu::to_bits));
                
            }
        }
    }
}
