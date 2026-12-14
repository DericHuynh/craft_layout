//! The first view uses the owned solver. When a subsequent solve needs work,
//! the pilot captures the current graph and takes over with batch Pearce–Kelly.

use crate::NodeParams;
#[allow(unused_imports)]
use crate::units::Lu;
#[allow(unused_imports)]
use alloc::vec::Vec;
use super::NodeKey;
use crate::params_table::ParamsColumn;
use crate::batch_order::{Adjacency, RepairError, RepairScratch};
use crate::dependency_rows::{BaseRows, RowsError};
#[cfg(test)]
use crate::dependency_rows::SPARSE_EDGE_LIMIT;
use crate::incremental::{NodeChange, Parts, readers};
use crate::place::Place;
use crate::placement_geometry::RustFloat;
use crate::solve::sizing_requests::{self, Request, RequestAccess, RequestModel};
use crate::solve::{Kind, N_SLOTS, NodeFlags, SOLVED, Slot, Solve, UNSOLVED, slot_index};
use crate::solve::sizing_finish;
use crate::{
    Axis, ChildrenLayout, ContentMeasureInput, LayoutData, LayoutParams, LayoutWarning,
    MainAxisCellSize, NodeLayoutData, SameInput, Size, Kernel, Xy, XyRect,
};
use alloc::collections::TryReserveError;
use core::num::NonZeroU32;

mod boundary;
mod key_index;
use key_index::KeyIndex;
mod grid_memo;
mod memo;
mod order;
mod ordered;
mod placement;
mod stack_fit;
mod stack_placement;
mod stack_shares;
mod structural_delta;
mod splice;
mod stack_sums;
mod vertices;
use vertices::Vertices;
mod warm;
mod wrap_leaves;
mod wrap_placement;
pub(super) use memo::MemoSource;
pub(super) use splice::{Records, Splice};
pub(super) use structural_delta::Tail;
mod slot_host;

/// Failure to admit a layout to the batch solver. A rejected frame leaves
/// its preceding published layout available.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchLayoutError {
    /// The requested sizing slots form a cycle that the full solver's back
    /// edges could not break. Ordinary cycles are not errors: each back edge
    /// reads its producer's provisional value, and the producer is reported
    /// in a warning.
    Cycle,
    /// The captured slots or physical links are inconsistent.
    InvalidGraph,
    /// The pilot could not reserve its graph or repair storage.
    Capacity,
    /// A checked incremental solve's view differs from the full solve's.
    /// The full solve's view is published.
    CheckMismatch,
}

impl core::fmt::Display for BatchLayoutError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Cycle => "the sizing graph contains a cycle",
            Self::InvalidGraph => "the sizing graph has inconsistent slots or links",
            Self::Capacity => "the batch solver could not reserve storage",
            Self::CheckMismatch => "the incremental view differs from the full solve",
        })
    }
}

impl core::error::Error for BatchLayoutError {}

impl From<TryReserveError> for BatchLayoutError {
    fn from(_: TryReserveError) -> Self {
        Self::Capacity
    }
}

impl From<crate::cycle_cut::CutError> for BatchLayoutError {
    fn from(error: crate::cycle_cut::CutError) -> Self {
        match error {
            crate::cycle_cut::CutError::Capacity => Self::Capacity,
        }
    }
}

impl From<RowsError> for BatchLayoutError {
    fn from(error: RowsError) -> Self {
        match error {
            RowsError::Capacity => Self::Capacity,
            RowsError::InvalidGraph => Self::InvalidGraph,
        }
    }
}

impl From<RepairError> for BatchLayoutError {
    fn from(error: RepairError) -> Self {
        match error {
            RepairError::Cycle => Self::Cycle,
            RepairError::Allocation => Self::Capacity,
            _ => Self::InvalidGraph,
        }
    }
}

/// Work performed by the batch scheduler. The initial default solve reports zero Batch work.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BatchLayoutStats {
    /// Packed sizing slots in the retained execution schedule.
    pub slots: usize,
    /// Distinct producer-to-reader dependencies.
    pub edges: usize,
    /// Sizing producers evaluated, excluding prepared constants.
    pub computed: usize,
    /// Affected topological intervals repaired this frame.
    pub repaired_intervals: usize,
    /// Whether the dependency graph was captured again.
    pub rebuilt_graph: bool,
    /// Whether the frame's sizing follows the tree, so that it ran without
    /// the scheduler's graph: a full search when everything is dirty, else a
    /// sweep in the static visit order.
    pub ordered: bool,
}

#[derive(Debug, Default)]
pub(super) struct State {
    frame: Option<Frame>,
    /// Some node is turned (`LayoutParams::turned`): the fast paths that
    /// read children on their parent's axis step aside (`Frame::any_turned`).
    pub(super) any_turned: bool,
    /// Evaluate slots in isolation (`Frame::isolated`).
    isolated: bool,
    order: order::Order,
    repair: RepairScratch,
    capture: CaptureScratch,
    tail_edit: structural_delta::TailEdit,
    tail_capture: structural_delta::TailCapture,
    /// Structural edits of an ordered frame, applied by the next solve.
    splices: Vec<splice::Splice>,
    graph_dirty: bool,
    visibility_dirty: bool,
    visibility_roots: Vec<NodeKey>,
    values_dirty: bool,
    output_dirty: bool,
    content: Vec<NodeKey>,
    declarations: Vec<(NodeKey, NodeChange)>,
    reordered: Vec<NodeKey>,
    placement_edits: Vec<NodeKey>,
    viewport_memo: memo::ViewportMemo,
    /// Schedule every frame, even one with a static visit sequence.
    schedule_all: bool,
}

impl State {
    /// Evaluate every slot in isolation (`docs/history/PARALLEL.md`, R2): through working
    /// copies of the records it changes, merged at its commit. Equal to
    /// direct evaluation, bit for bit; the warm program steps aside.
    pub(super) fn set_isolated_evaluation(&mut self, enabled: bool) {
        self.isolated = enabled;
    }

    pub(super) fn set_ordered_frames(&mut self, enabled: bool) {
        if self.schedule_all == enabled {
            self.schedule_all = !enabled;
            self.graph_changed();
        }
    }

    pub(super) fn graph_changed(&mut self) {
        self.graph_dirty = true;
        self.viewport_memo.invalidate();
        if let Some(frame) = &mut self.frame {
            frame.grid_memo.clear();
        }
    }

    pub(super) fn invalidate(&mut self) {
        self.values_dirty = true;
        self.viewport_memo.invalidate();
        if let Some(frame) = &mut self.frame {
            frame.grid_memo.invalidate();
        }
    }

    pub(super) fn output_changed(&mut self) {
        self.output_dirty = true;
    }

    /// Whether the next solve captures the graph.
    pub(super) fn needs_capture(&self) -> bool {
        self.frame.is_none() || self.graph_dirty
    }

    /// Place a free subtree with the sizes of the last solve.
    pub(super) fn place_free<A: MemoSource>(
        &mut self,
        source: &mut A,
        key: NodeKey,
        parent_rect: XyRect,
    ) -> Result<(), crate::FreePlacementError> {
        let frame = self.frame.as_mut().ok_or(crate::FreePlacementError::Unsolved)?;
        let row = frame.indices.get(&key).ok_or(crate::FreePlacementError::Detached)?;
        let mut host = Host::new(
            source,
            &frame.nodes,
            &frame.params,
            &mut frame.records,
            &mut frame.data,
            frame.root,
        );
        crate::place::Place::place_free_node(&mut host, row, parent_rect)
    }

    /// The window of the last frame this scheduler solved.
    pub(super) fn published_window(&self) -> Option<Xy<Lu>> {
        self.frame.as_ref().map(|frame| frame.data.window_size)
    }

    /// The unsnapped final size this scheduler last computed for `key`.
    pub(super) fn published_size(&self, key: NodeKey) -> Option<Xy<Lu>> {
        let frame = self.frame.as_ref()?;
        let index = frame.indices.get(&key)?;
        frame.nodes.get(index)?.as_ref().filter(|node| node.key == key)?;
        Some(frame.records.get(index)?.size())
    }

    /// The scheduler's sizing record for `key` after the last solve: grid
    /// lines and cells for `NodeView::grid_geometry`, and white-box tests.
    pub(crate) fn record(&self, key: NodeKey) -> Option<&NodeLayoutData> {
        let frame = self.frame.as_ref()?;
        let index = frame.indices.get(&key)?;
        frame.nodes.get(index)?.as_ref().filter(|node| node.key == key)?;
        frame.records.get(index)
    }

    /// A grid's track sizes across `vertical` as its last solve sized them
    /// from its items (`grid_content::sized_axis`).
    pub(crate) fn resolved_tracks(&self, key: NodeKey, vertical: bool) -> Option<&crate::grid_sizing::SizedTracks> {
        let frame = self.frame.as_ref()?;
        let index = frame.indices.get(&key)?;
        frame.data.content_tracks.iter().find(|(row, axis, _)| *row == index && *axis == vertical).map(|entry| &entry.2)
    }

    /// The scheduler's frame data, for white-box tests.
    #[cfg(test)]
    pub(crate) fn frame_data(&self) -> Option<&LayoutData<usize>> {
        self.frame.as_ref().map(|frame| &frame.data)
    }

    pub(super) fn content_changed(&mut self, key: NodeKey) {
        self.viewport_memo.invalidate();
        if let Some(frame) = &mut self.frame {
            frame.invalidate_grid_memo(key);
        }
        if self.frame.is_none() || self.graph_dirty || self.values_dirty {
            return;
        }
        if let Some(frame) = &mut self.frame
            && let Some(row) = frame.indices.get(&key)
        {
            frame.text_widths[row] = UNMEASURED;
        }
        if self.content.try_reserve(1).is_ok() {
            self.content.push(key);
        } else {
            self.values_dirty = true;
        }
    }

    /// An edit of `key`'s parameters from `old` to `new`; `parts` are the
    /// parts in which they differ (`Parts::differing`). Each rule below
    /// compares only fields of the parts it can read.
    /// Whether one of `key`'s children takes its tracks from it: a subgrid
    /// on its columns or on its rows.
    fn has_subgrid_item(&self, key: NodeKey) -> bool {
        let Some(frame) = &self.frame else { return false };
        let Some(row) = frame.indices.get(&key) else { return false };
        let mut next = frame.nodes[row].and_then(Node::first);
        while let Some(child) = next {
            let params = &frame.params[child];
            if params.layout.subgrid_rows
                || matches!(params.layout.arrangement, ChildrenLayout::Grid { columns: MainAxisCellSize::Subgrid, spacing_x: _, spacing_y: _, main_axis: _, backfill: _, lanes: _ })
            {
                return true;
            }
            next = frame.nodes[child].and_then(Node::next);
        }
        false
    }

    pub(super) fn parameters_changed(
        &mut self,
        key: NodeKey,
        old: &LayoutParams,
        new: &LayoutParams,
        parts: Parts,
    ) {
        debug_assert!(parts == Parts::differing(old, new, Parts::ALL), "the edit's parts are the differing ones");
        if self.frame.is_none() || self.graph_dirty {
            return;
        }
        // Edits whose reads no slot lists, or that change edges, capture
        // the graph again (`NodeChange::recaptures`).
        if NodeChange::recaptures(old, new, parts)
        {
            self.graph_changed();
            return;
        }
        if let Some(frame) = &self.frame
            && !frame.back_edges.is_empty()
            && old.node.disabled != new.node.disabled
        {
            // A visibility edit changes the search's roots, so it can move the
            // back edges. Other edits that change edges rebuild below. The
            // remaining value edits keep the graph and its search.
            self.graph_changed();
            return;
        }
        if old.node.disabled != new.node.disabled {
            self.viewport_memo.invalidate();
        } else {
            self.viewport_memo.edit_style(key);
        }
        if let Some(frame) = &mut self.frame {
            frame.stack_placement.invalidate();
            frame.stack_fit.invalidate();
            frame.warm_runs.invalidate();
            frame.ready_wrap_placement = false;
            frame.stack_shares.invalidate();
            // Anything but its visibility (a frame or shape change returned above).
            if parts != Parts::NODE {
                frame.invalidate_grid_memo(key);
            }
        }
        if parts.has(Parts::NODE) && self.note_visibility(key, old, new) {
            return;
        }
        // Visibility edits can update inherited flags across a subtree.
        // The capture or visibility refresh reads those rows from the tree.
        if old.node.disabled == new.node.disabled
            && let Some(frame) = &mut self.frame
            && let Some(node) = frame.indices.get(&key)
        {
            let disabled = frame.params[node].node.disabled;
            frame.params.set(node, &LayoutParams { node: NodeParams { disabled, ..new.node }, ..*new });
        }
        // A placement edit: its rules and its content size it, so only an
        // item, a layout or a visibility change can be one.
        if !parts.has(Parts::RULES) && !parts.has(Parts::MEASURE) && self.note_placement(key, old, new) {
            return;
        }
        // A subgrid's children read its parent's gaps, for their window of
        // its tracks (`sizing_finish::subgrid_from`, `subgrid_rows_from`):
        // none of their slots lists them, and the subgrid's own size can
        // stay. A grid with a subgrid among its items is captured again
        // when its gaps change.
        if parts.has(Parts::LAYOUT)
            && let (
                ChildrenLayout::Grid { spacing_x: ax, spacing_y: ay, columns: _, main_axis: _, backfill: _, lanes: _ },
                ChildrenLayout::Grid { spacing_x: bx, spacing_y: by, columns: _, main_axis: _, backfill: _, lanes: _ },
            ) = (&old.layout.arrangement, &new.layout.arrangement)
            && (!ax.same_input(bx) || !ay.same_input(by))
            && self.has_subgrid_item(key)
        {
            self.graph_changed();
            return;
        }
        let Some(change) = NodeChange::between(old, new, parts, true) else {
            self.graph_changed();
            return;
        };
        if change == NodeChange::default() {
            self.output_changed();
        } else if push(&mut self.declarations, (key, change)).is_err() {
            self.graph_changed();
        }
    }

    /// The child of a summed stack an offset along it falls in, from the
    /// start of its first child (`stack_sums::StackSums::child_at`): `None`
    /// when the stack is not summed, has a fraction among its children, or
    /// ends before the offset.
    pub(super) fn stack_child_at(&self, key: NodeKey, offset: Lu) -> Option<NodeKey> {
        use crate::prepare_frame::FrameFloat;
        let frame = self.frame.as_ref()?;
        let row = frame.indices.get(&key)?;
        let stack = crate::arrangement::stack(&frame.params[row].layout.arrangement)?;
        let vertical = stack.axis == Axis::Y;
        let child = frame.stack_sums.child_at(row, vertical, RustFloat::to_units(offset), RustFloat::to_units(stack.spacing))?;
        frame.nodes.get(child).copied().flatten().map(|node| node.key)
    }

    /// The shape of the last scheduled frame's dependency graph: its slots,
    /// its edges, and its critical path (the longest chain of slots, each
    /// reading the one before). Slots over critical path is the parallelism
    /// a dependency-ordered schedule has. `None` without a scheduled frame.
    pub(super) fn dependency_profile(&self) -> Option<DependencyProfile> {
        let frame = self.frame.as_ref()?;
        let vertices = frame.graph.vertex_count();
        let mut depth = alloc::vec![0u32; vertices];
        let (mut edges, mut critical_path) = (0usize, 0u32);
        // The execution order is topological: a slot's depth is final when
        // its turn comes.
        for slot in &frame.execution {
            let Some(&own) = depth.get(slot.vertex) else { continue };
            let reached = own + 1;
            critical_path = critical_path.max(reached);
            for &reader in frame.graph.successors(slot.vertex) {
                edges += 1;
                if let Some(next) = depth.get_mut(reader) { *next = (*next).max(reached); }
            }
        }
        Some(DependencyProfile { slots: frame.execution.len(), edges, critical_path: critical_path as usize })
    }

    /// Whether the node is a relayout boundary (`boundary`), as of the last
    /// solve: `None` when it has not been laid out.
    pub(super) fn relayout_boundary<A: MemoSource>(&mut self, source: &mut A, key: NodeKey) -> Option<Result<bool, BatchLayoutError>> {
        let frame = self.frame.as_mut()?;
        let row = frame.indices.get(&key)?;
        Some(frame.relayout_boundary(source, row))
    }

    pub(super) fn solve<A: MemoSource>(
        &mut self,
        source: &mut A,
        population: usize,
        window: Xy<Lu>,
        scale: Option<crate::units::Factor>,
    ) -> Result<BatchLayoutStats, BatchLayoutError> {
        let local_repair = match self.apply_splices(source) {
            Some(repaired) => Some(repaired),
            None => self.apply_tail_edit(source, population),
        };
        let (any_turned, isolated) = (self.any_turned, self.isolated);
        if let Some(frame) = &mut self.frame {
            frame.any_turned = any_turned;
            frame.isolated = isolated;
        }
        let window_changed = self
            .frame
            .as_ref()
            .is_none_or(|frame| !frame.data.window_size.same_input(&window));
        let sizing_inputs_changed = local_repair.is_some()
            || self.values_dirty
            || window_changed
            || !self.content.is_empty()
            || !self.reordered.is_empty()
            || !self.declarations.is_empty();
        let sizing_changed = sizing_inputs_changed || self.visibility_dirty;
        let rebuilt = self.frame.is_none() || self.graph_dirty;
        let repaired_intervals = if rebuilt {
            self.rebuild(source, population)?
        } else {
            local_repair.unwrap_or(0)
        };
        let frame = self.frame.as_mut().ok_or(BatchLayoutError::InvalidGraph)?;
        for &warning in &frame.cycle_warnings {
            source.layout_warning(warning);
        }
        if local_repair.is_some() {
            frame.stack_fit.invalidate();
        }
        if rebuilt || local_repair.is_some() {
            frame.stack_shares.invalidate();
        }
        frame.grid_memo.output_index = None;
        let may_park_visibility = !rebuilt && !sizing_inputs_changed && !self.output_dirty;
        if !may_park_visibility {
            frame.parked_visibility = None;
        }
        let mut stats = BatchLayoutStats {
            slots: frame.ordered.as_ref().map_or(frame.execution.len(), |ordered| ordered.slots),
            edges: frame.graph.edge_count(),
            repaired_intervals,
            rebuilt_graph: rebuilt,
            ordered: frame.ordered.is_some(),
            ..BatchLayoutStats::default()
        };
        let scale_changed = !frame.data.pixel_scale.same_input(&scale);
        let memo_input = if window_changed
            && !rebuilt
            && !self.values_dirty
            && local_repair.is_none()
            && frame.tail.is_none()
            && !self.visibility_dirty
            && self.content.is_empty()
            && self.reordered.is_empty()
        {
            self.viewport_memo.input(frame, window, scale)
        } else {
            None
        };
        if let Some(input) = memo_input
            && self.viewport_memo.restore(frame, source, input)
        {
            self.clear_edits();
            return Ok(stats);
        }
        let full_placement = rebuilt
            || window_changed
            || scale_changed
            || self.values_dirty
            || self.output_dirty;
        let previous_window = frame.data.window_size;
        frame.data.window_size = window;
        frame.data.pixel_scale = scale;
        let all_dirty = rebuilt || self.values_dirty;
        if frame.search_frames {
            // The search reads the frame's own records and parameters: bring
            // them up to date as the scheduled path does.
            if self.values_dirty && core::mem::take(&mut frame.cached_text_widths) {
                frame.text_widths.fill(UNMEASURED);
            }
            if self.visibility_dirty && !rebuilt {
                frame.refresh_visibility(source, &self.visibility_roots, false, false);
            }
            stats.computed = frame.solve_by_search(source);
            frame.stack_placement.invalidate();
            frame.grid_memo.invalidate();
            self.clear_edits();
            return Ok(stats);
        }
        if self.visibility_dirty || self.values_dirty {
            // In or out of flow, measured again: the sums are built again.
            frame.stack_sums.clear();
        }
        if rebuilt || sizing_changed {
            let refresh_visibility = self.visibility_dirty && !rebuilt;
            frame.dirty.fill(0);
            if local_repair.is_some() {
                frame.mark_new_tail();
            }
            if self.values_dirty && core::mem::take(&mut frame.cached_text_widths) {
                frame.text_widths.fill(UNMEASURED);
            }
            if refresh_visibility {
                frame.refresh_visibility(
                    source,
                    &self.visibility_roots,
                    !full_placement,
                    may_park_visibility,
                );
            }
            // A reordered stack's sums follow its old order: they go.
            for key in &self.reordered {
                if let Some(row) = frame.indices.get(key) {
                    frame.stack_sums.drop_row(row);
                }
            }
            if frame.ordered.is_some() {
                for key in &self.reordered {
                    if let Some(node) = frame.indices.get(key) {
                        frame.mark_node(node);
                    }
                }
                let viewport_edits = Xy::new(
                    !previous_window.x.same_input(&window.x),
                    !previous_window.y.same_input(&window.y),
                );
                if !all_dirty {
                    frame.seed_ordered(source, viewport_edits, &self.content, &self.declarations, !full_placement);
                }
            } else if !rebuilt {
                for key in &self.reordered {
                    if let Some(node) = frame.indices.get(key) {
                        frame.mark_node(node);
                    }
                }
                let viewport_edits = Xy::new(
                    !previous_window.x.same_input(&window.x),
                    !previous_window.y.same_input(&window.y),
                );
                frame.seed_edits(
                    source,
                    viewport_edits,
                    &self.content,
                    &self.declarations,
                    !full_placement,
                );
            }
            stats.computed = if frame.ordered.is_some() && all_dirty {
                frame.evaluate_ordered_all(source, rebuilt)
            } else if frame.ordered.is_some() {
                frame.evaluate_ordered(source, !full_placement)
            } else {
                frame.evaluate(
                    source,
                    rebuilt || refresh_visibility,
                    all_dirty,
                    !full_placement,
                )
            };
        }
        if full_placement && rebuilt {
            // A rebuild places every node once. The retained stack plans are
            // built lazily by the first later full placement that reuses them.
            frame.place_general::<_, false>(source, all_dirty && frame.ready_wrap_placement);
        } else if full_placement {
            frame.place(source, all_dirty && frame.ready_wrap_placement);
        } else if sizing_changed || !self.placement_edits.is_empty() {
            frame.place_dirty(source, &self.placement_edits);
        }
        if let Some(input) = memo_input {
            self.viewport_memo.save(frame, source, input);
        }
        self.clear_edits();
        Ok(stats)
    }

    fn clear_edits(&mut self) {
        self.content.clear();
        self.declarations.clear();
        self.reordered.clear();
        self.placement_edits.clear();
        self.graph_dirty = false;
        self.visibility_dirty = false;
        self.visibility_roots.clear();
        self.values_dirty = false;
        self.output_dirty = false;
    }

    fn rebuild<A: Kernel<NodeId = NodeKey>>(
        &mut self,
        source: &mut A,
        population: usize,
    ) -> Result<usize, BatchLayoutError> {
        // A rejected rebuild leaves the old identity map and order intact.
        // The next solve must replace the partly captured frame before using it.
        self.graph_dirty = true;
        let frame = self.frame.get_or_insert_with(Frame::default);
        frame.graph.tail.forget();
        frame.tail = None;
        let previous_nodes = if self.order.len() == 0 { 0 } else { frame.vertices.rows() };
        if previous_nodes == 0 || frame.vertices.wasteful() {
            // Number the vertices afresh: the order starts over with them.
            frame.vertices.clear();
            self.order = order::Order::default();
        }
        frame.collect(source, population, previous_nodes, &mut self.capture)?;
        frame.back_edges.clear();
        frame.cycle_warnings.clear();
        // A rebuild chooses the evaluator afresh: with ordered frames turned
        // off since the last one, its ordered plan must not survive.
        frame.ordered = None;
        frame.stack_sums.clear();
        if !self.schedule_all && frame.try_order(source, &self.capture.keys) {
            // An ordered frame keeps no schedule: drop the last one's.
            frame.release_schedule();
            frame.search_frames = false;
            frame.all_visible_capture = false;
            core::mem::swap(&mut frame.indices, &mut self.capture.indices);
            self.capture = CaptureScratch::default();
            self.repair = RepairScratch::default();
            self.order = order::Order::default();
            return Ok(0);
        }
        let mut all_visible = frame.begin_all_visible_capture(population);
        frame.back_edges.clear();
        frame.cycle_warnings.clear();
        let stats = loop {
            frame.capture(source, &mut self.capture)?;
            let result = frame.order_graph(&mut self.order, &mut self.capture, &mut self.repair)?;
            let cyclic = matches!(result, Err(RepairError::Cycle | RepairError::OrderViolation { .. }));
            if all_visible && cyclic {
                // Hidden branches may add a cycle. The published layout
                // only requires the visible requests.
                frame.collect(source, population, previous_nodes, &mut self.capture)?;
                all_visible = false;
            } else if cyclic && frame.cut_back_edges(&mut self.capture)? {
                // Without the full solver's back edges the graph is acyclic.
                // A failed repair left the live order intact.
                break frame.order_graph(&mut self.order, &mut self.capture, &mut self.repair)??;
            } else {
                break result?;
            }
        };
        if !frame.back_edges.is_empty() {
            frame.warn_cycles(&self.capture.tasks);
        }
        frame.search_frames = frame.needs_search_frames();
        frame.all_visible_capture = all_visible;
        frame.install_execution(&self.order, &self.capture.tasks);
        core::mem::swap(&mut frame.indices, &mut self.capture.indices);
        // The capture's buffers (and the previous frame's key index, swapped
        // into them) are only read while capturing: release them rather
        // than keep a few hundred bytes per node until the next capture.
        self.capture = CaptureScratch::default();
        self.repair = RepairScratch::default();
        frame.prepare_grid_memo();
        frame.prepare_wrap_placement();
        if all_visible {
            frame.refresh_visibility(source, &[], false, false);
        }
        Ok(stats.regions)
    }
}

#[derive(Debug, Default)]
struct CaptureScratch {
    indices: KeyIndex,
    keys: Vec<WalkNode>,
    occupied: Vec<bool>,
    tasks: Vec<Option<CaptureTask>>,
    pending: Vec<usize>,
    edges: Vec<(usize, usize)>,
    backward: Vec<(usize, usize)>,
    // The capture's roots are `pending[..roots]`, in the full solver's order.
    roots: usize,
    search: crate::cycle_cut::Scratch,
    // Scratch for sorting the back edges by reader.
    cut_sort: Vec<crate::cycle_cut::Pair>,
}

type CaptureTask = crate::solve::capture_graph::Task;

/// The capture's storage in the frame's scratch, for the verified capture
/// (`crate::solve::capture_graph`).
/// The capture's storage (verified in `capture_store.rs`), counting edges
/// into the frame's dependency rows.
type CaptureState<'a> = crate::solve::capture_store::CaptureState<'a, BaseRows, crate::vec_memory::RustVec>;

impl<T: Solve<NodeId = usize> + ?Sized> crate::solve::capture_graph::CaptureSource for T {
    #[inline]
    fn is_solved(&self, slot: Request<usize>) -> bool {
        self.node_layout_data(slot.node).flags.check_state(slot.axis(), slot.kind) == SOLVED
            // A link of a chain (`Reads::chain`) is never a prepared
            // constant: it follows the link before it, so it is captured
            // with its inputs and runs whenever that one does.
            && !(matches!(slot.kind, Kind::Final) && self.chained_final(slot.node, slot.axis()))
    }

    #[inline]
    fn is_disabled(&self, node: usize) -> bool {
        self.node_layout_params(node).node.disabled
    }

    #[inline]
    fn root_extra(&self, node: usize) -> Option<Request<usize>> {
        let wrap = crate::arrangement::wrap(&self.node_layout_params(node).layout.arrangement)?;
        Some(sizing_requests::target(node, wrap.axis == Axis::Y, Kind::EvenShare))
    }
}

impl From<crate::solve::capture_graph::CaptureError> for BatchLayoutError {
    fn from(error: crate::solve::capture_graph::CaptureError) -> Self {
        match error {
            crate::solve::capture_graph::CaptureError::InvalidGraph => Self::InvalidGraph,
            crate::solve::capture_graph::CaptureError::Capacity => Self::Capacity,
        }
    }
}

const NO_ROW: usize = usize::MAX;

#[derive(Debug)]
struct WalkNode {
    key: NodeKey,
    parent: usize,
    first: usize,
    next: usize,
    dense: usize,
}

/// The shape of a scheduled frame's dependency graph
/// (`LayoutTree::dependency_profile`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DependencyProfile {
    /// The scheduled sizing slots.
    pub slots: usize,
    /// The dependency edges among them.
    pub edges: usize,
    /// The longest chain of slots, each reading the one before.
    pub critical_path: usize,
}

#[derive(Debug, Default)]
struct Dependencies {
    base: BaseRows,
    tail: structural_delta::TailEdges,
}

impl Adjacency for Dependencies {
    fn vertex_count(&self) -> usize {
        self.base_vertex_count() + self.tail.vertex_count()
    }

    fn successors(&self, vertex: usize) -> &[usize] {
        self.tail
            .successors(vertex, self.base_vertex_count())
            .unwrap_or_else(|| self.base.successors(vertex))
    }
}

impl Dependencies {
    fn base_vertex_count(&self) -> usize {
        self.base.vertices
    }

    fn edge_count(&self) -> usize {
        self.base.readers.len() + self.tail.edge_count()
    }

    fn pack(
        &mut self,
        edges: &[(usize, usize)],
        positions: &[usize],
        backward: &mut Vec<(usize, usize)>,
    ) -> Result<(), BatchLayoutError> {
        Ok(self.base.pack(edges, positions, backward)?)
    }
}

#[derive(Debug, Clone, Copy)]
struct Node {
    key: NodeKey,
    parent: Option<NonZeroU32>,
    first: Option<NonZeroU32>,
    next: Option<NonZeroU32>,
}

impl Node {
    fn new(
        key: NodeKey,
        parent: Option<usize>,
        first: Option<usize>,
        next: Option<usize>,
    ) -> Result<Self, BatchLayoutError> {
        let pack = |link: Option<usize>| {
            link.map(|id| {
                u32::try_from(id)
                    .ok()
                    .and_then(|id| id.checked_add(1))
                    .and_then(NonZeroU32::new)
                    .ok_or(BatchLayoutError::Capacity)
            })
            .transpose()
        };
        Ok(Self {
            key,
            parent: pack(parent)?,
            first: pack(first)?,
            next: pack(next)?,
        })
    }

    #[inline(always)]
    fn parent(self) -> Option<usize> {
        self.parent.map(|link| (link.get() - 1) as usize)
    }

    #[inline(always)]
    fn first(self) -> Option<usize> {
        self.first.map(|link| (link.get() - 1) as usize)
    }

    #[inline(always)]
    fn next(self) -> Option<usize> {
        self.next.map(|link| (link.get() - 1) as usize)
    }
}

#[derive(Clone, Copy, Debug)]
#[repr(u8)]
enum DirectSize {
    Generic,
    Final,
    IntrinsicFinal,
    ViewportFill,
    ParentFill,
    ParentFillMargins,
    StackFill,
    WrapMainFill,
    WrapCrossFill,
    WrapLeaves,
    GridFill,
    BoundedFinal,
    StackShare,
    Pixels,
    Ratio,
    ViewportFrac,
    ParentFrac,
    StackFrac,
}

#[derive(Debug, Clone, Copy)]
struct ScheduledSlot {
    /// Its vertex in the schedule; `Vertices` names its row.
    vertex: usize,
    kind: Kind,
    vertical: bool,
    prepared: bool,
    direct: DirectSize,
    parent: u32,
}

#[derive(Debug, Default)]
struct Frame {
    root: usize,
    indices: KeyIndex,
    nodes: Vec<Option<Node>>,
    visible: Vec<usize>,
    count_grids: Vec<usize>,
    active_nodes: usize,
    visibility_marks: Vec<u8>,
    parked_visibility: Option<usize>,
    params: ParamsColumn,
    records: Vec<NodeLayoutData>,
    /// Each row's measured text width bits, or `UNMEASURED`.
    text_widths: Vec<u64>,
    cached_text_widths: bool,
    execution: Vec<ScheduledSlot>,
    warm_execution: Option<Vec<warm::WarmSlot>>,
    warm_needs_compile: bool,
    /// Copied from `State::any_turned` each solve: the warm sweep, the
    /// retained stack placements and the prepared wrap placement read
    /// children on their parent's axis, so they step aside.
    any_turned: bool,
    /// Copied from `State::isolated` each solve: each slot evaluates through
    /// an overlay of the records it changes (`Overlay`).
    isolated: bool,
    wrap_leaves: Option<wrap_leaves::Program>,
    warm_runs: warm::Runs,
    execution_ranks: Vec<usize>,
    /// Indexed by logical vertex during capture, then by vertex.
    ready: Vec<bool>,
    /// The live slots' vertices.
    vertices: Vertices,
    /// The rows the last full capture numbered; a tail's rows follow.
    base_rows: usize,
    dirty: Vec<u64>,
    graph: Dependencies,
    tail: Option<structural_delta::Tail>,
    base_execution: usize,
    initial_tail_from: Option<usize>,
    data: LayoutData<usize>,

    has_width_grid: bool,
    stack_placement: stack_placement::StackPlacement,
    stack_fit: stack_fit::StackFit,
    ready_wrap_placement: bool,
    stack_shares: stack_shares::StackShares,

    grid_memo: grid_memo::GridMemo,
    covers_visibility: bool,
    // The back edges of the full solver's depth-first search, as
    // `(producer, reader)` sorted by reader: each reader sees the producer's
    // provisional value, which breaks every cycle. With the warnings that name
    // the producers, they are derived again on every rebuild.
    back_edges: Vec<(usize, usize)>,
    // A cycle in a tree with a grid: grid cells and tracks are outputs that a
    // back edge's reader sees in their provisional state, so every frame runs
    // the full solver's search on the frame's records instead of the schedule.
    search_frames: bool,
    cycle_warnings: Vec<LayoutWarning<NodeKey>>,
    // The capture included hidden Free and Stack branches.
    all_visible_capture: bool,
    // An installed schedule still needs its Count grid cells assigned.
    assign_grids: bool,
    // The hybrid model: a frame whose sizing follows the tree keeps no
    // schedule (`ordered`).
    ordered: Option<ordered::Ordered>,
    /// Long stacks' summed children, in ordered frames (`stack_sums`).
    stack_sums: stack_sums::StackSums,
}

impl Frame {
    fn collect<A: Kernel<NodeId = NodeKey>>(
        &mut self,
        source: &A,
        population: usize,
        before: usize,
        scratch: &mut CaptureScratch,
    ) -> Result<(), BatchLayoutError> {
        self.stack_placement.invalidate();
        self.stack_fit.invalidate();
        self.warm_runs.invalidate();
        let indices = &mut scratch.indices;
        let keys = &mut scratch.keys;
        breadth_first(source, population, keys)?;
        indices.clear();
        indices.try_reserve(keys.len())?;
        let first_capture = before == 0;
        let count = if first_capture {
            for (node, row) in keys.iter_mut().enumerate() {
                row.dense = node;
                if indices.insert(row.key, node).is_some() {
                    return Err(BatchLayoutError::InvalidGraph);
                }
            }
            keys.len()
        } else {
            // Retain positions through visibility changes and recycle positions
            // only after their generational key has left the tree.
            let occupied = &mut scratch.occupied;
            refill(occupied, before, false)?;
            for row in keys.iter_mut() {
                if let Some(index) = self.indices.get(&row.key) {
                    row.dense = index;
                    occupied[index] = true;
                }
            }
            let mut holes = occupied
                .iter()
                .enumerate()
                .filter_map(|(index, used)| (!used).then_some(index));
            let mut count = before;
            for row in keys.iter_mut() {
                if row.dense == NO_ROW {
                    row.dense = if let Some(index) = holes.next() {
                        index
                    } else {
                        let index = count;
                        count = count.checked_add(1).ok_or(BatchLayoutError::Capacity)?;
                        index
                    };
                }
                if indices.insert(row.key, row.dense).is_some() {
                    return Err(BatchLayoutError::InvalidGraph);
                }
            }
            count
        };
        let vertices = count
            .checked_mul(N_SLOTS)
            .ok_or(BatchLayoutError::Capacity)?;
        let link = |row: usize| (row != NO_ROW).then(|| keys[row].dense);
        let nodes = &mut self.nodes;
        reserve_rows(nodes, count, None, first_capture)?;
        refill(&mut self.visibility_marks, count, 0)?;
        let records = &mut self.records;
        reserve_rows(records, count, NodeLayoutData::new(), first_capture)?;
        refill(&mut self.text_widths, count, UNMEASURED)?;
        self.cached_text_widths = false;
        self.params.clear();
        if first_capture {
            self.params.try_reserve(count)?;
        } else {
            self.params.try_reserve(count)?;
            for _ in 0..count {
                self.params.push(&ABSENT);
            }
        }
        let visible = &mut self.visible;
        visible.clear();
        visible.try_reserve_exact(keys.len())?;
        self.count_grids.clear();
        let mut has_flow = false;
        let mut has_width_grid = false;
        let root = keys[0].dense;
        for row in keys.iter() {
            let key = row.key;
            let node = row.dense;
            let parent = link(row.parent);
            let first = link(row.first);
            let next = link(row.next);
            let links = Some(Node::new(key, parent, first, next)?);
            let params = source.node_layout_params(key);
            if first_capture {
                // Rows arrive in index order and their parents are already filled.
                nodes.push(links);
                records.push(NodeLayoutData::new());
                self.params.push(params);
            } else {
                nodes[node] = links;
                self.params.set(node, params);
            }
            if params.node.disabled {
                continue;
            }
            visible.push(node);
            if params.grid_fixed_count().is_some() {
                push(&mut self.count_grids, node)?;
            }
            if let Some(parent) = parent {
                let data = &mut records[parent];
                crate::prepare_frame::summarize_child(
                    params,
                    &mut data.n_placed_children,
                    &mut data.flags.0,
                );
            }
            has_flow |= params.layout.arrangement.wraps();
            let data = &mut records[node];
            if params.layout.arrangement.wraps() {
                data.flags.0 |= NodeFlags::WRAP_CONTAINER;
            }
            let width_grid = match params.layout.arrangement {
                ChildrenLayout::Grid {
                    columns: MainAxisCellSize::Width(_) | MainAxisCellSize::FitWidth(_),
                    main_axis, spacing_x: _, spacing_y: _, backfill: _, lanes: _ } => Some(main_axis),
                _ => None,
            };
            has_width_grid |= width_grid.is_some();
            crate::prepare_nodes::seed_pixels::<RustFloat>(
                data,
                params,
                width_grid,
            );
        }
        self.root = root;
        self.data.has_flow = has_flow;
        // Rows are numbered anew: every content grid resolves its tracks again.
        self.data.content_tracks.clear();
        self.data.lane_memos.clear();
        self.link_chains();
        self.data.sizing_warned = false;
        self.has_width_grid = has_width_grid;
        self.covers_visibility = self.visible.len() == keys.len();
        self.active_nodes = self.visible.len();
        refill(&mut self.ready, vertices, false)?;
        Ok(())
    }

    /// Pack the captured edges and repair the order for them.
    fn order_graph(
        &mut self,
        order: &mut order::Order,
        capture: &mut CaptureScratch,
        repair: &mut RepairScratch,
    ) -> Result<Result<crate::batch_order::RepairStats, RepairError>, BatchLayoutError> {
        self.graph.pack(&capture.edges, order.positions(), &mut capture.backward)?;
        self.prepare_execution(capture.tasks.len(), capture.pending.len())?;
        Ok(order.repair_with_appended(&self.graph, &capture.backward, repair))
    }

    /// Drop the back edges of the full solver's depth-first search from the
    /// captured graph and keep them for evaluation. Returns whether any were
    /// found.
    fn cut_back_edges(&mut self, capture: &mut CaptureScratch) -> Result<bool, BatchLayoutError> {
        let vertices = capture.tasks.len();
        crate::cycle_cut::back_edges(
            &mut capture.search,
            vertices,
            &capture.pending[..capture.roots],
            &self.ready,
            &capture.edges,
            &mut self.back_edges,
        )?;
        if self.back_edges.is_empty() {
            return Ok(false);
        }
        crate::cycle_cut::sort_by_reader(&mut self.back_edges, &mut capture.cut_sort)?;
        crate::cycle_cut::remove_cut(&mut capture.edges, &self.back_edges);
        // The verified count of the remaining edges, which `pack` requires.
        self.graph.base.recount::<crate::vec_memory::RustVec>(vertices, &capture.edges)?;
        // Evaluation reads a back edge's slots by logical vertex.
        for edge in &mut self.back_edges {
            *edge = (self.vertices.logical(edge.0), self.vertices.logical(edge.1));
        }
        crate::cycle_cut::sort_by_reader(&mut self.back_edges, &mut capture.cut_sort)?;
        Ok(true)
    }

    /// Whether a cyclic frame must run the full solver's search: its grids
    /// publish cells and tracks that the schedule cannot show in their
    /// provisional state to a back edge's reader.
    fn needs_search_frames(&self) -> bool {
        let grid = |row: usize| crate::arrangement::any_grid(&self.params[row].layout.arrangement);
        let in_grid = |row: usize| {
            grid(row) || self.nodes[row].and_then(Node::parent).is_some_and(grid)
        };
        self.back_edges
            .iter()
            .any(|&(producer, reader)| in_grid(producer / N_SLOTS) || in_grid(reader / N_SLOTS))
    }

    /// Size and place the whole frame with the full solver's search, which
    /// reads each back edge's provisional value. Returns the evaluated slots.
    fn solve_by_search<A: MemoSource>(&mut self, source: &mut A) -> usize {
        let window = self.data.window_size;
        let mut host = Host::new(
            source,
            &self.nodes,
            &self.params,
            &mut self.records,
            &mut self.data,
            self.root,
        );
        host.text_widths = Some((&mut self.text_widths, &mut self.cached_text_widths));
        crate::full_layout::run_owned::<_, crate::vec_memory::RustVec>(&mut host, window);
        self.ordered.as_mut().map_or(self.execution.len(), |ordered| {
            // The search solved every slot that a sweep had queued.
            ordered.clear_queue();
            // A rebuilt frame's search evaluates the slots that were not
            // prepared; a later full search evaluates them all.
            core::mem::replace(&mut ordered.fresh, ordered.slots)
        })
    }

    /// Warn about each back edge's producer, on the axis its capture task
    /// sized.
    fn warn_cycles(&mut self, tasks: &[Option<CaptureTask>]) {
        let mut producers: Vec<usize> = self.back_edges.iter().map(|&(producer, _)| producer).collect();
        producers.sort_unstable();
        producers.dedup();
        for vertex in producers {
            let node = vertex / N_SLOTS;
            let Some(key) = self.nodes[node].map(|node| node.key) else { continue };
            let task = self.vertices.compact(vertex).and_then(|vertex| tasks.get(vertex).copied().flatten());
            let vertical = task.is_some_and(|task| task.vertical);
            let axis = if vertical { Axis::Y } else { Axis::X };
            let params = &self.params[node];
            let both = matches!((params.rules.size.x, params.rules.size.y), (Size::AspectRatio(_), Size::AspectRatio(_)));
            let ratio = LayoutWarning::AspectRatioOnBothAxes { node: key };
            let cycle = LayoutWarning::Cycle { node: key, axis };
            for warning in both.then_some(ratio).into_iter().chain([cycle]) {
                if !self.cycle_warnings.contains(&warning) && self.cycle_warnings.try_reserve(1).is_ok() {
                    self.cycle_warnings.push(warning);
                }
            }
        }
    }

    fn begin_all_visible_capture(&mut self, population: usize) -> bool {
        if self.visible.len() == population
            || self.params.iter().any(|params| {
                !crate::arrangement::lineless(&params.layout.arrangement)
            })
        {
            return false;
        }
        // Visibility removes requests in Stack and Free containers.
        // These modes have no extra grid assignment or flow state.
        for (row, node) in self.nodes.iter().enumerate() {
            if node.is_none() || !self.params[row].node.disabled {
                continue;
            }
            self.params.update(row, |params| params.node.disabled = false);
            let params = &self.params[row];
            self.visible.push(row);
            crate::prepare_nodes::seed_pixels::<RustFloat>(
                &mut self.records[row],
                params,
                None,
            );
        }
        self.covers_visibility = true;
        self.active_nodes = population;
        true
    }

    fn refresh_visibility<A: Kernel<NodeId = NodeKey>>(
        &mut self,
        source: &A,
        roots: &[NodeKey],
        mark_placement: bool,
        may_park: bool,
    ) {
        self.stack_fit.invalidate();
        const VISITED: u8 = 1;
        const CHILDREN_CHANGED: u8 = 2;
        self.visibility_marks.fill(0);
        let last_parked = self.parked_visibility.take();
        let (mut park, restore) = if may_park {
            self.visibility_reuse(source, roots, last_parked)
        } else {
            (None, false)
        };
        // A freshly captured all-visible graph also restores the actual
        // inherited flags, starting at the root on that first refresh.
        let first = roots.is_empty().then(|| source.root());
        for key in first.into_iter().chain(roots.iter().copied()) {
            let Some(root) = self.indices.get(&key) else {
                continue;
            };
            let mut row = root;
            loop {
                let Some(node) = self.nodes[row] else { break };
                if self.visibility_marks[row] & VISITED == 0 {
                    self.visibility_marks[row] |= VISITED;
                    let params = source.node_layout_params(node.key);
                    let was_disabled = self.params[row].node.disabled;
                    if was_disabled {
                        // Reenabling a branch makes all descendants visible.
                        // Reuse requires that same visibility before hiding.
                        park = None;
                    }
                    if row == root && !was_disabled && !params.node.disabled && mark_placement {
                        // The edit was canceled before this solve, but the
                        // hide unpublished the branch's rectangles.
                        self.republish_subtree(row);
                    }
                    if was_disabled != params.node.disabled {
                        self.params.update(row, |own| own.node.disabled = params.node.disabled);
                        if params.node.disabled {
                            self.active_nodes -= 1;
                        } else {
                            self.active_nodes += 1;
                        }
                        if !params.node.disabled && !restore {
                            self.mark_node(row);
                            let width_grid = match params.layout.arrangement {
                                ChildrenLayout::Grid {
                                    columns: MainAxisCellSize::Width(_) | MainAxisCellSize::FitWidth(_),
                                    main_axis, spacing_x: _, spacing_y: _, backfill: _, lanes: _ } => Some(main_axis),
                                _ => None,
                            };
                            crate::prepare_nodes::seed_pixels::<RustFloat>(
                                &mut self.records[row],
                                params,
                                width_grid,
                            );
                        }
                        if (!restore || row == root)
                            && !params.item.free_placement
                            && let Some(parent) = node.parent()
                        {
                            self.visibility_marks[parent] |= CHILDREN_CHANGED;
                        }
                        // A resumed root forces placement of its restored
                        // descendants as a unit.
                        if mark_placement && (!restore || row == root) {
                            self.mark_visibility_change(source, row, !params.node.disabled);
                        }
                    }
                    if let Some(child) = node.first() {
                        row = child;
                        continue;
                    }
                }
                // Backtrack only inside this edited subtree; other roots
                // in the batch can overlap it.
                while row != root && self.nodes[row].and_then(Node::next).is_none() {
                    row = self.nodes[row].and_then(Node::parent).unwrap_or(root);
                }
                if row == root {
                    break;
                }
                let Some(sibling) = self.nodes[row].and_then(Node::next) else {
                    break;
                };
                row = sibling;
            }
        }
        self.parked_visibility = park;
        let child_flags = NodeFlags::FLEX_CHILD_X | NodeFlags::FLEX_CHILD_Y | NodeFlags::GRID_SPANS;
        for row in 0..self.visibility_marks.len() {
            if self.visibility_marks[row] & CHILDREN_CHANGED == 0 || self.params[row].node.disabled {
                continue;
            }
            let params = &self.params[row];
            let stack_axis = crate::arrangement::stack(&params.layout.arrangement).map(|stack| stack.axis);
            if !matches!(params.layout.arrangement, ChildrenLayout::Free)
                || placement::has_intrinsic_declaration(params)
            {
                self.mark_node(row);
            }
            let first = self.nodes[row].and_then(Node::first);
            let data = &mut self.records[row];
            let old_count = data.n_placed_children;
            data.n_placed_children = 0;
            data.flags.0 &= !child_flags;
            let mut child = first;
            while let Some(node) = child {
                crate::prepare_frame::summarize_child(
                    &self.params[node],
                    &mut data.n_placed_children,
                    &mut data.flags.0,
                );
                child = self.nodes[node].and_then(Node::next);
            }
            if data.n_placed_children != old_count
                && let Some(axis) = stack_axis
            {
                // Stack fractions also read the gap count directly, even
                // when both parent Final sizes remain the same.
                let mut child = first;
                while let Some(node) = child {
                    let params = &self.params[node];
                    if !params.node.disabled
                        && !params.item.free_placement
                        && [
                            Some(params.rules.size[axis]),
                            params.rules.min[axis],
                            params.rules.max[axis],
                        ]
                        .into_iter()
                        .any(|size| matches!(size, Some(Size::Frac(_))))
                    {
                        self.mark_node(node);
                    }
                    child = self.nodes[node].and_then(Node::next);
                }
            }
        }
    }

    // The rebuild path only: kept out of line so it does not crowd the warm
    // path's code.
    #[inline(never)]
    fn capture<A: Kernel<NodeId = NodeKey>>(
        &mut self,
        source: &mut A,
        scratch: &mut CaptureScratch,
    ) -> Result<(), BatchLayoutError> {
        let host = Host::new(
            source,
            &self.nodes,
            &self.params,
            &mut self.records,
            &mut self.data,
            self.root,
        );
        let vertices = self.ready.len();
        let mut state = CaptureState {
            tasks: &mut scratch.tasks,
            pending: &mut scratch.pending,
            edges: &mut scratch.edges,
            base: &mut self.graph.base,
            memory: core::marker::PhantomData,
        };
        // The verified capture: its edges are exactly the inputs the request
        // dispatcher gives each unsolved queued slot, and the queue is closed
        // under them.
        scratch.roots =
            crate::solve::capture_graph::capture(&host, &mut state, &self.visible, vertices, &mut self.ready)?;
        self.compact_capture(scratch)
    }

    /// Renumber the capture's logical vertices as `Vertices`: one for each
    /// live slot, a slot being live when the capture queued it.
    fn compact_capture(&mut self, scratch: &mut CaptureScratch) -> Result<(), BatchLayoutError> {
        let rows = self.nodes.len();
        let tasks = &scratch.tasks;
        self.vertices.assign(rows, |row| {
            let mut mask = 0u16;
            for slot in 0..N_SLOTS {
                if tasks.get(row * N_SLOTS + slot).is_some_and(Option::is_some) {
                    mask |= 1 << slot;
                }
            }
            mask
        })?;
        self.base_rows = rows;
        let total = self.vertices.len();
        let mut compact_tasks = Vec::new();
        compact_tasks.try_reserve_exact(total)?;
        compact_tasks.resize(total, None);
        let mut ready = Vec::new();
        ready.try_reserve_exact(total)?;
        ready.resize(total, false);
        for (logical, task) in scratch.tasks.iter().enumerate() {
            if task.is_some()
                && let Some(vertex) = self.vertices.compact(logical)
            {
                compact_tasks[vertex] = *task;
                ready[vertex] = self.ready.get(logical).copied().unwrap_or(false);
            }
        }
        scratch.tasks = compact_tasks;
        self.ready = ready;
        let vertices = &self.vertices;
        let map = |logical: usize| vertices.compact(logical).ok_or(BatchLayoutError::InvalidGraph);
        for edge in &mut scratch.edges {
            *edge = (map(edge.0)?, map(edge.1)?);
        }
        for vertex in &mut scratch.pending {
            *vertex = map(*vertex)?;
        }
        // The capture counted rows for every logical vertex: start them
        // over for the live ones, without the logical rows' capacity.
        self.graph.base = BaseRows::default();
        self.graph.base.recount::<crate::vec_memory::RustVec>(total, &scratch.edges)?;
        Ok(())
    }


    fn prepare_execution(&mut self, vertices: usize, slots: usize) -> Result<(), BatchLayoutError> {
        self.execution.clear();
        self.execution.try_reserve_exact(slots)?;
        self.execution_ranks.clear();
        self.execution_ranks.try_reserve_exact(vertices)?;
        self.execution_ranks.resize(vertices, usize::MAX);
        let words = slots.div_ceil(DIRTY_WORD_BITS);
        self.dirty.clear();
        self.dirty.try_reserve_exact(words)?;
        self.dirty.resize(words, 0);
        Ok(())
    }

    fn install_execution(&mut self, order: &order::Order, tasks: &[Option<CaptureTask>]) {
        // Capture reserves an execution row for each live task before repair.
        // Retired slots retain their positions and have no execution rank.
        // The verified install (`crate::dirty_sweep`) ranks the order's
        // scheduled vertices in sequence.
        self.install_ranks(order, 0, tasks);
        // A rebuild evaluates the installed ordinary order. Compile a
        // warm-only sweep when the retained graph first needs one.
        // The compiled sweep has no provisional reads, so a frame with back
        // edges keeps the ordinary sweep.
        self.warm_needs_compile = self.back_edges.is_empty();
        if !self.back_edges.is_empty() {
            self.warm_execution = None;
        }
        self.wrap_leaves = None;
    }

    /// Rank the scheduled vertices of `order` from position `start` after
    /// the installed slots. `tasks[0]` is the request of vertex `start`.
    fn install_ranks(&mut self, order: &order::Order, start: usize, tasks: &[Option<CaptureTask>]) {
        let (identity, ranked) = order.parts(start);
        let plan = SlotPlan {
            nodes: &self.nodes,
            params: &self.params,
            ready: &self.ready,
            tasks,
            base: start,
            vertices: &self.vertices,
        };
        crate::dirty_sweep::install(
            &plan,
            identity.start,
            identity.end,
            ranked,
            &mut self.execution_ranks,
            &mut self.execution,
        );
    }

    fn mark_node(&mut self, node: usize) {
        if let Some(ordered) = &mut self.ordered {
            ordered.mark(node);
            return;
        }
        for vertex in self.vertices.of_row(node) {
            mark_dirty(&mut self.dirty, self.execution_ranks[vertex]);
        }
    }

    fn seed_edits<A: Kernel<NodeId = NodeKey>>(
        &mut self,
        source: &mut A,
        viewport: Xy<bool>,
        content: &[NodeKey],
        edits: &[(NodeKey, NodeChange)],
        mark_placement: bool,
    ) {
        let mut host = Host::new(
            source,
            &self.nodes,
            &self.params,
            &mut self.records,
            &mut self.data,
            self.root,
        );
        let mut inbox = DirtySlots {
            host: &host,
            dirty: &mut self.dirty,
            ranks: &self.execution_ranks,
            vertices: &self.vertices,
        };
        for axis in [Axis::X, Axis::Y] {
            if viewport[axis] {
                readers::declarations(&mut inbox, self.root, axis, readers::Filter::Flexible);
            }
        }
        for key in content {
            if let Some(node) = self.indices.get(key)
                && !self.params[node].node.disabled
            {
                readers::content_edited(&mut inbox, node);
            }
        }
        for &(key, change) in edits {
            let Some(node) = self.indices.get(&key) else {
                continue;
            };
            let params = *host.node_layout_params(node);
            if params.node.disabled {
                continue;
            }
            if mark_placement {
                host.mark_sized_output(node, true);
            }
            if change.declared != 0 {
                let width_grid = host.width_grid_main_axis(node);
                let data = host.node_layout_data_mut(node);
                crate::prepare_nodes::seed_pixels::<RustFloat>(data, &params, width_grid);
                // A prepared Final has no incoming edge from its Regular.
                // Seed both constants so each can reach its own readers.
                for vertex in self.vertices.of_row(node) {
                    if self.ready[vertex] {
                        mark_dirty(&mut self.dirty, self.execution_ranks[vertex]);
                    }
                }
            }
            let mut slots = DirtySlots {
                host: &host,
                dirty: &mut self.dirty,
                ranks: &self.execution_ranks,
                vertices: &self.vertices,
            };
            readers::edited(&mut slots, node, change);
            readers::wrap_edit(&mut slots, node, change);
        }
    }

    /// The previous-sibling links of the children of chaining nodes
    /// (`LayoutData::chain_previous`), so that capture finds each chained
    /// item's predecessor directly. Nothing is stored for a tree without one.
    fn link_chains(&mut self) {
        let table = &mut self.data.chain_previous;
        table.clear();
        for row in 0..self.nodes.len() {
            let Some(node) = self.nodes[row] else { continue };
            let layout = &self.params[row].layout.arrangement;
            if ![Axis::X, Axis::Y].into_iter().any(|axis| crate::arrangement::layout_reads_of(layout, crate::arrangement::Phase::Allocate, axis == Axis::Y).chain) {
                continue;
            }
            if table.is_empty() {
                table.resize(self.nodes.len(), 0);
            }
            let mut previous = 1;
            let mut next = node.first();
            while let Some(child) = next {
                if child >= table.len() { break; }
                table[child] = previous;
                previous = child as u32 + 2;
                next = self.nodes[child].and_then(|node| node.next());
            }
        }
    }

    fn evaluate<A: Kernel<NodeId = NodeKey>>(
        &mut self,
        source: &mut A,
        rebuilt: bool,
        all_dirty: bool,
        mark_placement: bool,
    ) -> usize {
        // A pass: each chain's fold starts over.
        self.data.lane_memos.clear();
        let skip_hidden = self.covers_visibility && self.active_nodes != self.indices.len();
        let warm_sweep = all_dirty
            && !rebuilt
            && !mark_placement
            && !skip_hidden
            && self.tail.is_none()
            && !self.any_turned
            && !self.isolated;
        if warm_sweep {
            self.prepare_warm();
        }
        let mut host = Host::new(
            source,
            &self.nodes,
            &self.params,
            &mut self.records,
            &mut self.data,
            self.root,
        );
        host.text_widths = Some((&mut self.text_widths, &mut self.cached_text_widths));
        if self.isolated { host.begin_isolated(); }
        host.prepare_wrap_output = all_dirty && self.ready_wrap_placement;
        if host.prepare_wrap_output && !host.data.packed_stack_leaves.groups.is_empty() {
            host.data
                .packed_stack_leaves
                .clear::<crate::vec_memory::RustVec>();
        }
        if rebuilt || core::mem::take(&mut self.assign_grids) {
            assign_count_grids(&mut host, &self.count_grids);
        }
        let ordinary_placement = self.initial_tail_from.take().unwrap_or(usize::MAX);
        // A grid's Final and assigned tracks precede its dependent Fill
        // producers. Share the track division for siblings in this sweep.
        let mut grid_tracks = Xy::new(None, None);
        if warm_sweep && let Some(warm) = &self.warm_execution {
            let wraps = self
                .wrap_leaves
                .as_ref()
                .filter(|_| host.prepare_wrap_output);
            let execution = wraps.map_or(warm.as_slice(), |program| program.slots.as_slice());
            warm::execute(
                &mut host,
                execution,
                &self.stack_shares,
                &mut grid_tracks,
                &self.stack_fit,
                &self.warm_runs,
                wraps,
            );
            return warm.len();
        }
        let vertices = &self.vertices;
        let context = SlotContext { vertices, skip_hidden, all_dirty, rebuilt, mark_placement, ordinary_placement };
        let mut compute = |host: &mut Host<'_, A>, slot: ScheduledSlot| {
            if host.worker.is_some() {
                slot_host::isolated(host, |isolated| evaluate_slot(isolated, slot, &context, &mut grid_tracks))
            } else {
                evaluate_slot(host, slot, &context, &mut grid_tracks)
            }
        };
        // A back edge's reader sees its producer's fresh provisional value, as
        // in the full solver's search, and the producer keeps its own value.
        // The verified `inject` and `restore` (`crate::cycle_cut`) do both.
        let back_edges = &self.back_edges;
        let mut saved = Vec::new();
        // Each slot evaluates, then commits its output (`SlotOutput`).
        let mut finish = |host: &mut Host<'_, A>, slot: ScheduledSlot| {
            host.begin_slot();
            let result = if back_edges.is_empty() {
                compute(host, slot)
            } else {
                let reader = slot.logical(vertices);
                let (start, end) = crate::cycle_cut::reader_range(back_edges, reader);
                if start == end {
                    compute(host, slot)
                } else {
                    crate::cycle_cut::inject(host, back_edges, start, end, &mut saved);
                    let result = compute(host, slot);
                    crate::cycle_cut::restore(host, back_edges, reader, start, end, &saved);
                    result
                }
            };
            host.commit_slot();
            result
        };
        if all_dirty {
            let computed = self
                .execution
                .iter()
                .copied()
                .map(|slot| finish(&mut host, slot).0)
                .sum();
            host.end_isolated();
            return computed;
        }

        // Readers are always later in the schedule, even in the same word.
        // Taking the lowest bit visits only scheduled producers reached by
        // edits. The verified sweep (`crate::dirty_sweep`) runs the schedule.
        let mut step = WarmStep {
            host: &mut host,
            finish: &mut finish,
            grid_memo: &mut self.grid_memo,
            mark_placement,
        };
        let computed = crate::dirty_sweep::sweep(
            &mut self.dirty,
            &self.execution,
            &self.execution_ranks,
            &self.graph,
            &mut step,
        );
        host.end_isolated();
        self.grid_memo.save(&host);
        computed
    }

    fn place<A: Kernel<NodeId = NodeKey>>(&mut self, source: &mut A, prepared_wrap: bool) {
        if !self.any_turned && (self.place_full_plan(source) || self.place_start_stacks(source, false)) {
            return;
        }
        self.place_general::<_, false>(source, prepared_wrap);
    }

    fn place_general<A: Kernel<NodeId = NodeKey>, const PARTIAL: bool>(
        &mut self,
        source: &mut A,
        prepared_wrap: bool,
    ) {
        let output = self
            .grid_memo
            .prepare_output(self.data.window_size, self.data.pixel_scale);
        let mut host = Host::new(
            source,
            &self.nodes,
            &self.params,
            &mut self.records,
            &mut self.data,
            self.root,
        );
        if output.is_none() {
            host.without_grid_output()
                .place_nodes_with::<PARTIAL>(prepared_wrap);
            return;
        }
        host.grid_output = output;
        host.place_nodes_with::<PARTIAL>(prepared_wrap);
        if let Some(output) = host.grid_output.take() {
            output.finish();
        }
    }
}

fn direct_size(
    nodes: &[Option<Node>],
    params: &ParamsColumn,
    node: usize,
    axis: Axis,
    kind: Kind,
) -> (DirectSize, u32) {
    let style = &params[node];
    if kind == Kind::Final {
        // A chained item's Final across its chain (`Reads::chain`): the
        // items after it follow where it ends, which can move while its own
        // size stays. The general path notifies them every time.
        let chained = !style.item.free_placement && nodes[node].and_then(Node::parent).is_some_and(|parent| {
            let along = if style.node.turned { axis } else { axis.other() };
            crate::arrangement::layout_reads_of(&params[parent].layout.arrangement, crate::arrangement::Phase::Allocate, along == Axis::Y).chain
        });
        if chained {
            return (DirectSize::Generic, 0);
        }
        return (
            match sizing_finish::unbounded_final_input(style, axis) {
                Some(false) => DirectSize::Final,
                Some(true) => DirectSize::IntrinsicFinal,
                None => DirectSize::Generic,
            },
            0,
        );
    }
    // A turned node's Fill reads its parent on its other axis: the
    // finisher's path (`sizing_finish::parent_slot`), not these shortcuts.
    if kind != Kind::Regular
        || !matches!(style.rules.size[axis], Size::Fill)
        || !params.extensions(node).sizing_within(crate::specializations::DIRECT_SIZE)
    {
        return (DirectSize::Generic, 0);
    }
    let Some(parent) = nodes[node].and_then(Node::parent) else {
        return (DirectSize::ViewportFill, 0);
    };
    // A parent that keeps its children off its corners insets them by its
    // outline: the general path.
    if params[parent].layout.containment.avoids_corners() {
        return (DirectSize::Generic, 0);
    }
    // The parent's specialization (`arrangement`): which fast path sizes a
    // child's Fill directly. A layout none of them claims is general.
    let layout = &params[parent].layout.arrangement;
    let direct = if let Some(stack) = crate::arrangement::stack(layout) {
        if style.item.free_placement {
            // Out of the flow: the parent's box less its margins.
            DirectSize::ParentFillMargins
        } else if stack.axis == axis {
            DirectSize::StackFill
        } else {
            DirectSize::ParentFillMargins
        }
    } else if let Some(wrap) = crate::arrangement::wrap(layout) {
        if style.item.free_placement {
            DirectSize::Generic
        } else if wrap.axis == axis {
            DirectSize::WrapMainFill
        } else {
            DirectSize::WrapCrossFill
        }
    } else if style.item.free_placement {
        DirectSize::ParentFillMargins
    } else if matches!(layout, ChildrenLayout::Free) {
        DirectSize::ParentFill
    } else if crate::arrangement::equal_cells(&params[parent]) {
        DirectSize::GridFill
    } else {
        // Template tracks differ per column or row.
        DirectSize::Generic
    };
    match u32::try_from(parent) {
        Ok(parent) => (direct, parent),
        Err(_) => (DirectSize::Generic, 0),
    }
}

fn breadth_first<A: Kernel<NodeId = NodeKey>>(
    source: &A,
    population: usize,
    keys: &mut Vec<WalkNode>,
) -> Result<(), BatchLayoutError> {
    keys.clear();
    keys.try_reserve_exact(population)?;
    let root = source.root();
    if population == 0 || source.parent(root).is_some() {
        return Err(BatchLayoutError::InvalidGraph);
    }
    keys.push(WalkNode {
        key: root,
        parent: NO_ROW,
        first: NO_ROW,
        next: NO_ROW,
        dense: NO_ROW,
    });
    let mut cursor = 0;
    while let Some(row) = keys.get(cursor) {
        let parent = row.key;
        let first = keys.len();
        let mut child = source.first_child(parent);
        while let Some(key) = child {
            if keys.len() >= population || source.parent(key) != Some(parent) {
                return Err(BatchLayoutError::InvalidGraph);
            }
            child = source.next_sibling(key);
            keys.push(WalkNode {
                key,
                parent: cursor,
                first: NO_ROW,
                next: child.map_or(NO_ROW, |_| keys.len() + 1),
                dense: NO_ROW,
            });
        }
        if keys.len() != first {
            keys[cursor].first = first;
        }
        cursor += 1;
    }
    if keys.len() != population {
        return Err(BatchLayoutError::InvalidGraph);
    }
    Ok(())
}

fn enqueue(
    tasks: &mut [Option<CaptureTask>],
    pending: &mut Vec<usize>,
    task: Request<usize>,
) -> Result<usize, BatchLayoutError> {
    let vertex = task
        .node
        .checked_mul(N_SLOTS)
        .and_then(|base| base.checked_add(slot_index(task.axis(), task.kind)))
        .ok_or(BatchLayoutError::InvalidGraph)?;
    let queued = CaptureTask {
        kind: task.kind,
        vertical: task.vertical,
    };
    let entry = tasks
        .get_mut(vertex)
        .ok_or(BatchLayoutError::InvalidGraph)?;
    match entry {
        Some(existing) if *existing != queued => {
            return Err(BatchLayoutError::InvalidGraph);
        }
        Some(_) => {}
        None => {
            push(pending, vertex)?;
            *entry = Some(queued);
        }
    }
    Ok(vertex)
}

fn refill<T: Clone>(result: &mut Vec<T>, len: usize, value: T) -> Result<(), BatchLayoutError> {
    result.clear();
    result.try_reserve_exact(len)?;
    result.resize(len, value);
    Ok(())
}

fn reserve_rows<T: Clone>(
    result: &mut Vec<T>,
    len: usize,
    empty: T,
    first_capture: bool,
) -> Result<(), BatchLayoutError> {
    if first_capture {
        result.clear();
        result.try_reserve_exact(len)?;
        Ok(())
    } else {
        refill(result, len, empty)
    }
}

fn push<T>(values: &mut Vec<T>, value: T) -> Result<(), BatchLayoutError> {
    values.try_reserve(1)?;
    values.push(value);
    Ok(())
}

struct Requests<'a, A> {
    host: &'a A,
    inputs: &'a mut Vec<Request<usize>>,
    failed: bool,
}

impl ScheduledSlot {
    #[inline(always)]
    fn node(&self, vertices: &Vertices) -> usize {
        vertices.row(self.vertex)
    }

    /// Its index among its node's slots.
    #[inline(always)]
    fn index(&self) -> usize {
        slot_index(if self.vertical { Axis::Y } else { Axis::X }, self.kind)
    }

    /// Its logical vertex, `row * N_SLOTS + index`, as back edges name it.
    #[inline(always)]
    fn logical(&self, vertices: &Vertices) -> usize {
        self.node(vertices) * N_SLOTS + self.index()
    }
}

impl crate::dirty_sweep::Scheduled for ScheduledSlot {
    #[inline(always)]
    fn vertex(&self) -> usize {
        self.vertex
    }
}

/// Builds the scheduled slot of each requested vertex.
struct SlotPlan<'a> {
    nodes: &'a [Option<Node>],
    params: &'a ParamsColumn,
    ready: &'a [bool],
    tasks: &'a [Option<CaptureTask>],
    /// The vertex of `tasks[0]`.
    base: usize,
    vertices: &'a Vertices,
}

impl crate::dirty_sweep::Plan for SlotPlan<'_> {
    type Slot = ScheduledSlot;

    fn slot(&self, vertex: usize) -> Option<ScheduledSlot> {
        let local = vertex.checked_sub(self.base)?;
        let CaptureTask { kind, vertical } = self.tasks.get(local).copied().flatten()?;
        let prepared = self.ready[vertex];
        let node = self.vertices.row(vertex);
        if node == usize::MAX {
            return None;
        }
        let (direct, parent) = if prepared {
            (DirectSize::Generic, 0)
        } else {
            let axis = if vertical { Axis::Y } else { Axis::X };
            direct_size(self.nodes, self.params, node, axis, kind)
        };
        Some(ScheduledSlot {
            vertex,
            kind,
            vertical,
            prepared,
            direct,
            parent,
        })
    }
}

/// One slot of the incremental sweep: run it, then try the grid memo when
/// the slot is a memoized group's boundary. A restored group's readers were
/// notified by the restore.
struct WarmStep<'s, 'h, A: Kernel<NodeId = NodeKey>, F> {
    host: &'s mut Host<'h, A>,
    finish: &'s mut F,
    grid_memo: &'s mut grid_memo::GridMemo,
    mark_placement: bool,
}

impl<'h, A, F> crate::dirty_sweep::SweepStep for WarmStep<'_, 'h, A, F>
where
    A: Kernel<NodeId = NodeKey>,
    F: FnMut(&mut Host<'h, A>, ScheduledSlot) -> (usize, bool),
{
    type Slot = ScheduledSlot;

    #[inline(always)]
    fn run(&mut self, slot: ScheduledSlot, dirty: &mut Vec<u64>) -> (usize, bool) {
        let (ran, changed) = (self.finish)(self.host, slot);
        let restored = ran != 0
            && self.grid_memo.boundary == Some(slot.vertex)
            && !self.host.data.sizing_warned
            && self.grid_memo.restore(self.host, dirty, self.mark_placement);
        (ran, changed && !restored)
    }
}

struct DirtySlots<'a, A> {
    host: &'a A,
    dirty: &'a mut [u64],
    ranks: &'a [usize],
    vertices: &'a Vertices,
}

const DIRTY_WORD_BITS: usize = u64::BITS as usize;

/// What a row's text width cache holds before a measurement: the word of a
/// width one unit below zero. A measurer that returns exactly that is
/// measured again each time, which repeatable measurements make harmless.
const UNMEASURED: u64 = u64::MAX;

#[inline]
fn mark_dirty(dirty: &mut [u64], rank: usize) {
    if rank != usize::MAX {
        dirty[rank / DIRTY_WORD_BITS] |= 1 << (rank % DIRTY_WORD_BITS);
    }
}

impl<A: Solve<NodeId = usize>> readers::Model for DirtySlots<'_, A> {
    type Id = usize;
}

impl<A: Solve<NodeId = usize>> readers::Access for DirtySlots<'_, A> {
    fn parameters(&self, node: usize) -> &LayoutParams {
        self.host.node_layout_params(node)
    }
    fn read_declaration(&self, node: usize, axis: Axis, kind: Kind) -> Option<Size> {
        self.host.read_size(node, axis, kind)
    }
    fn parent_id(&self, node: usize) -> Option<usize> {
        self.host.parent(node)
    }
    fn first_id(&self, node: usize) -> Option<usize> {
        self.host.first_child(node)
    }
    fn following_id(&self, node: usize) -> Option<usize> {
        self.host.next_sibling(node)
    }
    fn enqueue(&mut self, node: usize, axis: Axis, kind: Kind) {
        if let Some(vertex) = self.vertices.of(node, slot_index(axis, kind)) {
            mark_dirty(self.dirty, self.ranks[vertex]);
        }
    }
}

impl<A: sizing_requests::RequestSource<Id = usize>> RequestModel for Requests<'_, A> {
    type Id = usize;
    type Source = A;
}

impl<A: sizing_requests::RequestSource<Id = usize>> RequestAccess for Requests<'_, A> {
    fn source(&self) -> &A {
        self.host
    }

    fn emit(&mut self, request: Request<usize>) {
        if !self.failed {
            self.failed = push(self.inputs, request).is_err();
        }
    }
}

/// The `GRID_OUTPUT` of a host whose grid output is gone. Every use of it
/// also checks `grid_output`, so it only saves the check: `compact` builds
/// keep one copy of the placement instead.
const GRID_OUTPUT_WITHOUT: bool = cfg!(feature = "compact");

struct Host<'a, A, const GRID_OUTPUT: bool = true> {
    source: &'a mut A,
    nodes: &'a [Option<Node>],
    params: &'a ParamsColumn,
    records: &'a mut [NodeLayoutData],
    data: &'a mut LayoutData<usize>,
    root: usize,
    text_widths: Option<(&'a mut [u64], &'a mut bool)>,
    grid_output: Option<grid_memo::GridOutput<'a>>,
    prepare_wrap_output: bool,
    /// An ordered sweep marks the placement of each Final it changes.
    mark_final: bool,
    /// The summed stacks an ordered sweep keeps (`stack_sums`).
    sums: Option<&'a mut stack_sums::StackSums>,
    /// The output of the slot being evaluated, applied by `commit_slot`
    /// (`docs/history/PARALLEL.md`, R2); kept across slots so its storage is reused.
    output: SlotOutput,
    /// Isolated evaluation (`docs/history/PARALLEL.md`, R2): the frame data each slot
    /// evaluates with (`slot_host::isolated`); `None` in direct evaluation,
    /// which writes the frame in place.
    worker: Option<alloc::boxed::Box<LayoutData<usize>>>,
}

/// The records a slot changed in isolated evaluation: each one's state
/// before the slot, and its working copy (`slot_host::SlotHost`).
#[derive(Default)]
struct Overlay {
    touched: Vec<(usize, NodeLayoutData, NodeLayoutData)>,
}

impl Overlay {
    /// Merge into `records` exactly what each working copy changed: the
    /// phase bits, the value and line words, and the other fields, so two
    /// slots of one node that change different parts of its record both
    /// land.
    fn commit(&mut self, records: &mut [NodeLayoutData]) {
        for (node, before, after) in self.touched.drain(..) {
            let record = &mut records[node];
            let changed = before.flags.0 ^ after.flags.0;
            record.flags.0 = (record.flags.0 & !changed) | (after.flags.0 & changed);
            for index in 0..N_SLOTS {
                if before.values[index].to_bits() != after.values[index].to_bits() {
                    record.values[index] = after.values[index];
                }
            }
            for word in 0..2 {
                if before.parent_flow[word] != after.parent_flow[word] {
                    record.parent_flow[word] = after.parent_flow[word];
                }
            }
            if before.placement != after.placement { record.placement = after.placement; }
            if before.prepared_placement != after.prepared_placement { record.prepared_placement = after.prepared_placement; }
            if before.n_placed_children != after.n_placed_children { record.n_placed_children = after.n_placed_children; }
            if before.topology_index() != after.topology_index() { record.set_topology_index(after.topology_index()); }
        }
    }
}

/// What a slot's evaluation leaves for its commit, besides its value: the
/// warnings it raised and the placement mark its change calls for, applied
/// in the slot's turn (`Host::commit_slot`). Outside a slot (`active`
/// false), warnings go straight to the source.
#[derive(Default)]
struct SlotOutput {
    active: bool,
    warnings: Vec<LayoutWarning<usize>>,
    mark: Option<(usize, PlacementMark)>,
}

/// A slot's change to its node's placement: its Final moved on an axis, or
/// another of its sizes (`affects_siblings` when siblings follow it).
#[derive(Clone, Copy)]
enum PlacementMark {
    Final(Axis),
    Sized { affects_siblings: bool },
}

/// The frame's settings a slot's evaluation reads (`evaluate_slot`).
struct SlotContext<'a> {
    vertices: &'a Vertices,
    skip_hidden: bool,
    all_dirty: bool,
    rebuilt: bool,
    mark_placement: bool,
    ordinary_placement: usize,
}

/// What evaluating a slot needs of its host, besides the solver's tree
/// interface: the batch frame's shortcuts and outputs. The frame's own
/// `Host` writes in place; an isolated slot's host writes its own output.
trait SlotEval: Kernel<NodeId = usize> {
    fn record(&self, id: usize) -> &NodeLayoutData;
    fn record_mut(&mut self, id: usize) -> &mut NodeLayoutData;
    /// The window the frame is solved for.
    fn window_size(&self) -> Xy<Lu>;
    /// The frame's links and parameters (`direct_size`).
    fn frame_links(&self) -> (&[Option<Node>], &ParamsColumn);
    fn mark_slot(&mut self, node: usize, mark: PlacementMark);
    fn reset_wrap_output(&mut self, node: usize);
    fn finish_wrap_output(&mut self, node: usize, axis: Axis, kind: Kind);
}

impl<A: Kernel<NodeId = NodeKey>> SlotEval for Host<'_, A> {
    #[inline(always)]
    fn record(&self, id: usize) -> &NodeLayoutData { Host::record(self, id) }
    #[inline(always)]
    fn record_mut(&mut self, id: usize) -> &mut NodeLayoutData { Host::record_mut(self, id) }
    #[inline(always)]
    fn window_size(&self) -> Xy<Lu> { self.data.window_size }
    #[inline(always)]
    fn frame_links(&self) -> (&[Option<Node>], &ParamsColumn) { (self.nodes, self.params) }
    #[inline(always)]
    fn mark_slot(&mut self, node: usize, mark: PlacementMark) { Host::mark_slot(self, node, mark) }
    #[inline(always)]
    fn reset_wrap_output(&mut self, node: usize) { Host::reset_wrap_output(self, node) }
    #[inline(always)]
    fn finish_wrap_output(&mut self, node: usize, axis: Axis, kind: Kind) { Host::finish_wrap_output(self, node, axis, kind) }
}

/// Evaluate one scheduled slot on `host`: a direct size, an unbounded
/// Final, or the verified finisher; then the placement mark its change
/// calls for. Returns whether it ran and whether its readers must run.
#[inline(always)]
fn evaluate_slot<E: SlotEval>(host: &mut E, slot: ScheduledSlot, context: &SlotContext<'_>, grid_tracks: &mut Xy<Option<GridFillTrack>>) -> (usize, bool) {
    let node = slot.node(context.vertices);
    if context.skip_hidden && host.node_layout_params(node).node.disabled {
        return (0, false);
    }
    if slot.prepared {
        return (0, true);
    }
    let kind = slot.kind;
    let axis = if slot.vertical { Axis::Y } else { Axis::X };
    let previous = (!context.all_dirty).then(|| host.get_solved_value(node, axis, kind).to_bits());
    let direct = slot.direct;
    let parent = slot.parent as usize;
    let fill = direct::direct_fill(&*host, direct, node, parent, axis, &mut grid_tracks[axis]);
    if let Some(value) = fill {
        host.record_mut(node).publish_slot(slot.index(), value);
        return (1, previous.is_none_or(|bits| bits != value.to_bits()));
    }
    let wrap_share = kind == Kind::EvenShare
        && crate::arrangement::wrap(&host.node_layout_params(node).layout.arrangement).is_some();
    if matches!(direct, DirectSize::Final | DirectSize::IntrinsicFinal)
        && host.record_mut(node).try_finish_unbounded_final::<RustFloat>(
            axis,
            matches!(direct, DirectSize::IntrinsicFinal),
        )
    {
        let value = host.record(node).values[slot.index()];
        let changed = previous.is_none_or(|bits| bits != value.to_bits());
        let refresh_count_grid = context.rebuilt
            && !context.all_dirty
            && crate::arrangement::any_grid(&host.node_layout_params(node).layout.arrangement) && host.node_layout_params(node).grid_fixed_count().is_some();
        if context.mark_placement {
            if changed {
                host.mark_slot(node, PlacementMark::Final(axis));
            } else if refresh_count_grid {
                host.mark_slot(node, PlacementMark::Sized { affects_siblings: false });
            }
        }
        return (1, changed || refresh_count_grid);
    }
    let margins_changed = false;
    {
        host.node_layout_data_mut(node)
            .flags
            .set_state(axis, kind, UNSOLVED);
        if wrap_share {
            host.reset_wrap_output(node);
        }
        if context.rebuilt {
            host.finish_slot(Slot { node, axis, kind });
        } else {
            host.finish_numeric_slot(sizing_requests::target(node, slot.vertical, kind));
        }
        host.finish_wrap_output(node, axis, kind);
    }
    // Grid assignments and flow summaries are separate outputs of
    // their producers. Always notify readers of those slots.
    let changed_word = previous
        .is_none_or(|bits| bits != host.get_solved_value(node, axis, kind).to_bits());
    let final_changed = kind == Kind::Final && changed_word;
    let wrote_placement = wrap_share
        || margins_changed
        || kind == Kind::Flow
        // A link of its parent's chain: the next item's lane follows it.
        || (kind == Kind::Final && host.chained_final(node, axis))
        || (kind == Kind::Final
            && (host.width_grid_main_axis(node) == Some(axis)
                // A template grid's Final also writes its resolved tracks.
                || crate::grid_content::templated(*host.node_layout_params(node), axis == Axis::Y)
                || (context.rebuilt
                    && !context.all_dirty
                    && crate::arrangement::any_grid(&host.node_layout_params(node).layout.arrangement) && host.node_layout_params(node).grid_fixed_count().is_some())));
    if context.mark_placement && node < context.ordinary_placement {
        if final_changed {
            host.mark_slot(node, PlacementMark::Final(axis));
        } else if wrote_placement {
            host.mark_slot(node, PlacementMark::Sized { affects_siblings: margins_changed });
        }
    }
    (1, changed_word || wrote_placement)
}

struct GridFillTrack {
    parent: usize,
    track: sizing_finish::GridTrack,
    unit_extent: Lu,
}

impl<'a, A> Host<'a, A> {
    fn new(
        source: &'a mut A,
        nodes: &'a [Option<Node>],
        params: &'a ParamsColumn,
        records: &'a mut [NodeLayoutData],
        data: &'a mut LayoutData<usize>,
        root: usize,
    ) -> Self {
        Self {
            source,
            nodes,
            params,
            records,
            data,
            root,
            text_widths: None,
            grid_output: None,
            prepare_wrap_output: false,
            mark_final: false,
            sums: None,
            output: SlotOutput::default(),
            worker: None,
        }
    }

    fn without_grid_output(self) -> Host<'a, A, GRID_OUTPUT_WITHOUT> {
        Host {
            source: self.source,
            nodes: self.nodes,
            params: self.params,
            records: self.records,
            data: self.data,
            root: self.root,
            text_widths: self.text_widths,
            grid_output: None,
            prepare_wrap_output: self.prepare_wrap_output,
            mark_final: self.mark_final,
            sums: self.sums,
            output: self.output,
            worker: self.worker,
        }
    }
}

impl<A, const GRID_OUTPUT: bool> crate::cycle_cut::SlotValues for Host<'_, A, GRID_OUTPUT> {
    #[inline]
    fn value(&self, slot: usize) -> Lu {
        self.record(slot / N_SLOTS).values[slot % N_SLOTS]
    }

    #[inline]
    fn set_value(&mut self, slot: usize, value: Lu) {
        self.record_mut(slot / N_SLOTS).values[slot % N_SLOTS] = value;
    }

    #[inline]
    fn provisional(&self, slot: usize) -> Lu {
        crate::node_data::EMPTY_VALUES[slot % N_SLOTS]
    }
}

impl<A, const GRID_OUTPUT: bool> Host<'_, A, GRID_OUTPUT> {
    #[inline(always)]
    fn record(&self, id: usize) -> &NodeLayoutData {
        &self.records[id]
    }

    #[inline(always)]
    fn record_mut(&mut self, id: usize) -> &mut NodeLayoutData {
        &mut self.records[id]
    }

    #[inline(always)]
    fn node(&self, id: usize) -> Option<Node> {
        self.nodes.get(id).copied().flatten()
    }

}

/// The batch frame's direct sizes, read through `SlotEval`: what a slot
/// takes from its parent's space without the general finisher.
mod direct {
    use super::*;

    #[inline(always)]
    pub(super) fn direct_fill<E: SlotEval + ?Sized>(
        host: &E,
        direct: DirectSize,
        node: usize,
        parent: usize,
        axis: Axis,
        grid_track: &mut Option<GridFillTrack>,
    ) -> Option<Lu> {
        match direct {
            DirectSize::ViewportFill => Some(host.window_size()[axis]),
            DirectSize::ParentFill => Some(parent_inner(host, parent, axis)),
            DirectSize::ParentFillMargins => Some(sizing_finish::inside_margins::<RustFloat>(
                parent_inner(host, parent, axis),
                crate::flow::margins(host.node_layout_params(node), axis),
            )),
            DirectSize::StackFill => Some(
                host.record(parent).values[slot_index(axis, Kind::EvenShare)]
                    * host.node_layout_params(node).item.fill_weight,
            ),
            DirectSize::WrapMainFill => {
                let record = host.record(parent);
                let share = if record.flags.0 & NodeFlags::WRAP_CONTAINER == 0 {
                    record.values[slot_index(axis, Kind::EvenShare)]
                } else {
                    wrap_value(host, 
                        node,
                        parent,
                        axis,
                        Kind::EvenShare,
                        crate::flow::wrap_metrics::Metric::Share,
                    )
                };
                Some(share * host.node_layout_params(node).item.fill_weight)
            }
            DirectSize::WrapCrossFill => {
                let extent = wrap_value(host, 
                    node,
                    parent,
                    axis,
                    Kind::Flow,
                    crate::flow::wrap_metrics::Metric::Cross,
                );
                Some(sizing_finish::inside_margins::<RustFloat>(
                    extent,
                    crate::flow::margins(host.node_layout_params(node), axis),
                ))
            }
            DirectSize::GridFill => grid_fill(host, node, parent, axis, grid_track),
            _ => None,
        }
    }

    #[inline(always)]
    pub(super) fn wrap_value<E: SlotEval + ?Sized>(
        host: &E,
        child: usize,
        parent: usize,
        axis: Axis,
        producer: Kind,
        metric: crate::flow::wrap_metrics::Metric,
    ) -> Lu {
        if host.record(parent).flags.check_state(axis, producer) == SOLVED {
            Lu::from_bits(crate::flow::wrap_metrics::read_metric(
                &host.record(child).parent_flow,
                metric,
            ))
        } else {
            Lu::ZERO
        }
    }

    #[inline(always)]
    pub(super) fn parent_inner<E: SlotEval + ?Sized>(host: &E, parent: usize, axis: Axis) -> Lu {
        let size = host.record(parent).values[slot_index(axis, Kind::Final)];
        sizing_finish::content_of::<RustFloat>(host.node_layout_params(parent), axis, size)
    }

    #[inline]
    pub(super) fn grid_fill<E: SlotEval + ?Sized>(
        host: &E,
        node: usize,
        parent: usize,
        axis: Axis,
        cached: &mut Option<GridFillTrack>,
    ) -> Option<Lu> {
        if cached.as_ref().is_none_or(|entry| entry.parent != parent) {
            let params = host.node_layout_params(parent);
            let ChildrenLayout::Grid {
                spacing_x,
                spacing_y, columns: _, main_axis: _, backfill: _, lanes: _ } = params.layout.arrangement
            else {
                return None;
            };
            let record = host.record(parent);
            let size = record.values[slot_index(axis, Kind::Final)];
            let inner =
                sizing_finish::inner::<RustFloat>(size, sizing_finish::padding(params, axis));
            let spacing = if axis == Axis::X {
                spacing_x
            } else {
                spacing_y
            };
            let track = sizing_finish::GridTrack::new::<RustFloat>(
                inner,
                record.grid_lines()[axis],
                spacing,
            );
            let unit_extent = track.extent::<RustFloat>(1);
            *cached = Some(GridFillTrack {
                parent,
                track,
                unit_extent,
            });
        }
        let entry = cached.as_ref()?;
        let style = host.node_layout_params(node);
        let span = style.item.grid_span[axis];
        let extent = if span <= 1 {
            entry.unit_extent
        } else {
            entry.track.extent::<RustFloat>(span)
        };
        Some(sizing_finish::inside_margins::<RustFloat>(
            extent,
            crate::flow::margins(style, axis),
        ))
    }
}

const ABSENT: LayoutParams = LayoutParams {
    node: NodeParams { disabled: true, ..LayoutParams::DEFAULT.node },
    ..LayoutParams::DEFAULT
};

impl<A: Kernel<NodeId = NodeKey>, const GRID_OUTPUT: bool> Kernel
    for Host<'_, A, GRID_OUTPUT>
{
    type NodeId = usize;

    #[inline(always)]
    fn root(&self) -> usize {
        self.root
    }
    #[inline(always)]
    fn parent(&self, id: usize) -> Option<usize> {
        self.node(id)?.parent()
    }
    #[inline(always)]
    fn first_child(&self, id: usize) -> Option<usize> {
        if GRID_OUTPUT
            && self
                .grid_output
                .as_ref()
                .is_some_and(|output| output.parent == id && output.replayed)
        {
            return None;
        }
        self.node(id)?.first()
    }
    #[inline(always)]
    fn next_sibling(&self, id: usize) -> Option<usize> {
        self.node(id)?.next()
    }
    fn previous_sibling(&self, id: usize) -> Option<usize> {
        // The children of chaining nodes are linked backward (`link_chains`).
        match self.data.chain_previous.get(id).copied() {
            Some(1) => None,
            Some(link) if link >= 2 => Some(link as usize - 2),
            _ => {
                let mut previous = None;
                let mut next = self.first_child(self.parent(id)?);
                while let Some(child) = next {
                    if child == id { return previous; }
                    previous = Some(child);
                    next = self.next_sibling(child);
                }
                None
            }
        }
    }
    #[inline(always)]
    fn node_layout_params(&self, id: usize) -> &LayoutParams {
        self.params.get(id).unwrap_or(&ABSENT)
    }
    #[inline(always)]
    fn stack_units(&self, id: usize, vertical: bool) -> Option<i128> {
        self.sums.as_ref()?.total(id, vertical)
    }
    #[inline(always)]
    fn node_layout_data(&self, id: usize) -> &NodeLayoutData {
        self.record(id)
    }
    #[inline(always)]
    fn node_layout_data_mut(&mut self, id: usize) -> &mut NodeLayoutData {
        self.record_mut(id)
    }
    #[inline(always)]
    fn layout_data(&mut self) -> &mut LayoutData<usize> {
        self.data
    }
    fn measure_text_width(&mut self, id: usize) -> Lu {
        let Some(node) = self.node(id) else {
            return Lu::ZERO;
        };
        if let Some((widths, cached)) = &mut self.text_widths {
            if widths[id] == UNMEASURED {
                widths[id] = self.source.measure_text_width(node.key).to_bits();
            }
            **cached = true;
            return Lu::from_bits(widths[id]);
        }
        self.source.measure_text_width(node.key)
    }
    fn measure_text_min_width(&mut self, id: usize) -> Lu {
        self.node(id).map_or(Lu::ZERO, |node| self.source.measure_text_min_width(node.key))
    }
    fn measure_text_height(&mut self, id: usize, width: Option<Lu>) -> Lu {
        self.node(id)
            .map_or(Lu::ZERO, |node| self.source.measure_text_height(node.key, width))
    }
    fn measure_content(&mut self, id: usize, input: ContentMeasureInput) -> Xy<Lu> {
        self.node(id).map_or(Xy::new_symm(Lu::ZERO), |node| {
            self.source.measure_content(node.key, input)
        })
    }
    #[inline(always)]
    fn write_output_rect(&mut self, id: usize, absolute: XyRect, local: XyRect) {
        if let Some(node) = self.node(id) {
            self.source.write_output_rect(node.key, absolute, local);
            if GRID_OUTPUT && let Some(output) = &mut self.grid_output {
                output.write(self.source, id, node.key, absolute, local);
            }
        }
    }
    fn layout_warning(&mut self, warning: LayoutWarning<usize>) {
        // A slot's warnings are its output, forwarded at its commit.
        if self.output.active {
            self.output.warnings.push(warning);
            return;
        }
        let root = self.source.root();
        let warning = warning.map_node(|id| self.node(id).map_or(root, |node| node.key));
        self.source.layout_warning(warning);
    }
}

/// Place the items of every grid with a fixed column count in its cells:
/// what a pass does first when the frame was rebuilt or a grid's items
/// changed (`Frame::assign_grids`), in either evaluator.
fn assign_count_grids<A: Kernel<NodeId = NodeKey>>(host: &mut Host<'_, A>, count_grids: &[usize]) {
    for &node in count_grids {
        if host.node_layout_params(node).node.disabled {
            continue;
        }
        if let ChildrenLayout::Grid { main_axis, backfill, columns: _, spacing_x: _, spacing_y: _, lanes: _ } = host.node_layout_params(node).layout.arrangement
            && let Some(count) = host.node_layout_params(node).grid_fixed_count()
        {
            host.assign_grid_cells(node, count as usize, Lu::count_wide(count as u128), main_axis, backfill);
        }
    }
}
