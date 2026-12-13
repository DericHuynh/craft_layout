//! CSS layout on craft_layout (`docs/history/LAYOUT.md` §3): what CSS means that craft's
//! primitives do not say directly, translated before layout.
//!
//! **Block flow.** A CSS block container lays its in-flow children out one
//! under another, stretched across it, with their vertical margins
//! *collapsed*: adjacent margins combine into one (the largest positive plus
//! the most negative), a box with no content lets its margins through, and a
//! container's first and last children's margins pass to the container when
//! nothing separates them. craft has no block flow: a block container is a
//! column (`ChildrenLayout::Sequence` along Y, no gap or lines), and [`BlockFlow`] works
//! out, from the tree before layout, the margins its children and itself
//! then take, so the column places every box where CSS would. Collapsing is
//! decided statically, as CSS defines it: a block box lets its margins
//! through when it has no in-flow children and no content of its own, no
//! padding or border, a zero or automatic height and a zero minimum. A box
//! that is a formatting context of its own keeps its children's margins
//! inside and never lets its margins through: a scroll container, and any
//! box not marked a block container (a flex or grid container, a replaced
//! element), empty or not.
//!
//! Build the tree with block containers as columns, mark each with
//! [`BlockFlow::container`] (an empty block box too), then call
//! [`BlockFlow::lower`] once before the first layout.

#![no_std]
extern crate alloc;

mod collapse;

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use collapse::{BlockItem, BlockMargins, Flow};
use craft_layout::{Anchor, ChildrenLayout, ContentMeasure, LayoutParams, LayoutTree, Lu, Margin, NodeId, Pos, Size, TextContent, TreeError};

/// The block containers of a tree, to lower once the tree is built.
#[derive(Default)]
pub struct BlockFlow {
    /// In the order they were added (parents before their children).
    containers: Vec<NodeId>,
    /// Items with `auto` inline margins: left, right (physical sides).
    autos: Vec<(NodeId, [bool; 2])>,
    /// Boxes that start a block formatting context of their own besides
    /// scroll containers (`display: flow-root`).
    contexts: Vec<NodeId>,
}

impl BlockFlow {
    pub fn new() -> Self {
        Self::default()
    }

    /// `node` is a CSS block container: its children are block items. It
    /// must arrange its children as a column (`Stack` along Y, no gap).
    pub fn container(&mut self, node: &NodeId) {
        self.containers.push(node.clone());
    }

    /// `node` starts a block formatting context of its own (CSS 2.2 §9.4.1,
    /// `display: flow-root`): its margins collapse with its siblings' but
    /// neither with its children's nor through itself.
    pub fn own_context(&mut self, node: &NodeId) {
        self.contexts.push(node.clone());
    }

    /// `node`, a block item, has `auto` margins on its left and right sides
    /// (CSS `margin-left: auto`, `margin-right: auto`): they share the spare
    /// space across its container, centering it or pushing it to a side.
    pub fn auto_margins(&mut self, node: &NodeId, [left, right]: [bool; 2]) {
        if left || right {
            self.autos.push((node.clone(), [left, right]));
        }
    }

    /// Rewrite the block items' parameters to what block flow means for
    /// them, and their margins to the collapsed ones. Containers are
    /// lowered from the deepest up, so a container knows the margins that
    /// pass out of each child container before it places it.
    pub fn lower<T>(&self, tree: &mut LayoutTree<T>) -> Result<(), TreeError> {
        self.lower_from(tree, |_| None)
    }

    /// `lower`, reading each node's parameters as written (before any
    /// lowering) from `source` where it has them: what a host that keeps its
    /// own CSS-level parameters calls again after each edit, since lowering
    /// rewrites the parameters it reads.
    pub fn lower_from<T>(&self, tree: &mut LayoutTree<T>, source: impl Fn(&NodeId) -> Option<LayoutParams>) -> Result<(), TreeError> {
        let read = |tree: &LayoutTree<T>, node: &NodeId| -> Result<LayoutParams, TreeError> {
            match source(node) {
                Some(params) => Ok(params),
                None => tree.params(node).copied(),
            }
        };
        let is_container = |node: &NodeId| self.containers.iter().any(|c| c == node);
        let starts_context = |node: &NodeId, params: &LayoutParams| own_context(params) || self.contexts.iter().any(|c| c == node);
        // The margins passing out of each lowered container, by its id.
        let mut outgoing: BTreeMap<usize, BlockMargins> = BTreeMap::new();
        let index_of = |node: &NodeId| self.containers.iter().position(|c| c == node);
        for (index, container) in self.containers.iter().enumerate().rev() {
            let params = read(tree, container)?;
            let parent_block = tree.parent(container)?.is_some_and(|parent| is_container(&parent));
            let block_item = parent_block && !params.item.free_placement;
            // Its own margins pass through its edges when it is a block item
            // with nothing of its own between them and its children.
            // A box that starts a block formatting context of its own (a
            // scroll container) keeps its children's margins inside.
            let adjoins = block_item && can_collapse(&params) && !starts_context(container, &params);
            let mut flow = Flow::new(
                adjoins && params.rules.padding.y[0] == Lu::ZERO,
                adjoins && params.rules.padding.y[1] == Lu::ZERO && auto_height(&params) && zero_minimum(&params),
            );
            let auto_height = auto_height(&params);
            let children: Vec<NodeId> = tree.children(container)?.map(|child| (*child).clone()).collect();
            let mut placed = Vec::new();
            for child in &children {
                let mut child_params = read(tree, child)?;
                if child_params.node.disabled || child_params.item.free_placement {
                    continue;
                }
                let autos = self.autos.iter().find(|(id, _)| id == child).map_or([false; 2], |(_, autos)| *autos);
                item_rules(&mut child_params, autos, auto_height, params.layout.origin_flipped.x);
                let nested = index_of(child).and_then(|i| outgoing.get(&i).copied());
                let in_flow = has_in_flow_children(tree, child)?;
                let item = BlockItem::new(
                    margin_px(child_params.item.margin.y[0]),
                    margin_px(child_params.item.margin.y[1]),
                    // Only a block box collapses through; a flex or grid
                    // container is a formatting context of its own, empty
                    // or not.
                    is_container(child) && !starts_context(child, &child_params) && through_candidate(&child_params, nested, in_flow),
                    !in_flow,
                    nested,
                );
                let start = flow.push(item);
                placed.push((child.clone(), child_params, start));
            }
            let (end, margins) = flow.finish();
            // Each child's gap from where the column leaves the one before
            // (every height counts as zero: the gaps do not depend on them),
            // and after the last, the margin the container keeps.
            let mut cursor = Lu::ZERO;
            let last = placed.len().saturating_sub(1);
            for (i, (child, mut child_params, start)) in placed.into_iter().enumerate() {
                let bottom = if i == last { end - start } else { Lu::ZERO };
                child_params.item.margin.y = [Margin::px(start - cursor).unwrap_or(Margin::ZERO), Margin::px(bottom).unwrap_or(Margin::ZERO)];
                cursor = start;
                tree.update_node_params(&child, child_params)?;
            }
            outgoing.insert(index, margins);
        }
        Ok(())
    }
}

/// What block flow means for an in-flow item, beyond its margins: it is
/// placed across the column by its inline margins (`auto` margins share the
/// spare space), a percentage or fill height under a container sized by its
/// content is its content height, and it is never smaller than its padding.
fn item_rules(params: &mut LayoutParams, [left, right]: [bool; 2], auto_height_parent: bool, flipped: bool) {
    // An auto width (`Fill` from the translation) fills the container but
    // counts its content toward a container sized by its content (CSS
    // shrink-to-fit): content sized, the container's space as its size.
    if params.rules.size.x == Size::Fill && params.rules.max.x.is_none() {
        params.rules.size.x = Size::FitContent;
        params.rules.max.x = Some(Size::Fill);
        params.rules.rule.x.base = craft_layout::SizeBase::Maximum;
    }
    // Across: start-aligned unless `auto` margins say otherwise (physical
    // sides; a flipped frame measures from the right).
    let (pos, anchor) = match (left, right) {
        (true, true) => (Pos::Center, Anchor::Center),
        (true, false) if !flipped => (Pos::End, Anchor::End),
        (false, true) if flipped => (Pos::End, Anchor::End),
        _ => (Pos::Start, Anchor::Start),
    };
    params.item.position.x = pos;
    params.item.anchor.x = anchor;
    params.item.position.y = Pos::Start;
    params.item.anchor.y = Anchor::Start;
    if auto_height_parent {
        if is_flex(params.rules.size.y) {
            params.rules.size.y = Size::FitContent;
        }
        if params.rules.min.y.is_some_and(is_flex) {
            params.rules.min.y = None;
        }
        if params.rules.max.y.is_some_and(is_flex) {
            params.rules.max.y = None;
        }
    }
    for axis in [craft_layout::Axis::X, craft_layout::Axis::Y] {
        let padding = params.rules.padding[axis][0] + params.rules.padding[axis][1];
        if padding > Lu::ZERO {
            params.rules.min[axis] = match params.rules.min[axis] {
                None => Some(Size::Pixels(padding)),
                Some(Size::Pixels(min)) => Some(Size::Pixels(min.max(padding))),
                other => other,
            };
        }
    }
}

/// Whether a box's height is its content's: a content size it does not
/// trade for its maximum (`SizeBase::Maximum`, a stretched box or a CSS
/// percentage, whose height is its parent's space or a fraction of it).
fn auto_height(params: &LayoutParams) -> bool {
    matches!(params.rules.size.y, Size::FitContent)
        && !(matches!(params.rules.rule.y.base, craft_layout::SizeBase::Maximum) && params.rules.max.y.is_some_and(is_flex))
}

fn is_flex(size: Size) -> bool {
    matches!(size, Size::Fill | Size::Frac(_))
}

fn margin_px(margin: Margin) -> Lu {
    margin.as_px().unwrap_or(Lu::ZERO)
}

/// A box whose margins may meet its children's: no text, image or measured
/// content of its own.
fn can_collapse(params: &LayoutParams) -> bool {
    matches!(params.measure.text, TextContent::None) && params.measure.image.is_none() && matches!(params.measure.custom, ContentMeasure::None)
}

fn zero_minimum(params: &LayoutParams) -> bool {
    match params.rules.min.y {
        None => true,
        Some(Size::Pixels(value)) => value == Lu::ZERO,
        Some(Size::Frac(value)) => value == craft_layout::Factor::ZERO,
        _ => false,
    }
}

/// Whether an item lets its margins through: nothing between them (no
/// padding or border, no content of its own, a zero minimum) and a zero
/// height, its declared one or its content's.
fn through_candidate(params: &LayoutParams, nested: Option<BlockMargins>, in_flow: bool) -> bool {
    let clamped = matches!(params.rules.max.y, Some(Size::Pixels(value)) if value == Lu::ZERO)
        || matches!(params.rules.max.y, Some(Size::Frac(value)) if value == craft_layout::Factor::ZERO);
    let zero_height = clamped || match params.rules.size.y {
        Size::Pixels(value) => value == Lu::ZERO,
        Size::Frac(value) => value == craft_layout::Factor::ZERO,
        Size::FitContent => match nested {
            Some(nested) => nested.all_through,
            None => !in_flow,
        },
        _ => false,
    };
    zero_height && params.rules.padding.y == [Lu::ZERO; 2] && can_collapse(params) && !own_context(params) && zero_minimum(params)
}

/// Whether it starts a block formatting context of its own (CSS 2.2
/// §9.4.1): its margins collapse with its siblings' but neither with its
/// children's nor through itself. A scroll container does (`overflow`
/// other than `visible`).
fn own_context(params: &LayoutParams) -> bool {
    params.rules.scrolls.x || params.rules.scrolls.y
}

fn has_in_flow_children<T>(tree: &LayoutTree<T>, node: &NodeId) -> Result<bool, TreeError> {
    for child in tree.children(node)? {
        let params = tree.params(&child)?;
        if !params.node.disabled && !params.item.free_placement {
            return Ok(true);
        }
    }
    Ok(false)
}

#[allow(dead_code)]
fn is_column(layout: ChildrenLayout) -> bool {
    matches!(layout, ChildrenLayout::Sequence { axis: craft_layout::Axis::Y, lines: None, .. })
}
