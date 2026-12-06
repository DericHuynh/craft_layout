//! Native preparation operations over individual initialized layout records.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::units::{Factor, Lu};
#[allow(unused_imports)]
use alloc::vec::Vec;
#[path = "prepare_fill_stack.rs"]
mod fill_stack;
#[path = "prepare_ratio_stack.rs"]
mod ratio_stack;
#[path = "wrap_ready.rs"]
mod wrap_ready;

use crate::declarations::{MAX_GRID_TRACKS, Axis, ChildrenLayout, LayoutParams, MainAxisCellSize, Size, Xy};
use crate::node_data::NodeLayoutData;
use crate::node_flags::{NodeFlags, slot_index};
use crate::prepare_frame::{self, FrameFloat, KnownAxis, KnownStack, PrepareFrame};
#[cfg(not(verus_keep_ghost))]
use crate::placement_geometry::Arrange;
#[cfg(verus_keep_ghost)]
use crate::placement::geometry::Arrange;
use crate::prepare_walk::{self, ChildStep, State};
use crate::vec_memory::VecMemory;
use crate::{packed_stack_leaf::{PackedStackLeaves, PreparedStackLeaf, StackLeafGroup}, vec_memory::{FallibleVecMemory, try_append}};
use crate::work_stack;
use core::marker::PhantomData;
#[cfg(verus_keep_ghost)]
use crate::prepare_frame::{FrameWords, Order, frame_live, remaining};
#[cfg(verus_keep_ghost)]
use crate::placement::{node::PlacementLinks, modes::{leaf_path, leaf_path_push, packed_ids, packed_ids_push}};
use crate::Pos;
#[cfg(verus_keep_ghost)]
use crate::declarations::{X, Y};
#[cfg(not(verus_keep_ghost))]
use crate::solve::{cycle_rules, sizing_fill::{self, BoundRecords}, sizing_finish};
#[cfg(not(verus_keep_ghost))]
use crate::fill_budget;
#[cfg(verus_keep_ghost)]
use crate::{dependencies::sizing_finish, fill::budget as fill_budget, sizing_pass};
#[cfg(not(verus_keep_ghost))]
use crate::placement_geometry::FloatBounds;
#[cfg(verus_keep_ghost)]
use crate::{cycles::kernel as cycle_rules, sizing_fill::{self, BoundRecords},
    placement::geometry::FloatBounds};
#[cfg(verus_keep_ghost)]
use crate::prepare_leaf::no_bounds;
use cycle_rules::Kind;

#[path = "prepare_pair.rs"]
mod prepare_pair;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct Summary {
    pub(crate) nodes: u32,
    pub(crate) needs_solve: bool,
}

#[cfg(verus_keep_ghost)]
verus! {
pub(crate) trait RecordModel {
    type Id: Copy;
    type Float: FrameFloat;

    spec fn order(&self) -> Order<Self::Id>;
    spec fn layout_params(&self, node: Self::Id) -> LayoutParams;
    spec fn layout_record(&self, node: Self::Id) -> NodeLayoutData;
    spec fn packed_state(&self) -> PackedStackLeaves<Self::Id>;
    spec fn root_calls(&self) -> Seq<(Self::Id, Axis, Kind)>;
}

pub(crate) open spec fn live<T: RecordModel + ?Sized>(tree: &T, node: T::Id) -> bool {
    (tree.order().live)(node)
}

fn save_order<T: RecordModel + ?Sized>(tree: &T) -> (order: Ghost<Order<T::Id>>)
    ensures order@ == tree.order(),
    no_unwind
{ Ghost(tree.order()) }

pub(crate) open spec fn fit_leaf_span<T: Records + ?Sized>(
    tree: &T, first: Option<T::Id>, next: Option<T::Id>, start: u32,
) -> bool {
    let rows = tree.packed_state().rows@;
    start <= rows.len()
        && leaf_path(PlacementLinks::from_order(tree.order()), |_: T::Id| false, first,
            packed_ids(rows, start as int, rows.len() as int), next)
}

fn save_packed_rows<T: Records + ?Sized>(tree: &T) -> (out: Ghost<Seq<PreparedStackLeaf<T::Id>>>)
    ensures out@ == tree.packed_state().rows@,
    no_unwind
{ Ghost(tree.packed_state().rows@) }

proof fn append_fit_leaf<I>(order: Order<I>, first: Option<I>, prior: Seq<PreparedStackLeaf<I>>, start: int,
    row: PreparedStackLeaf<I>, after: Seq<PreparedStackLeaf<I>>, next: Option<I>,
)
    requires
        0 <= start <= prior.len(), after == prior.push(row),
        leaf_path(PlacementLinks::from_order(order), |_: I| false, first,
            packed_ids(prior, start, prior.len() as int), Some(row.id)),
        (order.first)(row.id).is_none(), next == (order.sibling)(row.id),
    ensures leaf_path(PlacementLinks::from_order(order), |_: I| false, first,
        packed_ids(after, start, after.len() as int), next),
{
    let links = PlacementLinks::from_order(order);
    let old = packed_ids(prior, start, prior.len() as int);
    assert(old =~= packed_ids(after, start, prior.len() as int));
    packed_ids_push(after, start, prior.len() as int);
    leaf_path_push(links, |_: I| false, first, old, row.id);
}

}

#[cfg(not(verus_keep_ghost))]
pub(crate) trait RecordModel {
    type Id: Copy;
    type Float: FrameFloat;
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait Records: RecordModel {
    #[cfg_attr(verus_keep_ghost, verus_spec(params =>
        requires live(self, node), ensures *params == self.layout_params(node), no_unwind
    ))]
    fn params(&self, node: Self::Id) -> &LayoutParams;

    #[cfg_attr(verus_keep_ghost, verus_spec(data =>
        requires live(self, node), ensures *data == self.layout_record(node), no_unwind
    ))]
    fn record(&self, node: Self::Id) -> &NodeLayoutData;

    #[cfg_attr(verus_keep_ghost, verus_spec(requires live(self, node), no_unwind))]
    fn stack_leaf_count_hint(&self, node: Self::Id) -> u32;

    #[cfg_attr(verus_keep_ghost, verus_spec(data =>
        requires live(old(self), node),
        ensures final(self).order() == old(self).order(),
            forall |id: Self::Id| #[trigger] final(self).layout_params(id) == old(self).layout_params(id),
            final(self).packed_state() == old(self).packed_state(),
            final(self).root_calls() == old(self).root_calls(),
            *data == old(self).layout_record(node), final(self).layout_record(node) == *final(data),
            forall |other: Self::Id| other != node ==>
                #[trigger] final(self).layout_record(other) == old(self).layout_record(other),
        no_unwind
    ))]
    fn edit(&mut self, node: Self::Id) -> &mut NodeLayoutData;

    #[cfg_attr(verus_keep_ghost, verus_spec(child =>
        requires live(self, node),
        ensures child == (self.order().first)(node),
        no_unwind
    ))]
    fn first(&self, node: Self::Id) -> Option<Self::Id>;

    #[cfg_attr(verus_keep_ghost, verus_spec(sibling =>
        requires live(self, node),
        ensures sibling == (self.order().sibling)(node), sibling.is_some() ==> live(self, sibling.unwrap()),
        no_unwind
    ))]
    fn sibling(&self, node: Self::Id) -> Option<Self::Id>;

    // Construct the statically initialized words used by NodeLayoutData::new.
    #[cfg_attr(verus_keep_ghost, verus_spec(data =>
        ensures data.placement == crate::placement::kernel::PlacementWork::Clean, data.prepared_placement == 0,
        no_unwind
    ))]
    fn empty_record() -> NodeLayoutData;
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) trait StartActions: BoundRecords {
    type LeafMemory: FallibleVecMemory + VecMemory;

    #[cfg_attr(verus_keep_ghost, verus_spec(packed =>
        ensures final(self).order() == old(self).order(), *packed == old(self).packed_state(),
            final(self).packed_state() == *final(packed),
            forall |id: Self::Id| #[trigger] final(self).layout_params(id) == old(self).layout_params(id),
            forall|id: Self::Id| #[trigger] final(self).layout_record(id) == old(self).layout_record(id),
        no_unwind
    ))]
    fn packed_stack_leaves(&mut self) -> &mut PackedStackLeaves<Self::Id>;

    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures final(self).order() == old(self).order(), final(self).packed_state() == old(self).packed_state(),
            forall |id: Self::Id| #[trigger] final(self).layout_params(id) == old(self).layout_params(id),
        no_unwind
    ))]
    fn stack_leaf_hint(&mut self) -> Option<u32>;

    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires live(old(self), node),
        ensures final(self).order() == old(self).order(),
        no_unwind
    ))]
    fn warn_both_axes_ratio(&mut self, node: Self::Id);

    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures final(self).order() == old(self).order(),
        no_unwind
    ))]
    fn note_flow(&mut self, has_flow: bool);

    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires live(old(self), node), columns != 0,
        ensures final(self).order() == old(self).order(),
        no_unwind
    ))]
    fn assign_fixed_grid(&mut self, node: Self::Id, columns: u32, axis: Axis, backfill: bool);

    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures final(self).order() == old(self).order(),
        no_unwind
    ))]
    fn prepare_scratch(&mut self) -> &mut Vec<(PrepareFrame<Self::Id>, Self::Id)>;
}

#[cfg(not(verus_keep_ghost))]
impl<T: crate::Kernel + ?Sized> RecordModel for T {
    type Id = T::NodeId;
    type Float = crate::placement_geometry::RustFloat;
}

#[cfg(not(verus_keep_ghost))]
impl<T: crate::Kernel + ?Sized> Records for T {
    #[inline(always)]
    fn params(&self, node: Self::Id) -> &LayoutParams { self.node_layout_params(node) }

    #[inline(always)]
    fn record(&self, node: Self::Id) -> &NodeLayoutData { self.node_layout_data(node) }

    #[inline(always)]
    fn stack_leaf_count_hint(&self, node: Self::Id) -> u32 {
        crate::Kernel::stack_leaf_count_hint(self, node)
    }

    #[inline(always)]
    fn edit(&mut self, node: Self::Id) -> &mut NodeLayoutData { self.node_layout_data_mut(node) }

    #[inline(always)]
    fn first(&self, node: Self::Id) -> Option<Self::Id> { self.first_child(node) }

    #[inline(always)]
    fn sibling(&self, node: Self::Id) -> Option<Self::Id> { self.next_sibling(node) }

    #[inline(always)]
    fn empty_record() -> NodeLayoutData { NodeLayoutData::new() }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(ready =>
    ensures ready == (prepare_frame::pixel_final::<F>(*params, X, width_grid_axis)
                       && prepare_frame::pixel_final::<F>(*params, Y, width_grid_axis)),
        ready ==> ({
            let x = F::word(prepare_frame::pixel_decl::<F>(*params, X).unwrap());
            let y = F::word(prepare_frame::pixel_decl::<F>(*params, Y).unwrap());
            &&& prepare_frame::pixel_slots::<F>(final(data).values, X) == (x, x)
            &&& prepare_frame::pixel_slots::<F>(final(data).values, Y) == (y, y)
            &&& final(data).flags.0 == (old(data).flags.0 & !0xffu32) | 0xaau32
        }),
        *final(data) == (NodeLayoutData { flags: final(data).flags, values: final(data).values, ..*old(data) }),
    no_unwind
))]
pub(crate) fn seed_pixels<F: FrameFloat>(data: &mut NodeLayoutData, params: &LayoutParams, width_grid_axis: Option<Axis>) -> bool {
    prepare_frame::seed_pixels::<F>(params, width_grid_axis, &mut data.flags.0, &mut data.values)
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(same =>
    ensures same == (prepare_frame::pixel_slots::<F>(left.values, X) == prepare_frame::pixel_slots::<F>(right.values, X)
                  && prepare_frame::pixel_slots::<F>(left.values, Y) == prepare_frame::pixel_slots::<F>(right.values, Y)),
    no_unwind
))]
fn identical_fixed_pixels<F: FrameFloat>(left: &NodeLayoutData, right: &NodeLayoutData) -> bool {
    let regular_x = slot_index(crate::declarations::X, Kind::Regular);
    let regular_y = slot_index(crate::declarations::Y, Kind::Regular);
    let final_x = slot_index(crate::declarations::X, Kind::Final);
    let final_y = slot_index(crate::declarations::Y, Kind::Final);
    F::bits(left.values[regular_x]) == F::bits(right.values[regular_x])
        && F::bits(left.values[regular_y]) == F::bits(right.values[regular_y])
        && F::bits(left.values[final_x]) == F::bits(right.values[final_x])
        && F::bits(left.values[final_y]) == F::bits(right.values[final_y])
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures final(record).flags.0 == prepared.flags.0 | NodeFlags::FIXED_LEAF,
        prepare_frame::pixel_slots::<F>(final(record).values, X) == prepare_frame::pixel_slots::<F>(prepared.values, X),
        prepare_frame::pixel_slots::<F>(final(record).values, Y) == prepare_frame::pixel_slots::<F>(prepared.values, Y),
        old(record).placement is Clean && prepared.placement is Clean ==> final(record).placement is Clean,
        prepared.parent_flow@[0] == 0 && prepared.parent_flow@[1] == 0 ==>
            final(record).parent_flow@[0] == 0 && final(record).parent_flow@[1] == 0,
    no_unwind
))]
pub(crate) fn install_fixed<F: FrameFloat>(record: &mut NodeLayoutData, mut prepared: NodeLayoutData) {
    prepared.flags.0 |= NodeFlags::FIXED_LEAF;
    // Compare exact words, including the sign of zero. Other modes can have written parent_flow.
    let [first, second] = record.parent_flow;
    // Identical words need no write.
    if !(record.flags.0 == prepared.flags.0 && first == 0 && second == 0 && identical_fixed_pixels::<F>(record, &prepared)) {
        *record = prepared;
    }
}


#[inline(never)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires live(tree, parent), tree.order().ordered(),
        first.is_some() ==> tree.order().child(parent, first.unwrap()),
    no_unwind
))]
fn plain_fill_share<T: Records + ?Sized>(
    tree: &T, parent: T::Id, first: Option<T::Id>, axis: Axis, inner: Lu, spacing: Lu,
) -> Option<Lu> {
    let _ = parent;
    let mut next = first;
    let mut count = 0u32;
    let mut weight = Factor::ZERO;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant live(tree, parent), tree.order().ordered(),
            next.is_some() ==> tree.order().child(parent, next.unwrap()),
        decreases sizing_pass::remaining(tree.order(), parent, next),
    ))]
    while let Some(child) = next {
        #[cfg(verus_keep_ghost)]
        proof! { tree.order().node_facts(child); }
        next = tree.sibling(child);
        let params = tree.params(child);
        if params.node.disabled { continue; }
        let [start, end] = *params.item.margin.component(axis);
        if params.item.free_placement || params.reframed() || !matches!(*params.rules.size.component(axis), Size::Fill)
            || params.rules.min.component(axis).is_some() || params.rules.max.component(axis).is_some()
            || !start.is_zero() || !end.is_zero() || !(params.item.fill_weight.0 > 0)
            || !params.extensions().sizing_within(crate::specializations::SIZED_CHILD)
        {
            return None;
        }
        count = cycle_rules::add_count(count, 1);
        weight = weight.add(params.item.fill_weight);
    }
    let gaps = T::Float::multiply(spacing, T::Float::max(T::Float::subtract(Lu::count(count), Lu::ONE), Lu::ZERO));
    let share = fill_budget::share(fill_budget::after_gaps(inner, gaps), Lu::ZERO, weight);
    // As its `EvenShare` slot holds it.
    if count > 0 && weight.is_finite() && share.is_finite() { Some(share.as_slot()) } else { None }
}


/// An old child count is only a shape hint. The ordinary preparation walk
/// rewrites any provisional records if a current child or count disagrees.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires frame_live(frame, old(tree).order()),
    ensures final(tree).order() == old(tree).order(),
    no_unwind
))]
fn prepare_fill_leaf_line<T: StartActions + ?Sized>(
    tree: &mut T, frame: PrepareFrame<T::Id>, own: KnownAxis, inner: Lu,
) -> Option<Summary> {
    match own.axis {
        Axis::X => prepare_fill_leaf_line_axis::<T, false>(tree, frame, own, inner),
        Axis::Y => prepare_fill_leaf_line_axis::<T, true>(tree, frame, own, inner),
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(span =>
    requires live(old(tree), parent),
    ensures final(tree).order() == old(tree).order(),
        span.is_some() ==> span.unwrap().0 <= span.unwrap().1,
        final(tree).packed_state().rows@ == old(tree).packed_state().rows@,
        span.is_some() ==> span.unwrap().0 == old(tree).packed_state().rows.len()
            && span.unwrap().1 == span.unwrap().0 + count,
    no_unwind
))]
fn reserve_leaf_rows<T: StartActions + ?Sized>(tree: &mut T, parent: T::Id, count: u32) -> Option<(u32, u32)> {
    if count == 0 || count > 16_777_216 { return None; }
    let params = tree.params(parent);
    if params.layout.origin_flipped.x || params.layout.origin_flipped.y
        || !matches!(params.layout.arrangement, ChildrenLayout::Sequence { arrange: Arrange::Start, lines: None, axis: _, spacing: _ })
    {
        return None;
    }
    let hint = tree.stack_leaf_hint()? as usize;
    let workspace = tree.packed_stack_leaves();
    let rows = &mut workspace.rows;
    let len = rows.len();
    if len > u32::MAX as usize { return None; }
    let start = len as u32;
    let required = count as usize;
    if required == 0 || required as u32 != count { return None; }
    let end = start.checked_add(count)?;
    let target = if len == 0 && hint > required { hint } else { required };
    if !T::LeafMemory::try_reserve(rows, target)
        && !(target > required && T::LeafMemory::try_reserve(rows, required))
    {
        return None;
    }
    let estimated_groups = hint / required;
    if workspace.groups.len() == 0
        && !T::LeafMemory::try_reserve(&mut workspace.groups, if estimated_groups == 0 { 1 } else { estimated_groups })
        && !T::LeafMemory::try_reserve(&mut workspace.groups, 1)
    {
        return None;
    }
    Some((start, end))
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires live(old(tree), node), rows.is_some() ==> rows.unwrap().0 <= rows.unwrap().1,
    ensures final(tree).order() == old(tree).order(),
        final(tree).packed_state().rows@ == old(tree).packed_state().rows@,
        final(tree).packed_state().groups@ == old(tree).packed_state().groups@
            || rows.is_some() && final(tree).packed_state().groups@ == old(tree).packed_state().groups@.push(
                StackLeafGroup { parent: node, span: [rows.unwrap().0, rows.unwrap().1] }),
    no_unwind
))]
fn finish_leaf_rows<T: StartActions + ?Sized>(
    tree: &mut T, node: T::Id, rows: Option<(u32, u32)>, count: u32,
) {
    if let Some((start, end)) = rows {
        if end - start != count || count == 0 { return; }
        let packed = tree.packed_stack_leaves();
        // The reserved run ends at the last row appended by this sizing walk.
        if end as usize != packed.rows.len() { return; }
        let group = StackLeafGroup { parent: node, span: [start, end] };
        if try_append::<_, T::LeafMemory>(&mut packed.groups, group) {
            tree.edit(node).prepared_placement |= NodeLayoutData::PREPARED_FIT_LEAVES;
        }
    }
}

#[inline(never)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires frame_live(frame, old(tree).order()),
    ensures final(tree).order() == old(tree).order(),
    no_unwind
))]
fn prepare_fill_leaf_line_axis<T: StartActions + ?Sized, const VERTICAL: bool>(
    tree: &mut T, mut frame: PrepareFrame<T::Id>, own: KnownAxis, inner: Lu,
) -> Option<Summary> {
    let parent = frame.node;
    let expected = tree.stack_leaf_count_hint(parent);
    // At most 2^24 children, as the prepared fill path takes.
    if expected == 0 || expected > 16_777_216 { return None; }
    let mut count = 0;
    let mut next = frame.next;
    let axis = if VERTICAL { Axis::Y } else { Axis::X };
    let cross = axis.other();
    let gaps = T::Float::multiply(frame.spacing, T::Float::max(T::Float::subtract(Lu::count(expected), Lu::ONE), Lu::ZERO));
    let share = fill_budget::share(fill_budget::after_gaps(inner, gaps), Lu::ZERO, Factor::count(expected));
    let size = share.apportion(Factor::ONE);
    if !T::Float::finite(size) { return None; }
    let mut rows: Option<(u32, u32)> = None;
    let mut record = T::empty_record();
    record.publish_axis(axis, size, size, own.rank.saturating_add(3));
    record.publish_axis(cross, Lu::ZERO, Lu::ZERO, 0);
    let regular = slot_index(cross, Kind::Regular);
    let resolved = slot_index(cross, Kind::Final);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant tree.order() == old(tree).order(), live(tree, frame.node), tree.order().ordered(),
            count <= expected, expected <= 16_777_216, frame.node == parent,
            regular < cycle_rules::N_SLOTS, resolved < cycle_rules::N_SLOTS,
            rows.is_some() ==> rows.unwrap().0 <= rows.unwrap().1,
            rows.is_some() ==> fit_leaf_span(tree, frame.next, next, rows.unwrap().0),
            count == 0 ==> next == frame.next,
            rows.is_some() ==> rows.unwrap().0 + count == tree.packed_state().rows.len(),
            next.is_some() ==> tree.order().child(frame.node, next.unwrap()),
        ensures next.is_none(),
        decreases sizing_pass::remaining(tree.order(), frame.node, next),
    ))]
    while let Some(child) = next {
        #[cfg(verus_keep_ghost)]
        proof! { tree.order().node_facts(child); }
        if count == expected { return None; }
        let params = tree.params(child);
        let [left, right] = *params.item.margin.component(axis);
        let (Size::Fill, Size::Pixels(pixels)) = (*params.rules.size.component(axis), *params.rules.size.component(cross)) else {
            return None;
        };
        let pixels = pixels;
        let unsupported = params.node.disabled | params.item.free_placement | params.reframed() | !params.extensions().sizing_within(crate::specializations::SIZED_CHILD) | params.rules.min.x.is_some()
            | params.rules.min.y.is_some() | params.rules.max.x.is_some() | params.rules.max.y.is_some()
            | !crate::arrangement::lineless(&params.layout.arrangement)
            | !left.is_zero() | !right.is_zero() | !T::Float::finite(pixels) | (params.item.fill_weight.0 != crate::units::PER_ONE);
        if unsupported || tree.first(child).is_some()
        {
            return None;
        }
        let [start, end] = *params.item.margin.component(cross);
        let (cross_start, extent) = if start.is_zero() & end.is_zero() {
            (Lu::ZERO, pixels)
        } else {
            let leading = T::Float::margin(start);
            let margin = T::Float::add(leading, T::Float::margin(end));
            (leading, if T::Float::is_zero(margin) { pixels } else { T::Float::add(pixels, margin) })
        };
        let packed_style = matches!(*params.item.position.component(cross), Pos::Start);
        frame.extent = T::Float::max(frame.extent, extent);
        if crate::declarations::grid_searched(params) { frame.flags |= NodeFlags::GRID_SPANS; }
        let pack = if packed_style && rows.is_some() {
            true
        } else if packed_style && count == 0 {
            rows = reserve_leaf_rows(tree, frame.node, expected);
            rows.is_some()
        } else {
            false
        };
        record.values[regular] = pixels;
        record.values[resolved] = pixels;
        *tree.edit(child) = record;
        if pack {
            #[cfg(verus_keep_ghost)]
            proof! { assert(tree.order().child(frame.node, child)); }
            let Xy { x, y } = record.size();
            let row = PreparedStackLeaf::stack::<T::Float>(child, [x, y], !VERTICAL, [Lu::ZERO, Lu::ZERO], cross_start, frame.spacing);
            #[cfg(verus_keep_ghost)]
            proof! {
                let published = tree.layout_record(child).values;
                assert(published == record.values);
                assert(row.size@[0] == published@[cycle_rules::slot_index(X.index(), Kind::Final) as int]);
                assert(row.size@[1] == published@[cycle_rules::slot_index(Y.index(), Kind::Final) as int]);
            }
            #[cfg(verus_keep_ghost)]
            let prior = save_packed_rows(tree);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(rows.is_some());
                let start = rows.unwrap().0;
                if count == 0 {
                    assert(start == prior@.len());
                    assert(frame.next == Some(child));
                    assert(packed_ids(prior@, start as int, prior@.len() as int) =~= Seq::<T::Id>::empty());
                    reveal(leaf_path);
                }
                assert(fit_leaf_span(tree, frame.next, Some(child), start));
            }
            if !try_append::<_, T::LeafMemory>(&mut tree.packed_stack_leaves().rows, row) { rows = None; }
            #[cfg(verus_keep_ghost)]
            proof! {
                if let Some((start, _)) = rows {
                    append_fit_leaf(tree.order(), frame.next, prior@, start as int, row,
                        tree.packed_state().rows@, (tree.order().sibling)(child));
                }
            }
        } else { rows = None; }
        count += 1;
        next = tree.sibling(child);
    }
    if count != expected { return None; }
    frame.next = None;
    frame.n_placed_children = count;
    frame.n_nodes = count.saturating_add(1);
    frame.flags |= NodeFlags::flex_child(axis);
    frame.known = Some(KnownStack { own, child_space: Some(share.as_slot()) });
    { frame.fit_level = 1; }
    let summary = finish(tree, frame);
    finish_leaf_rows(tree, frame.node, rows, count);
    Some(summary)
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires frame_live(frame, old(tree).order()),
    ensures final(tree).order() == old(tree).order(),
    no_unwind
))]
fn prepare_cross_fill_line<T: StartActions + ?Sized>(
    tree: &mut T, frame: PrepareFrame<T::Id>, cross: Axis, inner: Lu,
) -> Option<Summary> {
    match cross {
        Axis::X => prepare_cross_fill_line_axis::<T, false>(tree, frame, inner),
        Axis::Y => prepare_cross_fill_line_axis::<T, true>(tree, frame, inner),
    }
}

/// A fixed cross extent lets preparation size the leaves and fold their main
/// extents together. The ordinary walk rewrites any rejected prefix.
#[inline(never)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires frame_live(frame, old(tree).order()),
    ensures final(tree).order() == old(tree).order(),
    no_unwind
))]
fn prepare_cross_fill_line_axis<T: StartActions + ?Sized, const VERTICAL: bool>(
    tree: &mut T, mut frame: PrepareFrame<T::Id>, inner: Lu,
) -> Option<Summary> {
    if !T::Float::finite(inner) { return None; }
    #[cfg(verus_keep_ghost)]
    let parent = frame.node;
    let mut count = 0u32;
    let mut next = frame.next;
    let cross = if VERTICAL { Axis::Y } else { Axis::X };
    let main = cross.other();
    let expected = tree.stack_leaf_count_hint(frame.node);
    let mut rows: Option<(u32, u32)> = None;
    let mut record = T::empty_record();
    record.publish_axis(cross, inner, inner, 2);
    record.publish_axis(main, Lu::ZERO, Lu::ZERO, 0);
    let cross_regular = slot_index(cross, Kind::Regular);
    let cross_resolved = slot_index(cross, Kind::Final);
    let main_regular = slot_index(main, Kind::Regular);
    let main_resolved = slot_index(main, Kind::Final);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant tree.order() == old(tree).order(), live(tree, frame.node), tree.order().ordered(),
            frame.node == parent, cross_regular < cycle_rules::N_SLOTS, cross_resolved < cycle_rules::N_SLOTS,
            main_regular < cycle_rules::N_SLOTS, main_resolved < cycle_rules::N_SLOTS,
            rows.is_some() ==> rows.unwrap().0 <= rows.unwrap().1,
            rows.is_some() ==> fit_leaf_span(tree, frame.next, next, rows.unwrap().0),
            count == 0 ==> next == frame.next,
            rows.is_some() ==> rows.unwrap().0 + count == tree.packed_state().rows.len(),
            next.is_some() ==> tree.order().child(frame.node, next.unwrap()),
        ensures next.is_none(),
        decreases sizing_pass::remaining(tree.order(), frame.node, next),
    ))]
    while let Some(child) = next {
        #[cfg(verus_keep_ghost)]
        proof! { tree.order().node_facts(child); }
        next = tree.sibling(child);
        #[cfg(verus_keep_ghost)]
        proof! { assert(next == (tree.order().sibling)(child)); }
        let params = tree.params(child);
        let (Size::Fill, Size::Pixels(pixels)) = (*params.rules.size.component(cross), *params.rules.size.component(main)) else {
            return None;
        };
        let pixels = pixels;
        let unsupported = params.node.disabled | params.item.free_placement | params.reframed() | !params.extensions().sizing_within(crate::specializations::SIZED_CHILD) | params.rules.min.x.is_some()
            | params.rules.min.y.is_some() | params.rules.max.x.is_some() | params.rules.max.y.is_some()
            | !crate::arrangement::lineless(&params.layout.arrangement)
            | !T::Float::finite(pixels);
        if unsupported || tree.first(child).is_some() { return None; }

        let [start, end] = *params.item.margin.component(cross);
        let (cross_start, width) = if start.is_zero() & end.is_zero() {
            (Lu::ZERO, inner)
        } else {
            let leading = T::Float::margin(start);
            let available = sizing_finish::inside_margins::<T::Float>(inner, [leading, T::Float::margin(end)]);
            if !T::Float::finite(available) { return None; }
            (leading, available)
        };

        let [start, end] = *params.item.margin.component(main);
        let (main_margins, extent) = if start.is_zero() & end.is_zero() {
            ([Lu::ZERO, Lu::ZERO], pixels)
        } else {
            let margins = [T::Float::margin(start), T::Float::margin(end)];
            let margin = T::Float::add(margins[0], margins[1]);
            (margins, if T::Float::is_zero(margin) { pixels } else { T::Float::add(pixels, margin) })
        };
        let packed_style = matches!(*params.item.position.component(cross), Pos::Start) && count < expected;

        frame.extent = T::Float::add(frame.extent, extent);
        if crate::declarations::grid_searched(params) { frame.flags |= NodeFlags::GRID_SPANS; }
        let pack = if packed_style && rows.is_some() {
            true
        } else if packed_style && count == 0 {
            rows = reserve_leaf_rows(tree, frame.node, expected);
            rows.is_some()
        } else {
            false
        };
        record.values[cross_regular] = width;
        record.values[cross_resolved] = width;
        record.values[main_regular] = pixels;
        record.values[main_resolved] = pixels;
        *tree.edit(child) = record;
        if pack {
            #[cfg(verus_keep_ghost)]
            proof! { assert(tree.order().child(frame.node, child)); }
            let Xy { x, y } = record.size();
            let row = PreparedStackLeaf::stack::<T::Float>(child, [x, y], VERTICAL, main_margins, cross_start, frame.spacing);
            #[cfg(verus_keep_ghost)]
            proof! {
                let published = tree.layout_record(child).values;
                assert(published == record.values);
                assert(row.size@[0] == published@[cycle_rules::slot_index(X.index(), Kind::Final) as int]);
                assert(row.size@[1] == published@[cycle_rules::slot_index(Y.index(), Kind::Final) as int]);
            }
            #[cfg(verus_keep_ghost)]
            let prior = save_packed_rows(tree);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(rows.is_some());
                let start = rows.unwrap().0;
                if count == 0 {
                    assert(start == prior@.len());
                    assert(frame.next == Some(child));
                    assert(packed_ids(prior@, start as int, prior@.len() as int) =~= Seq::<T::Id>::empty());
                    reveal(leaf_path);
                }
                assert(fit_leaf_span(tree, frame.next, Some(child), start));
            }
            if !try_append::<_, T::LeafMemory>(&mut tree.packed_stack_leaves().rows, row) { rows = None; }
            #[cfg(verus_keep_ghost)]
            proof! {
                if let Some((start, _)) = rows {
                    append_fit_leaf(tree.order(), frame.next, prior@, start as int, row,
                        tree.packed_state().rows@, next);
                }
            }
        } else { rows = None; }
        count = cycle_rules::add_count(count, 1);
    }
    if count == 0 { return None; }
    frame.next = None;
    frame.n_placed_children = count;
    frame.n_nodes = count.saturating_add(1);
    frame.flags |= NodeFlags::flex_child(cross);
    { frame.fit_level = 1; }
    let summary = finish(tree, frame);
    finish_leaf_rows(tree, frame.node, rows, count);
    Some(summary)
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
fn inherited_axis<F: FrameFloat, I>(frame: &PrepareFrame<I>, params: &LayoutParams) -> Option<KnownAxis> {
    let known = frame.known?;
    let inner = known.child_space?;
    let axis = known.own.axis;
    if params.node.disabled || params.item.free_placement || params.reframed() || !matches!(*params.rules.size.component(axis), Size::Fill)
        || params.rules.min.component(axis).is_some() || params.rules.max.component(axis).is_some()
        || !params.extensions().sizing_within(crate::specializations::SIZED_CHILD)
        || frame.stack_axis.is_none() && *params.item.grid_span.component(axis) > 1
    {
        return None;
    }
    let (size, increment) = if matches!(frame.stack_axis, Some(main) if main.index() == axis.index()) {
        (inner.as_share().apportion(params.item.fill_weight), 3)
    } else {
        let [start, end] = *params.item.margin.component(axis);
        (sizing_finish::inside_margins::<F>(inner, [F::margin(start), F::margin(end)]), 2)
    };
    if !F::finite(size) { return None; }
    Some(KnownAxis { axis, size, rank: known.own.rank.saturating_add(increment) })
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(state =>
    requires live(old(tree), node), old(tree).order().ordered(),
    ensures final(tree).order() == old(tree).order(),
        match state {
            State::Children(frame) => frame.node == node && frame_live(frame, final(tree).order()),
            State::Done(_) => true,
        },
    no_unwind
))]
pub(crate) fn begin<T: StartActions + ?Sized>(
    tree: &mut T, node: T::Id, inherited: Option<KnownAxis>,
) -> State<PrepareFrame<T::Id>, Summary> {
    let params = tree.params(node);
    if params.node.disabled {
        let record = tree.edit(node);
        *record = T::empty_record();
        return State::Done(Summary { nodes: 0, needs_solve: false });
    }
    let children_layout = params.layout.arrangement;
    // A node that keeps its children off its corners (`GEOMETRY.md` §4)
    // insets them by its outline, not its padding: none of the shortcuts
    // that read its padding apply.
    let contained = params.layout.containment.avoids_corners() || params.layout.contour_spacing;
    if !contained {
        if let Some(summary) = fill_stack::try_prepare(tree, node) {
            return State::Done(summary);
        }
        if let Some(summary) = ratio_stack::try_prepare(tree, node) {
            return State::Done(summary);
        }
    }
    let params = tree.params(node);
    let (stack_axis, spacing) = match children_layout {
        ChildrenLayout::Sequence { axis, spacing, lines: None, arrange: _ } => (Some(axis), (spacing)),
        _ => (None, Lu::ZERO),
    };
    let pixel_fit_axis = if contained { None } else { prepare_frame::pixel_fit(params, stack_axis) };
    let fixed_cross = match if contained { None } else { prepare_frame::stack_cross_pixels::<T::Float>(params, children_layout) } {
        Some((axis, size)) => {
            let [start, end] = *tree.params(node).rules.padding.component(axis);
            Some((axis, T::Float::max(T::Float::subtract(size, T::Float::add(start, end)), Lu::ZERO)))
        }
        None => None,
    };
    if matches!(params.rules.size, Xy { x: Size::AspectRatio(_), y: Size::AspectRatio(_) }) {
        tree.warn_both_axes_ratio(node);
    }
    if children_layout.wraps() {
        tree.note_flow(true);
        if contained {
        } else if let Some(nodes) = wrap_ready::try_leaf_wrap(tree, node) {
            return State::Done(Summary { nodes, needs_solve: true });
        }
    }
    let next = tree.first(node);
    #[cfg(verus_keep_ghost)]
    let order = save_order(tree);
    #[cfg(verus_keep_ghost)]
    proof! { order@.node_facts(node); }
    let mut known = None;
    if let (Some(fit), Some(main)) = (pixel_fit_axis, stack_axis) {
        let axis = fit.other();
        let params = tree.params(node);
        let prepared = match inherited {
            Some(value) if value.axis.index() == axis.index() => Some(value),
            _ => match *params.rules.size.component(axis) {
                Size::Pixels(size) if T::Float::finite(size) && params.rules.min.component(axis).is_none()
                    && params.rules.max.component(axis).is_none() && !params.flexes_on(axis)
                    => Some(KnownAxis { axis, size: (size), rank: 0 }),
                _ => None,
            },
        };
        if let Some(prepared) = prepared {
            let inner = sizing_finish::inner::<T::Float>(prepared.size, sizing_finish::padding(tree.params(node), prepared.axis));
            let children = if prepared.axis.index() == main.index() {
                if matches!(next, Some(child) if tree.first(child).is_none()) {
                    let frame = PrepareFrame {
                        node, next,
                        stack_axis, spacing, pixel_fit_axis, extent: Lu::ZERO, fixed_cross, known: None,
                        fit_level: 0,
                        #[cfg(verus_keep_ghost)] order,
                        n_placed_children: 0, n_nodes: 1, flags: 0,
                    };
                    if let Some(summary) = prepare_fill_leaf_line(tree, frame, prepared, inner) {
                        return State::Done(summary);
                    }
                    None
                } else {
                    plain_fill_share(tree, node, next, main, inner, spacing)
                }
            } else {
                if let (Some((cross, available)), Some(_)) = (fixed_cross, next) {
                    let frame = PrepareFrame {
                        node, next,
                        stack_axis, spacing, pixel_fit_axis, extent: Lu::ZERO, fixed_cross, known: None,
                        fit_level: 0,
                        #[cfg(verus_keep_ghost)] order,
                        n_placed_children: 0, n_nodes: 1, flags: 0,
                    };
                    if let Some(summary) = prepare_cross_fill_line(tree, frame, cross, available) {
                        return State::Done(summary);
                    }
                }
                Some(inner)
            };
            known = Some(KnownStack { own: prepared, child_space: children });
        }
    }
    if known.is_none() && !contained {
        if let (Some(own), Some(main)) = (inherited, stack_axis) {
            let child_space = if own.axis.index() != main.index() {
                Some(sizing_finish::inner::<T::Float>(own.size, sizing_finish::padding(tree.params(node), own.axis)))
            } else {
                None
            };
            known = Some(KnownStack { own, child_space });
        }
    }
    State::Children(PrepareFrame {
        node, next,
        #[cfg(verus_keep_ghost)] order,
        stack_axis, spacing, pixel_fit_axis, extent: Lu::ZERO, fixed_cross, known,
        fit_level: 0,
        n_placed_children: 0, n_nodes: 1, flags: 0,
    })
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(ready =>
    requires live(old(tree), child),
    ensures final(tree).order() == old(tree).order(),
    no_unwind
))]
pub(crate) fn leaf<T: Records + ?Sized>(
    tree: &mut T, child: T::Id, fixed_cross: Option<(Axis, Lu)>,
) -> bool {
    let params = tree.params(child);
    let mut data = T::empty_record();
    if seed_pixels::<T::Float>(&mut data, params, None) {
        install_fixed::<T::Float>(tree.edit(child), data);
        return true;
    }
    let ready = match fixed_cross {
        Some((axis, inner)) => data.seed_stack_leaf::<T::Float>(params, axis, inner),
        None => false,
    };
    *tree.edit(child) = data;
    ready
}

#[inline]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires live(old(tree), child),
    ensures final(tree).order() == old(tree).order(),
        final(frame).node == old(frame).node, final(frame).next == old(frame).next, final(frame).order@ == old(frame).order@,
    no_unwind
))]
pub(crate) fn direct_child<T: Records + ?Sized>(
    tree: &mut T, frame: &mut PrepareFrame<T::Id>, child: T::Id,
) -> bool {
    let no_parent_specialty = frame.pixel_fit_axis.is_none();
    let params = tree.params(child);
    // Fixed leaves in a full solve need no child frame or flex flags.
    if no_parent_specialty
        && matches!(params.rules.size, Xy { x: Size::Pixels(_), y: Size::Pixels(_) })
        && !params.node.disabled && crate::arrangement::lineless(&params.layout.arrangement)
        && tree.first(child).is_none()
    {
        let mut record = T::empty_record();
        if seed_pixels::<T::Float>(&mut record, params, None) {
            if !params.item.free_placement {
                frame.n_placed_children = cycle_rules::add_count(frame.n_placed_children, 1);
                if crate::declarations::grid_searched(params) { frame.flags |= NodeFlags::GRID_SPANS; }
            }
            frame.n_nodes = cycle_rules::add_count(frame.n_nodes, 1);
            install_fixed::<T::Float>(tree.edit(child), record);
            return true;
        }
    }
    if !params.node.disabled
        && crate::arrangement::lineless(&params.layout.arrangement)
        && tree.first(child).is_none()
        && !matches!(params.rules.size, Xy { x: Size::AspectRatio(_), y: Size::AspectRatio(_) })
    {
        if let Some((cross, inner)) = frame.fixed_cross {
            let mut data = T::empty_record();
            if let Some((size, independent)) = data.seed_ready_stack_leaf::<T::Float>(params, cross, inner) {
                frame.n_nodes = cycle_rules::add_count(frame.n_nodes, 1);
                if !params.item.free_placement {
                    frame.n_placed_children = cycle_rules::add_count(frame.n_placed_children, 1);
                    frame.flags |= NodeFlags::flex_child(cross);
                    if crate::declarations::grid_searched(params) { frame.flags |= NodeFlags::GRID_SPANS; }
                    if let Some(axis) = frame.pixel_fit_axis {
                        if !independent || axis.index() == cross.index() {
                            frame.pixel_fit_axis = None;
                        } else {
                            let [start, end] = *params.item.margin.component(axis);
                            let margin = T::Float::margin(start).add(T::Float::margin(end));
                            let extent = if margin.0 == 0 { size } else { size.add(margin) };
                            frame.extent = match frame.stack_axis {
                                Some(main) if main.index() == axis.index() => frame.extent.add(extent),
                                _ => T::Float::max(frame.extent, extent),
                            };
                            if frame.fit_level == 0 { frame.fit_level = 1; }
                        }
                    }
                }
                *tree.edit(child) = data;
                return true;
            }
        }
        let ready = leaf(tree, child, frame.fixed_cross);
        frame.include_child::<T::Float>(tree.params(child), 1, !ready, None);
        return true;
    }
    false
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires live(old(tree), frame.node), old(tree).order().ordered(),
    ensures final(tree).order() == old(tree).order(),
    no_unwind
))]
pub(crate) fn finish<T: Records + ?Sized>(tree: &mut T, frame: PrepareFrame<T::Id>) -> Summary {
    let node = frame.node;
    let params = tree.params(node);
    let mut data = T::empty_record();
    let children_layout = params.layout.arrangement;
    let (flags, count, width_grid_axis) = frame.mode_flags(children_layout);
    data.n_placed_children = count;
    data.flags.0 = flags;
    let mut both_axes_fixed = seed_pixels::<T::Float>(&mut data, params, width_grid_axis);
    // A previewed width grid still needs its normal Final to assign cells.
    if let Some(KnownStack { own, child_space }) = if width_grid_axis.is_some() { None } else { frame.known } {
        data.publish_axis(own.axis, own.size, own.size, own.rank);
        both_axes_fixed = data.flags.check_state(own.axis.other(), Kind::Final) == cycle_rules::SOLVED;
        if matches!(frame.stack_axis, Some(main) if main.index() == own.axis.index()) {
            if let Some(share) = child_space {
                let index = slot_index(own.axis, Kind::EvenShare);
                data.publish_slot(index, share);
                // (dependency levels are no longer stored)
            }
        }
    }
    if let Some(axis) = frame.pixel_fit_axis {
        let [padding_start, padding_end] = *tree.params(node).rules.padding.component(axis);
        prepare_frame::publish_fit::<T::Float>(axis, frame.extent, params.measure.image, frame.stack_axis, frame.spacing,
            frame.n_placed_children, T::Float::add(padding_start, padding_end), &mut data.flags.0, &mut data.values);
        let regular = slot_index(axis, Kind::Regular);
        let size = data.values[regular];
        if params.rules.min.component(axis).is_none() && params.rules.max.component(axis).is_none()
            && data.flags.0 & NodeFlags::flex_child(axis) == 0 && T::Float::finite(size)
        {
            let rank = 0u16;
            data.publish_axis(axis, size, size, rank);
            both_axes_fixed = data.flags.check_state(axis.other(), Kind::Final) == cycle_rules::SOLVED;
        }
    }
    if children_layout.wraps() {
        wrap_ready::try_prepare(tree, node, &mut data);
    }
    *tree.edit(node) = data;
    let needs_solve = !both_axes_fixed
        || data.flags.0 & (NodeFlags::DESCENDANTS_NEED_SOLVE | NodeFlags::WRAP_CONTAINER) != 0;
    Summary { nodes: frame.n_nodes, needs_solve }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
struct Engine<T: StartActions + ?Sized> {
    adapter: PhantomData<T>,
}

#[cfg(verus_keep_ghost)]
verus! {
impl<T: StartActions + ?Sized> prepare_walk::Model
    for Engine<T>
{
    type Child = T::Id;
    type Frame = PrepareFrame<T::Id>;
    type Summary = Summary;
    type Context = T;
    type Topology = Order<T::Id>;

    closed spec fn remaining(frame: Self::Frame) -> nat { remaining(frame) }
    closed spec fn topology(&self, tree: &T) -> Self::Topology { tree.order() }
    closed spec fn valid(&self, _tree: &T) -> bool { true }

    closed spec fn coherent(&self, _tree: &T, _active: Option<Self::Frame>,
        _suspended: Seq<(Self::Frame, Self::Child)>) -> bool { true }

    closed spec fn admissible(tree: &T) -> (spec_fn(Self::Frame) -> bool, spec_fn(Self::Child) -> bool) {
        let order = tree.order();
        (|frame| frame_live(frame, order), order.live)
    }
}

fn snapshot_frame<I>(frame: &PrepareFrame<I>) -> (saved: Ghost<PrepareFrame<I>>)
    ensures saved@ == *frame,
    no_unwind
{ Ghost(*frame) }

proof fn transferred_progress<I>(order: Order<I>, before: PrepareFrame<I>, after: PrepareFrame<I>, child: I, branch: PrepareFrame<I>)
    requires frame_live(before, order), frame_live(after, order), frame_live(branch, order),
        before.next == Some(child), after.node == before.node, after.next == (order.sibling)(child), branch.node == child,
    ensures remaining(after) + remaining(branch) + 2 < remaining(before),
{
    order.node_facts(child);
    let bounds = order.interval;
    let start = bounds(child).0;
    let end = bounds(child).1;
    let parent_end = bounds(before.node).1;
    let resume = match after.next { Some(next) => bounds(next).0, None => parent_end };
    let first = match branch.next { Some(next) => bounds(next).0, None => end };
    prepare_walk::suffix_and_descendant_budget(start, end, parent_end, resume, first);
}
}

#[cfg(not(verus_keep_ghost))]
impl<T: StartActions + ?Sized> prepare_walk::Model
    for Engine<T>
{
    type Child = T::Id;
    type Frame = PrepareFrame<T::Id>;
    type Summary = Summary;
    type Context = T;
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires frame_live(*old(frame), old(tree).order()), live(old(tree), child),
    ensures final(tree).order() == old(tree).order(), frame_live(*final(frame), final(tree).order()),
        final(frame).node == old(frame).node, final(frame).next == old(frame).next,
    no_unwind
))]
fn include_ready_pair<T: StartActions + ?Sized>(tree: &mut T, frame: &mut PrepareFrame<T::Id>, child: T::Id) -> bool {
    let Some((axis, size)) = prepare_pair::ready(tree, child) else { return false; };
    let fit_child = match frame.pixel_fit_axis {
        Some(fit) if fit.index() == axis.index() => Some((size, 1)),
        _ => None,
    };
    frame.include_child::<T::Float>(tree.params(child), 3, false, fit_child);
    true
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<T: StartActions + ?Sized> prepare_walk::Driver
    for Engine<T>
{
    #[inline(always)]
    fn advance(&mut self, tree: &mut T, frame: &mut Self::Frame,
        #[cfg(verus_keep_ghost)] suspended: Ghost<Seq<(Self::Frame, Self::Child)>>) -> ChildStep<Self::Child, Self::Frame> {
        let Some(child) = frame.next else { return ChildStep::End; };
        #[cfg(verus_keep_ghost)]
        let before = snapshot_frame(frame);
        frame.next = tree.sibling(child);
        #[cfg(verus_keep_ghost)]
        proof! {
            let order = tree.order();
            order.node_facts(child);
            assert(frame_live(*frame, order));
            assert(remaining(*frame) < remaining(before@));
        }
        let tried_pair = match frame.pixel_fit_axis {
            Some(axis) => matches!(*tree.params(child).rules.size.component(axis), Size::FitContent),
            None => false,
        };
        if tried_pair && include_ready_pair(tree, frame, child) { return ChildStep::Prepared; }
        if direct_child(tree, frame, child) { return ChildStep::Prepared; }
        if !tried_pair && include_ready_pair(tree, frame, child) { return ChildStep::Prepared; }
        let inherited = inherited_axis::<T::Float, _>(frame, tree.params(child));
        let subtree = begin(tree, child, inherited);
        match subtree {
            State::Done(summary) => {
                self.include(tree, frame, child, summary, #[cfg(verus_keep_ghost)] suspended);
                ChildStep::Prepared
            }
            State::Children(branch) => {
                #[cfg(verus_keep_ghost)]
                proof! { transferred_progress(tree.order(), before@, *frame, child, branch); }
                ChildStep::Descend(child, branch)
            }
        }
    }

    #[inline(always)]
    fn include(&mut self, tree: &mut T, parent: &mut Self::Frame, child: Self::Child, summary: Self::Summary,
        #[cfg(verus_keep_ghost)] suspended: Ghost<Seq<(Self::Frame, Self::Child)>>) {
        let params = tree.params(child);
        let mut fit_child = None;
        if let Some(axis) = parent.pixel_fit_axis {
            if matches!(*params.rules.size.component(axis), Size::FitContent) && !params.node.disabled && !params.item.free_placement {
                let data = tree.record(child);
                if data.flags.check_state(axis, Kind::Regular) == cycle_rules::SOLVED {
                    let index = slot_index(axis, Kind::Regular);
                    fit_child = Some((data.values[index], 0u16));
                }
            }
        }
        parent.include_child::<T::Float>(params, summary.nodes, summary.needs_solve, fit_child);
    }

    #[inline]
    fn finish(&mut self, tree: &mut T, frame: Self::Frame,
        #[cfg(verus_keep_ghost)] suspended: Ghost<Seq<(Self::Frame, Self::Child)>>) -> Self::Summary {
        let children_layout = tree.params(frame.node).layout.arrangement;
        let mut summary = finish(tree, frame);
        if let ChildrenLayout::Grid { columns: MainAxisCellSize::Count(columns), main_axis, backfill, spacing_x: _, spacing_y: _, lanes: _ } = children_layout {
            tree.assign_fixed_grid(frame.node, if columns == 0 { 1 } else { columns }, main_axis, backfill);
        } else if let ChildrenLayout::Grid { columns: MainAxisCellSize::Tracks(tracks), main_axis, backfill, spacing_x: _, spacing_y: _, lanes: _ } = children_layout {
            // A template's tracks are known before sizing, as a count is.
            let count = if (tracks.len as usize) < MAX_GRID_TRACKS { tracks.len as u32 } else { MAX_GRID_TRACKS as u32 };
            tree.assign_fixed_grid(frame.node, if count == 0 { 1 } else { count }, main_axis, backfill);
        } else if let ChildrenLayout::Grid { columns: MainAxisCellSize::Subgrid, main_axis, backfill, spacing_x: _, spacing_y: _, lanes: _ } = children_layout {
            // A subgrid's columns are the parent tracks it spans.
            let span = *tree.params(frame.node).item.grid_span.component(main_axis) as u32;
            let count = if span == 0 { 1 } else if span > MAX_GRID_TRACKS as u32 { MAX_GRID_TRACKS as u32 } else { span };
            tree.assign_fixed_grid(frame.node, count, main_axis, backfill);
        }
        if frame.flags & NodeFlags::DESCENDANTS_NEED_SOLVE != 0
            && frame.flags & (NodeFlags::FLEX_CHILD_X | NodeFlags::FLEX_CHILD_Y) == 0
            && frame.n_placed_children <= 4
            && crate::arrangement::stack(&children_layout).is_some()
            && sizing_fill::ready_bounded_children(tree, frame.node)
        {
            let data = tree.edit(frame.node);
            data.flags.0 &= !NodeFlags::DESCENDANTS_NEED_SOLVE;
            summary.needs_solve = data.flags.check_state(crate::declarations::X, Kind::Final) != cycle_rules::SOLVED
                || data.flags.check_state(crate::declarations::Y, Kind::Final) != cycle_rules::SOLVED;
        }
        summary
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires match start {
        State::Children(frame) => frame_live(frame, old(tree).order()),
        State::Done(_) => true,
    },
    ensures final(tree).order() == old(tree).order(),
    no_unwind
))]
pub(crate) fn finish_tree<T: StartActions + ?Sized, M: VecMemory>(
    tree: &mut T, start: State<PrepareFrame<T::Id>, Summary>,
    spill: Vec<(PrepareFrame<T::Id>, T::Id)>,
) -> (Summary, Vec<(PrepareFrame<T::Id>, T::Id)>) {
    let mut parents = work_stack::work_stack::<_, 8, M>(spill);
    let mut engine = Engine::<T> { adapter: PhantomData };
    let result = prepare_walk::run::<_, 8, M>(&mut engine, tree, start, &mut parents);
    (result, parents.into_spill())
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires live(old(tree), node), old(tree).order().ordered(),
    ensures final(tree).order() == old(tree).order(),
    no_unwind
))]
pub(crate) fn prepare<T: StartActions + ?Sized, M: VecMemory>(
    tree: &mut T, node: T::Id,
) -> (u32, bool) {
    let start = begin(tree, node, None);
    let spill = M::take(tree.prepare_scratch());
    let (summary, spill) = finish_tree::<T, M>(tree, start, spill);
    *tree.prepare_scratch() = spill;
    (summary.nodes, summary.needs_solve)
}
