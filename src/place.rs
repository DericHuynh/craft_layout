#[allow(unused_imports)]
use crate::units::Num;
#[allow(unused_imports)]
use alloc::vec::Vec;
use core::borrow::Borrow;

use crate::*;
#[cfg(any(test, not(target_arch = "x86_64")))]
use crate::placement_geometry as geometry;
use crate::placement_geometry::RustFloat;
use crate::vec_memory::RustVec;
use crate::vec_memory::VecMemory;
use crate::packed_stack_leaf::PreparedStackLeaf;

#[path = "free_placement.rs"]
mod free_placement;
pub use free_placement::FreePlacementError;

#[path = "placement_node.rs"]
mod placement_node;
#[path = "placement_modes.rs"]
pub(crate) mod placement_modes;

#[path = "placement_entry.rs"]
pub(crate) mod placement_entry;

#[path = "placement_walk.rs"]
mod placement_walk;

#[path = "stack_line.rs"]
pub(crate) mod stack_line;

#[path = "placement_batch.rs"]
mod placement_batch;

struct NodeOutput<'tree, T: ?Sized + Kernel, S, const UNSNAPPED: bool = false> {
    fresh_placement: bool,
    tree: &'tree mut T,
    snapper: Option<S>,
    /// `LayoutData::content_tracks`, held for the placement pass.
    tracks: alloc::vec::Vec<(T::NodeId, bool, crate::grid_sizing::SizedTracks)>,
}

impl<T: ?Sized + Kernel, S: Borrow<Snapper>, const UNSNAPPED: bool> NodeOutput<'_, T, S, UNSNAPPED> {
    #[inline(always)]
    fn snapper(&self) -> Option<&Snapper> { if UNSNAPPED { None } else { self.snapper.as_ref().map(Borrow::borrow) } }

    /// The slot a reframed node takes in its parent: its size swapped when
    /// turned (`LayoutParams::turned`), its footprint under a layout
    /// transform (`geometry::footprint`); `None` for any other node, whose
    /// slot is its box.
    #[inline(always)]
    fn slot_of(&self, id: T::NodeId) -> Option<[Num; 2]> {
        let params = self.tree.node_layout_params(id);
        if !params.reframed() { return None; }
        let [w, h] = crate::placement_adapter::size(self.tree, id);
        Some(match params.transform {
            Some(transform) => [false, true].map(|vertical| crate::geometry::footprint(params.outline, transform.linear, [w, h], vertical)),
            None => [h, w],
        })
    }

    /// A reframed node is laid out as its own box centred in its slot: the
    /// insets from the slot to that box, `(slot − own) / 2` on each axis
    /// (negative where its box reaches past the slot).
    #[inline(always)]
    fn turn_insets(&self, id: T::NodeId) -> Option<[Num; 2]> {
        let [sw, sh] = self.slot_of(id)?;
        let [w, h] = crate::placement_adapter::size(self.tree, id);
        Some([(sw - w) * 0.5, (sh - h) * 0.5])
    }
}

/// What the stack placement reads of a child: the size its parent arranges
/// (swapped for a turned child) and whether it still needs writing.
#[derive(Clone, Copy)]
pub(crate) struct StackView {
    size: [Num; 2],
    dirty: bool,
}

impl placement_modes::StackDataModel for StackView {}

impl placement_modes::StackData for StackView {
    #[inline(always)]
    fn stack_size(&self) -> [Num; 2] { self.size }

    #[inline(always)]
    fn dirty(&self) -> bool { self.dirty }
}

impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool> placement_node::NodeModel<T::NodeId> for NodeOutput<'_, T, S, UNSNAPPED> {
    type PublicationFloat = RustFloat;
}

impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool> placement_node::NodeTarget<T::NodeId> for NodeOutput<'_, T, S, UNSNAPPED> {
    #[inline(always)]
    fn read_work(&self, node: T::NodeId) -> Option<crate::placement_work::PlacementWork> {
        Some(crate::placement_adapter::read_work(self.tree, node))
    }

    #[inline(always)]
    fn clear_work(&mut self, node: T::NodeId) {
        crate::placement_adapter::clear_work(self.tree, node);
    }

    #[inline(always)]
    fn snap(&self, [[left, right], [top, bottom]]: placement_node::Edges) -> placement_node::Edges {
        match self.snapper() {
            Some(snapper) => {
                let [left, right, top, bottom] = snapper.snap([left, right, top, bottom]);
                [[left, right], [top, bottom]]
            }
            None => [[left, right], [top, bottom]],
        }
    }

    #[inline(always)]
    fn subtract_edges(left: Num, right: Num) -> Num { left - right }

    #[inline(always)]
    fn write(&mut self, node: T::NodeId, absolute: placement_node::Edges, local: placement_node::Edges) {
        // A turned node shows its own box, centred in its slot.
        let (absolute, local) = match self.turn_insets(node) {
            Some([dx, dy]) => {
                let inset = |[[l, r], [t, b]]: placement_node::Edges| [[l + dx, r - dx], [t + dy, b - dy]];
                (self.snap(inset(absolute)), inset(local))
            }
            None => (absolute, local),
        };
        crate::placement_adapter::publish(self.tree, node, absolute, local);
    }

    #[inline(always)]
    fn first_child(&self, node: T::NodeId) -> Option<T::NodeId> {
        self.tree.first_child(node)
    }
}

impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool>
    placement_modes::FreePlacementInputs<T::NodeId> for NodeOutput<'_, T, S, UNSNAPPED> {}

impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool> placement_modes::SiblingTarget<T::NodeId> for NodeOutput<'_, T, S, UNSNAPPED> {
    #[inline(always)]
    fn next_sibling(&self, id: T::NodeId) -> Option<T::NodeId> { self.tree.next_sibling(id) }

    #[inline(always)]
    fn disabled(&self, id: T::NodeId) -> bool { self.tree.node_layout_params(id).disabled }

    #[inline(always)]
    fn size(&self, id: T::NodeId) -> [Num; 2] {
        // A reframed node's slot (`slot_of`).
        match self.slot_of(id) { Some(slot) => slot, None => crate::placement_adapter::size(self.tree, id) }
    }

    #[inline(always)]
    fn free_style(&self, id: T::NodeId) -> placement_modes::FreeStyle {
        crate::placement_adapter::free_style(self.tree.node_layout_params(id))
    }

    #[inline(always)]
    fn align_style(&self, id: T::NodeId) -> placement_modes::StackStyle {
        crate::placement_adapter::stack_style::<RustFloat>(self.tree.node_layout_params(id))
    }

    #[inline(always)]
    fn margins(&self, id: T::NodeId, x: bool) -> [Num; 2] {
        margins(self.tree.node_layout_params(id), if x { X } else { Y })
    }

    #[inline(always)]
    fn declaration(&self, id: T::NodeId, x: bool, kind: Kind) -> Option<Size> {
        // As its parent sees it (`sizing_child::declaration`): a transformed
        // child declares only its content; a turned one on its own axis.
        if self.tree.node_layout_params(id).transform.is_some() {
            return matches!(kind, Kind::Regular).then_some(Size::FitContent);
        }
        let axis = if x { X } else { Y };
        self.tree.read_size(id, self.tree.child_axis(id, axis), kind)
    }

    #[inline(always)]
    fn window_size(&mut self, x: bool) -> Num {
        crate::placement_adapter::window_axis(&self.tree.layout_data().window_size, x)
    }
}

impl placement_modes::StackDataModel for NodeLayoutData {}

impl placement_modes::StackData for NodeLayoutData {
    #[inline(always)]
    fn stack_size(&self) -> [Num; 2] {
        let size = self.size();
        [size.x, size.y]
    }

    #[inline(always)]
    fn dirty(&self) -> bool {
        self.placement != PlacementWork::Clean
    }
}

impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool> placement_batch::OutputModel<T::NodeId, [Num; 4]> for NodeOutput<'_, T, S, UNSNAPPED> {}

impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool> placement_batch::BatchTarget<T::NodeId, [Num; 4]> for NodeOutput<'_, T, S, UNSNAPPED> {
    #[inline]
    fn snap(&mut self, edges: &mut [[Num; 4]]) {
        if let Some(snapper) = self.snapper() { snapper.snap_many(edges); }
    }

    #[inline]
    fn write(&mut self, node: T::NodeId, [left, right, top, bottom]: [Num; 4], dirty: bool, origin: [Num; 2]) {
        placement_node::write_snapped(self, node, [[left, right], [top, bottom]], origin, dirty);
    }
}

impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool> placement_modes::StackTarget<T::NodeId> for NodeOutput<'_, T, S, UNSNAPPED> {
    type Data = StackView;

    #[inline(always)]
    fn stack_data(&self, id: T::NodeId) -> StackView {
        use placement_modes::SiblingTarget;
        StackView { size: self.size(id), dirty: self.tree.node_layout_data(id).placement != PlacementWork::Clean }
    }

    #[inline(always)]
    fn stack_params(&self, id: T::NodeId) -> &LayoutParams { self.tree.node_layout_params(id) }

    #[inline(always)]
    fn edge_item(&self, id: T::NodeId) -> bool {
        let in_flow = |id: T::NodeId| { let p = self.tree.node_layout_params(id); !p.disabled && !p.free_placement };
        let Some(parent) = self.tree.parent(id) else { return true };
        let mut first = self.tree.first_child(parent);
        while let Some(at) = first { if in_flow(at) { break; } first = self.tree.next_sibling(at); }
        if first == Some(id) { return true; }
        let mut next = self.tree.next_sibling(id);
        while let Some(at) = next { if in_flow(at) { return false; } next = self.tree.next_sibling(at); }
        true
    }

    #[inline(always)]
    fn contour_start(previous: crate::geometry::Outline, previous_rect: placement_node::Edges, outline: crate::geometry::Outline, rect: placement_node::Edges, x: bool, earlier: Option<Num>) -> Num {
        crate::geometry::contour_start_after(previous, previous_rect, outline, rect, x, earlier)
    }

    #[inline(always)]
    fn furthest_end(earlier: Option<Num>, rect: placement_node::Edges, x: bool) -> Option<Num> {
        crate::geometry::furthest_end(earlier, rect, x)
    }

    #[inline(always)]
    fn stack_align(params: &LayoutParams) -> placement_modes::StackStyle {
        crate::placement_adapter::stack_style::<RustFloat>(params)
    }

    #[inline(always)]
    fn snapping(&self) -> bool { !UNSNAPPED && self.snapper.is_some() }

    #[inline(always)]
    fn full_unsnapped(&self) -> bool { UNSNAPPED }
}

impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool> placement_modes::WrapTarget<T::NodeId> for NodeOutput<'_, T, S, UNSNAPPED> {
    #[inline(always)]
    fn ready_wrap_lines(&self, id: T::NodeId) -> bool {
        {
            self.fresh_placement && self.snapper().is_none()
                && self.tree.node_layout_data(id).prepared_placement & NodeLayoutData::PREPARED_WRAP != 0
        }
    }

    #[inline(always)]
    fn ready_wrap_start(&self, id: T::NodeId) -> bool {
        self.tree.node_layout_data(id).prepared_placement & NodeLayoutData::PREPARED_WRAP_START != 0
    }

    #[inline(always)]
    fn wrap_last_line(&self, id: T::NodeId) -> crate::declarations::LastLine {
        self.tree.node_layout_params(id).children_layout.last_line()
    }

    #[inline(always)]
    fn wrap_line_height(&self, id: T::NodeId) -> Num {
        Num::from_bits(self.tree.node_layout_data(id).parent_flow[1])
    }

    #[inline(always)]
    fn same_cursor(&self, next: Option<T::NodeId>, id: T::NodeId) -> bool { next == Some(id) }

    #[inline(always)]
    fn wrap_in_flow(&self, id: T::NodeId) -> bool {
        let params = self.tree.node_layout_params(id);
        !params.disabled && !params.free_placement
    }

    #[inline(always)]
    fn wrap_marked(&self, id: T::NodeId) -> bool { self.tree.node_layout_data(id).flags.starts_wrap_line() }

    #[inline(always)]
    fn wrap_slot(&self, id: T::NodeId, x: bool, kind: Kind) -> Num {
        // On the child's own axis (`Solve::child_axis`), or its footprint.
        let axis = if x { X } else { Y };
        if self.tree.node_layout_params(id).transform.is_some() && matches!(kind, Kind::Regular | Kind::Final) {
            return self.tree.seen_final(id, axis);
        }
        self.tree.get_solved_value(id, self.tree.child_axis(id, axis), kind)
    }

}


impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool> placement_modes::GridTarget<T::NodeId> for NodeOutput<'_, T, S, UNSNAPPED> {
    #[inline(always)]
    fn grid_lines(&self, id: T::NodeId) -> [Num; 2] {
        crate::placement_adapter::grid_lines(self.tree, id)
    }

    #[inline(always)]
    fn grid_cell(&self, id: T::NodeId) -> [Num; 2] {
        crate::placement_adapter::grid_cell(self.tree, id)
    }

    #[inline(always)]
    fn grid_style(&self, id: T::NodeId) -> placement_modes::GridStyle {
        crate::placement_adapter::grid_style::<RustFloat>(self.tree.node_layout_params(id))
    }

    fn grid_rows(&self, grid: T::NodeId) -> Option<crate::declarations::GridTracks> {
        self.tree.node_layout_params(grid).grid_rows
    }

    fn track_edges(&self, grid: T::NodeId, vertical: bool, start: Num, span: u16) -> Option<(Num, Num)> {
        let params = self.tree.node_layout_params(grid);
        if !crate::grid_content::sized_axis_of::<RustFloat>(params, vertical) { return None; }
        let (_, _, tracks) = self.tracks.iter().find(|(node, axis, _)| *node == grid && *axis == vertical)?;
        let start = if start.is_finite() && start >= 0.0 { start as usize } else { 0 };
        Some(tracks.edges(start, span as usize))
    }

    fn subgrid_rows(&self, grid: T::NodeId) -> Option<(crate::declarations::GridTracks, Num)> {
        let params = self.tree.node_layout_params(grid);
        if !params.subgrid_rows { return None; }
        // The parent's rows as it sized them from its items, where it does.
        if let Some(window) = crate::solve::resolved_subgrid_window(self.tree, grid, true, &self.tracks) { return Some(window); }
        let parent = self.tree.parent(grid).map(|parent| *self.tree.node_layout_params(parent));
        let cell = crate::placement_adapter::grid_cell(self.tree, grid);
        // The assigned row across the parent's main axis.
        let row = match parent.map(|outer| outer.children_layout) {
            Some(crate::ChildrenLayout::Grid { main_axis, .. }) => cell[1 - main_axis.index()],
            _ => 0.0,
        };
        let row = if row.is_finite() && row >= 0.0 { row as u32 } else { 0 };
        Some(crate::sizing_finish::subgrid_rows_of(params, parent.as_ref(), row))
    }

    fn subgrid_template(&self, grid: T::NodeId) -> (crate::declarations::GridTracks, Num) {
        if let Some(window) = crate::solve::resolved_subgrid_window(self.tree, grid, false, &self.tracks) { return window; }
        let parent = self.tree.parent(grid).map(|parent| *self.tree.node_layout_params(parent));
        let params = self.tree.node_layout_params(grid);
        // Its column along the parent's main axis: its lane in a parent
        // that chains its items, as sizing read it.
        let column = crate::solve::Solve::item_column(self.tree, grid);
        crate::sizing_finish::subgrid_of(params, parent.as_ref(), column)
    }

    #[inline(always)]
    fn per_cell(&self, parent: T::NodeId) -> bool { self.tree.node_layout_params(parent).per_cell_grid() }

    fn extend_cell(&self, parent: T::NodeId, cell: [Num; 2], span: [u16; 2], lines: [Num; 2], edges: placement_node::Edges) -> placement_node::Edges {
        let size = crate::placement_adapter::size(self.tree, parent);
        let reach = crate::geometry::grid_cell_extensions(self.tree.node_layout_params(parent), size, cell, span, lines);
        [0, 1].map(|a| [edges[a][0] - reach[a][0], edges[a][1] + reach[a][1]])
    }

    #[inline(always)]
    fn grid_start([x, y]: [Num; 2], [dx, dy]: [Num; 2], [cx, cy]: [Num; 2], [w, h]: [Num; 2]) -> placement_node::Edges {
        let rect = grid_start_rect(Xy::new(x, y), Xy::new(dx, dy), Xy::new(cx, cy), Xy::new(w, h));
        [rect.x, rect.y]
    }
}

impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool> placement_modes::ParentTarget<T::NodeId> for NodeOutput<'_, T, S, UNSNAPPED> {
    #[inline(always)]
    fn ready_pair(&self, id: T::NodeId) -> bool {
        {
            self.fresh_placement && self.snapper().is_none()
                && self.tree.node_layout_data(id).prepared_placement & NodeLayoutData::PREPARED_PAIR != 0
        }
    }

    #[inline(always)]
    fn packed_leaf_span(&mut self, id: T::NodeId) -> Option<[usize; 2]> {
        {
            if !self.fresh_placement || self.snapper().is_some() { return None; }
            let record = self.tree.node_layout_data(id);
            let ready = NodeLayoutData::PREPARED_FIT_LEAVES | NodeLayoutData::PREPARED_WRAP_START;
            if record.prepared_placement & ready == 0 { return None; }
            let prepared = &mut self.tree.layout_data().packed_stack_leaves;
            if prepared.next_parent() != Some(id) { return None; }
            prepared.take_span()
        }
    }

    #[inline(always)]
    fn take_uniform_leaves(&mut self, id: T::NodeId) -> Option<([Num; 2], Vec<T::NodeId>)> {
        if self.fresh_placement && UNSNAPPED
            && self.tree.node_layout_data(id).prepared_placement & NodeLayoutData::PREPARED_UNIFORM_LEAVES != 0
        {
            let workspace = &mut self.tree.layout_data().packed_stack_leaves;
            if let Some((parent, size)) = workspace.uniform_run {
                if parent == id {
                    workspace.uniform_run = None;
                    return Some((size, RustVec::take(&mut workspace.uniform_ids)));
                }
            }
        }
        let _ = id;
        None
    }

    #[inline(always)]
    fn recycle_uniform_leaves(&mut self, ids: Vec<T::NodeId>) {
        self.tree.layout_data().packed_stack_leaves.uniform_ids = ids;
    }

    #[inline(always)]
    fn same_packed_id(&self, left: T::NodeId, right: T::NodeId) -> bool { left == right }

    #[inline]
    fn take_packed_leaves(&mut self) -> Vec<PreparedStackLeaf<T::NodeId>> {
        RustVec::take(&mut self.tree.layout_data().packed_stack_leaves.rows)
    }

    #[inline]
    fn put_packed_leaves(&mut self, rows: Vec<PreparedStackLeaf<T::NodeId>>) {
        self.tree.layout_data().packed_stack_leaves.rows = rows;
    }

    #[inline(always)]
    fn parent_style(&self, id: T::NodeId) -> placement_modes::ParentStyle {
        let mut style = crate::placement_adapter::parent_style(self.tree.node_layout_params(id));
        // Its children sit in its content region: inset by its outline when
        // it keeps them off its corners (`geometry::insets`).
        let params = self.tree.node_layout_params(id);
        if params.containment.avoids_corners() {
            // Its outline's insets, each axis with its declared bound across,
            // as sizing reads them (`geometry::box_insets`); one by one, its
            // middle items' cross insets (`geometry::middle_insets`).
            let size = crate::placement_adapter::size(self.tree, id);
            style.padding = crate::geometry::box_insets(params, size);
            // Not when a sibling can be pulled out of the band (`sizing_finish::pulled`).
            let pulled = match params.children_layout {
                ChildrenLayout::Sequence { axis, .. } => {
                    let mut next = self.tree.first_child(id);
                    let mut pulls = false;
                    while let Some(child) = next {
                        let p = self.tree.node_layout_params(child);
                        pulls |= !p.disabled && !p.free_placement && p.margin[axis].iter().any(|m| m.pulls());
                        next = self.tree.next_sibling(child);
                    }
                    pulls
                }
                _ => false,
            };
            style.items = if pulled { None } else { crate::geometry::middle_insets(params, size) };
        }
        // A turned node's children are placed in its own box, centred in its
        // slot: the slot inset by `turn_insets`.
        if let Some([dx, dy]) = self.turn_insets(id) {
            style.padding = [[style.padding[0][0] + dx, style.padding[0][1] + dx], [style.padding[1][0] + dy, style.padding[1][1] + dy]];
        }
        style
    }

    #[inline(always)]
    fn free_placement(&self, id: T::NodeId) -> bool { self.tree.node_layout_params(id).free_placement }

    #[inline(always)]
    fn prefers_batch(&self) -> bool { self.snapper().is_some_and(Snapper::prefers_batch) }

    #[inline(always)]
    fn placed_children(&self, id: T::NodeId) -> u32 { self.tree.node_layout_data(id).n_placed_children }

}

impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool> placement_modes::RootTarget<T::NodeId> for NodeOutput<'_, T, S, UNSNAPPED> {
    #[inline(always)]
    fn clear_scale_changed(&mut self) {
        { self.tree.layout_data().placement_scale_changed = false; }
    }

    #[inline(always)]
    fn root_id(&self) -> T::NodeId { self.tree.root() }

    #[inline(always)]
    fn pixel_scale(&mut self) -> Option<Num> { if UNSNAPPED { None } else { self.tree.layout_data().pixel_scale } }
}

impl<T: Kernel + ?Sized, const UNSNAPPED: bool> placement_entry::RootPlacementTarget<T::NodeId> for NodeOutput<'_, T, Snapper, UNSNAPPED> {
    #[inline(always)]
    fn prepare_rounding(&mut self, scale: Option<Num>) { if !UNSNAPPED { self.snapper = scale.map(Snapper::new); } }
}

impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool> placement_entry::FreeTarget<T::NodeId> for NodeOutput<'_, T, S, UNSNAPPED> {
    #[inline(always)]
    fn mark_repositioned(&mut self, node: T::NodeId) {
        self.tree.node_layout_data_mut(node).mark_placement_changed();
    }
}

impl placement_modes::StackMath for RustFloat {
    #[inline(always)]
    fn negate(value: Num) -> Num { -value }

    #[inline(always)]
    fn with_margin(x: Num, margin: Num) -> Num { stack_line::with_margin(x, margin) }

    #[inline(always)]
    fn place(cursor: &mut Num, flipped: bool, range: [Num; 2], size: Num, margin: [Num; 2], gap: Num) -> [Num; 2] {
        stack_line::place(cursor, flipped, range, size, margin, gap)
    }

    #[inline(always)]
    fn place_start(cursor: &mut Num, cross_start: Num, x: bool, size: [Num; 2], gap: Num) -> placement_node::Edges {
        stack_line::place_start(cursor, cross_start, x, size, gap)
    }
}

impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool> crate::tree_walk::LinkModel for NodeOutput<'_, T, S, UNSNAPPED> {
    type Id = T::NodeId;
}

impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool> crate::tree_walk::AncestorLinks for NodeOutput<'_, T, S, UNSNAPPED> {
    #[inline(always)]
    fn following(&self, node: Self::Id) -> Option<Self::Id> { self.tree.next_sibling(node) }

    #[inline(always)]
    fn enclosing(&self, node: Self::Id) -> Option<Self::Id> { self.tree.parent(node) }

    #[inline(always)]
    fn same(&self, node: Self::Id, root: Self::Id) -> bool { node == root }
}

impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool> free_placement::PreflightModel for NodeOutput<'_, T, S, UNSNAPPED> {
    type Axis = Axis;
}

impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool> free_placement::PreflightHost for NodeOutput<'_, T, S, UNSNAPPED> {
    #[inline(always)]
    fn style(&self, node: Self::Id) -> free_placement::PreflightStyle<Self::Axis> {
        let params = self.tree.node_layout_params(node);
        free_placement::PreflightStyle {
            disabled: params.disabled,
            free: params.free_placement,
            free_children: matches!(params.children_layout, ChildrenLayout::Free),
            wrap_cross_axis: match params.children_layout {
                ChildrenLayout::Sequence { axis, lines: Some(_), .. } => Some(axis.other()),
                _ => None,
            },
        }
    }

    #[inline(always)]
    fn first_child(&self, node: Self::Id) -> Option<Self::Id> { self.tree.first_child(node) }

    #[inline(always)]
    fn finals(&self, node: Self::Id) -> [u32; 2] {
        let flags = self.tree.node_layout_data(node).flags;
        [flags.check_state(X, Kind::Final), flags.check_state(Y, Kind::Final)]
    }

    #[inline(always)]
    fn flex_declarations(&self, node: Self::Id, axis: Self::Axis) -> [Option<bool>; 3] {
        DECLARED_SIZES.map(|kind| self.tree.read_size(node, axis, kind).map(|size| size.is_flex()))
    }

    #[inline(always)]
    fn declared_states(&self, node: Self::Id, axis: Self::Axis) -> [u32; 3] {
        let flags = self.tree.node_layout_data(node).flags;
        DECLARED_SIZES.map(|kind| flags.check_state(axis, kind))
    }
}

/// The placement part of the layout. Every `Kernel` gets it from the blanket impl.
pub(crate) trait Place: Solve {

    fn place_nodes_with<const PARTIAL: bool>(&mut self, fresh_placement: bool) -> placement_entry::RootPlacement<Self::NodeId> {
        let tracks = core::mem::take(&mut self.layout_data().content_tracks);
        // Select the unrounded implementation once so each write can publish its edges directly.
        let (placed, tracks) = if self.layout_data().pixel_scale.is_none() {
            let mut target = NodeOutput::<_, _, true> { tree: self, snapper: None::<Snapper>, fresh_placement, tracks };
            let placed = placement_entry::root::<_, _, RustFloat, RustVec, 4, PARTIAL>(&mut target);
            (placed, target.tracks)
        } else {
            let mut target = NodeOutput::<_, _, false> { tree: self, snapper: None::<Snapper>, fresh_placement, tracks };
            let placed = placement_entry::root::<_, _, RustFloat, RustVec, 4, PARTIAL>(&mut target);
            (placed, target.tracks)
        };
        self.layout_data().content_tracks = tracks;
        placed
    }

    fn place_free_node(&mut self, node: Self::NodeId, parent_rect: XyRect) -> Result<(), FreePlacementError> {
        let tracks = core::mem::take(&mut self.layout_data().content_tracks);
        let mut target = NodeOutput::<_, _, false> { tree: self, snapper: None::<Snapper>, fresh_placement: false, tracks };
        let placed = placement_entry::free::<_, _, RustFloat, RustVec, 4>(&mut target, node, [parent_rect.x, parent_rect.y]);
        let tracks = target.tracks;
        self.layout_data().content_tracks = tracks;
        placed
    }

}

impl<T: Kernel + ?Sized> Place for T {}

impl<T: Place + ?Sized> crate::full_layout::Access for T {
    #[inline(always)]
    fn place_full(&mut self) -> placement_entry::RootPlacement<T::NodeId> { self.place_nodes_with::<false>(true) }
}

#[inline]
fn grid_start_rect(origin: Xy<Num>, step: Xy<Num>, cell: Xy<Num>, size: Xy<Num>) -> XyRect {
    // Entering the cell's inner range adds its zero padding before sizing.
    #[cfg(target_arch = "x86_64")]
    {
        use core::arch::x86_64::*;
        /// Both axes in one register: `[left, right, top, bottom]`.
        #[inline]
        #[target_feature(enable = "sse2")]
        fn packed(origin: Xy<Num>, step: Xy<Num>, cell: Xy<Num>, size: Xy<Num>) -> [Num; 4] {
            let pack = |value: Xy<Num>| _mm_setr_ps(value.x, value.y, 0.0, 0.0);
            let offset = _mm_mul_ps(pack(cell), pack(step));
            let start = _mm_add_ps(_mm_add_ps(pack(origin), offset), _mm_setzero_ps());
            let end = _mm_add_ps(start, pack(size));
            let edges = _mm_unpacklo_ps(start, end);
            [
                _mm_cvtss_f32(edges),
                _mm_cvtss_f32(_mm_shuffle_ps::<0b01_01_01_01>(edges, edges)),
                _mm_cvtss_f32(_mm_shuffle_ps::<0b10_10_10_10>(edges, edges)),
                _mm_cvtss_f32(_mm_shuffle_ps::<0b11_11_11_11>(edges, edges)),
            ]
        }
        // SAFETY: SSE2 is part of the x86-64 baseline.
        let [left, right, top, bottom] = unsafe { packed(origin, step, cell, size) };
        Xy::new([left, right], [top, bottom])
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        Xy::new(
            geometry::grid_start_edges(origin.x, step.x, cell.x, size.x),
            geometry::grid_start_edges(origin.y, step.y, cell.y, size.y),
        )
    }
}

#[cfg(test)]
#[inline]
fn snap_rect(rect: XyRect, snapper: &Snapper) -> XyRect {
    let [left, right, top, bottom] = snapper.snap([rect.x[0], rect.x[1], rect.y[0], rect.y[1]]);
    Xy::new([left, right], [top, bottom])
}

#[path = "pixel_grid.rs"]
mod pixel_grid;
pub(crate) use pixel_grid::Snapper;


#[cfg(test)]
#[path = "placement_depth_tests.rs"]
mod placement_depth_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_start_rect_preserves_scalar_coordinates() {
        #[inline(never)]
        fn reference(origin: Num, step: Num, cell: Num, size: Num) -> [Num; 2] {
            geometry::grid_start_edges(origin, step, cell, size)
        }

        let coordinates = [
            0.0, -0.0, Num::from_bits(1), -Num::from_bits(1), 0.25, -8.75,
            16_777_216.0, Num::MAX, Num::MIN, Num::INFINITY, Num::NEG_INFINITY, Num::NAN,
        ];
        for origin in coordinates {
            for step in coordinates {
                for size in coordinates {
                    let actual = grid_start_rect(Xy::new(origin, step), Xy::new(step, origin),
                        Xy::new(-0.0, 3.0), Xy::new(size, -size));
                    let expected = Xy::new(reference(origin, step, -0.0, size),
                        reference(step, origin, 3.0, -size));
                    for (actual, expected) in actual.x.into_iter().chain(actual.y)
                        .zip(expected.x.into_iter().chain(expected.y))
                    {
                        if expected.is_nan() { assert!(actual.is_nan()); }
                        else { assert_eq!(actual.to_bits(), expected.to_bits()); }
                    }
                }
            }
        }
    }
    use rand::{Rng, SeedableRng};

    #[test]
    fn evenly_spaced_lines_use_the_full_gap_count() {
        // The integer denominator is exact before conversion to Num, including
        // counts that would round down if converted before adding the extra gap.
        for count in [16_777_217, u32::MAX - 1, u32::MAX] {
            let expected = 4_294_967_296.0 / (u64::from(count) + 1) as Num;
            let (start, gap) = geometry::line_start_and_gap::<RustFloat>(
                Arrange::SpaceEvenly, [0.0, 4_294_967_296.0], 0.0, count, 0.0,
            );
            assert_eq!((start, gap), (expected, expected));
        }
    }

    #[test]
    fn resuming_a_stack_preserves_cursor_rounding() {
        // The first rectangle's end rounds down to its start. Its size and trailing
        // gap still advance the cursor together by one representable coordinate.
        let start = (1_u32 << 24) as Num;
        let range = [start, start + 8.0];
        let mut cursor = start;
        let first = stack_line::place(&mut cursor, false, range, 1.0, [0.0; 2], 1.0);
        assert_eq!(first, [start; 2]);
        assert_eq!(cursor, start + 2.0);
        assert_eq!(stack_line::after_item(first[0], 1.0, 0.0, 1.0), cursor);
    }

    #[test]
    fn packed_snapping_matches_scalar_rounding() {
        let check = |edges: [Num; 4], scale: Num| {
            let snapped = snap_rect(Xy::new([edges[0], edges[1]], [edges[2], edges[3]]), &Snapper::new(scale));
            let actual = [snapped.x[0], snapped.x[1], snapped.y[0], snapped.y[1]];
            for (edge, actual) in edges.into_iter().zip(actual) {
                let expected = ((f64::from(edge) * f64::from(scale)).round() / f64::from(scale)) as Num;
                if expected.is_nan() {
                    assert!(actual.is_nan());
                } else {
                    assert_eq!(actual.to_bits(), expected.to_bits(), "edge={edge}, scale={scale}");
                }
            }
        };

        for scale in [0.125, 0.75, 1.0, 1.5, 2.0, Num::MIN_POSITIVE, Num::MAX] {
            for half_pixel in [0.5, 1.5, 2.5, 127.5, 4095.5, 8_388_607.5] {
                let edge = (half_pixel / f64::from(scale)) as Num;
                check([edge.next_down(), edge, edge.next_up(), -edge], scale);
            }
            check([-0.0, Num::from_bits(1), Num::INFINITY, Num::NEG_INFINITY], scale);
            check([Num::MAX, -Num::MAX, (1_u64 << 47) as Num, Num::NAN], scale);
        }

        let mut rng = rand::rngs::StdRng::seed_from_u64(0x52_47);
        for _ in 0..10_000 {
            let scale = Num::from_bits(rng.random_range(1..=Num::MAX.to_bits()));
            check(core::array::from_fn(|_| Num::from_bits(rng.random())), scale);
        }
    }
}
