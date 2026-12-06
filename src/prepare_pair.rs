//! Complete small stacks with ready pixel and Fill leaves.
#![allow(unexpected_cfgs)]

#[cfg(test)]
use crate::{BoxRules, ChildrenParams, ItemParams};
#[allow(unused_imports)]
use crate::units::Lu;
use crate::declarations::{Axis, ChildrenLayout, ContentMeasure, LayoutParams, Size, TextContent};
#[cfg(not(verus_keep_ghost))]
use crate::fill_budget;
use crate::node_data::NodeLayoutData;
use crate::node_flags::{NodeFlags, slot_index};
use crate::Pos;
use crate::prepare_frame::{self, FrameFloat};
use crate::prepare_nodes::Records;
#[cfg(not(verus_keep_ghost))]
use crate::{placement_geometry::FloatBounds, solve::{
    cycle_rules::Kind, fill_compaction as fill, sizing_fill::BoundRecords,
    sizing_finish::{clamp, inner, padding},
}};
#[cfg(verus_keep_ghost)]
use crate::{cycles::kernel::Kind, dependencies::sizing_finish::{clamp, inner, padding},
    fill::{budget as fill_budget, kernel as fill}, placement::geometry::FloatBounds,
    prepare_nodes::live, sizing_fill::BoundRecords};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
use fill::FloatOps;

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) open spec fn ready_pair_records<T: Records + ?Sized>(tree: &T, parent: T::Id) -> bool {
    let links = crate::placement::node::PlacementLinks::from_order(tree.order());
    match links.leaf_pair(parent) {
        Some((first, second)) => tree.layout_record(first).placement == crate::placement::kernel::PlacementWork::Clean
            && tree.layout_record(second).placement == crate::placement::kernel::PlacementWork::Clean,
        None => false,
    }
}

pub(crate) open spec fn pair_marker<T: Records + ?Sized>(tree: &T, parent: T::Id) -> bool {
    tree.layout_record(parent).prepared_placement & NodeLayoutData::PREPARED_PAIR != 0
}
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
struct BoundedLeaf {
    main: Lu,
    cross: Lu,
    margins: Lu,
    outer_cross: Lu,
    weight: crate::units::Factor,
    bound: Kind,
    spans: bool,
    start: bool,
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
fn leaf<F: FrameFloat>(params: &LayoutParams, axis: Axis) -> Option<BoundedLeaf> {
    let cross = axis.other();
    let Size::Pixels(main) = *params.rules.size.component(axis) else { return None; };
    let main = main;
    let Size::Pixels(cross_size) = *params.rules.size.component(cross) else { return None; };
    let cross_size = cross_size;
    let bound = match (*params.rules.min.component(axis), *params.rules.max.component(axis)) {
        (Some(Size::Fill), None) => Kind::Min,
        (None, Some(Size::Fill)) => Kind::Max,
        _ => return None,
    };
    if params.node.disabled || params.item.free_placement || params.reframed()
        || !crate::arrangement::lineless(&params.layout.arrangement)
        || params.rules.min.component(cross).is_some() || params.rules.max.component(cross).is_some()
        || !F::finite(main) || !F::finite(cross_size) || !params.item.fill_weight.is_finite() || params.custom_size_rule()
        || !params.extensions().sizing_within(crate::specializations::FIXED_CHILD)
    {
        return None;
    }
    let [main_start, main_end] = *params.item.margin.component(axis);
    let [cross_start, cross_end] = *params.item.margin.component(cross);
    let margins = F::margin(main_start).add(F::margin(main_end));
    let cross_margins = F::margin(cross_start).add(F::margin(cross_end));
    let outer_cross = if cross_margins.0 == 0 { cross_size } else { cross_size.add(cross_margins) };
    Some(BoundedLeaf {
        main, cross: cross_size, margins, outer_cross, weight: (params.item.fill_weight), bound,
        spans: crate::declarations::grid_searched(params),
        start: matches!(*params.item.position.component(cross), Pos::Start)
            && main_start.is_zero() && main_end.is_zero() && cross_start.is_zero() && cross_end.is_zero(),
    })
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
fn target<F: FrameFloat>(leaf: &BoundedLeaf, share: crate::units::Factor) -> Option<(Lu, Lu)> {
    let bound = share.apportion(leaf.weight);
    if !F::finite(bound) { return None; }
    let final_size = match leaf.bound {
        Kind::Min if bound.0 >= leaf.main.0 => F::max(leaf.main, bound),
        Kind::Max if bound.0 <= leaf.main.0 => F::min(leaf.main, bound),
        _ => return None,
    };
    Some((bound, final_size))
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(data =>
    ensures data.placement == crate::placement::kernel::PlacementWork::Clean,
    no_unwind
))]
fn publish_leaf<T: Records + ?Sized>(axis: Axis, leaf: &BoundedLeaf, bound: Lu, size: Lu) -> NodeLayoutData {
    let mut data = T::empty_record();
    let bound_index = slot_index(axis, leaf.bound);
    data.publish_axis(axis, leaf.main, size, 0);
    data.publish_axis(axis.other(), leaf.cross, leaf.cross, 0);
    data.publish_slot(bound_index, bound);
    {
        // (dependency levels are no longer stored)
        // (dependency levels are no longer stored)
    }
    data
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires live(old(tree), node), old(tree).order().ordered(),
    ensures final(tree).order() == old(tree).order(),
        result.is_some() && pair_marker(final(tree), node) ==> ready_pair_records(final(tree), node),
    no_unwind
))]
pub(crate) fn ready<T: BoundRecords + ?Sized>(tree: &mut T, node: T::Id) -> Option<(Axis, Lu)> {
    let params = tree.params(node);
    let ChildrenLayout::Sequence { axis, spacing, lines: None, arrange: _ } = params.layout.arrangement else { return None; };
    let spacing = spacing;
    match axis {
        Axis::X => ready_on_axis::<T, true>(tree, node, spacing),
        Axis::Y => ready_on_axis::<T, false>(tree, node, spacing),
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires live(old(tree), node), old(tree).order().ordered(),
    ensures final(tree).order() == old(tree).order(),
        result.is_some() && pair_marker(final(tree), node) ==> ready_pair_records(final(tree), node),
    no_unwind
))]
fn ready_on_axis<T: BoundRecords + ?Sized, const HORIZONTAL: bool>(
    tree: &mut T, node: T::Id, spacing: Lu,
) -> Option<(Axis, Lu)> {
    let axis = if HORIZONTAL { Axis::X } else { Axis::Y };
    let cross = axis.other();
    let params = tree.params(node);
    let Size::Pixels(main) = *params.rules.size.component(axis) else { return None; };
    let main = main;
    if !matches!(*params.rules.size.component(cross), Size::FitContent)
        || params.node.disabled || !matches!(params.measure.text, TextContent::None)
        || !matches!(params.measure.custom, ContentMeasure::None)
        || params.rules.min.x.is_some() || params.rules.max.x.is_some()
        || params.rules.min.y.is_some() || params.rules.max.y.is_some()
        || !T::Float::finite(main) || !T::Float::finite(spacing)
    {
        return None;
    }

    let first = tree.first(node)?;
    #[cfg(verus_keep_ghost)]
    proof! { tree.order().node_facts(node); }
    let first_params = tree.params(first);
    if matches!(*first_params.rules.size.component(axis), Size::Fill) {
        return regular_fill(tree, node, first, axis, spacing, main);
    }
    let a = leaf::<T::Float>(first_params, axis)?;
    let second = tree.sibling(first)?;
    let b = leaf::<T::Float>(tree.params(second), axis)?;
    if tree.sibling(second).is_some() || tree.first(first).is_some() || tree.first(second).is_some() {
        return None;
    }
    let main_padding = padding(params, axis);
    let cross_padding = padding(params, cross);
    if !T::Float::finite(main_padding) || !T::Float::finite(cross_padding) { return None; }
    let available = fill_budget::after_gaps(inner::<T::Float>(main, main_padding), spacing);
    let available = fill_budget::charge(fill_budget::charge(available, a.margins), b.margins);
    let weight = crate::units::Factor::ZERO.add(a.weight).add(b.weight);
    let share = fill_budget::share(fill_budget::nonnegative(available), Lu::ZERO, weight);
    if !share.is_finite() { return None; }
    // If neither tentative target crosses its opposite pixel limit,
    // the ordered Fill resolver returns this first share unchanged.
    let (a_bound, a_size) = target::<T::Float>(&a, share)?;
    let (b_bound, b_size) = target::<T::Float>(&b, share)?;
    let max_cross = T::Float::max(T::Float::max(Lu::ZERO, a.outer_cross), b.outer_cross);
    let flags = if a.spans || b.spans { NodeFlags::GRID_SPANS } else { 0 };
    #[allow(unused_mut)]
    let mut data = publish_parent::<T>(params, axis, main, spacing, cross_padding, max_cross, flags, share)?;
    if a.start && b.start { data.prepared_placement |= NodeLayoutData::PREPARED_PAIR; }
    *tree.edit(first) = publish_leaf::<T>(axis, &a, a_bound, a_size);
    *tree.edit(second) = publish_leaf::<T>(axis, &b, b_bound, b_size);
    let cross = axis.other();
    let fit = data.values[slot_index(cross, Kind::Regular)];
    *tree.edit(node) = data;
    Some((cross, fit))
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures result.is_some() ==> result.unwrap().prepared_placement == 0,
    no_unwind
))]
fn publish_parent<T: Records + ?Sized>(params: &LayoutParams, axis: Axis, main: Lu, spacing: Lu,
    cross_padding: Lu, max_cross: Lu, flags: u32, share: crate::units::Factor,
) -> Option<NodeLayoutData> {
    let cross = axis.other();
    let mut data = T::empty_record();
    data.flags.0 = flags;
    data.n_placed_children = 2;
    data.publish_axis(axis, main, main, 0);
    prepare_frame::publish_fit::<T::Float>(cross, max_cross, params.measure.image, Some(axis), spacing, 2, cross_padding,
        &mut data.flags.0, &mut data.values);
    let fit = data.values[slot_index(cross, Kind::Regular)];
    if !T::Float::finite(fit) { return None; }
    data.publish_axis(cross, fit, fit, 1);
    let share_index = slot_index(axis, Kind::EvenShare);
    data.publish_slot(share_index, share.as_slot());
    // (dependency levels are no longer stored)
    Some(data)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
struct FillLeaf {
    min: Option<Lu>,
    max: Option<Lu>,
    cross: Lu,
    margins: Lu,
    outer_cross: Lu,
    weight: crate::units::Factor,
    spans: bool,
    start: bool,
}
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
fn pixel_bound<F: FrameFloat>(size: Option<Size>) -> Option<Option<Lu>> {
    match size {
        None => Some(None),
        Some(Size::Pixels(value)) if F::finite(value) => Some(Some(value)),
        _ => None,
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
fn fill_leaf<F: FrameFloat>(params: &LayoutParams, axis: Axis) -> Option<FillLeaf> {
    let cross = axis.other();
    if !matches!(*params.rules.size.component(axis), Size::Fill) { return None; }
    let Size::Pixels(cross_size) = *params.rules.size.component(cross) else { return None; };
    let cross_size = cross_size;
    if params.node.disabled || params.item.free_placement || params.reframed()
        || !crate::arrangement::lineless(&params.layout.arrangement)
        || params.rules.min.component(cross).is_some() || params.rules.max.component(cross).is_some()
        || !F::finite(cross_size) || !params.item.fill_weight.is_finite()
        || !params.extensions().sizing_within(crate::specializations::SIZED_CHILD)
    {
        return None;
    }
    let min = pixel_bound::<F>(*params.rules.min.component(axis))?;
    let max = pixel_bound::<F>(*params.rules.max.component(axis))?;
    if matches!((min, max), (Some(a), Some(b)) if a.0 > b.0) { return None; }
    let [main_start, main_end] = *params.item.margin.component(axis);
    let [cross_start, cross_end] = *params.item.margin.component(cross);
    let margins = F::margin(main_start).add(F::margin(main_end));
    let cross_margins = F::margin(cross_start).add(F::margin(cross_end));
    let outer_cross = if cross_margins.0 == 0 { cross_size } else { cross_size.add(cross_margins) };
    Some(FillLeaf {
        min, max, cross: cross_size, margins, outer_cross, weight: (params.item.fill_weight),
        spans: crate::declarations::grid_searched(params),
        start: matches!(*params.item.position.component(cross), Pos::Start)
            && main_start.is_zero() && main_end.is_zero() && cross_start.is_zero() && cross_end.is_zero(),
    })
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(data =>
    ensures data.placement == crate::placement::kernel::PlacementWork::Clean,
    no_unwind
))]
fn filled_leaf<T: Records + ?Sized>(axis: Axis, leaf: &FillLeaf, regular: Lu) -> NodeLayoutData {
    let mut data = T::empty_record();
    if let Some(min) = leaf.min { data.publish_slot(slot_index(axis, Kind::Min), min); }
    if let Some(max) = leaf.max { data.publish_slot(slot_index(axis, Kind::Max), max); }
    let size = clamp::<T::Float>(regular, leaf.min, leaf.max);
    data.publish_axis(axis, regular, size, 3);
    data.publish_axis(axis.other(), leaf.cross, leaf.cross, 0);
    data
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires live(old(tree), node), live(old(tree), first), old(tree).order().ordered(),
        (old(tree).order().first)(node) == Some(first),
    ensures final(tree).order() == old(tree).order(),
        result.is_some() && pair_marker(final(tree), node) ==> ready_pair_records(final(tree), node),
    no_unwind
))]
fn regular_fill<T: BoundRecords + ?Sized>(tree: &mut T, node: T::Id, first: T::Id, axis: Axis, spacing: Lu, main: Lu) -> Option<(Axis, Lu)> {
    let second = tree.sibling(first)?;
    if tree.sibling(second).is_some() || tree.first(first).is_some() || tree.first(second).is_some() {
        return None;
    }
    let a = fill_leaf::<T::Float>(tree.params(first), axis)?;
    let b = fill_leaf::<T::Float>(tree.params(second), axis)?;
    let a_bound = a.min.is_some() || a.max.is_some();
    let b_bound = b.min.is_some() || b.max.is_some();
    let params = tree.params(node);
    let main_padding = padding(params, axis);
    let cross_padding = padding(params, axis.other());
    if !T::Float::finite(main_padding) || !T::Float::finite(cross_padding) { return None; }
    let available = fill_budget::after_gaps(inner::<T::Float>(main, main_padding), spacing);
    let available = fill_budget::nonnegative(fill_budget::charge(fill_budget::charge(available, a.margins), b.margins));
    let weight = crate::units::Factor::ZERO.add(a.weight).add(b.weight);
    let share = match (a_bound, b_bound) {
        (true, true) => return None,
        (false, false) => fill_budget::share(available, Lu::ZERO, weight),
        _ => {
            let (bounded, other) = if a_bound { (&a, &b) } else { (&b, &a) };
            let terms = fill::FillChild::new_with::<T::BoundFloat>(None, bounded.min, bounded.max, false, bounded.weight);
            let share = fill::single_constraint_share::<T::BoundFloat>(terms, available, weight, Some(other.weight.abs()))?;
            // As the general resolver: a floor that overflows leaves the other nothing.
            if share.0 < 0 { crate::units::Factor::ZERO } else { share }
        }
    };

    let a_size = share.apportion(a.weight);
    let b_size = share.apportion(b.weight);
    if !T::Float::finite(a_size) || !T::Float::finite(b_size) { return None; }
    let max_cross = T::Float::max(T::Float::max(Lu::ZERO, a.outer_cross), b.outer_cross);
    let spans = if a.spans || b.spans { NodeFlags::GRID_SPANS } else { 0 };
    #[allow(unused_mut)]
    let mut data = publish_parent::<T>(params, axis, main, spacing, cross_padding, max_cross, spans | NodeFlags::flex_child(axis), share)?;
    if a.start && b.start { data.prepared_placement |= NodeLayoutData::PREPARED_PAIR; }
    *tree.edit(first) = filled_leaf::<T>(axis, &a, a_size);
    *tree.edit(second) = filled_leaf::<T>(axis, &b, b_size);
    let cross = axis.other();
    let fit = data.values[slot_index(cross, Kind::Regular)];
    *tree.edit(node) = data;
    Some((cross, fit))
}

#[cfg(all(test, not(verus_keep_ghost)))]
#[test]
fn ready_fill_pair_preserves_resolver_values_and_ranks() {
    use crate::{Lu, Arrange, LayoutData, Kernel, XyRect, declarations::{Margin, X, Xy, Y},
        solve::Solve};

    #[derive(Clone)]
    struct Fixture {
        params: [LayoutParams; 3],
        records: [NodeLayoutData; 3],
        layout: LayoutData<usize>,
    }

    impl Kernel for Fixture {
        type NodeId = usize;
        fn root(&self) -> usize { 0 }
        fn parent(&self, node: usize) -> Option<usize> { (node != 0).then_some(0) }
        fn first_child(&self, node: usize) -> Option<usize> { (node == 0).then_some(1) }
        fn next_sibling(&self, node: usize) -> Option<usize> { (node == 1).then_some(2) }
        fn node_layout_params(&self, node: usize) -> &LayoutParams { &self.params[node] }
        fn node_layout_data(&self, node: usize) -> &NodeLayoutData { &self.records[node] }
        fn node_layout_data_mut(&mut self, node: usize) -> &mut NodeLayoutData { &mut self.records[node] }
        fn layout_data(&mut self) -> &mut LayoutData<usize> { &mut self.layout }
        fn write_output_rect(&mut self, _: usize, _: XyRect, _: XyRect) {}
    }

    for axis in [X, Y] {
        for (minimum, maximum) in [(Some(Lu::from_px(91.25)), None), (None, Some(Lu::from_px(26.5)))] {
            let mut root = LayoutParams {
                rules: BoxRules { size: Xy::new_symm(Size::FitContent), ..LayoutParams::DEFAULT.rules },
                layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing: Lu::from_px(1.25), lines: None }, ..LayoutParams::DEFAULT.layout },
                ..LayoutParams::DEFAULT
            };
            root.rules.size[axis] = Size::Pixels(Lu::from_px(108.5));
            root.rules.padding[axis] = [Lu::from_px(2.25), Lu::from_px(1.75)];
            let mut first = LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::Fill), ..LayoutParams::DEFAULT.rules }, item: ItemParams { fill_weight: crate::units::Factor::from_f64(1.25), ..LayoutParams::DEFAULT.item }, ..LayoutParams::DEFAULT };
            first.rules.size[axis.other()] = Size::Pixels(Lu::from_px(16.25));
            first.item.margin[axis] = [Margin::px(Lu::from_px(-0.25)).unwrap(), Margin::px(Lu::from_px(0.75)).unwrap()];
            let mut second = first;
            second.item.fill_weight = crate::units::Factor::from_f64(2.5);
            second.rules.size[axis.other()] = Size::Pixels(Lu::from_px(13.5));
            second.rules.min[axis] = minimum.map(Size::Pixels);
            second.rules.max[axis] = maximum.map(Size::Pixels);
            let mut tree = Fixture {
                params: [root, first, second], records: [NodeLayoutData::new(); 3], layout: LayoutData::new(),
            };
            let mut ordinary = tree.clone();

            assert!(ready(&mut tree, 0).is_some());
            ordinary.prepare(0);
            for node in 0..3 {
                ordinary.solve_slot(node, X, Kind::Final);
                ordinary.solve_slot(node, Y, Kind::Final);
            }
            for (actual, expected) in tree.records.iter().zip(&ordinary.records) {
                // The pair has already finished its children.
                assert_eq!(actual.flags.0, expected.flags.0 & !NodeFlags::DESCENDANTS_NEED_SOLVE);
                assert_eq!(actual.values.map(Lu::to_bits), expected.values.map(Lu::to_bits));
                
            }
        }
    }
}

#[cfg(all(test, not(verus_keep_ghost)))]
#[test]
fn ready_pair_placement_matches_the_general_write_order_and_rectangle_bits() {
    #[allow(unused_imports)]
    use alloc::{borrow::ToOwned, boxed::Box, string::{String, ToString}, vec::Vec};
    use crate::{Factor, Lu, Arrange, LayoutData, PixelScale, Kernel, XyRect, declarations::{X, Xy, Y}, place::Place};

    struct Fixture {
        params: [LayoutParams; 6],
        records: [NodeLayoutData; 6],
        layout: LayoutData<usize>,
        writes: Vec<(usize, Xy<[u64; 2]>, Xy<[u64; 2]>)>,
    }

    impl Kernel for Fixture {
        type NodeId = usize;

        fn root(&self) -> usize { 0 }
        fn parent(&self, node: usize) -> Option<usize> { [None, Some(0), Some(0), Some(2), Some(2), Some(0)][node] }
        fn first_child(&self, node: usize) -> Option<usize> { [Some(1), None, Some(3), None, None, None][node] }
        fn next_sibling(&self, node: usize) -> Option<usize> { [None, Some(2), Some(5), Some(4), None, None][node] }
        fn node_layout_params(&self, node: usize) -> &LayoutParams { &self.params[node] }
        fn node_layout_data(&self, node: usize) -> &NodeLayoutData { &self.records[node] }
        fn node_layout_data_mut(&mut self, node: usize) -> &mut NodeLayoutData { &mut self.records[node] }
        fn layout_data(&mut self) -> &mut LayoutData<usize> { &mut self.layout }
        fn write_output_rect(&mut self, node: usize, rect: XyRect, local: XyRect) {
            let bits = |rect: XyRect| Xy::new(rect.x.map(Lu::to_bits), rect.y.map(Lu::to_bits));
            self.writes.push((node, bits(rect), bits(local)));
        }
    }

    for axis in [X, Y] {
        let mode = ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing: Lu::from_px(1.25), lines: None };
        let root = LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::px(250))), ..LayoutParams::DEFAULT.rules }, layout: ChildrenParams { arrangement: mode, ..LayoutParams::DEFAULT.layout }, ..LayoutParams::DEFAULT };
        let leading = LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::from_px(13.5))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT };
        let mut parent = LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::FitContent), ..LayoutParams::DEFAULT.rules }, layout: ChildrenParams { arrangement: mode, ..LayoutParams::DEFAULT.layout }, ..LayoutParams::DEFAULT };
        parent.rules.size[axis] = Size::Pixels(Lu::px(100));
        parent.rules.padding[axis] = [Lu::from_px(2.25), Lu::ONE];
        parent.rules.padding[axis.other()] = [Lu::ZERO, Lu::from_px(0.25)];
        let mut first = LayoutParams {
            rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules },
            item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
            ..LayoutParams::DEFAULT
        };
        first.rules.min[axis] = Some(Size::Fill);
        let mut second = first;
        second.rules.size[axis.other()] = Size::Pixels(Lu::ZERO);
        let mut tree = Fixture {
            params: [root, leading, parent, first, second, leading],
            records: [NodeLayoutData::new(); 6],
            layout: LayoutData::new(),
            writes: Vec::new(),
        };

        for scale in [None, PixelScale::new(Factor::from_f64(1.25))] {
            tree.layout.set_pixel_scale(scale);
            tree.solve_layout(Xy::new_symm(Lu::px(250)));
            assert_ne!(tree.records[2].prepared_placement & NodeLayoutData::PREPARED_PAIR, 0);
            assert!(tree.writes.iter().map(|item| item.0).eq(0..6));
            let fresh = core::mem::take(&mut tree.writes);
            tree.place_nodes_with::<false>(false);
            assert_eq!(fresh, tree.writes);
            tree.writes.clear();
        }
    }
}
