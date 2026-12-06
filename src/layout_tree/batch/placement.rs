use crate::NodeParams;
#[allow(unused_imports)]
use crate::units::Lu;
use super::super::LayoutNode;
use super::{Frame, Host, Node, NodeKey, State};
use crate::placement_work::PlacementWork;
use crate::{Axis, ChildrenLayout, LayoutParams, NodeLayoutData, SameInput, Size, Kernel};
use crate::layout_tree::arena::Arena as SlotMap;

impl State {
    pub(super) fn note_visibility(
        &mut self,
        key: NodeKey,
        old: &LayoutParams,
        new: &LayoutParams,
    ) -> bool {
        if old.node.disabled == new.node.disabled {
            return false;
        }
        let Some(frame) = self.frame.as_mut().filter(|frame| frame.covers_visibility) else {
            return false;
        };
        let Some(row) = frame.indices.get(&key) else {
            return false;
        };
        let old_with_new_visibility = LayoutParams {
            node: NodeParams { disabled: new.node.disabled, ..old.node },
            ..*old
        };
        if !crate::incremental::placement_only(old_with_new_visibility, *new) {
            return false;
        }
        if self.visibility_roots.try_reserve(1).is_err() {
            return false;
        }
        self.visibility_roots.push(key);
        // Refresh needs the last settled flag to detect changes inherited
        // by descendants or canceled by another edit before the next solve.
        let disabled = frame.params[row].node.disabled;
        frame.params.set(row, &LayoutParams { node: NodeParams { disabled, ..new.node }, ..*new });
        self.visibility_dirty = true;
        if !old_with_new_visibility.same_input(new) {
            self.queue_placement(key);
        }
        true
    }

    pub(super) fn note_placement(
        &mut self,
        key: NodeKey,
        old: &LayoutParams,
        new: &LayoutParams,
    ) -> bool {
        if !crate::incremental::placement_only(*old, *new) {
            return false;
        }
        self.queue_placement(key);
        true
    }

    fn queue_placement(&mut self, key: NodeKey) {
        if self.placement_edits.try_reserve(1).is_ok() {
            self.placement_edits.push(key);
        } else {
            self.output_changed();
        }
    }

    pub(in crate::layout_tree) fn can_retain_reorder(
        &self,
        parent: NodeKey,
        params: &LayoutParams,
    ) -> bool {
        // A permutation of the same in-flow children preserves the request
        // set for a Stack or Free container. Placement of other containers
        // can also publish child-specific sizing state.
        !self.graph_dirty
            && !params.node.disabled
            && crate::arrangement::lineless(&params.layout.arrangement)
            && self.frame.as_ref().is_some_and(|frame| frame.indices.get(&parent).is_some())
    }

    pub(in crate::layout_tree) fn retain_reorder(
        &mut self,
        records: &SlotMap<NodeKey, LayoutNode>,
        table: &crate::params_table::ParamsTable,
        touched: [Option<NodeKey>; 4],
        parent: NodeKey,
        layout: ChildrenLayout,
    ) {
        let Some(record) = records.get(parent) else { return };
        let parent_params = *table.get(record.params);
        self.retain_reorder_of(records, &parent_params, touched, parent, layout);
    }

    /// [`retain_reorder`](Self::retain_reorder) for any tree's links, the
    /// parent's parameters given.
    pub(in crate::layout_tree) fn retain_reorder_of<R: super::splice::Records + ?Sized>(
        &mut self,
        records: &R,
        parent_style: &LayoutParams,
        touched: [Option<NodeKey>; 4],
        parent: NodeKey,
        layout: ChildrenLayout,
    ) {
        let Some(frame) = &mut self.frame else {
            return;
        };
        let mut staged = [None; 4];
        for (slot, key) in staged.iter_mut().zip(touched) {
            let Some(key) = key else { continue };
            let Some((row, node)) = frame.updated_sibling_links(records, key) else {
                return;
            };
            *slot = Some((row, node));
        }
        frame.stack_placement.invalidate();
        frame.stack_fit.invalidate();
        frame.stack_shares.invalidate();
        for (row, node) in staged.into_iter().flatten() {
            frame.nodes[row] = Some(node);
        }
        self.graph_dirty = false;
        if has_intrinsic_declaration(parent_style) || crate::arrangement::stack(&layout).is_some()
        {
            // Recompute the parent producers because in-flow sizes are folded
            // in sibling order. Always refresh placement of the reordered stack.
            if self.reordered.try_reserve(1).is_ok() {
                self.reordered.push(parent);
            } else {
                self.invalidate();
            }
            self.queue_placement(parent);
        }
    }
}

pub(super) fn has_intrinsic_declaration(params: &LayoutParams) -> bool {
    [
        Some(params.rules.size.x),
        Some(params.rules.size.y),
        params.rules.min.x,
        params.rules.min.y,
        params.rules.max.x,
        params.rules.max.y,
    ]
    .into_iter()
    .any(|size| matches!(size, Some(Size::FitContent | Size::MinContent | Size::Automatic)))
}

impl Frame {
    pub(super) fn visibility_reuse<A: Kernel<NodeId = NodeKey>>(
        &self,
        source: &A,
        roots: &[NodeKey],
        last_parked: Option<usize>,
    ) -> (Option<usize>, bool) {
        let [key] = roots else { return (None, false) };
        let Some(row) = self.indices.get(key) else {
            return (None, false);
        };
        let Some(parent) = self.nodes[row].and_then(Node::parent) else {
            return (None, false);
        };
        let parent_style = &self.params[parent];
        // A Free parent with nonintrinsic sizes keeps the same sizing inputs
        // while one of its ordinary children is hidden.
        if !matches!(parent_style.layout.arrangement, ChildrenLayout::Free)
            || has_intrinsic_declaration(parent_style)
        {
            return (None, false);
        }
        let old_disabled = self.params[row].node.disabled;
        let disabled = source.node_layout_params(*key).node.disabled;
        (
            (disabled && !old_disabled).then_some(row),
            !disabled && old_disabled && last_parked == Some(row),
        )
    }

    pub(super) fn mark_visibility_change<A: Kernel<NodeId = NodeKey>>(
        &mut self,
        source: &A,
        row: usize,
        enabled: bool,
    ) {
        if let Some(parent) = self.nodes[row].and_then(Node::parent) {
            let Some(node) = self.nodes[parent] else {
                return;
            };
            // Read the final inherited flag even if refresh has not reached
            // this parent yet. Hidden paths do not have placement work.
            let parent_style = source.node_layout_params(node.key);
            if parent_style.node.disabled {
                return;
            }
            if !self.params[row].item.free_placement
                && !matches!(parent_style.layout.arrangement, ChildrenLayout::Free)
            {
                mark_subtree(&self.nodes, &mut self.records, parent);
                return;
            }
        }
        if enabled {
            mark_subtree(&self.nodes, &mut self.records, row);
        }
    }

    /// Place `row`'s subtree again without changing its sizes. Hiding a
    /// branch unpublishes its rectangles; when showing it again before the
    /// next solve cancels the edit, nothing else re-places the branch.
    pub(super) fn republish_subtree(&mut self, row: usize) {
        mark_subtree(&self.nodes, &mut self.records, row);
    }

    fn updated_sibling_links<R: super::splice::Records + ?Sized>(
        &self,
        records: &R,
        key: NodeKey,
    ) -> Option<(usize, Node)> {
        let row = self.indices.get(&key)?;
        let old = self.nodes[row]?;
        if !records.live(key) { return None; }
        let resolve = |link| match link {
            None => Some(None),
            Some(key) => self.indices.get(&key).map(Some),
        };
        if old.parent() != resolve(records.parent(key))? {
            return None;
        }
        let links = Node::new(
            old.key,
            old.parent(),
            resolve(records.first_child(key))?,
            resolve(records.next_sibling(key))?,
        )
        .ok()?;
        Some((row, links))
    }

    pub(super) fn place_dirty<A: Kernel<NodeId = NodeKey>>(
        &mut self,
        source: &mut A,
        edits: &[NodeKey],
    ) {
        self.stack_placement.note_dirty_marks();
        for key in edits {
            let Some(node) = self.indices.get(key) else {
                continue;
            };
            if !self.params[node].node.disabled {
                mark_subtree(&self.nodes, &mut self.records, node);
            }
        }
        if self.records[self.root].placement == PlacementWork::Clean {
            return;
        }
        if !self.any_turned && self.place_start_stacks(source, true) {
            return;
        }
        self.place_general::<_, true>(source, false);
    }
}

impl<A: Kernel<NodeId = NodeKey>> Host<'_, A> {
    /// A slot starts: what it outputs besides its value collects until its
    /// commit (`SlotOutput`).
    #[inline(always)]
    pub(super) fn begin_slot(&mut self) {
        self.output.active = true;
    }

    /// The slot's change to its node's placement, applied at its commit.
    #[inline(always)]
    pub(super) fn mark_slot(&mut self, node: usize, mark: super::PlacementMark) {
        self.output.mark = Some((node, mark));
    }

    /// Apply the slot's output, in its turn: its placement mark, then its
    /// warnings, in the order it raised them.
    #[inline(always)]
    pub(super) fn commit_slot(&mut self) {
        self.output.active = false;
        // Most slots leave nothing but their value.
        if self.output.mark.is_some() || !self.output.warnings.is_empty() {
            self.apply_slot_output();
        }
    }

    #[inline(never)]
    fn apply_slot_output(&mut self) {
        match self.output.mark.take() {
            Some((node, super::PlacementMark::Final(axis))) => self.mark_final_output(node, axis),
            Some((node, super::PlacementMark::Sized { affects_siblings })) => self.mark_sized_output(node, affects_siblings),
            None => {}
        }
        let mut warnings = core::mem::take(&mut self.output.warnings);
        for warning in warnings.drain(..) {
            self.layout_warning(warning);
        }
        self.output.warnings = warnings;
    }

    pub(super) fn mark_sized_output(&mut self, node: usize, affects_siblings: bool) {
        self.mark_output(node, affects_siblings, None);
    }

    pub(super) fn mark_final_output(&mut self, node: usize, axis: Axis) {
        self.mark_output(node, true, Some(axis));
    }

    fn mark_output(&mut self, node: usize, affects_siblings: bool, final_axis: Option<Axis>) {
        if self.records[self.root].placement == PlacementWork::Subtree {
            return;
        }
        let style = self.node_layout_params(node);
        let affected = if affects_siblings && !style.item.free_placement {
            self.parent(node)
                .filter(
                    |&parent| {
                        let layout = &self.node_layout_params(parent).layout.arrangement;
                        match crate::arrangement::stack(layout) {
                            // A Stack cursor reads only its main-axis child sizes.
                            Some(stack) => final_axis.is_none_or(|changed| changed == stack.axis),
                            None => !matches!(layout, ChildrenLayout::Free),
                        }
                    },
                )
                .unwrap_or(node)
        } else {
            node
        };
        mark_subtree(self.nodes, self.records, affected);
    }
}

fn mark_subtree(nodes: &[Option<Node>], records: &mut [NodeLayoutData], node: usize) {
    if records[node].placement == PlacementWork::Subtree {
        return;
    }
    records[node].mark_placement_changed();
    let mut parent = nodes[node].and_then(Node::parent);
    while let Some(id) = parent {
        let record = &mut records[id];
        if record.placement != PlacementWork::Clean {
            // Every path already marked here extends to the root.
            break;
        }
        record.placement = record.placement.with_child(PlacementWork::Subtree, false);
        parent = nodes[id].and_then(Node::parent);
    }
}

#[cfg(test)]
mod tests {
    use crate::{Factor, Lu};
    use crate::{BoxRules, ChildrenParams, ItemParams, Measure};
    #[allow(unused_imports)]
    use alloc::{borrow::ToOwned, boxed::Box, string::{String, ToString}, vec::Vec};
    use super::*;
    use crate::{
        Anchor, Arrange, Destination, LayoutTree, MainAxisCellSize, PixelScale,
        Pos, WindowOverflow, Xy,
    };

    fn fixed() -> LayoutParams {
        LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Pixels(Lu::from_px(26.375)), Size::Pixels(Lu::from_px(17.125))), ..LayoutParams::DEFAULT.rules },
            item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
            ..LayoutParams::DEFAULT
        }
    }

    fn capture_batch(tree: &mut LayoutTree, viewport: Xy<Lu>) {
        // The first solve captures the scheduler's graph.
        assert!(tree.solve_layout(viewport).unwrap().rebuilt_graph);
    }

    fn assert_fresh_bits(tree: &LayoutTree, viewport: Xy<Lu>) {
        let mut fresh = tree.clone();
        fresh.invalidate();
        fresh.solve_layout(viewport).unwrap();
        let bits = |tree: &LayoutTree| {
            let mut pending = vec![tree.root()];
            let mut output = Vec::new();
            while let Some(node) = pending.pop() {
                output.push(
                    tree.layout(&node)
                        .ok()
                        .map(|rect| [rect.x.map(Lu::to_bits), rect.y.map(Lu::to_bits)]),
                );
                let first = pending.len();
                pending.extend(tree.children(&node).unwrap().map(crate::NodeId::from));
                pending[first..].reverse();
            }
            output
        };
        assert_eq!(bits(tree), bits(&fresh));
    }

    #[test]
    fn local_placement_keeps_exact_rectangles_through_rounding_and_coupled_ancestors() {
        for mode in [
            ChildrenLayout::Free,
            ChildrenLayout::Sequence {
                axis: Axis::Y,
                spacing: Lu::from_px(1.375),
                arrange: Arrange::Center,
                lines: None,
            },
            ChildrenLayout::Sequence {
                axis: Axis::X,
                spacing: Lu::from_px(1.75),
                arrange: Arrange::End,
                lines: Some(crate::declarations::Lines::new(Lu::from_px(2.625))),
            },
            ChildrenLayout::Grid {
                columns: MainAxisCellSize::Count(2),
                spacing_x: Lu::from_px(3.125),
                spacing_y: Lu::from_px(2.375),
                main_axis: Axis::X,
                backfill: false, lanes: false
            },
        ] {
            let mut tree = LayoutTree::<()>::new();
            let root = tree.root();
            tree.set_pixel_scale(Some(PixelScale::try_from(Factor::from_f64(1.25)).unwrap()));
            tree.update_node_params(
                &root,
                LayoutParams {
                    rules: BoxRules { padding: Xy::new_symm([Lu::from_px(1.375), Lu::from_px(2.625)]), ..LayoutParams::DEFAULT.rules },
                    layout: ChildrenParams { arrangement: mode, ..LayoutParams::DEFAULT.layout },
                    ..LayoutParams::DEFAULT
                },
            )
            .unwrap();
            tree.add_node(&root, fixed()).unwrap();
            let branch = tree
                .add_node(
                    &root,
                    LayoutParams {
                        layout: ChildrenParams {
                            arrangement: ChildrenLayout::Sequence {
                                axis: Axis::X,
                                arrange: Arrange::Start,
                                spacing: Lu::from_px(1.75),
                                lines: None,
                            },
                            ..(fixed()).layout
                        },
                        ..fixed()
                    },
                )
                .unwrap();
            tree.add_node(
                &branch,
                LayoutParams {
                    rules: BoxRules { size: Xy::new_symm(Size::Pixels(Lu::from_px(6.125))), ..(fixed()).rules },
                    ..fixed()
                },
            )
            .unwrap();
            let free = tree
                .add_node(
                    &root,
                    LayoutParams {
                        item: ItemParams { free_placement: true, ..(fixed()).item },
                        ..fixed()
                    },
                )
                .unwrap();
            let viewport = Xy::new(Lu::from_px(74.25), Lu::from_px(83.75));
            capture_batch(&mut tree, viewport);

            let mut style = *tree.params(&branch).unwrap();
            style.item.position.x = Pos::End;
            style.layout.origin_flipped.x = true;
            tree.update_node_params(&branch, style).unwrap();
            let mut style = *tree.params(&free).unwrap();
            style.item.position.x = Pos::Pixels(Lu::from_px(99.25));
            style.item.anchor.x = Anchor::Center;
            style.item.window_overflow.x = WindowOverflow::Clamp;
            tree.update_node_params(&free, style).unwrap();
            let stats = tree.solve_layout(viewport).unwrap();
            assert!(!stats.rebuilt_graph && stats.computed == 0);
            assert_fresh_bits(&tree, viewport);
        }
    }

    #[test]
    fn reorder_updates_the_retained_walk_for_later_local_placement() {
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        let left = tree.add_node(&root, fixed()).unwrap();
        let right = tree.add_node(&root, fixed()).unwrap();
        let child = tree.add_node(&left, fixed()).unwrap();
        let viewport = Xy::new(Lu::px(120), Lu::px(200));
        capture_batch(&mut tree, viewport);
        tree.move_node(&left, Destination::LastChildOf(&root))
            .unwrap();
        let stats = tree.solve_layout(viewport).unwrap();
        assert!(!stats.rebuilt_graph && stats.computed == 0);
        assert_eq!(tree.children(&root).unwrap().next(), Some(right));

        let mut style = *tree.params(&child).unwrap();
        style.item.position = Xy::new(Pos::End, Pos::Pixels(Lu::from_px(7.5)));
        tree.update_node_params(&child, style).unwrap();
        tree.solve_layout(viewport).unwrap();
        assert_fresh_bits(&tree, viewport);
    }

    #[test]
    fn visibility_edits_reflow_siblings_and_publish_newly_enabled_children() {
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        let viewport = Xy::new(Lu::px(120), Lu::px(200));
        tree.set_pixel_scale(Some(PixelScale::try_from(Factor::from_f64(1.25)).unwrap()));
        tree.update_node_params(
            &root,
            LayoutParams {
                layout: ChildrenParams {
                    arrangement: ChildrenLayout::Sequence {
                        axis: Axis::Y,
                        arrange: Arrange::Start,
                        spacing: Lu::from_px(3.25),
                        lines: None,
                    },
                    ..LayoutParams::DEFAULT.layout
                },
                ..LayoutParams::DEFAULT
            },
        )
        .unwrap();
        let mut style = fixed();
        let branch = tree.add_node(&root, style).unwrap();
        let nested = tree.add_node(&branch, fixed()).unwrap();
        let sibling = tree.add_node(&root, fixed()).unwrap();
        capture_batch(&mut tree, viewport);
        let baseline = tree.layout(&sibling).unwrap();
        for disabled in [true, false, true, false] {
            style.node.disabled = disabled;
            tree.update_node_params(&branch, style).unwrap();
            assert!(!tree.solve_layout(viewport).unwrap().rebuilt_graph);
            assert_eq!(tree.layout(&nested).is_err(), disabled);
            assert_eq!(tree.layout(&sibling).unwrap() == baseline, !disabled);
            assert_fresh_bits(&tree, viewport);
        }

        // A later pose edit to the hidden node must preserve its old
        // visibility as a pending change for the enclosing Stack.
        style.node.disabled = true;
        tree.update_node_params(&branch, style).unwrap();
        style.item.position.x = Pos::Pixels(Lu::from_px(48.375));
        tree.update_node_params(&branch, style).unwrap();
        assert!(!tree.solve_layout(viewport).unwrap().rebuilt_graph);
        assert_ne!(tree.layout(&sibling).unwrap(), baseline);
        assert_fresh_bits(&tree, viewport);
    }

    #[test]
    fn a_placement_edit_followed_by_hiding_can_be_published_when_reenabled() {
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        let viewport = Xy::new(Lu::px(120), Lu::px(200));
        let mut style = fixed();
        let child = tree.add_node(&root, style).unwrap();
        capture_batch(&mut tree, viewport);
        style.item.position.x = Pos::Pixels(Lu::from_px(15.5));
        tree.update_node_params(&child, style).unwrap();
        style.node.disabled = true;
        tree.update_node_params(&child, style).unwrap();
        assert!(!tree.solve_layout(viewport).unwrap().rebuilt_graph);
        assert!(tree.layout(&child).is_err());
        style.node.disabled = false;
        tree.update_node_params(&child, style).unwrap();
        assert!(!tree.solve_layout(viewport).unwrap().rebuilt_graph);
        assert!(tree.layout(&child).is_ok());
        assert_fresh_bits(&tree, viewport);
    }

    #[test]
    fn visibility_and_placement_edits_share_the_retained_order() {
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        let viewport = Xy::new(Lu::from_px(120.5), Lu::from_px(200.25));
        tree.set_pixel_scale(PixelScale::new(Factor::from_f64(1.5)));
        let mut style = LayoutParams {
            node: NodeParams { disabled: true, ..(fixed()).node },
            ..fixed()
        };
        let popup = tree.add_node(&root, style).unwrap();
        let child = tree.add_node(&popup, fixed()).unwrap();
        capture_batch(&mut tree, viewport);
        assert!(tree.layout(&popup).is_err());

        style.node.disabled = false;
        style.item.position = Xy::new(Pos::Pixels(Lu::from_px(110.75)), Pos::Pixels(Lu::from_px(19.375)));
        style.item.window_overflow.x = WindowOverflow::Clamp;
        tree.update_node_params(&popup, style).unwrap();
        assert!(!tree.solve_layout(viewport).unwrap().rebuilt_graph);
        assert_fresh_bits(&tree, viewport);
        let before = tree.layout(&child).unwrap();

        style.node.disabled = true;
        tree.update_node_params(&popup, style).unwrap();
        style.item.position.y = Pos::Pixels(Lu::from_px(58.625));
        tree.update_node_params(&popup, style).unwrap();
        style.node.disabled = false;
        tree.update_node_params(&popup, style).unwrap();
        assert!(!tree.solve_layout(viewport).unwrap().rebuilt_graph);
        assert_ne!(tree.layout(&child).unwrap(), before);
        assert_fresh_bits(&tree, viewport);
    }

    #[test]
    fn a_free_parent_can_still_read_visible_child_sizes() {
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        let viewport = Xy::new(Lu::from_px(120.5), Lu::from_px(200.25));
        let parent = tree
            .add_node(
                &root,
                LayoutParams {
                    rules: BoxRules { size: Xy::new(Size::FitContent, Size::Pixels(Lu::px(60))), ..LayoutParams::DEFAULT.rules },
                    ..LayoutParams::DEFAULT
                },
            )
            .unwrap();
        let mut style = fixed();
        let visible = tree.add_node(&parent, style).unwrap();
        tree.add_node(
            &parent,
            LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(8)), Size::Pixels(Lu::px(6))), ..(fixed()).rules },
                ..fixed()
            },
        )
        .unwrap();
        capture_batch(&mut tree, viewport);
        let before = tree.layout(&parent).unwrap();
        style.node.disabled = true;
        tree.update_node_params(&visible, style).unwrap();
        assert!(!tree.solve_layout(viewport).unwrap().rebuilt_graph);
        assert_ne!(tree.layout(&parent).unwrap(), before);
        assert_fresh_bits(&tree, viewport);
    }

    #[test]
    fn a_parked_free_branch_reuses_sizes_until_inputs_change() {
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        let viewport = Xy::new(Lu::from_px(120.5), Lu::from_px(200.25));
        let mut style = fixed();
        let popup = tree.add_node(&root, style).unwrap();
        let label = tree
            .add_node(
                &popup,
                LayoutParams {
                    rules: BoxRules { size: Xy::new_symm(Size::FitContent), ..(fixed()).rules },
                    measure: Measure { text: crate::TextContent::Fixed, ..(fixed()).measure },
                    ..fixed()
                },
            )
            .unwrap();
        let measure = |_, content: Option<&mut ()>, _| {
            Xy::new(if content.is_some() { Lu::px(40) } else { Lu::px(23) }, Lu::px(12))
        };
        let captured = tree
            .solve_layout_with_measure(viewport, measure)
            .unwrap();
        assert!(captured.rebuilt_graph);
        let before = tree.layout(&label).unwrap();
        style.node.disabled = true;
        tree.update_node_params(&popup, style).unwrap();
        tree.solve_layout_with_measure(viewport, measure)
            .unwrap();
        style.node.disabled = false;
        tree.update_node_params(&popup, style).unwrap();
        let stats = tree
            .solve_layout_with_measure(viewport, measure)
            .unwrap();
        assert!(!stats.rebuilt_graph && stats.computed == 0);
        assert_eq!(tree.layout(&label).unwrap(), before);

        style.node.disabled = true;
        tree.update_node_params(&popup, style).unwrap();
        tree.solve_layout_with_measure(viewport, measure)
            .unwrap();
        tree.update_node_context(&label, Some(())).unwrap();
        tree.solve_layout_with_measure(viewport, measure)
            .unwrap();
        style.node.disabled = false;
        tree.update_node_params(&popup, style).unwrap();
        let stats = tree
            .solve_layout_with_measure(viewport, measure)
            .unwrap();
        assert!(!stats.rebuilt_graph && stats.computed > 0);
        let rect = tree.layout(&label).unwrap();
        assert_eq!(rect.x[1] - rect.x[0], Lu::px(40));
    }

    #[test]
    fn stack_reorder_keeps_the_order_and_updates_sibling_geometry() {
        for scale in [None, PixelScale::new(Factor::from_f64(1.3))] {
            let viewport = Xy::new_symm(Lu::from_px(122.375));
            let mut tree = LayoutTree::<()>::new();
            tree.set_pixel_scale(scale);
            let root = tree.root();
            let parent = tree
                .add_node(
                    &root,
                    LayoutParams {
                        rules: BoxRules { size: Xy::new_symm(Size::FitContent), ..LayoutParams::DEFAULT.rules },
                        layout: ChildrenParams {
                            arrangement: ChildrenLayout::Sequence {
                                axis: Axis::X,
                                spacing: Lu::from_px(1.375),
                                arrange: Arrange::Start,
                                lines: None,
                            },
                            ..LayoutParams::DEFAULT.layout
                        },
                        item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
                        ..LayoutParams::DEFAULT
                    },
                )
                .unwrap();
            let first = tree.add_node(&parent, fixed()).unwrap();
            let second = tree.add_node(&parent, fixed()).unwrap();
            capture_batch(&mut tree, viewport);
            let before = tree.layout(&first).unwrap();
            tree.move_node(&second, Destination::Before(&first))
                .unwrap();
            let stats = tree.solve_layout(viewport).unwrap();
            assert!(!stats.rebuilt_graph);
            assert_ne!(tree.layout(&first).unwrap(), before);
            assert_fresh_bits(&tree, viewport);
        }
    }

    #[test]
    fn stack_reorder_recomputes_share_in_the_new_sibling_order() {
        let viewport = Xy::new(Lu::px(16777216), Lu::px(200));
        let mut tree = LayoutTree::<()>::new();
        let root = tree.root();
        let mut style = *tree.params(&root).unwrap();
        style.layout.arrangement = ChildrenLayout::Sequence {
            axis: Axis::X,
            arrange: Arrange::Start,
            spacing: Lu::ZERO,
            lines: None,
        };
        tree.update_node_params(&root, style).unwrap();
        let child = |size| LayoutParams {
            rules: BoxRules { size: Xy::new(size, Size::Pixels(Lu::px(12))), ..(fixed()).rules },
            ..fixed()
        };
        let fill = tree.add_node(&root, child(Size::Fill)).unwrap();
        let large = tree
            .add_node(&root, child(Size::Pixels(Lu::px(8388608))))
            .unwrap();
        let small = [
            tree.add_node(&root, child(Size::Pixels(Lu::HALF))).unwrap(),
            tree.add_node(&root, child(Size::Pixels(Lu::HALF))).unwrap(),
        ];
        capture_batch(&mut tree, viewport);
        let before = tree.layout(&fill).unwrap();
        for node in small {
            tree.move_node(&node, Destination::Before(&large)).unwrap();
        }
        assert!(!tree.solve_layout(viewport).unwrap().rebuilt_graph);
        // Sums are exact in layout units, so the new order gives the same share.
        assert_eq!(tree.layout(&fill).unwrap(), before);
        assert_fresh_bits(&tree, viewport);
    }
}

