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
        // Nor does a flex item's Final, which reads its line's share
        // (`SizeBase::Flex`): such a frame runs on the scheduler.
        if RequestSource::flex_parent(host, sizing_requests::target(node, vertical, Kind::Final)).is_some()
            || RequestSource::flexes(host, sizing_requests::target(node, vertical, Kind::Regular))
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
    if host.node_layout_params(node).item.free_placement {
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

    /// Grow the rows to `rows` (`splice`).
    pub(super) fn grow_rows(&mut self, rows: usize) -> bool {
        self.resize(rows)
    }

    /// A new row under `parent`, not yet certified (as `order_tail` places
    /// its rows).
    pub(super) fn place_row(&mut self, row: usize, parent: usize) -> bool {
        self.plan.set_shape(row, 0);
        self.plan.visit[row] = 0;
        self.plan.place(row, self.plan.depth_of(parent) + 1)
    }

    /// Whether every slot of `child` its `parent` may read ranks before
    /// that reader, so that the parent's certification still holds with the
    /// child added (`docs/history/FRAMEWORK.md` §4.4; the reads a parent makes of a child
    /// are those `proofs/grammar_locality.rs` bounds). The reads checked:
    /// - the parent's content-size declarations (Intrinsic forms) read the
    ///   child's declarations that contribute to content (Constant, Ratio,
    ///   Intrinsic);
    /// - the parent's share reads the child's declarations that contribute
    ///   to it (every form but Fill) and the child's Final along the share's
    ///   axis when the child has no Fill there.
    /// `false` sends the caller to certify the parent again.
    pub(super) fn child_ranks_below_parent(&self, child: usize, parent: usize) -> bool {
        use crate::solve::sizing_requests::target;
        let plan = &self.plan;
        let (Some(&child_shape), Some(&parent_shape)) = (plan.shape.get(child), plan.shape.get(parent)) else { return false };
        let declarations = [Kind::Regular, Kind::Min, Kind::Max];
        let reads = |input: Request<usize>, reader: Request<usize>| -> bool {
            match (plan.rank(input), plan.rank(reader)) {
                (Some(i), Some(r)) => plan::precedes(i, r),
                // A slot that is not live is neither read nor reading.
                _ => true,
            }
        };
        for vertical in [false, true] {
            let child_code = |kind| plan::code(child_shape, index_of(target(child, vertical, kind)));
            let parent_code = |kind| plan::code(parent_shape, index_of(target(parent, vertical, kind)));
            // The parent's content size along this axis.
            for reader in declarations {
                if !matches!(parent_code(reader), INTRINSIC | INTRINSIC_OTHER) { continue; }
                for input in declarations {
                    if matches!(child_code(input), CONSTANT | RATIO | INTRINSIC | INTRINSIC_OTHER)
                        && !reads(target(child, vertical, input), target(parent, vertical, reader))
                    {
                        return false;
                    }
                }
            }
            // The parent's share along this axis.
            if plan.share_axis(parent) == Some(vertical) {
                let share = target(parent, vertical, Kind::EvenShare);
                let mut fill = false;
                for input in declarations {
                    let code = child_code(input);
                    fill |= code == SHARE_FILL || code == PARENT_FILL;
                    if code != ABSENT && code != SHARE_FILL && !reads(target(child, vertical, input), share) {
                        return false;
                    }
                }
                if !fill && !reads(target(child, vertical, Kind::Final), share) {
                    return false;
                }
            }
        }
        true
    }

    /// A removed row: its live slots no longer count, and its shape is
    /// none (its parameters are `ABSENT`, so every walk passes it by).
    pub(super) fn forget_row(&mut self, row: usize) {
        let mut live = core::mem::take(&mut self.wake);
        live.clear();
        self.live_slots(row, &mut live);
        self.slots = self.slots.saturating_sub(live.len());
        self.fresh = self.fresh.min(self.slots);
        self.wake = live;
        self.plan.set_shape(row, 0);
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
        // Grids by column count are ordered (their items' cells are assigned
        // before the pass, `assign_count_grids`); grids by column width and
        // wrapping sequences keep per-pass state only the scheduler sets up.
        if self.has_width_grid
            || self.data.has_flow
            // Hidden rows too: the frame is certified for any visibility, and
            // `collect` summarizes only the visible rows above.
            || keys.iter().any(|row| {
                let layout = &self.params[row.dense].layout.arrangement;
                !crate::arrangement::lineless(layout) && self.params[row.dense].grid_fixed_count().is_none()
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
        // without a rebuild, unless a grid places its rows: which rows show
        // changes where the others go (automatic placement), which the plan
        // does not follow.
        self.covers_visibility = keys.iter().all(|row| crate::arrangement::lineless(&self.params[row.dense].layout.arrangement));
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
    pub(super) fn certify_visible<A: Kernel<NodeId = NodeKey>>(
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
            if self.params[row].node.disabled {
                hidden.push(row);
                self.params.update(row, |params| params.node.disabled = false);
            }
        }
        let certified = self.certify(source, ordered, rows, anchor);
        for &row in &hidden {
            self.params.update(row, |params| params.node.disabled = true);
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
        // An edit can change a child's contribution without changing a slot
        // (a margin, a flag): its parent's sums go, and its own.
        if !self.stack_sums.is_empty() {
            for &(key, _) in edits {
                if let Some(node) = self.indices.get(&key) {
                    self.stack_sums.drop_row(node);
                    if let Some(parent) = self.nodes[node].and_then(Node::parent) {
                        self.stack_sums.drop_row(parent);
                    }
                }
            }
        }
        let mut host = Host::new(source, &self.nodes, &self.params, &mut self.records, &mut self.data, self.root);
        for &(key, _) in edits {
            if let Some(node) = self.indices.get(&key)
                && mark_placement
                && !self.params[node].node.disabled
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
                && !self.params[node].node.disabled
            {
                readers::content_edited(&mut inbox, node);
            }
        }
        for &(key, change) in edits {
            let Some(node) = self.indices.get(&key) else { continue };
            if self.params[node].node.disabled {
                continue;
            }
            readers::edited(&mut inbox, node, change);
        }
    }

    /// Sweep an ordered frame's queued slots in rank order
    /// (`Pending::sweep`). Returns the slots computed.
    pub(super) fn evaluate_ordered<A: Kernel<NodeId = NodeKey>>(&mut self, source: &mut A, mark_placement: bool) -> usize {
        if self.ordered.is_none() { return 0 };
        // A pass: each chain's fold starts over; grids place their items.
        self.data.lane_memos.clear();
        let assign = core::mem::take(&mut self.assign_grids);
        let Some(ordered) = self.ordered.as_mut() else { return 0 };
        let mut host = Host::new(source, &self.nodes, &self.params, &mut self.records, &mut self.data, self.root);
        host.text_widths = Some((&mut self.text_widths, &mut self.cached_text_widths));
        if assign {
            super::assign_count_grids(&mut host, &self.count_grids);
        }
        host.mark_final = mark_placement;
        host.sums = Some(&mut self.stack_sums);
        if self.isolated { host.begin_isolated(); }
        let mut marked = core::mem::take(&mut ordered.marked);
        for &node in &marked {
            if host.node_layout_params(node).node.disabled {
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
        host.end_isolated();
        computed
    }
}

impl<A: Kernel<NodeId = NodeKey>> Host<'_, A> {
    /// Keep the summed stacks (`stack_sums`) after `slot` was computed: its
    /// node's entry in its parent's sums follows it, and a long stack is
    /// summed after its first scan. Debug builds check a summed stack
    /// against a scan.
    fn after_slot(&mut self, slot: Request<usize>) {
        let declaration = matches!(slot.kind, Kind::Regular | Kind::Min | Kind::Max);
        // Nothing summed and nothing to sum: the common case costs a test.
        if self.sums.as_ref().is_none_or(|sums| sums.is_empty() && !declaration) { return; }
        let Some(sums) = self.sums.take() else { return };
        let node = slot.node;
        if !sums.is_empty() && let Some(parent) = Kernel::parent(self, node) && sums.has_any(parent) {
            for vertical in [false, true] {
                if sums.has(parent, vertical) {
                    let contribution = crate::solve::stack_child_units(self, parent, node, vertical);
                    sums.set(parent, vertical, node, contribution);
                }
            }
        }
        if matches!(slot.kind, Kind::Regular | Kind::Min | Kind::Max) {
            let vertical = slot.vertical;
            // A content-sized stack along the slot's axis with enough placed
            // children (counted in its record, not walked).
            let plain = self.records[node].n_placed_children as usize >= super::stack_sums::SUMMED_FROM
                && crate::arrangement::stack(&self.node_layout_params(node).layout.arrangement)
                    .is_some_and(|stack| (stack.axis == Axis::Y) == vertical)
                && matches!(self.read_size(node, axis_of(vertical), slot.kind), Some(Size::FitContent | Size::MinContent | Size::Automatic));
            if plain && !sums.has(node, vertical) {
                let mut children = Vec::new();
                let mut next = Kernel::first_child(self, node);
                while let Some(child) = next {
                    children.push(child);
                    next = Kernel::next_sibling(self, child);
                }
                if children.len() >= super::stack_sums::SUMMED_FROM {
                    let contributions: Vec<_> = children.iter()
                        .map(|&child| (child, crate::solve::stack_child_units(self, node, child, vertical)))
                        .collect();
                    sums.build(node, vertical, contributions.into_iter());
                }
            }
            #[cfg(debug_assertions)]
            if sums.has(node, vertical) {
                let summed = sums.total(node, vertical);
                assert_eq!(summed, crate::solve::stack_scanned_units(self, node, vertical), "a summed stack differs from its scan");
                let mut links = Vec::new();
                let mut next = Kernel::first_child(self, node);
                while let Some(child) = next {
                    links.push(child as u32);
                    next = Kernel::next_sibling(self, child);
                }
                assert_eq!(sums.order(node, vertical), Some(links), "a summed stack's order differs from its children's");
            }
        }
        self.sums = Some(sums);
    }
}

impl<A: Kernel<NodeId = NodeKey>> plan::OrderedStep for Host<'_, A> {
    #[inline]
    fn run(&mut self, slot: Request<usize>) -> bool {
        let (node, kind) = (slot.node, slot.kind);
        let axis = axis_of(slot.vertical);
        let previous = self.get_solved_value(node, axis, kind).to_bits();
        self.begin_slot();
        self.compute(slot);
        self.after_slot(slot);
        let changed = self.get_solved_value(node, axis, kind).to_bits() != previous;
        if changed && kind == Kind::Final && self.mark_final {
            self.mark_slot(node, super::PlacementMark::Final(axis));
        }
        self.commit_slot();
        changed
    }

    #[inline(always)]
    fn evaluate(&mut self, slot: Request<usize>) {
        if self.worker.is_some() {
            // Each isolated slot commits its own output.
            self.begin_slot();
            self.compute(slot);
            self.commit_slot();
        } else {
            self.compute(slot);
        }
        self.after_slot(slot);
    }
}

impl<A: Kernel<NodeId = NodeKey>> Host<'_, A> {
    /// Compute `slot` in place, or on an isolated slot host in isolated
    /// evaluation (`slot_host`).
    #[inline(always)]
    fn compute(&mut self, slot: Request<usize>) {
        if self.worker.is_some() {
            super::slot_host::isolated(self, |isolated| compute(isolated, slot, &mut Xy::new(None, None)));
        } else {
            compute(self, slot, &mut Xy::new(None, None));
        }
    }
}

/// Compute one slot whose inputs are solved, with the scheduler's own steps
/// (`Frame::evaluate`): its direct Fill and unbounded Final paths, else the
/// generic finish.
fn compute<E: super::SlotEval>(
    host: &mut E,
    slot: Request<usize>,
    grid_tracks: &mut Xy<Option<GridFillTrack>>,
) {
    let (node, kind) = (slot.node, slot.kind);
    let axis = axis_of(slot.vertical);
    let (direct, parent) = if kind == Kind::EvenShare {
        (DirectSize::Generic, 0)
    } else {
        let (nodes, params) = host.frame_links();
        direct_size(nodes, params, node, axis, kind)
    };
    if let Some(value) = super::direct::direct_fill(&*host, direct, node, parent as usize, axis, &mut grid_tracks[axis]) {
        host.record_mut(node).publish_slot(slot_index(axis, kind), value);
    } else if !(matches!(direct, DirectSize::Final | DirectSize::IntrinsicFinal)
        && host.record_mut(node)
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
        if self.ordered.is_none() { return 0 };
        self.data.lane_memos.clear();
        let assign = core::mem::take(&mut self.assign_grids) || rebuilt;
        let Some(ordered) = self.ordered.as_mut() else { return 0 };
        ordered.clear_queue();
        // Every slot is computed again, each stack by a scan: the walk keeps
        // no sums (per slot upkeep would cost more than the scans it saves
        // once); the next sweep builds them for the stacks it recomputes.
        self.stack_sums.clear();
        let mut host = Host::new(source, &self.nodes, &self.params, &mut self.records, &mut self.data, self.root);
        host.text_widths = Some((&mut self.text_widths, &mut self.cached_text_widths));
        if assign {
            super::assign_count_grids(&mut host, &self.count_grids);
        }
        if self.isolated { host.begin_isolated(); }
        // Bucket the enabled rows by depth (`visible` lists the rows enabled
        // at the rebuild; visibility edits since only update the parameters).
        let mut rows = Vec::new();
        if !ordered.plan.bucket::<_, RustVec>(&host, &mut ordered.starts, &mut ordered.cursor, &mut rows, &mut ordered.flags) {
            return 0;
        }
        let computed = ordered.plan.walk(&mut host, &ordered.starts, &rows, &ordered.flags, rebuilt);
        host.end_isolated();
        computed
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
