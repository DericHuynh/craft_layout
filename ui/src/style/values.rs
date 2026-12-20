//! The style core's values (`ui/docs/design/REDESIGN.md` 3.4): which sides, corners or
//! axes a setter applies to, and the units each property takes. A setter
//! is total over its value type: a value its property cannot take does not
//! compile (`padding(Sides::ALL, relative(0.5))`), rather than doing
//! nothing.
//!
//! ```
//! use craft_ui::prelude::*;
//! let _ = Harness::rx(200.0, 100.0, |_| column()
//!     .padding(Sides::ALL, space(4.0))
//!     .padding(Sides::X, px(12.0))
//!     .border(Sides::BOTTOM, px(1.0))
//!     .border_color(Sides::BOTTOM, colors().border)
//!     .radius(Corners::TOP, Radius::Theme)
//!     .size(Axes::X, relative(1.0))
//!     .into());
//! ```

use super::{InsetValue, Length, LineHeight, MarginValue};

macro_rules! mask_set {
    ($(#[$doc:meta])* $name:ident { $($(#[$cdoc:meta])* $c:ident = $v:expr),* $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub struct $name(pub(crate) u8);

        impl $name {
            $($(#[$cdoc])* pub const $c: $name = $name($v);)*
            /// Whether it has every one of `other`'s.
            pub const fn contains(self, other: $name) -> bool { self.0 & other.0 == other.0 }
        }

        impl core::ops::BitOr for $name {
            type Output = $name;
            fn bitor(self, other: $name) -> $name { $name(self.0 | other.0) }
        }
    };
}

mask_set! {
    /// Which sides of a box: `Sides::TOP`, `Sides::X` (left and right),
    /// `Sides::TOP | Sides::LEFT`.
    Sides {
        /// The top side.
        TOP = super::refinement::T,
        /// The right side.
        RIGHT = super::refinement::R,
        /// The bottom side.
        BOTTOM = super::refinement::B,
        /// The left side.
        LEFT = super::refinement::L,
        /// Left and right.
        X = super::refinement::L | super::refinement::R,
        /// Top and bottom.
        Y = super::refinement::T | super::refinement::B,
        /// All four sides.
        ALL = super::refinement::ALL,
    }
}

mask_set! {
    /// Which corners of a box: `Corners::TOP_LEFT`, `Corners::TOP` (both
    /// top corners), `Corners::ALL`.
    Corners {
        /// The top-left corner.
        TOP_LEFT = super::refinement::TL,
        /// The top-right corner.
        TOP_RIGHT = super::refinement::TR,
        /// The bottom-right corner.
        BOTTOM_RIGHT = super::refinement::BR,
        /// The bottom-left corner.
        BOTTOM_LEFT = super::refinement::BL,
        /// Both top corners.
        TOP = super::refinement::TL | super::refinement::TR,
        /// Both right corners.
        RIGHT = super::refinement::TR | super::refinement::BR,
        /// Both bottom corners.
        BOTTOM = super::refinement::BR | super::refinement::BL,
        /// Both left corners.
        LEFT = super::refinement::TL | super::refinement::BL,
        /// All four corners.
        ALL = super::refinement::TL | super::refinement::TR | super::refinement::BR | super::refinement::BL,
    }
}

mask_set! {
    /// Which axes: `Axes::X` (widths, column gaps), `Axes::Y`, `Axes::BOTH`.
    Axes {
        /// The horizontal axis: widths, column gaps.
        X = 1,
        /// The vertical axis: heights, row gaps.
        Y = 2,
        /// Both axes.
        BOTH = 3,
    }
}

/// A length in logical pixels: what padding, borders, gaps and radii
/// take. A [`Length`] too, where a property takes any length.
#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub struct Px(pub f32);

/// `value` logical pixels.
pub const fn px(value: f32) -> Px { Px(value) }

/// What a gap takes: a length, or a spacing token that the element's theme
/// resolves when its style is (`SpaceToken::Md`), so a subtree's theme
/// respaces what is already built.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spacing {
    /// A length in logical pixels.
    Px(f32),
    /// A spacing token, resolved against the element's theme.
    Token(crate::theme::SpaceToken),
}

impl From<Px> for Spacing {
    fn from(px: Px) -> Self { Spacing::Px(px.0) }
}

impl From<crate::theme::SpaceToken> for Spacing {
    fn from(token: crate::theme::SpaceToken) -> Self { Spacing::Token(token) }
}

/// Step `n` of the spacing scale: `n` × 4 px (`space(4.0)` is 16 px,
/// `space(0.5)` 2 px). A design system with another scale defines its own
/// function to `Px`.
pub const fn space(n: f32) -> Px { Px(n * 4.0) }

impl core::ops::Neg for Px {
    type Output = Px;
    fn neg(self) -> Px { Px(-self.0) }
}

/// A fraction of the parent (`relative(0.5)`: half): a [`Length`] or an
/// inset, never a padding or a border.
#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub struct Relative(pub f32);

/// `fraction` of the parent.
pub const fn relative(fraction: f32) -> Relative { Relative(fraction) }

impl From<Px> for Length {
    fn from(px: Px) -> Length { Length::Px(px.0) }
}

impl From<Relative> for Length {
    fn from(r: Relative) -> Length { Length::Frac(r.0) }
}

impl From<Px> for InsetValue {
    fn from(px: Px) -> InsetValue { InsetValue::Px(px.0) }
}

impl From<Relative> for InsetValue {
    fn from(r: Relative) -> InsetValue { InsetValue::Frac(r.0) }
}

impl From<Px> for MarginValue {
    fn from(px: Px) -> MarginValue { MarginValue::Px(px.0) }
}

impl From<Px> for LineHeight {
    fn from(px: Px) -> LineHeight { LineHeight::Px(px.0) }
}

impl From<Relative> for LineHeight {
    /// A multiple of the font size (`relative(1.5)`).
    fn from(r: Relative) -> LineHeight { LineHeight::Relative(r.0) }
}

/// A corner's radius: pixels, the theme's radius, or the one concentric
/// with the parent's (its radius minus the padding between them).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Radius {
    /// A radius in logical pixels.
    Px(f32),
    /// The theme's radius (`Theme::radius`).
    Theme,
    /// The parent's radius less the space between them, so nested corners
    /// share a center.
    Concentric,
}

impl From<Px> for Radius {
    fn from(px: Px) -> Radius { Radius::Px(px.0) }
}

/// How a border or an outline is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BorderStyle {
    /// A continuous line.
    #[default]
    Solid,
    /// A dashed line.
    Dashed,
}

/// Whether a box is drawn (it keeps its place either way).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Visibility {
    /// Drawn.
    #[default]
    Visible,
    /// Not drawn, but still taking its space.
    Hidden,
}

/// Upright or slanted text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FontStyle {
    /// Upright text.
    #[default]
    Normal,
    /// Slanted text.
    Italic,
}

/// Whether text wraps at the box's edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WhiteSpace {
    /// Wraps at the box's edge.
    #[default]
    Normal,
    /// One line.
    NoWrap,
}

/// What text too long for its box shows where it is cut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextOverflow {
    /// Cut at the edge.
    #[default]
    Clip,
    /// An ellipsis at the end.
    Ellipsis,
    /// An ellipsis in the middle (a path: the start and the file name stay).
    EllipsisMiddle,
}

/// The pointer's shape over a box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Cursor {
    /// The platform's default arrow.
    #[default]
    Default,
    /// A pointing hand, for links and clickable things.
    Pointer,
    /// An I-beam, for selectable or editable text.
    Text,
    /// Arrows in four directions, for something that can be moved.
    Move,
    /// A forbidden sign, for an action that is unavailable.
    NotAllowed,
    /// An open hand, for something that can be dragged.
    Grab,
    /// A left-right arrow, for resizing a column.
    ColResize,
    /// An up-down arrow, for resizing a row.
    RowResize,
}
