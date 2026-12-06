#[allow(unused_imports)]
use crate::units::Lu;
#[allow(unused_imports)]
use alloc::vec::Vec;
#[path = "grid_search.rs"]
mod grid_search;
#[cfg(test)]
use grid_search::find_grid_cell;
#[path = "grid_words.rs"]
mod grid_words;
#[path = "grid_sparse.rs"]
mod grid_sparse;
#[path = "grid_state.rs"]
pub(crate) mod grid_state;
#[path = "fill_collection.rs"]
mod fill_collection;
#[path = "fill_compaction.rs"]
pub(crate) mod fill_compaction;
#[path = "sizing_stack.rs"]
mod sizing_stack;
#[path = "sizing_child.rs"]
mod sizing_child;
#[path = "sizing_requests.rs"]
pub(crate) mod sizing_requests;
#[path = "capture_graph.rs"]
pub(crate) mod capture_graph;
#[path = "ordered_plan.rs"]
pub(crate) mod ordered_plan;
#[path = "capture_store.rs"]
pub(crate) mod capture_store;
#[path = "sizing_finish.rs"]
pub(crate) mod sizing_finish;
#[path = "sizing_fill.rs"]
pub(crate) mod sizing_fill;
#[path = "prepare_walk.rs"]
pub(crate) mod prepare_walk;
use crate::length::{Fl, fl};
use crate::*;
use crate::flow::wrap_metrics;
use crate::prepare_nodes;
use crate::vec_memory::{RustVec, VecMemory};
#[path = "wrap_schedule.rs"]
mod wrap_schedule;
use crate::Axis::Y;
use crate::placement_geometry::RustFloat;
use crate::arrangement::{self, Phase};
use sizing_finish::phase::{self, OpenSlot};

pub(crate) type SizingTask<I> = sizing_stack::Task<sizing_requests::Request<I>, OpenSlot<I>>;

#[path = "dependency_rules.rs"]
pub(crate) mod dependency_rules;
use dependency_rules::Form;
#[path = "cycle_rules.rs"]
pub(crate) mod cycle_rules;
pub(crate) use cycle_rules::{Kind, N_SLOTS, SOLVED, UNSOLVED};
#[cfg(test)]
use cycle_rules::Entry;
pub(crate) const DECLARED_SIZES: [Kind; 3] = cycle_rules::declaration_order(Kind::Regular, Kind::Min, Kind::Max);

pub(crate) use crate::node_flags::NodeFlags;
pub(crate) use crate::node_flags::slot_index;
pub use crate::node_data::NodeLayoutData;
use crate::node_data::EMPTY_VALUES;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Slot<I> {
    pub node: I,
    pub axis: Axis,
    pub kind: Kind,
}

impl NodeLayoutData {
    #[cfg(test)]
    #[inline]
    fn reset_fixed_leaf(&mut self, prepared: Self) {
        prepare_nodes::install_fixed::<RustFloat>(self, prepared);
    }

    #[cfg(test)]
    fn wrap_line_metric(&self, kind: wrap_metrics::Metric) -> Lu {
        Lu::from_bits(wrap_metrics::read_metric(&self.parent_flow, kind))
    }

}

impl Default for NodeLayoutData {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Solve + ?Sized> prepare_nodes::StartActions for T {
    type LeafMemory = RustVec;

    #[inline(always)]
    fn packed_stack_leaves(&mut self) -> &mut crate::packed_stack_leaf::PackedStackLeaves<Self::Id> {
        &mut self.layout_data().packed_stack_leaves
    }

    #[inline(always)]
    fn stack_leaf_hint(&mut self) -> Option<u32> {
        let first = self.first_stack_population_hint();
        let data = self.layout_data();
        let hint = data.n_nodes_solved.max(first);
        data.pixel_scale.is_none().then_some(hint)
    }

    #[inline(always)]
    fn warn_both_axes_ratio(&mut self, node: Self::Id) {
        self.warn(LayoutWarning::AspectRatioOnBothAxes { node });
    }

    #[inline(always)]
    fn note_flow(&mut self, has_flow: bool) { self.layout_data().has_flow |= has_flow; }

    fn assign_fixed_grid(&mut self, node: Self::Id, columns: u32, axis: Axis, backfill: bool) {
        self.assign_grid_cells(node, columns as usize, Lu::count_wide(columns as u128), axis, backfill);
    }

    #[inline(always)]
    fn prepare_scratch(&mut self) -> &mut Vec<(crate::prepare_frame::PrepareFrame<Self::Id>, Self::Id)> {
        &mut self.layout_data().prepare_stack
    }
}

impl<T: Solve + ?Sized> sizing_pass::Access for T {
    #[inline(always)]
    fn root_id(&self) -> Self::Id { self.root() }

    #[inline(always)]
    fn sizing_window(&mut self) -> &mut Xy<Lu> { &mut self.layout_data().window_size }

    #[inline(always)]
    fn sizing_flags(&mut self) -> (&mut bool, &mut bool) {
        let data = self.layout_data();
        (&mut data.has_cycle, &mut data.has_flow)
    }

    #[inline(always)]
    fn prepared_nodes(&mut self) -> &mut u32 { &mut self.layout_data().n_nodes_solved }

    #[inline(always)]
    fn slot(&mut self, node: Self::Id, axis: Axis, kind: Kind) { self.solve_slot(node, axis, kind); }

    #[inline(always)]
    fn fill_children(&mut self, node: Self::Id) -> bool { self.solve_fill_items(node) }

    #[inline(always)]
    fn parent_id(&self, node: Self::Id) -> Option<Self::Id> { self.parent(node) }

    #[inline(always)]
    fn same_id(&self, left: Self::Id, right: Self::Id) -> bool { left == right }
}

impl<T: Solve + ?Sized> sizing_fill::Access for T {
    #[inline(always)]
    fn declaration(&self, node: Self::Id, axis: Axis, kind: Kind) -> Option<Size> {
        self.read_size(node, axis, kind)
    }

    #[inline(always)]
    fn bounded_share(&mut self, axis: Axis, budget: Lu, first: Option<Self::Id>) -> crate::units::Factor {
        self.distribute_fill(axis, budget, first, None)
    }
}

pub(crate) use fill_compaction::FillChild;
#[cfg(test)]
use fill_compaction::resolve_fill_share;

#[cfg(test)]
#[inline(always)]
fn clamp(size: Lu, min: Option<Lu>, max: Option<Lu>) -> Lu {
    sizing_finish::clamp::<crate::placement_geometry::RustFloat>(size, min, max)
}

#[inline(always)]
fn inner(size: Lu, padding: Lu) -> Lu {
    sizing_finish::inner::<RustFloat>(size, padding)
}

/// Where a chain's fold stands (`Solve::chained_lane_along`): the lanes of
/// `grid` once its in-flow children before `before` are placed.
#[derive(Clone)]
pub(crate) struct LaneMemo<I> {
    grid: I,
    before: I,
    lanes: crate::lanes::Lanes<Fl<RustFloat>>,
}

impl<I> core::fmt::Debug for LaneMemo<I> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("LaneMemo").finish_non_exhaustive()
    }
}

pub(crate) trait Solve: Kernel {

    #[inline(always)]
    fn read_size(&self, i: Self::NodeId, axis: Axis, kind: Kind) -> Option<Size> {
        sizing_requests::read_declaration(self, sizing_requests::target(i, axis == Y, kind))
    }

    #[inline(always)]
    fn any_size_is_fill(&self, i: Self::NodeId, axis: Axis) -> bool {
        sizing_child::any_fill(self, i, axis == Y)
    }

    #[inline(always)]
    fn text_wraps(&self, i: Self::NodeId, axis: Axis) -> bool {
        self.node_layout_params(i).text_wraps_on(axis)
    }

    #[inline(always)]
    fn stack_axis(&self, i: Self::NodeId) -> Option<Axis> {
        arrangement::share_axis_of(&self.node_layout_params(i).layout.arrangement)
    }

    /// The axis `child` is read on when its parent reads `axis`: the other
    /// one for a turned child (`sizing_requests::across`). Item properties
    /// (margins, spans, grid lines) stay on the parent's axis.
    #[inline(always)]
    fn child_axis(&self, child: Self::NodeId, axis: Axis) -> Axis {
        if self.node_layout_params(child).node.turned { axis.other() } else { axis }
    }

    /// `child`'s Final as its parent sees it along `axis`: on its own axis,
    /// or the footprint of its local Final box under a layout transform.
    #[inline]
    fn seen_final(&self, child: Self::NodeId, axis: Axis) -> Lu {
        let params = self.node_layout_params(child);
        match params.node.transform {
            Some(transform) => <RustFloat as crate::geometry::ShapeFloat>::footprint(params.node.outline, transform.linear,
                [self.get_solved_value(child, X, Kind::Final), self.get_solved_value(child, Y, Kind::Final)], axis == Y),
            None => self.get_solved_value(child, self.child_axis(child, axis), Kind::Final),
        }
    }

    /// The parent of `i`, if `i` is placed in a stack on `axis`.
    #[inline(always)]
    /// `Topology::measure_basis`: an in-flow item of a wrap whose lines run
    /// along `axis` measures its own content there at its Regular across
    /// (its fit-content size), not at the size its line stretches it to.
    /// Never for a node whose arrangement scans its tracks across.
    fn measures_at_basis(&self, i: Self::NodeId, axis: Axis, kind: Kind) -> bool {
        if !matches!(kind, Kind::Regular | Kind::Min | Kind::Max) { return false; }
        let params = self.node_layout_params(i);
        if params.item.free_placement || params.node.disabled || params.node.turned || params.node.transform.is_some()
            || arrangement::layout_reads_of(&params.layout.arrangement, Phase::Intrinsic, axis == Axis::Y).across
        {
            return false;
        }
        let Some(parent) = self.parent(i) else { return false };
        matches!(arrangement::wrap(&self.node_layout_params(parent).layout.arrangement), Some(wrap) if wrap.axis == axis)
    }

    fn stack_parent(&self, i: Self::NodeId, axis: Axis) -> Option<Self::NodeId> {
        let parent = self.parent(i)?;
        // A transformed node fills its budget, not a share.
        if self.node_layout_params(i).node.transform.is_some() { return None; }
        // A turned node fills its parent along its other axis.
        let axis = if self.node_layout_params(i).node.turned { axis.other() } else { axis };
        (self.stack_axis(parent) == Some(axis) && ! self.node_layout_params(i).item.free_placement).then_some(parent)
    }

    #[cfg(test)]
    fn prepare(&mut self, i: Self::NodeId) -> (u32, bool) {
        prepare_nodes::prepare::<_, RustVec>(self, i)
    }

    #[inline(always)]
    fn width_grid_main_axis(&self, i: Self::NodeId) -> Option<Axis> {
        arrangement::counted_axis_of(&self.node_layout_params(i).layout.arrangement)
    }

    /// The axis `i`'s arrangement chains its children along (`Reads::chain`):
    /// a grid whose lanes are a template, along its lanes.
    #[inline]
    fn chain_axis(&self, i: Self::NodeId) -> Option<Axis> {
        let layout = &self.node_layout_params(i).layout.arrangement;
        [X, Y].into_iter().find(|&axis| arrangement::layout_reads_of(layout, Phase::Allocate, axis == Y).chain)
    }

    /// The parent that chains `i` among its items, with the chain's axis:
    /// `i` is in its flow.
    #[inline]
    fn chain_parent(&self, i: Self::NodeId) -> Option<(Self::NodeId, Axis)> {
        let parent = self.parent(i)?;
        let axis = self.chain_axis(parent)?;
        let params = self.node_layout_params(i);
        (!params.item.free_placement && !params.node.disabled).then_some((parent, axis))
    }

    /// Whether `child` is in `parent`'s flow.
    #[inline(always)]
    fn in_flow(&self, child: Self::NodeId) -> bool {
        let params = self.node_layout_params(child);
        !params.item.free_placement && !params.node.disabled
    }

    /// The in-flow sibling before `i`.
    fn previous_in_flow(&self, i: Self::NodeId) -> Option<Self::NodeId> {
        let mut previous = self.previous_sibling(i);
        while let Some(sibling) = previous {
            if self.in_flow(sibling) { return previous; }
            previous = self.previous_sibling(sibling);
        }
        None
    }

    /// `parent`'s first in-flow child.
    fn first_in_flow(&self, parent: Self::NodeId) -> Option<Self::NodeId> {
        let mut next = self.first_child(parent);
        while let Some(child) = next {
            if self.in_flow(child) { return next; }
            next = self.next_sibling(child);
        }
        None
    }

    /// The in-flow sibling after `i`.
    fn next_in_flow(&self, i: Self::NodeId) -> Option<Self::NodeId> {
        let mut next = self.next_sibling(i);
        while let Some(sibling) = next {
            if self.in_flow(sibling) { return next; }
            next = self.next_sibling(sibling);
        }
        None
    }

    /// `parent`'s last in-flow child.
    fn last_in_flow(&self, parent: Self::NodeId) -> Option<Self::NodeId> {
        let mut last = None;
        let mut next = self.first_child(parent);
        while let Some(child) = next {
            if self.in_flow(child) { last = Some(child); }
            next = self.next_sibling(child);
        }
        last
    }

    /// The sibling's slot `slot` follows (`sizing_requests::Topology::chain`),
    /// where an arrangement chains its children (`Reads::chain`):
    /// - a chained item's slots that read its parent along the chain, and
    ///   its Final across it, follow the Final across of the item before it;
    /// - an intrinsic slot of the parent across the chain reads where the
    ///   chain ends, its last item's Final there.
    fn chain_input(&self, slot: sizing_requests::Request<Self::NodeId>) -> Option<sizing_requests::Request<Self::NodeId>> {
        let axis = slot.axis();
        let form = if matches!(slot.kind, Kind::Final) { None } else { self.read_size(slot.node, axis, slot.kind).map(Size::dependency_form) };
        if matches!(form, Some(Form::Intrinsic)) {
            let layout = &self.node_layout_params(slot.node).layout.arrangement;
            if !arrangement::layout_reads_of(layout, Phase::Intrinsic, slot.vertical).chain { return None; }
            let last = self.last_in_flow(slot.node)?;
            return Some(sizing_requests::target(last, self.child_axis(last, axis) == Y, Kind::Final));
        }
        // The parent's axis the slot lies on.
        let own = if self.node_layout_params(slot.node).node.turned { axis.other() } else { axis };
        if let Some((_, along)) = self.chain_parent(slot.node) {
            let follows = match slot.kind {
                Kind::Final => own != along,
                // A subgrid along the chain reads its lane for its window
                // of the tracks, whatever its size's form.
                _ => own == along && (matches!(form, Some(Form::Fill | Form::Fraction)) || self.subgrid_along(slot.node, along)),
            };
            if follows && let Some(previous) = self.previous_in_flow(slot.node) {
                return Some(sizing_requests::target(previous, self.child_axis(previous, along.other()) == Y, Kind::Final));
            }
            // The head of the chain, where the lanes are sized by the items
            // (`axis_sizing`): the links start from the grid's Final along
            // its lanes, which writes their widths. Whatever reads a lane's
            // width through the chain (a subgrid's children, by its window
            // of them) is then after it, and hears of it.
            if follows && matches!(slot.kind, Kind::Final)
                && let Some(parent) = self.parent(slot.node)
                && crate::grid_content::sized_axis_of::<RustFloat>(self.node_layout_params(parent), along == Y)
            {
                return Some(sizing_requests::target(parent, along == Y, Kind::Final));
            }
        }
        // A subgrid's child along its tracks reads the subgrid's assigned
        // column, for its window of the tracks it shares. A chained
        // subgrid's column is its lane, which moves with the items before
        // it while its own size stays: its children follow its Final across
        // its chain, a link that is published whenever one of them is.
        // The slot's node reads a window of a subgrid's tracks: its `Fill`
        // or fraction along them, or, where the subgrid chains its own
        // items (lanes), the first item's Final across them, the head of
        // that chain, which every later item follows.
        let subgrid = self.parent(slot.node)?;
        let inner = self.node_layout_params(subgrid);
        let ChildrenLayout::Grid { columns, main_axis, .. } = &inner.layout.arrangement else { return None; };
        let window_axis = if matches!(slot.kind, Kind::Final) {
            match self.chain_parent(slot.node) {
                Some((_, lanes)) if own != lanes => lanes,
                _ => return None,
            }
        } else if matches!(form, Some(Form::Fill | Form::Fraction)) {
            own
        } else {
            return None;
        };
        let columns_window = window_axis == *main_axis && matches!(columns, MainAxisCellSize::Subgrid);
        let rows_window = window_axis != *main_axis && inner.layout.subgrid_rows;
        if !columns_window && !rows_window { return None; }
        // A chained subgrid's column is its lane, which moves with the
        // items before it while its own size stays: its children follow its
        // Final across its parent's chain, a link that is published
        // whenever one of them is.
        if columns_window && let Some((_, along)) = self.chain_parent(subgrid) {
            return Some(sizing_requests::target(subgrid, self.child_axis(subgrid, along.other()) == Y, Kind::Final));
        }
        if inner.node.turned { return None; }
        let outer = self.parent(subgrid)?;
        let outer_params = self.node_layout_params(outer);
        let ChildrenLayout::Grid { columns: outer_columns, main_axis: outer_main, .. } = &outer_params.layout.arrangement else { return None; };
        if outer_main != main_axis { return None; }
        // The tracks the subgrid's parent sized from its items
        // (`resolved_subgrid_window`): its Final there writes them.
        if crate::grid_content::sized_axis_of::<RustFloat>(outer_params, window_axis == Y) {
            return Some(sizing_requests::target(outer, window_axis == Y, Kind::Final));
        }
        // Its rows are the parent's from the subgrid's row, which a grid
        // that counts its columns from its extent assigns at its Final
        // there (`assign_width_grid`).
        if rows_window && arrangement::counted(outer_columns) {
            return Some(sizing_requests::target(outer, *main_axis == Y, Kind::Final));
        }
        None
    }

    /// Whether `i` is a subgrid whose tracks run along `axis`.
    #[inline]
    fn subgrid_along(&self, i: Self::NodeId, axis: Axis) -> bool {
        matches!(self.node_layout_params(i).layout.arrangement, ChildrenLayout::Grid { columns: MainAxisCellSize::Subgrid, main_axis, .. } if main_axis == axis)
    }

    /// Whether `i`'s Final on `axis` is a link of its parent's chain: it is
    /// a chained item, and `axis` lies across the chain. Its readers follow
    /// where it ends, which can move while its own size stays.
    #[inline]
    fn chained_final(&self, i: Self::NodeId, axis: Axis) -> bool {
        match self.chain_parent(i) {
            Some((_, along)) => (if self.node_layout_params(i).node.turned { axis.other() } else { axis }) != along,
            None => false,
        }
    }

    /// A lanes grid's lanes over its template, empty, and the gap between
    /// items down a lane: `None` unless `grid` chains its items.
    fn chain_lanes(&self, grid: Self::NodeId) -> Option<(Axis, crate::lanes::Lanes<Fl<RustFloat>>, Lu)> {
        let along = self.chain_axis(grid)?;
        let params = self.node_layout_params(grid);
        let ChildrenLayout::Grid { columns, spacing_x, spacing_y, .. } = &params.layout.arrangement else { return None; };
        // As many lanes as tracks: its template's, or (a subgrid) the ones
        // of its parent's it spans from its assigned column
        // (`sizing_finish::subgrid_of`, which placement reads too).
        let count = match columns {
            MainAxisCellSize::Tracks(template) => template.len as u32,
            MainAxisCellSize::Subgrid => {
                let parent = self.parent(grid).map(|parent| self.node_layout_params(parent));
                sizing_finish::subgrid_of(params, parent, self.item_column(grid)).0.len as u32
            }
            _ => return None,
        };
        let gap = if along == X { *spacing_y } else { *spacing_x };
        Some((along, crate::lanes::lanes_for::<RustFloat, Fl<RustFloat>>(Lu::count(count)), gap))
    }

    /// The column a grid's item is in, along its grid's main axis: a chained
    /// item's lane (folded from the items before it, never stored), or its
    /// assigned cell. What a subgrid takes its window of its parent's
    /// tracks from, in sizing and in placement alike.
    fn item_column(&self, i: Self::NodeId) -> u32 {
        if let Some(lane) = self.chained_lane(i) { return lane; }
        let Some(parent) = self.parent(i) else { return 0 };
        let ChildrenLayout::Grid { main_axis, .. } = self.node_layout_params(parent).layout.arrangement else { return 0 };
        let column = self.node_layout_data(i).grid_cell::<RustFloat>()[main_axis];
        if column.is_finite() && column >= Lu::ZERO { column.whole() as u32 } else { 0 }
    }

    /// What a chained item takes down its lanes: its Final across the chain
    /// and its margins there, as placement stacks it.
    #[inline]
    fn lane_extent(&self, child: Self::NodeId, along: Axis) -> Lu {
        let across = along.other();
        let [start, end] = margins(self.node_layout_params(child), across);
        self.seen_final(child, across) + start + end
    }

    /// A chained item's lane: the one that ends highest once the items
    /// before it are placed at their Finals. The dispatcher lists the item
    /// before it for every slot that reads this, and through it every
    /// earlier one, so their Finals are ready (`chain_input`). Read where
    /// the item's cell is (`FinishAccess::grid_column`), so every path that
    /// sizes it sees the same lane.
    fn chained_lane(&self, i: Self::NodeId) -> Option<u32> {
        let (parent, along) = self.chain_parent(i)?;
        let (_, mut lanes, gap) = self.chain_lanes(parent)?;
        let mut next = self.first_child(parent);
        while let Some(child) = next {
            next = self.next_sibling(child);
            if !self.in_flow(child) { continue; }
            let span = *self.node_layout_params(child).item.grid_span.component(along);
            if child == i {
                // Where it would land: its extent does not choose its lane.
                return Some(lanes.place(fl(Lu::ZERO), span, fl(gap)).0 as u32);
            }
            lanes.place(fl(self.lane_extent(child, along)), span, fl(gap));
        }
        None
    }

    /// `chained_lane` for the slot about to run, along a pass: a declaration
    /// of a chained item along its chain, which reads its lane. The fold
    /// resumes where the last one for this grid stopped
    /// (`LayoutData::lane_memos`), so a pass over a grid's items is linear.
    /// A pass runs the chain in order, each item's slots after the Finals
    /// of the items before it, so the stored lanes hold exactly those
    /// items; the memos are cleared when a pass starts, and a chained Final
    /// published out of that order drops its grid's (`note_chained_final`).
    fn chained_lane_along(&mut self, slot: sizing_requests::Request<Self::NodeId>) -> Option<(Self::NodeId, u32)> {
        if !matches!(slot.kind, Kind::Regular | Kind::Min | Kind::Max) { return None; }
        let (parent, along) = self.chain_parent(slot.node)?;
        let axis = slot.axis();
        if (if self.node_layout_params(slot.node).node.turned { axis.other() } else { axis }) != along { return None; }
        let (_, empty, gap) = self.chain_lanes(parent)?;
        let mut memos = core::mem::take(&mut self.layout_data().lane_memos);
        let lane = self.resume_lanes(&mut memos, parent, along, empty, gap, slot.node);
        self.layout_data().lane_memos = memos;
        debug_assert_eq!(Some(lane), self.chained_lane(slot.node), "the lanes memo is stale");
        Some((slot.node, lane))
    }

    /// The lane of `child` in `parent`'s chain, resuming `memos`' fold for
    /// `parent` when `child` is at or after where it stands, and leaving it
    /// standing before `child`.
    fn resume_lanes(
        &self, memos: &mut Vec<LaneMemo<Self::NodeId>>, parent: Self::NodeId, along: Axis, empty: crate::lanes::Lanes<Fl<RustFloat>>, gap: Lu,
        child: Self::NodeId,
    ) -> u32 {
        let span = |node: Self::NodeId| *self.node_layout_params(node).item.grid_span.component(along);
        let index = memos.iter().position(|memo| memo.grid == parent);
        if let Some(index) = index {
            let mut lanes = memos[index].lanes;
            let mut at = Some(memos[index].before);
            while let Some(node) = at {
                if node == child {
                    memos[index] = LaneMemo { grid: parent, before: child, lanes };
                    return lanes.place(fl(Lu::ZERO), span(child), fl(gap)).0 as u32;
                }
                lanes.place(fl(self.lane_extent(node, along)), span(node), fl(gap));
                at = self.next_in_flow(node);
            }
        }
        // From the first item: `child` is before where the fold stood, or
        // this is the grid's first read of the pass.
        let mut lanes = empty;
        let mut at = self.first_in_flow(parent);
        while let Some(node) = at {
            if node == child { break; }
            lanes.place(fl(self.lane_extent(node, along)), span(node), fl(gap));
            at = self.next_in_flow(node);
        }
        let memo = LaneMemo { grid: parent, before: child, lanes };
        match index {
            Some(index) => memos[index] = memo,
            None => memos.push(memo),
        }
        lanes.place(fl(Lu::ZERO), span(child), fl(gap)).0 as u32
    }

    /// Before a slot is finished: a chained item's Final across its chain
    /// is about to be published. The fold for its grid holds it unless it
    /// stands right before it, so any other memo of that grid is dropped.
    fn note_chained_final(&mut self, slot: sizing_requests::Request<Self::NodeId>) {
        if !matches!(slot.kind, Kind::Final) || self.layout_data().lane_memos.is_empty() { return; }
        let Some((parent, along)) = self.chain_parent(slot.node) else { return };
        let axis = slot.axis();
        if (if self.node_layout_params(slot.node).node.turned { axis.other() } else { axis }) == along { return; }
        self.layout_data().lane_memos.retain(|memo| memo.grid != parent || memo.before == slot.node);
    }

    /// A chaining grid's content extent across its chain: its tallest lane
    /// once every item is placed at its Final.
    fn chain_extent(&self, grid: Self::NodeId, axis: Axis) -> Option<Lu> {
        let (along, mut lanes, gap) = self.chain_lanes(grid)?;
        if axis == along { return None; }
        let mut next = self.first_child(grid);
        while let Some(child) = next {
            next = self.next_sibling(child);
            if !self.in_flow(child) { continue; }
            let span = *self.node_layout_params(child).item.grid_span.component(along);
            lanes.place(fl(self.lane_extent(child, along)), span, fl(gap));
        }
        Some(lanes.height(fl(gap)).0)
    }


    #[cfg(test)]
    fn request_dependencies(
        &mut self, slot: Slot<Self::NodeId>, request: &mut impl FnMut(&mut Self, Slot<Self::NodeId>),
    ) {
        let _ = sizing_requests::request_inputs(
            SizingDependencies { tree: self, request },
            sizing_request(slot),
        );
    }

    /// Resolves fill items together once their parent's geometry is known.
    fn solve_fill_items(&mut self, node: Self::NodeId) -> bool {
        sizing_fill::children(self, node)
    }

    fn solve_slot(&mut self, node: Self::NodeId, axis: Axis, kind: Kind) {
        // A search from a root slot is a pass of its own.
        self.layout_data().lane_memos.clear();
        let slot = sizing_requests::target(node, axis == Y, kind);
        let _ = sizing_stack::drive(NativeSizing { tree: self }, slot);
    }

    #[cold]
    #[inline(never)]
    fn finish_slots_on_worklist(&mut self, opened: OpenSlot<Self::NodeId>, check: bool) {
        let scratch = RustVec::take(&mut self.layout_data().sizing_stack);
        let mut tasks = sizing_stack::task_buffer(scratch);
        sizing_stack::finish_worklist(self, opened, check, &mut tasks);
        self.layout_data().sizing_stack = tasks.recycle();
    }

    /// Computes the value of a slot whose dependencies are solved, and marks it as solved.
    fn finish_slot(&mut self, slot: Slot<Self::NodeId>) -> sizing_finish::StoredSize<Self::NodeId> {
        self.note_chained_final(sizing_request(slot));
        let lane = self.chained_lane_along(sizing_request(slot));
        let tracks = core::mem::take(&mut self.layout_data().content_tracks);
        let mut finisher = SizingFinisher { tree: self, retain_grid_cells: false, tracks, written: None, lane };
        let stored = sizing_finish::finish_size(&mut finisher, sizing_request(slot));
        let (mut tracks, written) = (finisher.tracks, finisher.written);
        commit_tracks(&mut tracks, written);
        self.layout_data().content_tracks = tracks;
        stored
    }

    /// Numeric work reuses the stable in-flow order of the settled grid.
    #[inline(always)]
    fn finish_numeric_slot(&mut self, slot: sizing_requests::Request<Self::NodeId>) -> sizing_finish::StoredSize<Self::NodeId> {
        self.note_chained_final(slot);
        let lane = self.chained_lane_along(slot);
        let tracks = core::mem::take(&mut self.layout_data().content_tracks);
        let mut finisher = SizingFinisher { tree: self, retain_grid_cells: true, tracks, written: None, lane };
        let stored = sizing_finish::finish_size(&mut finisher, slot);
        let (mut tracks, written) = (finisher.tracks, finisher.written);
        commit_tracks(&mut tracks, written);
        self.layout_data().content_tracks = tracks;
        stored
    }

    /// Keeps the user's callback out of the hot code.
    #[cold]
    #[inline(never)]
    fn warn(&mut self, warning: LayoutWarning<Self::NodeId>) {
        self.layout_data().sizing_warned = true;
        self.layout_warning(warning);
    }

    #[inline(always)]
    fn get_solved_value(&self, i: Self::NodeId, axis: Axis, kind: Kind) -> Lu {
        let data = self.node_layout_data(i);
        // In-progress cycle reads see the initialized provisional value.
        cycle_rules::read_slot(&data.values, axis.index(), kind)
    }

    #[inline(always)]
    fn pre_grow_size(&self, child: Self::NodeId, axis: Axis) -> Lu {
        sizing_child::pre_growth::<_, fill_compaction::RustFloat>(self, child, axis == Y, true)
    }

    fn wrap_fill_base(&self, child: Self::NodeId, axis: Axis) -> Lu {
        sizing_child::pre_growth::<_, fill_compaction::RustFloat>(self, child, axis == Y, false)
    }

    fn distribute_fill(
        &mut self,
        axis: Axis,
        budget: Lu,
        next: Option<Self::NodeId>,
        end: Option<Self::NodeId>,
    ) -> crate::units::Factor {
        fill_compaction::distribute(&mut FillInputs { tree: self, axis }, next, end, budget)
    }

    /// Assigns the cells of a grid with `MainAxisCellSize::Width` columns, from its `Final` size on the main axis.
    fn assign_width_grid_cells(
        &mut self, i: Self::NodeId, main: Axis, width: Lu, spacing: Lu, backfill: bool, retain: bool,
    ) {
        let inner_main = inner(self.get_solved_value(i, main, Kind::Final), self.total_padding(i, main));
        let mut key = grid_state::width_key::<grid_state::RustWidthRounding>(inner_main, width, spacing);
        // `FitWidth`: with fewer items than tracks, their tracks take the row.
        if let ChildrenLayout::Grid { columns: MainAxisCellSize::FitWidth(_), .. } = self.node_layout_params(i).layout.arrangement {
            let mut span = 0usize;
            let mut next = self.first_child(i);
            while let Some(child) = next {
                next = self.next_sibling(child);
                let params = self.node_layout_params(child);
                if !params.node.disabled && !params.item.free_placement {
                    span = span.saturating_add((*params.item.grid_span.component(main)).max(1) as usize);
                }
            }
            if span > 0 && span < key.columns {
                key = grid_state::WidthKey { tracks: Lu::count_wide(span as u128), columns: span };
            }
        }
        let retained = if retain {
            Some(self.node_layout_data(i).grid_lines()[main].to_bits())
        } else {
            None
        };
        if !grid_state::reuse_width_cells(retained, key.tracks.to_bits()) {
            self.assign_grid_cells(i, key.columns, key.tracks, main, backfill);
        }
    }

    fn assign_grid_cells(&mut self, i: Self::NodeId, n_main: usize, main_tracks: Lu, main_axis: Axis, backfill: bool) {
        let data = self.node_layout_data(i);
        let has_spans = data.flags.0 & NodeFlags::GRID_SPANS != 0;
        if has_spans && css_placed(self, i, n_main, main_axis) {
            return place_css_grid(self, i, n_main, main_tracks, main_axis, backfill);
        }
        let count = data.n_placed_children;
        let n_lines = grid_search::assign_grid(
            &mut GridInput { tree: self, parent: i, main: main_axis }, n_main, count, has_spans, backfill,
        ).as_float();
        let [x, y] = grid_state::physical_pair(main_tracks, n_lines, main_axis == Y);
        self.node_layout_data_mut(i).set_grid_lines(Xy::new(x, y));
    }

    #[inline(always)]
    fn total_padding(&self, i: Self::NodeId, axis: Axis) -> Lu {
        sizing_finish::padding(self.node_layout_params(i), axis)
    }
}

struct NativeSizing<'a, T: Solve + ?Sized> {
    tree: &'a mut T,
}

impl<T: Solve + ?Sized> sizing_stack::NativeModel for NativeSizing<'_, T> {
    type Id = T::NodeId;
    type Opened = OpenSlot<T::NodeId>;
    type View = T;
}

impl<T: Solve + ?Sized> sizing_stack::NativeAccess for NativeSizing<'_, T> {
    #[inline(always)]
    fn view(&self) -> &T { self.tree }

    #[inline(always)]
    fn start(&mut self, slot: sizing_requests::Request<Self::Id>) -> Option<(Self::Opened, bool)> {
        phase::start_slot(self.tree, slot)
    }

    #[inline(always)]
    fn finish(&mut self, opened: Self::Opened, check: bool) -> sizing_finish::StoredSize<Self::Id> {
        phase::resume_slot(self.tree, opened, check)
    }

    #[inline(always)]
    fn spill(&mut self, opened: Self::Opened, check: bool) {
        self.tree.finish_slots_on_worklist(opened, check);
    }
}

impl<T: Solve + ?Sized> sizing_stack::WorkModel for T {
    type Slot = sizing_requests::Request<T::NodeId>;
    type Opened = OpenSlot<T::NodeId>;
    type Storage = sizing_stack::TaskBuffer<Self::Slot, Self::Opened, RustVec>;
}

impl<T: Solve + ?Sized> sizing_stack::SizingWork for T {
    #[inline]
    fn enter(&mut self, slot: Self::Slot) -> Option<bool> {
        phase::enter_slot(self, slot)
    }

    #[inline]
    fn open(&mut self, slot: Self::Slot, check: bool) -> Self::Opened {
        if check { phase::open_slot::<_, true>(self, slot) } else { phase::open_slot::<_, false>(self, slot) }
    }

    #[inline]
    fn finish(&mut self, opened: Self::Opened, check: bool) {
        phase::resume_slot(self, opened, check);
    }

    #[inline]
    fn slot(&self, opened: Self::Opened) -> Self::Slot { opened.slot }

    #[inline]
    fn append_requests(&self, slot: Self::Slot, tasks: &mut Self::Storage) {
        let pending = core::mem::replace(tasks, sizing_stack::task_buffer(Vec::new()));
        *tasks = sizing_stack::append_inputs(self, slot, pending);
    }
}

#[inline(always)]
fn sizing_request<I>(slot: Slot<I>) -> sizing_requests::Request<I> {
    sizing_requests::Request { node: slot.node, vertical: slot.axis == Y, kind: slot.kind }
}

#[inline(always)]
fn solve_slot<I: Copy>(request: sizing_requests::Request<I>) -> Slot<I> {
    Slot { node: request.node, axis: request.axis(), kind: request.kind }
}

impl<T: Solve + ?Sized> phase::PhaseAccess for T {
    type Id = T::NodeId;
    type Float = RustFloat;

    #[inline(always)]
    fn node_record(&self, node: Self::Id) -> &NodeLayoutData {
        self.node_layout_data(node)
    }

    #[inline(always)]
    fn edit_record(&mut self, node: Self::Id) -> &mut NodeLayoutData {
        self.node_layout_data_mut(node)
    }

    #[inline(always)]
    fn initial_values() -> &'static [Lu; N_SLOTS] { &EMPTY_VALUES }

    #[inline(always)]
    fn current_level(&mut self) -> &mut u16 { &mut self.layout_data().current_level }

    #[inline(always)]
    fn saw_cycle(&mut self) { self.layout_data().has_cycle = true; }

    #[inline(always)]
    fn warn_cycle(&mut self, node: Self::Id, axis: Axis) {
        self.layout_warning(LayoutWarning::Cycle { node, axis });
    }

    #[inline(always)]
    fn recompute(&mut self, slot: sizing_requests::Request<Self::Id>) -> sizing_finish::StoredSize<Self::Id> {
        self.finish_slot(solve_slot(slot))
    }
}

impl<T: Solve + ?Sized> sizing_requests::DeclarationModel for T {
    type Id = T::NodeId;
}

impl<T: Solve + ?Sized> sizing_requests::Declarations for T {
    #[inline(always)]
    fn params(&self, node: Self::Id) -> &LayoutParams {
        self.node_layout_params(node)
    }
}

impl<T: Solve + ?Sized> sizing_child::ValueModel for T {}

impl<T: Solve + ?Sized> sizing_child::Values for T {
    #[inline(always)]
    fn words(&self, node: Self::Id) -> &[Lu; N_SLOTS] {
        &self.node_layout_data(node).values
    }
}

struct SizingFinisher<'a, T: Solve + ?Sized> {
    tree: &'a mut T,
    retain_grid_cells: bool,
    /// `LayoutData::content_tracks`, as the slot reads them.
    tracks: Vec<(T::NodeId, bool, crate::grid_sizing::SizedTracks)>,
    /// The tracks this slot resolved (a grid's Final): its output, read
    /// before `tracks` and applied when the slot finishes (`commit_tracks`).
    written: Option<(T::NodeId, bool, crate::grid_sizing::SizedTracks)>,
    /// The slot's node's lane when it is a chained item's slot that reads
    /// it (`Solve::chained_lane_along`).
    lane: Option<(T::NodeId, u32)>,
}

/// The tracks of `grid` along `axis` (its template there, then its
/// implicit tracks up to the lines its items were placed on), their gap,
/// and what its in-flow items contribute to them (`grid_sizing`).
fn axis_sizing<T: Solve + ?Sized>(tree: &T, grid: T::NodeId, axis: Axis) -> (Vec<Track>, Lu, Vec<crate::grid_sizing::SizingItem>) {
    let params = tree.node_layout_params(grid);
    let ChildrenLayout::Grid { columns, spacing_x, spacing_y, main_axis, lanes, .. } = params.layout.arrangement else {
        return (Vec::new(), Lu::ZERO, Vec::new());
    };
    // Lanes: an item's lane is found from the items before it, which are
    // sized by their lanes' widths. Its lanes' widths cannot wait for that,
    // so each item counts in every lane it could land in, as CSS's masonry
    // sizes its tracks: they depend on the items, not on where they land.
    let laned = lanes && main_axis == axis;
    let gap = if axis == X { spacing_x } else { spacing_y };
    let explicit: &[Track] = if main_axis == axis {
        match &columns { MainAxisCellSize::Tracks(tracks) => tracks.tracks(), _ => &[] }
    } else {
        match &params.layout.grid_rows { Some(tracks) => tracks.tracks(), None => &[] }
    };
    let mut tracks: Vec<Track> = explicit.to_vec();
    let lines = tree.node_layout_data(grid).grid_lines()[axis];
    let lines = if lines.is_finite() && lines >= Lu::ZERO { lines.whole() as usize } else { 0 };
    let implicit = params.layout.implicit_tracks[axis].unwrap_or(Track::auto());
    let mut items = Vec::new();
    let lanes_len = tracks.len();
    let push = |items: &mut Vec<crate::grid_sizing::SizingItem>, item: crate::grid_sizing::SizingItem| {
        if laned {
            for start in 0..=lanes_len.saturating_sub(item.span) {
                items.push(crate::grid_sizing::SizingItem { start, ..item });
            }
        } else {
            items.push(item);
        }
    };
    let mut next = tree.first_child(grid);
    while let Some(child) = next {
        next = tree.next_sibling(child);
        let child_params = tree.node_layout_params(child);
        if child_params.node.disabled || child_params.item.free_placement { continue; }
        let position = tree.node_layout_data(child).grid_cell::<RustFloat>()[axis];
        if !(position.is_finite() && position >= Lu::ZERO) && !laned { continue; }
        let start = position.whole() as usize;
        let span = (child_params.item.grid_span[axis] as usize).max(1);
        // A transformed child is a fixed item of its footprint; of nothing
        // when its own sizes read the grid (`GEOMETRY.md` §2.3).
        if child_params.node.transform.is_some() {
            let [before, after] = margins(child_params, axis);
            let size = if child_params.reads_parent_size() { Lu::ZERO } else { tree.seen_final(child, axis) } + before + after;
            push(&mut items, crate::grid_sizing::SizingItem { start, span, auto_minimum: false, minimum: size, min_content: size, max_content: size, scroll: false, padding: Lu::ZERO });
            continue;
        }
        // Its sizes on its own axis; its span and margins on the grid's.
        let own = tree.child_axis(child, axis);
        let word = |kind: Kind| tree.get_solved_value(child, own, kind);
        let bound = |declared: Option<Size>, kind: Kind| match declared {
            Some(size) if !size.is_flex() => Some(word(kind)),
            _ => None,
        };
        let minimum = bound(child_params.rules.min[own], Kind::Min);
        let maximum = bound(child_params.rules.max[own], Kind::Max);
        let [before, after] = margins(child_params, axis);
        let margin = before + after;
        let clamped = |size: Lu| sizing_finish::clamp::<RustFloat>(size, minimum, maximum) + margin;
        // Its declarations on its own axis too: a turned child's lie across.
        let auto_min = matches!(child_params.rules.min[own], Some(Size::Automatic));
        let padding = (child_params.rules.padding[own][0]) + (child_params.rules.padding[own][1]);
        let scroll = child_params.rules.scrolls[own];
        let item = match child_params.rules.size[own] {
            Size::FitContent => {
                let regular = word(Kind::Regular);
                let min_content = if auto_min { minimum.unwrap_or(regular) } else { regular };
                crate::grid_sizing::SizingItem {
                    start, span, auto_minimum: auto_min,
                    minimum: minimum.unwrap_or(Lu::ZERO) + margin,
                    min_content: clamped(min_content), max_content: clamped(regular), scroll, padding,
                }
            }
            Size::Fill | Size::Frac(_) => {
                let floor = minimum.unwrap_or(Lu::ZERO) + margin;
                crate::grid_sizing::SizingItem { start, span, auto_minimum: false, minimum: floor, min_content: floor, max_content: floor, scroll, padding }
            }
            _ => {
                let size = clamped(word(Kind::Regular));
                crate::grid_sizing::SizingItem { start, span, auto_minimum: false, minimum: size, min_content: size, max_content: size, scroll, padding }
            }
        };
        push(&mut items, item);
    }
    let count = if laned { lanes_len } else { items.iter().map(|item| item.start + item.span).max().unwrap_or(0).max(lines) };
    while tracks.len() < count { tracks.push(implicit); }
    (tracks, gap, items)
}

/// A subgrid's window of its parent's tracks as the parent's Final sized
/// them from its items (`FinishModel::finish_subgrid_window`): its columns
/// along its main axis, or (`rows`) its rows across it, as fixed tracks
/// with the parent's gap. `tracks` are the frame's resolved content tracks.
/// For sizing, placement and the inspection view alike.
pub(crate) fn resolved_subgrid_window<'t, T: Solve + ?Sized>(
    tree: &T, grid: T::NodeId, rows: bool, tracks: impl Fn(T::NodeId, bool) -> Option<&'t crate::grid_sizing::SizedTracks>,
) -> Option<(crate::declarations::GridTracks, Lu)> {
    let params = tree.node_layout_params(grid);
    let ChildrenLayout::Grid { columns, main_axis, .. } = &params.layout.arrangement else { return None; };
    if if rows { !params.layout.subgrid_rows } else { !matches!(columns, MainAxisCellSize::Subgrid) } { return None; }
    if params.node.turned { return None; }
    let parent = tree.parent(grid)?;
    let outer = tree.node_layout_params(parent);
    // The same main axis: its columns are the parent's columns, its rows
    // the parent's rows.
    if !matches!(outer.layout.arrangement, ChildrenLayout::Grid { main_axis: axis, .. } if axis == *main_axis) { return None; }
    let axis = if rows { main_axis.other() } else { *main_axis };
    if !crate::grid_content::sized_axis_of::<RustFloat>(outer, axis == Y) { return None; }
    let sized = tracks(parent, axis == Y)?;
    let start = if rows {
        let row = tree.node_layout_data(grid).grid_cell::<RustFloat>()[axis];
        if row.is_finite() && row >= Lu::ZERO { row.whole() as usize } else { 0 }
    } else {
        tree.item_column(grid) as usize
    };
    let span = (*params.item.grid_span.component(axis)).max(1) as usize;
    let window = sized.sizes.get(start..(start + span).min(sized.sizes.len()))?;
    let fixed: Vec<Track> = window.iter().map(|&size| Track::px(size)).collect();
    Some((crate::declarations::GridTracks::new(&fixed)?, sized.gap))
}

/// A grid's content tracks along an axis: what the slot resolved itself,
/// else what is published.
fn find_tracks<'t, I: PartialEq + Copy>(
    tracks: &'t [(I, bool, crate::grid_sizing::SizedTracks)], written: Option<&'t (I, bool, crate::grid_sizing::SizedTracks)>,
    node: I, vertical: bool,
) -> Option<&'t crate::grid_sizing::SizedTracks> {
    match written {
        Some((grid, axis, sized)) if *grid == node && *axis == vertical => Some(sized),
        _ => tracks.iter().find(|(grid, axis, _)| *grid == node && *axis == vertical).map(|entry| &entry.2),
    }
}

/// Publish the tracks a slot resolved (`SizingFinisher::written`).
fn commit_tracks<I: PartialEq + Copy>(
    tracks: &mut alloc::vec::Vec<(I, bool, crate::grid_sizing::SizedTracks)>, written: Option<(I, bool, crate::grid_sizing::SizedTracks)>,
) {
    let Some((node, vertical, sizes)) = written else { return };
    match tracks.iter_mut().find(|(grid, axis, _)| *grid == node && *axis == vertical) {
        Some(entry) => entry.2 = sizes,
        None => tracks.push((node, vertical, sizes)),
    }
}

/// The sizes of `grid`'s tracks along `axis` in `space`.
fn sized_tracks<T: Solve + ?Sized>(tree: &T, grid: T::NodeId, axis: Axis, space: crate::grid_sizing::Space, inner: Option<Lu>) -> (Vec<Lu>, Lu) {
    let (tracks, gap, items) = axis_sizing(tree, grid, axis);
    let params = tree.node_layout_params(grid);
    let bound = |size: Option<Size>| match size { Some(Size::Pixels(px)) => Some(sizing_finish::content_of::<RustFloat>(params, axis, px)), _ => None };
    let sizes = crate::grid_sizing::size_tracks(crate::grid_sizing::Axis {
        tracks: &tracks, gap, available: space, inner,
        min_size: bound(params.rules.min[axis]), max_size: bound(params.rules.max[axis]),
        stretch: params.layout.track_align[axis].is_none(), inline: axis == X,
    }, &items);
    (sizes, gap)
}

impl<T: Solve + ?Sized> sizing_finish::FinishModel for SizingFinisher<'_, T> {
    type Id = T::NodeId;
    type Float = crate::placement_geometry::RustFloat;
}

impl<T: Solve + ?Sized> sizing_finish::FinishAccess for SizingFinisher<'_, T> {
    #[inline(always)]
    fn declaration(&self, slot: sizing_requests::Request<Self::Id>) -> Option<Size> {
        self.tree.read_size(slot.node, slot.axis(), slot.kind)
    }

    #[inline(always)]
    fn words(&self, slot: sizing_requests::Request<Self::Id>) -> &[Lu; N_SLOTS] {
        &self.tree.node_layout_data(slot.node).values
    }

    #[inline(always)]
    fn stack_parent(&self, slot: sizing_requests::Request<Self::Id>) -> Option<Self::Id> {
        self.tree.stack_parent(slot.node, slot.axis())
    }

    #[inline(always)]
    fn flex_parent(&self, slot: sizing_requests::Request<Self::Id>) -> Option<Self::Id> {
        sizing_requests::RequestSource::flex_parent(self.tree, slot)
    }

    #[inline(always)]
    fn params(&self, node: Self::Id) -> &LayoutParams {
        self.tree.node_layout_params(node)
    }

    #[inline(always)]
    fn flags(&self, node: Self::Id) -> NodeFlags {
        self.tree.node_layout_data(node).flags
    }

    #[inline(always)]
    fn turned(&self, node: Self::Id) -> bool {
        self.tree.node_layout_params(node).node.turned
    }

    #[inline(always)]
    fn transformed(&self, node: Self::Id) -> bool {
        self.tree.node_layout_params(node).node.transform.is_some()
    }

    fn contour_saving(&self, node: Self::Id, axis: Axis) -> Lu {
        let params = self.tree.node_layout_params(node);
        if !params.layout.contour_spacing { return Lu::ZERO; }
        // Its in-flow children, in order (`sizing_finish::flow_params`).
        let tree = &self.tree;
        let children = core::iter::successors(tree.first_child(node), |&child| tree.next_sibling(child))
            .map(|child| tree.node_layout_params(child))
            .filter(|child| !child.node.disabled && !child.item.free_placement);
        crate::geometry::contour_saving(params, axis, children)
    }

    fn pulled(&self, node: Self::Id, axis: Axis) -> bool {
        let tree = &self.tree;
        core::iter::successors(tree.first_child(node), |&child| tree.next_sibling(child))
            .map(|child| tree.node_layout_params(child))
            .any(|child| !child.node.disabled && !child.item.free_placement && child.item.margin[axis].iter().any(|m| m.pulls()))
    }

    fn edge_item(&self, parent: Self::Id, child: Self::Id) -> bool {
        let in_flow = |id: Self::Id| { let p = self.tree.node_layout_params(id); !p.node.disabled && !p.item.free_placement };
        // The first in-flow child, and whether any in-flow child follows.
        let mut first = self.tree.first_child(parent);
        while let Some(id) = first { if in_flow(id) { break; } first = self.tree.next_sibling(id); }
        if first == Some(child) { return true; }
        let mut next = self.tree.next_sibling(child);
        while let Some(id) = next { if in_flow(id) { return false; } next = self.tree.next_sibling(id); }
        true
    }

    fn reflow_width(&mut self, node: Self::Id, linear: crate::geometry::Linear, budget: [Lu; 2]) -> Lu {
        // Its text's widths and heights, with its padding.
        let params = *self.tree.node_layout_params(node);
        let [px, py] = [X, Y].map(|axis| sizing_finish::padding_for::<RustFloat>(&params, axis));
        let [px, py] = [px, py];
        let min = self.tree.measure_text_min_width(node) + px;
        let max = self.tree.measure_text_width(node) + px;
        let tree = &mut *self.tree;
        crate::geometry::reflow_width(linear, budget, min, max,
            |w| tree.measure_text_height(node, Some((w - px).max(Lu::ZERO))) + py)
    }

    #[inline(always)]
    fn line_words(&self, node: Self::Id) -> &[crate::units::Word; 2] {
        &self.tree.node_layout_data(node).parent_flow
    }

    #[inline(always)]
    fn parent(&self, node: Self::Id) -> Option<Self::Id> {
        self.tree.parent(node)
    }

    #[inline(always)]
    fn parent_context(
        &self, slot: sizing_requests::Request<Self::Id>, parent: Self::Id,
    ) -> sizing_finish::ParentContext<'_> {
        let child = self.tree.node_layout_params(slot.node);
        let layout = self.tree.node_layout_params(parent).layout.arrangement;
        sizing_finish::ParentContext { child, layout }
    }

    #[inline(always)]
    fn window_extent(&mut self, axis: Axis) -> Lu {
        self.tree.layout_data().window_size[axis]
    }

    #[inline(always)]
    fn placed_child_count(&self, node: Self::Id) -> u32 {
        self.tree.node_layout_data(node).n_placed_children
    }

    #[inline]
    fn grid_column(&self, node: Self::Id) -> u32 {
        // A chained item's lane, from where the items before it ended: the
        // slot's own, resumed along the pass, or folded here for another.
        if let Some((item, lane)) = self.lane && item == node { return lane; }
        self.tree.item_column(node)
    }

    #[inline]
    fn track_span(&self, node: Self::Id, vertical: bool, start: u32, span: u16) -> Lu {
        match find_tracks(&self.tracks, self.written.as_ref(), node, vertical) {
            Some(tracks) => tracks.edges(start as usize, span as usize).1,
            None => Lu::ZERO,
        }
    }

    #[inline]
    fn subgrid_window(&self, grid: Self::Id, rows: bool) -> Option<(crate::declarations::GridTracks, Lu)> {
        resolved_subgrid_window(&*self.tree, grid, rows, |node, vertical| find_tracks(&self.tracks, self.written.as_ref(), node, vertical))
    }

    fn content_extent(&self, node: Self::Id, vertical: bool, _cell: Lu, min: bool) -> Lu {
        // Lanes over a template: where the chain of its items ends.
        if let Some(extent) = self.tree.chain_extent(node, if vertical { Y } else { X }) { return extent; }
        let space = if min { crate::grid_sizing::Space::MinContent } else { crate::grid_sizing::Space::MaxContent };
        let (sizes, gap) = sized_tracks(&*self.tree, node, if vertical { Y } else { X }, space, None);
        if sizes.is_empty() { Lu::ZERO } else { crate::grid_sizing::span_extent(&sizes, gap, 0, sizes.len()) }
    }

    #[inline]
    fn grid_row(&self, node: Self::Id) -> u32 {
        // The assigned cell, across the parent grid's main axis.
        let Some(parent) = self.tree.parent(node) else { return 0 };
        let ChildrenLayout::Grid { main_axis, .. } = self.tree.node_layout_params(parent).layout.arrangement else { return 0 };
        let cell = self.tree.node_layout_data(node).grid_cell::<RustFloat>();
        let row = if main_axis == X { cell.y } else { cell.x };
        if row.is_finite() && row >= Lu::ZERO { row.whole() as u32 } else { 0 }
    }

    #[inline(always)]
    fn margins(params: &LayoutParams, axis: Axis) -> [Lu; 2] {
        margins(params, axis)
    }

    #[inline(always)]
    fn warn(&mut self, slot: sizing_requests::Request<Self::Id>, warning: sizing_finish::Warning) {
        let node = slot.node;
        let axis = slot.axis();
        self.tree.warn(match warning {
            sizing_finish::Warning::MinAboveMax => LayoutWarning::MinAboveMax { node, axis },
            sizing_finish::Warning::FitContentCollapsed => LayoutWarning::FitContentCollapsed { node, axis },
            sizing_finish::Warning::NotFinite => LayoutWarning::NotFinite { node, axis },
            sizing_finish::Warning::ImpossibleFracChildren => LayoutWarning::ImpossibleFracChildren { node, axis },
        });
    }
}

impl<T: Solve + ?Sized> sizing_finish::IntrinsicContent for SizingFinisher<'_, T> {
    #[inline(always)]
    fn wrapping_text(&self, slot: sizing_requests::Request<Self::Id>) -> bool {
        self.tree.text_wraps(slot.node, slot.axis())
    }

    #[inline(always)]
    fn measures_at_basis(&self, slot: sizing_requests::Request<Self::Id>) -> bool {
        self.tree.measures_at_basis(slot.node, slot.axis(), slot.kind)
    }

    #[inline(always)]
    fn content_needs_constraint(&self, slot: sizing_requests::Request<Self::Id>, params: &LayoutParams) -> bool {
        params.measure.custom.reads_other_axis(slot.axis())
    }

    #[inline(always)]
    fn track_content(&mut self) {}

    #[inline(always)]
    fn text_min_width(&mut self, node: Self::Id) -> Lu {
        self.tree.measure_text_min_width(node)
    }

    fn text_width(&mut self, node: Self::Id) -> Lu {
        self.tree.measure_text_width(node)
    }

    #[inline(always)]
    fn text_height(&mut self, node: Self::Id, width: Option<Lu>) -> Lu {
        self.tree.measure_text_height(node, width)
    }

    #[inline(always)]
    fn content_size(&mut self, node: Self::Id, axis: Axis, known_dimensions: Xy<Option<Lu>>, max_size: Xy<Option<Lu>>) -> Lu {
        let input = ContentMeasureInput { axis, known_dimensions, max_size };
        self.tree.measure_content(node, input)[axis]
    }
}

impl<T: Solve + ?Sized> sizing_finish::IntrinsicRows for SizingFinisher<'_, T> {
    #[inline(always)]
    fn intrinsic_layout(&self, slot: sizing_requests::Request<Self::Id>) -> ChildrenLayout {
        self.tree.node_layout_params(slot.node).layout.arrangement
    }

    #[inline(always)]
    fn first_child(&self, parent: Self::Id) -> Option<Self::Id> {
        self.tree.first_child(parent)
    }

    #[inline(always)]
    fn child(&self, _parent: Self::Id, child: Self::Id) -> (Option<Self::Id>, bool) {
        let following = self.tree.next_sibling(child);
        let params = self.tree.node_layout_params(child);
        (following, !params.node.disabled && !params.item.free_placement)
    }

    #[inline(always)]
    fn stack_units(&self, slot: sizing_requests::Request<Self::Id>) -> Option<i128> {
        self.tree.stack_units(slot.node, slot.vertical)
    }
}

/// A child's contribution to its stack parent's fixed extent along
/// `vertical`, in units (`sizing_finish::intrinsic::child_units`).
pub(crate) fn stack_child_units<T: Solve + ?Sized>(tree: &mut T, parent: T::NodeId, child: T::NodeId, vertical: bool) -> sizing_finish::intrinsic::StackContribution {
    let finisher = SizingFinisher { tree, retain_grid_cells: true, tracks: Vec::new(), written: None, lane: None };
    sizing_finish::intrinsic::child_units(&finisher, sizing_requests::target(parent, vertical, Kind::Regular), child)
}

/// The stack's fixed extent in units by a scan, `None` with a fraction.
#[cfg(debug_assertions)]
pub(crate) fn stack_scanned_units<T: Solve + ?Sized>(tree: &mut T, parent: T::NodeId, vertical: bool) -> Option<i128> {
    let finisher = SizingFinisher { tree, retain_grid_cells: true, tracks: Vec::new(), written: None, lane: None };
    sizing_finish::intrinsic::scanned_units(&finisher, sizing_requests::target(parent, vertical, Kind::Regular))
}

impl<T: Solve + ?Sized> sizing_finish::FlowShareModel for SizingFinisher<'_, T> {
    type ShareFloat = fill_compaction::RustFloat;
    type MetricFloat = RustFloat;
    type ShareMemory = RustVec;
    type ShareSpill = fill_compaction::VecSpill;
}

impl<T: Solve + ?Sized> sizing_finish::FlowAccess for SizingFinisher<'_, T> {

    #[inline(always)]
    fn flow_layout(&self, parent: Self::Id) -> ChildrenLayout {
        self.tree.node_layout_params(parent).layout.arrangement
    }

    type MarkedScan<'a> = crate::flow::SolverLine<'a, T, true> where Self: 'a;
    type FreshScan<'a> = crate::flow::SolverLine<'a, T, false> where Self: 'a;

    #[inline(always)]
    fn marked_scan<'a>(
        &'a self, _slot: sizing_requests::Request<Self::Id>, axis: Axis, _first: Option<Self::Id>, _available: Option<Lu>, spacing: Lu,
    ) -> Self::MarkedScan<'a> {
        crate::flow::SolverLine::new(self.tree, axis, spacing)
    }

    #[inline(always)]
    fn fresh_scan<'a>(
        &'a self, _slot: sizing_requests::Request<Self::Id>, axis: Axis, _first: Option<Self::Id>, _available: Option<Lu>, spacing: Lu,
    ) -> Self::FreshScan<'a> {
        crate::flow::SolverLine::new(self.tree, axis, spacing)
    }

    #[inline(always)]
    fn mark_line(&mut self, next: Self::Id) {
        self.tree.node_layout_data_mut(next).mark_wrap_start();
    }

    type LineRecords<'a> = crate::flow::WrapRecords<'a, T> where Self: 'a;

    #[inline(always)]
    fn stamp_source<'a>(&'a mut self, _slot: sizing_requests::Request<Self::Id>, _first: Option<Self::Id>, _stop: Option<Self::Id>,
        _metric: wrap_metrics::Metric, _value: Lu,
    ) -> Self::LineRecords<'a> {
        crate::flow::WrapRecords { tree: self.tree }
    }

    #[inline(always)]
    fn first_fill(&self, parent: Self::Id, _axis: Axis) -> Option<Self::Id> {
        self.tree.first_child(parent)
    }

    #[inline(always)]
    fn fill_row(&self, child: Self::Id, axis: Axis, stop: Option<Self::Id>)
        -> Option<(Option<Self::Id>, Option<fill_compaction::ChildTerms<fill_compaction::FillNumber<Self::ShareFloat>>>)> {
        read_fill_row(self.tree, axis, child, stop)
    }

    #[inline(always)]
    fn take_fill_spill(&mut self) -> Vec<FillChild> {
        RustVec::take(&mut self.tree.layout_data().fills_scratch)
    }

    #[inline(always)]
    fn return_fill_spill(&mut self, spill: Vec<FillChild>) {
        self.tree.layout_data().fills_scratch = spill;
    }
}

impl<T: Solve + ?Sized> sizing_finish::FinishPublication for SizingFinisher<'_, T> {
    #[inline(always)]
    fn finite(value: Lu) -> bool { value.is_finite() }

    #[inline(always)]
    fn publish(&mut self, slot: sizing_requests::Request<Self::Id>, value: Lu) -> sizing_finish::StoredSize<Self::Id> {
        sizing_finish::store_size(self.tree.node_layout_data_mut(slot.node), slot, value)
    }

    #[inline(always)]
    fn assign_width_grid(
        &mut self, slot: sizing_requests::Request<Self::Id>, width: Lu, spacing: Lu, backfill: bool,
    ) {
        self.tree.assign_width_grid_cells(slot.node, slot.axis(), width, spacing, backfill, self.retain_grid_cells);
    }

    fn resolve_content_tracks(&mut self, slot: sizing_requests::Request<Self::Id>) {
        let axis = slot.axis();
        let params = *self.tree.node_layout_params(slot.node);
        let inner = sizing_finish::content_of::<RustFloat>(&params, axis, self.tree.get_solved_value(slot.node, axis, Kind::Final));
        let (sizes, gap) = sized_tracks(&*self.tree, slot.node, axis, crate::grid_sizing::Space::Definite(inner), Some(inner));
        let sizes = crate::grid_sizing::SizedTracks::aligned(sizes, gap, Some(inner), params.layout.track_align[axis]);
        self.written = Some((slot.node, slot.vertical, sizes));
    }
}

#[cfg(test)]
struct SizingDependencies<'a, T: Solve + ?Sized, F> {
    tree: &'a mut T,
    request: &'a mut F,
}

#[cfg(test)]
impl<T: Solve + ?Sized, F> sizing_requests::RequestModel for SizingDependencies<'_, T, F> {
    type Id = T::NodeId;
    type Source = T;
}

#[cfg(test)]
impl<T: Solve + ?Sized, F: FnMut(&mut T, Slot<T::NodeId>)> sizing_requests::RequestAccess for SizingDependencies<'_, T, F> {
    #[inline(always)]
    fn source(&self) -> &T { self.tree }

    #[inline(always)]
    fn emit(&mut self, slot: sizing_requests::Request<Self::Id>) {
        (self.request)(self.tree, Slot { node: slot.node, axis: slot.axis(), kind: slot.kind });
    }
}

impl<T: Solve + ?Sized> sizing_requests::RequestView for T {
    type Id = T::NodeId;
}

impl<T: Solve + ?Sized> sizing_requests::RequestSource for T {
    #[inline(always)]
    fn form(&self, slot: sizing_requests::Request<Self::Id>) -> Option<Form> {
        self.read_size(slot.node, slot.axis(), slot.kind).map(Size::dependency_form)
    }

    #[inline(always)]
    fn final_declarations(&self, slot: sizing_requests::Request<Self::Id>) -> (bool, bool, bool) {
        sizing_requests::final_presence(self, slot)
    }

    #[inline(always)]
    fn stack_parent(&self, slot: sizing_requests::Request<Self::Id>) -> Option<Self::Id> {
        Solve::stack_parent(self, slot.node, slot.axis())
    }

    #[inline(always)]
    fn flex_parent(&self, slot: sizing_requests::Request<Self::Id>) -> Option<Self::Id> {
        if self.node_layout_params(slot.node).flexes_on(slot.axis()) {
            Solve::stack_parent(self, slot.node, slot.axis())
        } else { None }
    }

    #[inline(always)]
    fn flexes(&self, slot: sizing_requests::Request<Self::Id>) -> bool {
        self.node_layout_params(slot.node).flexes_on(slot.axis())
    }

    #[inline(always)]
    fn parent(&self, node: Self::Id) -> Option<Self::Id> {
        Kernel::parent(self, node)
    }

    #[inline(always)]
    fn parent_uses_flow(&self, slot: sizing_requests::Request<Self::Id>, parent: Self::Id) -> bool {
        // In the parent's frame: a turned node's other axis.
        let own = if self.node_layout_params(slot.node).node.turned { slot.axis().other() } else { slot.axis() };
        !self.node_layout_params(slot.node).item.free_placement
            && arrangement::layout_reads_of(&self.node_layout_params(parent).layout.arrangement, Phase::Allocate, own == Y).line
    }

    #[inline(always)]
    fn parent_uses_other_axis(&self, slot: sizing_requests::Request<Self::Id>, parent: Self::Id) -> bool {
        let own = if self.node_layout_params(slot.node).node.turned { slot.axis().other() } else { slot.axis() };
        dependency_rules::reads_parent_axis(false, !self.node_layout_params(slot.node).item.free_placement,
            arrangement::layout_reads_of(&self.node_layout_params(parent).layout.arrangement, Phase::Allocate, own == Y).across)
    }

    #[inline(always)]
    fn intrinsic_uses_flow(&self, slot: sizing_requests::Request<Self::Id>) -> bool {
        arrangement::layout_reads_of(&self.node_layout_params(slot.node).layout.arrangement, Phase::Intrinsic, slot.vertical).line
    }

    #[inline(always)]
    fn content_tracks(&self, slot: sizing_requests::Request<Self::Id>) -> bool {
        matches!(slot.kind, Kind::Final)
            && arrangement::reads_of::<RustFloat>(self.node_layout_params(slot.node), Phase::Finish, slot.vertical).items
    }

    #[inline(always)]
    fn measures_at_basis(&self, slot: sizing_requests::Request<Self::Id>) -> bool {
        Solve::measures_at_basis(self, slot.node, slot.axis(), slot.kind)
    }

    #[inline(always)]
    fn intrinsic_uses_other_axis(&self, slot: sizing_requests::Request<Self::Id>) -> bool {
        dependency_rules::reads_intrinsic_constraint(
            self.node_layout_params(slot.node).intrinsic_reads_other_axis(slot.axis()),
            arrangement::layout_reads_of(&self.node_layout_params(slot.node).layout.arrangement, Phase::Intrinsic, slot.vertical).across,
        )
    }

    #[inline(always)]
    fn first_child(&self, parent: Self::Id) -> Option<Self::Id> {
        Kernel::first_child(self, parent)
    }

    #[inline(always)]
    fn child(&self, _: Self::Id, child: Self::Id) -> (Option<Self::Id>, bool) {
        let next = self.next_sibling(child);
        let params = self.node_layout_params(child);
        (next, !params.node.disabled && !params.item.free_placement)
    }

    #[inline(always)]
    fn next_child(&self, _: Self::Id, child: Self::Id) -> Option<Self::Id> {
        self.next_sibling(child)
    }

    #[inline(always)]
    fn flow_mode(&self, parent: Self::Id) -> sizing_requests::FlowMode {
        match arrangement::line_axis_of(&self.node_layout_params(parent).layout.arrangement) {
            Some(main) => sizing_requests::FlowMode::Wrap(main == Y),
            None => sizing_requests::FlowMode::Other,
        }
    }

    #[inline(always)]
    fn chain(&self, slot: sizing_requests::Request<Self::Id>) -> Option<sizing_requests::Request<Self::Id>> {
        Solve::chain_input(self, slot)
    }

    #[inline(always)]
    fn turned(&self, node: Self::Id) -> bool {
        self.node_layout_params(node).node.turned
    }

    #[inline(always)]
    fn transformed(&self, node: Self::Id) -> bool {
        self.node_layout_params(node).node.transform.is_some()
    }

    #[inline(always)]
    fn wrap_child(&self, _: Self::Id, _: bool, child: Self::Id) -> (Option<Self::Id>, bool) {
        let params = self.node_layout_params(child);
        (self.next_sibling(child), !params.node.disabled && !params.item.free_placement)
    }
}

impl<T: Kernel + ?Sized> Solve for T {}

#[inline]
fn read_fill_row<T: Solve + ?Sized>(tree: &T, axis: Axis, child: T::NodeId, end: Option<T::NodeId>)
    -> Option<(Option<T::NodeId>, Option<fill_compaction::ChildTerms<fill_compaction::FillNumber<fill_compaction::RustFloat>>>)> {
    use fill_compaction::{ChildTerms, FillNumber};
    if Some(child) == end {
        return None;
    }
    let next = tree.next_sibling(child);
    let node = tree.node_layout_params(child);
    if node.item.free_placement || node.node.disabled {
        return Some((next, None));
    }
    let margins = margins(node, axis).map(FillNumber::new);
    let terms = sizing_child::fill_terms::<_, fill_compaction::RustFloat>(tree, child, axis == Y, node.item.fill_weight);
    Some((next, Some(ChildTerms { margins, terms })))
}

struct FillInputs<'a, T: Solve + ?Sized> {
    tree: &'a mut T,
    axis: Axis,
}

impl<T: Solve + ?Sized> fill_compaction::ChildrenModel for FillInputs<'_, T> {
    type Child = T::NodeId;
    type Number = fill_compaction::FillNumber<fill_compaction::RustFloat>;
}

impl<T: Solve + ?Sized> fill_compaction::Children for FillInputs<'_, T> {
    #[inline]
    fn read(&self, child: Self::Child, end: Option<Self::Child>) -> Option<(Option<Self::Child>, Option<fill_compaction::ChildTerms<Self::Number>>)> {
        read_fill_row(self.tree, self.axis, child, end)
    }

    #[inline]
    fn take_spill(&mut self) -> Vec<FillChild> {
        RustVec::take(&mut self.tree.layout_data().fills_scratch)
    }

    #[inline]
    fn return_spill(&mut self, spill: Vec<FillChild>) {
        self.tree.layout_data().fills_scratch = spill;
    }
}

/// Whether a grid grows implicit columns (main-axis tracks) past its
/// template, as CSS does: it has implicit tracks there beside a template.
fn grows_columns<T: Solve + ?Sized>(tree: &T, grid: T::NodeId, main_axis: Axis) -> bool {
    let params = tree.node_layout_params(grid);
    matches!(params.layout.arrangement, ChildrenLayout::Grid { columns: MainAxisCellSize::Tracks(_), .. })
        && params.layout.implicit_tracks.component(main_axis).is_some()
}

/// Whether a grid places its items as CSS does (`grid_place`) rather than
/// by the verified assignment: an in-flow item is placed on one axis only,
/// or, where the grid grows columns, reaches past its template.
fn css_placed<T: Solve + ?Sized>(tree: &T, grid: T::NodeId, n_main: usize, main_axis: Axis) -> bool {
    let grows = grows_columns(tree, grid, main_axis);
    let mut next = tree.first_child(grid);
    while let Some(child) = next {
        next = tree.next_sibling(child);
        let params = tree.node_layout_params(child);
        if params.node.disabled || params.item.free_placement { continue; }
        if (params.item.grid_start.x == 0) != (params.item.grid_start.y == 0) { return true; }
        let start = *params.item.grid_start.component(main_axis) as usize;
        let span = (*params.item.grid_span.component(main_axis)).max(1) as usize;
        if grows && start.saturating_sub(1) + span > n_main { return true; }
    }
    false
}

/// Places a grid's items as CSS does (`grid_place`). A grid that grows
/// columns first takes enough for its items' given columns and spans (CSS's
/// implicit grid); otherwise, as in the verified assignment, an item's span
/// is clamped to the columns and a given column moved back until it fits.
fn place_css_grid<T: Solve + ?Sized>(tree: &mut T, grid: T::NodeId, n_main: usize, main_tracks: Lu, main_axis: Axis, backfill: bool) {
    let mut columns = n_main.max(1);
    if grows_columns(tree, grid, main_axis) {
        let mut next = tree.first_child(grid);
        while let Some(child) = next {
            next = tree.next_sibling(child);
            let params = tree.node_layout_params(child);
            if params.node.disabled || params.item.free_placement { continue; }
            let start = *params.item.grid_start.component(main_axis) as usize;
            columns = columns.max(start.saturating_sub(1) + (*params.item.grid_span.component(main_axis)).max(1) as usize);
        }
    }
    let main_tracks = if columns > n_main { Lu::count_wide(columns as u128) } else { main_tracks };
    let mut items = Vec::new();
    let mut ids = Vec::new();
    let mut next = tree.first_child(grid);
    while let Some(child) = next {
        next = tree.next_sibling(child);
        let params = tree.node_layout_params(child);
        if params.node.disabled || params.item.free_placement { continue; }
        let (start_main, start_cross) = (*params.item.grid_start.component(main_axis), *params.item.grid_start.component(main_axis.other()));
        let span_main = (*params.item.grid_span.component(main_axis)).max(1).min(columns as u16) as usize;
        let span_cross = (*params.item.grid_span.component(main_axis.other())).max(1) as usize;
        let main = (start_main != 0).then(|| (start_main as usize - 1).min(columns - span_main));
        let cross = (start_cross != 0).then(|| start_cross as usize - 1);
        items.push(grid_place::PlaceItem { main, cross, span_main, span_cross });
        ids.push(child);
    }
    let (positions, _, lines) = grid_place::place(&items, columns, backfill);
    for (child, (position, line)) in ids.into_iter().zip(positions) {
        tree.node_layout_data_mut(child).set_grid_cell::<RustFloat>(main_axis, Lu::count_wide(position as u128), Lu::count_wide(line as u128));
    }
    let [x, y] = grid_state::physical_pair(main_tracks, Lu::count_wide(lines as u128), main_axis == Y);
    tree.node_layout_data_mut(grid).set_grid_lines(Xy::new(x, y));
}

struct GridInput<'a, T: Solve + ?Sized> {
    tree: &'a mut T,
    parent: T::NodeId,
    main: Axis,
}

impl<T: Solve + ?Sized> grid_sparse::InputModel for GridInput<'_, T> {
    type Id = T::NodeId;
}

impl<T: Solve + ?Sized> grid_sparse::Inputs for GridInput<'_, T> {
    #[inline]
    fn inspect(&self, child: Self::Id) -> (Option<Self::Id>, Option<(u16, u16)>) {
        let next = self.tree.next_sibling(child);
        let item = self.tree.node_layout_params(child);
        (next, grid_state::assignment_item(item.node.disabled, item.item.free_placement, item.item.grid_span.x, item.item.grid_span.y, item.item.grid_start.x, item.item.grid_start.y, self.main == Y))
    }

    #[inline]
    fn publish(&mut self, child: Self::Id, (line, position): (u128, usize)) {
        self.tree.node_layout_data_mut(child).set_grid_cell::<RustFloat>(self.main, Lu::count_wide(position as u128), Lu::count_wide(line as u128));
    }

    #[inline]
    fn explicit(&self, child: Self::Id) -> Option<(u16, u16, u16, u16)> {
        let item = self.tree.node_layout_params(child);
        grid_state::explicit_item(item.node.disabled, item.item.free_placement, item.item.grid_span.x, item.item.grid_span.y, item.item.grid_start.x, item.item.grid_start.y, self.main == Y)
    }
}

impl<T: Solve + ?Sized> grid_search::GridBuffers for GridInput<'_, T> {
    #[inline]
    fn first_child(&self) -> Option<Self::Id> {
        self.tree.first_child(self.parent)
    }

    #[inline]
    fn take_bitmap(&mut self) -> Vec<u64> {
        RustVec::take(&mut self.tree.layout_data().occupied_scratch)
    }

    #[inline]
    fn return_bitmap(&mut self, words: Vec<u64>) {
        self.tree.layout_data().occupied_scratch = words;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{Rng, SeedableRng, rngs::StdRng};

    #[test]
    fn sizing_worklist_preserves_slot_bits_ranks_and_callback_order() {
        #[derive(Clone)]
        struct DependencyTree {
            params: [LayoutParams; 4],
            nodes: [NodeLayoutData; 4],
            layout: LayoutData<usize>,
            measurements: Vec<(usize, measurement::Request)>,
            warnings: Vec<LayoutWarning<usize>>,
        }

        impl Kernel for DependencyTree {
            type NodeId = usize;
            fn root(&self) -> usize { 0 }
            fn parent(&self, id: usize) -> Option<usize> { [None, Some(0), Some(0), Some(2)][id] }
            fn first_child(&self, id: usize) -> Option<usize> { [Some(1), None, Some(3), None][id] }
            fn next_sibling(&self, id: usize) -> Option<usize> { [None, Some(2), None, None][id] }
            fn node_layout_params(&self, id: usize) -> &LayoutParams { &self.params[id] }
            fn node_layout_data(&self, id: usize) -> &NodeLayoutData { &self.nodes[id] }
            fn node_layout_data_mut(&mut self, id: usize) -> &mut NodeLayoutData { &mut self.nodes[id] }
            fn layout_data(&mut self) -> &mut LayoutData<usize> { &mut self.layout }
            fn write_output_rect(&mut self, _: usize, _: XyRect, _: XyRect) {}
            fn measure_content(&mut self, id: usize, input: ContentMeasureInput) -> Xy<Lu> {
                self.measurements.push((id, input.into()));
                Xy::new(Lu::from_px(6.25), Lu::from_px(9.5))
            }
            fn layout_warning(&mut self, warning: LayoutWarning<usize>) { self.warnings.push(warning); }
        }

        for children_layout in [
            ChildrenLayout::Free,
            ChildrenLayout::Sequence { axis: X, arrange: Arrange::Start, spacing: Lu::from_px(1.25), lines: None },
            ChildrenLayout::Sequence { axis: X, arrange: Arrange::Start, spacing: Lu::px(2), lines: Some(crate::declarations::Lines::new(Lu::ONE)) },
            ChildrenLayout::Grid { main_axis: X, columns: MainAxisCellSize::Width(Lu::px(14)), spacing_x: Lu::ONE, spacing_y: Lu::px(2), backfill: true, lanes: false },
        ] {
            let mut tree = DependencyTree {
                params: [
                    LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::FitContent), ..LayoutParams::DEFAULT.rules }, layout: ChildrenParams { arrangement: children_layout, ..LayoutParams::DEFAULT.layout }, ..LayoutParams::DEFAULT },
                    LayoutParams {
                        rules: BoxRules { size: Xy::new(Size::AspectRatio(Factor::whole(2)), Size::FitContent), ..LayoutParams::DEFAULT.rules },
                        measure: Measure { custom: ContentMeasure::HeightForWidth, ..LayoutParams::DEFAULT.measure },
                        ..LayoutParams::DEFAULT
                    },
                    LayoutParams {
                        rules: BoxRules { size: Xy::new_symm(Size::FitContent), ..LayoutParams::DEFAULT.rules },
                        layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
                        ..LayoutParams::DEFAULT
                    },
                    LayoutParams {
                        rules: BoxRules { size: Xy::new_symm(Size::FitContent), ..LayoutParams::DEFAULT.rules },
                        measure: Measure { custom: ContentMeasure::Independent, ..LayoutParams::DEFAULT.measure },
                        ..LayoutParams::DEFAULT
                    },
                ],
                nodes: [NodeLayoutData::new(); 4],
                layout: LayoutData::new(),
                measurements: Vec::new(),
                warnings: Vec::new(),
            };
            tree.layout.window_size = Xy::new_symm(Lu::px(100));
            tree.prepare(0);
            let mut spill = tree.clone();
            for node in 0..tree.nodes.len() {
                for axis in [X, Y] {
                    let slot = Slot { node, axis, kind: Kind::Final };
                    let entry = cycle_rules::enter(tree.nodes[node].flags.check_state(axis, Kind::Final));
                    tree.solve_slot(node, axis, Kind::Final);
                    let _ = sizing_stack::drive_spill(NativeSizing { tree: &mut spill }, sizing_request(slot));
                    if matches!(entry, Entry::Compute | Entry::CheckIntrinsic) {
                        for tree in [&mut tree, &mut spill] {
                            tree.request_dependencies(slot, &mut |tree, dependency| {
                                assert_eq!(tree.nodes[dependency.node].flags.check_state(dependency.axis, dependency.kind), SOLVED);
                            });
                        }
                    }
                }
            }
            for (recursive, explicit) in tree.nodes.iter().zip(&spill.nodes) {
                assert_eq!(recursive.values.map(Lu::to_bits), explicit.values.map(Lu::to_bits));
                assert_eq!(recursive.flags, explicit.flags);
                assert_eq!(recursive.parent_flow, explicit.parent_flow);
                
            }
            assert!(!tree.measurements.is_empty());
            assert!(tree.warnings.iter().any(|w| matches!(w, LayoutWarning::Cycle { .. })));
            assert_eq!(tree.measurements, spill.measurements);
            assert_eq!(tree.warnings, spill.warnings);
        }
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn deep_intrinsic_layout_fits_a_small_native_stack() {
        std::thread::Builder::new().stack_size(256 * 1024).spawn(|| {
            let mut tree: LayoutTree = LayoutTree::new();
            let root = tree.root();
            let branch = LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::FitContent), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT };
            tree.update_node_params(&root, branch).unwrap();
            let mut parent = root.clone();
            for _ in 0..4096 {
                parent = tree.add_node(&parent, branch).unwrap().into();
            }
            let leaf = tree.add_node(&parent, LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(17)), Size::Pixels(Lu::px(11))), ..LayoutParams::DEFAULT.rules },
                ..LayoutParams::DEFAULT
            }).unwrap();
            tree.solve_layout(Xy::new_symm(Lu::px(100))).unwrap();
            let bounds = tree.layout(&root).unwrap();
            assert_eq!([X, Y].map(|axis| bounds[axis][1] - bounds[axis][0]), [Lu::px(17), Lu::px(11)]);
            assert_eq!(tree.layout(&leaf).unwrap(), bounds);
        }).unwrap().join().unwrap();
    }

    #[test]
    fn fixed_leaf_reset_restores_both_slots_and_discards_parent_flow() {
        let params = LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::ZERO), Size::Pixels(Lu::px(12))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT };
        let mut prepared = NodeLayoutData::new();
        assert!(prepare_nodes::seed_pixels::<RustFloat>(&mut prepared, &params, None));
        let mut leaf = NodeLayoutData::new();
        leaf.reset_fixed_leaf(prepared);

        for kind in [Kind::Regular, Kind::Final] {
            let slot = slot_index(X, kind);
            leaf.values[slot] = Lu::px(7);
            leaf.reset_fixed_leaf(prepared);
            assert_eq!(leaf.values[slot], prepared.values[slot]);
        }
        leaf.set_grid_cell::<RustFloat>(X, Lu::px(3), Lu::ONE);
        leaf.reset_fixed_leaf(prepared);
        assert_eq!(leaf.parent_flow, [0; 2]);
        leaf.flags.0 |= NodeFlags::WRAP_LINE_START;
        leaf.reset_fixed_leaf(prepared);
        assert!(!leaf.flags.starts_wrap_line());
    }

    #[test]
    fn cyclic_width_grid_rebuilds_track_state_after_an_append() {
        let window = Xy::new(Lu::px(100), Lu::px(100));
        let mut tree = LayoutTree::<()>::new();
        let grid = tree.add_node(&tree.root(), LayoutParams {
            rules: BoxRules { size: Xy::new(Size::AspectRatio(Factor::whole(2)), Size::FitContent), min: Xy::new(None, Some(Size::Pixels(Lu::px(20)))), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams {
                arrangement: ChildrenLayout::Grid {
                    columns: MainAxisCellSize::Width(Lu::px(12)), main_axis: X,
                    spacing_x: Lu::ZERO, spacing_y: Lu::ZERO, backfill: true, lanes: false
                },
                ..LayoutParams::DEFAULT.layout
            },
            item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
            ..LayoutParams::DEFAULT
        }).unwrap();
        let item = LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(5)), Size::Pixels(Lu::px(30))), ..LayoutParams::DEFAULT.rules },
            item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
            ..LayoutParams::DEFAULT
        };
        let wide = tree.add_node(&grid, LayoutParams { item: ItemParams { grid_span: Xy::new(2, 1), ..item.item }, ..item }).unwrap();
        let same_row = tree.add_node(&grid, item).unwrap();
        tree.solve_layout(window).unwrap();
        assert!(tree.warnings().iter().any(|warning| matches!(warning, LayoutWarning::Cycle { .. })));
        assert_eq!(tree.layout(&grid).unwrap(), Xy::new([Lu::ZERO, Lu::px(40)], [Lu::ZERO, Lu::px(20)]));
        let new_row = tree.add_node(&grid, item).unwrap();
        let mut full = tree.clone();
        full.invalidate();
        full.solve_layout(window).unwrap();
        assert!(matches!(tree.solve_layout(window), Ok(_)));
        for node in [&grid, &wide, &same_row, &new_row] {
            assert_eq!(tree.layout(node).unwrap(), full.layout(&full.node_id(node.key())).unwrap());
        }
        // X asks for Y while its grid has only its fresh, provisional counts.
        // The completed X slot subsequently assigns the third child to row two.
        assert_eq!(tree.layout(&grid).unwrap(), Xy::new([Lu::ZERO, Lu::px(40)], [Lu::ZERO, Lu::px(20)]));
        assert_eq!(tree.layout(&new_row).unwrap(), Xy::new([Lu::ZERO, Lu::px(5)], [Lu::px(10), Lu::px(40)]));
    }

    #[test]
    fn fill_interval_preserves_content_and_bound_precedence() {
        let bounds = [None, Some(Lu::px(-5)), Some(Lu::ZERO), Some(Lu::px(3)), Some(Lu::NEG_INFINITY), Some(Lu::INFINITY)];
        for content in bounds {
            for min in bounds {
                for max in bounds {
                    for capped in [false, true] {
                        let fill = FillChild::new(content, min, max, capped, crate::Factor::ONE);
                        for target in [Lu::px(-7), Lu::ZERO, Lu::from_px(2.5), Lu::px(8), Lu::NEG_INFINITY, Lu::INFINITY] {
                            let raw = match content {
                                Some(content) if capped => content.min(target),
                                Some(content) => content.max(target),
                                None => target,
                            };
                            assert_eq!(fill.size(target), clamp(raw, min, max));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn packed_fill_constraints_keep_the_sibling_sum_order() {
        // At share 1 the violations are [1e8, 0.5, -1e8, 0.25]. In sibling order
        // they sum to 0.25 and the minima freeze. A pairwise SIMD sum gives zero.
        let px = Lu::from_px;
        let weight = crate::Factor::from_f64;
        let mut fills = [
            FillChild::new(None, Some(px(2e8)), None, false, weight(1e8)),
            FillChild::new(None, Some(px(1.5)), None, false, crate::Factor::ONE),
            FillChild::new(None, None, Some(Lu::ZERO), false, weight(1e8)),
            FillChild::new(None, Some(px(1.25)), None, false, crate::Factor::ONE),
        ];
        assert_eq!(resolve_fill_share(&mut fills, px(2e8), weight(2e8), Some(crate::Factor::ONE)), crate::Factor::ZERO);
    }

    #[test]
    fn spilled_fill_constraints_preserve_child_order_and_share() {
        let mut tree: LayoutTree = LayoutTree::new();
        let root = tree.root();
        tree.update_node_params(&root, LayoutParams {
            layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { arrange: Arrange::Start, axis: X, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
            ..LayoutParams::DEFAULT
        }).unwrap();
        let mut children = Vec::new();
        for i in 0..12 {
            let minimum = if i == 0 { Lu::px(16) } else { Lu::ONE };
            children.push(tree.add_node(&root, LayoutParams {
                rules: BoxRules { min: Xy::new(Some(Size::Pixels(minimum)), None), ..LayoutParams::DEFAULT.rules },
                ..LayoutParams::DEFAULT
            }).unwrap());
        }
        children.push(tree.add_node(&root, LayoutParams::DEFAULT).unwrap());

        tree.solve_layout(Xy::new(Lu::px(112), Lu::px(40))).unwrap();
        let mut left = Lu::ZERO;
        for (i, child) in children.iter().enumerate() {
            let right = left + if i == 0 { Lu::px(16) } else { Lu::px(8) };
            assert_eq!(tree.layout(child).unwrap().x, [left, right]);
            left = right;
        }
        assert!(tree.solved_data().fills_scratch.is_empty());
        assert!(tree.solved_data().fills_scratch.capacity() >= 12);
    }

    #[test]
    fn grid_fill_leaves_match_ordinary_traversal() {
        for axis in [X, Y] {
            for spacing in [Lu::from_px(2.25), Lu::from_px(-0.75), Lu::INFINITY] {
                for mixed in [false, true] {
                    let run = |force_ordinary: bool| {
                        let mut tree: LayoutTree = LayoutTree::new();
                        let grid = tree.add_node(&tree.root(), LayoutParams {
                            rules: BoxRules { size: Xy::new(Size::Frac(Factor::from_f64(0.75)), Size::Fill), padding: Xy::new([Lu::from_px(2.75), Lu::from_px(1.5)], [Lu::ZERO, Lu::px(3)]), ..LayoutParams::DEFAULT.rules },
                            layout: ChildrenParams {
                                arrangement: ChildrenLayout::Grid {
                                    columns: MainAxisCellSize::Count(3), spacing_x: spacing, spacing_y: Lu::from_px(1.25),
                                    main_axis: axis, backfill: false, lanes: false
                                },
                                ..LayoutParams::DEFAULT.layout
                            },
                            ..LayoutParams::DEFAULT
                        }).unwrap();
                        // A free guard bypasses the bulk path without taking a grid cell.
                        tree.add_node(&grid, LayoutParams {
                            rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::ONE)), ..LayoutParams::DEFAULT.rules },
                            item: ItemParams { free_placement: true, ..LayoutParams::DEFAULT.item },
                            node: NodeParams { disabled: !force_ordinary, ..LayoutParams::DEFAULT.node },
                            ..LayoutParams::DEFAULT
                        }).unwrap();
                        let mut nodes = Vec::new();
                        for i in 0..6 {
                            let mut p = LayoutParams {
                                item: ItemParams { grid_span: Xy::new(i % 2 + 1, i), margin: Xy::new([Margin::px(Lu::from_px(-0.375)).unwrap(), Margin::px(Lu::from_px(2.25)).unwrap()], [Margin::ZERO, Margin::ZERO]), ..LayoutParams::DEFAULT.item },
                                ..LayoutParams::DEFAULT
                            };
                            if mixed && i == 3 { p.rules.min.y = Some(Size::Pixels(Lu::px(11))); }
                            nodes.push(tree.add_node(&grid, p).unwrap());
                        }
                        tree.solve_layout(Xy::new(Lu::from_px(139.5), Lu::from_px(91.25))).unwrap();
                        let slots = nodes.iter().map(|n| {
                            let d = *tree.solved(n.key());
                            let rect = tree.layout(n).unwrap();
                            (d.values.map(Lu::to_bits), d.flags, rect.x.map(Lu::to_bits), rect.y.map(Lu::to_bits))
                        }).collect::<Vec<_>>();
                        let warnings = tree.warnings().iter().cloned()
                            .map(|warning| warning.map_node(|id| id.key())).collect::<Vec<_>>();
                        (slots, warnings)
                    };
                    assert_eq!(run(false), run(true));
                }
            }
        }
    }

    #[test]
    fn cross_axis_pixel_fit_tracks_in_flow_children() {
        for main in [X, Y] {
            let axis = main.other();
            let mut tree: LayoutTree = LayoutTree::new();
            let mut stack = LayoutParams {
                measure: Measure { image: Some(Xy::new_symm(Lu::px(9))), ..LayoutParams::DEFAULT.measure },
                layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: main, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
                ..LayoutParams::DEFAULT
            };
            stack.rules.size[axis] = Size::FitContent;
            stack.rules.padding[axis] = [Lu::from_px(1.5), Lu::px(2)];
            let parent = tree.add_node(&tree.root(), stack).unwrap();
            let mut item = LayoutParams::DEFAULT;
            item.rules.size[axis] = Size::Pixels(Lu::from_px(17.5));
            item.item.margin[axis] = [Margin::px(Lu::px(3)).unwrap(), Margin::px(-Lu::ONE).unwrap()];
            let child = tree.add_node(&parent, item).unwrap();
            for (disabled, free_placement) in [(true, false), (false, true)] {
                tree.add_node(&parent, LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::px(100))), ..item.rules }, item: ItemParams { free_placement, ..item.item }, node: NodeParams { disabled, ..item.node }, ..item }).unwrap();
            }
            let window = Xy::new_symm(Lu::px(100));
            let slot = slot_index(axis, Kind::Regular);
            tree.solve_layout(window).unwrap();
            assert_eq!(tree.solved(parent.key()).values[slot], Lu::px(23));

            // Later frames check the published extent.
            let extent = |tree: &LayoutTree| { let edges = tree.layout(&parent).unwrap()[axis]; edges[1] - edges[0] };
            item.rules.max[axis] = Some(Size::Pixels(Lu::px(10)));
            tree.update_node_params(&child, item).unwrap();
            tree.solve_layout(window).unwrap();
            assert_eq!(extent(&tree), Lu::from_px(15.5));

            tree.remove(&child).unwrap();
            tree.solve_layout(window).unwrap();
            assert_eq!(extent(&tree), Lu::from_px(12.5));
        }
    }

    #[test]
    fn cross_axis_pixel_fit_matches_the_general_path_at_float_edges() {
        for (pixels, margin, padding, image) in [
            (Lu::ZERO, Margin::ZERO, [Lu::ZERO; 2], Lu::ZERO),
            (Lu::INFINITY, Margin::px(Lu::px(-3)).unwrap(), [Lu::HALF, Lu::ONE], Lu::ZERO),
            (-Lu::MAX, Margin::px(-Lu::MAX).unwrap(), [Lu::MAX; 2], Lu::NEG_INFINITY),
        ] {
            let solve = |text| {
                let mut tree: LayoutTree = LayoutTree::new();
                let parent = tree.add_node(&tree.root(), LayoutParams {
                    rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), padding: Xy::new([Lu::ZERO; 2], padding), ..LayoutParams::DEFAULT.rules },
                    measure: Measure { image: Some(Xy::new(Lu::ZERO, image)), text, ..LayoutParams::DEFAULT.measure },
                    layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: X, arrange: Arrange::Start, spacing: Lu::px(3), lines: None }, ..LayoutParams::DEFAULT.layout },
                    ..LayoutParams::DEFAULT
                }).unwrap();
                tree.add_node(&parent, LayoutParams {
                    rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(pixels)), ..LayoutParams::DEFAULT.rules },
                    item: ItemParams { margin: Xy::new([Margin::ZERO; 2], [margin; 2]), ..LayoutParams::DEFAULT.item },
                    ..LayoutParams::DEFAULT
                }).unwrap();
                tree.solve_layout(Xy::new_symm(Lu::px(100))).unwrap();
                let data = tree.solved(parent.key());
                let warnings = tree.warnings().iter().cloned()
                    .map(|warning| warning.map_node(|id| id.key())).collect::<Vec<_>>();
                (data.values.map(Lu::to_bits), warnings)
            };
            // Fixed text measures zero here, and routes through ordinary intrinsic measurement.
            assert_eq!(solve(TextContent::None), solve(TextContent::Fixed));
        }
    }

    #[test]
    fn wrapped_fill_follows_its_line_after_structural_edits() {
        for axis in [X, Y] {
            let cross = axis.other();
            let mut tree: LayoutTree = LayoutTree::new();
            let mut wrap = LayoutParams {
                layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing: Lu::ZERO, lines: Some(crate::declarations::Lines::new(Lu::ZERO)) }, ..LayoutParams::DEFAULT.layout },
                ..LayoutParams::DEFAULT
            };
            wrap.rules.size[axis] = Size::Pixels(Lu::px(20));
            wrap.rules.size[cross] = Size::FitContent;
            let parent = tree.add_node(&tree.root(), wrap).unwrap();
            let mut item = LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::px(10))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT };
            item.rules.size[cross] = Size::Pixels(Lu::px(30));
            let fixed = tree.add_node(&parent, item).unwrap();
            item.rules.size[cross] = Size::Fill;
            item.item.margin[cross] = [Margin::px(Lu::from_px(2.5)).unwrap(), Margin::px(Lu::from_px(-0.5)).unwrap()];
            let fill = tree.add_node(&parent, item).unwrap();
            for (remove_fixed, expected) in [(false, Lu::px(28)), (true, Lu::ZERO)] {
                if remove_fixed {
                    // After the edit, check the published extent.
                    tree.remove(&fixed).unwrap();
                    tree.solve_layout(Xy::new_symm(Lu::px(100))).unwrap();
                    let edges = tree.layout(&fill).unwrap()[cross];
                    assert_eq!(edges[1] - edges[0], expected);
                    continue;
                }
                tree.solve_layout(Xy::new_symm(Lu::px(100))).unwrap();
                let data = tree.solved(fill.key());
                for kind in [Kind::Regular, Kind::Final] {
                    let index = slot_index(cross, kind);
                    assert_eq!(data.flags.check_state(cross, kind), SOLVED);
                    assert_eq!(data.values[index], expected);
                }
            }
        }
    }

    #[test]
    fn wrap_rebuild_clears_a_retained_childs_old_line_start() {
        for axis in [X, Y] {
            let cross = axis.other();
            let mut tree: LayoutTree = LayoutTree::new();
            let mut wrap = LayoutParams {
                layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis, arrange: Arrange::Start, spacing: Lu::px(2), lines: Some(crate::declarations::Lines::new(Lu::px(3))) }, ..LayoutParams::DEFAULT.layout },
                ..LayoutParams::DEFAULT
            };
            wrap.rules.size[axis] = Size::Pixels(Lu::px(20));
            wrap.rules.size[cross] = Size::FitContent;
            let parent = tree.add_node(&tree.root(), wrap).unwrap();
            let mut item = LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::px(9))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT };
            item.rules.size[cross] = Size::Pixels(Lu::px(4));
            let first = tree.add_node(&parent, item).unwrap();
            let second = tree.add_node(&parent, item).unwrap();
            let free = tree.add_node(&parent, LayoutParams { item: ItemParams { free_placement: true, ..item.item }, ..item }).unwrap();
            let disabled = tree.add_node(&parent, LayoutParams { node: NodeParams { disabled: true, ..item.node }, ..item }).unwrap();
            item.rules.size[cross] = Size::Pixels(Lu::px(8));
            let moved_up = tree.add_node(&parent, item).unwrap();
            tree.add_node(&moved_up, item).unwrap();
            let window = Xy::new_symm(Lu::px(120));
            tree.solve_layout(window).unwrap();
            assert!(tree.solved(moved_up.key()).flags.starts_wrap_line());
            assert_eq!(tree.solved(second.key()).wrap_line_metric(wrap_metrics::Metric::Cross), Lu::px(4));
            assert_eq!(tree.layout(&moved_up).unwrap()[cross][0] - tree.layout(&parent).unwrap()[cross][0], Lu::px(7));

            tree.remove(&first).unwrap();
            let mut full = tree.clone();
            full.invalidate();
            full.solve_layout(window).unwrap();
            tree.solve_layout(window).unwrap();
            // Compare the incremental view with a fresh capture of the clone.
            for id in [&second, &free, &moved_up] {
                assert_eq!(tree.layout(id).unwrap(), full.layout(&full.node_id(id.key())).unwrap());
            }
            assert_eq!(tree.layout(&disabled), Err(TreeError::LayoutUnavailable));
            assert_eq!(full.layout(&full.node_id(disabled.key())), Err(TreeError::LayoutUnavailable));
            assert_eq!(tree.layout(&moved_up).unwrap()[cross][0] - tree.layout(&parent).unwrap()[cross][0], Lu::ZERO);
            assert_eq!(tree.layout(&moved_up).unwrap()[axis][0] - tree.layout(&parent).unwrap()[axis][0], Lu::px(11));
        }
    }

    #[test]
    fn cyclic_wrap_does_not_overwrite_its_solved_cross_extent() {
        let mut tree: LayoutTree = LayoutTree::new();
        let root = tree.root();
        tree.update_node_params(&root, LayoutParams {
            rules: BoxRules { size: Xy::new(Size::FitContent, Size::Pixels(Lu::px(100))), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: X, arrange: Arrange::Start, spacing: Lu::ZERO, lines: Some(crate::declarations::Lines::new(Lu::ZERO)) }, ..LayoutParams::DEFAULT.layout },
            ..LayoutParams::DEFAULT
        }).unwrap();
        // X Fit -> first child's ratio -> its Final X bound -> the parent's
        // share. The second ratio then enters cross Flow while share is active.
        tree.add_node(&root, LayoutParams {
            rules: BoxRules { size: Xy::new_symm(Size::AspectRatio(Factor::ONE)), min: Xy::new(Some(Size::Fill), None), ..LayoutParams::DEFAULT.rules },
            ..LayoutParams::DEFAULT
        }).unwrap();
        tree.add_node(&root, LayoutParams {
            rules: BoxRules { size: Xy::new(Size::AspectRatio(Factor::ONE), Size::Fill), ..LayoutParams::DEFAULT.rules },
            ..LayoutParams::DEFAULT
        }).unwrap();
        tree.add_node(&root, LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Fill, Size::Pixels(Lu::px(50))), ..LayoutParams::DEFAULT.rules },
            ..LayoutParams::DEFAULT
        }).unwrap();
        let fill = tree.add_node(&root, LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Pixels(Lu::ZERO), Size::Fill), ..LayoutParams::DEFAULT.rules },
            ..LayoutParams::DEFAULT
        }).unwrap();
        let window = Xy::new_symm(Lu::px(120));
        tree.solve_layout(window).unwrap();
        assert!(tree.warnings().iter().any(|warning| matches!(warning, LayoutWarning::Cycle { .. })));
        let [start, end] = tree.layout(&fill).unwrap().y;
        assert_eq!(end - start, Lu::px(50));

        let extra = tree.add_node(&root, LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Pixels(Lu::ZERO), Size::Pixels(Lu::px(64))), ..LayoutParams::DEFAULT.rules },
            ..LayoutParams::DEFAULT
        }).unwrap();
        for (remove, height) in [(false, Lu::px(64)), (true, Lu::px(50))] {
            if remove { tree.remove(&extra).unwrap(); }
            let mut full = tree.clone();
            full.invalidate();
            full.solve_layout(window).unwrap();
            assert!(matches!(tree.solve_layout(window), Ok(_)));
            for id in tree.children(&root).unwrap() {
                let actual = tree.layout(&id).unwrap();
                let expected = full.layout(&full.node_id(id.key())).unwrap();
                assert_eq!(actual.x.map(Lu::to_bits), expected.x.map(Lu::to_bits));
                assert_eq!(actual.y.map(Lu::to_bits), expected.y.map(Lu::to_bits));
            }
            let [start, end] = tree.layout(&fill).unwrap().y;
            assert_eq!(end - start, height);
        }
    }

    #[test]
    fn fixed_stack_extent_seeds_fraction_and_ratio() {
        for main in [X, Y] {
            let cross = main.other();
            let mut tree: LayoutTree = LayoutTree::new();
            let mut stack = LayoutParams {
                layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: main, arrange: Arrange::Start, spacing: Lu::px(3), lines: None }, ..LayoutParams::DEFAULT.layout },
                ..LayoutParams::DEFAULT
            };
            stack.rules.size[cross] = Size::Pixels(Lu::px(100));
            stack.rules.padding[cross] = [Lu::px(4), Lu::px(8)];
            let parent = tree.add_node(&tree.root(), stack).unwrap();
            let mut leaf = LayoutParams::DEFAULT;
            leaf.rules.size[cross] = Size::Frac(Factor::HALF);
            leaf.rules.size[main] = Size::AspectRatio(Factor::whole(2));
            let id = tree.add_node(&parent, leaf).unwrap();
            let window = Xy::new_symm(Lu::px(100));
            tree.solve_layout(window).unwrap();
            let data = tree.solved(id.key());
            let ratio = |size: Lu| if main == X { size * Lu::px(2) } else { size / Lu::px(2) };
            for (axis, size) in [(cross, Lu::px(44)), (main, ratio(Lu::px(44)))] {
                for kind in [Kind::Regular, Kind::Final] {
                    let index = slot_index(axis, kind);
                    assert_eq!(data.flags.check_state(axis, kind), SOLVED);
                    assert_eq!(data.values[index], size);
                }
            }
            stack.rules.size[cross] = Size::Pixels(Lu::px(128));
            tree.update_node_params(&parent, stack).unwrap();
            tree.solve_layout(window).unwrap();
            let edges = tree.layout(&id).unwrap()[main];
            assert_eq!(edges[1] - edges[0], ratio(Lu::px(58)));
        }
    }

    #[test]
    fn main_axis_pixel_fit_preserves_sum_order_before_gaps_and_padding() {
        let mut tree: LayoutTree = LayoutTree::new();
        let parent = tree.add_node(&tree.root(), LayoutParams {
            rules: BoxRules { size: Xy::new(Size::FitContent, Size::Pixels(Lu::px(8))), padding: Xy::new([Lu::ONE, Lu::px(2)], [Lu::ZERO; 2]), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: X, arrange: Arrange::Start, spacing: Lu::from_px(0.25), lines: None }, ..LayoutParams::DEFAULT.layout },
            ..LayoutParams::DEFAULT
        }).unwrap();
        for width in [Lu::px(100_000_000), Lu::ONE, Lu::px(-100_000_000), Lu::from_px(2.5)] {
            tree.add_node(&parent, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(width), Size::Fill), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
        }
        tree.solve_layout(Xy::new_symm(Lu::px(100))).unwrap();
        let data = tree.solved(parent.key());
        // The children sum in layout units, exactly (`FRAMEWORK.md` §7): 1e8
        // + 1 - 1e8 + 2.5 is 3.5, with three gaps of 0.25 and 3 of padding.
        // (A float sum in this order loses the 1 and gave 6.25.)
        assert_eq!(data.values[slot_index(X, Kind::Regular)], Lu::from_px(7.25));
    }

    #[test]
    fn fill_redistributes_space_after_the_last_constraint_freezes() {
        let mut tree: LayoutTree = LayoutTree::new();
        let root = tree.root();
        tree.update_node_params(&root, LayoutParams {
            layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { arrange: Arrange::Start, axis: X, spacing: Lu::ZERO, lines: None }, ..LayoutParams::DEFAULT.layout },
            ..LayoutParams::DEFAULT
        }).unwrap();
        let constrained = tree.add_node(&root, LayoutParams {
            rules: BoxRules { min: Xy::new(Some(Size::Pixels(Lu::px(80))), None), ..LayoutParams::DEFAULT.rules },
            ..LayoutParams::DEFAULT
        }).unwrap();
        let unconstrained = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();

        tree.solve_layout(Xy::new(Lu::px(100), Lu::px(100))).unwrap();
        assert_eq!(tree.layout(&constrained).unwrap().x, [Lu::ZERO, Lu::px(80)]);
        assert_eq!(tree.layout(&unconstrained).unwrap().x, [Lu::px(80), Lu::px(100)]);
        let bounded = tree.solved(constrained.key());
        assert_eq!(bounded.values[slot_index(X, Kind::Regular)], Lu::px(20));
    }

    #[test]
    fn grids_preserve_large_track_counts_and_cell_coordinates() {
        for main in [X, Y] {
            let cross = main.other();
            for backfill in [true, false] {
                for count in [65_535, 65_536, 65_537] {
                    let mut tree = LayoutTree::<()>::new();
                    let root = tree.root();
                    tree.update_node_params(&root, LayoutParams {
                        layout: ChildrenParams {
                            arrangement: ChildrenLayout::Grid {
                                columns: MainAxisCellSize::Count(count), main_axis: main, backfill,
                                spacing_x: Lu::ZERO, spacing_y: Lu::ZERO, lanes: false,
                            },
                            ..LayoutParams::DEFAULT.layout
                        },
                        ..LayoutParams::DEFAULT
                    }).unwrap();
                    let mut item = LayoutParams::DEFAULT;
                    item.item.grid_span[main] = u16::MAX;
                    tree.add_node(&root, item).unwrap();
                    let second = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
                    let third = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
                    let mut window = Xy::new_symm(if count == 65_537 { Lu::ONE } else { Lu::px(2) });
                    window[main] = Lu::px(count as i32);
                    tree.solve_layout(window).unwrap();
                    for (index, id) in [(65_535, second), (65_536, third)] {
                        let (col, row) = (Lu::px((index % count) as i32), Lu::px((index / count) as i32));
                        assert_eq!(tree.layout(&id).unwrap()[main], [col, col + Lu::ONE]);
                        assert_eq!(tree.layout(&id).unwrap()[cross], [row, row + Lu::ONE]);
                    }
                }
                let mut tree = LayoutTree::<()>::new();
                let root = tree.root();
                tree.update_node_params(&root, LayoutParams {
                    layout: ChildrenParams {
                        arrangement: ChildrenLayout::Grid {
                            columns: MainAxisCellSize::Count(1), main_axis: main, backfill,
                            spacing_x: Lu::ZERO, spacing_y: Lu::ZERO, lanes: false,
                        },
                        ..LayoutParams::DEFAULT.layout
                    },
                    ..LayoutParams::DEFAULT
                }).unwrap();
                let mut item = LayoutParams::DEFAULT;
                item.item.grid_span[cross] = u16::MAX;
                tree.add_node(&root, item).unwrap();
                let second = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
                let third = tree.add_node(&root, LayoutParams::DEFAULT).unwrap();
                let mut window = Xy::new_symm(Lu::ONE);
                window[cross] = Lu::px(65537);
                tree.solve_layout(window).unwrap();
                assert_eq!(tree.layout(&second).unwrap()[cross], [Lu::px(65535), Lu::px(65536)]);
                assert_eq!(tree.layout(&third).unwrap()[cross], [Lu::px(65536), Lu::px(65537)]);
            }
        }
    }

    #[test]
    fn width_grid_reflows_one_unit_below_the_track_width() {
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        let window = Xy::new(Lu::px(16777216), Lu::px(20));
        let grid = |track_width| LayoutParams {
            layout: ChildrenParams {
                arrangement: ChildrenLayout::Grid {
                    columns: MainAxisCellSize::Width(track_width), main_axis: X, backfill: false,
                    spacing_x: Lu::ZERO, spacing_y: Lu::ZERO, lanes: false,
                },
                ..LayoutParams::DEFAULT.layout
            },
            ..LayoutParams::DEFAULT
        };
        let container = tree.add_node(&root, grid(Lu::ONE)).unwrap();
        let mut item = LayoutParams::DEFAULT;
        item.item.grid_span.x = u16::MAX;
        for _ in 0..256 { tree.add_node(&container, item).unwrap(); }
        item.item.grid_span.x = 257;
        let last = tree.add_node(&container, item).unwrap();
        // Keep the localized width change below the incremental queue's full-solve crossover.
        for _ in 0..2048 {
            tree.add_node(&root, LayoutParams { rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::ONE)), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
        }
        tree.solve_layout(window).unwrap();
        assert_eq!(tree.layout(&last).unwrap().y, [Lu::px(10), Lu::px(20)]);
        // One layout unit narrower: 2^24 px now holds 256 more columns.
        tree.update_node_params(&container, grid(Lu::ONE - Lu::ONE / Lu::px(65536))).unwrap();
        assert!(matches!(tree.solve_layout(window), Ok(_)));
        let incremental = tree.layout(&last).unwrap();
        assert_eq!(incremental.y, [Lu::ZERO, Lu::px(20)]);
        tree.invalidate();
        tree.solve_layout(window).unwrap();
        assert_eq!(tree.layout(&last).unwrap(), incremental);
    }

    #[test]
    fn sparse_wide_grids_keep_the_full_track_count_without_allocating_unused_columns() {
        for backfill in [true, false] {
            for (columns, count) in [
                (MainAxisCellSize::Count(u32::MAX), Lu::count_wide(u128::from(u32::MAX))),
                // As many columns as the units' range allows.
                (MainAxisCellSize::Width(Lu::ONE), Lu::count_wide(1 << 46)),
            ] {
                let mut tree = LayoutTree::<()>::new();
                let root = tree.root();
                tree.update_node_params(&root, LayoutParams {
                    layout: ChildrenParams {
                        arrangement: ChildrenLayout::Grid {
                            columns, main_axis: X, backfill, spacing_x: Lu::ZERO, spacing_y: Lu::ZERO, lanes: false,
                        },
                        ..LayoutParams::DEFAULT.layout
                    },
                    ..LayoutParams::DEFAULT
                }).unwrap();
                let mut item = LayoutParams::DEFAULT;
                item.item.grid_span = Xy::new(5, 3);
                let a = tree.add_node(&root, item).unwrap();
                item.item.grid_span = Xy::new(2, 7);
                let b = tree.add_node(&root, item).unwrap();
                tree.solve_layout(Xy::new(count, Lu::px(7))).unwrap();
                assert_eq!(tree.layout(&a).unwrap(), Xy::new([Lu::ZERO, Lu::px(5)], [Lu::ZERO, Lu::px(3)]));
                assert_eq!(tree.layout(&b).unwrap(), Xy::new([Lu::px(5), Lu::px(7)], [Lu::ZERO, Lu::px(7)]));
                assert_eq!(tree.solved_data().occupied_scratch.capacity(), 0);
            }
        }
    }

    #[test]
    fn wide_tall_grid_uses_sparse_occupancy() {
        let span = u16::MAX;
        for main in [X, Y] {
            for backfill in [true, false] {
                let mut tree = LayoutTree::<()>::new();
                let root = tree.root();
                tree.update_node_params(&root, LayoutParams {
                    layout: ChildrenParams {
                        arrangement: ChildrenLayout::Grid {
                            columns: MainAxisCellSize::Count(400_000), main_axis: main, backfill,
                            spacing_x: Lu::ZERO, spacing_y: Lu::ZERO, lanes: false,
                        },
                        ..LayoutParams::DEFAULT.layout
                    },
                    ..LayoutParams::DEFAULT
                }).unwrap();
                let mut ids = Vec::new();
                for _ in 0..7 {
                    ids.push(tree.add_node(&root, LayoutParams {
                        item: ItemParams { grid_span: Xy::new_symm(span), ..LayoutParams::DEFAULT.item },
                        ..LayoutParams::DEFAULT
                    }).unwrap());
                }
                let mut window = Xy::new_symm(Lu::px(2) * Lu::px(i32::from(span)));
                window[main] = Lu::px(400000);
                tree.solve_layout(window).unwrap();
                assert_eq!(tree.solved_data().occupied_scratch.capacity(), 0);
                for (index, id) in ids.into_iter().enumerate() {
                    let span = Lu::px(i32::from(span));
                    let col = Lu::px((index % 6) as i32) * span;
                    let row = Lu::px((index / 6) as i32) * span;
                    assert_eq!(tree.layout(&id).unwrap()[main], [col, col + span]);
                    assert_eq!(tree.layout(&id).unwrap()[main.other()], [row, row + span]);
                }
            }
        }
    }

    #[test]
    fn packed_grid_matches_cell_by_cell_search() {
        let mut rng = StdRng::seed_from_u64(314);
        for columns in [1_usize, 12, 63, 64, 65, 97, 129, 257] {
            let words_per_line = grid_state::row_stride(columns);
            for backfill in [false, true] {
                let mut packed = Vec::new();
                let mut sparse = Vec::new();
                let mut sparse_cursor = grid_sparse::new_cursor();
                let mut cells = Vec::<Vec<bool>>::new();
                let mut cursor = (0, 0);
                let mut placements = Vec::new();
                for child in 0..150 {
                    let height = rng.random_range(1..=8);
                    let width = match child % 4 {
                        0 => rng.random_range(1..=columns),
                        _ => rng.random_range(1..=columns.min(7)),
                    };
                    let (mut line, mut pos) = cursor;
                    loop {
                        if pos + width > columns {
                            line += 1;
                            pos = 0;
                        }
                        let blocked = cells.iter().skip(line).take(height)
                            .any(|row| row[pos..pos + width].contains(&true));
                        if ! blocked {
                            break;
                        }
                        pos += 1;
                    }

                    assert_eq!(
                        find_grid_cell(&packed, columns, words_per_line, cells.len(), cursor, height, width),
                        (line, pos),
                        "columns={columns} backfill={backfill} cursor={cursor:?} span={width}x{height}",
                    );
                    assert_eq!(
                        sparse_cursor.place(&mut sparse, columns, height as u16, width, backfill),
                        (line as u128, pos),
                        "columns={columns} backfill={backfill} cursor={cursor:?} span={width}x{height}",
                    );
                    placements.push((line, pos, height, width));
                    let end = line + height;
                    if end > cells.len() {
                        cells.resize_with(end, || vec![false; columns]);
                        packed.resize(end * words_per_line, 0);
                    }
                    for row in &mut cells[line..end] {
                        row[pos..pos + width].fill(true);
                    }
                    let words = &mut packed[line * words_per_line..end * words_per_line];
                    grid_search::occupy_span(words, words_per_line, pos, width);
                    if ! backfill {
                        cursor = (line, pos + width);
                    }
                }
                check_grid_layout(columns, cells.len(), backfill, &placements);
            }
        }
    }

    fn check_grid_layout(columns: usize, rows: usize, backfill: bool, placements: &[(usize, usize, usize, usize)]) {
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        tree.update_node_params(&root, LayoutParams {
            layout: ChildrenParams {
                arrangement: ChildrenLayout::Grid {
                    columns: MainAxisCellSize::Count(columns as u32),
                    main_axis: X, backfill, spacing_x: Lu::ZERO, spacing_y: Lu::ZERO, lanes: false,
                },
                ..LayoutParams::DEFAULT.layout
            },
            ..LayoutParams::DEFAULT
        }).unwrap();
        let ids: Vec<_> = placements.iter().map(|&(_, _, height, width)| tree.add_node(&root, LayoutParams {
            item: ItemParams { grid_span: Xy::new(width as u16, height as u16), ..LayoutParams::DEFAULT.item },
            ..LayoutParams::DEFAULT
        }).unwrap()).collect();
        tree.solve_layout(Xy::new(Lu::px(columns as i32), Lu::px(rows as i32))).unwrap();
        for (&(line, pos, height, width), id) in placements.iter().zip(ids) {
            let expected = Xy::new([Lu::px(pos as i32), Lu::px((pos + width) as i32)], [Lu::px(line as i32), Lu::px((line + height) as i32)]);
            assert_eq!(tree.layout(&id).unwrap(), expected);
        }
    }
}
