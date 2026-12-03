//! The engine's public description of a node, split by owner (`LAYOUT.md`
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
    Axis, ChildrenLayout, ContentMeasure, GridTemplate, LastLine, LayoutParams, Lines, Margin, Size, SizeRule, TextContent,
    Xy,
};
use crate::placement_geometry::{Anchor, Arrange, Pos, WindowOverflow};
use core::marker::PhantomData;

/// A node's size on each axis and its padding: `clamp(base, min, max)` per
/// axis (`SizeRule`), with padding on its two sides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxRules {
    pub size: Xy<Size>,
    pub min: Xy<Option<Size>>,
    pub max: Xy<Option<Size>>,
    pub rule: Xy<SizeRule>,
    /// Start and end on each axis, physical (left, right; top, bottom).
    pub padding: Xy<[Lu; 2]>,
}

impl BoxRules {
    /// As big as its content on both axes.
    pub const FIT: BoxRules = BoxRules::sized(Size::FitContent, Size::FitContent);
    /// As big as its parent gives it on both axes.
    pub const FILL: BoxRules = BoxRules::sized(Size::Fill, Size::Fill);

    /// `width` × `height`, no bounds, no padding.
    pub const fn sized(width: Size, height: Size) -> BoxRules {
        BoxRules {
            size: Xy { x: width, y: height },
            min: Xy { x: None, y: None },
            max: Xy { x: None, y: None },
            rule: Xy { x: SizeRule::DEFAULT, y: SizeRule::DEFAULT },
            padding: Xy { x: [Lu::ZERO, Lu::ZERO], y: [Lu::ZERO, Lu::ZERO] },
        }
    }

    /// With `padding` on every side.
    pub const fn padded(mut self, padding: Lu) -> BoxRules {
        self.padding = Xy { x: [padding, padding], y: [padding, padding] };
        self
    }
}

/// A node's own content: text, a fixed-size image, a custom measure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measure {
    pub text: TextContent,
    pub image: Option<Xy<Lu>>,
    pub custom: ContentMeasure,
}

impl Measure {
    /// No content of its own: sized by its children.
    pub const NONE: Measure = Measure { text: TextContent::None, image: None, custom: ContentMeasure::None };

    /// Wrapping text, measured by the kernel.
    pub const TEXT: Measure = Measure { text: TextContent::Wrapping, image: None, custom: ContentMeasure::None };
}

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
        self.lines = Some(Lines { gap, balance: false, last_line: LastLine::Same });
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
    pub weight: Lu,
    /// Where it sits across the sequence (and across its line).
    pub cross: Place,
    pub margin: Xy<[Margin; 2]>,
}

impl SequenceItem {
    pub const DEFAULT: SequenceItem = SequenceItem { weight: Lu::ONE, cross: Place::START, margin: NO_MARGIN };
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
        let mut params = LayoutParams::DEFAULT;
        self.rules.lower_into(&mut params);
        self.measure.lower_into(&mut params);
        params.disabled = self.disabled;
        self.layout.lower_into(&mut params);
        self.item.lower_into(&mut params);
        params
    }
}

impl BoxRules {
    /// Writes this part into `params`: its sizes, rule and padding.
    pub(crate) fn lower_into(&self, params: &mut LayoutParams) {
        let BoxRules { size, min, max, rule, padding } = *self;
        params.size = size;
        params.min_size = min;
        params.max_size = max;
        params.size_rule = rule;
        params.padding = padding;
    }
}

impl Measure {
    /// Writes this part into `params`: its text, image and custom measure.
    pub(crate) fn lower_into(&self, params: &mut LayoutParams) {
        params.text = self.text;
        params.image = self.image;
        params.content_measure = self.custom;
    }
}

impl Layout {
    /// Writes this part into `params`: the arrangement, its frame's
    /// direction and a grid's rows, replacing the layout they held.
    pub(crate) fn lower_into(&self, params: &mut LayoutParams) {
        params.children_origin_flipped = LayoutParams::DEFAULT.children_origin_flipped;
        params.grid_rows = None;
        params.subgrid_rows = false;
        params.implicit_tracks = LayoutParams::DEFAULT.implicit_tracks;
        params.track_align = LayoutParams::DEFAULT.track_align;
        match *self {
            Layout::Overlay(Overlay { mirrored }) => {
                params.children_layout = ChildrenLayout::Free;
                params.children_origin_flipped.x = mirrored;
            }
            Layout::Sequence(Sequence { axis, gap, arrange, reverse, mirrored, lines }) => {
                params.children_layout = ChildrenLayout::Sequence { axis, arrange, spacing: gap, lines };
                params.children_origin_flipped[axis] = reverse;
                if mirrored {
                    params.children_origin_flipped.x = !params.children_origin_flipped.x;
                }
            }
            Layout::Grid(Grid { columns, rows, subgrid_rows, implicit, track_align, gap, dense, lanes, mirrored }) => {
                params.grid_rows = rows;
                params.subgrid_rows = subgrid_rows;
                params.implicit_tracks = implicit;
                params.track_align = track_align;
                params.children_layout = ChildrenLayout::Grid {
                    columns: columns.columns(),
                    spacing_x: gap.x,
                    spacing_y: gap.y,
                    main_axis: Axis::X,
                    backfill: dense,
                    lanes,
                };
                params.children_origin_flipped.x = mirrored;
            }
        }
    }
}

impl Item {
    /// Writes this part into `params`: how the parent places the node,
    /// replacing the item they held.
    pub(crate) fn lower_into(&self, params: &mut LayoutParams) {
        let default = LayoutParams::DEFAULT;
        params.position = Xy::new_symm(Pos::Start);
        params.anchor = Xy::new_symm(Anchor::Start);
        params.margin = default.margin;
        params.fill_weight = default.fill_weight;
        params.grid_span = default.grid_span;
        params.grid_start = default.grid_start;
        params.free_placement = false;
        params.free_margins = false;
        params.window_overflow = default.window_overflow;
        match *self {
            Item::Root => {}
            Item::Sequence(SequenceItem { weight, cross, margin }) => {
                // Along the sequence its position is ignored: both axes take
                // the cross placement.
                params.fill_weight = weight;
                params.position = Xy::new_symm(cross.pos);
                params.anchor = Xy::new_symm(cross.anchor);
                params.margin = margin;
            }
            Item::Grid(GridItem { start, span, place, margin }) => {
                params.grid_start = start;
                params.grid_span = span;
                params.position = Xy::new(place.x.pos, place.y.pos);
                params.anchor = Xy::new(place.x.anchor, place.y.anchor);
                params.margin = margin;
            }
            Item::Overlay(OverlayItem { place, margin, margins_move, window_overflow }) => {
                params.free_placement = true;
                params.free_margins = margins_move;
                params.position = Xy::new(place.x.pos, place.y.pos);
                params.anchor = Xy::new(place.x.anchor, place.y.anchor);
                params.margin = margin;
                params.window_overflow = window_overflow;
            }
        }
    }
}

/// The kind of layout `params` arrange their children in.
pub(crate) const fn kind_of(params: &LayoutParams) -> LayoutKind {
    match params.children_layout {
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
