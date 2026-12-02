//! Ordered frames: the hybrid model's evaluator for trees whose sizing
//! dependencies follow the tree.
//!
//! Layout is an attribute grammar. Each node's slots are attribute
//! instances, and `sizing_requests::inputs` gives the semantic functions'
//! local dependencies: every input names the slot's own node, its parent or
//! one of its children. The batch scheduler evaluates the grammar
//! dynamically. It captures the instance graph, orders it with Pearce–Kelly
//! and stores the order and edges for every slot. That is the most general
//! evaluator, and it pays per instance for it.
//!
//! Most trees need none of that. Their productions (Free and Stack containers
//! with fixed, fractional, fill and intrinsic sizes) have a static visit
//! sequence in Kastens's sense, the same one Blink's LayoutNG uses: sizes
//! that depend on content go up, sizes that depend on the parent come down,
//! and the X axis precedes Y, because a wrapped text's height reads its
//! width. An ordered frame evaluates that sequence with no per-slot storage:
//!
//! * A fully dirty frame (the first, a rebuild, an invalidation) walks the
//!   sequence once (`Plan::walk`): rows bucketed by depth, content sizes up,
//!   then each level's parent-relative sizes, its parents' shares and its
//!   share readers.
//! * An edit seeds the slots it changes (`readers`, as the scheduler does) and
//!   sweeps them in static rank order (`Pending::sweep`), recomputing each
//!   with the scheduler's own per-slot steps (`compute`). A slot whose value
//!   changed wakes its readers, found by `Plan::readers` among the slots of
//!   its node, its parent and its children instead of stored edges.
//!
//! The frame is ordered only when its instance satisfies Kastens's condition,
//! which certification (`ordered_plan::settle`) checks on every rebuild and
//! tail append: each live slot's inputs, as the request dispatcher gives
//! them, must precede it in the sequence, and the reader search must find
//! the slot from each of them. A frame that fails (aspect ratios across axes,
//! wrapping, grids, cycles) keeps the scheduler. With strictly
//! increasing ranks there is no cycle, so no back edge is involved.
//!
//! The sequence, its certification, the reader search, the sweep, the walk
//! and the bucketing are verified in `src/ordered_plan.rs`. This file is the
//! glue: it computes the shapes, implements the queue (`RankHeap`) and the
//! slot step (`OrderedStep` for `Host`), and calls the verified routines.

use super::*;
use crate::solve::dependency_rules::Form;
use crate::solve::ordered_plan::{
    self as plan, ABSENT, CONSTANT, FRACTION, FREE_PLACED, INTRINSIC, INTRINSIC_OTHER, PARENT_FILL,
    Pending, Plan, RATIO, RankQueue, SHARE_FILL, SHARED, SOLE, index_of,
};
use crate::solve::sizing_requests::RequestSource;
use crate::vec_memory::RustVec;
use alloc::collections::BinaryHeap;
use core::cmp::Reverse;

/// The sweep's queue: a binary heap of ranks, smallest first.
#[derive(Debug, Default)]
pub(super) struct RankHeap(BinaryHeap<Reverse<u64>>);

impl RankQueue for RankHeap {
    #[inline]
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    #[inline]
    fn push(&mut self, rank: u64) {
        self.0.push(Reverse(rank));
    }
    #[inline]
    fn pop(&mut self) -> Option<u64> {
        self.0.pop().map(|Reverse(rank)| rank)
    }
    #[inline]
    fn clear(&mut self) {
        self.0.clear();
    }
}

#[derive(Debug, Default)]
pub(super) struct Ordered {
    /// Each row's depth, visits and shape (`ordered_plan::Plan`).
    plan: Plan,
    /// The sweep's queued slots.
    pending: Pending<RankHeap>,
    /// The readers a computed slot wakes, reused between slots.
    wake: Vec<Request<usize>>,
    /// Per-level scratch of a full walk: bucket starts, cursors and flags.
    starts: Vec<usize>,
    cursor: Vec<usize>,
    flags: Vec<u8>,
    /// Rows whose every live slot the next sweep recomputes (`mark_node`).
    marked: Vec<usize>,
    /// How many live slots the frame has (all rows visible).
    pub(super) slots: usize,
    /// How many of them were not prepared constants when it was certified:
    /// the slots its first search evaluates.
    pub(super) fresh: usize,
    /// The live slots of the appended tail, if there is one.
    tail_slots: usize,
}

fn axis_of(vertical: bool) -> Axis {
    if vertical { Axis::Y } else { Axis::X }
}

/// Whether any of `node`'s declarations on this axis reads its parent's share.
fn reads_share<A: Solve<NodeId = usize>>(host: &A, node: usize, vertical: bool) -> bool {
    [Kind::Regular, Kind::Min, Kind::Max].into_iter().any(|kind| {
        let slot = sizing_requests::target(node, vertical, kind);
        matches!(RequestSource::form(host, slot), Some(Form::Fill)) && RequestSource::stack_parent(host, slot).is_some()
    })
}

/// A visible row's shape without its share, or `None` for a slot that the
/// static sequence has no place for (one that reads a Flow).
fn shape_of<A: Solve<NodeId = usize>>(host: &A, node: usize) -> Option<u32> {
    let mut shape = 0;
    for vertical in [false, true] {
        let mut shared = false;
        // A slot that follows a sibling has no place in the static sequence
        // (`ordered_plan::hides` assumes none does).
        if [Kind::Regular, Kind::Min, Kind::Max, Kind::Final].into_iter()
            .any(|kind| RequestSource::chain(host, sizing_requests::target(node, vertical, kind)).is_some())
        {
            return None;
        }
        for kind in [Kind::Regular, Kind::Min, Kind::Max] {
            let slot = sizing_requests::target(node, vertical, kind);
            let code = match RequestSource::form(host, slot) {
                None => ABSENT,
                Some(Form::Constant) => CONSTANT,
                Some(Form::Ratio) => RATIO,
                Some(Form::Intrinsic) if RequestSource::intrinsic_uses_flow(host, slot) => return None,
                Some(Form::Intrinsic) if RequestSource::intrinsic_uses_other_axis(host, slot) => INTRINSIC_OTHER,
                Some(Form::Intrinsic) => INTRINSIC,
                Some(Form::Fraction) => FRACTION,
                Some(Form::Fill) if RequestSource::stack_parent(host, slot).is_some() => SHARE_FILL,
                Some(Form::Fill) => PARENT_FILL,
            };
            shared |= code == SHARE_FILL;
            shape |= code << (3 * index_of(slot));
        }
        let final_slot = sizing_requests::target(node, vertical, Kind::Final);
        shape |= if shared { SHARED } else { SOLE } << (3 * index_of(final_slot));
    }
    if host.node_layout_params(node).free_placement {
        shape |= FREE_PLACED;
    }
    Some(shape)
}

impl Ordered {
    /// The live slots of `node` (`Plan::push_live`).
    fn live_slots(&self, node: usize, out: &mut Vec<Request<usize>>) {
        self.plan.push_live::<RustVec>(node, out);
    }

    /// Forget the removed tail's slots.
    pub(super) fn remove_tail(&mut self) {
        self.slots -= core::mem::take(&mut self.tail_slots);
        self.fresh = self.fresh.min(self.slots);
    }

    pub(super) fn clear_queue(&mut self) {
        self.pending.clear(&self.plan);
        self.marked.clear();
    }

    pub(super) fn mark(&mut self, node: usize) {
        if self.marked.try_reserve(1).is_ok() {
            self.marked.push(node);
        }
    }

    /// Grow the rows to `rows`, each new one empty (`Plan::grow`).
    fn resize(&mut self, rows: usize) -> bool {
        self.plan.grow::<RustVec>(rows) && self.pending.grow::<RustVec>(rows)
    }
}

impl Frame {
    /// Make this frame ordered if its instance has the static visit
    /// sequence. `keys` lists the rows breadth-first, as `collect` captured
    /// them.
    pub(super) fn try_order<A: Kernel<NodeId = NodeKey>>(&mut self, source: &mut A, keys: &[WalkNode]) -> bool {
        self.ordered = None;
        if self.has_width_grid
            || self.data.has_flow
            || !self.count_grids.is_empty()
            // Hidden rows too: the frame is certified for any visibility, and
            // `collect` summarizes only the visible rows above.
            || keys.iter().any(|row| {
                !crate::arrangement::lineless(&self.params[row.dense].children_layout)
            })
        {
            return false;
        }
        let mut ordered = Ordered::default();
        if !ordered.resize(self.nodes.len()) {
            return false;
        }
        // Breadth-first rows name their parent first.
        for row in keys {
            let node = row.dense;
            let depth = match self.nodes[node].and_then(Node::parent) {
                Some(parent) => ordered.plan.depth_of(parent) + 1,
                None => 0,
            };
            if !ordered.plan.place(node, depth) {
                return false;
            }
        }
        let mut rows = Vec::new();
        if rows.try_reserve(keys.len()).is_err() {
            return false;
        }
        rows.extend(keys.iter().map(|row| row.dense));
        if !self.certify_visible(source, &mut ordered, &rows, None) {
            return false;
        }
        // Certified with every row visible, it can take visibility edits
        // without a rebuild.
        self.covers_visibility = true;
        self.ordered = Some(ordered);
        true
    }

    /// Certify rows `first..end`, which `append_tail` just stored and
    /// linked, and add them to the ordered frame. `rows` lists them in
    /// breadth-first order, so each parent comes first.
    pub(super) fn order_tail<A: Kernel<NodeId = NodeKey>>(
        &mut self,
        source: &mut A,
        first: usize,
        end: usize,
        rows: &[WalkNode],
        tail: structural_delta::Tail,
    ) -> Result<(), BatchLayoutError> {
        let mut ordered = self.ordered.take().ok_or(BatchLayoutError::InvalidGraph)?;
        let result = (|| {
            if !ordered.resize(end) {
                return Err(BatchLayoutError::Capacity);
            }
            let mut new_rows = Vec::new();
            new_rows.try_reserve_exact(end - first)?;
            let mut anchor = None;
            for row in first..end {
                ordered.plan.set_shape(row, 0);
                ordered.plan.visit[row] = 0;
                let parent = self.nodes[row].and_then(Node::parent).ok_or(BatchLayoutError::InvalidGraph)?;
                if parent < first {
                    anchor = Some(parent);
                }
                if !ordered.plan.place(row, ordered.plan.depth_of(parent) + 1) {
                    return Err(BatchLayoutError::Capacity);
                }
                new_rows.push(row);
            }
            let before = ordered.slots;
            // The tail's parent gains inputs, so its slots are checked again.
            if !self.certify_visible(source, &mut ordered, &new_rows, anchor) {
                return Err(BatchLayoutError::InvalidGraph);
            }
            ordered.tail_slots = ordered.slots - before;
            Ok(())
        })();
        self.ordered = Some(ordered);
        result?;
        for (offset, row) in rows.iter().enumerate() {
            let index = first + offset;
            self.indices.insert(row.key, index);
            self.visible.push(index);
        }
        self.active_nodes += rows.len();
        self.tail = Some(tail);
        self.stack_placement.invalidate();
        Ok(())
    }

    /// Certify `rows` with every one of them visible, so that the frame holds
    /// for any later visibility: hiding a row only removes inputs.
    fn certify_visible<A: Kernel<NodeId = NodeKey>>(
        &mut self,
        source: &mut A,
        ordered: &mut Ordered,
        rows: &[usize],
        anchor: Option<usize>,
    ) -> bool {
        let mut hidden = Vec::new();
        if hidden.try_reserve(rows.len()).is_err() {
            return false;
        }
        for &row in rows {
            if self.params[row].disabled {
                hidden.push(row);
                self.params.update(row, |params| params.disabled = false);
            }
        }
        let certified = self.certify(source, ordered, rows, anchor);
        for &row in &hidden {
            self.params.update(row, |params| params.disabled = true);
        }
        certified
    }

    /// Record the shapes of `rows` and settle the visits of their live slots,
    /// and of `anchor`'s, with `ordered_plan::settle`.
    fn certify<A: Kernel<NodeId = NodeKey>>(
        &mut self,
        source: &mut A,
        ordered: &mut Ordered,
        rows: &[usize],
        anchor: Option<usize>,
    ) -> bool {
        let host = Host::new(source, &self.nodes, &self.params, &mut self.records, &mut self.data, self.root);
        for &node in rows {
            let Some(shape) = shape_of(&host, node) else { return false };
            ordered.plan.set_shape(node, shape);
        }
        // A stack's share is live when a child reads it.
        for &node in rows {
            for vertical in [false, true] {
                if reads_share(&host, node, vertical)
                    && let Some(parent) = Kernel::parent(&host, node)
                {
                    ordered.plan.set_share(parent, vertical);
                }
            }
        }
        // A whole frame is certified by the verified `settle_all`, which
        // queues every live slot of every enabled row itself.
        if anchor.is_none() && rows.len() == ordered.plan.shape.len() {
            let Some((slots, fresh)) = plan::settle_all::<_, RustVec>(&mut ordered.plan, &host) else {
                return false;
            };
            ordered.slots += slots;
            ordered.fresh += fresh;
            return true;
        }
        // Count the live slots, and those not yet solved: the prepared
        // pixel constants need no evaluation.
        let mut work = Vec::new();
        for &node in rows {
            ordered.live_slots(node, &mut work);
        }
        let slots = work.len();
        let fresh = work
            .iter()
            .filter(|slot| {
                crate::cycle_rules::read_state(
                    host.node_layout_data(slot.node).flags.0,
                    slot_index(axis_of(slot.vertical), slot.kind) as u32,
                ) != SOLVED
            })
            .count();
        if let Some(node) = anchor {
            ordered.live_slots(node, &mut work);
        }
        if !plan::settle::<_, RustVec>(&mut ordered.plan, &host, &mut work) {
            return false;
        }
        ordered.slots += slots;
        ordered.fresh += fresh;
        true
    }

    /// Seed an ordered frame's sweep with the edited slots.
    pub(super) fn seed_ordered<A: Kernel<NodeId = NodeKey>>(
        &mut self,
        source: &mut A,
        viewport: Xy<bool>,
        content: &[NodeKey],
        edits: &[(NodeKey, NodeChange)],
        mark_placement: bool,
    ) {
        let Some(ordered) = self.ordered.as_mut() else { return };
        let mut host = Host::new(source, &self.nodes, &self.params, &mut self.records, &mut self.data, self.root);
        for &(key, _) in edits {
            if let Some(node) = self.indices.get(&key)
                && mark_placement
                && !self.params[node].disabled
            {
                host.mark_sized_output(node, true);
            }
        }
        let mut inbox = OrderedSlots { host: &host, ordered };
        for axis in [Axis::X, Axis::Y] {
            if viewport[axis] {
                readers::declarations(&mut inbox, self.root, axis, readers::Filter::Flexible);
            }
        }
        for key in content {
            if let Some(node) = self.indices.get(key)
                && !self.params[node].disabled
            {
                readers::content_edited(&mut inbox, node);
            }
        }
        for &(key, change) in edits {
            let Some(node) = self.indices.get(&key) else { continue };
            if self.params[node].disabled {
                continue;
            }
            readers::edited(&mut inbox, node, change);
        }
    }

    /// Sweep an ordered frame's queued slots in rank order
    /// (`Pending::sweep`). Returns the slots computed.
    pub(super) fn evaluate_ordered<A: Kernel<NodeId = NodeKey>>(&mut self, source: &mut A, mark_placement: bool) -> usize {
        let Some(ordered) = self.ordered.as_mut() else { return 0 };
        let mut host = Host::new(source, &self.nodes, &self.params, &mut self.records, &mut self.data, self.root);
        host.text_widths = Some((&mut self.text_widths, &mut self.cached_text_widths));
        host.mark_final = mark_placement;
        let mut marked = core::mem::take(&mut ordered.marked);
        for &node in &marked {
            if host.node_layout_params(node).disabled {
                continue;
            }
            let mut live = core::mem::take(&mut ordered.wake);
            live.clear();
            ordered.live_slots(node, &mut live);
            for &slot in &live {
                ordered.pending.enqueue(&ordered.plan, slot);
            }
            ordered.wake = live;
        }
        marked.clear();
        ordered.marked = marked;
        let mut wake = core::mem::take(&mut ordered.wake);
        let computed = ordered.pending.sweep::<_, RustVec>(&ordered.plan, &mut host, &mut wake);
        ordered.wake = wake;
        computed
    }
}

impl<A: Kernel<NodeId = NodeKey>> plan::OrderedStep for Host<'_, A> {
    #[inline]
    fn run(&mut self, slot: Request<usize>) -> bool {
        let (node, kind) = (slot.node, slot.kind);
        let axis = axis_of(slot.vertical);
        let previous = self.get_solved_value(node, axis, kind).to_bits();
        compute(self, slot, &mut Xy::new(None, None));
        let changed = self.get_solved_value(node, axis, kind).to_bits() != previous;
        if changed && kind == Kind::Final && self.mark_final {
            self.mark_final_output(node, axis);
        }
        changed
    }

    #[inline(always)]
    fn evaluate(&mut self, slot: Request<usize>) {
        compute(self, slot, &mut Xy::new(None, None));
    }
}

/// Compute one slot whose inputs are solved, with the scheduler's own steps
/// (`Frame::evaluate`): its direct Fill and unbounded Final paths, else the
/// generic finish.
fn compute<A: Kernel<NodeId = NodeKey>>(
    host: &mut Host<'_, A>,
    slot: Request<usize>,
    grid_tracks: &mut Xy<Option<GridFillTrack>>,
) {
    let (node, kind) = (slot.node, slot.kind);
    let axis = axis_of(slot.vertical);
    let (direct, parent) = if kind == Kind::EvenShare {
        (DirectSize::Generic, 0)
    } else {
        direct_size(host.nodes, host.params, node, axis, kind)
    };
    if let Some(value) = host.direct_fill(direct, node, parent as usize, axis, &mut grid_tracks[axis]) {
        host.records[node].publish_slot(slot_index(axis, kind), value);
    } else if !(matches!(direct, DirectSize::Final | DirectSize::IntrinsicFinal)
        && host.records[node]
            .try_finish_unbounded_final::<RustFloat>(axis, matches!(direct, DirectSize::IntrinsicFinal)))
    {
        host.node_layout_data_mut(node).flags.set_state(axis, kind, UNSOLVED);
        host.finish_numeric_slot(slot);
    }
}

impl Frame {
    /// Evaluate every live slot of an ordered frame once, in the static visit
    /// sequence (`Plan::walk`). A rebuilt frame skips the pixel constants its
    /// rows were prepared with. Returns the slots computed.
    pub(super) fn evaluate_ordered_all<A: Kernel<NodeId = NodeKey>>(&mut self, source: &mut A, rebuilt: bool) -> usize {
        let Some(ordered) = self.ordered.as_mut() else { return 0 };
        ordered.clear_queue();
        let mut host = Host::new(source, &self.nodes, &self.params, &mut self.records, &mut self.data, self.root);
        host.text_widths = Some((&mut self.text_widths, &mut self.cached_text_widths));
        // Bucket the enabled rows by depth (`visible` lists the rows enabled
        // at the rebuild; visibility edits since only update the parameters).
        let mut rows = Vec::new();
        if !ordered.plan.bucket::<_, RustVec>(&host, &mut ordered.starts, &mut ordered.cursor, &mut rows, &mut ordered.flags) {
            return 0;
        }
        ordered.plan.walk(&mut host, &ordered.starts, &rows, &ordered.flags, rebuilt)
    }
}

struct OrderedSlots<'a, A> {
    host: &'a A,
    ordered: &'a mut Ordered,
}

impl<A: Solve<NodeId = usize>> readers::Model for OrderedSlots<'_, A> {
    type Id = usize;
}

impl<A: Solve<NodeId = usize>> readers::Access for OrderedSlots<'_, A> {
    fn parameters(&self, node: usize) -> &LayoutParams {
        self.host.node_layout_params(node)
    }
    fn read_declaration(&self, node: usize, axis: Axis, kind: Kind) -> Option<Size> {
        self.host.read_size(node, axis, kind)
    }
    fn parent_id(&self, node: usize) -> Option<usize> {
        Kernel::parent(self.host, node)
    }
    fn first_id(&self, node: usize) -> Option<usize> {
        Kernel::first_child(self.host, node)
    }
    fn following_id(&self, node: usize) -> Option<usize> {
        Kernel::next_sibling(self.host, node)
    }
    fn enqueue(&mut self, node: usize, axis: Axis, kind: Kind) {
        let vertical = match kind {
            Kind::EvenShare => match self.ordered.plan.share_axis(node) {
                Some(vertical) => vertical,
                None => return,
            },
            _ => axis == Axis::Y,
        };
        // `rank` declines what is not live.
        let ordered = &mut *self.ordered;
        ordered.pending.enqueue(&ordered.plan, sizing_requests::target(node, vertical, kind));
    }
}

impl Frame {
    /// Drop the scheduler's per-slot state, which an ordered frame never reads.
    pub(super) fn release_schedule(&mut self) {
        self.vertices = Vertices::default();
        self.execution = Vec::new();
        self.warm_execution = None;
        self.warm_needs_compile = false;
        self.wrap_leaves = None;
        self.execution_ranks = Vec::new();
        self.ready = Vec::new();
        self.dirty = Vec::new();
        self.graph = Dependencies::default();
        // A tail appends its rows after these.
        self.base_rows = self.nodes.len();
        self.base_execution = 0;
        self.tail = None;
        self.initial_tail_from = None;
    }
}
