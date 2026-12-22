//! Styles, built with GPUI's [`Styled`] methods, which take Tailwind's names
//! and scales (`.flex().gap_4().p_2().rounded_lg()`).
//!
//! An element's computed [`Style`] is the default style refined by the
//! operations its builder recorded ([`StyleRefinement`]). Layout fields
//! become [`craft_flat::declare::LayoutParams`]; the rest are painted.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
pub(crate) mod palette;
pub use palette::{lookup, try_tw, tw};
pub(crate) mod areas;
pub use areas::{AreaError, AreaRect, GridAreas, GridPlace};
// Reference resolver for CRAFT_SCENE_STYLE=check and graph tests.
#[cfg(any(feature = "std", test))]
pub(crate) mod attribute;
mod refinement;
#[doc(hidden)]
pub use refinement::{base_color_views, color_views, fill_views, font_choice_views};
mod styled;
mod values;
pub use values::{Axes, BorderStyle, Corners, Cursor, FontStyle, Px, Radius, Relative, Sides, Spacing, TextOverflow, Visibility, WhiteSpace, px, relative, space};

pub use refinement::{BaseColor, Color, Fill, FontChoice, FontWeight, InsetValue, StyleRefinement, conic_gradient, linear_gradient, radial_gradient};
pub(crate) use refinement::{ALL, B, BL, BR, L, R, T, TL, TR, Tint};
#[doc(hidden)]
pub use refinement::Op;
pub use styled::{Aligns, ContainerStyle, GridStyle, Grows, Insets, ItemOps, Margins, Orders, SequenceStyle, Spans, Styled};
/// Tailwind's names over the core (the `tailwind` feature). Without the
/// feature the kit still uses them inside the crate.
#[cfg(feature = "tailwind")]
pub mod tailwind;
#[cfg(not(feature = "tailwind"))]
#[allow(dead_code)] // The names the kit itself does not write are for the feature.
pub(crate) mod tailwind;

/// Every builder trait of styles and items, for `use crate::style::traits::*`.
pub(crate) mod color;
pub use color::{Derived, DerivedColor, Oklab, Oklch, contrast_color, oklch};


use craft_flat::declare::{Anchor, Arrange, Axis, ChildrenLayout, LayoutParams, MainAxisCellSize, Margin, Pos, Size, TextContent, Xy};
use crate::open_enum;

/// A color with straight alpha, channels in `0..=1`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rgba {
    /// Red, 0 to 1.
    pub r: f32,
    /// Green, 0 to 1.
    pub g: f32,
    /// Blue, 0 to 1.
    pub b: f32,
    /// Opacity, 0 (transparent) to 1 (opaque).
    pub a: f32,
}

/// A color from `0xRRGGBB`, as GPUI's `rgb`.
pub const fn rgb(hex: u32) -> Rgba {
    Rgba {
        r: ((hex >> 16) & 0xff) as f32 / 255.0,
        g: ((hex >> 8) & 0xff) as f32 / 255.0,
        b: (hex & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

// No `rgba`: one constructor per color space (`rgb`, `oklch`), and alpha on
// any color with `.with_alpha(a)` (the CSS WG's own mistake: `rgba()` and
// `hsla()` should never have been separate functions).

impl Rgba {
    /// Opaque white.
    pub const WHITE: Rgba = rgb(0xffffff);
    /// Opaque black.
    pub const BLACK: Rgba = rgb(0x000000);
    /// No color at all: fully transparent.
    pub const TRANSPARENT: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

    /// This color with its opacity multiplied by `a` (0 to 1).
    pub fn with_alpha(self, a: f32) -> Rgba {
        Rgba { a: self.a * a, ..self }
    }

    /// `#rrggbb` for the color channels.
    pub fn hex(&self) -> String {
        let channel = |v: f32| crate::math::round(v.clamp(0.0, 1.0) * 255.0) as u8;
        format!("#{:02x}{:02x}{:02x}", channel(self.r), channel(self.g), channel(self.b))
    }

    /// The color a hex code writes: `#rgb`, `#rgba`, `#rrggbb` or
    /// `#rrggbbaa`, the `#` optional, either case. `None` for anything
    /// else.
    pub fn parse_hex(code: &str) -> Option<Rgba> {
        let digits = code.strip_prefix('#').unwrap_or(code);
        if !digits.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
        let nibble = |i: usize| u8::from_str_radix(&digits[i..i + 1], 16).ok().map(|v| v * 17);
        let byte = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).ok();
        let [r, g, b, a] = match digits.len() {
            3 => [nibble(0)?, nibble(1)?, nibble(2)?, 255],
            4 => [nibble(0)?, nibble(1)?, nibble(2)?, nibble(3)?],
            6 => [byte(0)?, byte(2)?, byte(4)?, 255],
            8 => [byte(0)?, byte(2)?, byte(4)?, byte(6)?],
            _ => return None,
        };
        let f = |v: u8| v as f32 / 255.0;
        Some(Rgba { r: f(r), g: f(g), b: f(b), a: f(a) })
    }
}

/// A color as hue (degrees, 0 to 360), saturation, lightness and alpha
/// (each 0 to 1): how a color picker's sliders set it.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Hsla {
    /// Hue in degrees, 0 to 360.
    pub h: f32,
    /// Saturation, 0 (gray) to 1.
    pub s: f32,
    /// Lightness, 0 (black) to 1 (white).
    pub l: f32,
    /// Opacity, 0 (transparent) to 1 (opaque).
    pub a: f32,
}

impl From<Hsla> for Rgba {
    fn from(c: Hsla) -> Rgba {
        let (h, s, l) = (crate::math::rem_euclid(c.h, 360.0) / 60.0, c.s.clamp(0.0, 1.0), c.l.clamp(0.0, 1.0));
        let chroma = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let x = chroma * (1.0 - (crate::math::rem_euclid(h, 2.0) - 1.0).abs());
        let (r, g, b) = match h as u32 { 0 => (chroma, x, 0.0), 1 => (x, chroma, 0.0), 2 => (0.0, chroma, x), 3 => (0.0, x, chroma), 4 => (x, 0.0, chroma), _ => (chroma, 0.0, x) };
        let m = l - chroma / 2.0;
        Rgba { r: r + m, g: g + m, b: b + m, a: c.a.clamp(0.0, 1.0) }
    }
}

impl From<Rgba> for Hsla {
    fn from(c: Rgba) -> Hsla {
        let (max, min) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
        let l = (max + min) / 2.0;
        let d = max - min;
        if d <= f32::EPSILON { return Hsla { h: 0.0, s: 0.0, l, a: c.a }; }
        let s = d / (1.0 - (2.0 * l - 1.0).abs());
        let h = if max == c.r { crate::math::rem_euclid((c.g - c.b) / d, 6.0) } else if max == c.g { (c.b - c.r) / d + 2.0 } else { (c.r - c.g) / d + 4.0 };
        Hsla { h: h * 60.0, s, l, a: c.a }
    }
}

/// A length on one axis.
#[open_enum]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Length {
    /// Sized by the parent's layout: stretched or fitted to content.
    #[default]
    Auto,
    /// Logical pixels.
    Px(f32),
    /// A bound in logical pixels applied only on the parent's main axis.
    /// Used for minimums and maximums by [`Styled::constrain`].
    MainPx(f32),
    /// A fraction of the parent.
    Frac(f32),
    /// The window's extent.
    Screen,
    /// The content's extent: never stretched across a row or a column. Along
    /// a row it still shrinks with its line, as an auto width does.
    Fit,
    /// The space its parent gives it: across a sequence, stretched to the
    /// line, whatever the container's `items_*`; along it, an equal share
    /// of the free space.
    Fill,
    /// The smallest the content can be: text at its longest word, and
    /// children at their own min-content. Mainly a minimum, so a shrinking
    /// item keeps its words whole (`min_w_content`).
    MinContent,
}

/// Lines in the gaps between a container's columns or rows (CSS's proposed
/// gap decorations). Rules paint above the container's background and below
/// its children, row rules over column rules.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GapRule {
    /// The line's thickness in logical pixels.
    pub width: f32,
    /// Its color; `None` is the theme's border color.
    pub color: Option<crate::style::refinement::Color>,
    /// How far each line stops short of its ends.
    pub inset: f32,
    /// Whether a line breaks where an item spans across its gap.
    pub extent: RuleExtent,
}

impl GapRule {
    /// A `width` line in the theme's border color, broken around spanning items.
    pub const fn new(width: f32) -> Self { Self { width, color: None, inset: 0.0, extent: RuleExtent::Segmented } }
    /// In `color`.
    pub fn color(mut self, color: impl Into<crate::style::refinement::Color>) -> Self { self.color = Some(color.into()); self }
    /// Stopping `inset` short of each end.
    pub const fn inset(mut self, inset: f32) -> Self { self.inset = inset; self }
    /// Running the whole length, over items that span the gap.
    pub const fn full(mut self) -> Self { self.extent = RuleExtent::Full; self }
}

/// Where a gap rule runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum RuleExtent {
    /// Broken where an item spans across the gap.
    #[default]
    Segmented,
    /// The whole length of the container.
    Full,
}

/// A gap rule with its color resolved.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ResolvedRule {
    /// The line's thickness in logical pixels.
    pub width: f32,
    /// Its color.
    pub color: Rgba,
    /// How far each line stops short of its ends.
    pub inset: f32,
    /// Whether a line breaks where an item spans across its gap.
    pub extent: RuleExtent,
}

/// The order an element's children are read in, by assistive technology and
/// by Tab, when `order` moves them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ReadingOrder {
    /// As the code lists them, whatever `order` does to the layout (the
    /// accessible default: CSS's `order` breaks this, and `reading-flow`
    /// came years later to fix it).
    #[default]
    Source,
    /// As they are laid out.
    Visual,
}


/// How a wrapping container breaks and arranges its lines beyond the greedy
/// default (`flex_wrap_balance`, `wrap_last_line`); the line gap comes from
/// the gap. Lowered into `craft_flat::declare::Lines`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrapLines {
    /// Lines of similar length (`craft_flat::declare::Lines::balance`).
    pub balance: bool,
    /// How the last line is arranged when there is more than one.
    pub last_line: craft_flat::declare::LastLine,
}

impl WrapLines {
    /// Greedy lines, the last arranged like the others.
    pub const DEFAULT: WrapLines = WrapLines { balance: false, last_line: craft_flat::declare::LastLine::Same };
}

/// How an element lays out its children, or whether it is shown.
#[open_enum]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Display {
    /// A sequence (`row`, `column`): `Block` and `Flex` are the same, along
    /// `direction`.
    #[default]
    Block,
    /// A sequence, as `Block`.
    Flex,
    /// A grid of rows and columns.
    Grid,
    /// Each child alone in the content box (`overlay`).
    Overlay,
    /// Not shown: no box at all.
    Hidden,
}

/// Which way a sequence runs.
#[open_enum]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Direction {
    /// Children side by side (`row`).
    Row,
    /// The default: a plain element (`column`, `div`) stacks its children.
    #[default]
    Column,
}

/// Where children go along a sequence's direction (CSS `justify-content`).
#[open_enum]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Justify {
    /// Packed at the start.
    #[default]
    Start,
    /// Packed at the end.
    End,
    /// Packed in the middle.
    Center,
    /// The free space between them, none at the ends.
    Between,
    /// The free space around each, half-size at the ends.
    Around,
    /// The free space equal between them and at the ends.
    Evenly,
}

/// Where children go across a sequence's direction (CSS `align-items`).
#[open_enum]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Align {
    /// Stretched to fill the line.
    #[default]
    Stretch,
    /// At the start.
    Start,
    /// In the middle.
    Center,
    /// At the end.
    End,
}

/// Whether an element is laid out in flow or placed by its insets.
#[open_enum]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Position {
    /// In the flow: laid out by its parent.
    #[default]
    Static,
    /// In the flow (CSS `relative`).
    Relative,
    /// Out of the flow, placed in its parent by its insets.
    Absolute,
}

/// An inset: how far an element sits from a side of its parent.
#[open_enum]
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Inset {
    /// Logical pixels.
    Px(f32),
    /// A fraction of the parent.
    Frac(f32),
}

/// A margin: pixels or auto.
#[open_enum]
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MarginValue {
    /// Logical pixels.
    Px(f32),
    /// Auto: on both the left and right, it centers the element in a column; alone, no space.
    Auto,
}

impl Default for MarginValue {
    fn default() -> Self {
        MarginValue::Px(0.0)
    }
}

/// Which way rows and text run (HTML's `dir`). Right to left mirrors the
/// layout: rows, grids and wraps start at the right, alignment's start is
/// the right, the two sides of padding, margins, borders, corners, insets
/// and text alignment trade places, arrows and chevrons point the other
/// way, and text runs right to left (its bidirectional base level). A
/// layout rule (`LayoutDefaults::dir`), so it inherits as the others do.
///
/// [`Dir::Auto`] leaves the layout's direction as inherited and lets each
/// paragraph of text choose its own ([`LayoutDefaults::dir_auto`]).
#[open_enum]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Dir {
    /// Left to right.
    #[default]
    Ltr,
    /// Right to left.
    Rtl,
    /// Each paragraph of text (its lines between hard breaks, `\n`) runs
    /// the way its first strong character says, as HTML's `dir="auto"`
    /// does for a whole element and CSS's `unicode-bidi: plaintext` per
    /// paragraph ([`crate::intl::line_direction`]): Hebrew or Arabic first
    /// runs right to left and starts at the right, Latin first left to
    /// right. A paragraph with nothing strong (an empty line) takes the one
    /// before it's direction; the first, the inherited direction. Text
    /// alignment's start and end follow each paragraph's direction. The
    /// layout (rows, padding, insets) keeps the inherited direction. Given
    /// to an element, an explicit `Ltr` or `Rtl` further in turns it off.
    Auto,
}

/// Where lines of text sit in their box.
#[open_enum]
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TextAlign {
    /// Against the left (the right in right-to-left text).
    Left,
    /// Centered.
    Center,
    /// Against the right (the left in right-to-left text).
    Right,
}

/// A line drawn with text.
#[open_enum]
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Decoration {
    /// No line.
    None,
    /// A line under the text.
    Underline,
    /// A line through the text.
    LineThrough,
}

/// A change of case for display, as CSS `text-transform`.
#[open_enum]
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Transform {
    /// As written.
    None,
    /// All uppercase.
    Upper,
    /// All lowercase.
    Lower,
    /// Each word's first letter uppercase.
    Capitalize,
}

/// The height of a line of text.
#[open_enum]
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum LineHeight {
    /// A multiple of the font size.
    Relative(f32),
    /// Logical pixels.
    Px(f32),
}

/// An axis-aligned transform: a translation in pixels and a scale, about
/// an origin given as fractions of the element's box.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Transform2 {
    /// The offset in logical pixels, x and y.
    pub translate: [f32; 2],
    /// The scale factor along x and y (1: unscaled).
    pub scale: [f32; 2],
    /// The point it scales about, as fractions of the box (0.5: the center).
    pub origin: [f32; 2],
    /// Degrees, clockwise (CSS `rotate`), about the origin, after the
    /// translation and scale.
    pub rotate: f32,
}

impl Default for Transform2 {
    fn default() -> Self {
        Transform2 { translate: [0.0; 2], scale: [1.0; 2], origin: [0.5; 2], rotate: 0.0 }
    }
}

/// A box shadow, as CSS `box-shadow`: its offset, blur radius, spread and
/// color; `inset` draws it inside the box.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shadow {
    /// The horizontal offset in logical pixels.
    pub x: f32,
    /// The vertical offset in logical pixels.
    pub y: f32,
    /// The blur radius in logical pixels.
    pub blur: f32,
    /// How far the shadow grows past the box before it blurs.
    pub spread: f32,
    /// The shadow's color.
    pub color: Rgba,
    /// Drawn inside the box instead of behind it.
    pub inset: bool,
}

impl Shadow {
    /// A black drop shadow `y` below, `blur` wide, at `alpha` (Tailwind's
    /// `shadow-*` presets).
    pub const fn drop(y: f32, blur: f32, alpha: f32) -> Shadow {
        Shadow { x: 0.0, y, blur, spread: 0.0, color: Rgba { r: 0.0, g: 0.0, b: 0.0, a: alpha }, inset: false }
    }
}

/// Inherited text properties. `None` inherits from the parent.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct TextStyle {
    /// Font size in logical pixels.
    pub size: Option<f32>,
    /// Line box height.
    pub line_height: Option<LineHeight>,
    /// Font weight, 100 to 900 (400 regular, 700 bold).
    pub weight: Option<u16>,
    /// Text color.
    pub color: Option<Rgba>,
    /// Horizontal alignment of the lines.
    pub align: Option<TextAlign>,
    /// Italic.
    pub italic: Option<bool>,
    /// Underline or strikethrough.
    pub decoration: Option<Decoration>,
    /// Case change: upper, lower or capitalized.
    pub transform: Option<Transform>,
    /// Letter spacing in em.
    pub tracking: Option<f32>,
    /// Kept on one line instead of wrapping.
    pub no_wrap: Option<bool>,
    /// Cut to one line ending in an ellipsis when it does not fit (`truncate`).
    pub ellipsis: Option<bool>,
    /// At most this many lines, the last ending in an ellipsis when text was
    /// cut (`line_clamp`); 0 for no limit.
    pub line_clamp: Option<u16>,
    /// How wrapping lines are chosen (`text_balance`, `text_pretty`).
    pub wrap: Option<crate::text::TextWrap>,
    /// An ellipsis in the middle (`truncate_middle`).
    pub middle: Option<bool>,
    /// The font shrinks so the text fits on one line (`text_fit`).
    pub fit: Option<bool>,
    /// The font families, as a [`font_stack`](crate::text::font_stack) key.
    pub font: Option<u16>,
    /// OpenType features turned on and off here ([`FontFeature`](crate::text::FontFeature) bits).
    pub features: Option<(u32, u32)>,
    /// The width axis, in percent (`font_stretch`).
    pub stretch: Option<f32>,
}

impl TextStyle {
    /// `self` with every unset property taken from `parent`.
    pub fn inherit(&self, parent: &ResolvedText) -> ResolvedText {
        let size = self.size.unwrap_or(parent.size);
        let line_height = match self.line_height {
            Some(LineHeight::Px(height)) => height,
            Some(LineHeight::Relative(factor)) => size * factor,
            // A size change resets the leading, as Tailwind's font sizes do.
            None if self.size.is_some() => default_leading(size),
            None => parent.line_height,
        };
        ResolvedText {
            size,
            line_height,
            weight: self.weight.unwrap_or(parent.weight),
            color: self.color.unwrap_or(parent.color),
            align: self.align.unwrap_or(parent.align),
            italic: self.italic.unwrap_or(parent.italic),
            decoration: self.decoration.unwrap_or(parent.decoration),
            transform: self.transform.unwrap_or(parent.transform),
            tracking: self.tracking.unwrap_or(parent.tracking),
            no_wrap: self.no_wrap.unwrap_or(parent.no_wrap),
            ellipsis: self.ellipsis.unwrap_or(parent.ellipsis),
            line_clamp: self.line_clamp.unwrap_or(parent.line_clamp),
            wrap: self.wrap.unwrap_or(parent.wrap),
            middle: self.middle.unwrap_or(parent.middle),
            fit: self.fit.unwrap_or(parent.fit),
            font: self.font.unwrap_or(parent.font),
            features: self.features.map_or(parent.features, |(on, off)| (parent.features | on) & !off),
            stretch: self.stretch.unwrap_or(parent.stretch),
        }
    }
}

/// Tailwind's leading for each text size.
pub(crate) fn default_leading(size: f32) -> f32 {
    match size {
        s if s <= 12.0 => 16.0,
        s if s <= 14.0 => 20.0,
        s if s <= 16.0 => 24.0,
        s if s <= 20.0 => 28.0,
        s if s <= 24.0 => 32.0,
        s if s <= 30.0 => 36.0,
        s if s <= 36.0 => 40.0,
        s => s,
    }
}

/// Text properties with inheritance applied.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ResolvedText {
    /// Font size in logical pixels.
    pub size: f32,
    /// Line box height in logical pixels.
    pub line_height: f32,
    /// Font weight, 100 to 900.
    pub weight: u16,
    /// Text color.
    pub color: Rgba,
    /// Horizontal alignment of the lines.
    pub align: TextAlign,
    /// Italic.
    pub italic: bool,
    /// Underline or strikethrough.
    pub decoration: Decoration,
    /// Case change.
    pub transform: Transform,
    /// Letter spacing in em.
    pub tracking: f32,
    /// Kept on one line instead of wrapping.
    pub no_wrap: bool,
    /// Cut to one line ending in an ellipsis when it does not fit.
    pub ellipsis: bool,
    /// At most this many lines (0: no limit).
    pub line_clamp: u16,
    /// How wrapping lines are chosen.
    pub wrap: crate::text::TextWrap,
    /// An ellipsis in the middle instead of at the end.
    pub middle: bool,
    /// The font shrinks so the text fits on one line.
    pub fit: bool,
    /// A [`font_stack`](crate::text::font_stack) key; 0 for any face.
    pub font: u16,
    /// OpenType features turned on ([`FontFeature`](crate::text::FontFeature)
    /// bits).
    pub features: u32,
    /// The width axis, in percent (100: normal).
    pub stretch: f32,
}

impl ResolvedText {
    /// How many of `count` lines show, and whether text was cut (so the
    /// last shown line ends in an ellipsis): one line under `ellipsis`, at
    /// most `line_clamp` under a clamp.
    pub(crate) fn shown_lines(&self, count: usize) -> (usize, bool) {
        let limit = if self.ellipsis { 1 } else if self.line_clamp > 0 { usize::from(self.line_clamp) } else { usize::MAX };
        (count.min(limit), count > limit)
    }

    /// `shown_lines` for text whose lines follow its shape (`GEOMETRY.md`
    /// §6), the shape's last row `last`: under `ellipsis`, the lines on the
    /// shape's rows (at least one), the last cut with an ellipsis when more
    /// follow, so text too long for its shape ends inside it.
    pub(crate) fn shown_shaped_lines(&self, lines: &[crate::text::Line], last: Option<u32>) -> (usize, bool) {
        match last {
            Some(last) if self.ellipsis => {
                let inside = lines.iter().take_while(|line| line.shape.is_none_or(|shape| shape.row <= last)).count().max(1).min(lines.len());
                (inside, inside < lines.len())
            }
            _ => self.shown_lines(lines.len()),
        }
    }
}

impl Default for ResolvedText {
    fn default() -> Self {
        Self {
            size: 16.0,
            line_height: 24.0,
            weight: 400,
            color: Rgba::BLACK,
            align: TextAlign::Left,
            italic: false,
            decoration: Decoration::None,
            transform: Transform::None,
            tracking: 0.0,
            no_wrap: false,
            ellipsis: false,
            line_clamp: 0,
            wrap: crate::text::TextWrap::Greedy,
            middle: false,
            fit: false,
            font: 0,
            features: 0,
            stretch: 100.0,
        }
    }
}

/// An element's computed style.
#[derive(Clone, PartialEq, Debug)]
pub struct Style {
    /// How its children are laid out: a sequence, a grid or an overlay.
    pub display: Display,
    /// Whether a sequence runs as a row or a column.
    pub direction: Direction,
    /// Its children in reverse order along the direction.
    pub reverse: bool,
    /// Its children wrap onto further lines when they do not fit.
    pub wrap: bool,
    /// A grid's columns (`grid_cols`); `None` is one column.
    pub grid_columns: Option<craft_flat::declare::MainAxisCellSize>,
    /// A grid's rows (`grid_rows`); `None` is equal rows.
    pub grid_rows: Option<craft_flat::declare::GridTracks>,
    /// How many grid columns the item spans (1 by default).
    pub col_span: u16,
    /// Explicit placement: start lines, row span, named area.
    pub grid_place: GridPlace,
    /// A grid's named areas (`grid_areas`).
    pub grid_areas: Option<alloc::sync::Arc<GridAreas>>,
    /// A grid laid out in lanes (masonry, `grid_lanes`).
    pub lanes: bool,
    /// A grid whose rows are its parent grid's (`grid_rows_subgrid`).
    pub subgrid_rows: bool,
    /// A wrap's line breaking and last line (`flex_wrap_balance`,
    /// `wrap_last_line`).
    pub wrap_lines: crate::style::WrapLines,
    /// Whether it is laid out in flow or placed by its insets.
    pub position: Position,
    /// Top, right, bottom, left.
    pub inset: [Option<Inset>; 4],
    /// `-translate-x-1/2` and `-translate-y-1/2`: anchor at the center.
    pub center_anchor: [bool; 2],
    /// Its width.
    pub width: Length,
    /// Its height.
    pub height: Length,
    /// Its smallest width.
    pub min_w: Option<Length>,
    /// Its smallest height.
    pub min_h: Option<Length>,
    /// Its largest width.
    pub max_w: Option<Length>,
    /// Its largest height.
    pub max_h: Option<Length>,
    /// Width over height.
    pub aspect: Option<f32>,
    /// Top, right, bottom, left.
    pub padding: [f32; 4],
    /// Top, right, bottom, left.
    pub margin: [MarginValue; 4],
    /// Column gap and row gap.
    pub gap: [f32; 2],
    /// How its children are spaced along the main axis.
    pub justify: Justify,
    /// How its children are aligned across the main axis.
    pub items: Align,
    /// Alignment of its children along x and y, whatever its direction
    /// (`align_x`, `align_y`): over `justify` and `items` on that axis.
    pub align_x: Option<Align>,
    /// Alignment of its children along y, whatever its direction (see
    /// `align_x`).
    pub align_y: Option<Align>,
    /// Its own alignment across its parent's main axis, over the parent's
    /// `items`.
    pub self_align: Option<Align>,
    /// How much of its parent's free space it takes, as a share against its
    /// siblings (0: none).
    pub grow: f32,
    /// Where the item goes among its siblings for layout and paint: by
    /// `order`, ties in source order. Reading and Tab order stay in source
    /// order unless the parent asks for `ReadingOrder::Visual`.
    pub order: i32,
    /// Whether this element's children are read and tabbed through in
    /// source order or in the order they are laid out.
    pub reading_order: ReadingOrder,
    /// Lines between the columns and between the rows (`column_rules`, `row_rules`).
    pub gap_rules: [Option<ResolvedRule>; 2],
    /// The layout scope (`env::provide(env::Layout, ..)`) the element was built in; `None` outside one.
    pub layout: Option<ScopeRules>,
    /// Changes to its own layout rules (`with_layout_edits`).
    pub layout_edit: LayoutEdit,
    /// Changes to the rules its children receive (`with_child_layout_edits`).
    pub layout_for_children: LayoutEdit,
    /// Whether the item shrinks along its parent's main axis when the row
    /// overflows (`None`: items sized by their content shrink, items with
    /// an explicit size do not).
    pub shrink: Option<bool>,
    /// The item's size along its parent's main axis before it grows or
    /// shrinks, over its width or height there.
    pub basis: Option<Length>,
    /// Its stacking order among its siblings: higher paints on top.
    pub z: i32,
    /// Its background fill; `None` is transparent.
    pub bg: Option<Background>,
    /// The tint mixed into `bg` (`Styled::tint`; a kit state's over an
    /// app's own background), and how much: kept for the inspector.
    pub tint: Option<(Rgba, f32)>,
    /// Border widths: top, right, bottom, left.
    pub border: [f32; 4],
    /// Top, right, bottom, left; `None` is the theme's border color.
    pub border_color: [Option<Rgba>; 4],
    /// The border is drawn dashed.
    pub dashed: bool,
    /// Top-left, top-right, bottom-right, bottom-left.
    pub radius: [f32; 4],
    /// The corners' superellipse exponent `n` (`|x/r|ⁿ + |y/r|ⁿ = 1`,
    /// `Styled::corner_shape`): 2 round, 4 a squircle, 1 a bevel; below 1
    /// concave (½ a scoop, 0 a notch, `shape::Shape::corners`).
    pub corners: f32,
    /// The corners (bits `1 << corner`, in `radius`'s order) whose radius
    /// follows the nearest rounded ancestor's (`CornerRadius::Concentric`):
    /// resolved after layout (`Graph::resolve_concentric`), `radius` there
    /// is unused.
    pub concentric: u8,
    /// Box shadows, drawn in order (the first on top, as CSS lists them).
    pub shadows: Vec<Shadow>,
    /// A paint-time transform (CSS `translate`, `scale`,
    /// `transform-origin`): it moves what the element and its subtree draw,
    /// where they are hit and where assistive technology finds them, and
    /// not the layout.
    pub transform: Option<Transform2>,
    /// Its layout transform (WPF's `LayoutTransform`, `GEOMETRY.md` §2):
    /// the linear map its layout ops compose, about its centre.
    pub layout_linear: Option<craft_flat::declare::Linear>,
    /// How its layout transform fills its parent (`Styled::layout_fit`).
    pub layout_fit: craft_flat::declare::Fit,
    /// What its children are kept inside (`Styled::avoid_corners`).
    pub containment: craft_flat::declare::Containment,
    /// Its sequence's gaps are between its children's shapes
    /// (`SequenceStyle::contour_spacing`).
    pub contour_spacing: bool,
    /// Sticky insets, top, right, bottom, left (CSS `position: sticky`): the
    /// element shows where layout put it until scrolling its nearest scroll
    /// container would take that side past the inset, then holds there,
    /// within its parent. A paint-time offset (`frame::sticky_offset`), as a
    /// transform is: it costs nothing at layout.
    pub sticky: Option<[Option<f32>; 4]>,
    /// An outline outside the border box, as CSS `outline`, but with a width
    /// per side like `border`: top, right, bottom, left. It takes no room.
    pub outline: [f32; 4],
    /// The gap between the border box and the outline (`outline-offset`).
    pub outline_offset: f32,
    /// The outline's color; `None` is the theme's ring color.
    pub outline_color: Option<Rgba>,
    /// The outline is drawn dashed.
    pub outline_dashed: bool,
    /// How opaque it and its subtree are, 0 to 1.
    pub opacity: f32,
    /// What overflows it is clipped (`overflow_hidden`).
    pub clip: bool,
    /// Its text properties, inherited by its descendants.
    pub text: TextStyle,
    /// A pointing-hand cursor over it.
    pub cursor_pointer: bool,
    /// Whether it takes pointer events (on by default; off, they pass through
    /// to what is under it).
    pub pointer_events: bool,
    /// How far, in logical pixels, the area that takes pointer events
    /// reaches past the painted shape on every side (`hit_slop`).
    pub hit_slop: f32,
    /// `invisible()` (`Some(false)`): laid out but not painted or hit, and
    /// so are its descendants unless one says `visible()` (`Some(true)`),
    /// as CSS's inherited `visibility` is. `None`: as its parent.
    pub visible: Option<bool>,
}

/// A resolved fill.
#[open_enum]
#[derive(Clone, Debug, PartialEq)]
pub enum Background {
    /// A solid color.
    Solid(Rgba),
    /// A CSS linear gradient: its angle in degrees and its color stops.
    Linear(f32, Vec<(f32, Rgba)>),
    /// A circular gradient from a center (fractions of the box) out to the
    /// farthest corner, as `radial-gradient(circle farthest-corner at …)`.
    Radial([f32; 2], Vec<(f32, Rgba)>),
    /// A sweep around a center (fractions of the box), starting at an angle
    /// in degrees clockwise from the top, as `conic-gradient(from … at …)`.
    Conic(f32, [f32; 2], Vec<(f32, Rgba)>),
}

impl Default for Style {
    fn default() -> Self {
        Self {
            display: Display::Block,
            direction: Direction::Column,
            reverse: false,
            wrap: false,
            grid_columns: None,
            grid_rows: None,
            col_span: 1,
            grid_place: GridPlace::default(),
            grid_areas: None,
            lanes: false,
            subgrid_rows: false,
            wrap_lines: crate::style::WrapLines::DEFAULT,
            position: Position::Static,
            inset: [None; 4],
            center_anchor: [false; 2],
            width: Length::Auto,
            height: Length::Auto,
            min_w: None,
            min_h: None,
            max_w: None,
            max_h: None,
            aspect: None,
            padding: [0.0; 4],
            margin: [MarginValue::default(); 4],
            gap: [0.0; 2],
            justify: Justify::Start,
            align_x: None,
            align_y: None,
            items: Align::Stretch,
            self_align: None,
            grow: 0.0,
            order: 0,
            reading_order: ReadingOrder::Source,
            gap_rules: [None; 2],
            layout: None,
            layout_edit: LayoutEdit::new(),
            layout_for_children: LayoutEdit::new(),
            shrink: None,
            basis: None,
            z: 0,
            bg: None,
            tint: None,
            border: [0.0; 4],
            border_color: [None; 4],
            dashed: false,
            radius: [0.0; 4],
            corners: 2.0,
            concentric: 0,
            shadows: Vec::new(),
            transform: None,
            layout_linear: None,
            layout_fit: craft_flat::declare::Fit::MaxArea,
            containment: craft_flat::declare::Containment::Box,
            contour_spacing: false,
            sticky: None,
            outline: [0.0; 4],
            outline_offset: 0.0,
            outline_color: None,
            outline_dashed: false,
            opacity: 1.0,
            clip: false,
            text: TextStyle::default(),
            cursor_pointer: false,
            pointer_events: true,
            hit_slop: 0.0,
            visible: None,
        }
    }
}

impl Style {
    /// Whether this element's children are laid out along `axis`.
    /// Its children's alignment along its main axis: `align_x`/`align_y` on
    /// that axis, else `justify`.
    pub(crate) fn justify_now(&self) -> Justify {
        let along = match self.main_axis() { Some(Axis::X) => self.align_x, Some(Axis::Y) => self.align_y, None => None };
        match along {
            Some(Align::Center) => Justify::Center,
            Some(Align::End) => Justify::End,
            Some(_) => Justify::Start,
            None => self.justify,
        }
    }

    /// Its children's alignment across its main axis: `align_x`/`align_y`
    /// on that axis, else `items`.
    pub(crate) fn items_now(&self) -> Align {
        let across = match self.main_axis() { Some(Axis::X) => self.align_y, Some(Axis::Y) => self.align_x, None => None };
        across.unwrap_or(self.items)
    }

    pub(crate) fn main_axis(&self) -> Option<Axis> {
        match self.display {
            Display::Block | Display::Flex => Some(match self.direction {
                Direction::Row => Axis::X,
                Direction::Column => Axis::Y,
            }),
            Display::Hidden => Some(Axis::Y),
            Display::Grid | Display::Overlay => None,
        }
    }
}

/// What an element is, for layout.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum NodeKind {
    Box,
    Text,
    /// An invisible marker that keeps a dynamic region's place.
    Anchor,
    /// The window's root.
    Body,
}

/// The layout rules craft applies when an element does not say otherwise.
/// Each is a documented choice where CSS has an implicit, context-dependent
/// one. How an element gets them is its `Inherit` mode; its own
/// `with_layout_edits` and its parent's `with_child_layout_edits` change them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LayoutDefaults {
    /// How an item sized by its content shrinks along a row that overflows
    /// (`Proportional`: CSS's `flex-shrink: 1`, down to nothing rather than to
    /// its content, which `min_w_content` asks for). Items with an explicit
    /// width keep it unless they say `flex_shrink()`.
    pub row_items: Shrink,
    /// A shrinking row item stops at what its content cannot give up: text
    /// that does not wrap keeps its line, boxes that do not shrink keep
    /// their size, and wrapping text gives up all but its longest word (CSS's
    /// min-content). Without it an item
    /// shrinks past such content, which then spills over its neighbors.
    pub row_items_keep_content: bool,
    /// The same along a column (`None`: items keep their content height, so
    /// text never overlaps).
    pub column_items: Shrink,
    /// A child stretched across a parent that is sized by its content counts
    /// its content toward the parent and then takes the parent's size, as
    /// CSS stretch does in a shrink-to-fit box. Off, it is plain `Fill`: it
    /// takes the parent's size, and the parent sizes by its other children.
    pub stretch_in_fitted_parent: bool,
    /// `min_w_content` also floors everything inside the element that has no
    /// width or minimum of its own, so its words stay whole too.
    pub min_content_inherits: bool,
    /// A scroll container sized by its content shrinks to the space it is
    /// given on the axes it scrolls, so its content scrolls instead of
    /// growing it (CSS needs `min-h-0` for this).
    pub scroll_containers_shrink: bool,
    /// Which way rows and text run (`Dir`). `Auto` here acts as
    /// `.dir(Dir::Auto)` does: where the rules enter (a window's
    /// `env::set(env::Layout, ..)`, a scope's `env::provide(env::Layout, ..)`,
    /// a `LayoutEdit` made from them) it becomes the direction around it
    /// (left to right for a window) with [`dir_auto`](Self::dir_auto) set,
    /// so laid-out rules hold `Ltr` or `Rtl`.
    pub dir: Dir,
    /// Text paragraphs choose their own direction by their first strong
    /// character, `dir` standing for those with none ([`Dir::Auto`]).
    /// Set by `Dir::Auto`, cleared by an explicit `Ltr` or `Rtl`.
    pub dir_auto: bool,
}

pub(crate) use crate::inherit::{Inherit, Lookup, Terminal};

/// Changes to layout rules, and to how an element inherits them: each field
/// set replaces that rule or setting, the rest pass through. An edit is
/// data, so a parent can say what its children receive
/// (`with_child_layout_edits`); a full `LayoutDefaults` is the edit that sets
/// every rule.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct LayoutEdit {
    /// Replaces `LayoutDefaults::row_items`.
    pub row_items: Option<Shrink>,
    /// Replaces `LayoutDefaults::row_items_keep_content`.
    pub row_items_keep_content: Option<bool>,
    /// Replaces `LayoutDefaults::column_items`.
    pub column_items: Option<Shrink>,
    /// Replaces `LayoutDefaults::stretch_in_fitted_parent`.
    pub stretch_in_fitted_parent: Option<bool>,
    /// Replaces `LayoutDefaults::min_content_inherits`.
    pub min_content_inherits: Option<bool>,
    /// Replaces `LayoutDefaults::scroll_containers_shrink`.
    pub scroll_containers_shrink: Option<bool>,
    /// Replaces `LayoutDefaults::dir` (`Dir::Auto` leaves it, and sets
    /// `dir_auto`).
    pub dir: Option<Dir>,
    /// Replaces `LayoutDefaults::dir_auto`.
    pub dir_auto: Option<bool>,
    /// How the element inherits (and, passing down, its descendants).
    pub inherit: Option<Inherit<LayoutDefaults>>,
    /// Whether the element offers its rules to `Lookup::Parent` and
    /// `Lookup::Offering` (on by default; never passed down).
    pub offers: Option<bool>,
}

impl LayoutEdit {
    /// No change.
    pub const fn new() -> Self {
        Self {
            row_items: None, row_items_keep_content: None, column_items: None, stretch_in_fitted_parent: None, min_content_inherits: None,
            scroll_containers_shrink: None, dir: None, dir_auto: None, inherit: None, offers: None,
        }
    }
    /// How row items shrink.
    pub const fn row_items(mut self, shrink: Shrink) -> Self { self.row_items = Some(shrink); self }
    /// Whether shrinking row items stop at what their content cannot give up.
    pub const fn row_items_keep_content(mut self, on: bool) -> Self { self.row_items_keep_content = Some(on); self }
    /// How column items shrink.
    pub const fn column_items(mut self, shrink: Shrink) -> Self { self.column_items = Some(shrink); self }
    /// Whether stretched children of content-sized parents take their size.
    pub const fn stretch_in_fitted_parent(mut self, on: bool) -> Self { self.stretch_in_fitted_parent = Some(on); self }
    /// Whether `min_w_content` floors the subtree.
    pub const fn min_content_inherits(mut self, on: bool) -> Self { self.min_content_inherits = Some(on); self }
    /// Whether scroll containers shrink on the axes they scroll.
    pub const fn scroll_containers_shrink(mut self, on: bool) -> Self { self.scroll_containers_shrink = Some(on); self }
    /// Which way rows and text run: `Ltr` or `Rtl` sets the direction (and
    /// turns `Auto` off); `Auto` keeps the inherited direction and lets
    /// each paragraph of text choose its own.
    pub const fn dir(mut self, dir: Dir) -> Self {
        match dir {
            Dir::Auto => self.dir_auto = Some(true),
            dir => { self.dir = Some(dir); self.dir_auto = Some(false); }
        }
        self
    }
    /// How the element gets its starting rules.
    pub const fn inherit(mut self, inherit: Inherit<LayoutDefaults>) -> Self { self.inherit = Some(inherit); self }
    /// Whether the element offers its rules to descendants that look them up.
    pub const fn offers(mut self, on: bool) -> Self { self.offers = Some(on); self }

    /// `rules` with this edit's rule changes.
    pub fn apply(self, rules: LayoutDefaults) -> LayoutDefaults {
        LayoutDefaults {
            row_items: self.row_items.unwrap_or(rules.row_items),
            row_items_keep_content: self.row_items_keep_content.unwrap_or(rules.row_items_keep_content),
            column_items: self.column_items.unwrap_or(rules.column_items),
            stretch_in_fitted_parent: self.stretch_in_fitted_parent.unwrap_or(rules.stretch_in_fitted_parent),
            min_content_inherits: self.min_content_inherits.unwrap_or(rules.min_content_inherits),
            scroll_containers_shrink: self.scroll_containers_shrink.unwrap_or(rules.scroll_containers_shrink),
            dir: match self.dir { Some(Dir::Auto) | None => rules.dir, Some(dir) => dir },
            dir_auto: self.dir_auto.or(match self.dir { Some(Dir::Auto) => Some(true), _ => None }).unwrap_or(rules.dir_auto),
        }
    }

    /// This edit, then `later`'s changes over it.
    pub fn then(self, later: LayoutEdit) -> LayoutEdit {
        LayoutEdit {
            row_items: later.row_items.or(self.row_items),
            row_items_keep_content: later.row_items_keep_content.or(self.row_items_keep_content),
            column_items: later.column_items.or(self.column_items),
            stretch_in_fitted_parent: later.stretch_in_fitted_parent.or(self.stretch_in_fitted_parent),
            min_content_inherits: later.min_content_inherits.or(self.min_content_inherits),
            scroll_containers_shrink: later.scroll_containers_shrink.or(self.scroll_containers_shrink),
            dir: later.dir.or(self.dir),
            dir_auto: later.dir_auto.or(self.dir_auto),
            inherit: later.inherit.or(self.inherit),
            offers: later.offers.or(self.offers),
        }
    }
}

/// Every rule set (inheritance and offering unchanged).
impl From<LayoutDefaults> for LayoutEdit {
    fn from(rules: LayoutDefaults) -> Self {
        LayoutEdit {
            row_items: Some(rules.row_items),
            row_items_keep_content: Some(rules.row_items_keep_content),
            column_items: Some(rules.column_items),
            stretch_in_fitted_parent: Some(rules.stretch_in_fitted_parent),
            min_content_inherits: Some(rules.min_content_inherits),
            scroll_containers_shrink: Some(rules.scroll_containers_shrink),
            // `Auto` keeps the direction the edit is applied over.
            dir: Some(rules.dir),
            dir_auto: Some(rules.dir_auto || rules.dir == Dir::Auto),
            inherit: None,
            offers: None,
        }
    }
}

/// How the mode of inheritance is set.
impl From<Inherit<LayoutDefaults>> for LayoutEdit {
    fn from(inherit: Inherit<LayoutDefaults>) -> Self { LayoutEdit::new().inherit(inherit) }
}

/// How items shrink when their line overflows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shrink {
    /// They keep their size and the line overflows.
    None,
    /// By equal shares.
    Equal,
    /// In proportion to their size.
    Proportional,
}

impl LayoutDefaults {
    /// craft's defaults.
    pub const CRAFT: LayoutDefaults = LayoutDefaults {
        row_items: Shrink::Proportional,
        row_items_keep_content: true,
        column_items: Shrink::None,
        stretch_in_fitted_parent: true,
        min_content_inherits: true,
        scroll_containers_shrink: true,
        dir: Dir::Ltr,
        dir_auto: false,
    };

    /// No implicit rule: items keep their size, stretched children are plain
    /// `Fill`, no min-content inheritance, scroll containers do not shrink
    /// (the engine's plain semantics; `Terminal::Value(LayoutDefaults::NONE)`).
    pub const NONE: LayoutDefaults = LayoutDefaults {
        row_items: Shrink::None,
        row_items_keep_content: false,
        column_items: Shrink::None,
        stretch_in_fitted_parent: false,
        min_content_inherits: false,
        scroll_containers_shrink: false,
        dir: Dir::Ltr,
        dir_auto: false,
    };
}

impl LayoutDefaults {
    /// These rules with `dir: Auto` made what it means: the direction
    /// `outer` around them (left to right if that is `Auto` too) and
    /// `dir_auto` set. Other rules are returned as they are.
    pub(crate) fn resolve_auto(mut self, outer: Dir) -> Self {
        if self.dir == Dir::Auto {
            self.dir = if outer == Dir::Auto { Dir::Ltr } else { outer };
            self.dir_auto = true;
        }
        self
    }
}

impl Default for LayoutDefaults {
    fn default() -> Self { Self::CRAFT }
}

/// The layout rules a layout scope (`env::provide(env::Layout, ..)`) provides, with the scope's
/// identity: where an element's scope differs from its parent's, it enters
/// the scope.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ScopeRules {
    pub(crate) id: u32,
    pub(crate) rules: LayoutDefaults,
}

/// The layout rules of the nearest enclosing layout scope, else the window's.
pub fn layout_defaults() -> LayoutDefaults {
    crate::strings::note_locale_read();
    scoped_layout().map(|scope| scope.rules).unwrap_or_else(|| crate::graph::with(|graph| graph.layout_defaults).unwrap_or_default())
}

/// Replace the window's layout rules (`Terminal::Root`): every element is
/// laid out again.
pub(crate) fn set_layout_defaults(defaults: LayoutDefaults) {
    let defaults = defaults.resolve_auto(Dir::Ltr);
    crate::graph::with(|graph| graph.set_layout_defaults(defaults));
    crate::rx::env::changed(crate::rx::env::Env::Settings);
}

/// What a layout scope (`env::provide(env::Layout, ..)`) provides in the view scope.
pub(crate) struct ScopedLayout(pub(crate) ScopeRules);

// A template, a theme reader or a conditional style can replay a scope
// captured before a language switch. Keep its direction by identity for
// as long as the provider (including its captured contexts) lives.
crate::local::window_local! {
    static SCOPE_DIRECTIONS: core::cell::RefCell<hashbrown::HashMap<u32, Dir>> =
        core::cell::RefCell::new(hashbrown::HashMap::new());
}

impl Drop for ScopedLayout {
    fn drop(&mut self) {
        let _ = SCOPE_DIRECTIONS.try_with(|dirs| dirs.borrow_mut().remove(&self.0.id));
    }
}

impl ScopeRules {
    pub(crate) fn current(mut self) -> Self {
        if let Some(dir) = SCOPE_DIRECTIONS.with(|dirs| dirs.borrow().get(&self.id).copied()) {
            self.rules = LayoutEdit::new().dir(dir).apply(self.rules);
        }
        self
    }
}

/// Change one provider's direction in place. Element and child edits
/// still take precedence over the scope, including explicit LTR islands.
pub(crate) fn set_scope_direction(id: u32, dir: Dir) {
    // A provider normally starts with the right direction already. Its
    // first effect needn't invalidate the window while mounting.
    if scoped_layout().is_some_and(|scope| scope.id == id && scope.rules == LayoutEdit::new().dir(dir).apply(scope.rules)) {
        return;
    }
    if SCOPE_DIRECTIONS.with(|dirs| dirs.borrow_mut().insert(id, dir)) == Some(dir) {
        return;
    }
    crate::graph::with(|graph| graph.refresh_scope_direction(id));
    crate::rx::env::changed(crate::rx::env::Env::Settings);
}

/// The nearest enclosing layout scope's rules, if any.
pub(crate) fn scoped_layout() -> Option<ScopeRules> {
    crate::rx::with_context::<ScopedLayout, _>(|scoped| scoped.0.current())
}

/// A fresh scope identity.
pub(crate) fn new_scope(rules: LayoutDefaults) -> ScopeRules {
    use core::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(1);
    ScopeRules { id: NEXT.fetch_add(1, Ordering::Relaxed), rules }
}


pub(crate) struct ParamsContext {
    pub kind: NodeKind,
    pub viewport: Xy<f32>,
    /// Hidden by a boundary, such as a `loading` boundary showing its fallback.
    pub hidden: bool,
    pub no_wrap: bool,
    /// Whether the parent's size on each axis comes from its content. A
    /// stretched child of such a parent keeps its content size as a minimum,
    /// so the parent takes the widest child's size and every child stretches
    /// to it, as CSS stretch does in a shrink-to-fit box.
    pub parent_fit: [bool; 2],
    /// The parent's min-content floor (its minimum width is `MinContent`):
    /// an element under it without a width or minimum of its own takes the
    /// same floor, down to the text.
    pub parent_floor: ContentFloor,
    /// The rules in effect (`LayoutDefaults`).
    pub defaults: LayoutDefaults,
    /// Whether it scrolls on each axis (`scroll_containers_shrink`).
    pub scroll: [bool; 2],
}

/// How far an element's content gives way when it is floored at its
/// min-content (`Size::MinContent`), which its text reports.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum ContentFloor {
    /// No floor.
    #[default]
    None,
    /// Words stay whole: wrapping text gives up all but its longest word
    /// (CSS's min-content).
    Words,
}

/// The floor of an element laid out with `params` (from `layout_params`),
/// for its text and its children's `parent_floor`.
pub(crate) fn content_floor(params: &LayoutParams) -> ContentFloor {
    if params.rules.min.x != Some(Size::MinContent) {
        ContentFloor::None
    } else {
        ContentFloor::Words
    }
}

/// Whether `params` sizes its node from content on `axis`.
pub(crate) fn content_sized(params: &LayoutParams, axis: Axis) -> bool {
    params.rules.size[axis] == Size::FitContent || (params.rules.size[axis] == Size::Fill && params.rules.min[axis] == Some(Size::FitContent))
}

fn size_of(length: Length, viewport: f32) -> Option<Size> {
    match length {
        Length::Auto => None,
        Length::Px(value) | Length::MainPx(value) => Some(Size::Pixels(crate::math::lu(value))),
        Length::Frac(fraction) => Some(Size::Frac(crate::math::factor(fraction))),
        Length::Screen => Some(Size::Pixels(crate::math::lu(viewport))),
        Length::Fit => Some(Size::FitContent),
        Length::Fill => Some(Size::Fill),
        Length::MinContent => Some(Size::MinContent),
    }
}

fn margin_of(value: MarginValue) -> Margin {
    match value {
        MarginValue::Px(value) => Margin::px(crate::math::lu(value)).unwrap_or(Margin::ZERO),
        // An `auto` margin centers or pushes across a sequence (by the item's
        // alignment, set where it is placed); as a length it is zero.
        MarginValue::Auto => Margin::ZERO,
    }
}

/// The craft layout parameters for an element with `style` under a parent
/// with `parent` (`None` under the window): the base translation of the
/// style, then the rules `context.defaults` turns on, in their documented
/// order (`RULES`), then where the element sits.
pub(crate) fn layout_params(style: &Style, parent: Option<&Style>, context: &ParamsContext) -> LayoutParams {
    let Some(mut term) = translate(style, parent, context) else {
        return leaf_params(style, context);
    };
    for rule in RULES.iter().filter(|rule| rule.phase == Phase::Sizing) {
        (rule.apply)(&mut term, style, context);
    }
    proportion(&mut term.params, style);
    for rule in RULES.iter().filter(|rule| rule.phase == Phase::Final) {
        (rule.apply)(&mut term, style, context);
    }
    place(&mut term, style, parent);
    layout_frame(&mut term.params, style, parent);
    term.params
}

/// How an element's layout transform lowers (`GEOMETRY.md` §2.2–2.3): a
/// quarter or three-quarter turn swaps its axes exactly (`turned`); any
/// other map that keeps axes and lengths (a half turn, a mirror) changes
/// only how it is drawn; any other map is a layout transform, its footprint
/// holding its rounded corners.
fn layout_frame(params: &mut LayoutParams, style: &Style, parent: Option<&Style>) {
    // Its shape as layout reads it: its rounded (or superellipse) corners.
    // `rounded_full` (every radius 9999 px, as Tailwind's) is a capsule:
    // half its shorter side, whichever that is.
    let outline = if !style.radius.iter().any(|&r| r > 0.0) { craft_flat::declare::Outline::Rect }
        else if style.corners == 2.0 && style.radius.iter().all(|&r| r >= 9999.0) { craft_flat::declare::Outline::Capsule }
        else if style.corners == 2.0 { craft_flat::declare::Outline::Rounded((style.radius).map(crate::math::len)) }
        else { craft_flat::declare::Outline::Superellipse((style.radius).map(crate::math::len), crate::math::factor(style.corners).units()) };
    params.layout.contour_spacing = style.contour_spacing;
    if style.containment != craft_flat::declare::Containment::Box {
        params.layout.containment = style.containment;
        params.node.outline = outline;
        // A capsule sized by its content is never narrower than it is tall:
        // a round avatar of initials is a circle, a long label a pill
        // (`GEOMETRY.md` §4), each axis still holding its content. Its
        // height is its floor in place of its min-content: a capsule's
        // label is no wider than it, shrunk or not. Only where its height is
        // its own (not stretched to its row's), which its width then reads.
        if outline == craft_flat::declare::Outline::Capsule && style.containment.avoids_corners()
            && params.rules.size.x == Size::FitContent && matches!(params.rules.min.x, None | Some(Size::MinContent)) && style.aspect.is_none()
            && params.rules.size.y == Size::FitContent && params.rules.min.y.is_none()
        {
            params.rules.min.x = Some(Size::AspectRatio(craft_flat::declare::Factor::ONE));
        }
    }
    // Its contour-spaced siblings read its shape.
    if parent.is_some_and(|parent| parent.contour_spacing) {
        params.node.outline = outline;
    }
    let Some(linear) = style.layout_linear else { return };
    match axis_map(linear) {
        Some(swaps) => params.node.turned = swaps,
        None => {
            params.node.transform = Some(craft_flat::declare::LayoutTransform { linear, fit: style.layout_fit });
            params.node.outline = outline;
        }
    }
}

/// Whether `linear` maps axes to axes keeping lengths (entries 0 and ±1):
/// `Some(true)` when it swaps them, `Some(false)` when it keeps them.
pub(crate) fn axis_map(linear: craft_flat::declare::Linear) -> Option<bool> {
    let unit = |v: craft_flat::Len| v == craft_flat::PX || v == -craft_flat::PX;
    let (a, b, c, d) = (linear.a, linear.b, linear.c, linear.d);
    if unit(a) && unit(d) && b == 0 && c == 0 { Some(false) }
    else if unit(b) && unit(c) && a == 0 && d == 0 { Some(true) }
    else { None }
}

/// The parameters of an anchor or of the body, which no rule changes (the
/// body's frame still mirrors).
fn leaf_params(style: &Style, context: &ParamsContext) -> LayoutParams {
    let mut params = LayoutParams::DEFAULT;
    if context.kind == NodeKind::Anchor {
        params.node.disabled = true;
        params.rules.size = Xy::new(Size::Pixels(craft_flat::declare::Lu::ZERO), Size::Pixels(craft_flat::declare::Lu::ZERO));
        return params;
    }
    params.node.disabled = context.hidden || style.display == Display::Hidden;
    arrangement(&mut params, style);
    params.rules.padding = padding_of(style);
    params.rules.size = Xy::new(Size::Fill, Size::Fill);
    params.item.position = Xy::new(Pos::Start, Pos::Start);
    params.item.anchor = Xy::new(Anchor::Start, Anchor::Start);
    mirror(&mut params, context);
    params
}

/// An element's parameters as the base translation leaves them, and what it
/// knows about each axis, for the rules.
struct Term<'s> {
    params: LayoutParams,
    parent: Option<&'s Style>,
    /// Out of its parent's flow.
    absolute: bool,
    /// `mx-auto` (centered across a column).
    auto_x: bool,
    axes: [AxisFacts; 2],
}

#[derive(Clone, Copy)]
struct AxisFacts {
    /// Along its parent's sequence.
    main: bool,
    /// Its width or height, as a size.
    declared: Option<Size>,
    /// Its basis along the sequence, or its width or height.
    explicit: Option<Size>,
    /// Whether it shrinks with its line when the line overflows (the
    /// `row_items` and `column_items` rules, or its own `flex_shrink`).
    shrinks: bool,
    /// Whether the shrink rule capped it at its share.
    shrank: bool,
}

fn axis_index(axis: Axis) -> usize {
    if axis == Axis::X { 0 } else { 1 }
}

/// How an element arranges its children (`docs/history/LAYOUT.md` §2.1): a grid, a
/// sequence along its direction (wrapping or not) or an overlay.
fn arrangement(params: &mut LayoutParams, style: &Style) {
    let gap = Xy::new(style.gap[0], style.gap[1]);
    let arrange = match style.justify_now() {
        Justify::Start => Arrange::Start,
        Justify::End => Arrange::End,
        Justify::Center => Arrange::Center,
        Justify::Between => Arrange::SpaceBetween,
        Justify::Around => Arrange::SpaceAround,
        Justify::Evenly => Arrange::SpaceEvenly,
    };
    if style.lanes && style.display == Display::Grid && matches!(style.grid_columns, Some(MainAxisCellSize::Subgrid)) {
        crate::log::warn("grid_lanes needs its own columns (a count or a GridTemplate): a subgrid lays out rows".into());
    }
    if style.display == Display::Grid {
        params.layout.grid_rows = style.grid_rows;
        params.layout.subgrid_rows = style.subgrid_rows;
    }
    params.layout.arrangement = match (style.display, style.main_axis()) {
        (Display::Grid, _) => ChildrenLayout::Grid {
            columns: style.grid_columns.or(style.grid_areas.as_ref().map(|areas| MainAxisCellSize::Count(areas.columns() as u32))).unwrap_or(MainAxisCellSize::Count(1)),
            spacing_x: crate::math::lu(gap.x),
            spacing_y: crate::math::lu(gap.y),
            main_axis: Axis::X,
            backfill: false,
            lanes: style.lanes,
        },
        (Display::Block | Display::Flex, Some(axis)) if style.wrap => {
            let lines = craft_flat::declare::Lines {
                balance: style.wrap_lines.balance, last_line: style.wrap_lines.last_line,
                ..craft_flat::declare::Lines::new(crate::math::lu(gap[axis.other()]))
            };
            ChildrenLayout::Sequence { axis, arrange, spacing: crate::math::lu(gap[axis]), lines: Some(lines) }
        }
        (_, Some(axis)) => ChildrenLayout::Sequence { axis, arrange, spacing: crate::math::lu(gap[axis]), lines: None },
        (_, None) => ChildrenLayout::Free,
    };
    if style.reverse
        && let Some(axis) = style.main_axis()
    {
        params.layout.origin_flipped[axis] = true;
    }
}

/// Padding and border, left and right then top and bottom.
fn padding_of(style: &Style) -> Xy<[craft_flat::declare::Lu; 2]> {
    let [top, right, bottom, left] = style.padding;
    let [border_top, border_right, border_bottom, border_left] = style.border;
    let lu = crate::math::lu;
    Xy::new([lu(left + border_left), lu(right + border_right)], [lu(top + border_top), lu(bottom + border_bottom)])
}

/// The base translation: the element's arrangement, sizes, bounds, padding,
/// margins and item, before any rule. `None` for an anchor or the body.
fn translate<'s>(style: &Style, parent: Option<&'s Style>, context: &ParamsContext) -> Option<Term<'s>> {
    if matches!(context.kind, NodeKind::Anchor | NodeKind::Body) {
        return None;
    }
    let mut params = LayoutParams::DEFAULT;
    params.node.disabled = context.hidden || style.display == Display::Hidden;
    arrangement(&mut params, style);
    params.rules.padding = padding_of(style);
    // Out of the flow: placed by its parent with `.overlay`, or a child of
    // an overlay, where every child is.
    let absolute = style.position == Position::Absolute || parent.is_some_and(|parent| parent.display == Display::Overlay);
    params.item.free_placement = absolute;
    // As in CSS, margins move an absolutely positioned box from its insets.
    params.item.free_margins = absolute;
    params.measure.text = match context.kind {
        NodeKind::Text if context.no_wrap => TextContent::Fixed,
        NodeKind::Text => TextContent::Wrapping,
        _ => TextContent::None,
    };
    if style.grow > 0.0 {
        params.item.fill_weight = crate::math::factor(style.grow);
    }
    let (start, span) = areas::lower(&style.grid_place, style.col_span, parent.and_then(|parent| parent.grid_areas.as_deref()));
    params.item.grid_span = Xy::new(span[0], span[1]);
    params.item.grid_start = Xy::new(start[0], start[1]);
    // Margins apply in flow, and move absolute boxes. `mx-auto` in a column
    // centers instead.
    let [margin_top, margin_right, margin_bottom, margin_left] = style.margin;
    let auto_x = margin_left == MarginValue::Auto && margin_right == MarginValue::Auto;
    params.item.margin = Xy::new(
        if auto_x { [Margin::ZERO; 2] } else { [margin_of(margin_left), margin_of(margin_right)] },
        [margin_of(margin_top), margin_of(margin_bottom)],
    );

    let parent_main = parent.and_then(Style::main_axis);
    let parent_grid = parent.is_some_and(|parent| parent.display == Display::Grid);
    let alignment = style.self_align.unwrap_or_else(|| parent.map_or(Align::Stretch, |parent| parent.items_now()));
    let lengths = Xy::new(style.width, style.height);
    let mut axes = [AxisFacts { main: false, declared: None, explicit: None, shrinks: false, shrank: false }; 2];
    for axis in [Axis::X, Axis::Y] {
        let main = parent_main == Some(axis) && !absolute && !parent_grid;
        // Along the parent's main axis, a basis replaces the width or height.
        let basis = if main { style.basis.and_then(|basis| size_of(basis, context.viewport[axis])) } else { None };
        let declared = size_of(lengths[axis], context.viewport[axis]);
        let explicit = basis.or(declared);
        params.rules.size[axis] = explicit.unwrap_or_else(|| {
            if absolute {
                let (start, end) = if axis == Axis::X { (style.inset[3], style.inset[1]) } else { (style.inset[0], style.inset[2]) };
                return if start.is_some() && end.is_some() { Size::Fill } else { Size::FitContent };
            }
            if parent_grid {
                // In lanes, an item keeps its content height and stacks; an
                // item aligned in its cell keeps its content height there.
                let fitted = parent.is_some_and(|parent| parent.lanes) || alignment != Align::Stretch;
                return if axis == Axis::Y && fitted { Size::FitContent } else { Size::Fill };
            }
            match parent_main {
                // A growing item takes its share of the line; in a parent
                // sized by its content there is no space to share, and it is
                // its content's size, as CSS's flex base size is (a `flex_1`
                // item in a column of no height is as tall as it holds).
                Some(main) if main == axis => {
                    if style.grow > 0.0 && !context.parent_fit[axis_index(axis)] { Size::Fill } else { Size::FitContent }
                }
                Some(_) if alignment == Align::Stretch => Size::Fill,
                Some(_) => Size::FitContent,
                // Directly under the window: a block stretches across it.
                None if axis == Axis::X => Size::Fill,
                None => Size::FitContent,
            }
        });
        let min = if axis == Axis::X { style.min_w } else { style.min_h };
        let max = if axis == Axis::X { style.max_w } else { style.max_h };
        let limit = |length| match length {
            Length::MainPx(_) if !main => None,
            length => size_of(length, context.viewport[axis]),
        };
        params.rules.min[axis] = min.and_then(limit);
        params.rules.max[axis] = max.and_then(limit);
        // The whole of a parent sized by its content (`h_full` in a row of
        // no height). A smaller share is solved for (the parent is the
        // fixed part over what the shares leave, `css_mistakes` m02), but
        // the whole leaves nothing to solve with: it is its content toward
        // the parent's size, then fills the size the parent comes to, as
        // Chrome lays a stretched item's children out again to do.
        if let (Some(Size::Frac(share)), true) = (explicit, context.parent_fit[axis_index(axis)] && !absolute) && share >= craft_flat::declare::Factor::ONE && basis.is_none() && params.rules.min[axis].is_none() {
            params.rules.size[axis] = Size::FitContent;
            params.rules.min[axis] = Some(Size::Frac(share));
        }
        // A growing item with a basis takes at least its basis: its size is
        // the basis, and its minimum its share of the line. Either way it is
        // never wider than its line, as CSS shrinks an item whose basis
        // overflows it (alone on a wrapped line, to the line).
        let capped = main && basis.is_some() && style.grow > 0.0 && params.rules.max[axis].is_none();
        // An own pixel minimum no larger than the basis is no floor while
        // the basis holds: the item grows from its basis as one without.
        let small_min = matches!((basis, params.rules.min[axis]), (Some(Size::Pixels(b)), Some(Size::Pixels(m))) if m <= b);
        if main && basis.is_some() && style.grow > 0.0 && (params.rules.min[axis].is_none() || small_min) {
            params.rules.min[axis] = Some(Size::Fill);
        } else if main && style.grow > 0.0 && let Some(from) = basis && let Some(own) = params.rules.min[axis] {
            // With a minimum of its own the minimum slot is taken, so it
            // grows from nothing (its share, `Fill`) and keeps the larger of
            // its basis and its minimum as its floor, as CSS's
            // `clamp(min, basis + share, max)` does; a content minimum
            // (`min_w_content`) stays the floor.
            params.rules.size[axis] = Size::Fill;
            params.rules.min[axis] = Some(match (from, own) {
                (Size::Pixels(b), Size::Pixels(m)) => Size::Pixels(if b > m { b } else { m }),
                (_, own) => own,
            });
        }
        if capped { params.rules.max[axis] = Some(Size::Frac(craft_flat::declare::Factor::ONE)); }
        // Whether it shrinks with its line: its own `flex_shrink`, or the
        // rule for its parent's axis when it has no size of its own (a
        // content-sized `Length::Fit` shrinks as an auto one does).
        let default_shrink = if axis == Axis::X { context.defaults.row_items } else { context.defaults.column_items };
        let shrinks = match style.shrink {
            Some(shrinks) => shrinks,
            None => (declared.is_none() || lengths[axis] == Length::Fit) && default_shrink != Shrink::None,
        };
        axes[axis_index(axis)] = AxisFacts { main, declared, explicit, shrinks, shrank: false };
    }
    Some(Term { params, parent, absolute, auto_x, axes })
}

/// The auto axis of an element with an aspect ratio follows the other.
fn proportion(params: &mut LayoutParams, style: &Style) {
    if let Some(ratio) = style.aspect {
        if style.height == Length::Auto {
            params.rules.size.y = Size::AspectRatio(crate::math::factor(ratio));
        } else if style.width == Length::Auto {
            params.rules.size.x = Size::AspectRatio(crate::math::factor(ratio));
        }
    }
}

/// Where the element sits: at its insets out of the flow, or across its
/// parent's sequence by its alignment.
fn place(term: &mut Term<'_>, style: &Style, parent: Option<&Style>) {
    let params = &mut term.params;
    params.item.position = Xy::new(Pos::Start, Pos::Start);
    params.item.anchor = Xy::new(Anchor::Start, Anchor::Start);
    let parent_main = parent.and_then(Style::main_axis);
    let alignment = style.self_align.unwrap_or_else(|| parent.map_or(Align::Stretch, |parent| parent.items_now()));
    if term.absolute {
        for axis in [Axis::X, Axis::Y] {
            let (start, end) = if axis == Axis::X { (style.inset[3], style.inset[1]) } else { (style.inset[0], style.inset[2]) };
            let center = style.center_anchor[axis_index(axis)];
            // Both insets in pixels: it stretches between them (its size is
            // the parent's space, `Fill`, less both insets as margins, which
            // also move it to the start inset; the CSS WG lists absolutely
            // positioned boxes not stretching between opposite insets among
            // its mistakes).
            if let (Some(Inset::Px(from)), Some(Inset::Px(to))) = (start, end) {
                let own = style.margin;
                let (own_start, own_end) = if axis == Axis::X { (own[3], own[1]) } else { (own[0], own[2]) };
                let px = |m: MarginValue| if let MarginValue::Px(v) = m { v } else { 0.0 };
                params.item.margin[axis] = [margin_of(MarginValue::Px(from + px(own_start))), margin_of(MarginValue::Px(to + px(own_end)))];
                params.item.position[axis] = Pos::Start;
                params.item.anchor[axis] = Anchor::Start;
                continue;
            }
            let (position, anchor) = match (start, end) {
                (Some(Inset::Px(value)), _) => (Pos::Pixels(crate::math::lu(value)), Anchor::Start),
                (Some(Inset::Frac(fraction)), _) => (Pos::Frac(crate::math::factor(fraction)), Anchor::Start),
                // From the far side, as CSS `right` and `bottom`.
                (None, Some(Inset::Px(value))) => (Pos::PixelsFromEnd(crate::math::lu(value)), Anchor::End),
                (None, Some(Inset::Frac(fraction))) => (Pos::Frac(crate::math::factor(1.0 - fraction)), Anchor::End),
                (None, None) => (Pos::Start, Anchor::Start),
            };
            params.item.position[axis] = position;
            params.item.anchor[axis] = if center { Anchor::Center } else { anchor };
        }
    } else if parent.is_some_and(|parent| parent.display == Display::Grid) {
        // In its cell, vertically (CSS `align-self`).
        params.item.position.y = match alignment {
            Align::Start | Align::Stretch => Pos::Start,
            Align::Center => Pos::Center,
            Align::End => Pos::End,
        };
        params.item.anchor.y = match alignment {
            Align::Start | Align::Stretch => Anchor::Start,
            Align::Center => Anchor::Center,
            Align::End => Anchor::End,
        };
    } else if let Some(main) = parent_main {
        let cross = main.other();
        params.item.position[cross] = match alignment {
            Align::Start | Align::Stretch => Pos::Start,
            Align::Center => Pos::Center,
            Align::End => Pos::End,
        };
        params.item.anchor[cross] = match alignment {
            Align::Start | Align::Stretch => Anchor::Start,
            Align::Center => Anchor::Center,
            Align::End => Anchor::End,
        };
        if term.auto_x && cross == Axis::X {
            params.item.position.x = Pos::Center;
            params.item.anchor.x = Anchor::Center;
        }
    }
}

/// When a rule applies: while sizes are being decided (before the aspect
/// ratio), or on the finished sizes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Sizing,
    Final,
}

/// One of the rules `LayoutDefaults` turns on (`docs/history/LAYOUT.md` §3): a rewrite of
/// the base translation, with a name and its own test. They apply in the
/// order listed.
struct Rule {
    #[allow(dead_code)]
    name: &'static str,
    phase: Phase,
    apply: fn(&mut Term<'_>, &Style, &ParamsContext),
}

const RULES: [Rule; 6] = [
    Rule { name: "row_items, column_items", phase: Phase::Sizing, apply: shrink_items },
    Rule { name: "row_items_keep_content", phase: Phase::Sizing, apply: keep_content },
    Rule { name: "stretch_in_fitted_parent", phase: Phase::Sizing, apply: stretch_in_fitted_parent },
    Rule { name: "min_content_inherits", phase: Phase::Sizing, apply: min_content_inherits },
    Rule { name: "scroll_containers_shrink", phase: Phase::Final, apply: scroll_containers_shrink },
    Rule { name: "dir", phase: Phase::Final, apply: |term, _, context| mirror(&mut term.params, context) },
];

/// `row_items`, `column_items`: an item without a size of its own shrinks to
/// fit its line, down to nothing (CSS `flex-shrink: 1` without the
/// `min-width: auto` floor people work around with `min-w-0`): its content
/// size, capped by its share. Text then wraps instead of overflowing.
/// Shrinking items share the line in proportion to their size, as CSS's
/// `flex-shrink: 1` does (`Shrink::Equal`: equally). A wrapping parent's
/// items wrap instead.
fn shrink_items(term: &mut Term<'_>, style: &Style, context: &ParamsContext) {
    let wraps = term.parent.is_some_and(|parent| parent.wrap);
    for axis in [Axis::X, Axis::Y] {
        let facts = &mut term.axes[axis_index(axis)];
        let params = &mut term.params;
        // A wrapping parent's item wraps to a line of its own instead, and
        // shrinks only when it is wider than a whole line: to the line.
        if facts.main && facts.shrinks && style.grow == 0.0 && params.rules.max[axis].is_none() && wraps {
            params.rules.max[axis] = Some(Size::Fill);
            continue;
        }
        if facts.main && facts.shrinks && style.grow == 0.0 && params.rules.max[axis].is_none() && !wraps {
            params.rules.max[axis] = Some(Size::Fill);
            facts.shrank = true;
            let default_shrink = if axis == Axis::X { context.defaults.row_items } else { context.defaults.column_items };
            // An explicit `flex_shrink()` shrinks in proportion, as CSS's does.
            if default_shrink != Shrink::Equal || style.shrink.is_some() {
                params.rules.rule[axis].fill_unit = craft_flat::declare::FillUnit::Content;
            }
        }
    }
}

/// `row_items_keep_content`: a row item that shrinks stops at what its
/// content cannot give up (its min-content), so nothing it holds spills
/// over its neighbors. So does one that grows (`flex_1`): its share of the
/// line is at least its content, as CSS's `min-width: auto` keeps a
/// `flex: 1` item, else equal shares from a zero basis can be narrower than
/// what an item holds and it overlaps the next.
fn keep_content(term: &mut Term<'_>, style: &Style, context: &ParamsContext) {
    let facts = term.axes[0];
    let grows = facts.main && style.grow > 0.0 && !term.absolute;
    // A scroll container's content scrolls instead: its automatic minimum
    // is 0, as CSS's is (css-flexbox §4.5).
    if context.scroll[0] { return; }
    if context.defaults.row_items_keep_content && (facts.shrank || grows) && term.params.rules.min.x.is_none() {
        term.params.rules.min.x = Some(Size::MinContent);
    }
}

/// `stretch_in_fitted_parent`: a stretched child of a content-sized parent
/// counts its content toward the parent's size and then takes exactly the
/// parent's inner size (content, held between Fill and Fill), as CSS
/// stretch does in a shrink-to-fit box. Its content is no floor, so a parent
/// that shrinks takes it along and its text wraps. A pixel maximum of its
/// own (`max_h`) stays its maximum: it counts its content up to that toward
/// the parent, then takes the parent's size, so a row of such items is as
/// tall as the tallest, capped, and none collapses for a parent that does
/// not count a stretched child.
fn stretch_in_fitted_parent(term: &mut Term<'_>, style: &Style, context: &ParamsContext) {
    if !context.defaults.stretch_in_fitted_parent {
        return;
    }
    for axis in [Axis::X, Axis::Y] {
        let facts = term.axes[axis_index(axis)];
        let params = &mut term.params;
        // Growing is along the parent's main axis only: across it, a
        // growing item stretches like any other.
        let grows_here = facts.main && style.grow > 0.0;
        let stretched = facts.explicit.is_none() && params.rules.size[axis] == Size::Fill && !grows_here && !term.absolute;
        let floored = axis == Axis::X && context.parent_floor != ContentFloor::None;
        let capped = matches!(params.rules.max[axis], Some(Size::Pixels(_))) && !floored;
        // An explicit minimum of its own (`min_w_4`) is a floor under its
        // content, not a replacement for it (CSS: the contribution is the
        // content clamped by min and max): it counts its content toward the
        // parent, its minimum at least, and still takes the parent's size.
        let own_min = matches!(params.rules.min[axis], Some(Size::Pixels(_)));
        if stretched && context.parent_fit[axis_index(axis)] && own_min && params.rules.max[axis].is_none() {
            params.rules.size[axis] = Size::FitContent;
            params.rules.max[axis] = Some(Size::Fill);
            params.rules.rule[axis].base = craft_flat::declare::SizeBase::Maximum;
            continue;
        }
        if stretched && context.parent_fit[axis_index(axis)] && params.rules.min[axis].is_none() && (params.rules.max[axis].is_none() || capped) {
            params.rules.size[axis] = Size::FitContent;
            if !capped { params.rules.max[axis] = Some(Size::Fill); }
            if floored {
                // Under an element that keeps its words whole, the parent's
                // space is its size (`SizeBase::Maximum`), which leaves the
                // minimum for its min-content to reach the parent's.
                params.rules.min[axis] = Some(Size::MinContent);
                params.rules.rule[axis].base = craft_flat::declare::SizeBase::Maximum;
            } else {
                params.rules.min[axis] = Some(Size::Fill);
            }
        }
    }
}

/// `min_content_inherits`: under a floored element, so is an element
/// without a width or minimum of its own, unless it is a row item that does
/// not shrink: that one keeps its content's size, and counts it toward the
/// parent's min-content.
fn min_content_inherits(term: &mut Term<'_>, _: &Style, context: &ParamsContext) {
    let facts = term.axes[0];
    if context.parent_floor != ContentFloor::None && context.defaults.min_content_inherits && facts.declared.is_none() && term.params.rules.min.x.is_none() && !term.absolute
        && !(facts.main && !facts.shrinks)
    {
        term.params.rules.min.x = Some(Size::MinContent);
    }
}

/// `scroll_containers_shrink`: a scroll container sized by its content on an
/// axis it scrolls shrinks to the space it is given there, so its content
/// scrolls instead of growing it (no `min-h-0` needed, as CSS needs for a
/// scrolling flex item).
fn scroll_containers_shrink(term: &mut Term<'_>, _: &Style, context: &ParamsContext) {
    if !context.defaults.scroll_containers_shrink {
        return;
    }
    let params = &mut term.params;
    for (axis, scrolls) in [(Axis::X, context.scroll[0]), (Axis::Y, context.scroll[1])] {
        if scrolls && params.rules.size[axis] == Size::FitContent && params.rules.max[axis].is_none() && !params.item.free_placement {
            params.rules.max[axis] = Some(Size::Fill);
        }
    }
}

/// `dir`: right to left (`Mirror`), children start from the right (a
/// reversed row then runs left to right, as CSS's `row-reverse` does), and
/// the two sides of the padding, border and margins trade places, so every
/// box mirrors in its parent. Paint mirrors with it (`frame::sided`).
fn mirror(params: &mut LayoutParams, context: &ParamsContext) {
    if context.defaults.dir != Dir::Rtl {
        return;
    }
    params.layout.origin_flipped.x = !params.layout.origin_flipped.x;
    params.rules.padding.x.swap(0, 1);
    params.item.margin.x.swap(0, 1);
}

