//! The layout tree through node specs (`crate::model`): parts by owner,
//! items checked against their parent's layout, typed handles.

use super::{ChildId, LayoutTree, NodeId, TreeError};
use crate::declarations::{Axis, ChildrenLayout, LayoutParams, Xy};
use crate::incremental::Parts;
use crate::model::{
    Arrangement, BoxRules, Grid, GridItem, Handle, Item, Layout, LayoutKind, Measure, NodeSpec, Overlay, OverlayItem, Place,
    Sequence, SequenceItem, kind_of,
};
use alloc::vec::Vec;

impl<T> LayoutTree<T> {
    /// The kind of layout `node` arranges its children in.
    pub fn layout_kind(&self, node: &NodeId) -> Result<LayoutKind, TreeError> {
        Ok(kind_of(self.params(node)?))
    }

    fn check_item(&self, parent: &NodeId, item: &Item) -> Result<(), TreeError> {
        if item.fits(self.layout_kind(parent)?) { Ok(()) } else { Err(TreeError::ItemMismatch) }
    }

    /// Adds `spec` as the last child of `parent`. Its item must be of the
    /// parent's layout's kind, or an `Overlay` item (out of the parent's flow).
    pub fn add(&mut self, parent: &NodeId, spec: NodeSpec) -> Result<ChildId, TreeError> {
        self.check_item(parent, &spec.item)?;
        self.add_node(parent, spec.lower())
    }

    /// `add`, with a context.
    pub fn add_with_context(&mut self, parent: &NodeId, spec: NodeSpec, context: T) -> Result<ChildId, TreeError> {
        self.check_item(parent, &spec.item)?;
        self.add_node_with_context(parent, spec.lower(), context)
    }

    /// `node` as a spec: its parts, its item read as its parent places it.
    /// Parameters no spec describes, such as a column-major grid (only
    /// reachable through `LayoutParams`), give `ItemMismatch`.
    pub fn spec(&self, node: &NodeId) -> Result<NodeSpec, TreeError> {
        let params = *self.params(node)?;
        let parent = self.parent(node)?;
        let parent_params = match &parent {
            Some(parent) => Some(*self.params(parent)?),
            None => None,
        };
        raise(&params, parent_params.as_ref()).ok_or(TreeError::ItemMismatch)
    }

    /// Changes `node`'s size rules and padding. Only this part is written
    /// and compared (`LAYOUT.md` §2.5): the node's other parameters stay.
    pub fn set_rules(&mut self, node: &NodeId, rules: BoxRules) -> Result<(), TreeError> {
        let mut params = *self.params(node)?;
        rules.lower_into(&mut params);
        self.update_parts(node, params, Parts::RULES)
    }

    /// Changes `node`'s own content.
    pub fn set_measure(&mut self, node: &NodeId, measure: Measure) -> Result<(), TreeError> {
        let mut params = *self.params(node)?;
        measure.lower_into(&mut params);
        self.update_parts(node, params, Parts::MEASURE)
    }

    /// Writes `item` as `node`'s, unchecked.
    fn write_item(&mut self, node: &NodeId, item: Item) -> Result<(), TreeError> {
        let mut params = *self.params(node)?;
        item.lower_into(&mut params);
        self.update_parts(node, params, Parts::ITEM)
    }

    /// Writes `layout` as `node`'s, unchecked.
    fn write_layout(&mut self, node: &NodeId, layout: Layout) -> Result<(), TreeError> {
        let mut params = *self.params(node)?;
        layout.lower_into(&mut params);
        self.update_parts(node, params, Parts::LAYOUT)
    }

    /// Changes how `node`'s parent places it; the item must fit the parent.
    pub fn set_item(&mut self, node: &NodeId, item: Item) -> Result<(), TreeError> {
        match self.parent(node)? {
            Some(parent) => self.check_item(&parent, &item)?,
            None if item != Item::Root => return Err(TreeError::ItemMismatch),
            None => {}
        }
        self.write_item(node, item)
    }

    /// Changes how `node` arranges its children, keeping their items: every
    /// child's item must fit the new layout (a sequence's direction, gaps or
    /// lines change freely; a sequence to a grid needs `set_layout_with`).
    pub fn set_layout(&mut self, node: &NodeId, layout: Layout) -> Result<(), TreeError> {
        for child in self.children(node)?.collect::<Vec<_>>() {
            if !self.spec(&child)?.item.fits(layout.kind()) {
                return Err(TreeError::ItemMismatch);
            }
        }
        self.write_layout(node, layout)
    }

    /// Changes how `node` arranges its children, with each child's new item:
    /// one edit, checked whole before any change (every item must fit).
    pub fn set_layout_with(&mut self, node: &NodeId, layout: Layout, mut items: impl FnMut(&ChildId) -> Item) -> Result<(), TreeError> {
        let children: Vec<ChildId> = self.children(node)?.collect();
        let mut written = Vec::with_capacity(children.len());
        for child in &children {
            let item = items(child);
            if !item.fits(layout.kind()) {
                return Err(TreeError::ItemMismatch);
            }
            written.push(item);
        }
        self.write_layout(node, layout)?;
        for (child, item) in children.iter().zip(written) {
            self.write_item(child, item)?;
        }
        Ok(())
    }

    /// The root, arranging its children as `layout`: a handle whose children
    /// take `L::Item`.
    pub fn set_root<L: Arrangement>(&mut self, rules: BoxRules, measure: Measure, layout: L) -> Result<Handle<L>, TreeError> {
        let root = self.root();
        self.update_node_params(&root, NodeSpec { rules, measure, layout: layout.layout(), item: Item::Root, disabled: false }.lower())?;
        Ok(Handle::new(root))
    }

    /// Adds a child of `parent` placed as `item` (of the parent's kind: one of
    /// another kind does not compile), arranging its own children as `layout`.
    pub fn add_child<P: Arrangement, L: Arrangement>(
        &mut self, parent: &Handle<P>, rules: BoxRules, measure: Measure, layout: L, item: P::Item,
    ) -> Result<Handle<L>, TreeError> {
        let spec = NodeSpec { rules, measure, layout: layout.layout(), item: P::item(item), disabled: false };
        let child = self.add_node(&parent.id, spec.lower())?;
        Ok(Handle::new((*child).clone()))
    }

    /// Adds a child of `parent` out of its flow, placed alone by `item`.
    pub fn add_free<P: Arrangement, L: Arrangement>(
        &mut self, parent: &Handle<P>, rules: BoxRules, measure: Measure, layout: L, item: OverlayItem,
    ) -> Result<Handle<L>, TreeError> {
        let spec = NodeSpec { rules, measure, layout: layout.layout(), item: Item::Overlay(item), disabled: false };
        let child = self.add_node(&parent.id, spec.lower())?;
        Ok(Handle::new((*child).clone()))
    }

    /// Changes `node`'s arrangement to `layout`, each in-flow child taking
    /// the item `items` gives it (children out of the flow keep theirs): the
    /// old handle is consumed, so its item type cannot be used again.
    pub fn rearrange<P: Arrangement, L: Arrangement>(
        &mut self, node: Handle<P>, layout: L, mut items: impl FnMut(&ChildId) -> L::Item,
    ) -> Result<Handle<L>, TreeError> {
        let free: Vec<bool> = self.children(&node.id)?.map(|child| self.params(&child).is_ok_and(|p| p.free_placement)).collect();
        let mut index = 0;
        let kept = |tree: &Self, child: &ChildId| tree.spec(child).map(|spec| spec.item);
        let mut olds = Vec::new();
        for child in self.children(&node.id)?.collect::<Vec<_>>() {
            olds.push(kept(self, &child)?);
        }
        self.set_layout_with(&node.id, layout.layout(), |child| {
            let item = if free[index] { olds[index] } else { L::item(items(child)) };
            index += 1;
            item
        })?;
        Ok(Handle::new(node.id))
    }
}

/// `params` as a spec, its item read under `parent` (`None`: the root).
fn raise(params: &LayoutParams, parent: Option<&LayoutParams>) -> Option<NodeSpec> {
    let rules = BoxRules { size: params.size, min: params.min_size, max: params.max_size, rule: params.size_rule, padding: params.padding };
    let measure = Measure { text: params.text, image: params.image, custom: params.content_measure };
    let mirrored_x = params.children_origin_flipped.x;
    let layout = match params.children_layout {
        ChildrenLayout::Free => Layout::Overlay(Overlay { mirrored: mirrored_x }),
        ChildrenLayout::Sequence { axis, arrange, spacing, lines } => {
            let reverse = params.children_origin_flipped[axis];
            // A row's x flip is its reversal; a column's is its mirroring.
            let (reverse, mirrored) = match axis {
                Axis::X => (reverse, false),
                Axis::Y => (reverse, mirrored_x),
            };
            Layout::Sequence(Sequence { axis, gap: spacing, arrange, reverse, mirrored, lines })
        }
        ChildrenLayout::Grid { columns, spacing_x, spacing_y, main_axis: Axis::X, backfill, lanes } => Layout::Grid(Grid {
            columns: crate::declarations::GridTemplate::from_columns(columns),
            rows: params.grid_rows,
            subgrid_rows: params.subgrid_rows,
            implicit: params.implicit_tracks,
            track_align: params.track_align,
            gap: Xy::new(spacing_x, spacing_y),
            dense: backfill,
            lanes,
            mirrored: mirrored_x,
        }),
        ChildrenLayout::Grid { .. } => return None,
    };
    let place = |axis: Axis| Place { pos: params.position[axis], anchor: params.anchor[axis] };
    let item = match parent {
        None => Item::Root,
        Some(_) if params.free_placement => Item::Overlay(OverlayItem {
            place: Xy::new(place(Axis::X), place(Axis::Y)),
            margin: params.margin,
            margins_move: params.free_margins,
            window_overflow: params.window_overflow,
        }),
        Some(parent) => match parent.children_layout {
            ChildrenLayout::Free => Item::Overlay(OverlayItem {
                place: Xy::new(place(Axis::X), place(Axis::Y)),
                margin: params.margin,
                margins_move: params.free_margins,
                window_overflow: params.window_overflow,
            }),
            ChildrenLayout::Sequence { axis, .. } => {
                Item::Sequence(SequenceItem { weight: params.fill_weight, cross: place(axis.other()), margin: params.margin })
            }
            ChildrenLayout::Grid { .. } => Item::Grid(GridItem {
                start: params.grid_start,
                span: params.grid_span,
                place: Xy::new(place(Axis::X), place(Axis::Y)),
                margin: params.margin,
            }),
        },
    };
    Some(NodeSpec { rules, measure, layout, item, disabled: params.disabled })
}
