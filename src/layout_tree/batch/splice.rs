//! Structural edits of an ordered frame without a rebuild.
//!
//! An ordered frame keeps no dependency graph: its rows' shapes and depths,
//! certified against the static visit sequence (`ordered_plan::settle`),
//! are its whole plan. So inserting or removing a subtree anywhere is local:
//!
//! * A removed subtree's rows become holes: `ABSENT` parameters (disabled,
//!   which every verified routine treats as absent) and shape 0. Removing
//!   inputs keeps every reader certified.
//! * An inserted subtree gets new rows at the end, placed at their depths,
//!   and is certified with its parent (the parent reads new inputs), as a
//!   tail is (`order_tail`).
//! * Each affected parent's child links and child summary are read again
//!   from the live tree, and the parent and the new rows are marked: the
//!   sweep recomputes them and, through the verified reader search, what
//!   reads them.
//!
//! The edits are recorded as they are made (`record_insert`,
//! `removal_plan`/`record_removal`, `keep_moved_insert`) while the frame is
//! clean, and applied when the next solve starts (`apply_splices`). Any
//! other structural edit, or a failure while applying, rebuilds the frame
//! as before.

use super::*;
use super::super::LayoutNode;
use crate::layout_tree::arena::Arena as SlotMap;

/// A tree's links, as the structural edits read them: [`LayoutTree`]'s
/// records, or a custom tree seen through its keys (`external`). Recording
/// an edit reads only these, so both kinds of tree record theirs alike.
///
/// [`LayoutTree`]: crate::LayoutTree
pub(in crate::layout_tree) trait Records {
    /// More than the number of live nodes: a walk up the parents ends
    /// within it.
    fn bound(&self) -> usize;
    fn parent(&self, key: NodeKey) -> Option<NodeKey>;
    fn first_child(&self, key: NodeKey) -> Option<NodeKey>;
    fn next_sibling(&self, key: NodeKey) -> Option<NodeKey>;
    /// Whether `key` is a live node.
    fn live(&self, key: NodeKey) -> bool;
}

impl Records for SlotMap<NodeKey, LayoutNode> {
    fn bound(&self) -> usize { self.len() }
    fn parent(&self, key: NodeKey) -> Option<NodeKey> { self.get(key).and_then(|record| record.parent) }
    fn first_child(&self, key: NodeKey) -> Option<NodeKey> { self.get(key).and_then(|record| record.first_child) }
    fn next_sibling(&self, key: NodeKey) -> Option<NodeKey> { self.get(key).and_then(|record| record.next_sibling) }
    fn live(&self, key: NodeKey) -> bool { self.get(key).is_some() }
}

/// A recorded structural edit of an ordered frame.
#[derive(Clone, Copy, Debug)]
pub(in crate::layout_tree) enum Splice {
    /// A subtree whose root was added under a row of the frame.
    Insert(NodeKey),
    /// A subtree of the frame, removed from under `parent`.
    Remove { root: NodeKey, parent: NodeKey },
}

/// More pending edits than this rebuild instead: a rebuild is linear, and
/// the pending list is searched per edit.
const MOST_SPLICES: usize = 256;

impl State {
    fn ordered_frame(&self) -> bool {
        !self.schedule_all && self.frame.as_ref().is_some_and(|frame| frame.ordered.is_some())
    }

    fn pending_insert(&self, key: NodeKey) -> bool {
        self.splices.iter().any(|splice| matches!(splice, Splice::Insert(root) if *root == key))
    }

    /// Whether `key` (not in the frame) lies in a subtree inserted since the
    /// last solve: its first ancestor-or-self outside the frame below a frame
    /// row is a pending root.
    fn in_pending_insert<R: Records + ?Sized>(&self, records: &R, key: NodeKey) -> bool {
        let Some(frame) = &self.frame else { return false };
        let mut at = Some(key);
        for _ in 0..records.bound() {
            let Some(node) = at else { return false };
            if self.pending_insert(node) {
                return true;
            }
            if frame.indices.get(&node).is_some() {
                return false;
            }
            at = records.parent(node);
        }
        false
    }

    /// `key` was just added under `parent`. Returns whether the ordered path
    /// took it (else the tail path decides).
    pub(in crate::layout_tree) fn record_insert<R: Records + ?Sized>(
        &mut self,
        was_clean: bool,
        records: &R,
        key: NodeKey,
        parent: NodeKey,
    ) -> bool {
        if !self.ordered_frame() || !matches!(self.tail_edit, structural_delta::TailEdit::None) {
            return false;
        }
        if !was_clean {
            return true;
        }
        let in_frame = self.frame.as_ref().is_some_and(|frame| frame.indices.get(&parent).is_some());
        if in_frame {
            if self.splices.len() < MOST_SPLICES && push(&mut self.splices, Splice::Insert(key)).is_ok() {
                self.graph_dirty = false;
            }
        } else if self.in_pending_insert(records, parent) {
            // Part of a pending subtree: captured with it.
            self.graph_dirty = false;
        }
        true
    }

    /// Before `key` is removed from under `parent`: whether the removal can
    /// be recorded (`record_removal` after it), as what.
    pub(in crate::layout_tree) fn removal_plan<R: Records + ?Sized>(
        &self,
        records: &R,
        key: NodeKey,
        parent: NodeKey,
    ) -> Option<Option<Splice>> {
        if !self.ordered_frame() || !self.can_record_tail() || !matches!(self.tail_edit, structural_delta::TailEdit::None) {
            return None;
        }
        let frame = self.frame.as_ref()?;
        if self.pending_insert(key) {
            // Inserted and removed before a solve: as if never inserted.
            return Some(None);
        }
        if frame.indices.get(&key).is_none() {
            // Inside a pending subtree: captured as it is when applied.
            return self.in_pending_insert(records, key).then_some(None);
        }
        // A pending subtree under the removed one goes with it: rebuild.
        let under = self.splices.iter().any(|splice| {
            let Splice::Insert(root) = *splice else { return false };
            let mut at = records.parent(root);
            for _ in 0..records.bound() {
                match at {
                    Some(node) if node == key => return true,
                    Some(node) => at = records.parent(node),
                    None => return false,
                }
            }
            false
        });
        if under || self.splices.len() >= MOST_SPLICES {
            return None;
        }
        Some(Some(Splice::Remove { root: key, parent }))
    }

    /// `key` was removed as `removal_plan` allowed.
    pub(in crate::layout_tree) fn record_removal(&mut self, key: NodeKey, plan: Option<Splice>) {
        match plan {
            Some(splice) => {
                if push(&mut self.splices, splice).is_err() {
                    return;
                }
            }
            None => self.splices.retain(|splice| !matches!(splice, Splice::Insert(root) if *root == key)),
        }
        self.graph_dirty = false;
    }

    /// Whether moving `key` now keeps the recorded edits: a pending inserted
    /// root moving among its parent's children.
    pub(in crate::layout_tree) fn moves_pending_insert(&self, key: NodeKey) -> bool {
        self.ordered_frame() && self.can_record_tail() && self.pending_insert(key)
    }

    /// The move `moves_pending_insert` allowed is done: its links are read
    /// when the insert is applied.
    pub(in crate::layout_tree) fn keep_moved_insert(&mut self) {
        self.graph_dirty = false;
    }

    /// Apply the recorded edits to the ordered frame. `Some` when applied
    /// (the frame then needs no rebuild), `None` when there were none or
    /// they could not be (the frame is then rebuilt).
    pub(super) fn apply_splices<A: Kernel<NodeId = NodeKey>>(&mut self, source: &mut A) -> Option<usize> {
        if self.splices.is_empty() {
            return None;
        }
        let splices = core::mem::take(&mut self.splices);
        if self.graph_dirty || !self.ordered_frame() {
            self.graph_changed();
            return None;
        }
        self.viewport_memo.invalidate();
        let frame = self.frame.as_mut()?;
        frame.grid_memo.clear();
        frame.parked_visibility = None;
        let mut parents = Vec::new();
        match frame.splice(source, &splices, &mut parents) {
            Ok(()) => {
                for parent in parents {
                    if push(&mut self.placement_edits, parent).is_err() {
                        self.output_dirty = true;
                    }
                }
                let holes = frame.nodes.len() - frame.indices.len();
                if holes > 64 && holes > frame.indices.len() {
                    // Mostly holes: compact with a rebuild.
                    self.graph_changed();
                    return None;
                }
                Some(0)
            }
            Err(_) => {
                self.graph_changed();
                None
            }
        }
    }
}

impl Frame {
    /// Apply `splices` (see the module). `parents` gets the keys of the
    /// parents whose children changed. On an error the frame is rebuilt, so
    /// a partial edit is never read.
    fn splice<A: Kernel<NodeId = NodeKey>>(
        &mut self,
        source: &mut A,
        splices: &[Splice],
        parents: &mut Vec<NodeKey>,
    ) -> Result<(), BatchLayoutError> {
        let mut ordered = self.ordered.take().ok_or(BatchLayoutError::InvalidGraph)?;
        let result = self.splice_in(source, &mut ordered, splices, parents);
        self.ordered = Some(ordered);
        self.stack_placement.invalidate();
        self.stack_fit.invalidate();
        self.warm_runs.invalidate();
        self.base_rows = self.nodes.len();
        result
    }

    fn splice_in<A: Kernel<NodeId = NodeKey>>(
        &mut self,
        source: &mut A,
        ordered: &mut ordered::Ordered,
        splices: &[Splice],
        parents: &mut Vec<NodeKey>,
    ) -> Result<(), BatchLayoutError> {
        let add_parent = |parents: &mut Vec<NodeKey>, key: NodeKey| -> Result<(), BatchLayoutError> {
            if !parents.contains(&key) {
                push(parents, key)?;
            }
            Ok(())
        };
        // Removals: the subtree's rows, found through the frame's links,
        // become holes.
        let mut stack = Vec::new();
        let mut removed_any = false;
        for splice in splices {
            let Splice::Remove { root, parent } = *splice else { continue };
            let row = self.indices.get(&root).ok_or(BatchLayoutError::InvalidGraph)?;
            stack.clear();
            push(&mut stack, row)?;
            while let Some(row) = stack.pop() {
                let node = self.nodes[row].ok_or(BatchLayoutError::InvalidGraph)?;
                let mut child = node.first();
                while let Some(c) = child {
                    push(&mut stack, c)?;
                    child = self.nodes[c].and_then(Node::next);
                }
                ordered.forget_row(row);
                self.stack_sums.drop_row(row);
                if let Some(parent) = node.parent() {
                    self.stack_sums.remove(parent, row);
                }
                self.indices.remove(&node.key);
                if !self.params[row].node.disabled {
                    self.active_nodes -= 1;
                }
                self.nodes[row] = None;
                self.params.set(row, &ABSENT);
                self.records[row] = NodeLayoutData::new();
                self.text_widths[row] = UNMEASURED;
                self.visibility_marks[row] = 0;
            }
            removed_any = true;
            add_parent(parents, parent)?;
        }
        if removed_any {
            let nodes = &self.nodes;
            self.visible.retain(|&row| nodes[row].is_some());
        }
        // Inserts: each subtree, captured breadth-first from the live tree,
        // gets rows at the end.
        let mut groups: Vec<(usize, usize, usize)> = Vec::new();
        let mut walk: Vec<WalkNode> = Vec::new();
        for splice in splices {
            let Splice::Insert(root) = *splice else { continue };
            let parent = source.parent(root).ok_or(BatchLayoutError::InvalidGraph)?;
            let parent_row = self.indices.get(&parent).ok_or(BatchLayoutError::InvalidGraph)?;
            capture_subtree(source, root, &mut walk)?;
            let first = self.nodes.len();
            let end = first.checked_add(walk.len()).ok_or(BatchLayoutError::Capacity)?;
            self.extend_tail_storage(end, walk.len())?;
            if !ordered.grow_rows(end) {
                return Err(BatchLayoutError::Capacity);
            }
            for (offset, row) in walk.iter().enumerate() {
                let index = first + offset;
                let first_child = (row.first != usize::MAX).then(|| first + row.first);
                let next = (row.next != usize::MAX).then(|| first + row.next);
                let parent_id = if offset == 0 { parent_row } else { first + row.parent };
                self.nodes[index] = Some(Node::new(row.key, Some(parent_id), first_child, next)?);
                let style = source.node_layout_params(row.key);
                self.params.set(index, style);
                // As `collect` captures a row: a hidden one is not visible
                // and has no prepared pixels.
                if !style.node.disabled {
                    crate::prepare_nodes::seed_pixels::<RustFloat>(&mut self.records[index], style, None);
                }
                if parent_id >= first {
                    let parent_record = &mut self.records[parent_id];
                    crate::prepare_frame::summarize_child(style, &mut parent_record.n_placed_children, &mut parent_record.flags.0);
                }
                if !ordered.place_row(index, parent_id) {
                    return Err(BatchLayoutError::Capacity);
                }
                if self.indices.insert(row.key, index).is_some() {
                    return Err(BatchLayoutError::InvalidGraph);
                }
                if !style.node.disabled {
                    push(&mut self.visible, index)?;
                    self.active_nodes += 1;
                }
            }
            push(&mut groups, (first, end, parent_row))?;
            add_parent(parents, parent)?;
        }
        // Each affected parent's children, as the live tree has them now.
        for &parent in parents.iter() {
            self.relink_children(source, parent)?;
        }
        // Certify each inserted subtree with its parent, which reads it.
        let mut rows = Vec::new();
        for &(first, end, parent_row) in &groups {
            rows.clear();
            rows.extend(first..end);
            // The new rows first. If every slot of the subtree's root that
            // the parent reads ranks below its reader, the parent's own
            // certification still holds (its other inputs and their ranks are
            // unchanged): no pass over its other children. Otherwise the
            // parent is certified again with them.
            let reframed = self.params[first].reframed() || source.node_layout_params(self.nodes[first].ok_or(BatchLayoutError::InvalidGraph)?.key).item.free_placement;
            let counted = (ordered.slots, ordered.fresh);
            let alone = !reframed
                && self.certify_visible(source, ordered, &rows, None)
                && ordered.child_ranks_below_parent(first, parent_row);
            if !alone {
                (ordered.slots, ordered.fresh) = counted;
            }
            if !alone && !self.certify_visible(source, ordered, &rows, Some(parent_row)) {
                return Err(BatchLayoutError::InvalidGraph);
            }
            for row in first..end {
                ordered.mark(row);
            }
            // A summed parent counts the new child now (its prepared sizes
            // may need no sweep), and follows its slots from here.
            if self.stack_sums.has(parent_row, false) || self.stack_sums.has(parent_row, true) {
                // Its previous sibling: the tree keeps the children's order.
                let mut after = None;
                let mut at = self.nodes[parent_row].and_then(Node::first);
                while let Some(sibling) = at.filter(|&sibling| sibling != first) {
                    after = Some(sibling);
                    at = self.nodes[sibling].and_then(Node::next);
                }
                let mut sums = core::mem::take(&mut self.stack_sums);
                let mut host = Host::new(source, &self.nodes, &self.params, &mut self.records, &mut self.data, self.root);
                for vertical in [false, true] {
                    if sums.has(parent_row, vertical) {
                        let contribution = crate::solve::stack_child_units(&mut host, parent_row, first, vertical);
                        sums.insert_after(parent_row, vertical, first, after, contribution);
                    }
                }
                self.stack_sums = sums;
            }
        }
        for &parent in parents.iter() {
            let Some(row) = self.indices.get(&parent) else { continue };
            ordered.mark(row);
            // A fraction of a stack reads its parent's gap count (the number
            // of placed children) from the parent's record, not from a slot:
            // no reader search reaches it, so its slots are marked here.
            let mut child = self.nodes[row].and_then(Node::first);
            while let Some(at) = child {
                let params = &self.params[at];
                let fraction = |size: Option<Size>| matches!(size, Some(Size::Frac(_)));
                if [params.rules.size.x, params.rules.size.y].into_iter().any(|s| fraction(Some(s)))
                    || [params.rules.min.x, params.rules.min.y, params.rules.max.x, params.rules.max.y].into_iter().any(fraction)
                {
                    ordered.mark(at);
                }
                child = self.nodes[at].and_then(Node::next);
            }
        }
        Ok(())
    }

    /// Read `parent`'s children from the live tree into the frame's links,
    /// and summarize them again (`n_placed_children`, the child flags).
    fn relink_children<A: Kernel<NodeId = NodeKey>>(&mut self, source: &A, parent: NodeKey) -> Result<(), BatchLayoutError> {
        let row = self.indices.get(&parent).ok_or(BatchLayoutError::InvalidGraph)?;
        let style = source.node_layout_params(parent);
        if self.data.has_flow || style.node.disabled || !crate::arrangement::lineless(&style.layout.arrangement) {
            return Err(BatchLayoutError::InvalidGraph);
        }
        let mut count = 0;
        let mut flags = 0;
        let mut previous: Option<usize> = None;
        let mut child = source.first_child(parent);
        while let Some(key) = child {
            let at = self.indices.get(&key).ok_or(BatchLayoutError::InvalidGraph)?;
            crate::prepare_frame::summarize_child(source.node_layout_params(key), &mut count, &mut flags);
            match previous {
                Some(previous) => self.set_links(previous, None, Some(Some(at)))?,
                None => self.set_links(row, Some(Some(at)), None)?,
            }
            previous = Some(at);
            child = source.next_sibling(key);
        }
        match previous {
            Some(previous) => self.set_links(previous, None, Some(None))?,
            None => self.set_links(row, Some(None), None)?,
        }
        let record = &mut self.records[row];
        record.n_placed_children = count;
        let mask = NodeFlags::FLEX_CHILD_X | NodeFlags::FLEX_CHILD_Y | NodeFlags::GRID_SPANS;
        record.flags.0 = (record.flags.0 & !mask) | flags;
        Ok(())
    }

    /// Set `row`'s first-child and/or next-sibling link.
    fn set_links(&mut self, row: usize, first: Option<Option<usize>>, next: Option<Option<usize>>) -> Result<(), BatchLayoutError> {
        let old = self.nodes[row].ok_or(BatchLayoutError::InvalidGraph)?;
        let first = first.unwrap_or(old.first());
        let next = next.unwrap_or(old.next());
        self.nodes[row] = Some(Node::new(old.key, old.parent(), first, next)?);
        Ok(())
    }
}

/// `root`'s subtree breadth-first, as `TailCapture::walk` lists a tail:
/// each row's parent, first child and next sibling by position, the root's
/// next sibling left out. Only Free and Stack containers, and no hidden
/// row with children.
fn capture_subtree<A: Kernel<NodeId = NodeKey>>(source: &A, root: NodeKey, rows: &mut Vec<WalkNode>) -> Result<(), BatchLayoutError> {
    rows.clear();
    push(rows, WalkNode { key: root, parent: usize::MAX, first: usize::MAX, next: usize::MAX, dense: usize::MAX })?;
    let mut cursor = 0;
    while let Some(item) = rows.get(cursor) {
        let parent = item.key;
        let style = source.node_layout_params(parent);
        let mut next = source.first_child(parent);
        // Every row a Free or Stack container (`try_order`'s condition: an
        // empty grid still reads its tracks), and no hidden branch.
        if !crate::arrangement::lineless(&style.layout.arrangement) || (next.is_some() && style.node.disabled) {
            return Err(BatchLayoutError::InvalidGraph);
        }
        let start = rows.len();
        while let Some(key) = next {
            next = source.next_sibling(key);
            let next_row = if next.is_some() { rows.len() + 1 } else { usize::MAX };
            push(rows, WalkNode { key, parent: cursor, first: usize::MAX, next: next_row, dense: usize::MAX })?;
        }
        if rows.len() > start {
            rows[cursor].first = start;
        }
        cursor += 1;
    }
    Ok(())
}
