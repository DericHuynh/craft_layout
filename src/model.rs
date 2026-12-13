//! The engine's public description of a node, split by owner (`docs/history/LAYOUT.md`
//! §2.5): what the node is (`BoxRules`, its own content `Measure`), how it
//! arranges its children (`Layout`: an `Overlay`, a `Sequence` or a `Grid`)
//! and how its parent places it (`Item`, whose kind is the parent's layout).
//! A node is `NodeSpec`; the typed API (`Handle<L>`) makes an item of the
//! wrong kind a compile error, and the dynamic API (`LayoutTree::add`)
//! rejects one with `TreeError::ItemMismatch`.
//!
//! The solver reads `LayoutParams`, which each spec lowers to
//! (`NodeSpec::lower`); the lowering is total and each field of
//! `LayoutParams` has one owner here.

use crate::Lu;
use crate::declarations::{
    Axis, BoxRules, ChildrenLayout, GridTemplate, LayoutParams, Lines, Margin, Measure,
    Xy,
};
use crate::placement_geometry::{Anchor, Arrange, Pos, WindowOverflow};
use core::marker::PhantomData;

/// Children one after another along `axis`, `gap` apart; broken into lines
/// when it has `lines`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sequence {
    pub axis: Axis,
    pub gap: Lu,
    /// How the children share the free space along a line.
    pub arrange: Arrange,
    /// From the far end of the axis (CSS's `row-reverse`).
    pub reverse: bool,
    /// Mirrored left to right (right to left): rows start at the right, a
    /// column's cross start is the right.
    pub mirrored: bool,
    /// Wrapping into lines, and how.
    pub lines: Option<Lines>,
}

impl Sequence {
    /// A row: children left to right.
    pub const ROW: Sequence = Sequence::along(Axis::X);
    /// A column: children top to bottom.
    pub const COLUMN: Sequence = Sequence::along(Axis::Y);

    pub const fn along(axis: Axis) -> Sequence {
        Sequence { axis, gap: Lu::ZERO, arrange: Arrange::Start, reverse: false, mirrored: false, lines: None }
    }

    pub const fn gap(mut self, gap: Lu) -> Sequence {
        self.gap = gap;
        self
    }

    /// Wrapping into lines `gap` apart, greedily, the last arranged like the others.
    pub const fn wrap(mut self, gap: Lu) -> Sequence {
        self.lines = Some(Lines::new(gap));
        self
    }
}

/// Children in the cells of column tracks, filling rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub columns: GridTemplate,
    /// The rows (tracks across the main axis), sized as columns are; `None`:
    /// equal rows, each as tall as the tallest item.
    pub rows: Option<crate::declarations::GridTracks>,
    /// Its rows are its parent grid's rows that it spans (CSS
    /// `grid-template-rows: subgrid`); `rows` is not read.
    pub subgrid_rows: bool,
    /// The tracks past the templates on each axis (CSS `grid-auto-columns`,
    /// `grid-auto-rows`), sized by their items; `None`: rows without a
    /// template are equal, and tracks past a template are empty.
    pub implicit: Xy<Option<crate::declarations::Track>>,
    /// How tracks sized by their items sit in the grid on each axis (CSS
    /// `justify-content`, `align-content`); `None`: `auto` tracks stretch.
    pub track_align: Xy<Option<Arrange>>,
    /// Between columns and between rows.
    pub gap: Xy<Lu>,
    /// Later items fill earlier holes (CSS `grid-auto-flow: dense`).
    pub dense: bool,
    /// Items stack into the lane that ends highest (masonry).
    pub lanes: bool,
    /// Columns from the right.
    pub mirrored: bool,
}

impl Grid {
    pub const fn columns(columns: GridTemplate) -> Grid {
        Grid { columns, rows: None, subgrid_rows: false, implicit: Xy { x: None, y: None }, track_align: Xy { x: None, y: None }, gap: Xy { x: Lu::ZERO, y: Lu::ZERO }, dense: false, lanes: false, mirrored: false }
    }
}

/// Each child placed alone in the content box, by its insets and anchor.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Overlay {
    /// Insets measured from the right.
    pub mirrored: bool,
}

/// How a node arranges its children.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layout {
    Overlay(Overlay),
    Sequence(Sequence),
    Grid(Grid),
}

/// Which arrangement a layout is, and so which item its children carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutKind {
    Overlay,
    Sequence,
    Grid,
}

impl Layout {
    pub const fn kind(&self) -> LayoutKind {
        match self {
            Layout::Overlay(_) => LayoutKind::Overlay,
            Layout::Sequence(_) => LayoutKind::Sequence,
            Layout::Grid(_) => LayoutKind::Grid,
        }
    }
}

/// Where in its space an item sits on one axis: a position and the point of
/// the item that sits there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub pos: Pos,
    pub anchor: Anchor,
}

impl Place {
    pub const START: Place = Place { pos: Pos::Start, anchor: Anchor::Start };
    pub const CENTER: Place = Place { pos: Pos::Center, anchor: Anchor::Center };
    pub const END: Place = Place { pos: Pos::End, anchor: Anchor::End };
}

const NO_MARGIN: Xy<[Margin; 2]> = Xy { x: [Margin::ZERO, Margin::ZERO], y: [Margin::ZERO, Margin::ZERO] };

/// A child of a `Sequence`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SequenceItem {
    /// Its weight in the free space when its size along the sequence is `Fill`.
    pub weight: crate::units::Factor,
    /// Where it sits across the sequence (and across its line).
    pub cross: Place,
    pub margin: Xy<[Margin; 2]>,
}

impl SequenceItem {
    pub const DEFAULT: SequenceItem = SequenceItem { weight: crate::units::Factor::ONE, cross: Place::START, margin: NO_MARGIN };
}

/// A child of a `Grid`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridItem {
    /// The lines it starts at, from 1 (0: placed automatically). Both or neither.
    pub start: Xy<u16>,
    /// How many cells it covers on each axis.
    pub span: Xy<u16>,
    /// Where it sits in its cell.
    pub place: Xy<Place>,
    pub margin: Xy<[Margin; 2]>,
}

impl GridItem {
    pub const DEFAULT: GridItem =
        GridItem { start: Xy { x: 0, y: 0 }, span: Xy { x: 1, y: 1 }, place: Xy { x: Place::START, y: Place::START }, margin: NO_MARGIN };
}

/// A child placed alone: every child of an `Overlay`, or a child of any
/// layout taken out of its flow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayItem {
    pub place: Xy<Place>,
    pub margin: Xy<[Margin; 2]>,
    /// Its margins move it from its insets, as CSS moves an absolutely
    /// positioned box (otherwise they are ignored).
    pub margins_move: bool,
    /// What it does past the window's edges.
    pub window_overflow: Xy<WindowOverflow>,
}

impl OverlayItem {
    pub const DEFAULT: OverlayItem = OverlayItem {
        place: Xy { x: Place::START, y: Place::START },
        margin: NO_MARGIN,
        margins_move: false,
        window_overflow: Xy { x: WindowOverflow::Ignore, y: WindowOverflow::Ignore },
    };
}

/// How a node's parent places it: of the parent's kind, or `Overlay` out of
/// the parent's flow; `Root` for the tree's root.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    Root,
    Sequence(SequenceItem),
    Grid(GridItem),
    Overlay(OverlayItem),
}

impl Item {
    /// Whether a parent of `kind` places this item: its own kind's, or one
    /// out of its flow (an `Overlay` item, which every layout places).
    pub const fn fits(&self, kind: LayoutKind) -> bool {
        matches!(
            (self, kind),
            (Item::Overlay(_), _) | (Item::Sequence(_), LayoutKind::Sequence) | (Item::Grid(_), LayoutKind::Grid)
        )
    }
}

/// A node: what it is, how it arranges its children, how its parent places it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodeSpec {
    pub rules: BoxRules,
    pub measure: Measure,
    pub layout: Layout,
    pub item: Item,
    /// Left out of layout, with its subtree.
    pub disabled: bool,
}

impl NodeSpec {
    /// A node with `rules` arranging its children as `layout`, placed as `item`.
    pub const fn new(rules: BoxRules, layout: Layout, item: Item) -> NodeSpec {
        NodeSpec { rules, measure: Measure::NONE, layout, item, disabled: false }
    }

    /// The parameters the solver reads (`LayoutParams`): each of its fields
    /// comes from one part here.
    pub fn lower(&self) -> LayoutParams {
        let mut params = LayoutParams { rules: self.rules, measure: self.measure, ..LayoutParams::DEFAULT };
        params.node.disabled = self.disabled;
        self.layout.lower_into(&mut params);
        self.item.lower_into(&mut params);
        params
    }
}

impl Layout {
    /// Writes this part into `params`: the arrangement, its frame's
    /// direction and a grid's rows, replacing the layout they held.
    pub(crate) fn lower_into(&self, params: &mut LayoutParams) {
        params.layout.origin_flipped = LayoutParams::DEFAULT.layout.origin_flipped;
        params.layout.grid_rows = None;
        params.layout.subgrid_rows = false;
        params.layout.implicit_tracks = LayoutParams::DEFAULT.layout.implicit_tracks;
        params.layout.track_align = LayoutParams::DEFAULT.layout.track_align;
        match *self {
            Layout::Overlay(Overlay { mirrored }) => {
                params.layout.arrangement = ChildrenLayout::Free;
                params.layout.origin_flipped.x = mirrored;
            }
            Layout::Sequence(Sequence { axis, gap, arrange, reverse, mirrored, lines }) => {
                params.layout.arrangement = ChildrenLayout::Sequence { axis, arrange, spacing: gap, lines };
                params.layout.origin_flipped[axis] = reverse;
                if mirrored {
                    params.layout.origin_flipped.x = !params.layout.origin_flipped.x;
                }
            }
            Layout::Grid(Grid { columns, rows, subgrid_rows, implicit, track_align, gap, dense, lanes, mirrored }) => {
                params.layout.grid_rows = rows;
                params.layout.subgrid_rows = subgrid_rows;
                params.layout.implicit_tracks = implicit;
                params.layout.track_align = track_align;
                params.layout.arrangement = ChildrenLayout::Grid {
                    columns: columns.columns(),
                    spacing_x: gap.x,
                    spacing_y: gap.y,
                    main_axis: Axis::X,
                    backfill: dense,
                    lanes,
                };
                params.layout.origin_flipped.x = mirrored;
            }
        }
    }
}

impl Item {
    /// Writes this part into `params`: how the parent places the node,
    /// replacing the item they held.
    pub(crate) fn lower_into(&self, params: &mut LayoutParams) {
        let default = LayoutParams::DEFAULT;
        params.item.position = Xy::new_symm(Pos::Start);
        params.item.anchor = Xy::new_symm(Anchor::Start);
        params.item.margin = default.item.margin;
        params.item.fill_weight = default.item.fill_weight;
        params.item.grid_span = default.item.grid_span;
        params.item.grid_start = default.item.grid_start;
        params.item.free_placement = false;
        params.item.free_margins = false;
        params.item.window_overflow = default.item.window_overflow;
        match *self {
            Item::Root => {}
            Item::Sequence(SequenceItem { weight, cross, margin }) => {
                // Along the sequence its position is ignored: both axes take
                // the cross placement.
                params.item.fill_weight = weight;
                params.item.position = Xy::new_symm(cross.pos);
                params.item.anchor = Xy::new_symm(cross.anchor);
                params.item.margin = margin;
            }
            Item::Grid(GridItem { start, span, place, margin }) => {
                params.item.grid_start = start;
                params.item.grid_span = span;
                params.item.position = Xy::new(place.x.pos, place.y.pos);
                params.item.anchor = Xy::new(place.x.anchor, place.y.anchor);
                params.item.margin = margin;
            }
            Item::Overlay(OverlayItem { place, margin, margins_move, window_overflow }) => {
                params.item.free_placement = true;
                params.item.free_margins = margins_move;
                params.item.position = Xy::new(place.x.pos, place.y.pos);
                params.item.anchor = Xy::new(place.x.anchor, place.y.anchor);
                params.item.margin = margin;
                params.item.window_overflow = window_overflow;
            }
        }
    }
}

/// The kind of layout `params` arrange their children in.
pub(crate) const fn kind_of(params: &LayoutParams) -> LayoutKind {
    match params.layout.arrangement {
        ChildrenLayout::Free => LayoutKind::Overlay,
        ChildrenLayout::Sequence { .. } => LayoutKind::Sequence,
        ChildrenLayout::Grid { .. } => LayoutKind::Grid,
    }
}

/// An arrangement with the item its children carry: the typed API's layouts.
pub trait Arrangement: Copy + sealed::Sealed {
    type Item: Copy;
    fn layout(self) -> Layout;
    fn item(item: Self::Item) -> Item;
}

mod sealed {
    pub trait Sealed {}
    impl Sealed for super::Overlay {}
    impl Sealed for super::Sequence {}
    impl Sealed for super::Grid {}
}

impl Arrangement for Overlay {
    type Item = OverlayItem;
    fn layout(self) -> Layout { Layout::Overlay(self) }
    fn item(item: OverlayItem) -> Item { Item::Overlay(item) }
}

impl Arrangement for Sequence {
    type Item = SequenceItem;
    fn layout(self) -> Layout { Layout::Sequence(self) }
    fn item(item: SequenceItem) -> Item { Item::Sequence(item) }
}

impl Arrangement for Grid {
    type Item = GridItem;
    fn layout(self) -> Layout { Layout::Grid(self) }
    fn item(item: GridItem) -> Item { Item::Grid(item) }
}

/// A node known to arrange its children as `L`: adding a child takes an
/// `L::Item`, so an item of another layout does not compile:
///
/// ```compile_fail
/// use craft_layout::*;
/// let mut tree = LayoutTree::<()>::new();
/// let row = tree.set_root(BoxRules::FILL, Measure::NONE, Sequence::ROW).unwrap();
/// // A grid item in a row:
/// tree.add_child(&row, BoxRules::FIT, Measure::NONE, Overlay::default(), GridItem::DEFAULT).unwrap();
/// ```
///
/// The same child with a sequence item compiles:
///
/// ```
/// use craft_layout::*;
/// let mut tree = LayoutTree::<()>::new();
/// let row = tree.set_root(BoxRules::FILL, Measure::NONE, Sequence::ROW).unwrap();
/// tree.add_child(&row, BoxRules::FIT, Measure::NONE, Overlay::default(), SequenceItem::DEFAULT).unwrap();
/// ```
pub struct Handle<L> {
    pub(crate) id: crate::layout_tree::NodeId,
    _layout: PhantomData<L>,
}

impl<L> Handle<L> {
    pub(crate) fn new(id: crate::layout_tree::NodeId) -> Self {
        Handle { id, _layout: PhantomData }
    }

    /// The node, for the untyped API (layout results, contexts).
    pub fn id(&self) -> &crate::layout_tree::NodeId {
        &self.id
    }
}

impl<L> Clone for Handle<L> {
    fn clone(&self) -> Self {
        Handle::new(self.id.clone())
    }
}
