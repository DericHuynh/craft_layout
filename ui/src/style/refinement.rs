//! Style refinements: what the GPUI-style builder methods record.
//!
//! A [`StyleRefinement`] is the list of style operations an element's
//! builder calls made, in order. An element's style is the default style
//! refined by its base refinement, then its reactive refinements, then the
//! refinements of the interaction states it is in (focus, group hover,
//! hover, group active, active), as GPUI applies them.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::*;
use crate::theme::Theme;
use alloc::vec;
use alloc::vec::Vec;
use crate::open_enum;

/// A color: a fixed value or a theme token resolved against the current
/// theme, so a theme switch restyles every element that uses it.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Color {
    /// A fixed color.
    Fixed(Rgba),
    /// A theme token, at an alpha.
    Token(crate::theme::ColorToken, f32),
    /// A color computed from others when the theme resolves it: a mix
    /// ([`Color::mix`]) or a contrast ([`contrast_color`](super::contrast_color)).
    /// Interned, so a `Color` stays small.
    Derived(super::color::DerivedColor),
}

/// A text's font families: a theme's role, or a stack of its own.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FontChoice {
    /// A theme's font role.
    Token(crate::theme::FontToken),
    /// A [`font_stack`](crate::text::font_stack) key.
    Stack(u16),
}

/// A color that mixes and contrasts are made of: fixed or a token.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BaseColor {
    /// A fixed color.
    Fixed(Rgba),
    /// A theme token, at an alpha.
    Token(crate::theme::ColorToken, f32),
}

impl BaseColor {
    pub(crate) fn resolve(self, theme: &Theme) -> Rgba {
        match self {
            BaseColor::Fixed(color) => color,
            BaseColor::Token(token, alpha) => theme.color(token).with_alpha(alpha),
        }
    }
}

impl Color {
    /// The color with its alpha multiplied by `opacity`, as GPUI's
    /// `Hsla::opacity`.
    pub fn opacity(self, opacity: f32) -> Color {
        match self {
            Color::Fixed(color) => Color::Fixed(color.with_alpha(opacity)),
            Color::Token(id, alpha) => Color::Token(id, alpha * opacity),
            Color::Derived(_) => {
                // A derived color has no alpha of its own: fade the result
                // by mixing toward transparent.
                super::color::derive(super::color::Derived::Mix(self.base(), BaseColor::Fixed(Rgba::TRANSPARENT), 1.0 - opacity.clamp(0.0, 1.0)))
            }
        }
    }

    /// `self` mixed with `other` in OKLab, as CSS's `color-mix(in oklab, …)`:
    /// `amount` 0 is `self`, 1 is `other`. Tokens stay tokens, so the mix
    /// follows a theme switch. A mix of a mix keeps the inner mix's first
    /// color (mixes do not nest).
    pub fn mix(self, other: impl Into<Color>, amount: f32) -> Color {
        super::color::derive(super::color::Derived::Mix(self.base(), other.into().base(), amount))
    }

    /// The fixed or token color this one is made from: itself, or a mix's
    /// first color, or a contrast's background.
    pub fn base(self) -> BaseColor {
        match self {
            Color::Fixed(color) => BaseColor::Fixed(color),
            Color::Token(token, alpha) => BaseColor::Token(token, alpha),
            Color::Derived(key) => key.get().base(),
        }
    }

    /// The concrete color under `theme`.
    pub fn resolve(self, theme: &Theme) -> Rgba {
        match self {
            Color::Fixed(color) => color,
            Color::Token(token, alpha) => theme.color(token).with_alpha(alpha),
            Color::Derived(key) => key.get().resolve(theme),
        }
    }

    fn is_token(&self) -> bool {
        match self {
            Color::Fixed(_) => false,
            Color::Token(..) => true,
            Color::Derived(key) => key.get().is_token(),
        }
    }
}

/// A theme token, resolved when the style is applied (so it follows theme
/// changes and subtree themes): `.bg(ColorToken::Secondary)`.
impl From<crate::theme::ColorToken> for Color {
    fn from(token: crate::theme::ColorToken) -> Self {
        Color::Token(token, 1.0)
    }
}

impl From<Rgba> for Color {
    fn from(color: Rgba) -> Self {
        Color::Fixed(color)
    }
}

/// A fill: a color or a linear gradient.
#[open_enum]
#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    /// A solid color.
    Color(Color),
    /// The angle in degrees (CSS convention: 90 is left to right) and the
    /// color stops.
    Linear(f32, Vec<(f32, Color)>),
    /// A circular gradient from a center (fractions of the box) to the
    /// farthest corner.
    Radial([f32; 2], Vec<(f32, Color)>),
    /// A sweep around a center, from an angle in degrees clockwise from the
    /// top.
    Conic(f32, [f32; 2], Box<[(f32, Color)]>),
}

impl<C: Into<Color>> From<C> for Fill {
    fn from(color: C) -> Self {
        Fill::Color(color.into())
    }
}

/// A linear gradient from `from` to `to`, as GPUI's `linear_gradient`.
pub fn linear_gradient(angle: f32, from: impl Into<Color>, to: impl Into<Color>) -> Fill {
    Fill::Linear(angle, vec![(0.0, from.into()), (1.0, to.into())])
}

/// A circular gradient from the box's center outward, as
/// `radial-gradient(from, to)`.
pub fn radial_gradient(from: impl Into<Color>, to: impl Into<Color>) -> Fill {
    Fill::Radial([0.5, 0.5], vec![(0.0, from.into()), (1.0, to.into())])
}

/// A sweep around the box's center from the top, as `conic-gradient(stops)`;
/// `stops` are (position from 0 to 1, color).
pub fn conic_gradient(stops: impl IntoIterator<Item = (f32, Color)>) -> Fill {
    Fill::Conic(0.0, [0.5, 0.5], stops.into_iter().collect::<Vec<_>>().into_boxed_slice())
}

fn resolve_stops(stops: &[(f32, Color)], theme: &Theme) -> Vec<(f32, Rgba)> {
    stops.iter().map(|(at, color)| (*at, color.resolve(theme))).collect()
}

/// A font weight, as GPUI's `FontWeight`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontWeight(pub u16);

impl FontWeight {
    /// Weight 100.
    pub const THIN: FontWeight = FontWeight(100);
    /// Weight 200.
    pub const EXTRA_LIGHT: FontWeight = FontWeight(200);
    /// Weight 300.
    pub const LIGHT: FontWeight = FontWeight(300);
    /// Weight 400, the regular weight.
    pub const NORMAL: FontWeight = FontWeight(400);
    /// Weight 500.
    pub const MEDIUM: FontWeight = FontWeight(500);
    /// Weight 600.
    pub const SEMIBOLD: FontWeight = FontWeight(600);
    /// Weight 700, bold.
    pub const BOLD: FontWeight = FontWeight(700);
    /// Weight 800.
    pub const EXTRA_BOLD: FontWeight = FontWeight(800);
    /// Weight 900, the heaviest.
    pub const BLACK: FontWeight = FontWeight(900);
}

/// The value of an inset side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InsetValue {
    /// Left to layout: the side is not pinned.
    Auto,
    /// A distance in logical pixels.
    Px(f32),
    /// A fraction of the containing block's size (0.5 is half).
    Frac(f32),
}

impl From<Length> for InsetValue {
    fn from(length: Length) -> Self {
        match length {
            Length::Px(value) => InsetValue::Px(value),
            Length::Frac(fraction) => InsetValue::Frac(fraction),
            _ => InsetValue::Auto,
        }
    }
}

// Sides: top, right, bottom, left.
pub(crate) const T: u8 = 1;
pub(crate) const R: u8 = 2;
pub(crate) const B: u8 = 4;
pub(crate) const L: u8 = 8;
pub(crate) const ALL: u8 = T | R | B | L;
// Corners: top-left, top-right, bottom-right, bottom-left.
pub(crate) const TL: u8 = 1;
pub(crate) const TR: u8 = 2;
pub(crate) const BR: u8 = 4;
pub(crate) const BL: u8 = 8;

/// One recorded style operation.
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Display(Display),
    Direction(Direction, bool),
    Wrap(bool),
    ColSpan(u16),
    Position(Position),
    Inset(u8, InsetValue),
    CenterAnchor(usize),
    Width(Length),
    Height(Length),
    MinW(Option<Length>),
    MinH(Option<Length>),
    MaxW(Option<Length>),
    MaxH(Option<Length>),
    Aspect(Option<f32>),
    Padding(u8, f32),
    Margin(u8, MarginValue),
    Gap(u8, f32),
    /// A gap the element's theme resolves when its style is.
    GapToken(u8, crate::theme::SpaceToken),
    Justify(Justify),
    Items(Align),
    /// Alignment along one physical axis (0: x, 1: y), whatever the
    /// direction (`align_x`, `align_y`).
    AlignAxis(u8, Align),
    SelfAlign(Option<Align>),
    Grow(f32),
    Z(i32),
    Bg(Option<Fill>),
    BorderWidth(u8, f32),
    BorderColor(u8, Color),
    Dashed(bool),
    Radius(u8, f32),
    ThemeRadius(u8),
    ConcentricRadius(u8),
    /// The box shadows, replacing any set before (empty: none).
    Shadows(Vec<Shadow>),
    /// Paint-time translation on an axis (0 x, 1 y), in pixels.
    Translate(u8, f32),
    /// Paint-time scale on the axes in the mask (1 x, 2 y).
    Scale(u8, f32),
    /// The transform's origin, as fractions of the box.
    Origin([f32; 2]),
    /// Paint-time rotation, degrees clockwise.
    Rotate(f32),
    LayoutLinear(craft_flat::declare::Linear),
    LayoutFit(craft_flat::declare::Fit),
    Containment(craft_flat::declare::Containment),
    ContourSpacing(bool),
    Corners(f32),
    /// A sticky inset on one side (0 top, 1 right, 2 bottom, 3 left).
    Sticky(usize, f32),
    Shrink(bool),
    Basis(Length),
    GridColumns(craft_flat::declare::MainAxisCellSize),
    GridRows(craft_flat::declare::GridTracks),
    /// Column start (0), row start (1) or row span (2).
    GridLine(u8, u16),
    #[allow(private_interfaces)]
    Area(crate::name::NameId),
    GridAreas(alloc::sync::Arc<super::GridAreas>),
    Lanes(bool),
    /// A grid's rows are its parent grid's (`grid_rows_subgrid`).
    SubgridRows(bool),
    WrapLines(crate::style::WrapLines),
    Order(i32),
    GapRule(usize, super::GapRule),
    LayoutEdit(super::LayoutEdit),
    ChildrenLayout(super::LayoutEdit),
    ReadingOrder(super::ReadingOrder),
    OutlineWidth(u8, f32),
    OutlineOffset(f32),
    OutlineColor(Color),
    OutlineDashed(bool),
    Opacity(f32),
    Clip(bool),
    TextSize(f32, Option<f32>),
    Leading(LineHeight),
    Weight(u16),
    TextColor(Color),
    TextAlign(TextAlign),
    Italic(bool),
    Decoration(Decoration),
    Transform(Transform),
    Tracking(f32),
    NoWrap(bool),
    Ellipsis(bool),
    LineClamp(u16),
    TextWrap(crate::text::TextWrap),
    Middle(bool),
    Fit(bool),
    Font(FontChoice),
    /// Feature bits turned on (`true`) or off.
    Feature(u32, bool),
    Stretch(f32),
    Cursor(bool),
    PointerEvents(bool),
    HitSlop(f32),
    Visible(bool),
}

/// A corner radius: pixels, the theme's radius, or concentric with the
/// nearest rounded ancestor's corner (`shape::concentric`, resolved after
/// layout from where the element sits in it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CornerRadius {
    Px(f32),
    Theme,
    Concentric,
}

/// The properties few styles set, kept out of line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rare {
    /// Single sides' border colors, over `border_color`.
    pub border_sides: Option<[Option<Color>; 4]>,
    /// The box shadows (empty: none).
    pub shadow: Option<Vec<Shadow>>,
    /// A paint-time translation, scale and origin.
    pub translate: [Option<f32>; 2],
    pub scale: [Option<f32>; 2],
    pub origin: Option<[f32; 2]>,
    pub rotate: Option<f32>,
    /// The layout transform its layout ops compose (`layout_rotate`).
    pub layout_linear: Option<craft_flat::declare::Linear>,
    /// How the layout transform fills its parent (`layout_fit`).
    pub layout_fit: Option<craft_flat::declare::Fit>,
    /// What its children are kept inside (`avoid_corners`).
    pub containment: Option<craft_flat::declare::Containment>,
    /// Gaps between its children's shapes (`contour_spacing`).
    pub contour_spacing: Option<bool>,
    /// Its corners' superellipse exponent (`corner_shape`).
    pub corners: Option<f32>,
    pub sticky: [Option<f32>; 4],
    /// Whether the item shrinks, and its basis (`flex_shrink`, `flex_basis`).
    pub shrink: Option<bool>,
    pub basis: Option<Length>,
    /// A grid's columns (`grid_cols`).
    pub grid_columns: Option<craft_flat::declare::MainAxisCellSize>,
    /// A grid's rows (`grid_rows`).
    pub grid_rows: Option<craft_flat::declare::GridTracks>,
    /// Column start, row start, row span; the area an item names; a grid's areas.
    pub grid_lines: [Option<u16>; 3],
    pub(crate) area: Option<crate::name::NameId>,
    pub grid_areas: Option<alloc::sync::Arc<super::GridAreas>>,
    pub lanes: Option<bool>,
    /// A grid's rows are its parent grid's (`grid_rows_subgrid`).
    pub subgrid_rows: Option<bool>,
    /// How far hits reach past the painted shape (`hit_slop`).
    pub hit_slop: Option<f32>,
    pub wrap_lines: Option<crate::style::WrapLines>,
    /// `order` and `reading_order`.
    pub order: Option<i32>,
    pub reading_order: Option<super::ReadingOrder>,
    /// Column and row gap rules.
    pub gap_rules: [Option<super::GapRule>; 2],
    /// Edits to the element's layout rules and to its children's.
    pub layout_edit: super::LayoutEdit,
    pub layout_for_children: super::LayoutEdit,
    /// Text properties few elements set.
    pub text: RareText,
    /// Styles that apply while a condition holds (`.when(State::Hover, ..)`
    /// on a component or a look), in the order given: the element they
    /// reach takes them as its own conditions when it mounts.
    pub(crate) layers: Vec<(crate::condition::Condition, StyleRefinement)>,
    /// A color mixed into the background below it (`Styled::tint`).
    pub(crate) tint: Option<Tint>,
    /// Optional component motion, consumed by its mounted element.
    pub(crate) transition: Option<crate::motion::Motion>,
}

/// A color mixed into whatever background an element has at that point
/// of its style: an app's own color stays visible under a state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Tint {
    /// This color, by this much (0 none, 1 all).
    Color(Color, f32),
    /// White or black, whichever contrasts with the background, by this
    /// much: what the kit's states become over an app's background.
    Contrast(f32),
}

/// Text properties few elements set: line clamping, wrapping, fitting,
/// fonts and OpenType features.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RareText {
    pub line_clamp: Option<u16>,
    pub text_wrap: Option<crate::text::TextWrap>,
    pub middle: Option<bool>,
    pub fit: Option<bool>,
    pub font: Option<FontChoice>,
    /// Feature bits turned on and off here.
    pub features: Option<(u32, u32)>,
    pub stretch: Option<f32>,
}

impl RareText {
    fn refine(&mut self, other: &RareText) {
        macro_rules! take { ($($f:ident),*) => { $(if other.$f.is_some() { self.$f = other.$f; })* }; }
        take!(line_clamp, text_wrap, middle, fit, font, stretch);
        if let Some((on, off)) = other.features {
            let (set, clear) = self.features.unwrap_or((0, 0));
            self.features = Some(((set & !off) | on, (clear & !on) | off));
        }
    }

    fn names(&self, out: &mut Vec<&'static str>) {
        macro_rules! names { ($($f:ident),*) => { $(if self.$f.is_some() { out.push(stringify!($f)); })* }; }
        names!(line_clamp, text_wrap, middle, fit, font, features, stretch);
    }
}

/// The style an element's builder set, as GPUI's `StyleRefinement`: one
/// optional value per property. Builder methods store into these fields
/// directly; nothing is allocated except gradient stops.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StyleRefinement {
    /// How the element lays out its children: a sequence, a grid, or none.
    pub display: Option<Display>,
    /// The main axis, and whether it runs reversed.
    pub direction: Option<(Direction, bool)>,
    /// Whether children wrap onto more lines.
    pub wrap: Option<bool>,
    /// How many grid columns the element spans.
    pub col_span: Option<u16>,
    /// Static, relative or absolute positioning.
    pub position: Option<Position>,
    /// Top, right, bottom, left insets.
    pub inset: [Option<InsetValue>; 4],
    /// Anchor at the center on x and y (`-translate-x-1/2`, `-translate-y-1/2`).
    pub center_anchor: [bool; 2],
    /// The width.
    pub width: Option<Length>,
    /// The height.
    pub height: Option<Length>,
    /// The minimum width; `Some(None)` clears it.
    pub min_w: Option<Option<Length>>,
    /// The minimum height; `Some(None)` clears it.
    pub min_h: Option<Option<Length>>,
    /// The maximum width; `Some(None)` clears it.
    pub max_w: Option<Option<Length>>,
    /// The maximum height; `Some(None)` clears it.
    pub max_h: Option<Option<Length>>,
    /// Width over height; `Some(None)` clears it.
    pub aspect: Option<Option<f32>>,
    /// Top, right, bottom, left padding, in logical pixels.
    pub padding: [Option<f32>; 4],
    /// Top, right, bottom, left margins.
    pub margin: [Option<MarginValue>; 4],
    /// Column and row gaps: a length, or a spacing token the element's
    /// theme resolves when its style is.
    pub gap: [Option<super::Spacing>; 2],
    /// How children are spaced along the main axis.
    pub justify: Option<Justify>,
    /// How children are aligned on the cross axis.
    pub items: Option<Align>,
    /// Alignment of the children along x, whatever the direction.
    pub align_x: Option<Align>,
    /// Alignment of the children along y, whatever the direction.
    pub align_y: Option<Align>,
    /// The element's own cross-axis alignment, over its parent's; `Some(None)` clears it.
    pub self_align: Option<Option<Align>>,
    /// How much of the free space along the main axis the element takes.
    pub grow: Option<f32>,
    /// The stacking order: higher draws on top.
    pub z: Option<i32>,
    /// The background fill; `Some(None)` removes it.
    pub bg: Option<Option<Fill>>,
    /// Top, right, bottom, left border widths, in logical pixels.
    pub border: [Option<f32>; 4],
    /// Every side's border color.
    pub border_color: Option<Color>,
    /// What few styles set, boxed: single sides' border colors and box
    /// shadows.
    pub rare: Option<Box<Rare>>,
    /// Whether the border is dashed.
    pub dashed: Option<bool>,
    /// Top-left, top-right, bottom-right, bottom-left corner radii.
    pub radius: [Option<CornerRadius>; 4],
    /// Top, right, bottom, left outline widths, in logical pixels.
    pub outline: [Option<f32>; 4],
    /// The gap between the border box and the outline.
    pub outline_offset: Option<f32>,
    /// The outline's color.
    pub outline_color: Option<Color>,
    /// Whether the outline is dashed.
    pub outline_dashed: Option<bool>,
    /// The element's opacity, from 0 to 1.
    pub opacity: Option<f32>,
    /// Whether children are clipped to the element's box.
    pub clip: Option<bool>,
    /// The font size, and the line height it brings if any.
    pub text_size: Option<(f32, Option<f32>)>,
    /// The line height.
    pub leading: Option<LineHeight>,
    /// The font weight (100 to 900).
    pub weight: Option<u16>,
    /// The text color.
    pub text_color: Option<Color>,
    /// The text alignment.
    pub text_align: Option<TextAlign>,
    /// Whether the text is italic.
    pub italic: Option<bool>,
    /// Underline, line-through or none.
    pub decoration: Option<Decoration>,
    /// Uppercase, lowercase, capitalize or none.
    pub transform: Option<Transform>,
    /// Letter spacing, in ems.
    pub tracking: Option<f32>,
    /// Whether text stays on one line.
    pub no_wrap: Option<bool>,
    /// Whether text that overflows ends in an ellipsis.
    pub ellipsis: Option<bool>,
    /// Whether the pointer shows a hand over the element.
    pub cursor_pointer: Option<bool>,
    /// Whether the element takes pointer events.
    pub pointer_events: Option<bool>,
    /// Whether the element is painted and hit: `false` is `invisible()`.
    pub visible: Option<bool>,
}

// Explicit per-side tests rather than a loop, so a constant mask folds to
// the stores it selects even at `opt-level = "z"`.
#[inline(always)]
fn sides<T: Copy>(mask: u8, values: &mut [Option<T>; 4], value: T) {
    if mask & T != 0 {
        values[0] = Some(value);
    }
    if mask & R != 0 {
        values[1] = Some(value);
    }
    if mask & B != 0 {
        values[2] = Some(value);
    }
    if mask & L != 0 {
        values[3] = Some(value);
    }
}

#[inline(always)]
fn corners(mask: u8, values: &mut [Option<CornerRadius>; 4], value: CornerRadius) {
    if mask & TL != 0 {
        values[0] = Some(value);
    }
    if mask & TR != 0 {
        values[1] = Some(value);
    }
    if mask & BR != 0 {
        values[2] = Some(value);
    }
    if mask & BL != 0 {
        values[3] = Some(value);
    }
}

macro_rules! overlay {
    ($self:ident, $other:ident; $($field:ident),*) => {
        $(if $other.$field.is_some() { $self.$field = $other.$field.clone(); })*
    };
}

macro_rules! overlay_array {
    ($self:ident, $other:ident; $($field:ident),*) => {
        $(for (mine, theirs) in $self.$field.iter_mut().zip(&$other.$field) {
            if theirs.is_some() { *mine = theirs.clone(); }
        })*
    };
}

impl StyleRefinement {
    /// Record `op`. With a constant `op`, as the builder methods pass, this
    /// inlines to a store into one field.
    #[inline(always)]
    pub(crate) fn push(&mut self, op: Op) {
        match op {
            Op::Display(display) => self.display = Some(display),
            Op::Direction(direction, reverse) => self.direction = Some((direction, reverse)),
            Op::Wrap(wrap) => self.wrap = Some(wrap),
            Op::ColSpan(span) => self.col_span = Some(span),
            Op::Position(position) => self.position = Some(position),
            Op::Inset(mask, value) => sides(mask, &mut self.inset, value),
            Op::CenterAnchor(axis) => self.center_anchor[axis & 1] = true,
            Op::Width(length) => self.width = Some(length),
            Op::Height(length) => self.height = Some(length),
            Op::MinW(length) => self.min_w = Some(length),
            Op::MinH(length) => self.min_h = Some(length),
            Op::MaxW(length) => self.max_w = Some(length),
            Op::MaxH(length) => self.max_h = Some(length),
            Op::Aspect(ratio) => self.aspect = Some(ratio),
            Op::Padding(mask, value) => sides(mask, &mut self.padding, value),
            Op::Margin(mask, value) => sides(mask, &mut self.margin, value),
            Op::Gap(mask, value) => {
                for axis in 0..2 {
                    if mask & (1 << axis) != 0 {
                        self.gap[axis] = Some(super::Spacing::Px(value));
                    }
                }
            }
            Op::GapToken(mask, token) => {
                for axis in 0..2 {
                    if mask & (1 << axis) != 0 {
                        self.gap[axis] = Some(super::Spacing::Token(token));
                    }
                }
            }
            Op::Justify(justify) => self.justify = Some(justify),
            Op::Items(align) => self.items = Some(align),
            Op::AlignAxis(0, align) => self.align_x = Some(align),
            Op::AlignAxis(_, align) => self.align_y = Some(align),
            Op::SelfAlign(align) => self.self_align = Some(align),
            Op::Grow(grow) => self.grow = Some(grow),
            Op::Z(z) => self.z = Some(z),
            Op::Bg(fill) => self.bg = Some(fill),
            Op::BorderWidth(mask, value) => sides(mask, &mut self.border, value),
            Op::BorderColor(mask, color) => {
                if mask == ALL {
                    // All sides: over any single side set before.
                    self.border_color = Some(color);
                    if let Some(rare) = &mut self.rare {
                        rare.border_sides = None;
                    }
                } else {
                    sides(mask, self.rare.get_or_insert_with(Default::default).border_sides.get_or_insert_with(Default::default), color);
                }
            }
            Op::Dashed(dashed) => self.dashed = Some(dashed),
            Op::Radius(mask, value) => corners(mask, &mut self.radius, CornerRadius::Px(value)),
            Op::ThemeRadius(mask) => corners(mask, &mut self.radius, CornerRadius::Theme),
            Op::ConcentricRadius(mask) => corners(mask, &mut self.radius, CornerRadius::Concentric),
            Op::Shadows(shadows) => self.rare.get_or_insert_with(Default::default).shadow = Some(shadows),
            Op::Translate(axis, px) => self.rare.get_or_insert_with(Default::default).translate[usize::from(axis & 1)] = Some(px),
            Op::Scale(mask, factor) => {
                let rare = self.rare.get_or_insert_with(Default::default);
                if mask & 1 != 0 {
                    rare.scale[0] = Some(factor);
                }
                if mask & 2 != 0 {
                    rare.scale[1] = Some(factor);
                }
            }
            Op::Origin(origin) => self.rare.get_or_insert_with(Default::default).origin = Some(origin),
            Op::Rotate(degrees) => self.rare.get_or_insert_with(Default::default).rotate = Some(degrees),
            Op::LayoutFit(fit) => self.rare.get_or_insert_with(Default::default).layout_fit = Some(fit),
            Op::Containment(containment) => self.rare.get_or_insert_with(Default::default).containment = Some(containment),
            Op::ContourSpacing(on) => self.rare.get_or_insert_with(Default::default).contour_spacing = Some(on),
            Op::Corners(n) => self.rare.get_or_insert_with(Default::default).corners = Some(n),
            Op::LayoutLinear(linear) => {
                // Each op applies after the ones before it.
                let rare = self.rare.get_or_insert_with(Default::default);
                rare.layout_linear = Some(match rare.layout_linear { Some(before) => linear.then(before), None => linear });
            }
            Op::Sticky(side, inset) => {
                if let Some(slot) = self.rare.get_or_insert_with(Default::default).sticky.get_mut(side) {
                    *slot = Some(inset);
                }
            }
            Op::Shrink(shrinks) => self.rare.get_or_insert_with(Default::default).shrink = Some(shrinks),
            Op::Basis(basis) => self.rare.get_or_insert_with(Default::default).basis = Some(basis),
            Op::GridColumns(columns) => self.rare.get_or_insert_with(Default::default).grid_columns = Some(columns),
            Op::GridRows(rows) => self.rare.get_or_insert_with(Default::default).grid_rows = Some(rows),
            Op::GridLine(which, value) => self.rare.get_or_insert_with(Default::default).grid_lines[usize::from(which).min(2)] = Some(value),
            Op::Area(area) => self.rare.get_or_insert_with(Default::default).area = Some(area),
            Op::GridAreas(areas) => self.rare.get_or_insert_with(Default::default).grid_areas = Some(areas),
            Op::Lanes(on) => self.rare.get_or_insert_with(Default::default).lanes = Some(on),
            Op::SubgridRows(on) => self.rare.get_or_insert_with(Default::default).subgrid_rows = Some(on),
            Op::WrapLines(lines) => {
                let rare = self.rare.get_or_insert_with(Default::default);
                // Balance and the last line are set apart: each keeps the other.
                let mut now = rare.wrap_lines.unwrap_or(crate::style::WrapLines::DEFAULT);
                if lines.balance != crate::style::WrapLines::DEFAULT.balance { now.balance = lines.balance; }
                if lines.last_line != crate::style::WrapLines::DEFAULT.last_line { now.last_line = lines.last_line; }
                rare.wrap_lines = Some(now);
            }
            Op::Order(order) => self.rare.get_or_insert_with(Default::default).order = Some(order),
            Op::GapRule(axis, rule) => self.rare.get_or_insert_with(Default::default).gap_rules[axis.min(1)] = Some(rule),
            Op::LayoutEdit(edit) => {
                let rare = self.rare.get_or_insert_with(Default::default);
                rare.layout_edit = rare.layout_edit.then(edit);
            }
            Op::ChildrenLayout(edit) => {
                let rare = self.rare.get_or_insert_with(Default::default);
                rare.layout_for_children = rare.layout_for_children.then(edit);
            }
            Op::ReadingOrder(reading) => self.rare.get_or_insert_with(Default::default).reading_order = Some(reading),
            Op::OutlineWidth(mask, value) => sides(mask, &mut self.outline, value),
            Op::OutlineOffset(offset) => self.outline_offset = Some(offset),
            Op::OutlineColor(color) => self.outline_color = Some(color),
            Op::OutlineDashed(dashed) => self.outline_dashed = Some(dashed),
            Op::Opacity(opacity) => self.opacity = Some(opacity),
            Op::Clip(clip) => self.clip = Some(clip),
            Op::TextSize(size, leading) => {
                self.text_size = Some((size, leading));
                // A size resets the leading set before it, as Tailwind's
                // font sizes do.
                self.leading = None;
            }
            Op::Leading(leading) => self.leading = Some(leading),
            Op::Weight(weight) => self.weight = Some(weight),
            Op::TextColor(color) => self.text_color = Some(color),
            Op::TextAlign(align) => self.text_align = Some(align),
            Op::Italic(italic) => self.italic = Some(italic),
            Op::Decoration(decoration) => self.decoration = Some(decoration),
            Op::Transform(transform) => self.transform = Some(transform),
            Op::Tracking(tracking) => self.tracking = Some(tracking),
            Op::NoWrap(no_wrap) => self.no_wrap = Some(no_wrap),
            Op::Ellipsis(ellipsis) => self.ellipsis = Some(ellipsis),
            Op::LineClamp(lines) => self.rare.get_or_insert_with(Default::default).text.line_clamp = Some(lines),
            Op::TextWrap(wrap) => self.rare.get_or_insert_with(Default::default).text.text_wrap = Some(wrap),
            Op::Middle(middle) => self.rare.get_or_insert_with(Default::default).text.middle = Some(middle),
            Op::Fit(fit) => self.rare.get_or_insert_with(Default::default).text.fit = Some(fit),
            Op::Font(font) => self.rare.get_or_insert_with(Default::default).text.font = Some(font),
            Op::Feature(bits, on) => {
                let text = &mut self.rare.get_or_insert_with(Default::default).text;
                let (set, clear) = text.features.unwrap_or((0, 0));
                text.features = Some(if on { (set | bits, clear & !bits) } else { (set & !bits, clear | bits) });
            }
            Op::Stretch(stretch) => self.rare.get_or_insert_with(Default::default).text.stretch = Some(stretch),
            Op::Cursor(pointer) => self.cursor_pointer = Some(pointer),
            Op::PointerEvents(events) => self.pointer_events = Some(events),
            Op::HitSlop(px) => self.rare.get_or_insert_with(Default::default).hit_slop = Some(px.max(0.0)),
            Op::Visible(visible) => self.visible = Some(visible),
        }
    }

    /// Override this refinement with every property `other` sets.
    pub fn refine(&mut self, other: &StyleRefinement) {
        overlay!(self, other; display, direction, wrap, col_span, position, width, height, min_w, min_h, max_w, max_h, aspect,
            justify, items, align_x, align_y, self_align, grow, z, bg, dashed, outline_offset, outline_color, outline_dashed, opacity, clip, weight, text_color,
            text_align, italic, decoration, transform, tracking, no_wrap, ellipsis, cursor_pointer, pointer_events, visible);
        overlay_array!(self, other; inset, padding, margin, gap, border, radius, outline);
        if other.border_color.is_some() {
            self.border_color = other.border_color;
            if let Some(rare) = &mut self.rare {
                rare.border_sides = None;
            }
        }
        if let Some(theirs) = &other.rare {
            let mine = self.rare.get_or_insert_with(Default::default);
            if let Some(theirs) = &theirs.border_sides {
                let sides = mine.border_sides.get_or_insert_with(Default::default);
                for (mine, theirs) in sides.iter_mut().zip(theirs.iter()) {
                    if theirs.is_some() {
                        *mine = *theirs;
                    }
                }
            }
            if theirs.shadow.is_some() {
                mine.shadow.clone_from(&theirs.shadow);
            }
            mine.text.refine(&theirs.text);
            mine.layers.extend(theirs.layers.iter().cloned());
            if theirs.transition.is_some() { mine.transition = theirs.transition; }
            if theirs.tint.is_some() { mine.tint = theirs.tint; }
            for axis in 0..2 {
                if theirs.translate[axis].is_some() {
                    mine.translate[axis] = theirs.translate[axis];
                }
                if theirs.scale[axis].is_some() {
                    mine.scale[axis] = theirs.scale[axis];
                }
            }
            if theirs.origin.is_some() {
                mine.origin = theirs.origin;
            }
            if theirs.rotate.is_some() {
                mine.rotate = theirs.rotate;
            }
            for (mine, theirs) in mine.sticky.iter_mut().zip(theirs.sticky) {
                if theirs.is_some() {
                    *mine = theirs;
                }
            }
            if theirs.shrink.is_some() {
                mine.shrink = theirs.shrink;
            }
            if theirs.basis.is_some() {
                mine.basis = theirs.basis;
            }
            if theirs.grid_columns.is_some() {
                mine.grid_columns = theirs.grid_columns;
            }
            if theirs.grid_rows.is_some() {
                mine.grid_rows = theirs.grid_rows;
            }
            for i in 0..3 {
                if theirs.grid_lines[i].is_some() {
                    mine.grid_lines[i] = theirs.grid_lines[i];
                }
            }
            if theirs.area.is_some() {
                mine.area = theirs.area;
            }
            if theirs.grid_areas.is_some() {
                mine.grid_areas = theirs.grid_areas.clone();
            }
            if theirs.lanes.is_some() {
                mine.lanes = theirs.lanes;
            }
            if theirs.subgrid_rows.is_some() {
                mine.subgrid_rows = theirs.subgrid_rows;
            }
            if theirs.wrap_lines.is_some() {
                mine.wrap_lines = theirs.wrap_lines;
            }
            if theirs.order.is_some() {
                mine.order = theirs.order;
            }
            for axis in 0..2 {
                if theirs.gap_rules[axis].is_some() {
                    mine.gap_rules[axis] = theirs.gap_rules[axis];
                }
            }
            mine.layout_edit = mine.layout_edit.then(theirs.layout_edit);
            mine.layout_for_children = mine.layout_for_children.then(theirs.layout_for_children);
            if theirs.reading_order.is_some() {
                mine.reading_order = theirs.reading_order;
            }
        }
        self.center_anchor[0] |= other.center_anchor[0];
        self.center_anchor[1] |= other.center_anchor[1];
        if other.text_size.is_some() {
            self.text_size = other.text_size;
            self.leading = None;
        }
        if other.leading.is_some() {
            self.leading = other.leading;
        }
    }

    /// The properties it sets, by name, for the inspector.
    /// The fields this sets to something other than `under` does: what a
    /// refinement applied over `under` changed.
    pub(crate) fn fields_over(&self, under: &StyleRefinement) -> Vec<&'static str> {
        let mut out = Vec::new();
        macro_rules! fields {
            ($($field:ident),*) => { $(if self.$field.is_some() && self.$field != under.$field { out.push(stringify!($field)); })* };
        }
        macro_rules! sides {
            ($($field:ident),*) => { $(if self.$field.iter().zip(under.$field.iter()).any(|(a, b)| a.is_some() && a != b) { out.push(stringify!($field)); })* };
        }
        fields!(display, direction, wrap, col_span, position, width, height, min_w, min_h, max_w, max_h, aspect, justify, items, align_x, align_y, self_align, grow, z, bg,
            dashed, outline_offset, outline_color, outline_dashed, opacity, clip, text_size, leading, weight, text_color, text_align, italic,
            decoration, transform, tracking, no_wrap, ellipsis, cursor_pointer, pointer_events, visible);
        sides!(inset, padding, margin, gap, border, radius, outline);
        if self.border_color.is_some() && self.border_color != under.border_color { out.push("border_color"); }
        if self.rare != under.rare && self.rare.is_some() {
            // The rarer properties, as a group.
            let rare = StyleRefinement { rare: self.rare.clone(), ..Default::default() };
            out.extend(rare.set_fields());
        }
        out
    }

    pub(crate) fn set_fields(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        macro_rules! fields {
            ($($field:ident),*) => { $(if self.$field.is_some() { out.push(stringify!($field)); })* };
        }
        macro_rules! sides {
            ($($field:ident),*) => { $(if self.$field.iter().any(Option::is_some) { out.push(stringify!($field)); })* };
        }
        fields!(display, direction, wrap, col_span, position, width, height, min_w, min_h, max_w, max_h, aspect, justify, items, align_x, align_y, self_align, grow, z, bg,
            dashed, outline_offset, outline_color, outline_dashed, opacity, clip, text_size, leading, weight, text_color, text_align, italic,
            decoration, transform, tracking, no_wrap, ellipsis, cursor_pointer, pointer_events, visible);
        sides!(inset, padding, margin, gap, border, radius, outline);
        if self.border_color.is_some() || self.rare.as_ref().is_some_and(|rare| rare.border_sides.is_some()) {
            out.push("border_color");
        }
        if self.rare.as_ref().is_some_and(|rare| rare.shadow.is_some()) {
            out.push("shadow");
        }
        if let Some(rare) = &self.rare {
            rare.text.names(&mut out);
        }
        if self.rare.as_ref().is_some_and(|rare| rare.translate.iter().chain(&rare.scale).any(Option::is_some) || rare.origin.is_some() || rare.rotate.is_some()) {
            out.push("transform");
        }
        if self.rare.as_ref().is_some_and(|rare| rare.layout_linear.is_some()) {
            out.push("layout_linear");
        }
        if self.rare.as_ref().is_some_and(|rare| rare.shrink.is_some()) {
            out.push("shrink");
        }
        if self.rare.as_ref().is_some_and(|rare| rare.basis.is_some()) {
            out.push("basis");
        }
        if self.rare.as_ref().is_some_and(|rare| rare.grid_columns.is_some()) {
            out.push("grid_columns");
        }
        if self.rare.as_ref().is_some_and(|rare| rare.grid_lines.iter().any(Option::is_some) || rare.area.is_some()) {
            out.push("grid_place");
        }
        if self.rare.as_ref().is_some_and(|rare| rare.grid_areas.is_some()) {
            out.push("grid_areas");
        }
        if self.rare.as_ref().is_some_and(|rare| rare.hit_slop.is_some()) {
            out.push("hit_slop");
        }
        if self.rare.as_ref().is_some_and(|rare| rare.lanes.is_some()) {
            out.push("lanes");
        }
        if self.rare.as_ref().is_some_and(|rare| rare.subgrid_rows.is_some()) {
            out.push("subgrid_rows");
        }
        if self.rare.as_ref().is_some_and(|rare| rare.sticky.iter().any(Option::is_some)) {
            out.push("sticky");
        }
        if self.rare.as_ref().is_some_and(|rare| rare.wrap_lines.is_some()) {
            out.push("wrap_lines");
        }
        if self.rare.as_ref().is_some_and(|rare| rare.order.is_some()) {
            out.push("order");
        }
        if self.rare.as_ref().is_some_and(|rare| rare.gap_rules.iter().any(Option::is_some)) {
            out.push("gap_rules");
        }
        if self.rare.as_ref().is_some_and(|rare| rare.layout_edit != super::LayoutEdit::new()) {
            out.push("layout_edits");
        }
        if self.rare.as_ref().is_some_and(|rare| rare.layout_for_children != super::LayoutEdit::new()) {
            out.push("child_layout_edits");
        }
        if self.rare.as_ref().is_some_and(|rare| rare.reading_order.is_some()) {
            out.push("reading_order");
        }
        out
    }

    /// Adds `style` while `condition` holds, refining the style already
    /// there under the same condition.
    pub(crate) fn add_layer(&mut self, condition: crate::condition::Condition, style: StyleRefinement) {
        let layers = &mut self.rare.get_or_insert_with(Default::default).layers;
        match layers.iter_mut().find(|(known, _)| *known == condition) {
            Some((_, known)) => known.refine(&style),
            None => layers.push((condition, style)),
        }
    }

    pub(crate) fn component_motion(&self) -> Option<crate::motion::Motion> {
        self.rare.as_ref()?.transition
    }

    /// Its conditional layers, taken out of it.
    pub(crate) fn take_layers(&mut self) -> Vec<(crate::condition::Condition, StyleRefinement)> {
        let Some(rare) = &mut self.rare else { return Vec::new() };
        let layers = core::mem::take(&mut rare.layers);
        if **rare == Rare::default() { self.rare = None; }
        layers
    }

    /// Whether the refinement sets nothing.
    pub fn is_empty(&self) -> bool {
        *self == StyleRefinement::default()
    }

    pub(crate) fn uses_theme(&self) -> bool {
        let token = |color: &Option<Color>| color.is_some_and(|color| color.is_token());
        let fill = match &self.bg {
            Some(Some(Fill::Color(color))) => color.is_token(),
            Some(Some(Fill::Linear(_, stops) | Fill::Radial(_, stops))) => stops.iter().any(|(_, color)| color.is_token()),
            Some(Some(Fill::Conic(_, _, stops))) => stops.iter().any(|(_, color)| color.is_token()),
            _ => false,
        };
        fill || token(&self.border_color) || self.rare.as_ref().and_then(|rare| rare.border_sides.as_ref()).is_some_and(|sides| sides.iter().any(token))
            || token(&self.outline_color)
            || token(&self.text_color)
            || self.radius.iter().any(|radius| *radius == Some(CornerRadius::Theme))
            || self.rare.as_ref().is_some_and(|rare| match rare.tint { Some(Tint::Color(color, _)) => color.is_token(), Some(Tint::Contrast(_)) => true, None => false })
            || self.gap.iter().any(|gap| matches!(gap, Some(super::Spacing::Token(_))))
    }

    /// Set every property this refinement sets on `style`.
    pub(crate) fn apply(&self, s: &mut Style, theme: &Theme) {
        macro_rules! set {
            ($($field:ident),*) => { $(if let Some(value) = self.$field { s.$field = value; })* };
        }
        set!(display, wrap, position, width, height, min_w, min_h, max_w, max_h, aspect, justify, items, self_align, grow, z, dashed, opacity, clip);
        if let Some(value) = self.col_span { s.col_span = value; }
        if self.align_x.is_some() { s.align_x = self.align_x; }
        if self.align_y.is_some() { s.align_y = self.align_y; }
        if let Some((direction, reverse)) = self.direction {
            s.direction = direction;
            s.reverse = reverse;
        }
        for index in 0..4 {
            if let Some(value) = self.inset[index] {
                s.inset[index] = match value {
                    InsetValue::Auto => None,
                    InsetValue::Px(px) => Some(Inset::Px(px)),
                    InsetValue::Frac(fraction) => Some(Inset::Frac(fraction)),
                };
            }
            if let Some(value) = self.padding[index] {
                s.padding[index] = value;
            }
            if let Some(value) = self.margin[index] {
                s.margin[index] = value;
            }
            if let Some(value) = self.border[index] {
                s.border[index] = value;
            }
            if let Some(value) = self.outline[index] {
                s.outline[index] = value;
            }
            if let Some(value) = self.radius[index] {
                s.radius[index] = match value {
                    CornerRadius::Px(px) => px,
                    CornerRadius::Theme => theme.radius,
                    CornerRadius::Concentric => 0.0,
                };
                let bit = 1u8 << index;
                s.concentric = if value == CornerRadius::Concentric { s.concentric | bit } else { s.concentric & !bit };
            }
        }
        s.center_anchor[0] |= self.center_anchor[0];
        s.center_anchor[1] |= self.center_anchor[1];
        for axis in 0..2 {
            match self.gap[axis] {
                Some(super::Spacing::Px(gap)) => s.gap[axis] = gap,
                Some(super::Spacing::Token(token)) => s.gap[axis] = theme.space(token),
                None => {}
            }
        }
        if let Some(fill) = &self.bg {
            s.bg = fill.as_ref().map(|fill| match fill {
                Fill::Color(color) => Background::Solid(color.resolve(theme)),
                Fill::Linear(angle, stops) => Background::Linear(*angle, resolve_stops(stops, theme)),
                Fill::Radial(center, stops) => Background::Radial(*center, resolve_stops(stops, theme)),
                Fill::Conic(from, center, stops) => Background::Conic(*from, *center, resolve_stops(stops, theme)),
            });
        }
        if let Some(tint) = self.rare.as_ref().and_then(|rare| rare.tint) {
            let under = match &s.bg { Some(Background::Solid(c)) => Some(*c), _ => None };
            let (color, amount) = match tint {
                Tint::Color(color, amount) => (color.resolve(theme), amount),
                Tint::Contrast(amount) => (super::color::contrast_of(under.unwrap_or(theme.color(crate::theme::ColorToken::Background))), amount),
            };
            s.tint = Some((color, amount));
            s.bg = Some(match s.bg.take() {
                Some(Background::Solid(c)) => Background::Solid(c.mix(color, amount)),
                Some(Background::Linear(angle, stops)) => Background::Linear(angle, stops.into_iter().map(|(at, c)| (at, c.mix(color, amount))).collect()),
                Some(Background::Radial(center, stops)) => Background::Radial(center, stops.into_iter().map(|(at, c)| (at, c.mix(color, amount))).collect()),
                Some(Background::Conic(from, center, stops)) => Background::Conic(from, center, stops.into_iter().map(|(at, c)| (at, c.mix(color, amount))).collect()),
                // Over nothing: the color itself, as translucent as the amount.
                None => Background::Solid(color.with_alpha(color.a * amount)),
            });
        }
        if let Some(color) = self.border_color {
            s.border_color = [Some(color.resolve(theme)); 4];
        }
        if let Some(sides) = self.rare.as_ref().and_then(|rare| rare.border_sides.as_ref()) {
            for (side, color) in sides.iter().enumerate() {
                if let Some(color) = color {
                    s.border_color[side] = Some(color.resolve(theme));
                }
            }
        }
        if let Some(rare) = &self.rare {
            if let Some(shadows) = &rare.shadow {
                s.shadows.clone_from(shadows);
            }
            if rare.shrink.is_some() {
                s.shrink = rare.shrink;
            }
            if rare.basis.is_some() {
                s.basis = rare.basis;
            }
            if rare.grid_columns.is_some() {
                s.grid_columns = rare.grid_columns;
            }
            if rare.grid_rows.is_some() {
                s.grid_rows = rare.grid_rows;
            }
            let [col_start, row_start, row_span] = rare.grid_lines;
            if let Some(v) = col_start { s.grid_place.col_start = v; }
            if let Some(v) = row_start { s.grid_place.row_start = v; }
            if let Some(v) = row_span { s.grid_place.row_span = v; }
            if rare.area.is_some() { s.grid_place.area = rare.area; }
            if rare.grid_areas.is_some() { s.grid_areas = rare.grid_areas.clone(); }
            if let Some(on) = rare.lanes { s.lanes = on; }
            if let Some(on) = rare.subgrid_rows { s.subgrid_rows = on; }
            if let Some(fit) = rare.layout_fit { s.layout_fit = fit; }
            if let Some(containment) = rare.containment { s.containment = containment; }
            if let Some(on) = rare.contour_spacing { s.contour_spacing = on; }
            if let Some(n) = rare.corners { s.corners = crate::shape::exponent(n); }
            if let Some(linear) = rare.layout_linear {
                // The identity is no transform.
                s.layout_linear = (linear != craft_flat::declare::Linear::IDENTITY).then_some(linear);
            }
            if let Some(px) = rare.hit_slop { s.hit_slop = px; }
            if rare.sticky.iter().any(Option::is_some) {
                let mut sides = s.sticky.unwrap_or([None; 4]);
                for (side, inset) in sides.iter_mut().zip(rare.sticky) {
                    if inset.is_some() {
                        *side = inset;
                    }
                }
                s.sticky = Some(sides);
            }
            if let Some(lines) = rare.wrap_lines { s.wrap_lines = lines; }
            if let Some(order) = rare.order {
                s.order = order;
            }
            s.layout_edit = s.layout_edit.then(rare.layout_edit);
            s.layout_for_children = s.layout_for_children.then(rare.layout_for_children);
            for axis in 0..2 {
                if let Some(rule) = rare.gap_rules[axis] {
                    let color = rule.color.map_or_else(|| crate::theme::colors().border.resolve(theme), |color| color.resolve(theme));
                    s.gap_rules[axis] = Some(super::ResolvedRule { width: rule.width, color, inset: rule.inset, extent: rule.extent });
                }
            }
            if let Some(reading) = rare.reading_order {
                s.reading_order = reading;
            }
            if rare.translate.iter().chain(&rare.scale).any(Option::is_some) || rare.origin.is_some() || rare.rotate.is_some() {
                let mut transform = s.transform.unwrap_or_default();
                for axis in 0..2 {
                    if let Some(px) = rare.translate[axis] {
                        transform.translate[axis] = px;
                    }
                    if let Some(factor) = rare.scale[axis] {
                        transform.scale[axis] = factor;
                    }
                }
                if let Some(origin) = rare.origin {
                    transform.origin = origin;
                }
                if let Some(degrees) = rare.rotate {
                    transform.rotate = degrees;
                }
                s.transform = (transform != Transform2::default()).then_some(transform);
            }
        }
        if let Some(offset) = self.outline_offset {
            s.outline_offset = offset;
        }
        if let Some(color) = self.outline_color {
            s.outline_color = Some(color.resolve(theme));
        }
        if let Some(dashed) = self.outline_dashed {
            s.outline_dashed = dashed;
        }
        if let Some((size, leading)) = self.text_size {
            s.text.size = Some(size);
            s.text.line_height = leading.map(LineHeight::Px);
        }
        if let Some(leading) = self.leading {
            s.text.line_height = Some(leading);
        }
        if let Some(weight) = self.weight {
            s.text.weight = Some(weight);
        }
        if let Some(color) = self.text_color {
            s.text.color = Some(color.resolve(theme));
        }
        if let Some(align) = self.text_align {
            s.text.align = Some(align);
        }
        if let Some(italic) = self.italic {
            s.text.italic = Some(italic);
        }
        if let Some(decoration) = self.decoration {
            s.text.decoration = Some(decoration);
        }
        if let Some(transform) = self.transform {
            s.text.transform = Some(transform);
        }
        if let Some(tracking) = self.tracking {
            s.text.tracking = Some(tracking);
        }
        if let Some(no_wrap) = self.no_wrap {
            s.text.no_wrap = Some(no_wrap);
        }
        if let Some(rare) = &self.rare {
            let text = &rare.text;
            if text.line_clamp.is_some() { s.text.line_clamp = text.line_clamp; }
            if text.text_wrap.is_some() { s.text.wrap = text.text_wrap; }
            if text.middle.is_some() { s.text.middle = text.middle; }
            if text.fit.is_some() { s.text.fit = text.fit; }
            if let Some(font) = text.font {
                s.text.font = Some(match font {
                    FontChoice::Token(token) => crate::text::font_stack(&theme.font(token).0),
                    FontChoice::Stack(key) => key,
                });
            }
            if text.features.is_some() { s.text.features = text.features; }
            if text.stretch.is_some() { s.text.stretch = text.stretch; }
        }
        if let Some(ellipsis) = self.ellipsis {
            s.text.ellipsis = Some(ellipsis);
        }
        if let Some(pointer) = self.cursor_pointer {
            s.cursor_pointer = pointer;
        }
        if let Some(events) = self.pointer_events {
            s.pointer_events = events;
        }
        if let Some(visible) = self.visible {
            s.visible = Some(visible);
        }
    }
}
