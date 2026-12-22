//! A prototype of layout stored as its topology (`docs/history/STORAGE.md` §6c): what an
//! element keeps is what its position and kind do not determine.
//!
//! - **Topology:** nodes in stable slots with their links (parent, first
//!   child, next sibling) and a generation, so a handle ([`Node`]) survives
//!   edits and a removed node's handle finds nothing.
//! - **Typed nodes:** each node is of a [`Kind`], a layout combinator with
//!   its own equations (a stack folds its children along an axis; a leaf
//!   has its own size or content). A node names its declaration by an id
//!   interned per kind: nodes built alike share one, and id 0 of each kind
//!   is its default.
//! - **Attached properties:** what a child declares about its place in its
//!   parent (its alignment across a stack) means something only to the
//!   parent's kind. Children that declare nothing pay nothing: a presence
//!   bit, and an interned id for those that do.
//! - **Solved sizes:** kept only for nodes whose size is computed (a fill
//!   share, a content size); every other size follows from the node's
//!   declaration and its parent's size, and every position from its
//!   siblings' sizes, so neither is stored.
//!
//! Lengths are in units of 1/65536 px, as `declare::Lu`.
#![no_std]
extern crate alloc;
use craft_space::Paged;
#[cfg(feature = "std")]
extern crate std;

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

pub mod engine;
mod grid;
pub use grid::{MAX_LANES, MAX_TRACKS, Tracks};
use grid::{Lines, lanes, lanes_by};
mod grid_sizing;
use grid_sizing::Space;
pub mod geometry;
mod sync;
pub use sync::Split;
#[cfg(feature = "std")]
pub use sync::Owned;
pub use sync::Lock;
pub mod declare;
pub mod layout_params;

/// A length in units of 1/65536 px.
pub type Len = i64;

/// One pixel.
pub const PX: Len = 1 << 16;

/// An axis: 0 is x, 1 is y.
pub type Axis = usize;

/// How a node is sized along one axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Size {
    /// A fixed length.
    Px(Len),
    /// Along its parent's main axis, an equal share of the room its
    /// siblings leave; across it, the parent's content box.
    Fill,
    /// A fraction of its parent's content box, in units of 1/65536 (65536
    /// is all of it). Gives a parent that fits its content nothing.
    Frac(Len),
    /// Its content's size plus padding: a stack's children laid end to end
    /// along its axis and the largest across it, a leaf's content. Children
    /// that fill count as nothing.
    Fit,
    /// Its length along the other axis times a ratio, width over height in
    /// units of 1/65536: a width that is the height times it, a height that
    /// is the width over it. Counts toward its parent as a length that fits
    /// its content does. Not on both axes.
    Aspect(Len),
}

/// A length along `axis` from the length along the other, `across`, by
/// `ratio` (width over height), rounded half to even.
fn aspect(axis: Axis, across: Len, ratio: Len) -> Len {
    if axis == 0 { nearest_even(across * ratio, 1 << 16) } else if ratio > 0 { nearest_even(across << 16, ratio) } else { 0 }
}

/// Where a stack puts its children along its axis when they leave room.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Arrange {
    Start,
    Center,
    End,
    /// The room divided equally between the children, none at the edges.
    SpaceBetween,
    /// Each child an equal part of the room, half on each side.
    SpaceAround,
    /// The room divided equally between the children and the edges.
    SpaceEvenly,
}

/// Where `n` items `total` long together start in `room` arranged by
/// `arrange`, and the extra between them. `start`: where the room starts in window
/// coordinates (centering rounds there).
fn arranged(arrange: Arrange, start: Len, room: Len, total: Len, n: Len) -> (Len, Len) {
    let free = (room - total).max(0);
    match arrange {
        Arrange::Start => (0, 0),
        Arrange::Center => (centered(start, room, total), 0),
        Arrange::End => (room - total, 0),
        Arrange::SpaceBetween if n > 1 => (0, nearest_even(free, n - 1)),
        Arrange::SpaceBetween => (0, 0),
        Arrange::SpaceAround if n > 0 => { let extra = nearest_even(free, n); (nearest_even(extra, 2), extra) }
        Arrange::SpaceEvenly if n > 0 => { let extra = nearest_even(free, n + 1); (extra, extra) }
        Arrange::SpaceAround | Arrange::SpaceEvenly => (0, 0),
    }
}

/// Where a child sits across its stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

/// Where a free child's reference point is along an axis of its parent's
/// content box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum At {
    /// This far in from the start.
    Px(Len),
    /// This far in from the end (CSS `right`, `bottom`).
    FromEnd(Len),
    /// This fraction (of 65536) of the box in from the start.
    Frac(Len),
}

/// A free child's position along an axis: its reference point, and which
/// point of its own box sits there (a fraction of its length, of 65536:
/// 0 its start, 65536 its end).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub at: At,
    pub anchor: Len,
}

/// A minimum or maximum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Bound {
    /// A fixed length.
    Px(Len),
    /// The room it is given: along its parent's main axis, its share of
    /// what its siblings leave; across, the parent's content box (in a wrap,
    /// its line; in a grid, its cell; at the root, the window). A node with
    /// one along its parent's axis shares the room as one that fills does,
    /// from its own size: a `Fill` maximum caps it there at that size, a
    /// minimum floors it.
    Fill,
    /// Its min-content length: its text at its longest word, its fixed
    /// content, and its children at their min-content contributions (their
    /// own min-content where that is their minimum and they have no fixed
    /// size, else their size), with its padding.
    MinContent,
    /// A minimum that is its min-content length, except in a grid's cell,
    /// where it is none (CSS's `auto` minimum: its tracks size by content).
    Automatic,
    /// A fraction (of 65536) of the length its parent gives it, the one a
    /// [`Size::Frac`] there is of: its content box (along a stack, less the
    /// gaps; along a wrap, its room), its cell, the window at the root.
    /// What it contributes to a parent sized by its content leaves it out,
    /// as a CSS percentage against a size not known yet.
    Frac(Len),
    /// Its length along the other axis times a ratio, as [`Size::Aspect`]:
    /// a minimum only, along an axis
    /// it fits its content, applied after its maximum as any minimum.
    Aspect(Len),
}

/// What every kind declares: its size and padding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Frame {
    /// Its size along x and y.
    pub size: [Size; 2],
    /// Its padding, `[x, y]` each `[start, end]`.
    pub padding: [[Len; 2]; 2],
    /// The least and the most it may be along x and y, whatever its size
    /// rule gives: the least wins where they cross.
    pub min: [Option<Bound>; 2],
    pub max: [Option<Bound>; 2],
    /// Not shown: it and its subtree take no room and have no rectangle.
    pub hidden: bool,
    /// How its size combines with its bounds, along x and y.
    pub rule: [Rule; 2],
    /// Along x and y, whether its children are placed from its far edge
    /// (a reversed row, a right-to-left frame): its arrangement mirrored,
    /// its children's start margins their far ones.
    pub flipped: [bool; 2],
    /// Its outline, what it keeps its children inside, how it spaces them,
    /// and how its parent sees its frame ([`geometry`]).
    pub shape: geometry::Shape,
}

/// How a node's size along an axis combines with its bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Rule {
    /// Where it shares its parent's room with its own size, its weight
    /// counts in units of that size (`FillUnit::Content`): a row of
    /// capped items shrinks each in proportion to its content.
    pub content_unit: bool,
    /// Where its maximum is `Fill` and it is not along its parent's main
    /// axis, it is that maximum, floored by its minimum, whatever its size
    /// (`SizeBase::Maximum`, CSS's stretch): its size still counts toward a
    /// parent that fits its content.
    pub stretch: bool,
}

impl Frame {
    /// Fills its parent's width and fits its content's height, as
    /// craft_ui's `div`.
    pub const DEFAULT: Frame = Frame { size: [Size::Fill, Size::Fit], padding: [[0; 2]; 2], min: [None; 2], max: [None; 2], hidden: false, rule: [Rule { content_unit: false, stretch: false }; 2], flipped: [false; 2], shape: geometry::Shape::NONE };

    /// `fraction` (of 65536) of `room` (of nothing where it is negative).
    pub fn of(fraction: Len, room: Len) -> Len {
        nearest_even(room.max(0) * fraction, 1 << 16)
    }

    /// `length` within its fixed bounds along `axis` (its `Fill` bounds
    /// left out).
    pub fn bound(&self, axis: Axis, length: Len) -> Len {
        let length = self.px_max(axis).map_or(length, |max| length.min(max));
        self.px_min(axis).map_or(length, |min| length.max(min))
    }

    /// `length` within its bounds along `axis`, a `Fill` bound being
    /// `room` and a fraction of `whole` (an aspect minimum left out: it
    /// reads its other length).
    pub fn clamp_in(&self, axis: Axis, length: Len, room: Len, whole: Len) -> Len {
        let resolve = |b: Bound| match b { Bound::Px(v) => v, Bound::Frac(f) => Frame::of(f, whole), Bound::Fill | Bound::MinContent | Bound::Automatic => room, Bound::Aspect(_) => Len::MIN };
        let length = self.max[axis].map_or(length, |max| length.min(resolve(max)));
        self.min[axis].map_or(length, |min| length.max(resolve(min)))
    }

    /// `length` within its bounds along `axis`, a `Fill` bound being `room`
    /// (a fraction, of `room` too; an aspect minimum left out).
    pub fn clamp(&self, axis: Axis, length: Len, room: Len) -> Len {
        let resolve = |b: Bound| match b { Bound::Px(v) => v, Bound::Frac(f) => Frame::of(f, room), Bound::Fill | Bound::MinContent | Bound::Automatic => room, Bound::Aspect(_) => Len::MIN };
        let length = self.max[axis].map_or(length, |max| length.min(resolve(max)));
        self.min[axis].map_or(length, |min| length.max(resolve(min)))
    }

    /// Its fixed minimum along `axis`.
    pub fn px_min(&self, axis: Axis) -> Option<Len> {
        match self.min[axis] { Some(Bound::Px(v)) => Some(v), _ => None }
    }

    /// Its fixed maximum along `axis`.
    pub fn px_max(&self, axis: Axis) -> Option<Len> {
        match self.max[axis] { Some(Bound::Px(v)) => Some(v), _ => None }
    }

    /// Whether a bound along `axis` is its min-content length.
    pub fn min_content_bounded(&self, axis: Axis) -> bool {
        matches!(self.min[axis], Some(Bound::MinContent | Bound::Automatic)) || matches!(self.max[axis], Some(Bound::MinContent | Bound::Automatic))
    }

    /// Whether a bound along `axis` is a fraction of what it is given.
    pub fn frac_bounded(&self, axis: Axis) -> bool {
        matches!(self.min[axis], Some(Bound::Frac(_))) || matches!(self.max[axis], Some(Bound::Frac(_)))
    }

    /// Whether a bound along `axis` is the room it is given.
    pub fn fill_bounded(&self, axis: Axis) -> bool {
        self.min[axis] == Some(Bound::Fill) || self.max[axis] == Some(Bound::Fill)
    }

    /// Whether it takes part in sharing its parent's room along `axis`: it
    /// fills there, or is bounded by the room.
    pub fn fills(&self, axis: Axis) -> bool {
        self.size[axis] == Size::Fill || self.fill_bounded(axis)
    }
}

/// A stack: its children laid along an axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Stack {
    pub frame: Frame,
    /// The axis its children are laid along.
    pub axis: Axis,
    /// Between consecutive children.
    pub gap: Len,
    pub arrange: Arrange,
    /// Whether its children wrap into lines no longer than its content
    /// box, and the gap between lines. Lines are greedy, each as thick as
    /// its thickest child.
    pub wrap: Option<Len>,
    /// In a wrap, how its lines are arranged across it in the room they
    /// leave (CSS's `align-content`); placement only.
    pub line_align: Arrange,
    /// In a wrap, whether its lines share the room they leave across it,
    /// each growing by an equal part, before `line_align`; placement only:
    /// what a line holds is not resized.
    pub line_stretch: bool,
    /// In a wrap, whether its lines break at the narrowest length that
    /// keeps their count (CSS's `text-wrap: balance`, for its children).
    pub balance: bool,
    /// In a wrap of several lines, how its last line is arranged along it,
    /// where not as the others (`arrange`); placement only.
    pub last_line: Option<Arrange>,
}

impl Stack {
    /// A column, as craft_ui's `div`.
    pub const DEFAULT: Stack = Stack { frame: Frame::DEFAULT, axis: 1, gap: 0, arrange: Arrange::Start, wrap: None, line_align: Arrange::Start, line_stretch: false, balance: false, last_line: None };
}

/// A leaf: a box with no children, sized by its frame or its content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Leaf {
    pub frame: Frame,
    /// Fixed content (as a text that does not wrap): its size.
    pub content: Option<[Len; 2]>,
}

impl Leaf {
    pub const DEFAULT: Leaf = Leaf { frame: Frame::DEFAULT, content: None };
}

/// A text that wraps: words broken greedily into lines no wider than its
/// content box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Text {
    pub frame: Frame,
    /// The height of a line.
    pub line: Len,
    /// The width of a space between words.
    pub space: Len,
}

impl Text {
    pub const DEFAULT: Text = Text { frame: Frame::DEFAULT, line: 14 * PX, space: 4 * PX };
}

/// A track of a grid's template: a column, or a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Track {
    /// A fixed width.
    Px(Len),
    /// A share, by weight, of what the fixed tracks and gaps leave.
    Fr(u32),
    /// As wide as its widest item (CSS `max-content`).
    Content,
}

/// A grid: its children one per cell, in order, `columns` to a row (or
/// where their [`Item`]s place them: from a given column or row, over as
/// many as they span). Its columns follow its template when it has one,
/// else share its content box equally; its rows follow its row template,
/// or its parent's rows it spans (`subgrid_rows`), else share it equally.
///
/// With `fill`, as many columns as fit tracks that wide (CSS
/// `repeat(auto-fill, …)`), however many `columns` says; with `fit` too,
/// no more than its items span (`auto-fit`). With `lanes`, its rows are
/// lanes (masonry, CSS `grid-lanes`): each item, in order, under the
/// columns it spans that end highest, the earliest on a tie, at its own
/// height.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Grid {
    pub frame: Frame,
    /// Its columns where it has no template and does not `fill`.
    pub columns: u32,
    /// Between columns and between rows.
    pub gap: [Len; 2],
    /// Its columns.
    pub template: Option<Tracks>,
    /// Its rows (CSS `grid-template-rows`): fixed and flexible tracks; rows
    /// past them are empty. Its rows' extent where it fits its content,
    /// with `subgrid_rows` too.
    pub rows: Option<Tracks>,
    /// Its rows are its parent grid's it spans, with the parent's gap
    /// (CSS `grid-template-rows: subgrid`); where the parent has no row
    /// template, as many equal rows as it spans, at most [`MAX_TRACKS`].
    pub subgrid_rows: bool,
    /// Columns as many as fit this wide (no template).
    pub fill: Option<Len>,
    /// With `fill`: no more columns than its items span.
    pub fit: bool,
    /// Its items in lanes: each in the columns it spans that end highest,
    /// stacked down them at its own height. Over a template, an item is as
    /// wide as the tracks of its lanes (its lane read from the heights of
    /// the items before it); its template has no content tracks.
    pub lanes: bool,
}

/// How many columns `track` wide, `gap` apart, fit in `inner`: at least
/// one, the quotient rounded to a unit before its floor.
fn fill_columns(inner: Len, track: Len, gap: Len) -> u32 {
    let step = track + gap;
    if step <= 0 { return 1; }
    let quotient = nearest_even((inner.max(0) + gap) * PX, step);
    quotient.div_euclid(PX).clamp(1, u32::MAX as Len) as u32
}

impl Grid {
    pub const DEFAULT: Grid = Grid { frame: Frame::DEFAULT, columns: 2, gap: [0; 2], template: None, rows: None, subgrid_rows: false, fill: None, fit: false, lanes: false };

    /// Whether its columns or its rows read more than its declaration:
    /// columns its width, lanes its items' heights.
    fn uneven(&self) -> bool { self.fill.is_some() || self.lanes }

    /// Whether its lanes are its template's tracks: unequal lanes, each
    /// item's width read from where the items before it end.
    fn template_lanes(&self) -> bool { self.lanes && self.template.is_some() }

    /// How many columns it has: its template's, else `columns` (at least
    /// one).
    pub fn column_count(&self) -> usize {
        self.template.map_or(self.columns.max(1) as usize, |t| t.len())
    }

    /// How many equal tracks it has along `axis` for `items` items each in
    /// the next cell: its columns, or the rows they fill (at least one).
    fn even_tracks(&self, axis: Axis, items: usize) -> usize {
        let columns = self.column_count();
        if axis == 0 { columns } else { items.div_ceil(columns).max(1) }
    }

    /// Whether its tracks along `axis` are even and as many as its
    /// columns or rows of items: no template, no rows of another's.
    fn even_along(&self, axis: Axis) -> bool {
        if axis == 0 { self.template.is_none() } else { self.lanes || (self.rows.is_none() && !self.subgrid_rows) }
    }
}

/// A node's declaration, by kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decl {
    Stack(Stack),
    Leaf(Leaf),
    Text(Text),
    Grid(Grid),
}

/// What a child declares about its place in its parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Item {
    /// Along x and y: across a stack (its cross axis; the main axis is
    /// the stack's arrangement), in a grid cell (both), across a wrap's
    /// line.
    pub align: [Align; 2],
    /// Its weight where it shares its parent's room along the parent's
    /// axis, in units of 1/65536 (65536 is one share).
    pub fill_weight: Len,
    /// Space outside its box along x and y, `[start, end]` each (may be
    /// negative): its parent reads its outer length, its length and these;
    /// it fills what room its margins leave and is placed past its start
    /// margin.
    pub margin: [[Len; 2]; 2],
    /// Placed freely in its parent's content box, out of its flow: by its
    /// alignment on both axes, filling that box less its margins; its
    /// parent's content and its siblings do not read it.
    pub free: bool,
    /// Placed freely, its margins move it, as CSS's absolutely positioned
    /// box: from its start the start margin pushes it in, from its end the
    /// end margin pulls it back, centered both by half.
    pub free_margins: bool,
    /// Placed freely, where it is along x and y instead of by its
    /// alignment.
    pub place: [Option<Place>; 2],
    /// In a grid, how many columns and rows it spans (0 is 1).
    pub span: [u16; 2],
    /// In a grid, its first column and row, from 1 (CSS `grid-column-start`,
    /// `grid-row-start`); 0 where it is placed in order.
    pub start: [u16; 2],
}

impl Item {
    /// Whether it asks a grid for more than the next cell: it spans more
    /// than one track, or says where it starts.
    fn placed(&self) -> bool { self.span[0] > 1 || self.span[1] > 1 || self.start != [0; 2] }
}

impl Default for Item {
    fn default() -> Self { Item { align: [Align::Start; 2], fill_weight: PX, margin: [[0; 2]; 2], free: false, free_margins: false, place: [None; 2], span: [1; 2], start: [0; 2] } }
}

/// A node to build: its declaration and its place in its parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    pub decl: Decl,
    pub item: Item,
}

impl From<Decl> for Spec {
    fn from(decl: Decl) -> Self { Spec { decl, item: Item::default() } }
}

impl From<Stack> for Spec {
    fn from(stack: Stack) -> Self { Decl::Stack(stack).into() }
}

impl From<Leaf> for Spec {
    fn from(leaf: Leaf) -> Self { Decl::Leaf(leaf).into() }
}

impl From<Text> for Spec {
    fn from(text: Text) -> Self { Decl::Text(text).into() }
}

impl From<Grid> for Spec {
    fn from(grid: Grid) -> Self { Decl::Grid(grid).into() }
}

/// One step of a text's staircase: from wrap width `from` on, until the
/// next step, the text breaks into `lines` lines, the widest `widest`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub from: Len,
    pub lines: u32,
    pub widest: Len,
}

/// The lines of `words` broken greedily at `wrap`: each line takes words
/// while they fit, a word too wide alone on its own. Their count and the
/// widest; and the least wrap width at which some line would take one more
/// word (`Len::MAX` when it is one line).
pub fn break_lines(words: &[Len], space: Len, wrap: Len) -> (u32, Len, Len) {
    let (mut lines, mut widest, mut next) = (0u32, 0, Len::MAX);
    let mut width: Option<Len> = None;
    for &word in words {
        match width {
            Some(w) if w + space + word <= wrap => width = Some(w + space + word),
            Some(w) => {
                widest = widest.max(w);
                next = next.min(w + space + word);
                lines += 1;
                width = Some(word);
            }
            None => width = Some(word),
        }
    }
    if let Some(w) = width {
        widest = widest.max(w);
        lines += 1;
    }
    (lines, widest, next)
}

/// The staircase of `words`: every way greedy breaking breaks them, from
/// wrap width 0 to one line, each with the least width at which it holds.
/// The measurement of the text as a function of its wrap width, kept once
/// (`docs/history/STORAGE.md` §6b): no width needs remembering.
pub fn staircase(words: &[Len], space: Len) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut wrap = 0;
    loop {
        let (lines, widest, next) = break_lines(words, space, wrap);
        if steps.last().is_none_or(|last: &Step| last.lines != lines || last.widest != widest) {
            steps.push(Step { from: wrap, lines, widest });
        }
        if next == Len::MAX { break; }
        wrap = next;
    }
    steps
}

/// One step of a shaped text's staircase: from wrap width `from` on,
/// until the next step's, the text is `width` wide (its widest line) and
/// `height` high. A text measured by its caller (shaped, in lines of its
/// own heights) is given as these steps, from width 0 up, the last holding
/// from there on (one line): a function of its wrap width kept once, as a
/// text of words keeps its [`staircase`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shaped {
    pub from: Len,
    pub width: Len,
    pub height: Len,
}

/// The staircase of a text broken by `measure`: at a wrap width, its widest
/// line, its height and the least wrap width at which it breaks otherwise
/// (`Len::MAX` when none: it is one line), as [`break_lines`] gives. From
/// width 0 up, one measurement per step.
pub fn shape(mut measure: impl FnMut(Len) -> (Len, Len, Len)) -> Vec<Shaped> {
    let mut steps: Vec<Shaped> = Vec::new();
    let mut wrap = 0;
    loop {
        let (width, height, next) = measure(wrap);
        if steps.last().is_none_or(|last| last.width != width || last.height != height) {
            steps.push(Shaped { from: wrap, width, height });
        }
        if next == Len::MAX || next <= wrap { break; }
        wrap = next;
    }
    steps
}

/// The staircase of a text measured by `measure` at a wrap width (`None`:
/// unbounded), where it breaks greedily: each result holds from some width
/// on up to where the next begins. Each step is found by bisection, so a
/// measure that gives only sizes serves; `None` past `limit` steps (a text
/// that scales with its room, say, is no staircase).
pub fn shape_sized(limit: usize, mut measure: impl FnMut(Option<Len>) -> [Len; 2]) -> Option<Vec<Shaped>> {
    let mut down: Vec<Shaped> = Vec::new();
    let mut value = measure(None);
    let mut hi = value[0].max(0);
    // Wider than one line still breaks: the unbounded result holds above.
    let at = measure(Some(hi));
    if at != value {
        down.push(Shaped { from: hi + 1, width: value[0], height: value[1] });
        value = at;
    }
    let narrowest = measure(Some(0));
    loop {
        if down.len() > limit { return None; }
        if hi == 0 || narrowest == value {
            down.push(Shaped { from: 0, width: value[0], height: value[1] });
            break;
        }
        // Greedy breaking holds a result from its widest line with more
        // than one word on up: most often its widest, tried first.
        if value[0] > 0 && value[0] < hi && measure(Some(value[0])) == value { hi = value[0]; }
        if measure(Some(hi - 1)) != value {
            down.push(Shaped { from: hi, width: value[0], height: value[1] });
            value = measure(Some(hi - 1));
            hi -= 1;
            continue;
        }
        // The least width giving `value`: `top` gives it, `lo` not.
        let (mut lo, mut top) = (0, hi);
        while top - lo > 1 {
            let mid = lo + (top - lo) / 2;
            if measure(Some(mid)) == value { top = mid } else { lo = mid }
        }
        down.push(Shaped { from: top, width: value[0], height: value[1] });
        value = measure(Some(lo));
        hi = lo;
    }
    down.reverse();
    Some(down)
}

/// `edge` snapped to the device pixel grid at `scale` device pixels per
/// pixel (of 65536), as a published edge is snapped: to the device
/// pixel it lands on (ties away from zero), back in units (half to even).
/// Each edge alone: snapping is a pass over the rectangles a walk gives.
pub fn snap_edge(edge: Len, scale: Len) -> Len {
    if scale <= 0 { return edge; }
    let (per_px, per_one) = (1i128 << 16, 1i128 << 16);
    let product = edge as i128 * scale as i128;
    let denominator = per_px * per_one;
    let pixel = (product.unsigned_abs() + denominator as u128 / 2) / denominator as u128;
    let pixel = if product < 0 { -(pixel as i128) } else { pixel as i128 };
    let numerator = pixel * per_px * per_one;
    let s = scale as i128;
    let (q, r) = (numerator.div_euclid(s), numerator.rem_euclid(s));
    let q = if 2 * r > s || (2 * r == s && q % 2 != 0) { q + 1 } else { q };
    q.clamp(-(i64::MAX as i128 - 1), i64::MAX as i128 - 1) as Len
}

/// Interned values of one type; id 0 is the default.
struct Table<T> {
    list: Vec<T>,
    ids: BTreeMap<T, u32>,
}

impl<T: Ord + Copy> Table<T> {
    fn new(default: T) -> Self {
        let mut ids = BTreeMap::new();
        ids.insert(default, 0);
        Table { list: alloc::vec![default], ids }
    }

    fn intern(&mut self, value: T) -> u32 {
        if let Some(&id) = self.ids.get(&value) {
            return id;
        }
        let id = self.list.len() as u32;
        self.list.push(value);
        self.ids.insert(value, id);
        id
    }
}

/// One bit per node.
#[derive(Default)]
struct Plane {
    words: Vec<u64>,
}

impl Plane {
    fn with_len(n: usize) -> Self {
        Plane { words: alloc::vec![0; n.div_ceil(64)] }
    }

    fn set(&mut self, i: usize) {
        self.words[i / 64] |= 1 << (i % 64);
    }

    fn get(&self, i: usize) -> bool {
        self.words.get(i / 64).is_some_and(|word| word >> (i % 64) & 1 != 0)
    }
}

/// Which slots keep a solved length along one axis, and the lengths, by
/// slot: a slot that starts or stops keeping one moves nothing.
#[derive(Default)]
struct Kept {
    words: Vec<u64>,
    /// Each slot's length, where it keeps one (stale elsewhere).
    lengths: Vec<Len>,
    /// How many slots keep one.
    count: usize,
}

impl Kept {
    /// Kept lengths from `kept` (slots in increasing order, with lengths),
    /// over `n` slots.
    fn build(n: usize, kept: impl IntoIterator<Item = (usize, Len)>) -> Self {
        let mut out = Kept::default();
        out.cover(n);
        for (s, length) in kept {
            out.words[s / 64] |= 1 << (s % 64);
            out.lengths[s] = length;
            out.count += 1;
        }
        out
    }

    /// Whether it has room for `n` slots.
    fn covers(&self, n: usize) -> bool {
        self.lengths.len() >= n
    }

    /// Room for `n` slots (none kept past the old room).
    fn cover(&mut self, n: usize) {
        if self.lengths.len() >= n { return; }
        self.words.resize(n.div_ceil(64), 0);
        self.lengths.resize(n, 0);
    }

    fn get(&self, i: usize) -> bool {
        self.words.get(i / 64).is_some_and(|word| word >> (i % 64) & 1 != 0)
    }

    /// Slot `i`'s kept length; it keeps one.
    fn length(&self, i: usize) -> Len {
        debug_assert!(self.get(i), "slot {i} keeps a length");
        self.lengths[i]
    }

    /// Slot `i`'s kept length, if it keeps one.
    fn length_of(&self, i: usize) -> Option<Len> {
        self.get(i).then(|| self.lengths[i])
    }

    /// Writes slot `i`'s length, where it keeps one.
    fn write(&mut self, i: usize, length: Len) {
        if self.get(i) { self.lengths[i] = length; }
    }

    /// Slot `i` starts (with `length`) or stops keeping a length.
    fn flip(&mut self, i: usize, on: bool, length: Len) {
        if self.get(i) == on { if on { self.write(i, length); } return; }
        if on {
            self.words[i / 64] |= 1 << (i % 64);
            self.lengths[i] = length;
            self.count += 1;
        } else {
            self.words[i / 64] &= !(1 << (i % 64));
            self.count -= 1;
        }
    }

    /// How many slots keep a length.
    fn count(&self) -> usize {
        self.count
    }
}

/// A node's kind, a byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Stack = 0,
    Leaf = 1,
    Text = 2,
    Grid = 4,
    /// A free slot.
    Free = 3,
}

/// A node: its slot and the slot's generation when it was made. A handle to
/// a removed node finds nothing, even after its slot is reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Node {
    slot: u32,
    generation: u32,
}

impl Node {
    /// Its slot: an index below the tree's slot count, stable while it lives.
    pub fn slot(self) -> usize { self.slot as usize }
}

/// A fact a slot's declarations and links decide (`Tree::facts`).
#[derive(Clone, Copy)]
enum Fact { DerivedX = 0, DerivedY = 1, Hidden = 2 }

/// No pure min-content kept (`Tree::pure_mins`).
const NO_MIN: Len = Len::MIN;
/// No link.
const NONE: u32 = u32::MAX;

/// A text measured by its caller as a solve asks: its widest line and its
/// height wrapped at `wrap` (`None`: unbounded). A function of the wrap
/// width, as a [`staircase`] is, but none is made: a solve measures it at
/// the widths it reads alone (a long paragraph has a step at nearly every
/// width, and is laid out at one). It must give the same size for the
/// same width until it is replaced ([`Tree::set_measure`]). Wrapped at
/// its unbounded width or wider, it is as unbounded (a line that fits is
/// not broken): a solve reads that answer again there.
pub trait Measure {
    fn measure(&self, wrap: Option<Len>) -> (Len, Len);
    /// Its widest unbreakable run: its width wrapped at nothing.
    fn min_width(&self) -> Len { self.measure(Some(0)).0 }
    /// Whether any thread may measure it: `false` for a measure that reads
    /// what only the solve's own thread holds (a text kept in a thread's
    /// state). A solve on several threads measures such a text on its own
    /// thread, or where a worker would, runs that rule again there.
    fn any_thread(&self) -> bool { true }
}

/// A text's measure, shared with the threads a solve runs on.
pub type Measurer = alloc::sync::Arc<dyn Measure + Send + Sync>;

/// A measured text's measure, and its last answers: (wrap, width,
/// height), the wrap `UNBOUNDED` for `None` and `NO_WRAP` where none.
struct Measured {
    measure: Measurer,
    /// Whether any thread may measure it (`Measure::any_thread`).
    any_thread: bool,
    answers: Lock<Answers>,
}

/// A measure's last answers: (wrap, width, height) each; the entry the next
/// new answer takes (`turn`); its size unbounded and its widest unbreakable
/// run, once measured (`UNKNOWN` before: a length is never negative).
#[derive(Clone, Copy)]
struct Answers { seen: [(Len, Len, Len); 3], turn: u8, unbounded: (Len, Len), min_width: Len }

const UNKNOWN: Len = -1;

const UNBOUNDED: Len = -1;
const NO_WRAP: Len = -2;

impl Measured {
    fn new(measure: Measurer) -> Measured {
        let any_thread = measure.any_thread();
        Measured { measure, any_thread, answers: Lock::new(Answers { seen: [(NO_WRAP, 0, 0); 3], turn: 0, unbounded: (UNKNOWN, UNKNOWN), min_width: UNKNOWN }) }
    }

    /// Whether this thread may not measure it: a worker, and the measure
    /// bound to the solve's thread. Marks the rule as missed.
    fn refused(&self) -> bool {
        let refused = !self.any_thread && sync::on_worker();
        if refused { sync::miss(); }

        refused
    }

    fn size(&self, wrap: Option<Len>) -> (Len, Len) {
        let key = wrap.map_or(UNBOUNDED, |w| w.max(0));
        let answers = self.answers.get();
        // No narrower than its unbounded width: as unbounded.
        if let (w, h) = answers.unbounded && w != UNKNOWN && (key == UNBOUNDED || key >= w) {
            debug_assert!(key == UNBOUNDED || !self.any_thread && sync::on_worker() || self.measure.measure(Some(key)) == (w, h), "a text wrapped at {key}, no narrower than its width {w}, measures as unbounded");
            return (w, h);
        }
        if let Some(&(_, w, h)) = answers.seen.iter().find(|e| e.0 == key) { return (w, h); }
        if self.refused() { return (0, 0); }
        if key == UNBOUNDED {
            let size = self.measure.measure(None);
            self.answers.with(|a| a.unbounded = size);
            return size;
        }
        let (w, h) = self.measure.measure(wrap.map(|w| w.max(0)));
        self.answers.with(|a| {
            a.seen[a.turn as usize] = (key, w, h);
            a.turn = (a.turn + 1) % 3;
        });
        (w, h)
    }

    fn min_width(&self) -> Len {
        let known = self.answers.get().min_width;
        if known != UNKNOWN { return known; }
        if self.refused() { return 0; }
        let w = self.measure.min_width();
        debug_assert_eq!(w, self.measure.measure(Some(0)).0, "a text's widest run is its width wrapped at nothing");
        self.answers.with(|a| a.min_width = w);
        w
    }
}

/// A text node's record: its declaration and where its words are (or,
/// shaped, its steps: three numbers each).
#[derive(Clone, Copy)]
struct TextNode {
    decl: u32,
    words: u32,
    count: u32,
    shaped: bool,
}

/// A tree of typed nodes in stable slots.
///
/// Each slot keeps its links (parent, first child, next sibling), its kind,
/// a payload (its declaration's id in its kind's table, or its text record)
/// and a generation. A child's attached [`Item`], when it declares one, is
/// in a sorted list; lengths a solve computes are kept per axis, packed by
/// slot behind a presence plane.
/// What a container's shown children declare, by axis: how many, how many
/// fill, how many are fractions.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Summary {
    count: u32,
    /// Shown children placed freely (not in `count`).
    free: u32,
    fill: [u32; 2],
    frac: [u32; 2],
    /// Shown children in flow that span or are placed in a grid
    /// ([`Item::placed`]).
    placed: u32,
    /// Shown children, in flow or not, transformed with a size that reads
    /// this one's content box (`Tree::reads_room`): given their footprints
    /// from it on both axes.
    reads_room: u32,
}

impl Summary {
    /// Counts a child of `frame` and `item` in (`by` 1) or out (`by` -1),
    /// where shown.
    fn count(&mut self, frame: &Frame, item: &Item, by: i32) {
        if frame.hidden { return; }
        if matches!(frame.shape.turn, geometry::Turn::Linear(_)) && frame.size == [Size::Fit; 2] { self.reads_room = self.reads_room.wrapping_add_signed(by); }
        if item.free { self.free = self.free.wrapping_add_signed(by); return; }
        self.count = self.count.wrapping_add_signed(by);
        if item.placed() { self.placed = self.placed.wrapping_add_signed(by); }
        for axis in 0..2 {
            if frame.fills(axis) { self.fill[axis] = self.fill[axis].wrapping_add_signed(by); }
            // A fraction, or bounded by one: it follows the room.
            if matches!(frame.size[axis], Size::Frac(_)) || frame.frac_bounded(axis) { self.frac[axis] = self.frac[axis].wrapping_add_signed(by); }
        }
    }
}

/// A grid's shown items in flow placed (`Tree::grid_plan`): each one, in
/// order, with its first column and row and its spans (at least one); and
/// how many rows they take.
struct Plan {
    items: Vec<u32>,
    cells: Vec<[usize; 2]>,
    spans: Vec<[u16; 2]>,
    rows: usize,
}

/// What a walk does after a node's visit ([`Tree::walk_steps`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WalkStep {
    /// Its children are walked.
    Enter,
    /// They are not.
    Skip,
    /// Neither they nor its later siblings are (in a wrap or grid, as
    /// `Skip`).
    Rest,
}

/// How many children make a container wide: its [`Summary`] is kept. For
/// tests, which set it to 0 to keep one for every container.
#[doc(hidden)]
pub static WIDE: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(16);

/// What a share fills and drops, kept for the next.
type ShareBuf = (Vec<(usize, Option<Len>, Option<Len>)>, Vec<(Len, Len, Len)>);

#[cfg(feature = "std")]
std::thread_local! {
    /// A thread's lists a broadcast or a share fills and drops.
    static KIDS: core::cell::Cell<Vec<u32>> = const { core::cell::Cell::new(Vec::new()) };
    static SHARE: core::cell::Cell<ShareBuf> = const { core::cell::Cell::new((Vec::new(), Vec::new())) };
}

/// Min-content lengths by slot and axis, read and kept by whichever thread
/// folds (a slot's by the thread folding it): a length a slot, and the
/// slots kept (`set`, for clearing in what they hold).
#[derive(Default)]
struct Mins { vals: [Vec<core::sync::atomic::AtomicI64>; 2], set: Vec<core::sync::atomic::AtomicU64> }

impl Mins {
    #[inline]
    fn get(&self, s: u32, axis: Axis) -> Option<Len> {
        self.vals[axis].get(s as usize).map(|v| v.load(core::sync::atomic::Ordering::Relaxed)).filter(|&v| v != SlotLens::UNSET)
    }
    /// The set ones marked in a bitmap (bit `2s + axis`), not listed under
    /// a lock: threads folding apart insert at once.
    fn insert(&self, s: u32, axis: Axis, v: Len) {
        let Some(at) = self.vals[axis].get(s as usize) else { return };
        if at.swap(v, core::sync::atomic::Ordering::Relaxed) == SlotLens::UNSET {
            let bit = 2 * s as usize + axis;
            self.set[bit / 64].fetch_or(1 << (bit % 64), core::sync::atomic::Ordering::Relaxed);
        }
    }
    fn grow(&mut self) {
        for vals in &mut self.vals { vals.push(core::sync::atomic::AtomicI64::new(SlotLens::UNSET)); }
        let bits = 2 * self.vals[0].len();
        if self.set.len() * 64 < bits { self.set.push(core::sync::atomic::AtomicU64::new(0)); }
    }
    fn clear(&mut self) {
        for (w, word) in self.set.iter_mut().enumerate() {
            let mut bits = core::mem::take(word.get_mut());
            while bits != 0 {
                let bit = w * 64 + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                *self.vals[bit % 2][bit / 2].get_mut() = SlotLens::UNSET;
            }
        }
    }
}

/// Lengths by slot, few or many: dense, with the slots set listed, so a
/// lookup indexes and a clearing costs what was set.
#[derive(Default)]
struct SlotLens { vals: Vec<Len>, set: Vec<u32> }

impl SlotLens {
    /// What no slot holds.
    const UNSET: Len = Len::MIN;
    #[inline]
    fn get(&self, s: u32) -> Option<Len> { self.vals.get(s as usize).copied().filter(|&v| v != Self::UNSET) }
    fn insert(&mut self, s: u32, v: Len) {
        debug_assert!(v != Self::UNSET, "a length");
        let i = s as usize;
        if self.vals.len() <= i { self.vals.resize(i + 1, Self::UNSET); }
        if self.vals[i] == Self::UNSET { self.set.push(s); }
        self.vals[i] = v;
    }
    fn clear(&mut self) {
        for &s in &self.set { if let Some(v) = self.vals.get_mut(s as usize) { *v = Self::UNSET; } }
        self.set.clear();
    }
}

pub struct Tree {
    parent: Vec<u32>,
    /// A node's last child; the children are a ring through `next`, the
    /// last's `next` the first: appending and prepending take no walk.
    last: Vec<u32>,
    next: Vec<u32>,
    /// Links read from its user's space instead (`share_links`): the
    /// children's order is the space's, `last` and `next` stay empty, and
    /// `parent` is where it last counted each node (its summaries').
    shared: Option<alloc::sync::Arc<craft_space::Space>>,
    kind: Vec<Kind>,
    payload: Vec<u32>,
    generation: Vec<u32>,
    free: Vec<u32>,
    stacks: Table<Stack>,
    leaves: Table<Leaf>,
    text_table: Table<Text>,
    grids: Table<Grid>,
    /// Text nodes' records, by payload; freed ones listed.
    texts: Paged<TextNode>,
    free_texts: Vec<u32>,
    /// The measured texts' measures ([`Measure`]), by text record: where
    /// one is, it gives the text's size (its words and steps are not read).
    measures: Paged<Option<Measured>>,
    /// The texts' words (widths, units of 1/65536 px): their content, from
    /// which lines are broken when a solve asks, nothing derived kept.
    words: Vec<u32>,
    /// Each slot's [`Item`] id (0, the default, past the end).
    items: Vec<u32>,
    /// Each slot's frame id: its declaration's frame, kept beside it so a
    /// read is one index (`Tree::frame`).
    frame_ids: Vec<u32>,
    frame_table: Table<Frame>,
    /// Each interned declaration's frame id, by table (stacks, leaves,
    /// grids, texts) and declaration id (`u32::MAX`: not yet interned).
    decl_frames: [Vec<u32>; 4],
    /// Bumped by every edit to the tree's shape or declarations (a link, a
    /// frame, an item): what `facts` holds was read at one shape.
    shape: u64,
    /// By slot, facts its declarations and links alone decide, read when
    /// first asked at the tree's shape: `shape << 6` and, per fact
    /// ([`Fact`]), a bit for known and one for its value.
    facts: Vec<core::sync::atomic::AtomicU64>,
    item_table: Table<Item>,
    /// Along each axis, which slots keep a solved length, and the lengths,
    /// packed by slot.
    kept: [Kept; 2],
    /// Along each axis, the contents of the slots that keep one beside
    /// their length ([`engine::Graph::keeps_content`]).
    contents: [SlotLens; 2],
    /// The min-content lengths read in this solve, by slot and axis: each
    /// folded with its node, or read from the kept lengths where its
    /// subtree did not change ([`Bound::MinContent`]).
    min_contents: Mins,
    /// The min-content tables of the hypothetical layouts in progress
    /// (`hypothetical`), innermost last: their own, the solve's set aside.
    /// Only the solve's thread lays one out.
    hypotheticals: Lock<Vec<[SlotLens; 2]>>,
    in_hypothetical: core::sync::atomic::AtomicUsize,
    /// The min-content lengths that read no solved length (its subtree's
    /// declarations and texts alone), by slot and axis (`NO_MIN`: none):
    /// kept across solves, each dropped with an edit in its subtree.
    pure_mins: Vec<[core::sync::atomic::AtomicI64; 2]>,
    /// The window of the last solve.
    window: [Len; 2],
    /// Whether a solve has published the kept lengths.
    solved: bool,
    /// Slots edited since the last solve: each changed what its parent
    /// lays out.
    dirty: Vec<u32>,
    /// Items whose placement changed without affecting any length. A
    /// rectangle walk still needs to start at their parent.
    repositioned: Vec<u32>,
    /// Of those, the ones whose declaration or place changed (not only their
    /// words): what their parent had from them cannot be told again. Sorted
    /// while a solve runs.
    reframed: Vec<u32>,
    /// Of the reframed slots, those added since the last solve (sorted
    /// with them): their parent read nothing of them before, so a stack
    /// folds them in as new contributions (`fold_changed`).
    added: Vec<u32>,
    /// Of `dirty`, slots whose children came or went (or moved among
    /// them) while their declaration stood: folded and given out to their
    /// children again from every child, but their room stands, so what
    /// follows it is compared, not reported (`engine::Scratch::relinked`).
    relinked: Vec<u32>,
    /// Roots of subtrees hidden since the last solve: below them a slot
    /// can stop keeping a length without being laid out (`keep`).
    rekeep: Vec<u32>,
    /// Slots freed since the last solve: they keep no length (`keep`).
    freed: Vec<u32>,
    /// Whether its user numbers the nodes (`numbered`): each node made goes
    /// in the slot named (`number_next`), and freed slots are not listed.
    numbered: bool,
    /// The slot the next node made goes in.
    next_slot: Option<u32>,
    /// What the shown children of a wide container declare (`WIDE` or more
    /// children), so a solve after an edit need not read every one: made
    /// when first asked, then kept exact by every edit.
    wide: Lock<BTreeMap<u32, Summary>>,
    /// By slot, whether `wide` holds its summary: read without the lock,
    /// which only wide containers' summaries take.
    is_wide: Vec<core::sync::atomic::AtomicBool>,
    /// How many interned stacks were looked at for a wrap, and whether one
    /// wraps (`any_wrap`; the table only grows).
    wraps_seen: core::sync::atomic::AtomicUsize,
    /// How many interned grids were looked at for lanes over a template.
    lane_grids_seen: core::sync::atomic::AtomicUsize,
    any_wrap: core::sync::atomic::AtomicBool,
    /// Lists a broadcast or a share fills and drops, kept for the next
    /// (taken while in use: a call within one makes its own).
    #[cfg(not(feature = "std"))]
    kids_buf: Lock<Vec<u32>>,
    #[cfg(not(feature = "std"))]
    share_buf: Lock<ShareBuf>,
    /// The engine's tables, kept from one incremental solve to the next (an
    /// edit's are small; a full solve's are dropped).
    scratch: Option<alloc::boxed::Box<engine::Scratch>>,
    /// The slots the last incremental solve laid out (`reached`).
    reached: Vec<u32>,
    /// The threads a solve splits its wide levels over, and the fewest
    /// slots a run of one takes (`set_split`).
    #[cfg(feature = "std")]
    split: Option<(alloc::sync::Arc<dyn Split>, usize)>,
}

/// A box that fits `others` and the `fractions` of itself (each child's
/// fraction and frame, whose bounds clamp it), solved
/// from an estimate of nothing, each fraction its bounds change at the
/// estimate counts as that bound and the rest are free; the next estimate
/// is the fixed part over what the free fractions leave (the fixed part
/// alone when they leave less than 1/1000); until it moves by at most one
/// part in 65,536, or 64 steps.
fn fit_fractions(others: Len, fractions: &[(Len, u32)], bound: &dyn Fn(u32, Len) -> Len) -> Len {
    let mut estimate: Len = 0;
    for _ in 0..64 {
        let (mut fixed, mut free) = (others, 0);
        for &(f, c) in fractions {
            let wanted = Frame::of(f, estimate);
            let allowed = bound(c, wanted);
            if allowed == wanted { free += f } else { fixed += allowed }
        }
        let next = if free <= 65470 { nearest_even(fixed << 16, (1 << 16) - free) } else { fixed };
        let settled = (next - estimate).abs() <= nearest_even(next.abs().max(1 << 16), 1 << 16);
        estimate = next;
        if settled { break; }
    }
    estimate
}

/// Violations summing to less than this (a thousandth of a pixel) freeze
/// nothing.
const EVEN_SHARE_EPSILON: Len = 66;

/// The even share of `budget` among children of total weight `weight`, of
/// which `active` are constrained (each the least and most it takes and
/// its weight) and some, where `unconstrained`, are not: per unit of weight (65,536), before it is floored
/// at nothing.
fn even_share(budget: Len, weight: Len, active: &mut Vec<(Len, Len, Len)>, unconstrained: bool) -> Len {
    let share = |left: Len, weight: Len| if weight > 0 { nearest_even(left * PX, weight) } else { 0 };
    // A constrained child's size at `share`, and how far it is off it.
    let resolve = |&(lo, hi, w): &(Len, Len, Len), share: Len| {
        let target = nearest_even(share * w, PX);
        let capped = if hi < target { hi } else { target };
        let size = if capped < lo { lo } else { capped };
        (size, size - target)
    };
    let mut unfrozen = weight;
    if active.len() == 1 {
        let s = share(budget, unfrozen);
        if !unconstrained { return s; }
        let (size, violation) = resolve(&active[0], s);
        return if violation.abs() > EVEN_SHARE_EPSILON { share(budget - size, unfrozen - active[0].2) } else { s };
    }
    let mut frozen = 0;
    let mut s = 0;
    while !active.is_empty() || unconstrained {
        s = share(budget - frozen, unfrozen);
        if active.is_empty() { return s; }
        let total: Len = active.iter().map(|c| resolve(c, s).1).sum();
        if total.abs() < EVEN_SHARE_EPSILON { return s; }
        let before = active.len();
        active.retain(|c| {
            let (size, violation) = resolve(c, s);
            let freeze = if total > 0 { violation > EVEN_SHARE_EPSILON } else { violation < -EVEN_SHARE_EPSILON };
            if freeze { frozen += size; unfrozen -= c.2; }
            !freeze
        });
        if active.len() == before { return s; }
    }
    s
}

/// `a / b` for `b > 0`, rounded to the nearest, ties to even.
fn nearest_even(a: Len, b: Len) -> Len {
    let (q, r) = (a.div_euclid(b), a.rem_euclid(b));
    match (2 * r).cmp(&b) {
        core::cmp::Ordering::Less => q,
        core::cmp::Ordering::Greater => q + 1,
        core::cmp::Ordering::Equal => q + (q & 1),
    }
}

/// Where a box `size` long centered in `room` from `start` (in window
/// coordinates) starts, from `start`: the middle
/// of the room and half the size each rounded half to even, so the result
/// depends on where the room is.
fn centered(start: Len, room: Len, size: Len) -> Len {
    nearest_even(2 * start + room, 2) - nearest_even(size, 2) - start
}

/// Where a box `size` long aligned by `align` in a cell `start`..`start +
/// cell` of a content box `inner` long at `corner` (window coordinates)
/// starts, from the corner: where the box is `flipped`, the cell mirrored
/// and the alignment with it, centering as it is.
fn place_in(flipped: bool, inner: Len, corner: Len, start: Len, cell: Len, size: Len, align: Align) -> Len {
    let start = if flipped { inner - start - cell } else { start };
    let align = match (align, flipped) { (Align::Start, true) => Align::End, (Align::End, true) => Align::Start, (a, _) => a };
    start + match align {
        Align::Start => 0,
        Align::Center => centered(corner + start, cell, size),
        Align::End => cell - size,
    }
}

impl Tree {
    /// A tree of one node, the root.
    pub fn new(root: impl Into<Spec>) -> (Tree, Node) {
        let mut tree = Tree {
            parent: Vec::new(), last: Vec::new(), next: Vec::new(), shared: None, kind: Vec::new(), payload: Vec::new(), generation: Vec::new(), free: Vec::new(),
            stacks: Table::new(Stack::DEFAULT), leaves: Table::new(Leaf::DEFAULT), text_table: Table::new(Text::DEFAULT), grids: Table::new(Grid::DEFAULT),
            texts: Paged::new(), free_texts: Vec::new(), measures: Paged::new(), words: Vec::new(),
            items: Vec::new(), item_table: Table::new(Item::default()), frame_ids: Vec::new(), frame_table: Table::new(Frame::DEFAULT), decl_frames: Default::default(), shape: 1, facts: Vec::new(),
            kept: [Kept::default(), Kept::default()], contents: Default::default(), min_contents: Default::default(), hypotheticals: Default::default(), in_hypothetical: Default::default(), pure_mins: Vec::new(), window: [0; 2],
            solved: false, dirty: Vec::new(), repositioned: Vec::new(), reframed: Vec::new(), added: Vec::new(), relinked: Vec::new(), rekeep: Vec::new(), freed: Vec::new(), numbered: false, next_slot: None, wide: Default::default(), is_wide: Vec::new(), wraps_seen: Default::default(), lane_grids_seen: Default::default(), any_wrap: Default::default(),
            #[cfg(not(feature = "std"))]
            kids_buf: Default::default(),
            #[cfg(not(feature = "std"))]
            share_buf: Default::default(),
            scratch: Default::default(), reached: Vec::new(),
            #[cfg(feature = "std")]
            split: sync::default_split(),
        };
        let root = tree.make(root.into(), &[]);
        (tree, root)
    }

    /// Its nodes are numbered by its user from now on: each node made goes
    /// in the slot `number_next` names, one free (the user's own numbers,
    /// so that no table maps its elements to slots and back). The root is
    /// slot 0.
    pub fn numbered(&mut self) { self.numbered = true; }

    /// The next node added goes in slot `slot` (free: never used, or its
    /// node removed). For a numbered tree, before each add.
    pub fn number_next(&mut self, slot: u32) { self.next_slot = Some(slot); }

    /// Takes free slot `s` for a node: past the end, the slots up to it
    /// made free.
    fn claim(&mut self, s: u32) {
        let s = s as usize;
        while self.kind.len() <= s {
            self.parent.push(NONE);
            if self.shared.is_none() { self.last.push(NONE); self.next.push(NONE); }
            self.kind.push(Kind::Free);
            self.grow_caches();
            self.payload.push(0);
            self.generation.push(0);
        }
        assert!(self.kind[s] == Kind::Free, "slot {s} is free");
    }

    /// Solves on `split`'s threads: a level of `least` slots or more (a
    /// depth of what a solve lays out, its folds or its broadcasts) split
    /// in runs of at least `least` (`None`: on the calling thread alone).
    /// A text whose measure is bound to the solve's thread
    /// (`Measure::any_thread`) is measured on it.
    #[cfg(feature = "std")]
    pub fn set_split(&mut self, split: Option<alloc::sync::Arc<dyn Split>>, least: usize) {
        self.split = split.map(|s| (s, least.max(1)));
    }

    /// `f` of `items` (slots), in runs on the threads that own them where
    /// the split [owns](Split::owns) its work and there are at least two
    /// runs' worth (`least`), else of all on this thread. The results in
    /// run order, not `items`' order. For reads after a pass, pure per
    /// slot: each slot read on the thread that laid it out. A run that met
    /// work bound to this thread is done again here.
    fn owned_map<T: Send, F: Fn(&[u32]) -> Vec<T> + engine::Shared>(&self, items: &[u32], f: F) -> Vec<T> {
        #[cfg(feature = "std")]
        if let Some((split, least)) = self.split.as_ref().filter(|(s, _)| s.owns() && s.threads() > 1)
            && items.len() >= 2 * *least
        {
            let (order, parts) = sync::runs_of(&**split, items.len(), *least, |i| items[i]);
            let ordered: Vec<u32> = order.iter().map(|&i| items[i as usize]).collect();
            let outs: Vec<sync::Lock<Option<Vec<T>>>> = parts.iter().map(|_| sync::Lock::new(None)).collect();
            split.run(parts.len(), &|k| {
                let (out, missed) = sync::as_worker(|| f(&ordered[parts[k].clone()]));
                if !missed { outs[k].set(Some(out)); }
            });
            let mut all = Vec::with_capacity(items.len());
            for (k, out) in outs.into_iter().enumerate() {
                match out.into_inner() {
                    Some(out) => all.extend(out),
                    None => all.extend(f(&ordered[parts[k].clone()])),
                }
            }
            return all;
        }
        f(items)
    }

    /// A slot's caches, for a slot made.
    fn grow_caches(&mut self) {
        self.facts.push(Default::default());
        self.is_wide.push(Default::default());
        self.pure_mins.push([core::sync::atomic::AtomicI64::new(NO_MIN), core::sync::atomic::AtomicI64::new(NO_MIN)]);
        self.min_contents.grow();
    }

    /// Slot `s`'s min-content along `axis` folded in this solve (or in the
    /// hypothetical layout in progress).
    #[inline]
    fn min_got(&self, s: u32, axis: Axis) -> Option<Len> {
        if self.in_hypothetical.load(core::sync::atomic::Ordering::Relaxed) > 0 {
            return self.hypotheticals.with(|h| h.last().and_then(|m| m[axis].get(s)));
        }
        self.min_contents.get(s, axis)
    }

    fn min_keep(&self, s: u32, axis: Axis, v: Len) {
        if self.in_hypothetical.load(core::sync::atomic::Ordering::Relaxed) > 0 {
            return self.hypotheticals.with(|h| if let Some(m) = h.last_mut() { m[axis].insert(s, v) });
        }
        self.min_contents.insert(s, axis, v)
    }

    fn take_kids(&self) -> Vec<u32> {
        #[cfg(feature = "std")]
        { KIDS.take() }
        #[cfg(not(feature = "std"))]
        { self.kids_buf.take() }
    }

    fn put_kids(&self, kids: Vec<u32>) {
        #[cfg(feature = "std")]
        KIDS.set(kids);
        #[cfg(not(feature = "std"))]
        self.kids_buf.set(kids);
    }

    fn take_share(&self) -> ShareBuf {
        #[cfg(feature = "std")]
        { SHARE.take() }
        #[cfg(not(feature = "std"))]
        { self.share_buf.take() }
    }

    fn put_share(&self, share: ShareBuf) {
        #[cfg(feature = "std")]
        SHARE.set(share);
        #[cfg(not(feature = "std"))]
        self.share_buf.set(share);
    }

    /// The root.
    pub fn root(&self) -> Node {
        Node { slot: 0, generation: self.generation[0] }
    }

    /// Whether `node` is in the tree.
    pub fn contains(&self, node: Node) -> bool {
        self.generation.get(node.slot()).is_some_and(|&g| g == node.generation) && self.kind[node.slot()] != Kind::Free
    }

    /// The handle of the node in slot `slot`, if one is there.
    pub fn node_at(&self, slot: usize) -> Option<Node> {
        (slot < self.kind.len() && self.kind[slot] != Kind::Free).then(|| Node { slot: slot as u32, generation: self.generation[slot] })
    }

    /// The child after `node` in its parent (shown or not); `None` for the
    /// last, the root, or a node not in the tree.
    pub fn next_sibling(&self, node: Node) -> Option<Node> {
        if !self.contains(node) || node.slot == 0 { return None; }
        self.handle(self.after(node.slot))
    }

    /// The child before `node` in its parent; `None` for the first. Found
    /// from the first child on: as far as `node` is from it.
    pub fn prev_sibling(&self, node: Node) -> Option<Node> {
        if !self.contains(node) || node.slot == 0 { return None; }
        if let Some(space) = &self.shared { return self.handle(self.carried_back(space, space.prev_raw(node.slot))); }
        let mut at = self.first_of(self.parent[node.slot as usize] as usize);
        if at == node.slot { return None; }
        while at != NONE {
            let next = self.after(at);
            if next == node.slot { return self.handle(at); }
            at = next;
        }
        None
    }

    fn handle(&self, slot: u32) -> Option<Node> {
        (slot != NONE).then(|| Node { slot, generation: self.generation[slot as usize] })
    }

    /// A detached node of `spec` (and `words`, for a text): its handle.
    fn make(&mut self, spec: Spec, words: &[Len]) -> Node {
        let (kind, payload) = match spec.decl {
            Decl::Stack(stack) => (Kind::Stack, self.stacks.intern(stack)),
            Decl::Leaf(leaf) => (Kind::Leaf, self.leaves.intern(leaf)),
            Decl::Grid(grid) => (Kind::Grid, self.grids.intern(grid)),
            Decl::Text(text) => {
                let record = TextNode { decl: self.text_table.intern(text), words: self.words.len() as u32, count: words.len() as u32, shaped: false };
                self.words.extend(words.iter().map(|&w| u32::try_from(w).expect("a word narrower than 65,536 px")));
                let at = match self.free_texts.pop() {
                    Some(at) => { self.texts[at as usize] = record; self.measures[at as usize] = None; at }
                    None => { self.texts.push(record); self.measures.push(None); (self.texts.len() - 1) as u32 }
                };
                (Kind::Text, at)
            }
        };
        let numbered = self.next_slot.take().inspect(|&s| self.claim(s));
        assert!(numbered.is_some() || !self.numbered || self.kind.is_empty(), "a numbered tree's node is numbered (`number_next`)");
        let slot = match numbered.or_else(|| self.free.pop()) {
            Some(slot) => {
                let s = slot as usize;
                self.generation[s] = self.generation[s].wrapping_add(1);
                (self.parent[s], self.kind[s], self.payload[s]) = (NONE, kind, payload);
                self.unring(s);
                slot
            }
            None => {
                self.parent.push(NONE);
                if self.shared.is_none() { self.last.push(NONE); self.next.push(NONE); }
                self.kind.push(kind);
                self.grow_caches();
                self.payload.push(payload);
                self.generation.push(0);
                (self.kind.len() - 1) as u32
            }
        };
        self.set_item(slot, spec.item);
        self.refresh_frame(slot as usize);
        Node { slot, generation: self.generation[slot as usize] }
    }

    fn set_item(&mut self, slot: u32, item: Item) {
        self.shape += 1;
        self.write_item(slot, item);
    }

    fn write_item(&mut self, slot: u32, item: Item) {
        let s = slot as usize;
        if item == Item::default() {
            if let Some(id) = self.items.get_mut(s) { *id = 0; }
            return;
        }
        let id = self.item_table.intern(item);
        if self.items.len() <= s { self.items.resize(s + 1, 0); }
        self.items[s] = id;
    }

    /// Links detached `slot` under `parent`, before `before` (one of its
    /// children) or last.
    fn attach(&mut self, slot: u32, parent: u32, before: Option<u32>) {
        self.shape += 1;
        self.parent[slot as usize] = parent;
        self.summarize(parent, slot, 1);
        // Shared links: placed by the space's user already.
        if self.shared.is_some() { return; }
        let last = self.last[parent as usize];
        if last == NONE {
            self.next[slot as usize] = slot;
            self.last[parent as usize] = slot;
            return;
        }
        // The one it goes after: the last, to append or to go first.
        let at = match before {
            None => { self.last[parent as usize] = slot; last }
            Some(before) => {
                let mut at = last;
                while self.next[at as usize] != before { at = self.next[at as usize]; }
                at
            }
        };
        self.next[slot as usize] = self.next[at as usize];
        self.next[at as usize] = slot;
    }

    /// Slot `s`'s first child, or `NONE`.
    #[inline]
    fn first_of(&self, s: usize) -> u32 {
        if let Some(space) = &self.shared { return if self.container(s) { self.carried(space, space.first_raw(s as u32)) } else { NONE }; }
        let last = self.last[s];
        if last == NONE { NONE } else { self.next[last as usize] }
    }

    /// The child after `c` in its parent, or `NONE`.
    #[inline]
    fn after(&self, c: u32) -> u32 {
        if let Some(space) = &self.shared { return self.carried(space, space.next_raw(c)); }
        if self.last[self.parent[c as usize] as usize] == c { NONE } else { self.next[c as usize] }
    }

    /// Over shared links, `c` or the first sibling after it that has a
    /// node (a child that has none is not carried: in the space, not here).
    #[inline]
    fn carried(&self, space: &craft_space::Space, mut c: u32) -> u32 {
        while c != NONE && self.kind.get(c as usize).is_none_or(|&k| k == Kind::Free) { c = space.next_raw(c); }
        c
    }

    /// Over shared links, `c` or the first sibling before it that has a node.
    fn carried_back(&self, space: &craft_space::Space, mut c: u32) -> u32 {
        while c != NONE && self.kind.get(c as usize).is_none_or(|&k| k == Kind::Free) { c = space.prev_raw(c); }
        c
    }

    /// Slot `s` out of the ring (its own links), where it keeps one.
    fn unring(&mut self, s: usize) {
        if self.shared.is_none() { (self.last[s], self.next[s]) = (NONE, NONE); }
    }

    /// Reads its links from `space` from now on: its user links each node
    /// there (a numbered tree, slot for slot, the root slot 0), before
    /// telling it of the change (`add`, `move_to`, `remove`, `relinked`).
    /// Children the space has and it does not (no node) are passed over.
    /// Only on a tree of its root alone.
    pub fn share_links(&mut self, space: alloc::sync::Arc<craft_space::Space>) {
        assert!(self.numbered && self.kind.iter().filter(|&&k| k != Kind::Free).count() == 1, "a numbered tree of its root alone");
        self.last = Vec::new();
        self.next = Vec::new();
        self.shared = Some(space);
    }

    /// Over shared links: `node` moved among its siblings (its parent the
    /// same), as `move_to` would have moved it.
    pub fn relinked(&mut self, node: Node) {
        if !self.contains(node) || node.slot == 0 { return; }
        self.relink(self.parent[node.slot()]);
        self.mark(node.slot);
    }

    /// Whether its links are its user's space's (`share_links`).
    pub fn shares_links(&self) -> bool { self.shared.is_some() }

    /// Unlinks `slot` from its parent.
    fn detach(&mut self, slot: u32) {
        self.shape += 1;
        self.summarize(self.parent[slot as usize], slot, -1);
        if self.shared.is_some() { self.parent[slot as usize] = NONE; return; }
        let parent = self.parent[slot as usize] as usize;
        if self.next[slot as usize] == slot {
            self.last[parent] = NONE;
        } else {
            let mut at = self.last[parent];
            while self.next[at as usize] != slot { at = self.next[at as usize]; }
            self.next[at as usize] = self.next[slot as usize];
            if self.last[parent] == slot { self.last[parent] = at; }
        }
        self.parent[slot as usize] = NONE;
        self.next[slot as usize] = NONE;
    }

    /// Counts child `slot` in or out of `parent`'s summary, if it has one.
    fn summarize(&mut self, parent: u32, slot: u32, by: i32) {
        let frame = *self.frame(slot as usize);
        let item = self.item_of(slot);
        if let Some(summary) = self.wide.get_mut().get_mut(&parent) { summary.count(&frame, &item, by); }
    }

    /// Container slot `s`'s summary: kept, or counted (and kept, if it is
    /// wide).
    fn summary(&self, s: usize) -> Summary {
        use core::sync::atomic::Ordering::{Acquire, Release};
        if self.is_wide.get(s).is_some_and(|w| w.load(Acquire)) && let Some(summary) = self.wide.with(|w| w.get(&(s as u32)).copied()) { return summary; }
        let mut summary = Summary::default();
        let mut children = 0;
        for c in self.child_slots(s) {
            summary.count(self.frame(c as usize), &self.item_of(c), 1);
            children += 1;
        }
        if children >= WIDE.load(core::sync::atomic::Ordering::Relaxed) {
            if !sync::missed() {
                self.wide.with(|w| w.insert(s as u32, summary));
                if let Some(w) = self.is_wide.get(s) { w.store(true, Release); }
            }
        }
        summary
    }

    /// Whether `before` is a child of `parent` (or `None`, for last).
    fn is_child(&self, before: Option<Node>, parent: Node) -> bool {
        before.is_none_or(|b| self.contains(b) && self.parent[b.slot()] == parent.slot)
    }

    /// A new node of `spec` under `parent`, before `before` (one of its
    /// children) or last. `None` when `parent` is not a stack of the tree.
    pub fn add(&mut self, parent: Node, before: Option<Node>, spec: impl Into<Spec>) -> Option<Node> {
        self.add_with(parent, before, spec.into(), &[])
    }

    /// A new text of `words` (their widths) under `parent`, as [`add`](Self::add).
    pub fn add_text(&mut self, parent: Node, before: Option<Node>, text: Text, item: Item, words: &[Len]) -> Option<Node> {
        self.add_with(parent, before, Spec { decl: Decl::Text(text), item }, words)
    }

    /// A new text measured by its caller, as its `steps` ([`shape`]), under
    /// `parent`, as [`add`](Self::add). Its `line` and `space` are not read.
    pub fn add_shaped(&mut self, parent: Node, before: Option<Node>, text: Text, item: Item, steps: &[Shaped]) -> Option<Node> {
        let node = self.add_with(parent, before, Spec { decl: Decl::Text(text), item }, &[])?;
        self.store_shape(node.slot(), steps);
        Some(node)
    }

    /// Writes `steps` as slot `s`'s text record's.
    fn store_shape(&mut self, s: usize, steps: &[Shaped]) {
        self.measures[self.payload[s] as usize] = None;
        let record = &mut self.texts[self.payload[s] as usize];
        let need = 3 * steps.len() as u32;
        if need > if record.shaped { 3 * record.count } else { record.count } {
            record.words = self.words.len() as u32;
            self.words.extend((0..need).map(|_| 0));
        }
        record.count = steps.len() as u32;
        record.shaped = true;
        let at = record.words as usize;
        let narrow = |v: Len| u32::try_from(v).expect("a step within 65,536 px");
        for (k, step) in steps.iter().enumerate() {
            debug_assert!(k == 0 || step.from > steps[k - 1].from, "steps from width 0 up");
            self.words[at + 3 * k..at + 3 * k + 3].copy_from_slice(&[narrow(step.from), narrow(step.width), narrow(step.height)]);
        }
    }

    /// Gives text `node` new steps ([`shape`]), shaped from then on.
    /// `false` when it is not a text.
    pub fn set_shape(&mut self, node: Node, steps: &[Shaped]) -> bool {
        if !self.contains(node) || self.kind[node.slot()] != Kind::Text {
            return false;
        }
        self.store_shape(node.slot(), steps);
        self.content_changed(node.slot);
        true
    }

    /// Text `node`'s steps, where it is shaped.
    pub fn shape_of(&self, node: Node) -> Option<Vec<Shaped>> {
        if !self.contains(node) || self.kind[node.slot()] != Kind::Text { return None; }
        let record = self.texts[self.payload[node.slot()] as usize];
        record.shaped.then(|| (0..record.count as usize).map(|k| self.step(record, k)).collect())
    }

    /// A new text measured by its caller as a solve asks ([`Measure`]),
    /// under `parent`, as [`add`](Self::add). Its `line` and `space` are
    /// not read.
    pub fn add_measured(&mut self, parent: Node, before: Option<Node>, text: Text, item: Item, measure: Measurer) -> Option<Node> {
        let node = self.add_with(parent, before, Spec { decl: Decl::Text(text), item }, &[])?;
        self.measures[self.payload[node.slot()] as usize] = Some(Measured::new(measure));
        Some(node)
    }

    /// Gives text `node` a new measure ([`Measure`]), measured from then
    /// on: its size may have changed at any width. `false` when it is not
    /// a text.
    pub fn set_measure(&mut self, node: Node, measure: Measurer) -> bool {
        if !self.contains(node) || self.kind[node.slot()] != Kind::Text {
            return false;
        }
        self.measures[self.payload[node.slot()] as usize] = Some(Measured::new(measure));
        self.content_changed(node.slot);
        true
    }

    /// Whether text `node` is measured by a [`Measure`].
    pub fn is_measured(&self, node: Node) -> bool {
        self.contains(node) && self.kind[node.slot()] == Kind::Text && self.measures[self.payload[node.slot()] as usize].is_some()
    }

    /// Step `k` of a shaped text's record.
    fn step(&self, record: TextNode, k: usize) -> Shaped {
        let at = record.words as usize + 3 * k;
        let v = |i: usize| Len::from(self.words[at + i]);
        Shaped { from: v(0), width: v(1), height: v(2) }
    }

    fn add_with(&mut self, parent: Node, before: Option<Node>, spec: Spec, words: &[Len]) -> Option<Node> {
        if !self.contains(parent) || !self.container(parent.slot()) || !self.is_child(before, parent) {
            self.next_slot = None;
            return None;
        }
        let node = self.make(spec, words);
        self.attach(node.slot, parent.slot, before.map(|b| b.slot));
        self.mark(node.slot);
        if self.solved { self.added.push(node.slot); }
        Some(node)
    }

    /// Removes `node` and its subtree. `false` for the root or a node not in
    /// the tree.
    pub fn remove(&mut self, node: Node) -> bool {
        if !self.contains(node) || node.slot == 0 {
            return false;
        }
        self.relink(self.parent[node.slot()]);
        self.detach(node.slot);
        let mut stack = alloc::vec![node.slot];
        while let Some(slot) = stack.pop() {
            let s = slot as usize;
            let mut child = self.first_of(s);
            while child != NONE {
                stack.push(child);
                child = self.after(child);
            }
            if self.kind[s] == Kind::Text { self.free_texts.push(self.payload[s]); self.measures[self.payload[s] as usize] = None; }
            self.wide.get_mut().remove(&slot);
            if let Some(w) = self.is_wide.get_mut(slot as usize) { *w.get_mut() = false; }
            self.set_item(slot, Item::default());
            (self.kind[s], self.parent[s]) = (Kind::Free, NONE);
            self.unring(s);
            self.refresh_frame(s);
            if !self.numbered { self.free.push(slot); }
            if self.solved { self.freed.push(slot); }
        }
        true
    }

    /// Moves `node` under `parent`, before `before` (one of its children) or
    /// last. `false` when any is not in the tree, `node` is the root,
    /// `parent` is not a stack, or `parent` is in `node`'s subtree.
    pub fn move_to(&mut self, node: Node, parent: Node, before: Option<Node>) -> bool {
        if !self.contains(node) || node.slot == 0 || !self.contains(parent) || !self.container(parent.slot()) || before == Some(node) || !self.is_child(before, parent) {
            return false;
        }
        let mut at = parent.slot;
        while at != NONE {
            if at == node.slot { return false; }
            at = self.parent[at as usize];
        }
        let was_hidden = self.hidden_at(node.slot());
        self.relink(self.parent[node.slot()]);
        self.detach(node.slot);
        self.attach(node.slot, parent.slot, before.map(|b| b.slot));
        self.mark(node.slot);
        // Out from under a hidden ancestor: its subtree was laid out by no
        // solve while hidden.
        if !was_hidden && self.hidden_at(node.slot()) && self.solved { self.rekeep.push(node.slot); }
        if was_hidden && !self.hidden_at(node.slot()) {
            self.mark_descendants(node.slot);
        }
        true
    }

    /// Gives `node` a new declaration and item, of the same kind (a stack
    /// stays a stack, so its children keep a parent). `false` otherwise.
    pub fn set(&mut self, node: Node, spec: impl Into<Spec>) -> bool {
        let spec = spec.into();
        if !self.contains(node) {
            return false;
        }
        let s = node.slot();
        let was_hidden = self.frame(s).hidden;
        let parent = self.parent[s];
        // The free reference point, anchor and alignment are read when
        // placing children. A contour can also read alignment to determine
        // the parent's length. Leave those on the ordinary solve path.
        let old = self.item_of(node.slot);
        let placement = Item { align: spec.item.align, place: spec.item.place, free_margins: spec.item.free_margins, ..old };
        if old != spec.item && placement == spec.item && self.decl_of(s) == spec.decl
            && (old.align == spec.item.align || parent == NONE || !self.reads_shapes(parent as usize))
        {
            // No summary, length or cached shape fact reads these fields.
            self.write_item(node.slot, spec.item);
            if self.solved { self.repositioned.push(node.slot); }
            return true;
        }
        self.summarize(parent, node.slot, -1);
        match (self.kind[s], spec.decl) {
            (Kind::Stack, Decl::Stack(stack)) => self.payload[s] = self.stacks.intern(stack),
            (Kind::Leaf, Decl::Leaf(leaf)) => self.payload[s] = self.leaves.intern(leaf),
            (Kind::Grid, Decl::Grid(grid)) => self.payload[s] = self.grids.intern(grid),
            (Kind::Text, Decl::Text(text)) => { let decl = self.text_table.intern(text); self.texts[self.payload[s] as usize].decl = decl; }
            _ => { self.summarize(parent, node.slot, 1); return false; }
        }
        self.refresh_frame(s);
        self.set_item(node.slot, spec.item);
        self.summarize(parent, node.slot, 1);
        self.mark(node.slot);
        if !was_hidden && self.frame(s).hidden && self.solved { self.rekeep.push(node.slot); }
        // Shown again, its subtree was laid out by no solve while hidden.
        if was_hidden && !self.frame(s).hidden {
            self.mark_descendants(node.slot);
        }
        true
    }

    /// Gives text `node` new words. `false` when it is not a text.
    pub fn set_words(&mut self, node: Node, words: &[Len]) -> bool {
        if !self.contains(node) || self.kind[node.slot()] != Kind::Text {
            return false;
        }
        self.measures[self.payload[node.slot()] as usize] = None;
        let record = &mut self.texts[self.payload[node.slot()] as usize];
        // In place when they fit, else appended (the old range is dropped).
        if words.len() as u32 > if record.shaped { 3 * record.count } else { record.count } {
            record.words = self.words.len() as u32;
            self.words.extend(words.iter().map(|_| 0));
        }
        record.count = words.len() as u32;
        record.shaped = false;
        let at = record.words as usize;
        for (k, &w) in words.iter().enumerate() {
            self.words[at + k] = u32::try_from(w).expect("a word narrower than 65,536 px");
        }
        self.content_changed(node.slot);
        true
    }

    /// Records that text slot `slot`'s content changed: its frame and place
    /// stand; but where its min-content bounds it, its length changes as
    /// its frame's.
    fn content_changed(&mut self, slot: u32) {
        let frame = self.frame(slot as usize);
        if frame.min_content_bounded(0) || frame.min_content_bounded(1) { self.mark(slot); }
        else if self.solved { self.dirty.push(slot); }
    }

    /// A newly visible root was already marked. Visit its descendants
    /// with one reusable work list, without materializing the preorder.
    fn mark_descendants(&mut self, root: u32) {
        if !self.solved || self.first_of(root as usize) == NONE { return; }
        let mut pending = self.take_kids();
        pending.clear();
        pending.extend(self.child_slots(root as usize));
        while let Some(slot) = pending.pop() {
            self.mark(slot);
            pending.extend(self.child_slots(slot as usize));
        }
        self.put_kids(pending);
    }

    /// Records that `slot` changed what its parent lays out, for the next
    /// incremental solve; before the first solve nothing is incremental.
    fn mark(&mut self, slot: u32) {
        if self.solved { self.dirty.push(slot); self.reframed.push(slot); }
        // A parent that reads its children's shapes, and a grandparent that
        // keeps its children off its corners (which reads whether they have
        // children), read this one's declaration or presence.
        let parent = self.parent.get(slot as usize).copied().unwrap_or(NONE);
        if parent == NONE || !self.solved { return; }
        if self.reads_shapes(parent as usize) { self.dirty.push(parent); self.reframed.push(parent); }
        let grandparent = self.parent[parent as usize];
        if grandparent != NONE && self.avoids(grandparent as usize) { self.dirty.push(grandparent); self.reframed.push(grandparent); }
    }

    /// Records that `slot`'s children changed (one went, or moved away),
    /// its declaration standing (`relinked`).
    fn relink(&mut self, slot: u32) {
        if self.solved { self.dirty.push(slot); self.relinked.push(slot); }
        // Read by its children's shapes, or by a parent off whose corners
        // it is kept: as an edit to it.
        let parent = self.parent.get(slot as usize).copied().unwrap_or(NONE);
        if self.reads_shapes(slot as usize) || parent != NONE && self.avoids(parent as usize) { self.mark(slot); }
    }

    /// Whether a change in slot `s`'s children leaves the room it gives each
    /// one standing: a stack that does not wrap, none of whose children
    /// shares its length along the axis (a share moves when a sibling goes).
    fn relink_keeps_room(&self, s: u32) -> bool {
        let i = s as usize;
        // The root's room is the window, which can change with it.
        if s == 0 || self.kind[i] != Kind::Stack { return false; }
        let Decl::Stack(stack) = self.decl_of(i) else { return false };
        stack.wrap.is_none() && self.child_slots(i).all(|c| !engine::Graph::follows(self, c, stack.axis))
    }

    /// Whether slot `c`'s declaration or place changed since the last solve.
    fn is_reframed(&self, c: u32) -> bool {
        self.reframed.binary_search(&c).is_ok()
    }

    /// Whether slot `c` was added since the last solve (and is still
    /// where it was added: a move reframes it as well, and its old
    /// parent is relinked).
    fn is_added(&self, c: u32) -> bool {
        self.added.binary_search(&c).is_ok()
    }

    /// The number of slots, free ones included.
    pub fn slots(&self) -> usize {
        self.kind.len()
    }

    /// `node`'s kind.
    pub fn kind(&self, node: Node) -> Kind {
        self.kind[node.slot()]
    }

    /// `node`'s declaration.
    pub fn decl(&self, node: Node) -> Decl {
        self.decl_of(node.slot())
    }

    /// Text slot `s`'s declaration, borrowed.
    fn text_decl(&self, s: usize) -> Option<&Text> {
        (self.kind[s] == Kind::Text).then(|| &self.text_table.list[self.texts[self.payload[s] as usize].decl as usize])
    }

    /// Whether slot `s` declares content of its own: a sized leaf, a text
    /// or a grid (its gaps).
    fn has_content_decl(&self, s: usize) -> bool {
        match self.kind[s] {
            Kind::Leaf => self.leaves.list[self.payload[s] as usize].content.is_some(),
            Kind::Text | Kind::Grid => true,
            Kind::Stack | Kind::Free => false,
        }
    }

    fn decl_of(&self, s: usize) -> Decl {
        match self.kind[s] {
            Kind::Stack | Kind::Free => Decl::Stack(self.stacks.list[self.payload[s] as usize]),
            Kind::Leaf => Decl::Leaf(self.leaves.list[self.payload[s] as usize]),
            Kind::Grid => Decl::Grid(self.grids.list[self.payload[s] as usize]),
            Kind::Text => Decl::Text(self.text_table.list[self.texts[self.payload[s] as usize].decl as usize]),
        }
    }

    /// `node`'s place in its parent.
    pub fn item(&self, node: Node) -> Item {
        self.item_of(node.slot)
    }

    fn item_of(&self, slot: u32) -> Item {
        self.item_table.list[self.items.get(slot as usize).copied().unwrap_or(0) as usize]
    }

    /// `node`'s parent; `None` for the root.
    pub fn parent(&self, node: Node) -> Option<Node> {
        self.handle(self.parent[node.slot()])
    }

    /// `node`'s children, in order.
    pub fn children(&self, node: Node) -> impl Iterator<Item = Node> + '_ {
        self.child_slots(node.slot()).map(|slot| Node { slot, generation: self.generation[slot as usize] })
    }

    fn child_slots(&self, s: usize) -> impl Iterator<Item = u32> + '_ {
        let mut at = self.first_of(s);
        core::iter::from_fn(move || {
            if at == NONE { return None; }
            let child = at;
            at = self.after(child);
            Some(child)
        })
    }

    /// Slot `s`'s shown children, in order: what layout counts.
    fn shown(&self, s: usize) -> impl Iterator<Item = u32> + '_ {
        self.child_slots(s).filter(|&c| !self.frame(c as usize).hidden && !self.item_of(c).free)
    }

    /// Slot `s`'s shown children placed freely, out of its flow.
    fn free_shown(&self, s: usize) -> impl Iterator<Item = u32> + '_ {
        self.child_slots(s).filter(|&c| !self.frame(c as usize).hidden && self.item_of(c).free)
    }

    /// Whether slot `s` is a child placed freely.
    fn placed_freely(&self, s: usize) -> bool {
        self.parent[s] != NONE && self.item_of(s as u32).free
    }

    /// Child `c`'s margins along its parent's `axis`, `[start, end]` in the
    /// parent's frame: reversed where the parent is flipped there.
    fn logical_margin(&self, c: u32, axis: Axis) -> [Len; 2] {
        let m = self.item_of(c).margin[axis];
        let parent = self.parent[c as usize];
        if parent != NONE && self.frame(parent as usize).flipped[axis] { [m[1], m[0]] } else { m }
    }

    /// Where free child `c`, `size` long along `axis`, starts in its
    /// parent's content box `start`..`start + inner` (window coordinates):
    /// by its alignment as position and anchor, from the far edge where the
    /// parent is flipped, moved by its margins where they move it.
    fn free_start(&self, c: u32, axis: Axis, start: Len, inner: Len, size: Len) -> Len {
        let item = self.item_of(c);
        let flipped = self.frame(self.parent[c as usize] as usize).flipped[axis];
        let scale = |v: Len, f: Len| nearest_even(v * f, 1 << 16);
        let at = match item.place[axis] {
            // A reference point from
            // the origin edge (the far one where flipped), its anchor there.
            Some(Place { at: reference, anchor }) => {
                let (origin, far) = if flipped { (start + inner, start) } else { (start, start + inner) };
                let point = match reference {
                    At::Px(p) => if flipped { origin - p } else { origin + p },
                    At::FromEnd(p) => if flipped { far + p } else { far - p },
                    At::Frac(f) => { let off = scale(inner, f); if flipped { origin - off } else { origin + off } }
                };
                let offset = scale(size, anchor);
                if flipped { point + offset - size } else { point - offset }
            }
            None => match (item.align[axis], flipped) {
                (Align::Center, _) => start + centered(start, inner, size),
                (Align::Start, false) | (Align::End, true) => start,
                (Align::End, false) | (Align::Start, true) => start + inner - size,
            },
        };
        if !item.free_margins { return at; }
        let m = item.margin[axis];
        let first = if flipped { m[1] } else { m[0] };
        let shift = match (item.place[axis], item.align[axis]) {
            (Some(place), _) => first - scale(m[0] + m[1], place.anchor),
            (None, Align::Start) => first,
            (None, Align::End) => first - (m[0] + m[1]),
            (None, Align::Center) => first - nearest_even(m[0] + m[1], 2),
        };
        if flipped { at - shift } else { at + shift }
    }

    /// Whether slot `s` or an ancestor is hidden.
    fn hidden_at(&self, s: usize) -> bool {
        if let Some(v) = self.fact(s, Fact::Hidden) { return v; }
        let parent = self.parent[s];
        let v = self.frame(s).hidden || (parent != NONE && self.hidden_at(parent as usize));
        self.keep_fact(s, Fact::Hidden, v)
    }

    /// Slot `s`'s `fact`, if read at the tree's shape.
    #[inline]
    fn fact(&self, s: usize, fact: Fact) -> Option<bool> {
        let e = self.facts.get(s)?.load(core::sync::atomic::Ordering::Relaxed);
        let bit = 2 * fact as u64;
        (e >> 6 == self.shape && e >> bit & 1 == 1).then_some(e >> (bit + 1) & 1 == 1)
    }

    /// Keeps slot `s`'s `fact`, `v`, at the tree's shape; gives it back.
    fn keep_fact(&self, s: usize, fact: Fact, v: bool) -> bool {
        // A fact reads the declarations and links alone, so whichever
        // thread keeps it keeps the same (a race loses a bit, read again).
        let Some(cell) = self.facts.get(s) else { return v };
        let mut e = cell.load(core::sync::atomic::Ordering::Relaxed);
        if e >> 6 != self.shape { e = self.shape << 6; }
        let bit = 2 * fact as u64;
        cell.store(e & !(3 << bit) | 1 << bit | (v as u64) << (bit + 1), core::sync::atomic::Ordering::Relaxed);
        v
    }

    /// Whether slot `s` keeps its length along `axis`: it is shown, and the
    /// length is computed, not derived.
    fn keeps(&self, s: usize, axis: Axis) -> bool {
        self.kind[s] != Kind::Free && !self.hidden_at(s) && !self.derived(s, axis)
    }

    /// The number of distinct declarations (stacks, leaves, texts) and items.
    pub fn table_sizes(&self) -> [usize; 4] {
        [self.stacks.list.len(), self.leaves.list.len(), self.text_table.list.len(), self.item_table.list.len()]
    }

    /// The number of lengths kept, both axes.
    pub fn kept(&self) -> usize {
        self.kept[0].count() + self.kept[1].count()
    }

    /// Slot `s`'s frame as its parent sees it ([`Frame::seen`]), read in
    /// place (a declaration is large to copy).
    #[inline]
    fn frame(&self, s: usize) -> &Frame {
        let frame = &self.frame_table.list[self.frame_ids[s] as usize];
        debug_assert!(self.kind[s] == Kind::Free || *frame == self.declared_frame(s).seen(), "slot {s}'s frame id is its declaration's");
        frame
    }

    /// Keeps slot `s`'s frame id with its declaration.
    fn refresh_frame(&mut self, s: usize) {
        self.shape += 1;
        // A freed slot declares nothing: the default frame.
        let id = if self.kind[s] == Kind::Free { 0 } else {
            // Declarations are interned: a declaration's frame once.
            let at = self.payload[s] as usize;
            let (table, decl) = match self.kind[s] {
                Kind::Stack | Kind::Free => (0, at),
                Kind::Leaf => (1, at),
                Kind::Grid => (2, at),
                Kind::Text => (3, self.texts[at].decl as usize),
            };
            match self.decl_frames[table].get(decl).copied().filter(|&f| f != u32::MAX) {
                Some(f) => f,
                None => {
                    let f = self.frame_table.intern(self.declared_frame(s).seen());
                    let frames = &mut self.decl_frames[table];
                    if frames.len() <= decl { frames.resize(decl + 1, u32::MAX); }
                    frames[decl] = f;
                    f
                }
            }
        };
        debug_assert_eq!(self.frame_table.list[id as usize], if self.kind[s] == Kind::Free { Frame::DEFAULT } else { self.declared_frame(s).seen() }, "slot {s}'s frame as declared");
        if self.frame_ids.len() <= s { self.frame_ids.resize(s + 1, 0); }
        self.frame_ids[s] = id;
    }

    /// Slot `s`'s frame, read from its declaration.
    fn declared_frame(&self, s: usize) -> &Frame {
        let at = self.payload[s] as usize;
        match self.kind[s] {
            Kind::Stack | Kind::Free => &self.stacks.list[at].frame,
            Kind::Leaf => &self.leaves.list[at].frame,
            Kind::Grid => &self.grids.list[at].frame,
            Kind::Text => &self.text_table.list[self.texts[at].decl as usize].frame,
        }
    }

    fn grid(&self, s: usize) -> Option<&Grid> {
        (self.kind[s] == Kind::Grid).then(|| &self.grids.list[self.payload[s] as usize])
    }

    /// Whether slot `s` takes children: a stack or a grid.
    fn container(&self, s: usize) -> bool {
        matches!(self.kind[s], Kind::Stack | Kind::Grid)
    }

    /// Whether a stack declared in this tree, now or before, wraps, or a
    /// grid lays its items in its template's lanes: whether anything lays
    /// its children out hypothetically.
    fn any_wrap(&self) -> bool {
        let (n, m) = (self.stacks.list.len(), self.grids.list.len());
        use core::sync::atomic::Ordering::{Acquire, Relaxed, Release};
        // Read without a lock: the tables only grow and a wrap once seen
        // stays, so threads that look again find the same.
        let (seen, grids_seen) = (self.wraps_seen.load(Acquire), self.lane_grids_seen.load(Acquire));
        if seen == n && grids_seen == m { return self.any_wrap.load(Relaxed); }
        let any = self.any_wrap.load(Relaxed) || self.stacks.list[seen.min(n)..].iter().any(|stack| stack.wrap.is_some())
            || self.grids.list[grids_seen.min(m)..].iter().any(Grid::template_lanes);
        if any { self.any_wrap.store(true, Relaxed); }
        self.wraps_seen.fetch_max(n, Release);
        self.lane_grids_seen.fetch_max(m, Release);
        any
    }

    fn stack(&self, s: usize) -> Option<&Stack> {
        (self.kind[s] == Kind::Stack).then(|| &self.stacks.list[self.payload[s] as usize])
    }

    /// Text `node`'s words: their widths.
    pub fn words(&self, node: Node) -> Vec<Len> {
        if self.kind[node.slot()] != Kind::Text { return Vec::new(); }
        let record = self.texts[self.payload[node.slot()] as usize];
        if record.shaped { return Vec::new(); }
        self.words[record.words as usize..(record.words + record.count) as usize].iter().map(|&w| Len::from(w)).collect()
    }

    /// Text `node`'s staircase ([`staircase`]): how it breaks at every width.
    pub fn steps(&self, node: Node) -> Vec<Step> {
        match self.decl(node) {
            Decl::Text(text) => staircase(&self.words(node), text.space),
            _ => Vec::new(),
        }
    }

    /// Text slot `s` wrapped at `wrap` (`None`: one line): its widest line
    /// and its line count, broken from its words.
    fn wrapped(&self, s: usize, wrap: Option<Len>) -> (Len, u32) {
        let Some(text) = self.text_decl(s) else { return (0, 0) };
        let record = self.texts[self.payload[s] as usize];
        debug_assert!(!record.shaped);
        let words = &self.words[record.words as usize..(record.words + record.count) as usize];
        let (mut lines, mut widest, mut width) = (0u32, 0, None::<Len>);
        for &word in words {
            let word = Len::from(word);
            width = Some(match width {
                Some(w) if wrap.is_none_or(|wrap| w + text.space + word <= wrap) => w + text.space + word,
                Some(w) => { widest = widest.max(w); lines += 1; word }
                None => word,
            });
        }
        if let Some(w) = width { widest = widest.max(w); lines += 1; }
        (widest, lines)
    }

    /// Text slot `s` wrapped at `wrap` (`None`: unbounded): its widest line
    /// and its height, from its words or, shaped, its steps.
    fn text_size(&self, s: usize, wrap: Option<Len>) -> (Len, Len) {
        let Some(text) = self.text_decl(s) else { return (0, 0) };
        if let Some(measured) = &self.measures[self.payload[s] as usize] { return measured.size(wrap); }
        let record = self.texts[self.payload[s] as usize];
        if !record.shaped {
            let (widest, lines) = self.wrapped(s, wrap);
            return (widest, text.line * lines as Len);
        }
        if record.count == 0 { return (0, 0); }
        // The last step from at most `wrap` (the narrowest, below them all).
        let (mut lo, mut hi) = (0usize, record.count as usize);
        if let Some(wrap) = wrap {
            while hi - lo > 1 {
                let mid = (lo + hi) / 2;
                if self.step(record, mid).from <= wrap { lo = mid } else { hi = mid }
            }
        } else { lo = hi - 1; }
        let step = self.step(record, lo);
        (step.width, step.height)
    }

    /// Text slot `s`'s widest unbreakable run: its width wrapped at
    /// nothing.
    fn text_min_width(&self, s: usize) -> Len {
        if self.kind[s] == Kind::Text && let Some(measured) = &self.measures[self.payload[s] as usize] { return measured.min_width(); }
        self.text_size(s, Some(0)).0
    }

    /// Whether slot `s`'s parent is a grid.
    fn in_grid(&self, s: usize) -> bool {
        self.parent[s] != NONE && self.kind[self.parent[s] as usize] == Kind::Grid
    }

    /// Whether slot `s`'s parent is a wrap.
    fn in_wrap(&self, s: usize) -> bool {
        let parent = self.parent[s];
        parent != NONE && self.stack(parent as usize).is_some_and(|stack| stack.wrap.is_some())
    }

    /// The main axis of slot `s`'s parent, if it has one.
    fn parent_axis(&self, s: usize) -> Option<Axis> {
        let parent = self.parent[s];
        if parent == NONE { return None; }
        self.stack(parent as usize).map(|stack| stack.axis)
    }

    /// Whether slot `s`'s length along `axis` follows from its declaration
    /// and its parent's size alone, so it is not kept: a fixed length,
    /// filling across its parent's axis, or fitting nothing.
    /// Slot `s`'s size along `axis` as it is given room: `Fill` where it
    /// stretches to its `Fill` maximum ([`Rule::stretch`]).
    fn sized(&self, s: usize, axis: Axis) -> Size {
        let frame = self.frame(s);
        let outside = s == 0 || self.placed_freely(s) || self.parent_axis(s) != Some(axis);
        // Sized at its maximum, where that is the room or a fraction of it.
        match frame.max[axis] {
            Some(Bound::Fill) if frame.rule[axis].stretch && outside => Size::Fill,
            Some(Bound::Frac(f)) if frame.rule[axis].stretch && outside => Size::Frac(f),
            _ => frame.size[axis],
        }
    }

    fn derived(&self, s: usize, axis: Axis) -> bool {
        let fact = if axis == 0 { Fact::DerivedX } else { Fact::DerivedY };
        if let Some(v) = self.fact(s, fact) { return v; }
        let v = self.derived_now(s, axis);
        self.keep_fact(s, fact, v)
    }

    /// A derived length can follow a change of parent room only through
    /// a fill, a fraction, or one of those bounds. In `derived_length`,
    /// a fixed size and an empty fit are independent of the room, and
    /// `sized` can stretch either only through such a maximum. Computed
    /// lengths are reported separately by the engine.
    fn follows_room(&self, s: usize, axis: Axis) -> bool {
        let frame = self.frame(s);
        (frame.fills(axis) || frame.frac_bounded(axis) || matches!(frame.size[axis], Size::Frac(_)))
            && self.derived(s, axis)
    }

    /// [`derived`](Self::derived), read from the declarations.
    fn derived_now(&self, s: usize, axis: Axis) -> bool {
        // Transformed and fitted in its parent's room: its footprint, kept.
        if self.reads_room(s) { return false; }
        // Bounded by its subtree, or by its other length: kept.
        if self.frame(s).min_content_bounded(axis) || matches!(self.frame(s).min[axis], Some(Bound::Aspect(_))) { return false; }
        // Placed freely: from its parent's content box alone, as across a
        // stack, along either axis.
        if self.placed_freely(s) {
            return match self.frame(s).size[axis] {
                Size::Px(_) | Size::Frac(_) | Size::Fill => true,
                Size::Fit => self.shown(s).next().is_none() && self.free_shown(s).next().is_none() && !self.has_content_decl(s),
                Size::Aspect(_) => false,
            };
        }
        // Bounded by a share, a line or a cell, or a fraction of one: kept.
        if (self.frame(s).fill_bounded(axis) || self.frame(s).frac_bounded(axis)) && s != 0 && (self.parent_axis(s) == Some(axis) || self.in_wrap(s) || self.in_grid(s)) {
            return false;
        }
        match self.frame(s).size[axis] {
            Size::Px(_) => true,
            // A fraction along a stack's axis is of its room less the gaps
            // between its children: kept.
            Size::Frac(_) => self.parent_axis(s) != Some(axis) && !self.in_wrap(s) && !self.in_grid(s),
            // Across a wrap, a child that fills follows its line, and in a
            // grid its cell: kept.
            Size::Fill => s == 0 || (self.parent_axis(s) != Some(axis) && !self.in_wrap(s) && self.parent[s] != NONE && self.kind[self.parent[s] as usize] != Kind::Grid),
            // Fitting nothing: a box with no children or content is its
            // padding (a grid, its gaps too: computed).
            Size::Fit => self.shown(s).next().is_none() && self.free_shown(s).next().is_none() && !self.has_content_decl(s),
            Size::Aspect(_) => false,
        }
    }

    /// Slot `s`'s length along `axis` where it is [`derived`](Self::derived),
    /// from its parent's content box.
    fn derived_length(&self, s: usize, axis: Axis, room: Len) -> Len {
        let frame = self.frame(s);
        // Across its parent, it fills the room its margins leave; a
        // fraction is of the whole.
        let whole = room;
        let room = if s == 0 { room } else { (room - self.margins(s as u32, axis)).max(0) };
        let length = match self.sized(s, axis) {
            Size::Px(length) => length,
            Size::Frac(f) => Frame::of(f, whole),
            Size::Fill => room,
            Size::Fit | Size::Aspect(_) => self.outer_length(s, axis, 0),
        };
        // A node kept by no solve yet (just edited) reads as this only as a
        // length to compare with: its min-content, which would read its
        // subtree and so itself, is left out.
        if frame.min_content_bounded(axis) { frame.clamp_in(axis, length, room, whole) } else { self.clamp_at(s, axis, length, room, whole) }
    }

    /// Slot `s`'s content box at `size` ([`content_length`](Self::content_length)).
    fn room(&self, s: usize, size: [Len; 2]) -> [Len; 2] {
        core::array::from_fn(|axis| self.content_length(s, axis, size[axis]))
    }

    /// `root`'s subtree's slots in preorder.
    fn preorder(&self, root: u32) -> Vec<u32> {
        let mut order = Vec::new();
        let mut stack = alloc::vec![root];
        while let Some(slot) = stack.pop() {
            order.push(slot);
            let at = stack.len();
            stack.extend(self.child_slots(slot as usize));
            stack[at..].reverse();
        }
        order
    }

    /// Lays the tree out in `window`: keeps the lengths that are computed.
    /// After edits in the same window, only what they can change is laid
    /// out again ([`solve_edits`](Self::solve_edits)). The number of nodes
    /// whose lengths were laid out.
    pub fn solve(&mut self, window: [Len; 2]) -> usize {
        self.solve_into(window, None)
    }

    /// [`solve`](Self::solve), and into `changed`, sorted, the slots whose
    /// size changed (added, set or moved nodes among them; every slot on
    /// the first solve): what readers of sizes must see again. Sizes not
    /// laid out stand.
    pub fn solve_changes(&mut self, window: [Len; 2], changed: &mut Vec<u32>) -> usize {
        changed.clear();
        self.solve_into(window, Some(changed))
    }

    fn solve_into(&mut self, window: [Len; 2], mut changed: Option<&mut Vec<u32>>) -> usize {
        if !self.solved {
            self.reached.clear();
            let laid_out = { let _t = engine::timing::t(7); self.solve_all(window) };
            if let Some(changed) = changed { changed.extend(self.preorder(0)); changed.sort_unstable(); }
            return laid_out;
        }
        // A new window: an edit to the root's room, laid out as any edit.
        let before = self.window;
        if window != self.window {
            self.window = window;
            self.dirty.push(0);
        }
        // Mixed edits are sorted, deduplicated and filtered for removals
        // together at the end of solve_edits (including its fallback).
        if let Some(out) = changed.as_deref_mut() { out.append(&mut self.repositioned); }
        else { self.repositioned.clear(); }
        if self.dirty.is_empty() {
            self.reached.clear();
            if let Some(scratch) = &mut self.scratch { scratch.clear_passes(); }
            if let Some(out) = changed {
                out.sort_unstable();
                out.dedup();
            }
            return 0;
        }
        self.solve_edits(changed, before)
    }

    /// Lays out what the edits since the last solve can change: the engine
    /// ([`engine::propagate`]) over this tree's links and its kinds' rules.
    fn solve_edits(&mut self, changed: Option<&mut Vec<u32>>, before: [Len; 2]) -> usize {
        self.min_contents.clear();
        let mut dirty = core::mem::take(&mut self.dirty);
        for &slot in &dirty { self.drop_pure_mins(slot); }
        dirty.retain(|&slot| self.kind[slot as usize] != Kind::Free && (slot == 0 || self.parent[slot as usize] != NONE));
        // A node bounded by its min-content reads its whole subtree's,
        // which no member carries: an edit below it lays it out again.
        let edited = dirty.len();
        // Ancestors walked already: the walk from one is the same each time,
        // so it stops there (the walks cost the nodes above the edits once,
        // not once per edit below them).
        let mut walked = engine::Members::for_slots(self.kind.len(), edited);
        for k in 0..edited {
            let mut at = self.parent[dirty[k] as usize];
            while at != NONE {
                if walked.insert(at, 0).is_some() { break; }
                let frame = self.frame(at as usize);
                // Its parent reads that bound in its own fold.
                if frame.min_content_bounded(0) || frame.min_content_bounded(1) {
                    dirty.push(at);
                    if self.parent[at as usize] != NONE { dirty.push(self.parent[at as usize]); }
                }
                at = self.parent[at as usize];
            }
        }
        dirty.sort_unstable();
        dirty.dedup();
        // A parent whose children changed is reframed unless the room it
        // gives each one stands (`relink_keeps_room`).
        self.relinked.sort_unstable();
        self.relinked.dedup();
        let (relinked, reframe): (Vec<u32>, Vec<u32>) = self.relinked.iter().copied().partition(|&s| self.relink_keeps_room(s));
        self.reframed.extend(reframe);
        self.reframed.sort_unstable();
        self.reframed.dedup();
        self.added.sort_unstable();
        self.added.dedup();
        let relinked: Vec<u32> = relinked.into_iter().filter(|&s| !self.is_reframed(s)).collect();
        let mut scratch = self.scratch.take().unwrap_or_default();
        scratch.set_relinked(&relinked);
        engine::propagate_in(&*self, &dirty, &mut scratch);
        // Lengths along x that read lengths along y (a column wrap's width,
        // its lines' heights) can be the fixed point of a cycle across the
        // axes, one of several. A solve from scratch reaches the one its
        // first estimates lead to; this solve started from the lengths
        // kept, and may have reached another. Where it went back to x, the
        // tree is laid out from scratch, so that both give the same.
        // A transformed node fitted in its parent's room laid out: its own
        // box moves with that room, its slot not always, so what changed
        // under it is read from scratch too.
        if scratch.fed_back() || (0..2).any(|axis| scratch.lengths[axis].keys().any(|slot| (slot as usize) < self.kind.len() && self.kind[slot as usize] != Kind::Free && self.reads_room(slot as usize))) {
            self.scratch = Some(scratch);
            return self.solve_again(changed, before, dirty);
        }
        // What changed: each slot laid out, and the children that follow
        // them without being laid out (virtual: derived from their
        // parent's room), down their chains; read as they stood before
        // the lengths are kept (in the window before), and after.
        // Only the slots laid out are read here: a follower's size is a
        // function of its unchanged declaration and its parent's room, so it
        // can change only where its parent's size did, which the walk after
        // the lengths are kept follows down (`followers_changed`).
        let olds = changed.as_ref().map(|_| {
            let _t = engine::timing::t(4);
            let window = core::mem::replace(&mut self.window, before);
            // Both tables already have unique keys. Read their union in
            // first-occurrence order and reuse them for follower membership.
            let [x, y] = &scratch.lengths;
            let mut slots = Vec::with_capacity(x.len() + y.len());
            for slot in x.keys().chain(y.keys().filter(|&s| !x.contains(s))) {
                let s = slot as usize;
                if s < self.kind.len() && (s == 0 || self.parent[s] != NONE) { slots.push(slot); }
            }
            // Each run with its own memo (sizes read down from the root,
            // the ancestors its slots share read once in it).
            let olds = self.owned_map(&slots, |part| {
                let n = self.kind.len();
                let mut memo = [engine::Members::for_slots(n, part.len()), engine::Members::for_slots(n, part.len())];
                part.iter().map(|&slot| (slot, self.size_memo(slot as usize, &mut memo))).collect()
            });
            self.window = window;
            olds
        });
        // Under an edited slot, the followers derive from its edited
        // declaration: their sizes before cannot be read back, so they are
        // reported.
        let reframed = changed.is_some().then(|| {
            let mut out = Vec::new();
            // Its children all (what they derive from, and whether they
            // keep a length, may have changed with it), and below them the
            // followers.
            let mut stack: Vec<(u32, bool)> = self.reframed.iter().map(|&s| (s, true)).collect();
            while let Some((slot, edited)) = stack.pop() {
                out.push(slot);
                if (slot as usize) >= self.kind.len() { continue; }
                for c in self.child_slots(slot as usize) {
                    if edited || self.follows_room(c as usize, 0) || self.follows_room(c as usize, 1) { stack.push((c, false)); }
                }
            }
            out
        });
        // The slots whose keeping a length can have changed though no
        // length of theirs was laid out (`keep`).
        // A relinked parent's children that stayed read what they did: a
        // child's keeping reads its own declaration and its parent's (the
        // children added or moved are reframed), so only a reframed slot's
        // children are read again.
        // The ancestor walk is complete. Reuse its table for the next
        // set of slots, retaining both its capacity and its universe.
        let mut recheck = walked;
        recheck.reserve(self.reframed.len() + self.relinked.len());
        for &slot in self.reframed.iter().chain(&self.relinked) {
            if (slot as usize) >= self.kind.len() { continue; }
            recheck.insert(slot, 0);
        }
        for &slot in &self.reframed {
            if (slot as usize) >= self.kind.len() { continue; }
            for c in self.child_slots(slot as usize) { recheck.insert(c, 0); }
        }
        for slot in self.freed.drain(..) { recheck.insert(slot, 0); }
        // The roots themselves are the pending work list. Recheck is a
        // set, so sibling order is immaterial. A one marks an expanded
        // subtree, distinct from a slot queued above without its children.
        // Nested hides and repeated edits therefore visit each edge once.
        let mut pending = core::mem::take(&mut self.rekeep);
        while let Some(slot) = pending.pop() {
            let s = slot as usize;
            if s >= self.kind.len() || self.kind[s] == Kind::Free { continue; }
            if recheck.insert(slot, 1) != Some(1) {
                pending.extend(self.child_slots(s));
            }
        }
        self.rekeep = pending;
        self.reframed.clear();
        self.added.clear();
        self.relinked.clear();
        dirty.clear();
        self.dirty = dirty;
        self.reached.clear();
        // The union of the four tables' keys, each table's once: a key is
        // taken from the first table that has it (lookups, no sort).
        let [l0, l1] = &scratch.lengths;
        let [c0, c1] = &scratch.contents;
        self.reached.extend(l0.keys());
        self.reached.extend(l1.keys().filter(|&s| !l0.contains(s)));
        self.reached.extend(c0.keys().filter(|&s| !l0.contains(s) && !l1.contains(s)));
        self.reached.extend(c1.keys().filter(|&s| !l0.contains(s) && !l1.contains(s) && !c0.contains(s)));
        for axis in 0..2 { for (slot, content) in scratch.contents[axis].iter() { self.contents[axis].insert(slot, content); } }
        let mut memo = core::array::from_fn(|_| engine::Members::for_slots(self.kind.len(), 0));
        let laid_out = { let _t = engine::timing::t(5); self.keep_lengths(&scratch.lengths, recheck, &mut memo) };
        if let (Some(changed), Some(olds), Some(reframed)) = (changed, olds, reframed) {
            // Old entries are invalid after keeping the new lengths.
            for axis in &mut memo { axis.reserve(olds.len()); }
            { let _t = engine::timing::t(6); self.followers_changed(olds, &scratch.lengths, changed, &mut memo); }
            changed.extend(reframed);
            changed.sort_unstable();
            changed.dedup();
            changed.retain(|&slot| slot == 0 || self.parent[slot as usize] != NONE);
        }
        // The tables are kept for the next solve, unless far larger than the
        // tree (a solve's are at most a few times its slots).
        if scratch.capacity() <= (1 << 12).max(8 * self.kind.len()) { self.scratch = Some(scratch); }
        laid_out
    }

    /// Into `changed`, each slot of `olds` (slots laid out, with their
    /// sizes before) whose size moved, and below each slot whose size moved
    /// its followers (children whose length along some axis derives from
    /// its room) whose size moved with it, down their chains. A follower's
    /// size before is its derived lengths in its parent's room before (its
    /// declaration is unchanged: an edited one is reported apart) and its
    /// kept lengths, which no solve changed (it would be laid out).
    fn followers_changed(&self, olds: Vec<(u32, [Len; 2])>, laid: &[engine::Members; 2], changed: &mut Vec<u32>, memo: &mut [engine::Members; 2]) {
        let mut stack = olds;
        while let Some((slot, old)) = stack.pop() {
            let s = slot as usize;
            let new = self.size_memo(s, memo);
            if new == old { continue; }
            changed.push(slot);
            let (room_before, room_now) = (self.room(s, old), self.room(s, new));
            for c in self.child_slots(s) {
                let cs = c as usize;
                if laid[0].contains(c) || laid[1].contains(c) { continue; }
                let follows: [bool; 2] = core::array::from_fn(|axis| room_before[axis] != room_now[axis] && self.follows_room(cs, axis));
                if !follows[0] && !follows[1] { continue; }
                let now = self.size_memo(cs, memo);
                let before: [Len; 2] = core::array::from_fn(|axis| if follows[axis] { self.derived_length(cs, axis, room_before[axis]) } else { now[axis] });
                stack.push((c, before));
            }
        }
    }

    /// The tree laid out from scratch in place of an incremental solve,
    /// with what changed reported as that solve reports it: each slot whose
    /// size moved, and those under an edited one.
    fn solve_again(&mut self, changed: Option<&mut Vec<u32>>, before: [Len; 2], mut dirty: Vec<u32>) -> usize {
        let window = self.window;
        let olds = changed.as_ref().map(|_| {
            self.window = before;
            let olds: Vec<(u32, [Len; 2])> = self.preorder(0).into_iter().filter(|&slot| (slot as usize) < self.kind.len()).map(|slot| (slot, self.size_at(slot as usize))).collect();
            self.window = window;
            olds
        });
        let mut reframed: Vec<u32> = Vec::new();
        let mut stack: Vec<u32> = self.reframed.clone();
        while let Some(slot) = stack.pop() {
            reframed.push(slot);
            if (slot as usize) < self.kind.len() { stack.extend(self.child_slots(slot as usize)); }
        }
        self.reframed.clear();
        self.added.clear();
        self.relinked.clear();
        dirty.clear();
        let scratch = self.scratch.take();
        let laid_out = self.solve_all(window);
        self.scratch = scratch;
        self.dirty = dirty;
        // Every slot laid out: every place to read again.
        self.reached = self.preorder(0);
        self.reached.sort_unstable();
        if let (Some(changed), Some(olds)) = (changed, olds) {
            for (slot, old) in olds {
                if self.size_at(slot as usize) != old { changed.push(slot); }
            }
            changed.extend(reframed);
            changed.sort_unstable();
            changed.dedup();
            changed.retain(|&slot| slot == 0 || self.parent[slot as usize] != NONE);
        }
        laid_out
    }

    /// Keeps the lengths a propagation laid out (`new`, by axis); the
    /// number of slots laid out.
    fn keep_lengths(&mut self, new: &[engine::Members; 2], mut recheck: engine::Members, memo: &mut [engine::Members; 2]) -> usize {
        let touched = || new[0].keys().chain(new[1].keys().filter(|&slot| !new[0].contains(slot)));
        // The same lengths kept: written in place, each axis's own.
        let n = self.kind.len();
        let same = recheck.is_empty() && (0..2).all(|axis| self.kept[axis].covers(n)
            && touched().all(|slot| self.kept[axis].get(slot as usize) == self.keeps(slot as usize, axis)));
        if same {
            for axis in 0..2 {
                for (slot, length) in new[axis].iter() {
                    self.kept[axis].write(slot as usize, length);
                }
            }
            return touched().count();
        }
        // Else each touched slot's, the other axis's as it stood where only
        // one was laid out, and the columns rebuilt.
        let sized: Vec<(u32, [Len; 2])> = touched().map(|slot| match [new[0].get(slot), new[1].get(slot)] {
            [Some(x), Some(y)] => (slot, [x, y]),
            now => {
                let old = self.size_memo(slot as usize, memo);
                (slot, core::array::from_fn(|axis| now[axis].unwrap_or(old[axis])))
            }
        }).collect();
        // A laid out slot's parent reads it in whether it keeps a length
        // (`derived`: a box fitting no shown child). Its children read
        // only declarations (theirs, its own): a changed one is reframed,
        // and its children rechecked with it (`solve_edits`).
        for &(slot, _) in &sized {
            let s = slot as usize;
            if s >= self.kind.len() || self.kind[s] == Kind::Free { continue; }
            if self.parent[s] != NONE { recheck.insert(self.parent[s], 0); }
        }
        self.keep(&sized, Some(recheck));
        sized.len()
    }

    /// The slots the last solve laid out (a length or a kept content
    /// computed), each once, if it was incremental; nothing after a solve of
    /// the whole tree (the first, or from scratch). A child's place
    /// reads more than its siblings' sizes (a wrap breaks lines at what
    /// each asks for, a grid's content columns at their contents): below
    /// the parents of these, and of what
    /// [`solve_changes`](Self::solve_changes) reports, every place is as
    /// it was.
    pub fn reached(&self) -> &[u32] {
        &self.reached
    }

    /// The last incremental solve's passes, for diagnosis: each one's axis
    /// and the members it changed.
    #[doc(hidden)]
    pub fn last_passes(&self) -> Vec<(Axis, Vec<(u32, Len)>)> {
        self.scratch.as_ref().map_or(Vec::new(), |scratch| scratch.passes())
    }

    /// Whether slot `s` keeps its content along `axis` beside its length: it
    /// fits its content and a bound is its room.
    fn keeps_content_at(&self, s: usize, axis: Axis) -> bool {
        let frame = self.frame(s);
        matches!(frame.size[axis], Size::Fit | Size::Aspect(_)) && (frame.fill_bounded(axis) || frame.frac_bounded(axis))
    }

    /// Bound `b` of slot `s` along `axis`, a `Fill` bound being `room` and
    /// a fraction of `whole` (none where they are not known).
    fn resolve_bound(&self, s: usize, axis: Axis, b: Bound, room: Option<Len>, whole: Option<Len>) -> Option<Len> {
        match b {
            Bound::Px(v) => Some(v),
            Bound::Fill => room,
            Bound::Frac(f) => whole.map(|whole| Frame::of(f, whole)),
            Bound::MinContent => Some(self.min_content(s, axis)),
            // Its other length's: as its fold in this solve kept it, else
            // from that length as it stands (not folded again, it stood).
            Bound::Aspect(_) => self.aspect_floor(s, axis),
            Bound::Automatic if self.in_grid(s) => None,
            // Capped by a fixed size and a fixed maximum (css-flexbox §4.5).
            Bound::Automatic => {
                let frame = self.frame(s);
                let floor = self.min_content(s, axis);
                let floor = if let Size::Px(px) = frame.size[axis] { floor.min(px) } else { floor };
                Some(frame.px_max(axis).map_or(floor, |max| floor.min(max)))
            }
        }
    }

    /// `length` within slot `s`'s bounds along `axis` (its `Fill` bounds
    /// `room`, left out where `None`): the least wins where they cross.
    fn clamp_with(&self, s: usize, axis: Axis, length: Len, room: Option<Len>, whole: Option<Len>) -> Len {
        let frame = self.frame(s);
        let length = frame.max[axis].and_then(|b| self.resolve_bound(s, axis, b, room, whole)).map_or(length, |max| length.min(max));
        let length = frame.min[axis].and_then(|b| self.resolve_bound(s, axis, b, room, whole)).map_or(length, |min| length.max(min));
        self.capped(s, axis, length)
    }

    /// `length` within slot `s`'s fixed bounds (pixels, min-content).
    fn bound_at(&self, s: usize, axis: Axis, length: Len) -> Len {
        self.clamp_with(s, axis, length, None, None)
    }

    /// `length` within slot `s`'s bounds, a `Fill` bound being `room` and
    /// a fraction of `whole`.
    fn clamp_at(&self, s: usize, axis: Axis, length: Len, room: Len, whole: Len) -> Len {
        self.clamp_with(s, axis, length, Some(room), Some(whole))
    }

    /// Slot `s`'s minimum from a ratio along `axis`: as its fold in this
    /// solve kept it (else the solve's, in a hypothetical layout that did
    /// not fold it again), else from its other length as it stands.
    fn aspect_floor(&self, s: usize, axis: Axis) -> Option<Len> {
        self.min_got(s as u32, axis).or_else(|| self.min_contents.get(s as u32, axis))
            .or_else(|| self.aspect_min(s, axis, || self.length_at(s, 1 - axis)))
    }

    /// Slot `s`'s min-content length along `axis`: as folded in this solve,
    /// else from the kept lengths (its subtree unchanged).
    fn min_content(&self, s: usize, axis: Axis) -> Len {
        // The fold's, from this solve's lengths; else read from those kept,
        // not kept, as they may not be solved yet.
        use core::sync::atomic::Ordering::Relaxed;
        if let Some(v) = self.pure_mins.get(s).map(|m| m[axis].load(Relaxed)).filter(|&v| v != NO_MIN) { return v; }
        if let Some(v) = self.min_got(s as u32, axis) {
            sync::count_read();
            return v;
        }
        // Pure where this thread read no solved length meanwhile.
        let reads = sync::reads();
        let v = self.min_content_with(s, axis, None, None);
        if sync::reads() == reads && !sync::missed() && let Some(m) = self.pure_mins.get(s) { m[axis].store(v, Relaxed); }
        v
    }

    /// Drops the pure min-contents an edit to `slot` can change: its own
    /// and its ancestors'.
    fn drop_pure_mins(&mut self, slot: u32) {
        let mut at = slot;
        while at != NONE {
            if let Some(m) = self.pure_mins.get_mut(at as usize) { *m = [core::sync::atomic::AtomicI64::new(NO_MIN), core::sync::atomic::AtomicI64::new(NO_MIN)]; }
            at = self.parent.get(at as usize).copied().unwrap_or(NONE);
        }
    }

    /// Slot `s`'s min-content length along `axis`, its children's sizes
    /// read by `child` (else from the kept lengths).
    fn min_content_with(&self, s: usize, axis: Axis, child: Option<&dyn Fn(u32) -> Len>, live: Option<(&dyn Fn(u32, Axis) -> Len, &dyn Fn(u32, Axis) -> Len)>) -> Len {
        // Its own length and its children's contents across, this solve's
        // where a fold reads them, else those kept.
        let read = sync::count_read;
        if child.is_some() || live.is_some() { read(); }
        let own_across = |axis: Axis| { read(); live.map_or_else(|| self.length_at(s, axis), |(other, _)| other(s as u32, axis)) };
        let content_across = |c: u32, axis: Axis| { read(); live.map_or_else(|| self.read_content(c as usize, axis, self.length_at(c as usize, axis)), |(_, content_of)| content_of(c, axis)) };
        let regular = |c: u32| -> Len {
            match self.frame(c as usize).size[axis] {
                // In a grid, an automatic minimum sizes its tracks.
                Size::Fill | Size::Frac(_) if self.frame(c as usize).min[axis] == Some(Bound::Automatic) && self.in_grid(c as usize) => self.min_content(c as usize, axis),
                Size::Fill | Size::Frac(_) => 0,
                Size::Px(px) => px,
                Size::Fit | Size::Aspect(_) => { read(); match child {
                    Some(child) => child(c),
                    None => self.read_content(c as usize, axis, self.length_at(c as usize, axis)),
                } },
            }
        };
        // A child's min-content contribution: its own min-content where
        // that is its minimum and it has no fixed size, else its size,
        // within its fixed bounds.
        let contribution = |c: u32| -> Len {
            let frame = self.frame(c as usize);
            let measured = matches!(frame.min[axis], Some(Bound::MinContent | Bound::Automatic)) && !matches!(frame.size[axis], Size::Px(_));
            let input = if measured { self.min_content(c as usize, axis) } else { regular(c) };
            self.bound_at(c as usize, axis, input) + self.margins(c, axis)
        };
        let (own, children) = match self.decl_of(s) {
            Decl::Leaf(leaf) => (leaf.content.map_or(0, |content| content[axis]), 0),
            // Its longest word; across, its height at its width.
            Decl::Text(_) => (if axis == 0 { self.text_min_width(s) } else {
                let wrap = self.content_length(s, 0, own_across(0));
                self.text_size(s, Some(wrap)).1
            }, 0),
            Decl::Stack(stack) => {
                // Each shown child's contribution (each read, as each may
                // read solved lengths), summed and the largest.
                let (mut n, mut sum, mut largest) = (0 as Len, 0 as Len, None::<Len>);
                for c in self.shown(s) {
                    let v = contribution(c);
                    n += 1;
                    sum += v;
                    largest = Some(largest.map_or(v, |m| m.max(v)));
                }
                let along = axis == stack.axis;
                // A wrap gives each child a line of its own.
                let children = match (along, stack.wrap) {
                    // Fractions of itself solved as its content's are.
                    (true, None) => {
                        let gaps = stack.gap * (n - 1).max(0) - self.contour_saving(s, axis);
                        let content: Len = sum;
                        let fractions: Vec<(Len, u32)> = self.shown(s).filter_map(|c| match self.frame(c as usize).size[axis] { Size::Frac(f) => Some((f, c)), _ => None }).collect();
                        let children = if fractions.is_empty() { content } else {
                            let others = content - fractions.iter().map(|&(_, c)| self.bound_at(c as usize, axis, 0)).sum::<Len>();
                            fit_fractions(others, &fractions, &|c, v| self.bound_at(c as usize, axis, v))
                        };
                        children.max(0) + gaps
                    }
                    // Across a wrap: its lines at its own length along it,
                    // as its fold breaks and sizes them.
                    (false, Some(line_gap)) => {
                        let main = stack.axis;
                        let room = self.content_length(s, main, own_across(main));
                        let outer = |c: u32| -> [Len; 2] {
                            let mut o = [0; 2];
                            o[main] = self.asks(&stack, c, main, || content_across(c, main), Some(room));
                            // Its lines as laid out: each child at its size.
                            o[axis] = self.contribution_with(c as usize, axis, || regular(c));
                            o
                        };
                        let lines = self.lines(s, &stack, room, &outer);
                        lines.iter().map(|line| line.1).sum::<Len>() + line_gap * (lines.len() as Len - 1).max(0)
                    }
                    _ => largest.unwrap_or(0),
                };
                (0, children.max(0))
            }
            // Filled columns: one track's width.
            Decl::Grid(Grid { fill: Some(track), .. }) if axis == 0 => (0, track),
            Decl::Grid(grid) => {
                let grid = self.counted(s, &grid, own_across(0));
                let plan = self.grid_plan(s, &grid);
                match grid.template.filter(|t| axis == 0 && t.reads_items()) {
    // Tracks sized by their items, as CSS sizes them under a
                    // min-content constraint.
                    Some(template) => {
                        let sizes = self.content_columns(&grid, &template, &plan, Space::MinContent, &regular);
                        (0, Lines::Sized { sizes, gap: grid.gap[0] }.extent(0, usize::MAX))
                    }
                    None => (0, self.grid_content(&grid, &plan, axis, &contribution)),
                }
            }
        };
        self.outer_length(s, axis, own.max(children))
    }

    /// What grid item `c` of `length` asks of a track sized by its items
    /// along `axis`: with an automatic minimum, at least its min-content,
    /// uncapped by its size.
    fn track_floor(&self, c: u32, axis: Axis, length: Len) -> Len {
        if self.frame(c as usize).min[axis] == Some(Bound::Automatic) { length.max(self.min_content(c as usize, axis)) } else { length }
    }

    /// What wrap child `c` asks of its line's thickness along `axis` where
    /// the lines are placed: its contribution, an automatic minimum
    /// uncapped (as LayoutTree places lines; their sizes count it capped).
    fn across_line(&self, c: u32, axis: Axis, length: impl FnOnce() -> Len) -> Len {
        self.track_floor(c, axis, self.inner_contribution(c as usize, axis, length)) + self.margins(c, axis)
    }

    /// Slot `s`'s fold `content` along `axis` within its fixed bounds, except
    /// where it keeps its content: that is kept as it is (its size counts
    /// in its share's weight unbounded), and bounded where read.
    fn content_bound(&self, s: usize, axis: Axis, content: Len) -> Len {
        if self.keeps_content_at(s, axis) { content } else { self.bound_at(s, axis, content) }
    }

    /// What slot `s`'s parent reads of it along `axis` given its solved
    /// `length`: its content where it keeps one, else the length.
    fn read_content(&self, s: usize, axis: Axis, length: Len) -> Len {
        if self.keeps_content_at(s, axis) { self.contents[axis].get(s as u32).unwrap_or(length) } else { length }
    }

    /// A child's contribution to its stack's content along `axis`: its fixed
    /// length, its length where it fits its content, nothing where it fills.
    fn contribution(&self, c: usize, axis: Axis, length: Len) -> Len {
        self.contribution_with(c, axis, || length)
    }

    /// [`contribution`](Self::contribution), the length read only where it
    /// counts: a child that fits its content.
    #[inline]
    fn contribution_with(&self, c: usize, axis: Axis, length: impl FnOnce() -> Len) -> Len {
        self.inner_contribution(c, axis, length) + self.margins(c as u32, axis)
    }

    /// Child `c`'s margins along `axis`, together.
    fn margins(&self, c: u32, axis: Axis) -> Len {
        let m = self.item_of(c).margin[axis];
        m[0] + m[1]
    }

    /// [`contribution_with`](Self::contribution_with) without the margins.
    fn inner_contribution(&self, c: usize, axis: Axis, length: impl FnOnce() -> Len) -> Len {
        let frame = self.frame(c);
        match frame.size[axis] {
            Size::Px(px) => self.bound_at(c, axis, px),
            // A content kept beside its length is kept unbounded.
            Size::Fit | Size::Aspect(_) if frame.fill_bounded(axis) || frame.frac_bounded(axis) => self.bound_at(c, axis, length()),
            Size::Fit | Size::Aspect(_) => length(),
            // A child that fills, or is a fraction, takes what room there is:
            // it asks only for its minimum.
            // In a grid's cell an automatic minimum is no floor, but its
            // tracks size by the content.
            Size::Fill | Size::Frac(_) if frame.min[axis] == Some(Bound::Automatic) && self.in_grid(c) => self.bound_at(c, axis, self.min_content(c, axis)),
            Size::Fill | Size::Frac(_) => self.bound_at(c, axis, 0),
        }
    }

    /// Check which lengths to keep only for slots laid out or in `recheck`.
    /// Other slots retain their lengths. Without a set, check every slot.
    fn keep(&mut self, sized: &[(u32, [Len; 2])], recheck: Option<engine::Members>) {
        let Some(recheck) = recheck else { return self.keep_all(sized) };
        let n = self.kind.len();
        // The slots that can change keeping a length, in slot order.
        let mut candidates: Vec<u32> = sized.iter().map(|&(slot, _)| slot).chain(recheck.keys()).filter(|&slot| (slot as usize) < n).collect();
        candidates.sort_unstable();
        candidates.dedup();
        // All recheck keys are now in candidates. Keep the same table
        // for mapping laid-out slots to their new lengths on each axis.
        let mut inside = recheck;
        inside.reserve(sized.len());
        let mut flips: Vec<(u32, bool)> = Vec::new();
        for axis in 0..2 {
            if axis != 0 { inside.clear(); }
            for &(slot, size) in sized { inside.insert(slot, size[axis]); }
            flips.clear();
            for &slot in &candidates {
                let s = slot as usize;
                let old = self.kept[axis].get(s);
                // A slot not laid out keeps its length only if it kept one.
                let new = self.kind[s] != Kind::Free && (inside.contains(slot) || old) && self.keeps(s, axis);
                if new != old { flips.push((slot, new)); }
            }
            // The bits flipped, each in its block, and the lengths written.
            let kept = &mut self.kept[axis];
            kept.cover(n);
            for &(slot, on) in &flips {
                kept.flip(slot as usize, on, inside.get(slot).unwrap_or(0));
            }
            for &(slot, size) in sized {
                kept.write(slot as usize, size[axis]);
            }
        }
    }

    /// [`keep`](Self::keep) reading every slot's keeping a length again.
    fn keep_all(&mut self, sized: &[(u32, [Len; 2])]) {
        let n = self.kind.len();
        for axis in 0..2 {
            let kept = |tree: &Tree, s: usize| tree.keeps(s, axis);
            let same = sized.iter().all(|&(slot, _)| self.kept[axis].get(slot as usize) == kept(self, slot as usize))
                && self.kept[axis].covers(n);
            if same {
                for &(slot, size) in sized {
                    self.kept[axis].write(slot as usize, size[axis]);
                }
                continue;
            }
            let mut inside = engine::Members::for_slots(n, sized.len());
            for &(slot, size) in sized { inside.insert(slot, size[axis]); }
            let mut lengths = Vec::new();
            for s in 0..n {
                if let Some(length) = inside.get(s as u32) {
                    if kept(self, s) { lengths.push((s, length)); }
                } else if self.kind[s] != Kind::Free && self.kept[axis].get(s) && kept(self, s) {
                    lengths.push((s, self.kept[axis].length(s)));
                }
            }
            self.kept[axis] = Kept::build(n, lengths);
        }
    }

    /// Lays the whole tree out in `window`, as if nothing were known: for
    /// checking incremental solves.
    #[doc(hidden)]
    pub fn solve_from_scratch(&mut self, window: [Len; 2]) -> usize {
        self.solve_all(window)
    }

    /// Lays the whole tree out in `window`.
    fn solve_all(&mut self, window: [Len; 2]) -> usize {
        self.min_contents.clear();
        for m in &mut self.pure_mins { *m = [core::sync::atomic::AtomicI64::new(NO_MIN), core::sync::atomic::AtomicI64::new(NO_MIN)]; }
        let n = self.kind.len();
        self.window = window;
        self.dirty = Vec::new();
        self.repositioned.clear();
        self.reframed = Vec::new();
        self.added = Vec::new();
        self.relinked = Vec::new();
        self.rekeep = Vec::new();
        self.freed = Vec::new();
        self.scratch = None;
        // Every member stale, none kept: the engine computes them all.
        let order = self.preorder(0);
        self.kept = [Kept::default(), Kept::default()];
        let propagated = engine::propagate(&*self, &order);
        let new = propagated.lengths;
        for axis in 0..2 {
            self.contents[axis].clear();
            for (slot, content) in propagated.contents[axis].iter() { self.contents[axis].insert(slot, content); }
        }
        // Shown: in the preorder, under no hidden node (parents come first).
        let mut shown = Plane::with_len(n);
        for &slot in &order {
            let s = slot as usize;
            let parent_shown = s == 0 || shown.get(self.parent[s] as usize);
            if parent_shown && !self.frame(s).hidden { shown.set(s); }
        }
        // Kept where not derived, axis by axis, packed by slot.
        for axis in 0..2 {
            let lengths: Vec<(usize, Len)> = (0..n).filter(|&s| shown.get(s) && !self.derived(s, axis)).map(|s| (s, new[axis].get(s as u32).unwrap())).collect();
            self.kept[axis] = Kept::build(n, lengths);
        }
        self.solved = true;
        order.len()
    }

    /// `node`'s solved size, kept or derived from its parent's: turned or
    /// transformed, its own box (its slot is what its parent sees).
    pub fn size_of(&self, node: Node) -> [Len; 2] {
        let s = node.slot();
        if self.reframed(s) { return self.unturned(s, [0; 2], self.size_at(s)).1; }
        self.size_at(s)
    }

    /// Slot `s`'s solved length along `axis` alone: kept, or derived from
    /// its parent's along the same axis.
    fn length_at(&self, s: usize, axis: Axis) -> Len {
        if self.kept[axis].get(s) {
            return self.kept[axis].length(s);
        }
        let room = match self.parent[s] {
            NONE => self.window[axis],
            parent => self.room_along(parent as usize, s as u32, axis, self.solved_own(parent as usize, axis)),
        };
        self.derived_length(s, axis, room)
    }

    /// Slot `s`'s own box along `axis` as solved: its length, or where its
    /// size reads its parent's room, its local box (`Tree::local_box`).
    fn solved_own(&self, s: usize, axis: Axis) -> Len {
        if self.reads_room(s) { self.own_lengths(s, &|x, a| self.length_at(x as usize, a))[axis] } else { self.length_at(s, axis) }
    }

    /// `size_at`, each size it reads of an ancestor kept in `memo` (one
    /// table an axis): a walk over many slots under the same parents reads
    /// each parent's once.
    fn size_memo(&self, s: usize, memo: &mut [engine::Members; 2]) -> [Len; 2] {
        if let (Some(x), Some(y)) = (memo[0].get(s as u32), memo[1].get(s as u32)) { return [x, y]; }
        let mut room = None;
        let mut size = [0; 2];
        for axis in 0..2 {
            size[axis] = if self.kept[axis].get(s) {
                self.kept[axis].length(s)
            } else {
                let room = *room.get_or_insert_with(|| match self.parent[s] {
                    NONE => self.window,
                    parent => {
                        let p = self.size_memo(parent as usize, memo);
                        let own = if self.reads_room(parent as usize) { [0, 1].map(|axis| self.solved_own(parent as usize, axis)) } else { p };
                        self.room_for(parent as usize, s as u32, own)
                    }
                });
                self.derived_length(s, axis, room[axis])
            };
        }
        memo[0].insert(s as u32, size[0]);
        memo[1].insert(s as u32, size[1]);
        size
    }

    fn size_at(&self, s: usize) -> [Len; 2] {
        let mut room = None;
        core::array::from_fn(|axis| {
            if self.kept[axis].get(s) {
                return self.kept[axis].length(s);
            }
            let room = *room.get_or_insert_with(|| match self.parent[s] {
                NONE => self.window,
                parent => {
                    let own = if self.reads_room(parent as usize) { [0, 1].map(|axis| self.solved_own(parent as usize, axis)) } else { self.size_at(parent as usize) };
                    self.room_for(parent as usize, s as u32, own)
                }
            });
            self.derived_length(s, axis, room[axis])
        })
    }

    /// Every node's rectangle, `[x0, x1, y0, y1]` in window coordinates,
    /// in preorder: positions from the sizes, by one walk.
    pub fn walk(&self, mut visit: impl FnMut(Node, [Len; 4])) {
        // A hidden root shows nothing.
        if self.frame(0).hidden { return; }
        self.walk_below(0, [0, 0], |n, r| { visit(n, r); WalkStep::Enter });
    }

    /// [`walk`](Self::walk) over `node`'s subtree alone, `node` at
    /// `origin` (its corner, in window coordinates, as the whole walk
    /// places it): what a reader of rectangles walks again below the
    /// highest node an edit reached. Nothing when `node` is not in the
    /// tree or is hidden (itself or by an ancestor).
    pub fn walk_from(&self, node: Node, origin: [Len; 2], mut visit: impl FnMut(Node, [Len; 4])) {
        if !self.contains(node) || self.hidden_at(node.slot()) { return; }
        self.walk_below(node.slot, origin, |n, r| { visit(n, r); WalkStep::Enter });
    }

    /// [`walk_from`](Self::walk_from), entering a node's children only when
    /// `visit` returns true for it: a reader that keeps rectangles relative
    /// to their parents skips a subtree that only moved.
    pub fn walk_from_pruned(&self, node: Node, origin: [Len; 2], mut visit: impl FnMut(Node, [Len; 4]) -> bool) {
        if !self.contains(node) || self.hidden_at(node.slot()) { return; }
        self.walk_below(node.slot, origin, |n, r| if visit(n, r) { WalkStep::Enter } else { WalkStep::Skip });
    }

    /// [`walk`](Self::walk), entering a node's children only when `visit`
    /// returns true for it.
    pub fn walk_pruned(&self, mut visit: impl FnMut(Node, [Len; 4]) -> bool) {
        if self.frame(0).hidden { return; }
        self.walk_below(0, [0, 0], |n, r| if visit(n, r) { WalkStep::Enter } else { WalkStep::Skip });
    }

    /// [`walk_from_pruned`](Self::walk_from_pruned) where `visit` may also
    /// end its node's parent's walk ([`WalkStep::Rest`]): the node and every
    /// later sibling are passed over. For a parent whose later children
    /// move together ([`shifts_together`](Self::shifts_together)), a
    /// reader that sees one of them move by an amount and none after it
    /// changed can take them all as moved by that amount.
    pub fn walk_from_steps(&self, node: Node, origin: [Len; 2], visit: impl FnMut(Node, [Len; 4]) -> WalkStep) {
        if !self.contains(node) || self.hidden_at(node.slot()) { return; }
        self.walk_below(node.slot, origin, visit);
    }

    /// [`walk_pruned`](Self::walk_pruned) with [`WalkStep`]s.
    pub fn walk_steps(&self, visit: impl FnMut(Node, [Len; 4]) -> WalkStep) {
        if self.frame(0).hidden { return; }
        self.walk_below(0, [0, 0], visit);
    }

    /// Whether a stretch of `node`'s children whose sizes stand all move by
    /// the same amount whatever comes before them: a stack, unwrapped, not
    /// mirrored, that spaces its children by its gap alone, with no child
    /// placed freely; and the same across, where its own size across
    /// stands.
    pub fn shifts_together(&self, node: Node) -> bool {
        if !self.contains(node) { return false; }
        let s = node.slot();
        let Some(stack) = self.stack(s) else { return false };
        stack.wrap.is_none() && !stack.frame.flipped[0] && !stack.frame.flipped[1]
            && matches!(stack.arrange, Arrange::Start | Arrange::Center | Arrange::End)
            && self.summary(s).free == 0 && !self.places_by_shape(s)
    }

    /// Whether `node` takes room in its parent's flow: shown, and not
    /// placed freely. A child that does not is skipped by the walk, gap
    /// and all.
    pub fn in_flow(&self, node: Node) -> bool {
        self.contains(node) && !self.frame(node.slot()).hidden && !self.item_of(node.slot).free
    }

    /// How many shown children `node` lays out in its flow (kept for a
    /// wide container, else counted).
    pub fn shown_count(&self, node: Node) -> usize {
        if !self.contains(node) { return 0; }
        self.summary(node.slot()).count as usize
    }

    fn walk_below(&self, start: u32, start_origin: [Len; 2], mut visit: impl FnMut(Node, [Len; 4]) -> WalkStep) {
        // The walk's position: each open stack's slot, its content origin,
        // its content box as children fill it (never negative) and as they
        // are placed in it (negative when padding exceeds its size), where
        // its next child goes along its axis, and the extra between them.
        // Kept off its corners item by item, its middle items' content
        // corner and box and its first and last children; spaced by its
        // children's shapes, where the last one is.
        struct Open { slot: u32, origin: [Len; 2], room: [Len; 2], inner: [Len; 2], next: Len, between: Len, child: u32, places: Vec<[Len; 2]>, placed: usize, middle: Option<([Len; 2], [Len; 2], [u32; 2])>, band: Option<(Axis, Len, [u32; 2])>, nestle: Option<geometry::Nestle> }
        let mut path: Vec<Open> = Vec::new();
        let mut at = start;
        loop {
            let s = at as usize;
            let size = if path.is_empty() { self.size_at(s) } else {
                let room = path.last().map_or(self.window, |open| match open.band {
                    // A middle item kept off its parent's corners by itself:
                    // across, the band its parent's outline leaves it.
                    Some((cross, band, edges)) if !edges.contains(&at) && !self.item_of(at).free => { let mut room = open.room; room[cross] = band; room }
                    _ => open.room,
                });
                core::array::from_fn(|axis| if self.kept[axis].get(s) { self.kept[axis].length(s) } else { self.derived_length(s, axis, room[axis]) })
            };
            let origin = match path.last_mut() {
                None => start_origin,
                // Placed freely: in the content box, by itself.
                Some(open) if self.item_of(at).free => core::array::from_fn(|a| self.free_start(at, a, open.origin[a], open.inner[a], size[a])),
                // In a wrap or a grid: where its line or cell put it.
                Some(open) if !open.places.is_empty() => {
                    open.placed += 1;
                    let offset = open.places[open.placed - 1];
                    [open.origin[0] + offset[0], open.origin[1] + offset[1]]
                }
                Some(open) => {
                    let parent = self.stack(open.slot as usize).expect("an open node is a stack");
                    let (main, cross) = (parent.axis, 1 - parent.axis);
                    // A middle item kept off its parent's corners by itself.
                    let (corner, inner) = match open.middle { Some((corner, inner, edges)) if !edges.contains(&at) => (corner, inner), _ => (open.origin, open.inner) };
                    let mut origin = corner;
                    let margin = [self.logical_margin(at, 0), self.logical_margin(at, 1)];
                    origin[main] += open.next + margin[main][0];
                    open.next += margin[main][0] + size[main] + margin[main][1] + parent.gap + open.between;
                    let inside = inner[cross] - margin[cross][0] - margin[cross][1];
                    origin[cross] += margin[cross][0] + match self.item_of(at).align[cross] {
                        Align::Start => 0,
                        Align::Center => centered(origin[cross] + margin[cross][0], inside, size[cross]),
                        Align::End => inside - size[cross],
                    };
                    // A flipped frame: the arrangement mirrored; centered
                    // across, as it is.
                    let flipped = parent.frame.flipped;
                    if flipped[main] {
                        origin[main] = 2 * corner[main] + inner[main] - origin[main] - size[main];
                    }
                    if flipped[cross] {
                        origin[cross] = if self.item_of(at).align[cross] == Align::Center {
                            let m = self.item_of(at).margin[cross];
                            corner[cross] + m[0] + centered(corner[cross] + m[0], inner[cross] - m[0] - m[1], size[cross])
                        } else { 2 * corner[cross] + inner[cross] - origin[cross] - size[cross] };
                    }
                    // Spaced by shapes: back toward the one before.
                    if let Some(nestle) = &mut open.nestle { open.next += self.nestle(at, &mut origin, size, main == 0, nestle); }
                    origin
                }
            };
            // Turned or transformed: its own box, centred in its slot.
            let (origin, size) = self.unturned(s, origin, size);
            let step = visit(Node { slot: at, generation: self.generation[s] }, [origin[0], origin[0] + size[0], origin[1], origin[1] + size[1]]);
            // Spaced by shapes: a child with children of its own ends the
            // run its next sibling nestles against (each such
            // child's subtree sits between its siblings, and their spacing
            // starts afresh after it).
            if self.first_of(s) != NONE && let Some(Open { nestle: Some(nestle), .. }) = path.last_mut() { *nestle = geometry::Nestle::default(); }
            if step == WalkStep::Rest && let Some(open) = path.last_mut() && open.places.is_empty() {
                open.child = NONE;
            }
            let enter = step == WalkStep::Enter;
            let any = enter && (self.shown(s).next().is_some() || self.free_shown(s).next().is_some());
            if let Some(grid) = self.grid(s).filter(|_| any) {
                // Its padding, or its outline's insets.
                let padding = self.insets(s, size);
                let room = self.room(s, size);
                let inner: [Len; 2] = core::array::from_fn(|axis| size[axis] - padding[axis][0] - padding[axis][1]);
                // Its tracks placed in the box its insets leave (sized in its
                // region, a unit narrower at most).
                let tracks = if self.avoids(s) { inner.map(|v| v.max(0)) } else { room };
                let places = self.grid_places(s, &grid, tracks, inner, [origin[0] + padding[0][0], origin[1] + padding[1][0]]);
                path.push(Open { slot: at, origin: [origin[0] + padding[0][0], origin[1] + padding[1][0]], room, inner, next: 0, between: 0, child: self.first_of(s), places, placed: 0, middle: None, band: None, nestle: None });
            } else if let Some(stack) = self.stack(s).filter(|_| any) {
                // Its padding, or its outline's insets.
                let padding = self.insets(s, size);
                let room = self.room(s, size);
                // Arranged in its content box unclamped: with padding larger
                // than the box, the room is negative.
                let inner: [Len; 2] = core::array::from_fn(|axis| size[axis] - padding[axis][0] - padding[axis][1]);
                let (lead, between) = self.arrangement(s, &stack, inner, origin[stack.axis] + padding[stack.axis][0]);
                let places = match stack.wrap {
                    Some(line_gap) => self.wrap_places(s, &stack, line_gap, room, inner, [origin[0] + padding[0][0], origin[1] + padding[1][0]]),
                    None => Vec::new(),
                };
                let content = [origin[0] + padding[0][0], origin[1] + padding[1][0]];
                let middle = self.middle_frame(s, &stack, origin, size, content, inner);
                let cross = 1 - stack.axis;
                let band = middle.and_then(|_| self.middle_room(s, &stack, cross, size[cross])).map(|(band, edges)| (cross, band, edges));
                let nestle = self.nestles(s).then(geometry::Nestle::default);
                path.push(Open { slot: at, origin: content, room, inner, next: lead, between, child: self.first_of(s), places, placed: 0, middle, band, nestle });
            }
            // The next node in preorder: the next child of the innermost open
            // stack that has one left.
            loop {
                let Some(open) = path.last_mut() else { return };
                while open.child != NONE && self.frame(open.child as usize).hidden {
                    open.child = self.after(open.child);
                }
                if open.child != NONE {
                    at = open.child;
                    open.child = self.after(at);
                    break;
                }
                path.pop();
            }
        }
    }

    /// Grid slot `s`'s `grid` with its columns counted: filled ones from
    /// its width `width`, and with `fit` no more than its items span.
    fn counted(&self, s: usize, grid: &Grid, width: Len) -> Grid {
        let Some(track) = grid.fill else { return *grid };
        // In its content box: its region where it keeps off its corners.
        let padding = grid.frame.padding[0];
        let inner = if self.avoids(s) { self.content_length(s, 0, width) } else { width - padding[0] - padding[1] };
        let mut columns = fill_columns(inner, track, grid.gap[0]);
        if grid.fit {
            let spanned = self.shown(s).fold(0u32, |n, c| n.saturating_add(u32::from(self.item_of(c).span[0].max(1))));
            if spanned > 0 && spanned < columns { columns = spanned; }
        }
        Grid { columns, ..*grid }
    }

    /// Grid slot `s`'s shown items in flow placed in its `grid`'s columns
    /// (counted).
    fn grid_plan(&self, s: usize, grid: &Grid) -> Plan {
        let items: Vec<u32> = self.shown(s).collect();
        let columns = grid.column_count();
        let spans: Vec<[u16; 2]> = items.iter().map(|&c| self.item_of(c).span.map(|n| n.max(1))).collect();
        if !items.iter().any(|&c| self.item_of(c).placed()) {
            let cells = (0..items.len()).map(|k| [k % columns, k / columns]).collect();
            return Plan { rows: items.len().div_ceil(columns), items, cells, spans };
        }
        let placing: Vec<grid::Placing> = items.iter().map(|&c| { let item = self.item_of(c); grid::Placing { start: item.start, span: item.span } }).collect();
        let (cells, rows) = grid::place(&placing, columns);
        Plan { items, cells, spans, rows }
    }

    /// The columns of `grid`'s `template` (one with a track sized by its
    /// items) as CSS sizes them for its items as `plan` places them, in
    /// `space`, and automatic ones past it as far as they reach. `width`
    /// reads an item's width as it asks it, where it fits its content.
    fn content_columns(&self, grid: &Grid, template: &Tracks, plan: &Plan, space: Space, width: &dyn Fn(u32) -> Len) -> Vec<Len> {
        let pad = grid.frame.padding[0];
        // Its own fixed bounds, of its content box.
        let bound = |b: Option<Bound>| match b { Some(Bound::Px(v)) => Some((v - pad[0] - pad[1]).max(0)), _ => None };
        let inner = match space { Space::Definite(inner) => Some(inner), _ => None };
        let items: Vec<grid_sizing::SizingItem> = plan.items.iter().enumerate().map(|(k, &c)| {
            let frame = self.frame(c as usize);
            // Its bounds where they are lengths (an automatic minimum its
            // min-content); those of its parent's room are none.
            let resolved = |b: Option<Bound>| match b { Some(Bound::Px(v)) => Some(v), Some(Bound::MinContent | Bound::Automatic) => Some(self.min_content(c as usize, 0)), _ => None };
            let (minimum, maximum) = (resolved(frame.min[0]), resolved(frame.max[0]));
            let margin = self.margins(c, 0);
            let clamped = |size: Len| { let size = maximum.map_or(size, |m| size.min(m)); minimum.map_or(size, |m| size.max(m)) + margin };
            let auto_minimum = frame.min[0] == Some(Bound::Automatic);
            let item = |minimum, min_content, max_content| grid_sizing::SizingItem {
                start: plan.cells[k][0], span: plan.spans[k][0] as usize, minimum, auto_minimum: false, min_content, max_content, padding: frame.padding[0][0] + frame.padding[0][1],
            };
            match frame.size[0] {
                Size::Fit => {
                    let regular = width(c);
                    let min_content = if auto_minimum { minimum.unwrap_or(regular) } else { regular };
                    grid_sizing::SizingItem { auto_minimum, ..item(minimum.unwrap_or(0) + margin, clamped(min_content), clamped(regular)) }
                }
                Size::Fill | Size::Frac(_) => { let floor = minimum.unwrap_or(0) + margin; item(floor, floor, floor) }
                Size::Px(px) => { let size = clamped(px); item(size, size, size) }
                Size::Aspect(_) => { let size = clamped(width(c)); item(size, size, size) }
            }
        }).collect();
        grid_sizing::size_tracks(template.as_slice(), grid.gap[0], space, inner, bound(grid.frame.min[0]), bound(grid.frame.max[0]), &items)
    }

    /// Grid `grid`'s content along `axis`, padding aside, from its items'
    /// footprints there (`outer`, margins in), for a grid that
    /// fits its content: the cell each footprint asks of the tracks it
    /// spans (the gaps between them aside), the largest, is each equal
    /// track and each flexible track's unit; lanes reach their tallest.
    fn grid_content(&self, grid: &Grid, plan: &Plan, axis: Axis, outer: &dyn Fn(u32) -> Len) -> Len {
        let gap = grid.gap[axis];
        let rows = grid.rows.filter(|_| axis == 1);
        // Lanes: as far as they reach (over a template, rows or not: where
        // its chain of items ends).
        if axis == 1 && grid.lanes && (rows.is_none() || grid.template.is_some()) {
            return lanes(grid.column_count(), plan.items.iter().zip(&plan.spans).map(|(&c, span)| (outer(c), span[0])), gap).1;
        }
        let count = if axis == 0 { grid.column_count() } else { plan.rows };
        let cell = plan.items.iter().zip(&plan.spans).map(|(&c, span)| {
            let n = (span[axis] as usize).min(count.max(1)) as Len;
            nearest_even(outer(c) - (n - 1) * gap, n)
        }).fold(0, Len::max);
        match (grid.template.filter(|_| axis == 0), rows) {
            (Some(template), _) | (None, Some(template)) => grid::content_extent(template.as_slice(), cell, gap),
            (None, None) => (count as Len * cell + gap * (count as Len - 1)).max(0),
        }
    }

    /// Grid slot `s`'s tracks along `axis` in a content box `inner` long,
    /// for its items as `plan` places them in `grid` (counted): its
    /// template's, its parent's rows it spans, its row template's, or
    /// equal ones. `width` reads an item's width (a column sized by its
    /// items reads them); `parent_width`, its parent's (whose columns place
    /// it among the rows a subgrid spans).
    fn grid_lines(&self, s: usize, grid: &Grid, plan: &Plan, axis: Axis, inner: Len, width: &dyn Fn(u32) -> Len, parent_width: &dyn Fn() -> Len) -> Lines {
        let gap = grid.gap[axis];
        if axis == 0 {
            return match grid.template {
                Some(template) if template.reads_items() => Lines::Sized { sizes: self.content_columns(grid, &template, plan, Space::Definite(inner), width), gap },
                Some(template) => Lines::template(template.as_slice(), inner, gap),
                None => Lines::even(inner, grid.column_count(), gap),
            };
        }
        // Lanes have no rows: neither these nor a template apply.
        if grid.lanes { return Lines::even(inner, plan.rows, gap); }
        if grid.subgrid_rows {
            let (window, gap) = self.subgrid_rows(s, grid, parent_width);
            return Lines::template(window.as_slice(), inner, gap);
        }
        match grid.rows {
            Some(rows) => Lines::template(rows.as_slice(), inner, gap),
            None => Lines::even(inner, plan.rows, gap),
        }
    }

    /// Subgrid slot `s`'s rows (its `grid` has `subgrid_rows`) and the gap
    /// between them: its parent grid's rows of its row template it spans,
    /// with the parent's gap (none where it starts past them); else as many
    /// flexible ones as it spans (at most [`MAX_TRACKS`]), its own gap
    /// between. `parent_width`: its parent's width, whose columns place it.
    fn subgrid_rows(&self, s: usize, grid: &Grid, parent_width: &dyn Fn() -> Len) -> (Vec<Track>, Len) {
        let span = self.item_of(s as u32).span[1].max(1) as usize;
        let parent = self.parent[s];
        if parent != NONE && let Some(outer) = self.grid(parent as usize) && let Some(rows) = outer.rows {
            let outer = self.counted(parent as usize, outer, parent_width());
            let plan = self.grid_plan(parent as usize, &outer);
            let row = plan.items.iter().position(|&c| c == s as u32).map_or(0, |k| plan.cells[k][1]);
            return (grid::window(rows.as_slice(), row, span).to_vec(), outer.gap[1]);
        }
        (alloc::vec![Track::Fr(1); span.min(MAX_TRACKS)], grid.gap[1])
    }

    /// Where grid slot `s` places each item, from its content box's corner:
    /// its cell's corner, the item aligned in the cell on both axes; in
    /// lanes, across them where its lanes end.
    /// `corner` is the content box's corner in window coordinates.
    fn grid_places(&self, s: usize, grid: &Grid, room: [Len; 2], inner: [Len; 2], corner: [Len; 2]) -> Vec<[Len; 2]> {
        let grid = &self.counted(s, grid, self.size_at(s)[0]);
        let plan = self.grid_plan(s, grid);
        let width = |c: u32| self.read_content(c as usize, 0, self.size_at(c as usize)[0]);
        let parent_width = || self.size_at(self.parent[s] as usize)[0];
        let lines: [Lines; 2] = core::array::from_fn(|axis| self.grid_lines(s, grid, &plan, axis, room[axis], &width, &parent_width));
        // Lanes: each in the lanes that end highest, at its own height; a
        // subgrid's apart by its rows' gap (sized apart by its own).
        let landed = grid.lanes.then(|| {
            let gap = if grid.subgrid_rows { self.subgrid_rows(s, grid, &parent_width).1 } else { grid.gap[1] };
            lanes(grid.column_count(), plan.items.iter().zip(&plan.spans).map(|(&c, span)| (self.size_at(c as usize)[1] + self.margins(c, 1), span[0])), gap).0
        });
        let flipped = grid.frame.flipped;
        let own = self.size_at(s);
        plan.items.iter().enumerate().map(|(k, &c)| {
            let size = self.size_at(c as usize);
            let (at, span) = (plan.cells[k], plan.spans[k]);
            core::array::from_fn(|axis| {
                let (start, cell) = match (&landed, axis) {
                    (Some(landed), 0) => (lines[0].offset(landed[k].0), lines[0].extent(landed[k].0, span[0] as usize)),
                    (Some(landed), _) => (landed[k].1, size[1] + self.margins(c, 1)),
                    (None, _) => (lines[axis].offset(at[axis]), lines[axis].extent(at[axis], span[axis] as usize)),
                };
                // Cell by cell: toward the box's sides it is on, past it.
                let reach = if landed.is_some() { [0; 2] } else { self.item_reach(s, axis, own[axis], grid, &plan, k) };
                let (start, cell) = (start - reach[0], cell + reach[0] + reach[1]);
                let margin = self.logical_margin(c, axis);
                let (start, cell) = (start + margin[0], cell - margin[0] - margin[1]);
                place_in(flipped[axis], inner[axis], corner[axis], start, cell, size[axis], self.item_of(c).align[axis])
            })
        }).collect()
    }

    /// How far grid slot `s`'s item `k` of `plan` reaches past its cell
    /// along `axis` toward the box's sides (`cell_reach`).
    fn item_reach(&self, s: usize, axis: Axis, outer: Len, grid: &Grid, plan: &Plan, k: usize) -> [Len; 2] {
        let span = plan.spans[k].map(|n| n.max(1) as usize);
        self.cell_reach(s, axis, outer, plan.cells[k], span, [grid.column_count(), plan.rows.max(1)])
    }

    /// Grid `node`'s tracks as laid out: its columns' and its rows'
    /// `[start, end]` from its box's corner (along a flipped axis,
    /// mirrored),: equal tracks at least
    /// one. Its rows are its row template's or its parent's it spans, lanes
    /// or not. `None` for a node that is not a grid.
    pub fn grid_tracks(&self, node: Node) -> Option<[Vec<[Len; 2]>; 2]> {
        if !self.contains(node) { return None; }
        let s = node.slot();
        let grid = self.counted(s, self.grid(s)?, self.size_at(s)[0]);
        let size = self.size_at(s);
        let plan = self.grid_plan(s, &grid);
        let width = |c: u32| self.read_content(c as usize, 0, self.size_at(c as usize)[0]);
        let parent_width = || self.size_at(self.parent[s] as usize)[0];
        Some(core::array::from_fn(|axis| {
            let pad = grid.frame.padding[axis];
            let inner = (size[axis] - pad[0] - pad[1]).max(0);
            let lines = if axis == 1 && grid.lanes {
                let rows = Grid { lanes: false, ..grid };
                self.grid_lines(s, &rows, &plan, axis, inner, &width, &parent_width)
            } else { self.grid_lines(s, &grid, &plan, axis, inner, &width, &parent_width) };
            lines.edges().into_iter().map(|[start, end]| if grid.frame.flipped[axis] {
                [size[axis] - pad[1] - end, size[axis] - pad[1] - start]
            } else { [pad[0] + start, pad[0] + end] }).collect()
        }))
    }

    /// Grid item `node`'s first column and row as its grid placed it.
    /// `None` outside a grid, or hidden, or placed freely.
    pub fn grid_cell(&self, node: Node) -> Option<[u32; 2]> {
        if !self.contains(node) { return None; }
        let parent = self.parent[node.slot()];
        if parent == NONE { return None; }
        let grid = self.counted(parent as usize, self.grid(parent as usize)?, self.size_at(parent as usize)[0]);
        let plan = self.grid_plan(parent as usize, &grid);
        let k = plan.items.iter().position(|&c| c == node.slot)?;
        Some(plan.cells[k].map(|n| n as u32))
    }

    /// Where wrap slot `s` places each child, from its content box's corner:
    /// line by line, each child aligned across its line.
    /// `corner` is the content box's corner in window coordinates.
    fn wrap_places(&self, s: usize, stack: &Stack, line_gap: Len, room: [Len; 2], inner: [Len; 2], corner: [Len; 2]) -> Vec<[Len; 2]> {
        let (main, cross) = (stack.axis, 1 - stack.axis);
        let sizes: Vec<(u32, [Len; 2])> = self.shown(s).map(|c| (c, self.size_at(c as usize))).collect();
        // Broken as the solve broke them: by what each child asks for (a
        // child that fills asks only its minimum), not its final size.
        let lines = self.lines(s, stack, room[main], &|c| {
            let size = sizes.iter().find(|e| e.0 == c).map_or([0; 2], |e| e.1);
            let size: [Len; 2] = core::array::from_fn(|a| self.read_content(c as usize, a, size[a]));
            core::array::from_fn(|a| if a == main { self.asks(stack, c, a, || size[a], Some(room[main])) } else { self.across_line(c, a, || size[a]) })
        });
        let mut places = Vec::with_capacity(sizes.len());
        // The lines across: stretched into the room they leave, else
        // arranged in it.
        let n = lines.len() as Len;
        let total = lines.iter().map(|line| line.1).sum::<Len>() + line_gap * (n - 1).max(0);
        let free = inner[cross] - total;
        let (mut line_start, line_between, extra) = if stack.line_stretch && n > 0 && free > 0 {
            (0, 0, nearest_even(free, n))
        } else {
            let (lead, between) = arranged(stack.line_align, corner[cross], inner[cross], total, n);
            (lead, between, 0)
        };
        let mut at = 0;
        let last = lines.len().saturating_sub(1);
        for (k, (count, thick)) in lines.into_iter().enumerate() {
            let thick = thick + extra;
            // Along the line: arranged in the room it leaves; the last of
            // several as its own.
            let line = &sizes[at..at + count as usize];
            let used = line.iter().map(|&(c, size)| size[main] + self.margins(c, main)).sum::<Len>() + stack.gap * (count as Len - 1).max(0);
            let arrange = match stack.last_line { Some(arrange) if k > 0 && k == last => arrange, _ => stack.arrange };
            let (mut next, between) = arranged(arrange, corner[main], inner[main], used, count as Len);
            for &(c, size) in line {
                let margin = [self.logical_margin(c, 0), self.logical_margin(c, 1)];
                let inside = thick - margin[cross][0] - margin[cross][1];
                let mut place = [0; 2];
                let flipped = stack.frame.flipped;
                place[main] = place_in(flipped[main], inner[main], corner[main], next + margin[main][0], size[main], size[main], Align::Start);
                place[cross] = place_in(flipped[cross], inner[cross], corner[cross], line_start + margin[cross][0], inside, size[cross], self.item_of(c).align[cross]);
                places.push(place);
                next += margin[main][0] + size[main] + margin[main][1] + stack.gap + between;
            }
            at += count as usize;
            line_start += thick + line_gap + line_between;
        }
        places
    }

    /// Along `axis`, what `children` (in a line `gap` apart, in `room`) that
    /// share it get: those that fill or have a `Fill` bound: the room the others leave is shared by
    /// weight; one whose size its bounds (and its own size, where it has
    /// one) change is frozen there and the rest share again; the share
    /// left is the even share, and each one is then its size (the even
    /// share times its weight where it fills) within its bounds, a `Fill`
    /// bound being that too. A fraction takes its part of `fractions_of`.
    /// `own` gives a child's own size where it fits its content (unbounded).
    /// Emits each child and its share in order (`None`: it shares nothing).
    fn shares(&self, children: &[u32], axis: Axis, room: Len, gap: Len, fractions_of: Len, asks: &dyn Fn(u32) -> Len, own_size: &dyn Fn(u32) -> Len, mut emit: impl FnMut(u32, Option<Len>)) {
        let whole = Some(fractions_of);
        let mut taken = 0;
        // Each one that shares: its own size (none where it fills), and
        // where constrained, the least and most it takes and its weight.
        let (mut sharing, mut active) = self.take_share();
        sharing.clear();
        active.clear();
        let mut weight: Len = 0;
        let mut unconstrained = false;
        for (k, &c) in children.iter().enumerate() {
            let frame = self.frame(c as usize);
            if !frame.fills(axis) {
                taken += match frame.size[axis] {
                    // A fraction takes its part of the room.
                    Size::Frac(f) => self.clamp_with(c as usize, axis, Frame::of(f, fractions_of), None, whole) + self.margins(c, axis),
                    // With the room known, a fraction bound counts.
                    _ if frame.frac_bounded(axis) => self.clamp_with(c as usize, axis, asks(c) - self.margins(c, axis), None, whole) + self.margins(c, axis),
                    _ => asks(c),
                };
                continue;
            }
            let own = match frame.size[axis] {
                Size::Fill => None,
                Size::Px(px) => Some(px),
                Size::Frac(f) => Some(Frame::of(f, fractions_of)),
                Size::Fit | Size::Aspect(_) => Some(own_size(c)),
            };
            taken += self.margins(c, axis);
            let fill_weight = self.item_of(c).fill_weight;
            // Counted in units of its own size, where it has one.
            let w = match own {
                Some(own) if frame.rule[axis].content_unit && own > 0 => nearest_even(fill_weight * own, PX),
                _ => fill_weight,
            };
            // Its share where it is the room: the even share times its
            // weight, then (in units of its size) times that, each rounded.
            let unit = match own { Some(own) if frame.rule[axis].content_unit && own > 0 => Some(own), _ => None };
            sharing.push((k, own, unit));
            weight += w;
            // An automatic minimum floors its share uncapped by its fixed
            // size and maximum (which still cap it after).
            let min = match frame.min[axis] {
                Some(Bound::Automatic) if !self.in_grid(c as usize) => Some(self.min_content(c as usize, axis)),
                b => b.and_then(|b| self.resolve_bound(c as usize, axis, b, None, whole)),
            };
            let max = frame.max[axis].and_then(|b| self.resolve_bound(c as usize, axis, b, None, whole));
            if own.is_none() && min.is_none() && max.is_none() {
                unconstrained = true;
                continue;
            }
            let (mut lo, mut hi) = (min.unwrap_or(Len::MIN), max.unwrap_or(Len::MAX));
            if let Some(own) = own {
                if frame.max[axis] == Some(Bound::Fill) { hi = hi.min(own); } else { lo = lo.max(own.min(hi)); }
            }
            active.push((lo, hi, w));
        }
        // The room the gaps leave, at least nothing, less what the others
        // and the margins take.
        let gaps = if children.len() > 1 { gap * (children.len() as Len - 1) } else { 0 };
        let budget = (room - gaps).max(0) - taken;
        let even = even_share(budget, weight, &mut active, unconstrained).max(0);
        // Sharing indices are strictly increasing. Merge them with the
        // child walk instead of allocating a dense result for every stack.
        let mut entries = sharing.iter().copied().peekable();
        for (k, &c) in children.iter().enumerate() {
            let share = entries.next_if(|entry| entry.0 == k).map(|(_, own, unit)| {
                let fill = nearest_even(even * self.item_of(c).fill_weight, PX);
                let fill = unit.map_or(fill, |unit| nearest_even(fill * unit, PX));
                self.clamp_at(c as usize, axis, own.unwrap_or(fill), fill, fractions_of)
            });
            emit(c, share);
        }
        self.put_share((sharing, active));
    }

    /// What child `c` of a wrap asks for along `axis` when lines break: its
    /// contribution, except a child that fills across and fits its content
    /// along the wrap: its length at its unstretched width (what it asks for
    /// across) — its hypothetical size, as CSS breaks lines. Stretched to its
    /// line, its length then changes without moving it to another line: no
    /// cycle between lines, widths and heights.
    /// A fraction along the wrap asks for its part of the wrap's `room`.
    fn asks(&self, stack: &Stack, c: u32, axis: Axis, length: impl FnOnce() -> Len, room: Option<Len>) -> Len {
        let frame = self.frame(c as usize);
        let cross = 1 - stack.axis;
        if axis == stack.axis && let (Size::Frac(f), Some(room)) = (frame.size[axis], room) {
            return self.clamp_with(c as usize, axis, Frame::of(f, room), None, Some(room)) + self.margins(c, axis);
        }
        let asked = if axis == stack.axis && self.asked_hypothetically(stack, c) {
            self.bound_at(c as usize, axis, self.hypothetical(c, axis, cross, self.bound_at(c as usize, cross, 0))) + self.margins(c, axis)
        } else { self.contribution_with(c as usize, axis, length) };
        // With the wrap's room known, a fraction bound along it counts.
        match room {
            Some(room) if axis == stack.axis && frame.frac_bounded(axis) => self.clamp_with(c as usize, axis, asked - self.margins(c, axis), None, Some(room)) + self.margins(c, axis),
            _ => asked,
        }
    }

    /// Whether wrap `stack`'s child `c` asks along the wrap for its
    /// hypothetical length: it fills across and fits its content along.
    fn asked_hypothetically(&self, stack: &Stack, c: u32) -> bool {
        let frame = self.frame(c as usize);
        frame.size[1 - stack.axis] == Size::Fill && frame.size[stack.axis] == Size::Fit
    }

    /// `c`'s length along `axis` when its length along `across` is `given`:
    /// its subtree laid out by the engine as a tree of its own. Computed when
    /// asked, kept nowhere.
    fn hypothetical(&self, c: u32, axis: Axis, across: Axis, given: Len) -> Len {
        let mut lengths = [None; 2];
        lengths[across] = Some(given);
        let sub = Sub { tree: self, root: c, given: lengths };
        let order = self.preorder(c);
        // Its min-contents are the hypothetical's, at lengths of its own:
        // kept apart, so the solve does not read them as its own.
        // On a worker, the solve's table cannot be set aside: its own thread
        // lays it out.
        if sync::on_worker() { sync::miss(); return 0; }
        self.hypotheticals.with(|h| h.push(Default::default()));
        self.in_hypothetical.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        let length = engine::propagate(&sub, &order).lengths[axis].get(c).unwrap_or(0);
        self.in_hypothetical.fetch_sub(1, core::sync::atomic::Ordering::Relaxed);
        self.hypotheticals.with(|h| h.pop());
        length
    }

    /// Wrap slot `s`'s children broken into lines no longer than `room`
    /// along its axis, from their outer lengths (`outer(child)`, x and y):
    /// each line's children (as a count) and its thickness.
    fn lines(&self, s: usize, stack: &Stack, room: Len, outer: &dyn Fn(u32) -> [Len; 2]) -> Vec<(u32, Len)> {
        let (main, cross) = (stack.axis, 1 - stack.axis);
        let room = if stack.balance { self.balanced(s, stack, room, outer) } else { room };
        let mut lines: Vec<(u32, Len)> = Vec::new();
        let mut used = 0;
        for c in self.shown(s) {
            let o = outer(c);
            match lines.last_mut() {
                Some((count, thick)) if used + stack.gap + o[main] <= room => {
                    *count += 1;
                    *thick = (*thick).max(o[cross]);
                    used += stack.gap + o[main];
                }
                // A line is never thinner than nothing (a child's negative
                // margins can make its outer length so).
                _ => {
                    lines.push((1, o[cross].max(0)));
                    used = o[main];
                }
            }
        }
        lines
    }

    /// The length wrap slot `s` breaks its lines at, balanced, in `room`:
    /// the narrowest (to a bisection's 24 halvings from its widest child)
    /// that breaks them into no more lines than `room` does.
    fn balanced(&self, s: usize, stack: &Stack, room: Len, outer: &dyn Fn(u32) -> [Len; 2]) -> Len {
        let main = stack.axis;
        let extents: Vec<Len> = self.shown(s).map(|c| outer(c)[main]).collect();
        let count = |limit: Len| {
            let (mut lines, mut used) = (0usize, 0);
            for &e in &extents {
                if lines > 0 && used + stack.gap + e <= limit { used += stack.gap + e } else { lines += 1; used = e }
            }
            lines
        };
        let target = count(room);
        if target <= 1 { return room; }
        let widest = extents.iter().fold(0, |m, &e| m.max(e));
        let (mut lo, mut hi) = (widest.min(room), room);
        for _ in 0..24 {
            let mid = lo + nearest_even(hi - lo, 2);
            if count(mid) <= target { hi = mid } else { lo = mid }
        }
        hi
    }

    /// Where stack slot `s`'s first child goes along its axis, and the extra
    /// between children, from the room its children leave.
    /// `start`: where the content box starts along the axis, in window
    /// coordinates (centering rounds there).
    fn arrangement(&self, s: usize, stack: &Stack, room: [Len; 2], start: Len) -> (Len, Len) {
        if stack.arrange == Arrange::Start {
            return (0, 0);
        }
        let main = stack.axis;
        let (mut used, mut count) = (0, 0);
        for child in self.shown(s) {
            used += self.size_at(child as usize)[main] + self.margins(child, main);
            count += 1;
        }
        if count > 1 { used += stack.gap * (count - 1); }
        arranged(stack.arrange, start, room[main], used, count)
    }
}

/// The tree's kinds as the engine's rules: their links, which lengths they
/// keep, and their equations.
impl engine::Graph for Tree {
    #[cfg(feature = "std")]
    fn split(&self) -> Option<(&dyn Split, usize)> { self.split.as_ref().map(|(s, least)| (&**s, *least)) }

    fn bound(&self, s: u32, _axis: Axis) -> bool {
        let s = s as usize;
        self.kind[s] == Kind::Text && self.measures.get(self.payload[s] as usize).is_some_and(|m| m.as_ref().is_some_and(|m| !m.any_thread))
    }

    fn slots(&self) -> usize { self.kind.len() }

    fn parent(&self, s: u32) -> Option<u32> {
        let parent = self.parent[s as usize];
        (parent != NONE).then_some(parent)
    }

    fn kept(&self, s: u32, axis: Axis) -> bool {
        // Asked of the children a broadcast gives lengths: shown, under
        // shown parents up to the root.
        let s = s as usize;
        self.kind[s] != Kind::Free && !self.frame(s).hidden && !self.frame(0).hidden && !self.derived(s, axis)
    }

    fn previous(&self, s: u32, axis: Axis) -> Option<Len> {
        let s = s as usize;
        self.kept[axis].length_of(s)
    }

    fn current(&self, s: u32, axis: Axis) -> Len {
        self.length_at(s as usize, axis)
    }

    fn follows(&self, s: u32, axis: Axis) -> bool {
        let frame = self.frame(s as usize);
        matches!(frame.size[axis], Size::Fill | Size::Frac(_)) || frame.fill_bounded(axis) || frame.frac_bounded(axis)
    }

    fn keeps_content(&self, s: u32, axis: Axis) -> bool {
        self.keeps_content_at(s as usize, axis)
    }

    fn content(&self, s: u32, axis: Axis) -> Len {
        self.read_content(s as usize, axis, self.length_at(s as usize, axis))
    }

    fn fold(&self, s: u32, axis: Axis, other: &dyn Fn(u32, Axis) -> Len, content_of: &dyn Fn(u32, Axis) -> Len, child: &dyn Fn(u32) -> Len) -> Len {
        let i = s as usize;
        // Transformed and fitted in its parent's room: its footprint there,
        // from its parent's lengths as they stand (its parent gives it the
        // same from its own: `give_out`).
        if self.reads_room(i) { return self.slot_in(i, other)[axis]; }
        // Its min-content, where a bound reads it: folded with it.
        if self.frame(i).min_content_bounded(axis) {
            let v = self.min_content_with(i, axis, Some(child), Some((other, content_of)));
            if !sync::missed() { self.min_keep(s, axis, v); }
        }
        // From a ratio: the other axis's length, not the content.
        if let Size::Aspect(ratio) = self.frame(i).size[axis] {
            return self.content_bound(i, axis, aspect(axis, other(s, 1 - axis), ratio));
        }
        let content = match self.decl_of(i) {
            Decl::Leaf(leaf) => leaf.content.map_or(0, |content| content[axis]),
            // A grid that fits its content: its tracks as wide as its widest
            // item, with the gaps.
            // Filled columns: one track's width.
            Decl::Grid(Grid { fill: Some(track), .. }) if axis == 0 => track,
            Decl::Grid(grid) => {
                let grid = self.counted(i, &grid, if axis == 1 { other(s, 0) } else { 0 });
                let plan = self.grid_plan(i, &grid);
                // A template's flexible track takes an automatic minimum
                // uncapped; equal columns, and lanes over a template,
                // capped.
                let outer = |c: u32| {
                    let inner = self.inner_contribution(c as usize, axis, || child(c));
                    (if axis == 0 && grid.template.is_some() && !grid.lanes { self.track_floor(c, axis, inner) } else { inner }) + self.margins(c, axis)
                };
                match grid.template.filter(|t| axis == 0 && t.reads_items()) {
                    // Tracks sized by their items, as CSS sizes them under a
                    // max-content constraint.
                    Some(template) => Lines::Sized { sizes: self.content_columns(&grid, &template, &plan, Space::MaxContent, child), gap: grid.gap[0] }.extent(0, usize::MAX),
                    None => self.grid_content(&grid, &plan, axis, &outer),
                }
            }
            Decl::Text(_) => {
                if axis == 0 {
                    self.text_size(i, None).0
                } else {
                    let wrap = self.content_length(i, 0, other(s, 0));
                    self.text_size(i, Some(wrap)).1
                }
            }
            // A wrap across its axis: its lines at its own length along it.
            Decl::Stack(stack) if stack.wrap.is_some() && axis != stack.axis => {
                let main = stack.axis;
                let room = self.content_length(i, main, other(s, main));
                let outer = |c: u32| -> [Len; 2] {
                    let mut o = [0; 2];
                    o[main] = self.asks(&stack, c, main, || content_of(c, main), Some(room));
                    o[axis] = self.contribution_with(c as usize, axis, || child(c));
                    o
                };
                let lines = self.lines(i, &stack, room, &outer);
                let thick: Len = lines.iter().map(|line| line.1).sum();
                thick + stack.wrap.unwrap_or(0) * (lines.len() as Len - 1).max(0)
            }
            Decl::Stack(stack) => {
                let (mut content, mut count) = (0 as Len, 0);
                for c in self.shown(i) {
                    let outer = if stack.wrap.is_some() { self.asks(&stack, c, axis, || child(c), None) } else { self.contribution_with(c as usize, axis, || child(c)) };
                    content = if axis == stack.axis { content + outer } else { content.max(outer) };
                    count += 1;
                }
                let gaps = if axis == stack.axis && count > 1 { stack.gap * (count - 1) } else { 0 };
                // Spaced by their shapes: less what that saves.
                let gaps = gaps - self.contour_saving(i, axis);
                // Children that are a fraction of this content box less its
                // gaps (in a wrap too), along the axis: the box is what the
                // others take plus those fractions of itself, solved
                // from an estimate of nothing: each
                // fraction its bounds would change counts as that bound,
                // the rest are free, and the box is the fixed part over
                // what the free fractions leave; until it settles.
                if axis == stack.axis {
                    let fractions: Vec<(Len, u32)> = self.shown(i).filter_map(|c| {
                        match self.frame(c as usize).size[axis] { Size::Frac(f) => Some((f, c)), _ => None }
                    }).collect();
                    if !fractions.is_empty() {
                        let others = content - fractions.iter().map(|&(_, c)| self.bound_at(c as usize, axis, 0)).sum::<Len>();
                        content = fit_fractions(others, &fractions, &|c, v| self.bound_at(c as usize, axis, v));
                    }
                }
                // Negative margins pull its children to nothing at most;
                // the gaps come after.
                content.max(0) + gaps
            }
        };
        // Its minimum from a ratio: its other length's, kept for the bounds
        // its parent gives it by (after its maximum, as every minimum).
        let floor = self.aspect_min(i, axis, || other(s, 1 - axis));
        if let Some(floor) = floor && !sync::missed() { self.min_keep(s, axis, floor); }
        let outer = self.content_bound(i, axis, self.outer_length(i, axis, content));
        floor.map_or(outer, |min| outer.max(min))
    }

    /// Where `s` is transformed and fitted in its parent's room, or has
    /// children that are, [`give_out`](Tree::give_out) reads its own box
    /// (not its slot) as its lengths, and such a child's footprint as what
    /// it asks.
    fn broadcast(&self, s: u32, axis: Axis, own: Len, other: &dyn Fn(u32, Axis) -> Len, content_of: &dyn Fn(u32, Axis) -> Len, child: &dyn Fn(u32) -> Len, out: &mut dyn FnMut(u32, Len)) {
        let i = s as usize;
        let reads = self.reads_room(i);
        if !reads && (!self.container(i) || self.summary(i).reads_room == 0) { return self.give_out(s, axis, own, other, content_of, child, out); }
        // The lengths as solved, `s`'s own the one it is given.
        let solved = |x: u32, a: Axis| if x == s && a == axis { own } else { other(x, a) };
        let local = self.own_lengths(i, &solved);
        let other = |x: u32, a: Axis| if x == s { local[a] } else { other(x, a) };
        let footprint = |c: u32| self.reads_room(c as usize).then(|| self.slot_in(c as usize, &solved));
        let content_of = |c: u32, a: Axis| footprint(c).map_or_else(|| content_of(c, a), |slot| slot[a]);
        let child = |c: u32| footprint(c).map_or_else(|| child(c), |slot| slot[axis]);
        self.give_out(s, axis, local[axis], &other, &content_of, &child, out)
    }

    fn root(&self, axis: Axis, content: Len) -> Len {
        let window = self.window[axis];
        self.clamp_at(0, axis, match self.sized(0, axis) {
            Size::Px(px) => px,
            Size::Frac(f) => Frame::of(f, window),
            Size::Fill => window,
            Size::Fit | Size::Aspect(_) => content,
        }, window, window)
    }
    fn reads_across(&self, s: u32, axis: Axis) -> bool {
        // A length from a ratio reads the other; a text's height its width;
        // a wrap's thickness, its length.
        if matches!(self.frame(s as usize).size[axis], Size::Aspect(_)) || matches!(self.frame(s as usize).min[axis], Some(Bound::Aspect(_))) { return true; }
        let at = self.payload[s as usize] as usize;
        match self.kind[s as usize] {
            Kind::Text => axis == 1,
            Kind::Stack | Kind::Free => { let stack = &self.stacks.list[at]; stack.wrap.is_some() && axis != stack.axis }
            // Filled columns: its rows, its width. Lanes over a template:
            // its items' widths, their heights (those that follow its own).
            Kind::Grid => (axis == 1 && self.grids.list[at].fill.is_some()) || (axis == 0 && self.grids.list[at].template_lanes()),
            Kind::Leaf => false,
        }
    }

    fn reads_children_across(&self, s: u32, axis: Axis) -> bool {
        // A wrap's thickness: its children's lengths along its axis break
        // its lines.
        self.stack(s as usize).is_some_and(|stack| stack.wrap.is_some() && axis != stack.axis)
    }

    /// Where its parent gives its children their lengths along `axis`
    /// from its content box along both: it has children transformed and
    /// fitted in that box (`reads_room`).
    fn gives_across(&self, s: u32, axis: Axis) -> bool {
        let _ = axis;
        self.container(s as usize) && self.summary(s as usize).reads_room > 0
    }

    /// A subgrid's rows (in lanes, their gap): its parent's it spans, from
    /// the row its parent placed it in. Transformed and fitted in its
    /// parent's room: its own box, from its parent's on both axes.
    fn reads_parent(&self, s: u32, axis: Axis) -> bool {
        self.reads_room(s as usize) || axis == 1 && self.grid(s as usize).is_some_and(|grid| grid.subgrid_rows) && self.in_grid(s as usize)
    }

    /// Fitting its content, or bounded by its min-content (folded with it).
    fn min_kept(&self, s: u32, axis: Axis) -> Option<Len> {
        let frame = self.frame(s as usize);
        if matches!(frame.min[axis], Some(Bound::Aspect(_))) { self.aspect_floor(s as usize, axis) }
        else if frame.min_content_bounded(axis) { self.min_got(s, axis) } else { None }
    }

    fn sized_by_content(&self, s: u32, axis: Axis) -> bool {
        let frame = self.frame(s as usize);
        matches!(frame.size[axis], Size::Fit | Size::Aspect(_)) || frame.min_content_bounded(axis)
    }

    /// Only its words changed: its parent reads nothing of it but its fold.
    fn reshaped(&self, s: u32) -> bool {
        self.is_reframed(s)
    }

    /// A wrap breaks lines at its children's hypothetical sizes, and a grid
    /// in its template's lanes chooses each item's lane from the
    /// hypothetical heights of the items before it; these move with their
    /// subtrees though their folds stand: such a node reads its children
    /// so, and every node inside a child it lays out hypothetically reads
    /// its own children so for it.
    fn reads_folds(&self, s: u32) -> bool {
        // No stack wraps, no grid lays lanes over a template: none reads
        // its children's folds.
        if !self.any_wrap() { return false; }
        let laned = |a: usize| self.grid(a).is_some_and(Grid::template_lanes);
        let mut at = s;
        loop {
            let a = at as usize;
            if self.stack(a).is_some_and(|stack| stack.wrap.is_some()) || laned(a) { return at == s; }
            let parent = self.parent[a];
            if parent == NONE { return false; }
            if let Some(stack) = self.stack(parent as usize).filter(|stack| stack.wrap.is_some()) {
                return self.asked_hypothetically(&stack, at);
            }
            if laned(parent as usize) { return true; }
            at = parent;
        }
    }

    /// A stack that does not wrap: along its axis, the content was the sum of
    /// the children's contributions and the gaps, so it moves by theirs;
    /// across, the largest, so it holds unless that one shrank. Not with
    /// fractions along it (the content solves for itself), nor where its
    /// bounds clamped it (what it fit is lost), nor where a child changed
    /// its declaration or place.
    fn fold_changed(&self, s: u32, axis: Axis, was: Len, changes: &[(u32, Len, Len)]) -> Option<Len> {
        // A length from a ratio is no fold of its children; nor is one whose
        // room or gaps read their shapes.
        if matches!(self.frame(s as usize).size[axis], Size::Aspect(_)) || matches!(self.frame(s as usize).min[axis], Some(Bound::Aspect(_))) || self.reads_shapes(s as usize) || self.gives_across(s, axis) { return None; }
        if self.frame(s as usize).min_content_bounded(axis) || self.keeps_content_at(s as usize, axis) || changes.iter().any(|&(c, _, _)| self.keeps_content_at(c as usize, axis)) { return None; }
        // A child bounded by its min-content counts it as its fold left it,
        // before and after alike: no difference to fold.
        if changes.iter().any(|&(c, _, _)| self.frame(c as usize).min_content_bounded(axis)) { return None; }
        if let Some(grid) = self.even_grid(s as usize, axis, changes) {
            // Equal tracks, each the largest item's: the largest again.
            let frame = &grid.frame;
            if frame.px_min(axis).is_some_and(|min| was <= min) || frame.px_max(axis).is_some_and(|max| was >= max) { return None; }
            let padding = frame.padding[axis][0] + frame.padding[axis][1];
            let tracks = grid.even_tracks(axis, self.summary(s as usize).count as usize) as Len;
            let gaps = grid.gap[axis] * (tracks - 1);
            let spanned = was - padding - gaps;
            if spanned % tracks != 0 { return None; }
            let largest = self.largest_again(axis, spanned / tracks, changes)?;
            return Some(self.bound_at(s as usize, axis, tracks * largest + gaps + padding));
        }
        let stack = self.plain_stack(s as usize, changes)?;
        let frame = &stack.frame;
        if frame.px_min(axis).is_some_and(|min| was <= min) || frame.px_max(axis).is_some_and(|max| was >= max) { return None; }
        let padding = frame.padding[axis][0] + frame.padding[axis][1];
        let count = self.summary(s as usize).count as Len;
        // Children added since: no contribution before, and one gap each.
        let added = changes.iter().filter(|&&(c, _, _)| self.is_added(c) && !self.frame(c as usize).hidden && !self.item_of(c).free).count() as Len;
        let gaps_at = |count: Len| if axis == stack.axis { stack.gap * (count - 1).max(0) } else { 0 };
        let content = was - padding - gaps_at(count - added);
        // Children floored at nothing: what they summed is lost.
        if content <= 0 { return None; }
        let shown = changes.iter().filter(|&&(c, _, _)| !self.frame(c as usize).hidden && !self.item_of(c).free);
        let contribution = |c: u32, length: Len| self.contribution(c as usize, axis, length);
        let content = if axis == stack.axis {
            if self.summary(s as usize).frac[axis] > 0 { return None; }
            content + shown.map(|&(c, old, new)| if self.is_added(c) { contribution(c, new) } else { contribution(c, new) - contribution(c, old) }).sum::<Len>()
        } else {
            self.largest_again(axis, content, changes)?
        };
        Some(self.bound_at(s as usize, axis, content.max(0) + gaps_at(count) + padding))
    }

    /// A stack that does not wrap: each child's length follows from its own,
    /// and from the room where it fills or is a fraction. With no such
    /// children, or the room as it stood, the others' stand; except that a
    /// share along the axis moves with every other's contribution.
    fn broadcast_changed(&self, s: u32, axis: Axis, own: Len, room_same: bool, changes: &[(u32, Len, Len)], out: &mut dyn FnMut(u32, Len)) -> bool {
        // Its room reads its children's shapes; or it gives children their
        // footprints from its content box on both axes.
        if self.reads_shapes(s as usize) || self.gives_across(s, axis) { return false; }
        if changes.iter().any(|&(c, _, _)| { let f = self.frame(c as usize); f.fill_bounded(axis) || f.frac_bounded(axis) || f.min_content_bounded(axis) || matches!(f.min[axis], Some(Bound::Aspect(_))) || self.item_of(c).free }) { return false; }
        if let Some(grid) = self.even_grid(s as usize, axis, changes) {
            // Equal cells: each from the room alone.
            let summary = self.summary(s as usize);
            if !room_same && summary.fill[axis] + summary.frac[axis] + summary.free > 0 { return false; }
            let padding = grid.frame.padding[axis];
            let cell = Lines::even((own - padding[0] - padding[1]).max(0), grid.even_tracks(axis, summary.count as usize), grid.gap[axis]).extent(0, 1);
            for &(c, _, new) in changes {
                let frame = self.frame(c as usize);
                if frame.hidden { continue; }
                out(c, match frame.size[axis] {
                    Size::Px(px) => frame.bound(axis, px),
                    Size::Frac(f) => frame.bound(axis, Frame::of(f, cell)),
                    Size::Fit | Size::Aspect(_) => new,
                    Size::Fill => frame.bound(axis, (cell - self.margins(c, axis)).max(0)),
                });
            }
            return true;
        }
        let Some(stack) = self.plain_stack(s as usize, changes) else { return false };
        let main = stack.axis;
        let padding = stack.frame.padding[axis];
        let room = (own - padding[0] - padding[1]).max(0);
        let summary = self.summary(s as usize);
        if !room_same && summary.fill[axis] + summary.frac[axis] + summary.free > 0 { return false; }
        let mut givens: Vec<(u32, Len)> = Vec::with_capacity(changes.len());
        let mut moved = 0;
        for &(c, old, new) in changes {
            let frame = self.frame(c as usize);
            if frame.hidden { continue; }
            if self.is_added(c) {
                // A new child: its contribution and a gap more along the
                // axis, and a count more that fractions divide by.
                if axis == main && summary.frac[axis] > 0 { return false; }
                moved += self.contribution(c as usize, axis, new) + if axis == main { stack.gap } else { 0 };
            } else {
                moved += self.contribution(c as usize, axis, new) - self.contribution(c as usize, axis, old);
            }
            givens.push((c, match frame.size[axis] {
                Size::Px(px) => frame.bound(axis, px),
                Size::Frac(f) if axis == main => frame.bound(axis, Frame::of(f, room - stack.gap * (summary.count as Len - 1).max(0))),
                Size::Frac(f) => frame.bound(axis, Frame::of(f, room)),
                Size::Fit | Size::Aspect(_) => new,
                Size::Fill if axis == main => return false,
                Size::Fill => frame.bound(axis, (room - self.margins(c, axis)).max(0)),
            }));
        }
        if axis == main && moved != 0 && summary.fill[axis] > 0 { return false; }
        for (c, given) in givens { out(c, given); }
        true
    }
}

impl Tree {
    /// The broadcast ([`engine::Graph::broadcast`]): `s`'s children's
    /// lengths along `axis` from its own, `own`.
    fn give_out(&self, s: u32, axis: Axis, own: Len, other: &dyn Fn(u32, Axis) -> Len, content_of: &dyn Fn(u32, Axis) -> Len, child: &dyn Fn(u32) -> Len, out: &mut dyn FnMut(u32, Len)) {
        let i = s as usize;
        // Free children: in the content box, as across a stack.
        {
            let room = self.content_length(i, axis, own);
            for c in self.free_shown(i) {
                let inside = (room - self.margins(c, axis)).max(0);
                out(c, self.clamp_at(c as usize, axis, match self.sized(c as usize, axis) {
                    Size::Px(px) => px,
                    Size::Frac(f) => Frame::of(f, room),
                    Size::Fit | Size::Aspect(_) => child(c),
                    Size::Fill => inside,
                }, inside, room));
            }
        }
        if let Some(grid) = self.grid(i) {
            let grid = self.counted(i, grid, if axis == 0 { own } else { other(s, 0) });
            // Each item in its cell: the tracks it spans.
            let room = self.content_length(i, axis, own);
            let plan = self.grid_plan(i, &grid);
            let width = |c: u32| if axis == 0 { child(c) } else { other(c, 0) };
            let parent_width = || other(self.parent[i], 0);
            let lines = self.grid_lines(i, &grid, &plan, axis, room, &width, &parent_width);
            let given = |c: u32, cell: Len| {
                let inside = (cell - self.margins(c, axis)).max(0);
                self.clamp_at(c as usize, axis, match self.sized(c as usize, axis) {
                    Size::Px(px) => px,
                    // A fraction of its cell.
                    Size::Frac(f) => Frame::of(f, cell),
                    Size::Fit | Size::Aspect(_) => child(c),
                    Size::Fill => inside,
                }, inside, cell)
            };
            // Lanes over a template: each item as wide as its lanes' tracks,
            // its lane where the items before it end at the heights their
            // widths give them, chained: its subtree's
            // at its width, in its cell down the grid's rows as the grid is
            // high (its height changed, its items' widths are laid out
            // again: `reads_across`). Where the grid's height reads its
            // lanes and the item's its cell (a cycle), its subtree's alone.
            if axis == 0 && grid.template_lanes() {
                let fit = engine::Graph::sized_by_content(self, s, 1);
                let pad = grid.frame.padding[1];
                let rows = (!fit).then(|| self.grid_lines(i, &grid, &plan, 1, (other(s, 1) - pad[0] - pad[1]).max(0), &width, &parent_width));
                lanes_by(grid.column_count(), plan.spans.iter().map(|span| span[0]), grid.gap[1], |k, lane| {
                    let c = plan.items[k];
                    let length = given(c, lines.extent(lane, plan.spans[k][0] as usize));
                    out(c, length);
                    let content = self.hypothetical(c, 1, 0, length);
                    let height = match &rows {
                        Some(rows) => {
                            let cell = rows.extent(plan.cells[k][1], plan.spans[k][1] as usize);
                            let inside = (cell - self.margins(c, 1)).max(0);
                            self.clamp_at(c as usize, 1, match self.sized(c as usize, 1) {
                                Size::Px(px) => px,
                                Size::Frac(f) => Frame::of(f, cell),
                                Size::Fit | Size::Aspect(_) => content,
                                Size::Fill => inside,
                            }, inside, cell)
                        }
                        None => content,
                    };
                    height + self.margins(c, 1)
                });
                return;
            }
            for (k, &c) in plan.items.iter().enumerate() {
                // Cell by cell: toward the box's sides it is on, past it.
                let reach = self.item_reach(i, axis, own, &grid, &plan, k);
                out(c, given(c, lines.extent(plan.cells[k][axis], plan.spans[k][axis] as usize) + reach[0] + reach[1]));
            }
            return;
        }
        let Some(stack) = self.stack(i) else { return };
        let room = self.content_length(i, axis, own);
        let main = stack.axis;
        // Collected where shared out (along the axis, or by lines);
        // across, each is given the room alone.
        let mut children = self.take_kids();
        children.clear();
        if axis == main || stack.wrap.is_some() { children.extend(self.shown(i)); }
        let count = if axis == main || stack.wrap.is_some() { children.len() } else { self.shown(i).count() };
        let gaps = stack.gap * (count as Len - 1).max(0);
        let given = |c: u32, share: Option<Len>, across: Len| {
            let frame = self.frame(c as usize);
            // Along the axis, one that shares takes its share.
            if axis == main && frame.fills(axis) { return share.unwrap_or(0); }
            // Across, it fills the room its margins leave; a fraction is
            // of the whole.
            let inside = (across - self.margins(c, axis)).max(0);
            // Along the axis, a fraction is of the room less the gaps;
            // across, of the room, or in a wrap of its line.
            let whole = if axis == main { room - gaps } else { across };
            self.clamp_at(c as usize, axis, match self.sized(c as usize, axis) {
                Size::Px(px) => px,
                Size::Frac(f) => Frame::of(f, whole),
                Size::Fit | Size::Aspect(_) => child(c),
                Size::Fill => inside,
            }, inside, whole)
        };
        if stack.wrap.is_some() {
            // Line by line: along the axis, a line's children that fill
            // share what its others leave; across, they take its thickness.
            let main_room = if axis == main { room } else { self.content_length(i, main, other(s, main)) };
            let outer = |c: u32| -> [Len; 2] {
                let mut o = [0; 2];
                for a in 0..2 {
                    let length = || if a == axis { child(c) } else { content_of(c, a) };
                    o[a] = if a == main { self.asks(stack, c, a, length, Some(main_room)) } else { self.contribution_with(c as usize, a, length) };
                }
                o
            };
            let lines = self.lines(i, &stack, main_room, &outer);
            let mut at = 0;
            for (count, thick) in lines {
                let line = &children[at..at + count as usize];
                at += count as usize;
                // Along the line, what each child asks for is its final
                // length: a child that fills across keeps its hypothetical
                // length when stretched (its content overflows), as CSS.
                let asks = |c: u32| self.asks(&stack, c, axis, || child(c), Some(room));
                let own = |c: u32| if self.asked_hypothetically(&stack, c) {
                    self.hypothetical(c, axis, 1 - axis, self.bound_at(c as usize, 1 - axis, 0))
                } else { child(c) };
                if axis != main {
                    for &c in line { out(c, given(c, None, thick)); }
                    continue;
                }
                self.shares(line, axis, room, stack.gap, room, &asks, &own, |c, share| {
                    let frame = self.frame(c as usize);
                    let length = match frame.size[axis] {
                        _ if frame.fills(axis) => given(c, share, thick),
                        // A fraction of the wrap's room.
                        Size::Frac(f) => self.clamp_with(c as usize, axis, Frame::of(f, room), None, Some(room)),
                        _ => self.clamp_with(c as usize, axis, asks(c) - self.margins(c, axis), None, Some(room)),
                    };
                    out(c, length);
                });
            }
            self.put_kids(children);
            return;
        }
        let asks = |c: u32| self.contribution_with(c as usize, axis, || child(c));
        if axis == main {
            self.shares(&children, axis, room, stack.gap, room - gaps, &asks, child,
                |c, share| out(c, given(c, share, room)));
        } else {
            // Kept off its corners item by item: its middle items across in
            // the band its outline leaves them.
            let middle = self.middle_room(i, stack, axis, own);
            for c in self.shown(i) {
                let across = match middle { Some((band, edges)) if !edges.contains(&c) => band, _ => room };
                out(c, given(c, None, across));
            }
        }
        self.put_kids(children);
    }

    /// The largest of the shown children's contributions along `axis`, the
    /// `largest` before the `changes`: `None` where that one shrank (the next
    /// largest is not known).
    fn largest_again(&self, axis: Axis, largest: Len, changes: &[(u32, Len, Len)]) -> Option<Len> {
        let mut now = largest;
        for &(c, old, new) in changes {
            if self.frame(c as usize).hidden || self.item_of(c).free { continue; }
            let new = self.contribution(c as usize, axis, new);
            // An added child had no contribution to shrink from.
            if self.is_added(c) { now = now.max(new); continue; }
            let old = self.contribution(c as usize, axis, old);
            if old == largest && new < old { return None; }
            now = now.max(new);
        }
        Some(now)
    }

    /// Slot `s`'s declaration when it is a grid of equal tracks along `axis`
    /// (no template there, no rows of another's) whose items each take the
    /// next cell, and none of the `changes`' children changed declaration
    /// or place.
    fn even_grid(&self, s: usize, axis: Axis, changes: &[(u32, Len, Len)]) -> Option<&Grid> {
        if self.kind[s] != Kind::Grid { return None; }
        let grid = &self.grids.list[self.payload[s] as usize];
        if !grid.even_along(axis) || grid.uneven() || changes.iter().any(|&(c, _, _)| self.is_reframed(c)) || self.summary(s).placed > 0 { return None; }
        Some(grid)
    }

    /// Slot `s`'s declaration when it is a stack that does not wrap and none
    /// of the `changes`' children changed declaration or place, other than
    /// by being added (folded in as new contributions).
    fn plain_stack(&self, s: usize, changes: &[(u32, Len, Len)]) -> Option<&Stack> {
        if self.kind[s] != Kind::Stack { return None; }
        let stack = &self.stacks.list[self.payload[s] as usize];
        if stack.wrap.is_some() || changes.iter().any(|&(c, _, _)| self.is_reframed(c) && !self.is_added(c)) { return None; }
        Some(stack)
    }
}

/// A node's subtree as a tree of its own, its root given a length along an
/// axis: what the engine lays out for a hypothetical size.
struct Sub<'a> {
    tree: &'a Tree,
    root: u32,
    given: [Option<Len>; 2],
}

impl engine::Graph for Sub<'_> {
    fn top(&self) -> u32 { self.root }
    fn parent(&self, s: u32) -> Option<u32> {
        if s == self.root { None } else { engine::Graph::parent(self.tree, s) }
    }
    // Every member computed afresh: none kept, none earlier.
    fn kept(&self, _: u32, _: Axis) -> bool { true }
    fn previous(&self, _: u32, _: Axis) -> Option<Len> { None }
    fn current(&self, s: u32, axis: Axis) -> Len { engine::Graph::current(self.tree, s, axis) }
    fn follows(&self, s: u32, axis: Axis) -> bool { engine::Graph::follows(self.tree, s, axis) }
    fn fold(&self, s: u32, axis: Axis, other: &dyn Fn(u32, Axis) -> Len, content: &dyn Fn(u32, Axis) -> Len, child: &dyn Fn(u32) -> Len) -> Len {
        engine::Graph::fold(self.tree, s, axis, other, content, child)
    }
    fn broadcast(&self, s: u32, axis: Axis, own: Len, other: &dyn Fn(u32, Axis) -> Len, content: &dyn Fn(u32, Axis) -> Len, child: &dyn Fn(u32) -> Len, out: &mut dyn FnMut(u32, Len)) {
        engine::Graph::broadcast(self.tree, s, axis, own, other, content, child, out)
    }
    fn root(&self, axis: Axis, content: Len) -> Len {
        let frame = self.tree.frame(self.root as usize);
        match (self.given[axis], frame.size[axis]) {
            (Some(given), _) => given,
            (None, Size::Px(px)) => self.tree.bound_at(self.root as usize, axis, px),
            // Along the wrap it fits its content.
            (None, _) => self.tree.content_bound(self.root as usize, axis, content),
        }
    }
    fn reads_across(&self, s: u32, axis: Axis) -> bool { engine::Graph::reads_across(self.tree, s, axis) }
    fn reads_children_across(&self, s: u32, axis: Axis) -> bool { engine::Graph::reads_children_across(self.tree, s, axis) }
    fn gives_across(&self, s: u32, axis: Axis) -> bool { engine::Graph::gives_across(self.tree, s, axis) }
    fn keeps_content(&self, s: u32, axis: Axis) -> bool { engine::Graph::keeps_content(self.tree, s, axis) }
    fn content(&self, s: u32, axis: Axis) -> Len { engine::Graph::content(self.tree, s, axis) }
}

// A tree is read by the threads a solve runs on (`Split`).
#[cfg(feature = "std")]
const _: fn() = || { fn shared<T: Send + Sync>() {} shared::<Tree>(); };
