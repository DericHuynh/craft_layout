//! Borrowed views of a tree's nodes, checked once.
//!
//! [`LayoutTree::view`] checks a [`NodeId`] (its tree, its slot and its
//! incarnation) and returns a [`NodeView`]. While the view exists the tree
//! is borrowed, so no edit can remove or replace the node: reading the
//! view's parameters, context, rectangle and links needs no further checks,
//! and the views of its parent, children and siblings follow the node's
//! links directly. A walk over a tree resolves its starting handle once.

#[allow(unused_imports)]
use crate::Lu;
use super::structural_guard::{incarnation, rectangle_available};
use super::{LayoutNode, LayoutTree, NodeKey};
use crate::{LayoutParams, NodeId, TreeError, XyRect};

/// A node of a borrowed [`LayoutTree`], checked when the view was made.
pub struct NodeView<'a, T> {
    tree: &'a LayoutTree<T>,
    key: NodeKey,
    record: &'a LayoutNode,
}

impl<T> Clone for NodeView<'_, T> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for NodeView<'_, T> {}

impl<T> PartialEq for NodeView<'_, T> {
    /// The same node of the same tree.
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        core::ptr::eq(self.tree, other.tree) && self.key == other.key
    }
}

impl<T> Eq for NodeView<'_, T> {}

impl<T> core::fmt::Debug for NodeView<'_, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "NodeView({:?})", self.key)
    }
}

impl<T> LayoutTree<T> {
    /// A view of `node`, or the error a lookup through `node` would report.
    #[inline]
    pub fn view(&self, node: &NodeId) -> Result<NodeView<'_, T>, TreeError> {
        let record = self.resolve_node(node)?;
        Ok(NodeView { tree: self, key: node.key(), record })
    }

    #[inline]
    fn view_of(&self, key: Option<NodeKey>) -> Option<NodeView<'_, T>> {
        let key = key?;
        let record = self.nodes.get(key)?;
        Some(NodeView { tree: self, key, record })
    }
}

impl<'a, T> NodeView<'a, T> {
    /// The node's handle.
    #[inline]
    pub fn id(&self) -> NodeId {
        NodeId::new(&self.tree.owner, self.key, incarnation(self.record.identity))
    }

    /// The node's layout parameters.
    #[inline]
    pub fn params(&self) -> &'a LayoutParams {
        self.tree.params_table.get(self.record.params)
    }

    /// The node's context, if it has one.
    #[inline]
    pub fn context(&self) -> Option<&'a T> {
        let key = self.record.context?;
        self.tree.contexts.as_ref()?.get(key)
    }

    /// The last published rectangle in logical pixels, as
    /// [`LayoutTree::layout`] reports it.
    #[inline]
    pub fn layout(&self) -> Result<XyRect, TreeError> {
        if rectangle_available(self.record.identity, self.record.disabled()) {
            Ok(self.tree.rects.get(self.key.word() as usize).copied().unwrap_or_default())
        } else {
            Err(TreeError::LayoutUnavailable)
        }
    }

    /// The node's parent; `None` for the root.
    #[inline]
    pub fn parent(&self) -> Option<NodeView<'a, T>> {
        self.tree.view_of(self.record.parent)
    }

    /// The node's first child.
    #[inline]
    pub fn first_child(&self) -> Option<NodeView<'a, T>> {
        self.tree.view_of(self.record.first_child)
    }

    /// The node's last child.
    #[inline]
    pub fn last_child(&self) -> Option<NodeView<'a, T>> {
        self.tree.view_of(self.tree.last_of(self.key))
    }

    /// The sibling after the node.
    #[inline]
    pub fn next_sibling(&self) -> Option<NodeView<'a, T>> {
        self.tree.view_of(self.record.next_sibling)
    }

    /// The sibling before the node.
    #[inline]
    pub fn prev_sibling(&self) -> Option<NodeView<'a, T>> {
        self.tree.view_of(self.tree.previous_of(self.key))
    }

    /// Where a grid's tracks are after the last solve: each column's and
    /// each row's `[start, end]`, in the same coordinates as `layout`
    /// (`columns` along X, `rows` along Y). `None` for a node that is not a
    /// grid or before a solve. Gap rules and overlays line up with it.
    pub fn grid_geometry(&self) -> Option<crate::GridGeometry> {
        solved::grid_geometry(&Tree(self.tree), self.key)
    }

    /// The cell a grid's child was placed in, `[column, row]` along its
    /// grid's main and cross axes. `None` outside a grid or before a solve.
    pub fn grid_cell(&self) -> Option<[u32; 2]> {
        solved::grid_cell(&Tree(self.tree), self.key)
    }

    /// What the solved layout says about the node (`LayoutFacts`): whether
    /// its in-flow children overflow its padded box, and, in a wrap
    /// container, its line.
    pub fn facts(&self) -> Result<crate::LayoutFacts, TreeError> {
        self.layout()?;
        solved::facts(&Tree(self.tree), self.key).ok_or(TreeError::LayoutUnavailable)
    }

    /// The children's clearance the solver keeps for the node, if it avoids
    /// its corners, as of the last solve (`LayoutParams`' `layout.clearance`);
    /// zero for any other node.
    pub fn clearance(&self) -> crate::Xy<[crate::units::Lu; 2]> {
        use crate::units::Lu;
        super::external::kept_clearance(&self.tree.layout_data, self.key).unwrap_or(crate::Xy { x: [Lu::ZERO; 2], y: [Lu::ZERO; 2] })
    }

    /// The node's children, in order.
    #[inline]
    pub fn children(&self) -> impl Iterator<Item = NodeView<'a, T>> + use<'a, T> {
        let bound = self.tree.nodes.len();
        core::iter::successors(self.first_child(), |child| child.next_sibling()).take(bound)
    }
}

#[cfg(test)]
mod tests {
    use crate::Lu;
    use crate::{LayoutParams, LayoutTree, NodeId, Size, TreeError, Xy};
    use crate::BoxRules;
    use alloc::vec::Vec;

    #[test]
    fn views_agree_with_handle_lookups() {
        let mut tree: LayoutTree<u32> = LayoutTree::new();
        let root = tree.root();
        let params = LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(10)), Size::Pixels(Lu::px(20))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT };
        let a = tree.add_node_with_context(&root, params, 1).unwrap();
        let b = tree.add_node(&root, params).unwrap();
        let c = tree.add_node_with_context(&a, params, 3).unwrap();
        tree.solve_layout(Xy::new(Lu::px(100), Lu::px(100))).unwrap();

        for id in [root, NodeId::from(a), NodeId::from(b), NodeId::from(c)] {
            let view = tree.view(&id).unwrap();
            assert_eq!(view.id(), id);
            assert_eq!(view.context(), tree.context(&id).unwrap());
            assert_eq!(view.layout(), tree.layout(&id));
            assert_eq!(view.params(), tree.params(&id).unwrap());
            assert_eq!(view.parent().map(|p| p.id()), tree.parent(&id).unwrap());
            let children: Vec<NodeId> = view.children().map(|child| child.id()).collect();
            let expected: Vec<NodeId> = tree.children(&id).unwrap().map(NodeId::from).collect();
            assert_eq!(children, expected);
            assert_eq!(view.first_child().map(|v| v.id()), tree.first_child(&id).unwrap().map(NodeId::from));
            assert_eq!(view.next_sibling().map(|v| v.id()), tree.next_sibling(&id).unwrap().map(NodeId::from));
        }
        assert_eq!(tree.view(&NodeId::from(a)).unwrap(), tree.view(&NodeId::from(a)).unwrap());
        assert_ne!(tree.view(&NodeId::from(a)).unwrap(), tree.view(&NodeId::from(b)).unwrap());

        let stale = NodeId::from(c);
        tree.remove(&c).unwrap();
        assert_eq!(tree.view(&stale).err(), Some(TreeError::StaleNode));
    }
}

#[cfg(test)]
mod link_tests {
    use crate::Lu;
    use crate::{Destination, LayoutParams, LayoutTree, NodeId};
    use alloc::vec::Vec;

    /// Previous siblings and last children decode from the first-child
    /// encoding exactly as the child lists say, through adds, moves and
    /// removals.
    #[test]
    fn previous_and_last_match_the_child_lists() {
        let mut tree: LayoutTree = LayoutTree::new();
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut nodes: Vec<NodeId> = alloc::vec![tree.root()];
        let mut peak = 0;
        for _ in 0..3000 {
            let pick = |nodes: &Vec<NodeId>, r: u64| nodes[(r as usize) % nodes.len()];
            match next() % 10 {
                0..=5 => {
                    let parent = pick(&nodes, next());
                    if let Ok(child) = tree.add_node(&parent, LayoutParams::DEFAULT) {
                        nodes.push(child.into());
                    }
                }
                6..=8 => {
                    let node = pick(&nodes, next());
                    let target = pick(&nodes, next());
                    if let Some(child) = tree.children(&tree.parent(&node).ok().flatten().unwrap_or(tree.root())).ok()
                        .and_then(|mut children| children.find(|c| NodeId::from(*c) == node))
                    {
                        if next() % 2 == 0 {
                            let _ = tree.move_node(&child, Destination::LastChildOf(&target));
                        } else if let Some(before) = tree.children(&target).ok().and_then(|mut c| c.next()) {
                            let _ = tree.move_node(&child, Destination::Before(&before));
                        }
                    }
                }
                _ => {
                    let node = pick(&nodes, next());
                    if let Ok(Some(parent)) = tree.parent(&node)
                        && let Some(child) = tree.children(&parent).ok().and_then(|mut c| c.find(|c| NodeId::from(*c) == node))
                    {
                        tree.remove(&child).unwrap();
                    }
                }
            }
            nodes.retain(|node| tree.params(node).is_ok());
            if next() % 7 == 0 {
                let _ = tree.solve_layout(crate::Xy::new(Lu::px(100), Lu::px(100)));
            }
            for node in &nodes {
                let children: Vec<NodeId> = tree.children(node).unwrap().map(NodeId::from).collect();
                assert_eq!(tree.last_child(node).unwrap().map(NodeId::from), children.last().copied());
                assert_eq!(tree.first_child(node).unwrap().map(NodeId::from), children.first().copied());
                for (i, child) in children.iter().enumerate() {
                    let previous = tree.prev_sibling(child).unwrap().map(NodeId::from);
                    assert_eq!(previous, i.checked_sub(1).map(|i| children[i]));
                    assert_eq!(tree.parent(child).unwrap(), Some(*node));
                }
            }
            peak = peak.max(nodes.len());
        }
        assert!(peak > 100, "the tree stayed small: {peak}");
    }
}

/// A [`LayoutTree`] as the solved-layout queries read it.
struct Tree<'a, T>(&'a LayoutTree<T>);

impl<T> solved::Solved for Tree<'_, T> {
    type Id = NodeKey;
    fn params(&self, id: NodeKey) -> Option<&LayoutParams> {
        Some(self.0.params_table.get(self.0.nodes.get(id)?.params))
    }
    fn rect(&self, id: NodeKey) -> Option<XyRect> {
        let record = self.0.nodes.get(id)?;
        rectangle_available(record.identity, record.disabled()).then(|| self.0.rects.get(id.word() as usize).copied().unwrap_or_default())
    }
    fn parent(&self, id: NodeKey) -> Option<NodeKey> { self.0.nodes.get(id)?.parent }
    fn first_child(&self, id: NodeKey) -> Option<NodeKey> { self.0.nodes.get(id)?.first_child }
    fn next_sibling(&self, id: NodeKey) -> Option<NodeKey> { self.0.nodes.get(id)?.next_sibling }
    fn record(&self, id: NodeKey) -> Option<&crate::NodeLayoutData> { self.0.solved_record(id) }
    fn tracks(&self, id: NodeKey, vertical: bool) -> Option<&crate::grid_sizing::SizedTracks> { self.0.solved_tracks(id, vertical) }
    fn bound(&self) -> usize { self.0.nodes.len() }
}

/// The solved-layout queries a [`NodeView`] answers (`grid_geometry`,
/// `grid_cell`, `facts`), over any solved tree: a [`LayoutTree`], or a
/// custom one through its adapter (`external`).
pub(in crate::layout_tree) mod solved {
    use crate::units::Lu;
    use crate::{LayoutParams, NodeLayoutData, XyRect};

    /// A solved tree as the queries read it.
    pub(in crate::layout_tree) trait Solved {
        type Id: Copy + PartialEq;
        fn params(&self, id: Self::Id) -> Option<&LayoutParams>;
        /// Its last published rectangle, if it has one.
        fn rect(&self, id: Self::Id) -> Option<XyRect>;
        fn parent(&self, id: Self::Id) -> Option<Self::Id>;
        fn first_child(&self, id: Self::Id) -> Option<Self::Id>;
        fn next_sibling(&self, id: Self::Id) -> Option<Self::Id>;
        /// The scheduler's record of the node after the last solve.
        fn record(&self, id: Self::Id) -> Option<&NodeLayoutData>;
        /// A grid's track sizes across `vertical` as the last solve sized
        /// them from its items.
        fn tracks(&self, id: Self::Id, vertical: bool) -> Option<&crate::grid_sizing::SizedTracks>;
        /// More than the number of nodes: a walk ends within it.
        fn bound(&self) -> usize;
    }

    fn children<S: Solved + ?Sized>(s: &S, id: S::Id) -> impl Iterator<Item = S::Id> + '_ {
        core::iter::successors(s.first_child(id), move |&child| s.next_sibling(child)).take(s.bound())
    }

    /// [`NodeView::grid_geometry`](super::NodeView::grid_geometry).
    pub(in crate::layout_tree) fn grid_geometry<S: Solved + ?Sized>(s: &S, id: S::Id) -> Option<crate::GridGeometry> {
        use crate::placement_geometry::{RustFloat, grid_track_size};
        use crate::{Axis, ChildrenLayout, MainAxisCellSize};
        let params = s.params(id)?;
        let ChildrenLayout::Grid { columns, spacing_x, spacing_y, main_axis, .. } = params.layout.arrangement else { return None };
        let rect = s.rect(id)?;
        let rect = crate::Xy::new(rect.x, rect.y);
        let record = s.record(id)?;
        let lines = record.grid_lines();
        let mut spacing = [(spacing_x), (spacing_y)];
        let main = if matches!(main_axis, Axis::X) { 0 } else { 1 };
        let parent_params = s.parent(id).and_then(|parent| s.params(parent)).copied();
        let template = match columns {
            MainAxisCellSize::Tracks(tracks) => Some(tracks),
            MainAxisCellSize::Subgrid => {
                let column = grid_cell(s, id).map_or(0, |cell| cell[0]);
                let (tracks, gap) = resolved_window(s, id, false)
                    .unwrap_or_else(|| { let (tracks, gap) = crate::sizing_finish::subgrid_of(params, parent_params.as_ref(), column); (tracks, (gap)) });
                spacing[main] = gap;
                Some(tracks)
            }
            _ => None,
        };
        let mut edges = [alloc::vec::Vec::new(), alloc::vec::Vec::new()];
        for axis in 0..2 {
            let range = if axis == 0 { rect.x } else { rect.y };
            let pad = if axis == 0 { params.rules.padding.x } else { params.rules.padding.y };
            let flipped = if axis == 0 { params.layout.origin_flipped.x } else { params.layout.origin_flipped.y };
            let inner = (range[1] - range[0] - pad[0] - pad[1]).max(Lu::ZERO);
            let along = |offset: Lu, length: Lu| if flipped {
                let end = range[1] - pad[1] - offset;
                [end - length, end]
            } else {
                let start = range[0] + pad[0] + offset;
                [start, start + length]
            };
            // Across its main axis: its own rows, or the parent's it spans.
            let template = if axis == main {
                template
            } else if params.layout.subgrid_rows {
                let row = grid_cell(s, id).map_or(0, |cell| cell[1]);
                let (tracks, gap) = resolved_window(s, id, true)
                    .unwrap_or_else(|| { let (tracks, gap) = crate::sizing_finish::subgrid_rows_of(params, parent_params.as_ref(), row); (tracks, (gap)) });
                spacing[axis] = gap;
                Some(tracks)
            } else {
                params.layout.grid_rows
            };
            // Tracks sized by their items: as the solve sized them.
            if crate::grid_content::sized_axis_of::<RustFloat>(params, axis == 1)
                && let Some(tracks) = s.tracks(id, axis == 1)
            {
                for index in 0..tracks.sizes.len() {
                    let (offset, length) = tracks.edges(index, 1);
                    edges[axis].push(along(offset, length));
                }
                continue;
            }
            match template {
                Some(tracks) => {
                    let (unit, scale) = crate::grid_template::track_sizing::<RustFloat>(&tracks, inner, spacing[axis]);
                    for column in 0..tracks.len() as u32 {
                        let offset = crate::grid_template::track_offset::<RustFloat>(&tracks, unit, scale, spacing[axis], column);
                        let length = crate::grid_template::item_extent::<RustFloat>(&tracks, inner, spacing[axis], column, 1);
                        edges[axis].push(along(offset, length));
                    }
                }
                None => {
                    let n = if axis == 0 { lines.x } else { lines.y };
                    let count = if n.is_finite() && n >= Lu::ONE { n.whole() as usize } else { 1 };
                    let cell = grid_track_size::<RustFloat>(range[1] - range[0], pad, spacing[axis], Lu::count_wide(count as u128));
                    for index in 0..count {
                        edges[axis].push(along(Lu::count_wide(index as u128) * (cell + spacing[axis]), cell));
                    }
                }
            }
        }
        let [columns, rows] = edges;
        Some(crate::GridGeometry { columns, rows, main_axis })
    }

    /// A subgrid's window of its parent's tracks as the parent sized them
    /// from its items (`solve::resolved_subgrid_window`): its columns, or
    /// (`rows`) its rows.
    fn resolved_window<S: Solved + ?Sized>(s: &S, id: S::Id, rows: bool) -> Option<(crate::GridTracks, Lu)> {
        use crate::{Axis, ChildrenLayout};
        let params = s.params(id)?;
        let parent = s.parent(id)?;
        let parent_params = s.params(parent)?;
        let ChildrenLayout::Grid { main_axis, .. } = params.layout.arrangement else { return None };
        if params.node.turned || !matches!(parent_params.layout.arrangement, ChildrenLayout::Grid { main_axis: axis, .. } if axis == main_axis) {
            return None;
        }
        let axis = if rows { main_axis.other() } else { main_axis };
        let vertical = matches!(axis, Axis::Y);
        if !crate::grid_content::sized_axis_of::<crate::placement_geometry::RustFloat>(parent_params, vertical) { return None; }
        let sized = s.tracks(parent, vertical)?;
        let start = grid_cell(s, id)?[usize::from(rows)] as usize;
        let span = (*params.item.grid_span.component(axis)).max(1) as usize;
        let window = sized.sizes.get(start..(start + span).min(sized.sizes.len()))?;
        let fixed: alloc::vec::Vec<crate::Track> = window.iter().map(|&size| crate::Track::px(size)).collect();
        Some((crate::GridTracks::new(&fixed)?, sized.gap))
    }

    /// [`NodeView::grid_cell`](super::NodeView::grid_cell).
    pub(in crate::layout_tree) fn grid_cell<S: Solved + ?Sized>(s: &S, id: S::Id) -> Option<[u32; 2]> {
        use crate::{Axis, ChildrenLayout};
        let parent = s.parent(id)?;
        let ChildrenLayout::Grid { main_axis, .. } = s.params(parent)?.layout.arrangement else { return None };
        let record = s.record(id)?;
        let cell = record.grid_cell::<crate::placement_geometry::RustFloat>();
        let (main, cross) = if matches!(main_axis, Axis::X) { (cell.x, cell.y) } else { (cell.y, cell.x) };
        let index = |v: Lu| if v.is_finite() && v >= Lu::ZERO { v.whole() as u32 } else { 0 };
        Some([index(main), index(cross)])
    }

    /// [`NodeView::facts`](super::NodeView::facts); `None` without a
    /// published rectangle.
    pub(in crate::layout_tree) fn facts<S: Solved + ?Sized>(s: &S, id: S::Id) -> Option<crate::LayoutFacts> {
        use crate::layout_facts::{overflows, wrap_lines};
        use crate::placement_geometry::RustFloat;
        use crate::{Axis, ChildrenLayout};
        use alloc::vec::Vec;
        let in_flow = |kid: S::Id| s.params(kid).is_some_and(|p| !p.node.disabled && !p.item.free_placement);
        let rect = s.rect(id)?;
        let params = s.params(id)?;
        let mut facts = crate::LayoutFacts::default();
        let kids: Vec<[[Lu; 2]; 2]> = children(s, id).filter(|&kid| in_flow(kid)).filter_map(|kid| s.rect(kid)).map(|r| [(r.x), (r.y)]).collect();
        for (axis, inner) in [(rect.x), (rect.y)].into_iter().enumerate() {
            let pad = if axis == 0 { params.rules.padding.x } else { params.rules.padding.y };
            let inner = [inner[0] + pad[0], inner[1] - pad[1]];
            let ranges: Vec<[Lu; 2]> = kids.iter().map(|k| k[axis]).collect();
            facts.overflowing[axis] = overflows::<RustFloat>(inner, &ranges);
        }
        if let Some(parent) = s.parent(id)
            && let Some(parent_params) = s.params(parent)
            && let ChildrenLayout::Sequence { axis, lines: Some(_), .. } = parent_params.layout.arrangement
            && in_flow(id)
        {
            let main = |r: XyRect| if matches!(axis, Axis::X) { r.x } else { r.y };
            let flipped = if matches!(axis, Axis::X) { parent_params.layout.origin_flipped.x } else { parent_params.layout.origin_flipped.y };
            let items: Vec<(S::Id, [Lu; 2])> = children(s, parent)
                .filter(|&kid| in_flow(kid))
                .filter_map(|kid| s.rect(kid).map(|r| (kid, (main(r)))))
                // A flipped axis runs the other way: mirrored, it runs forward.
                .map(|(kid, [a, b])| (kid, if flipped { [-b, -a] } else { [a, b] }))
                .collect();
            let starts: Vec<Lu> = items.iter().map(|(_, r)| r[0]).collect();
            let ends: Vec<Lu> = items.iter().map(|(_, r)| r[1]).collect();
            let mut lines = alloc::vec![0u32; starts.len()];
            wrap_lines::<RustFloat>(&starts, &ends, &mut lines);
            if let Some(at) = items.iter().position(|(kid, _)| *kid == id) {
                facts.line = Some(lines[at]);
                facts.first_in_line = at == 0 || lines[at - 1] != lines[at];
                facts.last_in_line = at + 1 == lines.len() || lines[at + 1] != lines[at];
            }
        }
        Some(facts)
    }
}
