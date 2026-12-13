//! Public layout declarations and their fixed-axis accessors.
#![allow(unexpected_cfgs)]
use crate::units::{Factor, Lu};

#[cfg(not(verus_keep_ghost))]
#[cfg(not(verus_keep_ghost))]
use core::{fmt::Debug, ops::{Index, IndexMut}};
use crate::{Anchor, Arrange, Pos, WindowOverflow};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The X or Y axes.
#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Axis {
    /// The X axis.
    X,
    /// The Y axis.
    Y,
}

impl Axis {
    /// The axis orthogonal to `self`: Y if `self` is X and X if `self` is Y.
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(out =>
        ensures out == self.other(), out != *self,
        no_unwind
    ))]
    pub fn other(&self) -> Self {
        match self {
            Axis::X => Axis::Y,
            Axis::Y => Axis::X,
        }
    }

    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(index =>
        ensures index < 2, index == self.index(),
        no_unwind
    ))]
    pub(crate) const fn index(self) -> usize {
        match self { Axis::X => 0, Axis::Y => 1 }
    }
}

pub(crate) use Axis::{X, Y};

/// A generic container for two-dimensional data.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]
pub struct Xy<T> {
    /// The X component.
    pub x: T,
    /// The Y component.
    pub y: T,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<T> Xy<T> {
    /// Create a new `Xy<T>`.
    #[cfg_attr(verus_keep_ghost, verus_spec(pair =>
        ensures pair.x == x, pair.y == y,
        no_unwind
    ))]
    pub const fn new(x: T, y: T) -> Self {
        Self { x, y }
    }

    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(component =>
        ensures *component == if axis is X { self.x } else { self.y },
        no_unwind
    ))]
    pub(crate) const fn component(&self, axis: Axis) -> &T {
        match axis {
            Axis::X => &self.x,
            Axis::Y => &self.y,
        }
    }

    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(component =>
        ensures match axis {
            Axis::X => *component == old(self).x && *final(component) == final(self).x && final(self).y == old(self).y,
            Axis::Y => *component == old(self).y && *final(component) == final(self).y && final(self).x == old(self).x,
        },
        no_unwind
    ))]
    pub(crate) fn component_mut(&mut self, axis: Axis) -> &mut T {
        match axis {
            Axis::X => &mut self.x,
            Axis::Y => &mut self.y,
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl<T: Copy> Xy<T> {
    /// Create a new `Xy<T>` with the same value on both axes.
    #[cfg_attr(verus_keep_ghost, verus_spec(pair =>
        ensures pair.x == v, pair.y == v,
        no_unwind
    ))]
    pub const fn new_symm(v: T) -> Self {
        Self { x: v, y: v }
    }
}

#[cfg(not(verus_keep_ghost))]
impl<T> Index<Axis> for Xy<T> {
    type Output = T;
    #[inline(always)]
    fn index(&self, axis: Axis) -> &T {
        self.component(axis)
    }
}

#[cfg(not(verus_keep_ghost))]
impl<T> IndexMut<Axis> for Xy<T> {
    #[inline(always)]
    fn index_mut(&mut self, axis: Axis) -> &mut T {
        self.component_mut(axis)
    }
}

/// A 2D rectangle, expressed as a start and end coordinates on each axis.
///
/// Alias of `Xy<[Lu; 2]>`.
pub type XyRect = Xy<[Lu; 2]>;

#[derive(Debug, Clone, Copy, PartialEq)]
/// The size of a layout node.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Size {
    /// A fixed size in logical pixels.
    Pixels(Lu),
    /// A fraction of the parent element.
    ///
    /// Collapses to zero if the parent has a size of zero, or if it's `FitContent` and has no other children that can give it a size.
    Frac(Factor),
    /// Fill all the available space in the parent element.
    ///
    /// Multiple `Fill` children in a stack or wrap line divide its main-axis space according
    /// to their `fill_weight`.
    ///
    /// Collapses to zero if the parent has a size of zero, or if it's `FitContent` and has no other children that can give it a size.
    Fill,
    /// As big as the element's children or the intrinsic content such as text, plus the `padding`.
    FitContent,
    /// The smallest the element's content can be without overflowing: text at
    /// its longest unbreakable run, and children at their own min-content
    /// contributions (their `MinContent` minimum where they declare one,
    /// otherwise their content size), plus the `padding`. Mainly a `min_size`
    /// floor for items that shrink, so their words stay whole.
    MinContent,
    /// As a minimum, CSS's automatic minimum (`min-width: auto`): the
    /// min-content, as `MinContent`, where it applies. In a grid it applies
    /// to an item spanning a track with an `auto` lower bound (and, spanning
    /// several, no flexible one), and is no floor otherwise; outside a grid
    /// it always applies. As a size, the same as `MinContent`.
    Automatic,
    /// A size that depends on the size of this same element in the other axis, according to an aspect ratio.
    AspectRatio(Factor),
}

impl Size {
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.is_flex(), no_unwind))]
    pub(crate) fn is_flex(&self) -> bool {
        matches!(self, Size::Frac(_) | Size::Fill)
    }
}

/// What determines the size and number of cells on the main axis of a grid.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum MainAxisCellSize {
    /// Fix the number of cells and derive the cell size from the grid size.
    Count(u32),
    /// Fix the size of the cells and derive the cell count from the grid size.
    ///
    /// A grid with `FitContent` on its main axis uses one track. A cell width and
    /// spacing that add to zero also produce one track.
    Width(Lu),
    /// As `Width`, but with fewer items than tracks the items' tracks take
    /// the whole row (CSS's `auto-fit` over `auto-fill`). The count follows
    /// the items' total span, known before sizing, so an item spanning every
    /// track cannot turn the collapse off as it does in CSS.
    FitWidth(Lu),
    /// One track per entry, in order: fixed tracks, `fr` tracks that share the
    /// rest of the grid's inner size by weight, and `minmax` tracks that share
    /// it but never shrink below their base (CSS `grid-template-columns` with
    /// `px`, `fr` and `minmax(px, fr)`). An item spanning several tracks gets
    /// their sizes and the gaps between them. A grid sized by its content
    /// makes each `fr` track as wide as its widest item per `fr` unit.
    Tracks(GridTracks),
    /// The parent grid's tracks this grid spans, on the same main axis
    /// (CSS `subgrid`): its cells line up with its parent's columns. Its
    /// column count is its span there (at most [`MAX_GRID_TRACKS`]), sized
    /// as the parent sizes them, with the parent's gap. Under a parent that
    /// is not a grid on the same axis it is one column.
    Subgrid,
}

impl MainAxisCellSize {
    /// The track count when it is fixed before sizing: `Count` (at least
    /// one) and `Tracks`. A `Width` grid's count depends on its size.
    #[inline(always)]
    pub(crate) fn fixed_count(&self) -> Option<u32> {
        match self {
            Self::Count(columns) => Some(if *columns == 0 { 1 } else { *columns }),
            Self::Tracks(tracks) => Some(tracks.len().min(MAX_GRID_TRACKS) as u32),
            Self::Width(_) | Self::FitWidth(_) | Self::Subgrid => None,
        }
    }
}

/// Whether a grid child needs its parent's span search (`NodeFlags::GRID_SPANS`): it
/// spans more than one track, or is placed explicitly (`grid_start` on either axis).
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns grid_searched(params), no_unwind))]
pub fn grid_searched(params: &LayoutParams) -> bool {
    params.item.grid_span.x > 1 || params.item.grid_span.y > 1 || params.item.grid_start.x != 0 || params.item.grid_start.y != 0
}

impl LayoutParams {
    /// A grid's main-axis track count when it is fixed before sizing,
    /// including a subgrid's (its span there, at most [`MAX_GRID_TRACKS`]).
    #[inline(always)]
    pub(crate) fn grid_fixed_count(&self) -> Option<u32> {
        match self.layout.arrangement {
            ChildrenLayout::Grid { columns: MainAxisCellSize::Subgrid, main_axis, .. } => {
                let span = *self.item.grid_span.component(main_axis);
                Some((if span == 0 { 1 } else { span } as u32).min(MAX_GRID_TRACKS as u32))
            }
            ChildrenLayout::Grid { columns, .. } => columns.fixed_count(),
            _ => None,
        }
    }
}

/// A grid's columns as one track list (CSS `grid-template-columns`): fixed,
/// flexible and `minmax` tracks, repeated a number of times or as many as
/// fit, or a subgrid's share of its parent's. It lowers to the solver's
/// representation, which has fast paths for uniform repeats
/// ([`MainAxisCellSize`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridTemplate(MainAxisCellSize);

impl GridTemplate {
    /// These tracks, in order (at most [`MAX_GRID_TRACKS`]).
    pub const fn list(tracks: &[Track]) -> Option<Self> {
        match GridTracks::new(tracks) { Some(tracks) => Some(Self(MainAxisCellSize::Tracks(tracks))), None => None }
    }

    /// `count` copies of `track` (CSS `repeat(count, track)`). Equal
    /// flexible tracks are a uniform grid of any count; other tracks repeat
    /// at most [`MAX_GRID_TRACKS`] times.
    pub const fn repeat(count: u32, track: Track) -> Self {
        if let (TrackMin::Px(base), TrackMax::Fr(fr)) = (track.min, track.max) && base.units() == 0 && fr.units() > 0 {
            return Self(MainAxisCellSize::Count(if count == 0 { 1 } else { count }));
        }
        let count = if count == 0 { 1 } else if count as usize > MAX_GRID_TRACKS { MAX_GRID_TRACKS } else { count as usize };
        match GridTracks::repeat(count, track) {
            Some(tracks) => Self(MainAxisCellSize::Tracks(tracks)),
            None => Self(MainAxisCellSize::Count(1)),
        }
    }

    /// As many tracks at least `min` wide as fit, sharing the row (CSS
    /// `repeat(auto-fill, minmax(min, 1fr))`); a short last row keeps the
    /// empty tracks.
    pub const fn auto_fill(min: Lu) -> Self { Self(MainAxisCellSize::Width(min)) }

    /// As `auto_fill`, but with fewer items than tracks the items take the
    /// row (CSS `auto-fit`), decided by the items' spans.
    pub const fn auto_fit(min: Lu) -> Self { Self(MainAxisCellSize::FitWidth(min)) }

    /// The parent grid's tracks this grid spans (CSS `subgrid`).
    pub const fn subgrid() -> Self { Self(MainAxisCellSize::Subgrid) }

    /// When the tracks' bases add up to more than the grid has, scale them
    /// down in proportion instead of overflowing (track lists only).
    pub const fn shrink_bases(self) -> Self {
        match self.0 {
            MainAxisCellSize::Tracks(tracks) => Self(MainAxisCellSize::Tracks(tracks.shrink_bases())),
            other => Self(other),
        }
    }

    /// The solver's representation.
    pub const fn columns(self) -> MainAxisCellSize { self.0 }

    /// The template of the solver's representation `columns`.
    pub const fn from_columns(columns: MainAxisCellSize) -> Self { Self(columns) }
}

/// `n` equal flexible columns, as `grid-cols-n`.
impl From<u16> for GridTemplate {
    fn from(columns: u16) -> Self { Self::repeat(u32::from(columns), Track::fr(Factor::ONE)) }
}

impl From<GridTemplate> for MainAxisCellSize {
    fn from(template: GridTemplate) -> Self { template.0 }
}

/// How a node's size on an axis combines its Regular size, minimum and
/// maximum: `clamp(base, min, max)`. Every size the solver gives a node goes
/// through this one rule; its two choices are orthogonal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct SizeRule {
    /// What the clamp starts from.
    pub base: SizeBase,
    /// What a `Fill` minimum or maximum counts in.
    pub fill_unit: FillUnit,
}

impl SizeRule {
    /// `clamp(Regular, min, max)`, `Fill` in pixels.
    pub const DEFAULT: SizeRule = SizeRule { base: SizeBase::Regular, fill_unit: FillUnit::Pixels };
}

impl Default for SizeRule {
    fn default() -> Self { Self::DEFAULT }
}

/// What a node's size starts from before its bounds clamp it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum SizeBase {
    /// Its Regular size.
    Regular,
    /// Its `Fill` or `Frac` maximum, outside a stack's main axis: the
    /// parent's space there, or that fraction of it, floored by its
    /// minimum. Its Regular size still counts toward a content-sized parent
    /// (a stretched child that keeps its minimum free, for example for
    /// `MinContent`; a CSS percentage, which counts as `auto` while its
    /// parent is sized by its content, css-sizing-3 §5.2.1c).
    Maximum,
    /// A flex item's size along its stack's main axis (css-flexbox §9.7):
    /// from its flex basis it takes its share of the line's free space,
    /// `fill_weight` (its `flex-grow`) of it when the line has room, `shrink`
    /// times its basis less when the line overflows, then its minimum and
    /// maximum clamp it. Its Regular size is its own (CSS's `width` or
    /// `height`, else its content): its basis unless it declares one, and
    /// what it contributes to a content-sized stack, clamped by the basis
    /// (§9.9.1). Outside a stack's main axis it is `Regular`.
    Flex {
        /// Its `flex-shrink`.
        shrink: Factor,
        /// Its flex basis where it is a length of its own (`flex-basis:
        /// 50px`); `None` for its Regular size (`auto`, `content`).
        basis: Option<Lu>,
    },
}

impl SizeBase {
    /// Which base, without a flex item's factor: what the dependency
    /// structure depends on (a factor is data).
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.kind(), no_unwind))]
    pub(crate) const fn kind(self) -> u8 {
        match self { SizeBase::Regular => 0, SizeBase::Maximum => 1, SizeBase::Flex { .. } => 2 }
    }

    /// A flex item's basis, given its Regular size: its own basis, else
    /// the size; any other base's is the size.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.basis_of(size), no_unwind))]
    pub(crate) const fn basis_of(self, size: Lu) -> Lu {
        match self { SizeBase::Flex { basis: Some(basis), .. } => basis, _ => size }
    }

    /// What a flex item's size `size` contributes to a content-sized stack
    /// along `vertical`. Along X, its intrinsic contribution (css-flexbox
    /// §9.9.1): its basis caps it when it cannot grow (`grow`, its
    /// `fill_weight`, zero), and floors it when it cannot shrink. Along Y,
    /// the block axis, a stack sized by its content is as long as its
    /// items' hypothetical sizes: its basis.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.contribution(size, grow, vertical), no_unwind))]
    pub(crate) const fn contribution(self, size: Lu, grow: Factor, vertical: bool) -> Lu {
        match self {
            SizeBase::Flex { basis: Some(basis), .. } if vertical => basis,
            SizeBase::Flex { basis: Some(basis), shrink } => {
                let size = if grow.0 == 0 && basis.0 < size.0 { basis } else { size };
                if shrink.0 == 0 && size.0 < basis.0 { basis } else { size }
            }
            _ => size,
        }
    }

    /// Whether it is a flex item's base.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.flexes(), no_unwind))]
    pub(crate) const fn flexes(self) -> bool { matches!(self, SizeBase::Flex { .. }) }
}

/// What a `Fill` bound counts in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum FillUnit {
    /// Logical pixels: the share times the weight.
    Pixels,
    /// Units of the node's Regular size (its content), when that is
    /// positive and not `Fill`: it weighs `fill_weight` times its content in
    /// its parent's share, and its bound is the share times that weight. A
    /// row of content-capped items then shrinks each in proportion to its
    /// content, as CSS's `flex-shrink: 1` does.
    Content,
}

/// `bit` when `on`.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns bit(on, value), no_unwind))]
pub(crate) const fn bit(on: bool, value: u32) -> u32 { if on { value } else { 0 } }

/// The default size rule: a Regular base in pixels.
#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns default_rule(rule), no_unwind))]
pub(crate) const fn default_rule(rule: SizeRule) -> bool {
    matches!(rule.base, SizeBase::Regular) && matches!(rule.fill_unit, FillUnit::Pixels)
}

/// The rare parameters a node uses, one bit each (`LayoutParams::extensions`):
/// what a specialization (a fast path of sizing or placement) must claim to
/// take the node. A specialization lists the bits it handles; any other bit
/// of its phase sends the node to the general path, so a new parameter is
/// declined everywhere until a specialization claims it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct Extensions(pub(crate) u32);

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Extensions {
    /// Turned a quarter (`turned`).
    pub(crate) const TURNED: u32 = 1 << 0;
    /// A layout transform (`transform`).
    pub(crate) const TRANSFORM: u32 = 1 << 1;
    /// A size rule other than the default (`custom_size_rule`).
    pub(crate) const SIZE_RULE: u32 = 1 << 2;
    /// Children kept off its corners (`containment`).
    pub(crate) const CORNERS: u32 = 1 << 3;
    /// Gaps between shapes (`contour_spacing`).
    pub(crate) const CONTOUR: u32 = 1 << 4;
    /// A clearance around its children (`children_clearance`).
    pub(crate) const CLEARANCE: u32 = 1 << 5;
    /// A shape other than its box (`outline`).
    pub(crate) const OUTLINE: u32 = 1 << 6;
    /// Balanced lines (`Lines::balance`).
    pub(crate) const LINE_BREAKS: u32 = 1 << 7;
    /// A relative offset (`offset`).
    pub(crate) const OFFSET: u32 = 1 << 8;
    /// Automatic margins (`auto_margins`).
    pub(crate) const AUTO_MARGINS: u32 = 1 << 9;
    /// Safe alignment of itself (`safe`).
    pub(crate) const SAFE: u32 = 1 << 10;
    /// Safe arrangement of its children (`safe_arrange`).
    pub(crate) const SAFE_ARRANGE: u32 = 1 << 11;
    /// A static position (`static_position`).
    pub(crate) const STATIC_POSITION: u32 = 1 << 12;
    /// Kept inside the window (`window_overflow`).
    pub(crate) const WINDOW_OVERFLOW: u32 = 1 << 13;
    /// Margins that move a free node (`free_margins`).
    pub(crate) const FREE_MARGINS: u32 = 1 << 14;
    /// Lines arranged otherwise than packed alike (`Lines::last_line`,
    /// `Lines::align`, `Lines::stretch`).
    pub(crate) const LINE_ARRANGE: u32 = 1 << 15;

    /// The bits sizing reads.
    pub(crate) const SIZING: u32 = Self::TURNED | Self::TRANSFORM | Self::SIZE_RULE | Self::CORNERS | Self::CONTOUR
        | Self::CLEARANCE | Self::OUTLINE | Self::LINE_BREAKS;
    /// The bits placement reads: those of sizing that shape a box or its
    /// children's frame, and the placement-only ones.
    pub(crate) const PLACEMENT: u32 = Self::TURNED | Self::TRANSFORM | Self::CORNERS | Self::CONTOUR | Self::CLEARANCE
        | Self::OUTLINE | Self::LINE_BREAKS | Self::OFFSET | Self::AUTO_MARGINS | Self::SAFE | Self::SAFE_ARRANGE
        | Self::STATIC_POSITION | Self::WINDOW_OVERFLOW | Self::FREE_MARGINS | Self::LINE_ARRANGE;

    /// Whether a sizing specialization that handles `claimed` may take it.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.sizing_within(claimed), no_unwind))]
    pub(crate) const fn sizing_within(self, claimed: u32) -> bool { self.0 & Self::SIZING & !claimed == 0 }

    /// Whether a placement specialization that handles `claimed` may take it.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.placement_within(claimed), no_unwind))]
    pub(crate) const fn placement_within(self, claimed: u32) -> bool { self.0 & Self::PLACEMENT & !claimed == 0 }
}

impl LayoutParams {
    /// Its rare parameters (`Extensions`). Every field is classified here:
    /// a core field, whose value each specialization checks for itself, or
    /// an extension bit. A new field does not compile until it is.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.extensions(), no_unwind))]
    pub(crate) fn extensions(&self) -> Extensions {
        // Core fields are `_`: each specialization checks them against its
        // own shape. The others are extensions.
        let LayoutParams {
            rules: BoxRules { size: _, min: _, max: _, rule: size_rule, padding: _, scrolls: _ },
            measure: Measure { text: _, image: _, custom: _ },
            layout: ChildrenParams {
                arrangement, grid_rows: _, subgrid_rows: _, implicit_tracks: _, track_align: _, origin_flipped: _,
                containment, contour_spacing, clearance: children_clearance, safe_arrange,
            },
            item: ItemParams {
                position: _, anchor: _, margin: _, fill_weight: _, grid_span: _, grid_start: _, free_placement: _,
                free_margins, offset, auto_margins, safe, static_position, window_overflow,
            },
            node: NodeParams { disabled: _, turned, transform, outline },
        } = *self;
        let (breaks, arranged) = match arrangement {
            ChildrenLayout::Sequence { lines: Some(lines), .. } =>
                (lines.balance, !matches!(lines.last_line, LastLine::Same) || !matches!(lines.align, Arrange::Start) || lines.stretch),
            _ => (false, false),
        };
        let ([clear_left, clear_right], [clear_top, clear_bottom]) = (children_clearance.x, children_clearance.y);
        let cleared = clear_left.0 != 0 || clear_right.0 != 0 || clear_top.0 != 0 || clear_bottom.0 != 0;
        let ([auto_left, auto_right], [auto_top, auto_bottom]) = (auto_margins.x, auto_margins.y);
        Extensions(
            bit(turned, Extensions::TURNED) | bit(transform.is_some(), Extensions::TRANSFORM)
                | bit(!(default_rule(size_rule.x) && default_rule(size_rule.y)), Extensions::SIZE_RULE)
                | bit(!matches!(containment, crate::geometry::Containment::Box), Extensions::CORNERS)
                | bit(contour_spacing, Extensions::CONTOUR) | bit(cleared, Extensions::CLEARANCE)
                | bit(!matches!(outline, crate::geometry::Outline::Rect), Extensions::OUTLINE)
                | bit(breaks, Extensions::LINE_BREAKS)
                | bit(offset.x.0 != 0 || offset.y.0 != 0, Extensions::OFFSET)
                | bit(auto_left || auto_right || auto_top || auto_bottom, Extensions::AUTO_MARGINS)
                | bit(safe.x || safe.y, Extensions::SAFE) | bit(safe_arrange, Extensions::SAFE_ARRANGE)
                | bit(static_position, Extensions::STATIC_POSITION)
                | bit(!(matches!(window_overflow.x, WindowOverflow::Ignore) && matches!(window_overflow.y, WindowOverflow::Ignore)), Extensions::WINDOW_OVERFLOW)
                | bit(free_margins, Extensions::FREE_MARGINS) | bit(arranged, Extensions::LINE_ARRANGE)
        )
    }

    /// Whether it is a flex item along `axis` (`SizeBase::Flex`): its rule
    /// says so, its basis is not `Fill` (a basis is its own; a `Fill`
    /// Regular would read the share it feeds), and it has no layout
    /// transform (its parent reads its footprint).
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.flexes_on(axis), no_unwind))]
    pub(crate) fn flexes_on(&self, axis: Axis) -> bool {
        let (rule, size) = if axis.index() == 1 { (self.rules.rule.y, self.rules.size.y) } else { (self.rules.rule.x, self.rules.size.x) };
        rule.base.flexes() && !matches!(size, Size::Fill) && self.node.transform.is_none()
    }

    /// Whether either axis departs from the default size rule (fast paths
    /// that recompute sizes leave such nodes to the general path).
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(no_unwind))]
    pub(crate) fn custom_size_rule(&self) -> bool {
        !(matches!(self.rules.rule.x.base, SizeBase::Regular) && matches!(self.rules.rule.x.fill_unit, FillUnit::Pixels)
            && matches!(self.rules.rule.y.base, SizeBase::Regular) && matches!(self.rules.rule.y.fill_unit, FillUnit::Pixels))
    }
}

/// The most tracks a [`GridTracks`] template holds.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const MAX_GRID_TRACKS: usize = 8;

/// A track's lower bound (CSS's minimum track sizing function).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum TrackMin {
    /// At least this many logical pixels.
    Px(Lu),
    /// At least its items' minimum contributions (CSS `auto`): an item's
    /// declared minimum where it has one, otherwise its size.
    Auto,
    /// At least its items' minimum contributions (CSS `min-content`).
    MinContent,
    /// At least its items' sizes (CSS `max-content`).
    MaxContent,
    /// At least this fraction of the grid's inner size when that is
    /// definite; otherwise as `Auto` (CSS percentages).
    Percent(Factor),
}

/// A track's upper bound (CSS's maximum track sizing function).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum TrackMax {
    /// Grows to this many logical pixels when there is room.
    Px(Lu),
    /// A weight in the space left after every other track (CSS `fr`).
    Fr(Factor),
    /// Grows to its items' sizes, then shares what is left with the other
    /// `Auto` tracks (CSS `auto`).
    Auto,
    /// Grows to its items' minimum contributions (CSS `min-content`).
    MinContent,
    /// Grows to its items' sizes (CSS `max-content`).
    MaxContent,
    /// Grows to its items' sizes but not past this many logical pixels
    /// (CSS `fit-content(px)`).
    FitContent(Lu),
    /// Grows to this fraction of the grid's inner size when that is
    /// definite; otherwise as `Auto` (CSS percentages).
    Percent(Factor),
    /// `FitContent` with its limit a fraction of the grid's inner size;
    /// without a definite size, unlimited.
    FitContentPercent(Factor),
}

/// One track of a grid template: a lower bound and an upper bound, as CSS's
/// `minmax(min, max)`. Fixed and `fr` tracks size from the grid's space
/// alone; the others also read the items placed in them (single-track
/// items; an item spanning several tracks does not size them).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Track {
    /// The size the track never goes below.
    pub min: TrackMin,
    /// How far the track grows.
    pub max: TrackMax,
}

impl Track {
    /// A fixed track, `px` logical pixels.
    pub const fn px(px: Lu) -> Self { Self { min: TrackMin::Px(px), max: TrackMax::Px(px) } }
    /// A flexible track with weight `fr` that can shrink to nothing (CSS
    /// `minmax(0, 1fr)`; CSS's plain `1fr` is `Track::between(TrackMin::Auto, TrackMax::Fr(Factor::ONE))`).
    pub const fn fr(fr: Factor) -> Self { Self { min: TrackMin::Px(Lu::ZERO), max: TrackMax::Fr(fr) } }
    /// A flexible track that never shrinks below `min` (CSS `minmax(min, fr)`).
    pub const fn minmax(min: Lu, fr: Factor) -> Self { Self { min: TrackMin::Px(min), max: TrackMax::Fr(fr) } }
    /// Sized by its items, stretching into what is left (CSS `auto`).
    pub const fn auto() -> Self { Self { min: TrackMin::Auto, max: TrackMax::Auto } }
    /// As wide as its items' minimum contributions (CSS `min-content`).
    pub const fn min_content() -> Self { Self { min: TrackMin::MinContent, max: TrackMax::MinContent } }
    /// As wide as its items (CSS `max-content`).
    pub const fn max_content() -> Self { Self { min: TrackMin::MaxContent, max: TrackMax::MaxContent } }
    /// As wide as its items, but not past `limit` unless their minimums are
    /// (CSS `fit-content(limit)`).
    pub const fn fit_content(limit: Lu) -> Self { Self { min: TrackMin::Auto, max: TrackMax::FitContent(limit) } }
    /// Any lower and upper bound (CSS `minmax(min, max)`).
    pub const fn between(min: TrackMin, max: TrackMax) -> Self { Self { min, max } }
}

/// The tracks of a grid's main axis, at most [`MAX_GRID_TRACKS`].
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct GridTracks {
    pub(crate) len: u8,
    pub(crate) tracks: [Track; MAX_GRID_TRACKS],
    /// When the bases add up to more than the space, scale every track down
    /// in proportion instead of overflowing (`shrink_bases`).
    pub(crate) shrink: bool,
}

impl GridTracks {
    /// The template of `tracks`, or `None` for none or more than [`MAX_GRID_TRACKS`].
    pub const fn new(tracks: &[Track]) -> Option<Self> {
        if tracks.is_empty() || tracks.len() > MAX_GRID_TRACKS { return None; }
        let mut out = [Track::px(Lu::ZERO); MAX_GRID_TRACKS];
        let mut i = 0;
        while i < tracks.len() {
            out[i] = tracks[i];
            i += 1;
        }
        Some(Self { len: tracks.len() as u8, tracks: out, shrink: false })
    }

    /// `count` copies of `track` (CSS `repeat(count, track)`).
    pub const fn repeat(count: usize, track: Track) -> Option<Self> {
        if count == 0 || count > MAX_GRID_TRACKS { return None; }
        Some(Self { len: count as u8, tracks: [track; MAX_GRID_TRACKS], shrink: false })
    }

    /// When the tracks' bases add up to more than the grid has, scale every
    /// track down in proportion to its base rather than overflow (CSS grids
    /// overflow: csswg-drafts #12071). Flexible tracks then get nothing
    /// beyond their scaled base.
    pub const fn shrink_bases(mut self) -> Self {
        self.shrink = true;
        self
    }

    /// The tracks, in order.
    pub fn tracks(&self) -> &[Track] { &self.tracks[..self.len as usize] }

    /// How many tracks there are.
    pub const fn len(&self) -> usize { self.len as usize }

    /// Always false: a template has at least one track.
    pub const fn is_empty(&self) -> bool { self.len == 0 }
}

/// Whether the node is a stack or a grid that arranges its children according to a specific rule.
///
/// Individual children can override this by setting `free_placement = true`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum ChildrenLayout {
    /// Every child can position itself freely according to its `Pos`.
    Free,
    /// Children one after another along `axis`: a row or a column. With
    /// `lines`, a child that would overflow starts a new line (a wrap).
    ///
    /// The children's `Pos` on `axis` is ignored; on the cross axis it aligns them.
    Sequence {
        /// The "main" axis along which the children follow each other.
        axis: Axis,
        /// The way the children are arranged along `axis` (on each line when wrapping).
        arrange: Arrange,
        /// The spacing between neighboring children.
        spacing: Lu,
        /// How the sequence breaks into lines; `None` keeps one line.
        lines: Option<Lines>,
    },
    /// Children are arranged in a grid.
    ///
    /// The `Pos` value of the children on both axes can still be used to place them within the space of the grid cell.
    Grid {
        /// What determines the size and number of cells on the main axis of the grid.
        columns: MainAxisCellSize,
        /// The spacing between grid elements along the `X` axis.
        spacing_x: Lu,
        /// The spacing between grid elements along the `Y` axis.
        spacing_y: Lu,
        /// The axis along which the children are arranged.
        main_axis: Axis,
        /// Whether later children can fill a gap left by previous children.
        ///
        /// Gaps can only be left when elements have span greater than the default of one.
        backfill: bool,
        /// Lay the cross axis out in lanes (masonry, CSS's `grid-lanes`): each column is a
        /// lane, items in source order go to the window of lanes that ends highest (the
        /// earliest on a tie) and keep their own size across the lanes, stacked under what
        /// those lanes already hold; the grid's cross size is its tallest lane. At most
        /// 64 lanes. With equal columns (`Count`, `Width`, `FitWidth`) every lane has the
        /// same width. With a template (`Tracks`) each lane has its track's width: an item
        /// is as wide as the lane it lands in, which is the one that ends highest once the
        /// items before it are placed, so its height can follow from that width. A
        /// `Subgrid`'s lanes are not supported: it lays out rows. Explicit start lines and
        /// `backfill` do not apply.
        lanes: bool,
    },
}

impl ChildrenLayout {
    /// A sequence that breaks into lines.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.wraps(), no_unwind))]
    pub(crate) fn wraps(&self) -> bool {
        matches!(self, ChildrenLayout::Sequence { lines: Some(_), .. })
    }

    /// A wrapping sequence with balanced lines.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.balanced(), no_unwind))]
    pub(crate) fn balanced(&self) -> bool {
        matches!(self, ChildrenLayout::Sequence { lines: Some(Lines { balance: true, .. }), .. })
    }

    /// How a wrapping sequence arranges its last line; `Same` otherwise.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.last_line(), no_unwind))]
    pub(crate) fn last_line(&self) -> LastLine {
        match self {
            ChildrenLayout::Sequence { lines: Some(lines), .. } => lines.last_line,
            _ => LastLine::Same,
        }
    }
}

/// How a wrapping [`ChildrenLayout::Sequence`] breaks and arranges its lines.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Lines {
    /// Space between lines.
    pub gap: Lu,
    /// Lines of similar length: break at the narrowest width that keeps the
    /// number of lines the full width gives (as `text-wrap: balance` does for
    /// words), so a wrap of four equal items in room for three makes two
    /// lines of two, not three and one. Fill items still share the full line.
    pub balance: bool,
    /// How the last line is arranged when there is more than one.
    pub last_line: LastLine,
    /// How the lines are arranged across the wrap when they leave it room
    /// (CSS's `align-content`): together at its start, end or centre, or
    /// with the room spread between and around them. Placement only.
    pub align: Arrange,
    /// Whether the lines share the room the wrap leaves across them, each
    /// growing by an equal part (CSS's `align-content: stretch`), before
    /// `align`. Placement only: what is placed in a line is not resized.
    pub stretch: bool,
}

impl Lines {
    /// Greedy lines `gap` apart, the last arranged like the others, packed
    /// at the start.
    pub const fn new(gap: Lu) -> Lines { Lines { gap, balance: false, last_line: LastLine::Same, align: Arrange::Start, stretch: false } }
}

/// How a wrap's last line is arranged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum LastLine {
    /// Like the other lines.
    Same,
    /// At the start of the line.
    Start,
    /// In the middle of the line.
    Center,
    /// At the end of the line.
    End,
}

/// The text content of a node, if any. The solver will measure it with `Kernel::measure_text_width()` and `Kernel::measure_text_height()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum TextContent {
    /// The node has no text.
    None,
    /// Text that wraps. Its height depends on the node's width.
    Wrapping,
    /// Text that doesn't wrap. Its width and height don't depend on the node's size.
    Fixed,
}

/// An in-flow margin on one edge of a node's box.
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, derive(Debug))]
pub struct Margin(pub(crate) Lu);

impl Margin {
    /// A margin of zero logical pixels.
    pub const ZERO: Self = Self(Lu::ZERO);

    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.is_zero(), no_unwind))]
    pub(crate) fn is_zero(self) -> bool { self.0.0 == 0 }

    /// Whether it is negative: it pulls its node back past where box
    /// spacing puts it.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.pulls(), no_unwind))]
    pub(crate) fn pulls(self) -> bool { self.0.0 < 0 }

    /// A finite margin. Negative values are allowed.
    ///
    /// Returns `None` for the infinities.
    #[cfg(not(verus_keep_ghost))]
    pub const fn px(length: Lu) -> Option<Self> {
        if length.is_finite() { Some(Self(length)) } else { None }
    }

    /// The margin, or `None` for an automatic margin.
    #[cfg(not(verus_keep_ghost))]
    pub const fn as_px(self) -> Option<Lu> {
        Some(self.0)
    }

    /// The margin's length.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.length(), no_unwind))]
    pub(crate) fn length(self) -> Lu {
        self.0
    }
}

#[cfg(not(verus_keep_ghost))]
impl Debug for Margin {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("Pixels").field(&self.0).finish()
    }
}

impl Default for Margin {
    fn default() -> Self {
        Self::ZERO
    }
}

/// Which resolved dimension an intrinsic content measurement needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum ContentMeasure {
    /// No custom intrinsic content.
    #[default]
    None,
    /// Each dimension can be measured independently.
    Independent,
    /// The intrinsic height depends on the resolved content width.
    HeightForWidth,
    /// The intrinsic width depends on the resolved content height.
    WidthForHeight,
}

impl ContentMeasure {
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.reads_other_axis(axis), no_unwind))]
    pub(crate) fn reads_other_axis(self, axis: Axis) -> bool {
        matches!((self, axis), (Self::HeightForWidth, Y) | (Self::WidthForHeight, X))
    }
}

/// A node's size on each axis and its padding: `clamp(base, min, max)` per
/// axis (`SizeRule`), with padding on its two sides; and whether it scrolls.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct BoxRules {
    /// The size of a layout node on its two axes.
    pub size: Xy<Size>,
    /// The minimum size of a layout node on its two axes.
    pub min: Xy<Option<Size>>,
    /// The maximum size of a layout node on its two axes.
    pub max: Xy<Option<Size>>,
    /// How the node's size on each axis combines its declarations
    /// (`SizeRule`): by default `clamp(Regular, min, max)` with `Fill`
    /// measured in pixels.
    pub rule: Xy<SizeRule>,
    /// The space that this node keeps for itself as padding before giving space to its children.
    pub padding: Xy<[Lu; 2]>,
    /// Whether the node is a scroll container on each axis (CSS `overflow`
    /// other than `visible`): its automatic minimum (`Size::Automatic`) is
    /// no floor there, and a grid sizes its tracks with it as CSS does a
    /// scroll container.
    pub scrolls: Xy<bool>,
}

impl BoxRules {
    /// As big as its content on both axes.
    pub const FIT: BoxRules = BoxRules::sized(Size::FitContent, Size::FitContent);
    /// As big as its parent gives it on both axes: a node's rules by default.
    pub const FILL: BoxRules = BoxRules::sized(Size::Fill, Size::Fill);

    /// `width` × `height`, no bounds, no padding, not scrolling.
    pub const fn sized(width: Size, height: Size) -> BoxRules {
        BoxRules {
            size: Xy { x: width, y: height },
            min: Xy { x: None, y: None },
            max: Xy { x: None, y: None },
            rule: Xy { x: SizeRule::DEFAULT, y: SizeRule::DEFAULT },
            padding: Xy { x: [Lu::ZERO, Lu::ZERO], y: [Lu::ZERO, Lu::ZERO] },
            scrolls: Xy { x: false, y: false },
        }
    }

    /// With `padding` on every side.
    pub const fn padded(mut self, padding: Lu) -> BoxRules {
        self.padding = Xy { x: [padding, padding], y: [padding, padding] };
        self
    }
}

/// A node's own content: text, a fixed-size image, a custom measure.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Measure {
    /// The text content of this node, if any.
    pub text: TextContent,
    /// The image or fixed-size content of a node, if any.
    pub image: Option<Xy<Lu>>,
    /// Optional content measured by `Kernel::measure_content()`.
    pub custom: ContentMeasure,
}

impl Measure {
    /// No content of its own: sized by its children. A node's measure by default.
    pub const NONE: Measure = Measure { text: TextContent::None, image: None, custom: ContentMeasure::None };

    /// Wrapping text, measured by the kernel.
    pub const TEXT: Measure = Measure { text: TextContent::Wrapping, image: None, custom: ContentMeasure::None };
}

/// How a node arranges its children: its arrangement, a grid's tracks, its
/// children's frame and what it keeps them inside.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct ChildrenParams {
    /// How this node positions its children.
    pub arrangement: ChildrenLayout,
    /// In a `Grid`, the tracks across its main axis (its rows, for a grid of
    /// columns; CSS `grid-template-rows`), sized from its inner size as the
    /// main axis's template is: fixed, `fr` and `minmax(px, fr)` tracks, and
    /// in a grid sized by its content each `fr` track as large as its
    /// largest item per `fr` unit. Rows past the template are empty tracks
    /// (zero size, no gap of their own). `None`: the rows share the grid
    /// evenly, each as tall as the tallest item.
    pub grid_rows: Option<GridTracks>,
    /// In a `Grid` that is an item of a grid with a row template on the
    /// same main axis: its rows are the parent's rows it spans, with the
    /// parent's gap between them (CSS `grid-template-rows: subgrid`), as
    /// `MainAxisCellSize::Subgrid` gives it the parent's columns. At most
    /// [`MAX_GRID_TRACKS`] rows; its own `grid_rows` is not read. Where the
    /// parent has no row template, as many equal rows as it spans.
    pub subgrid_rows: bool,
    /// In a `Grid`, the tracks past its template on each physical axis (CSS
    /// `grid-auto-columns`, `grid-auto-rows`), sized by their items with
    /// the template's tracks (`grid_sizing`). `None`: rows without a
    /// template share the grid evenly (each as tall as the tallest item),
    /// and rows past a template are empty.
    pub implicit_tracks: Xy<Option<Track>>,
    /// In a `Grid` whose tracks on an axis are sized by their items, how they
    /// sit in its inner size (CSS `justify-content`, `align-content`).
    /// `None`: `auto` tracks stretch into the free space (CSS `normal`).
    pub track_align: Xy<Option<Arrange>>,
    /// If true for one axis, children elements are placed starting from the right or bottom edge. If the node is a stack or a grid, the order in which children are arranged is reversed.
    pub origin_flipped: Xy<bool>,
    /// What its children are kept inside (`geometry::Containment`,
    /// `GEOMETRY.md` §4): its padding box, or its outline, whose corners
    /// widen the insets (`geometry::insets`). A content-sized node is then
    /// the least whose content region holds its content (`geometry::contain`).
    pub containment: crate::geometry::Containment,
    /// A sequence's gaps are measured between its children's shapes
    /// (their `outline`s), not their boxes (`GEOMETRY.md` §5): each child
    /// moves back toward the one before it as far as their shapes keep the
    /// gap (`geometry::contour_start`), and clear of the boxes before that
    /// one. A content-sized sequence measures those advances where its
    /// children's declarations fix their extents (`geometry::contour_saving`)
    /// and the boxes' gaps elsewhere, which hold its children either way.
    pub contour_spacing: bool,
    /// How far in its in-flow children keep their own content on each side,
    /// `[x, y]` each `[start, end]`: the least padding they have there,
    /// infinite for an image or an empty child spanning it on an axis (a
    /// photo's backdrop, a divider), which have no content to keep clear;
    /// zero for one turned or transformed. A node
    /// that avoids its corners counts it toward clearing them
    /// (`geometry::insets`, `GEOMETRY.md` §4): its children's content, not
    /// their boxes, must miss its curve, so a padded row or a picture sits
    /// flush to its edge and only its background reaches into a corner, to
    /// be clipped by the shape. Zero, the box's own rule, wherever the node
    /// has text of its own. The solver keeps it from the children for a
    /// node that avoids its corners, whatever is set here; read it with
    /// `NodeView::clearance` or `LayoutData::clearance`.
    pub clearance: Xy<[Lu; 2]>,
    /// Where its children (as a stack, a wrap's line) are larger than its
    /// inner extent on its axis, its arrangement starts them at the start
    /// instead (CSS's `justify-content: safe …`). Placement only. Off by
    /// default.
    pub safe_arrange: bool,
}

impl ChildrenParams {
    /// This part of [`LayoutParams::DEFAULT`].
    pub const DEFAULT: ChildrenParams = ChildrenParams {
        arrangement: ChildrenLayout::Free,
        grid_rows: None,
        subgrid_rows: false,
        implicit_tracks: Xy { x: None, y: None },
        track_align: Xy { x: None, y: None },
        origin_flipped: Xy { x: false, y: false },
        containment: crate::geometry::Containment::Box,
        contour_spacing: false,
        clearance: Xy { x: [Lu::ZERO, Lu::ZERO], y: [Lu::ZERO, Lu::ZERO] },
        safe_arrange: false,
    };
}

/// How a node's parent places it.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct ItemParams {
    /// The position of a layout node in the space of its parent.
    pub position: Xy<Pos>,
    /// The "origin" of a layout node inside its own rectangle.
    pub anchor: Xy<Anchor>,
    /// Space outside the node's box in a stack, wrap, grid, or block. Each pair uses physical
    /// start/end order (left/right or top/bottom). Free placement ignores margins unless
    /// [`free_margins`](Self::free_margins) is set.
    pub margin: Xy<[Margin; 2]>,
    /// In a stack, the `Fill` children share the free space in proportion to their weight. It has no effect on the other axis.
    pub fill_weight: Factor,
    /// Whether this node should occupy more than one cell if this node is a child of a grid.
    pub grid_span: Xy<u16>,
    /// Explicit grid placement: the lines this node starts at on each axis, from 1, as
    /// CSS's `grid-column-start` and `grid-row-start` (0: auto). A node with both set
    /// takes that cell before the auto-placed siblings fill around it (its span clamped
    /// to the columns, as for auto items, and its column moved back until the span fits:
    /// the grid keeps its columns where CSS would add implicit ones), and may overlap
    /// other explicit nodes as in CSS. With one set, it is auto-placed along the other
    /// axis after the explicit nodes, as CSS places it (`grid_place`); with neither, it
    /// is auto-placed.
    pub grid_start: Xy<u16>,
    /// Place this node freely within the parent, outside the parent's in-flow layout.
    pub free_placement: bool,
    /// When placed freely, whether its margins move it, as CSS margins move an absolutely
    /// positioned box: placed from its start (`Pos::Start`, `Pixels`, a `Frac` anchored at
    /// the start) the start margin pushes it in; from its end the end margin pulls it back;
    /// anchored between, both weigh by the anchor. The margins stay physical: in a frame
    /// whose axis is flipped (`children_origin_flipped`), its start is the physical end, so
    /// its start margin is `margin[1]`, as CSS's `margin-right` in a right-to-left box.
    /// Off by default.
    pub free_margins: bool,
    /// Moves the placed box, and its descendants with it, by this much once
    /// placed, as CSS's relative positioning (`position: relative` with
    /// `left`/`top`): nothing reads it, so neither its parent, nor its
    /// siblings, nor its size follow. Physical, applied after pixel
    /// snapping. Zero by default.
    pub offset: Xy<Lu>,
    /// Which margins are automatic (`[start, end]` per axis, physical, as
    /// `margin`): in a stack, the space its in-flow children leave on its
    /// axis is shared equally among their automatic margins on that axis,
    /// before its arrangement, which then has no space to place (CSS's
    /// `margin: auto` in a flex line). Placement only: sizing reads the
    /// margin, zero for an automatic one. Elsewhere they are that margin.
    /// None by default.
    pub auto_margins: Xy<[bool; 2]>,
    /// Where it is larger than the space its `position` places it in (a
    /// stack's or line's cross extent, less its margins), it is placed at
    /// that space's start instead (CSS's `safe` alignment). Placement only.
    /// Off by default.
    pub safe: Xy<bool>,
    /// Placed freely in a stack (`free_placement`), its position on the
    /// stack's axis counts from where the stack has reached when its turn
    /// comes, its in-flow siblings before it laid out, instead of from the
    /// stack's start (CSS's static position of an absolutely positioned
    /// box). Placement only. Off by default.
    pub static_position: bool,
    /// The node's behavior if it extends past the edges of the window.
    pub window_overflow: Xy<WindowOverflow>,
}

impl ItemParams {
    /// This part of [`LayoutParams::DEFAULT`].
    pub const DEFAULT: ItemParams = ItemParams {
        position: Xy { x: Pos::Center, y: Pos::Center },
        anchor: Xy { x: Anchor::Center, y: Anchor::Center },
        margin: Xy::new_symm([Margin::ZERO; 2]),
        fill_weight: Factor::ONE,
        grid_span: Xy { x: 1, y: 1 },
        grid_start: Xy { x: 0, y: 0 },
        free_placement: false,
        free_margins: false,
        offset: Xy { x: Lu::ZERO, y: Lu::ZERO },
        auto_margins: Xy { x: [false, false], y: [false, false] },
        safe: Xy { x: false, y: false },
        static_position: false,
        window_overflow: Xy { x: WindowOverflow::Ignore, y: WindowOverflow::Ignore },
    };
}

/// What no other part holds: whether the node takes part in layout, and
/// its frame and shape.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct NodeParams {
    /// True if a node should be ignored by the layout solver. When a node is disabled, all its descendants must be disabled too.
    pub disabled: bool,
    /// The node's frame is its parent's turned a quarter (WPF's
    /// `LayoutTransform` by 90° or 270°; `GEOMETRY.md` §2.2): its own sizes,
    /// padding and arrangement are in its frame, and its parent sees it with
    /// its axes swapped. Where the parent reads the node on an axis it reads
    /// the node's other axis (`child_axis`), and the node's `Fill` and
    /// fractions read the parent's other axis. It is placed as a box of its
    /// swapped size, and laid out as its own box centred there; the host
    /// draws it turned about that centre.
    pub turned: bool,
    /// A layout transform (WPF's `LayoutTransform`, `GEOMETRY.md` §2.3): the
    /// node is laid out in its own frame, and its parent sees it as an
    /// inflexible item of its footprint (`geometry::footprint` of its local
    /// Final box through the map, its `outline` held). Its `Fill` and
    /// fractions read the maximal-area local box that fits its parent's
    /// content box (`geometry::fit_budget`). A content-sized parent counts it
    /// only when its local size does not read the parent. It is placed as a
    /// box of its footprint, and laid out as its own box centred there; the
    /// host draws it through the map about that centre. Quarter turns use
    /// `turned`, which is exact and reads the parent's axes one for one.
    pub transform: Option<crate::geometry::LayoutTransform>,
    /// The node's shape as layout reads it: what its footprint under a
    /// layout transform holds (`geometry::Outline`).
    pub outline: crate::geometry::Outline,
}

impl NodeParams {
    /// This part of [`LayoutParams::DEFAULT`].
    pub const DEFAULT: NodeParams = NodeParams {
        disabled: false,
        turned: false,
        transform: None,
        outline: crate::geometry::Outline::Rect,
    };
}

/// The parameters that define a node's layout, from its own sizing to how
/// it places its children: its five parts, each set by one owner
/// (`incremental::Parts`, `docs/history/LAYOUT.md` §2.5).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct LayoutParams {
    /// Its size on each axis and its padding.
    pub rules: BoxRules,
    /// Its own content.
    pub measure: Measure,
    /// How it arranges its children.
    pub layout: ChildrenParams,
    /// How its parent places it.
    pub item: ItemParams,
    /// Whether it takes part, its frame and its shape.
    pub node: NodeParams,
}

impl LayoutParams {
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.text_wraps_on(axis), no_unwind))]
    pub(crate) fn text_wraps_on(&self, axis: Axis) -> bool {
        matches!(axis, Y) && matches!(self.measure.text, TextContent::Wrapping) && !matches!(self.rules.size.x, Size::AspectRatio(_))
    }

    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.intrinsic_reads_other_axis(axis), no_unwind))]
    pub(crate) fn intrinsic_reads_other_axis(&self, axis: Axis) -> bool {
        self.text_wraps_on(axis) || self.measure.custom.reads_other_axis(axis)
    }

    /// Whether its parent reads it on other terms than its own axes: turned
    /// a quarter, or under a layout transform. The shortcuts that read a
    /// child on its parent's axis step aside for it.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.reframed(), no_unwind))]
    pub(crate) fn reframed(&self) -> bool {
        self.node.turned || self.node.transform.is_some()
    }

    /// Whether it is a grid that keeps its items off its corners cell by
    /// cell (`Containment::AvoidCornersPerItem`, `GEOMETRY.md` §4): forward
    /// on both axes and not in lanes, so each item's cell and the tracks
    /// before it are known from its placement.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.per_cell_grid(), no_unwind))]
    pub(crate) fn per_cell_grid(&self) -> bool {
        match self.layout.arrangement {
            ChildrenLayout::Grid { lanes, .. } =>
                !lanes && matches!(self.layout.containment, crate::geometry::Containment::AvoidCornersPerItem)
                    && !self.layout.origin_flipped.x && !self.layout.origin_flipped.y,
            _ => false,
        }
    }

    /// Whether one of its sizes, minimums or maximums is a `Fill` or a
    /// fraction: its size reads its parent's.
    #[cfg(not(verus_keep_ghost))]
    pub(crate) fn reads_parent_size(&self) -> bool {
        let flex = |size: Option<Size>| matches!(size, Some(Size::Fill | Size::Frac(_)));
        [Some(self.rules.size.x), Some(self.rules.size.y), self.rules.min.x, self.rules.min.y, self.rules.max.x, self.rules.max.y].into_iter().any(flex)
    }

    /// Default values for the `LayoutParams`.
    pub const DEFAULT: LayoutParams = LayoutParams {
        rules: BoxRules::FILL,
        measure: Measure::NONE,
        layout: ChildrenParams::DEFAULT,
        item: ItemParams::DEFAULT,
        node: NodeParams::DEFAULT,
    };
}

impl Default for LayoutParams {
    fn default() -> Self {
        Self::DEFAULT
    }
}
