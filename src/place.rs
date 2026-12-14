#[allow(unused_imports)]
use crate::units::Lu;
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
    /// Whether the pass lays out without a pixel scale. `UNSNAPPED` says so
    /// at compile time; `compact` builds keep one copy of the placement and
    /// read this instead.
    unsnapped: bool,
    /// `LayoutData::content_tracks`, held for the placement pass.
    tracks: alloc::vec::Vec<(T::NodeId, bool, crate::grid_sizing::SizedTracks)>,
}

impl<T: ?Sized + Kernel, S: Borrow<Snapper>, const UNSNAPPED: bool> NodeOutput<'_, T, S, UNSNAPPED> {
    #[inline(always)]
    fn unsnapped(&self) -> bool { if cfg!(feature = "compact") { self.unsnapped } else { UNSNAPPED } }

    #[inline(always)]
    fn snapper(&self) -> Option<&Snapper> { if self.unsnapped() { None } else { self.snapper.as_ref().map(Borrow::borrow) } }

    /// Whether the node has no relative offset (`LayoutParams::offset`).
    #[inline(always)]
    fn unmoved(&self, id: T::NodeId) -> bool {
        let offset = self.tree.node_layout_params(id).item.offset;
        offset.x == Lu::ZERO && offset.y == Lu::ZERO
    }

    /// The slot a reframed node takes in its parent: its size swapped when
    /// turned (`LayoutParams::turned`), its footprint under a layout
    /// transform (`geometry::footprint`); `None` for any other node, whose
    /// slot is its box.
    #[inline(always)]
    fn slot_of(&self, id: T::NodeId) -> Option<[Lu; 2]> {
        let params = self.tree.node_layout_params(id);
        if !params.reframed() { return None; }
        let [w, h] = crate::placement_adapter::size(self.tree, id);
        Some(match params.node.transform {
            Some(transform) => [false, true].map(|vertical| <RustFloat as crate::geometry::ShapeFloat>::footprint(params.node.outline, transform.linear, [w, h], vertical)),
            None => [h, w],
        })
    }

    /// A reframed node is laid out as its own box centred in its slot: the
    /// insets from the slot to that box on each axis, `[start, end]`, the
    /// start `(slot − own) / 2` and the end the rest, so the box keeps its
    /// size exactly (negative where its box reaches past the slot).
    #[inline(always)]
    fn turn_insets(&self, id: T::NodeId) -> Option<[[Lu; 2]; 2]> {
        let slot = self.slot_of(id)?;
        let own = crate::placement_adapter::size(self.tree, id);
        Some([0, 1].map(|axis| {
            let spare = slot[axis] - own[axis];
            let start = spare * Lu::HALF;
            [start, spare - start]
        }))
    }
}

/// What the stack placement reads of a child: the size its parent arranges
/// (swapped for a turned child) and whether it still needs writing.
#[derive(Clone, Copy)]
pub(crate) struct StackView {
    size: [Lu; 2],
    dirty: bool,
}

impl placement_modes::StackDataModel for StackView {}

impl placement_modes::StackData for StackView {
    #[inline(always)]
    fn stack_size(&self) -> [Lu; 2] { self.size }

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
    fn subtract_edges(left: Lu, right: Lu) -> Lu { left - right }

    #[inline(always)]
    fn add_edges(left: Lu, right: Lu) -> Lu { left + right }

    #[inline(always)]
    fn offset(&self, node: T::NodeId) -> [Lu; 2] {
        let offset = self.tree.node_layout_params(node).item.offset;
        [offset.x, offset.y]
    }

    #[inline(always)]
    fn write(&mut self, node: T::NodeId, absolute: placement_node::Edges, local: placement_node::Edges) {
        // A turned node shows its own box, centred in its slot.
        let (absolute, local) = match self.turn_insets(node) {
            Some([[x0, x1], [y0, y1]]) => {
                let inset = |[[l, r], [t, b]]: placement_node::Edges| [[l + x0, r - x1], [t + y0, b - y1]];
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
    fn disabled(&self, id: T::NodeId) -> bool { self.tree.node_layout_params(id).node.disabled }

    #[inline(always)]
    fn size(&self, id: T::NodeId) -> [Lu; 2] {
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
    fn margins(&self, id: T::NodeId, x: bool) -> [Lu; 2] {
        margins(self.tree.node_layout_params(id), if x { X } else { Y })
    }

    #[inline(always)]
    fn declaration(&self, id: T::NodeId, x: bool, kind: Kind) -> Option<Size> {
        // As its parent sees it (`sizing_child::declaration`): a transformed
        // child declares only its content; a turned one on its own axis.
        if self.tree.node_layout_params(id).node.transform.is_some() {
            return matches!(kind, Kind::Regular).then_some(Size::FitContent);
        }
        let axis = if x { X } else { Y };
        self.tree.read_size(id, self.tree.child_axis(id, axis), kind)
    }

    #[inline(always)]
    fn window_size(&mut self, x: bool) -> Lu {
        crate::placement_adapter::window_axis(&self.tree.layout_data().window_size, x)
    }
}

impl placement_modes::StackDataModel for NodeLayoutData {}

impl placement_modes::StackData for NodeLayoutData {
    #[inline(always)]
    fn stack_size(&self) -> [Lu; 2] {
        let size = self.size();
        [size.x, size.y]
    }

    #[inline(always)]
    fn dirty(&self) -> bool {
        self.placement != PlacementWork::Clean
    }
}

impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool> placement_batch::OutputModel<T::NodeId, [Lu; 4]> for NodeOutput<'_, T, S, UNSNAPPED> {}

impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool> placement_batch::BatchTarget<T::NodeId, [Lu; 4]> for NodeOutput<'_, T, S, UNSNAPPED> {
    #[inline]
    fn snap(&mut self, edges: &mut [[Lu; 4]]) {
        if let Some(snapper) = self.snapper() { snapper.snap_many(edges); }
    }

    #[inline]
    fn write(&mut self, node: T::NodeId, [left, right, top, bottom]: [Lu; 4], dirty: bool, origin: [Lu; 2]) {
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
        let in_flow = |id: T::NodeId| { let p = self.tree.node_layout_params(id); !p.node.disabled && !p.item.free_placement };
        let Some(parent) = self.tree.parent(id) else { return true };
        let mut first = self.tree.first_child(parent);
        while let Some(at) = first { if in_flow(at) { break; } first = self.tree.next_sibling(at); }
        if first == Some(id) { return true; }
        let mut next = self.tree.next_sibling(id);
        while let Some(at) = next { if in_flow(at) { return false; } next = self.tree.next_sibling(at); }
        true
    }

    #[inline(always)]
    fn contour_start(previous: crate::geometry::Outline, previous_rect: placement_node::Edges, outline: crate::geometry::Outline, rect: placement_node::Edges, x: bool, earlier: Option<Lu>) -> Lu {
        crate::geometry::contour_start_after(previous, previous_rect, outline, rect, x, earlier)
    }

    #[inline(always)]
    fn furthest_end(earlier: Option<Lu>, rect: placement_node::Edges, x: bool) -> Option<Lu> {
        crate::geometry::furthest_end(earlier, rect, x)
    }

    #[inline(always)]
    fn stack_align(params: &LayoutParams) -> placement_modes::StackStyle {
        crate::placement_adapter::stack_style::<RustFloat>(params)
    }

    #[inline(always)]
    fn snapping(&self) -> bool { !self.unsnapped() && self.snapper.is_some() }

    #[inline(always)]
    fn full_unsnapped(&self) -> bool { self.unsnapped() }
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
        self.tree.node_layout_params(id).layout.arrangement.last_line()
    }

    #[inline(always)]
    fn wrap_line_height(&self, id: T::NodeId) -> Lu {
        Lu::from_bits(self.tree.node_layout_data(id).parent_flow[1])
    }

    #[inline(always)]
    fn same_cursor(&self, next: Option<T::NodeId>, id: T::NodeId) -> bool { next == Some(id) }

    #[inline(always)]
    fn wrap_in_flow(&self, id: T::NodeId) -> bool {
        let params = self.tree.node_layout_params(id);
        !params.node.disabled && !params.item.free_placement
    }

    #[inline(always)]
    fn wrap_marked(&self, id: T::NodeId) -> bool { self.tree.node_layout_data(id).flags.starts_wrap_line() }

    #[inline(always)]
    fn wrap_slot(&self, id: T::NodeId, x: bool, kind: Kind) -> Lu {
        // On the child's own axis (`Solve::child_axis`), or its footprint.
        let axis = if x { X } else { Y };
        if self.tree.node_layout_params(id).node.transform.is_some() && matches!(kind, Kind::Regular | Kind::Final) {
            return self.tree.seen_final(id, axis);
        }
        self.tree.get_solved_value(id, self.tree.child_axis(id, axis), kind)
    }

}


impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool> placement_modes::GridTarget<T::NodeId> for NodeOutput<'_, T, S, UNSNAPPED> {
    #[inline(always)]
    fn grid_lines(&self, id: T::NodeId) -> [Lu; 2] {
        crate::placement_adapter::grid_lines(self.tree, id)
    }

    #[inline(always)]
    fn grid_cell(&self, id: T::NodeId) -> [Lu; 2] {
        crate::placement_adapter::grid_cell(self.tree, id)
    }

    #[inline(always)]
    fn grid_style(&self, id: T::NodeId) -> placement_modes::GridStyle {
        crate::placement_adapter::grid_style::<RustFloat>(self.tree.node_layout_params(id))
    }

    fn grid_rows(&self, grid: T::NodeId) -> Option<crate::declarations::GridTracks> {
        self.tree.node_layout_params(grid).layout.grid_rows
    }

    fn track_edges(&self, grid: T::NodeId, vertical: bool, start: Lu, span: u16) -> Option<(Lu, Lu)> {
        let params = self.tree.node_layout_params(grid);
        if !crate::grid_content::sized_axis_of::<RustFloat>(params, vertical) { return None; }
        let (_, _, tracks) = self.tracks.iter().find(|(node, axis, _)| *node == grid && *axis == vertical)?;
        let start = if start.is_finite() && start >= Lu::ZERO { start.whole() as usize } else { 0 };
        Some(tracks.edges(start, span as usize))
    }

    fn subgrid_rows(&self, grid: T::NodeId) -> Option<(crate::declarations::GridTracks, Lu)> {
        let params = self.tree.node_layout_params(grid);
        if !params.layout.subgrid_rows { return None; }
        // The parent's rows as it sized them from its items, where it does.
        if let Some(window) = crate::solve::resolved_subgrid_window(self.tree, grid, true, |node, vertical| self.tracks.iter().find(|(g, v, _)| *g == node && *v == vertical).map(|entry| &entry.2)) { return Some(window); }
        let parent = self.tree.parent(grid).map(|parent| *self.tree.node_layout_params(parent));
        let cell = crate::placement_adapter::grid_cell(self.tree, grid);
        // The assigned row across the parent's main axis.
        let row = match parent.map(|outer| outer.layout.arrangement) {
            Some(crate::ChildrenLayout::Grid { main_axis, .. }) => cell[1 - main_axis.index()],
            _ => Lu::ZERO,
        };
        let row = if row.is_finite() && row >= Lu::ZERO { row.whole() as u32 } else { 0 };
        let (tracks, gap) = crate::sizing_finish::subgrid_rows_of(params, parent.as_ref(), row);
        Some((tracks, (gap)))
    }

    fn subgrid_template(&self, grid: T::NodeId) -> (crate::declarations::GridTracks, Lu) {
        if let Some(window) = crate::solve::resolved_subgrid_window(self.tree, grid, false, |node, vertical| self.tracks.iter().find(|(g, v, _)| *g == node && *v == vertical).map(|entry| &entry.2)) { return window; }
        let parent = self.tree.parent(grid).map(|parent| *self.tree.node_layout_params(parent));
        let params = self.tree.node_layout_params(grid);
        // Its column along the parent's main axis: its lane in a parent
        // that chains its items, as sizing read it.
        let column = crate::solve::Solve::item_column(self.tree, grid);
        let (tracks, gap) = crate::sizing_finish::subgrid_of(params, parent.as_ref(), column);
        (tracks, (gap))
    }

    #[inline(always)]
    fn per_cell(&self, parent: T::NodeId) -> bool { self.tree.node_layout_params(parent).per_cell_grid() }

    fn extend_cell(&self, parent: T::NodeId, cell: [Lu; 2], span: [u16; 2], lines: [Lu; 2], edges: placement_node::Edges) -> placement_node::Edges {
        let size = crate::placement_adapter::size(self.tree, parent);
        let reach = crate::geometry::grid_cell_extensions(self.tree.node_layout_params(parent), size, cell, span, lines);
        [0, 1].map(|a| [edges[a][0] - reach[a][0], edges[a][1] + reach[a][1]])
    }

    #[inline(always)]
    fn grid_start([x, y]: [Lu; 2], [dx, dy]: [Lu; 2], [cx, cy]: [Lu; 2], [w, h]: [Lu; 2]) -> placement_node::Edges {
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
                // Both leaves publish their placed boxes: neither is moved.
                && self.tree.first_child(id).is_some_and(|first| self.unmoved(first)
                    && self.tree.next_sibling(first).is_some_and(|second| self.unmoved(second)))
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
            let [start, end] = prepared.take_span()?;
            // A moved leaf publishes more than its packed box.
            for index in start..end {
                let leaf = self.tree.layout_data().packed_stack_leaves.rows[index].id;
                if !self.unmoved(leaf) { return None; }
            }
            Some([start, end])
        }
    }

    #[inline(always)]
    fn take_uniform_leaves(&mut self, id: T::NodeId) -> Option<([Lu; 2], Vec<T::NodeId>)> {
        if self.fresh_placement && self.unsnapped()
            && self.tree.node_layout_data(id).prepared_placement & NodeLayoutData::PREPARED_UNIFORM_LEAVES != 0
        {
            let mut moved = false;
            for index in 0..self.tree.layout_data().packed_stack_leaves.uniform_ids.len() {
                let leaf = self.tree.layout_data().packed_stack_leaves.uniform_ids[index];
                moved |= !self.unmoved(leaf);
            }
            let workspace = &mut self.tree.layout_data().packed_stack_leaves;
            if let Some((parent, size)) = workspace.uniform_run {
                if parent == id && moved {
                    workspace.uniform_run = None;
                    return None;
                }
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
        let mut style = crate::placement_adapter::parent_style::<RustFloat>(self.tree.node_layout_params(id));
        // Its children sit in its content region: inset by its outline when
        // it keeps them off its corners (`geometry::insets`).
        let params = self.tree.node_layout_params(id);
        if params.layout.containment.avoids_corners() {
            // Its outline's insets, each axis with its declared bound across,
            // as sizing reads them (`geometry::box_insets`); one by one, its
            // middle items' cross insets (`geometry::middle_insets`).
            let size = crate::placement_adapter::size(self.tree, id);
            style.padding = crate::geometry::box_insets(params, size);
            // Not when a sibling can be pulled out of the band (`sizing_finish::pulled`).
            let pulled = match params.layout.arrangement {
                ChildrenLayout::Sequence { axis, .. } => {
                    let mut next = self.tree.first_child(id);
                    let mut pulls = false;
                    while let Some(child) = next {
                        let p = self.tree.node_layout_params(child);
                        pulls |= !p.node.disabled && !p.item.free_placement && p.item.margin[axis].iter().any(|m| m.pulls());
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
        if let Some([[x0, x1], [y0, y1]]) = self.turn_insets(id) {
            style.padding = [[style.padding[0][0] + x0, style.padding[0][1] + x1], [style.padding[1][0] + y0, style.padding[1][1] + y1]];
        }
        style
    }

    #[inline(always)]
    fn free_placement(&self, id: T::NodeId) -> bool { self.tree.node_layout_params(id).item.free_placement }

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
    fn pixel_scale(&mut self) -> Option<crate::units::Factor> { if self.unsnapped() { None } else { self.tree.layout_data().pixel_scale } }
}

impl<T: Kernel + ?Sized, const UNSNAPPED: bool> placement_entry::RootPlacementTarget<T::NodeId> for NodeOutput<'_, T, Snapper, UNSNAPPED> {
    #[inline(always)]
    fn prepare_rounding(&mut self, scale: Option<crate::units::Factor>) { if !self.unsnapped() { self.snapper = scale.map(Snapper::new); } }
}

impl<T: Kernel + ?Sized, S: Borrow<Snapper>, const UNSNAPPED: bool> placement_entry::FreeTarget<T::NodeId> for NodeOutput<'_, T, S, UNSNAPPED> {
    #[inline(always)]
    fn mark_repositioned(&mut self, node: T::NodeId) {
        self.tree.node_layout_data_mut(node).mark_placement_changed();
    }
}

impl placement_modes::StackMath for RustFloat {
    #[inline(always)]
    fn negate(value: Lu) -> Lu { -value }

    #[inline(always)]
    fn with_margin(x: Lu, margin: Lu) -> Lu { stack_line::with_margin(x, margin) }

    #[inline(always)]
    fn place(cursor: &mut Lu, flipped: bool, range: [Lu; 2], size: Lu, margin: [Lu; 2], gap: Lu) -> [Lu; 2] {
        stack_line::place(cursor, flipped, range, size, margin, gap)
    }

    #[inline(always)]
    fn place_start(cursor: &mut Lu, cross_start: Lu, x: bool, size: [Lu; 2], gap: Lu) -> placement_node::Edges {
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
            disabled: params.node.disabled,
            free: params.item.free_placement,
            free_children: matches!(params.layout.arrangement, ChildrenLayout::Free),
            wrap_cross_axis: match params.layout.arrangement {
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
        let unsnapped = self.layout_data().pixel_scale.is_none();
        let (placed, tracks) = if unsnapped && !cfg!(feature = "compact") {
            let mut target = NodeOutput::<_, _, true> { tree: self, snapper: None::<Snapper>, unsnapped, fresh_placement, tracks };
            let placed = placement_entry::root::<_, _, RustFloat, RustVec, 4, PARTIAL>(&mut target);
            (placed, target.tracks)
        } else {
            let mut target = NodeOutput::<_, _, false> { tree: self, snapper: None::<Snapper>, unsnapped, fresh_placement, tracks };
            let placed = placement_entry::root::<_, _, RustFloat, RustVec, 4, PARTIAL>(&mut target);
            (placed, target.tracks)
        };
        self.layout_data().content_tracks = tracks;
        placed
    }

    fn place_free_node(&mut self, node: Self::NodeId, parent_rect: XyRect) -> Result<(), FreePlacementError> {
        let tracks = core::mem::take(&mut self.layout_data().content_tracks);
        let mut target = NodeOutput::<_, _, false> { tree: self, snapper: None::<Snapper>, unsnapped: false, fresh_placement: false, tracks };
        let placed = placement_entry::free::<_, _, RustFloat, RustVec, 4>(&mut target, node, [(parent_rect.x), (parent_rect.y)]);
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
fn grid_start_rect(origin: Xy<Lu>, step: Xy<Lu>, cell: Xy<Lu>, size: Xy<Lu>) -> Xy<[Lu; 2]> {
    // Entering the cell's inner range adds its zero padding before sizing.
    let edges = |origin: Lu, step: Lu, cell: Lu, size: Lu| { let start = origin + cell * step; [start, start + size] };
    Xy::new(edges(origin.x, step.x, cell.x, size.x), edges(origin.y, step.y, cell.y, size.y))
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

    use rand::{Rng, SeedableRng};

    #[test]
    fn evenly_spaced_lines_use_the_full_gap_count() {
        // The gap count is exact, including counts past `u32` once the
        // extra gap is added.
        for count in [16_777_217, u32::MAX - 1, u32::MAX] {
            let free = Lu::count_wide(1 << 32);
            let expected = free / Lu::count_wide(u64::from(count) as u128 + 1);
            let (start, gap) = geometry::line_start_and_gap::<RustFloat>(
                Arrange::SpaceEvenly, [Lu::ZERO, free], Lu::ZERO, count, Lu::ZERO,
            );
            assert_eq!((start, gap), (expected, expected));
        }
    }

    #[test]
    fn snapping_moves_each_edge_to_a_nearest_device_pixel() {
        let mut rng = rand::rngs::StdRng::seed_from_u64(0x52_47);
        for _ in 0..10_000 {
            let scale = crate::units::Factor::from_units(rng.random_range(crate::units::Factor::PER_ONE / 8..=crate::units::Factor::PER_ONE * 4));
            let edges: [Lu; 4] = core::array::from_fn(|_| Lu::from_units(rng.random_range(-(1i64 << 40)..(1i64 << 40))));
            let snapped = snap_rect(Xy::new([edges[0], edges[1]], [edges[2], edges[3]]), &Snapper::new(scale));
            // A device pixel in units: `PER_PX` over the scale.
            let device = i128::from(Lu::PER_PX) * i128::from(crate::units::Factor::PER_ONE) / i128::from(scale.units());
            for (edge, actual) in edges.into_iter().zip([snapped.x[0], snapped.x[1], snapped.y[0], snapped.y[1]]) {
                let moved = (i128::from(actual.units()) - i128::from(edge.units())).abs();
                assert!(2 * moved <= device + 2, "edge={edge}, scale={scale}, snapped={actual}");
            }
        }
        let infinite = snap_rect(Xy::new([Lu::NEG_INFINITY, Lu::INFINITY], [Lu::ZERO, Lu::INFINITY]), &Snapper::new(crate::units::Factor::whole(2)));
        assert_eq!(infinite, Xy::new([Lu::NEG_INFINITY, Lu::INFINITY], [Lu::ZERO, Lu::INFINITY]));
    }
}
