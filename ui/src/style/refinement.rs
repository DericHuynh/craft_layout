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

/// A color: a fixed value or a theme token resolved against the current
/// theme, so a theme switch restyles every element that uses it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Color {
    Fixed(Rgba),
    Token(u16, f32),
}

impl Color {
    /// The color with its alpha multiplied by `opacity`, as GPUI's
    /// `Hsla::opacity`.
    pub fn opacity(self, opacity: f32) -> Color {
        match self {
            Color::Fixed(color) => Color::Fixed(color.with_alpha(opacity)),
            Color::Token(id, alpha) => Color::Token(id, alpha * opacity),
        }
    }

    pub fn resolve(self, theme: &Theme) -> Rgba {
        match self {
            Color::Fixed(color) => color,
            Color::Token(id, alpha) => theme.token(id).with_alpha(alpha),
        }
    }

    fn is_token(&self) -> bool {
        matches!(self, Color::Token(..))
    }
}

impl From<Rgba> for Color {
    fn from(color: Rgba) -> Self {
        Color::Fixed(color)
    }
}

/// A fill: a color or a linear gradient.
#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    Color(Color),
    /// The angle in degrees (CSS convention: 90 is left to right) and the
    /// color stops.
    Linear(f32, Vec<(f32, Color)>),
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

/// A font weight, as GPUI's `FontWeight`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontWeight(pub u16);

impl FontWeight {
    pub const THIN: FontWeight = FontWeight(100);
    pub const EXTRA_LIGHT: FontWeight = FontWeight(200);
    pub const LIGHT: FontWeight = FontWeight(300);
    pub const NORMAL: FontWeight = FontWeight(400);
    pub const MEDIUM: FontWeight = FontWeight(500);
    pub const SEMIBOLD: FontWeight = FontWeight(600);
    pub const BOLD: FontWeight = FontWeight(700);
    pub const EXTRA_BOLD: FontWeight = FontWeight(800);
    pub const BLACK: FontWeight = FontWeight(900);
}

/// The value of an inset side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InsetValue {
    Auto,
    Px(f32),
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
    GridCols(u16),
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
    Justify(Justify),
    Items(Align),
    SelfAlign(Option<Align>),
    Grow(f32),
    Z(i32),
    Bg(Option<Fill>),
    BorderWidth(u8, f32),
    BorderColor(Color),
    Dashed(bool),
    Radius(u8, f32),
    ThemeRadius(u8),
    Shadow(Option<Shadow>),
    Ring(f32),
    RingColor(Color),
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
    Cursor(bool),
    PointerEvents(bool),
    Visible(bool),
}

/// A corner radius: pixels or the theme's radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CornerRadius {
    Px(f32),
    Theme,
}

/// The style an element's builder set, as GPUI's `StyleRefinement`: one
/// optional value per property. Builder methods store into these fields
/// directly; nothing is allocated except gradient stops.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StyleRefinement {
    pub display: Option<Display>,
    pub direction: Option<(Direction, bool)>,
    pub wrap: Option<bool>,
    pub grid_cols: Option<u16>,
    pub col_span: Option<u16>,
    pub position: Option<Position>,
    pub inset: [Option<InsetValue>; 4],
    pub center_anchor: [bool; 2],
    pub width: Option<Length>,
    pub height: Option<Length>,
    pub min_w: Option<Option<Length>>,
    pub min_h: Option<Option<Length>>,
    pub max_w: Option<Option<Length>>,
    pub max_h: Option<Option<Length>>,
    pub aspect: Option<Option<f32>>,
    pub padding: [Option<f32>; 4],
    pub margin: [Option<MarginValue>; 4],
    pub gap: [Option<f32>; 2],
    pub justify: Option<Justify>,
    pub items: Option<Align>,
    pub self_align: Option<Option<Align>>,
    pub grow: Option<f32>,
    pub z: Option<i32>,
    pub bg: Option<Option<Fill>>,
    pub border: [Option<f32>; 4],
    pub border_color: Option<Color>,
    pub dashed: Option<bool>,
    pub radius: [Option<CornerRadius>; 4],
    pub shadow: Option<Option<Shadow>>,
    pub ring: Option<f32>,
    pub ring_color: Option<Color>,
    pub opacity: Option<f32>,
    pub clip: Option<bool>,
    pub text_size: Option<(f32, Option<f32>)>,
    pub leading: Option<LineHeight>,
    pub weight: Option<u16>,
    pub text_color: Option<Color>,
    pub text_align: Option<TextAlign>,
    pub italic: Option<bool>,
    pub decoration: Option<Decoration>,
    pub transform: Option<Transform>,
    pub tracking: Option<f32>,
    pub nowrap: Option<bool>,
    pub ellipsis: Option<bool>,
    pub cursor_pointer: Option<bool>,
    pub pointer_events: Option<bool>,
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
            Op::GridCols(cols) => self.grid_cols = Some(cols),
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
                if mask & 1 != 0 {
                    self.gap[0] = Some(value);
                }
                if mask & 2 != 0 {
                    self.gap[1] = Some(value);
                }
            }
            Op::Justify(justify) => self.justify = Some(justify),
            Op::Items(align) => self.items = Some(align),
            Op::SelfAlign(align) => self.self_align = Some(align),
            Op::Grow(grow) => self.grow = Some(grow),
            Op::Z(z) => self.z = Some(z),
            Op::Bg(fill) => self.bg = Some(fill),
            Op::BorderWidth(mask, value) => sides(mask, &mut self.border, value),
            Op::BorderColor(color) => self.border_color = Some(color),
            Op::Dashed(dashed) => self.dashed = Some(dashed),
            Op::Radius(mask, value) => corners(mask, &mut self.radius, CornerRadius::Px(value)),
            Op::ThemeRadius(mask) => corners(mask, &mut self.radius, CornerRadius::Theme),
            Op::Shadow(shadow) => self.shadow = Some(shadow),
            Op::Ring(width) => self.ring = Some(width),
            Op::RingColor(color) => self.ring_color = Some(color),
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
            Op::NoWrap(nowrap) => self.nowrap = Some(nowrap),
            Op::Ellipsis(ellipsis) => self.ellipsis = Some(ellipsis),
            Op::Cursor(pointer) => self.cursor_pointer = Some(pointer),
            Op::PointerEvents(events) => self.pointer_events = Some(events),
            Op::Visible(visible) => self.visible = Some(visible),
        }
    }

    /// Override this refinement with every property `other` sets.
    pub fn refine(&mut self, other: &StyleRefinement) {
        overlay!(self, other; display, direction, wrap, grid_cols, col_span, position, width, height, min_w, min_h, max_w, max_h, aspect,
            justify, items, self_align, grow, z, bg, border_color, dashed, shadow, ring, ring_color, opacity, clip, weight, text_color,
            text_align, italic, decoration, transform, tracking, nowrap, ellipsis, cursor_pointer, pointer_events, visible);
        overlay_array!(self, other; inset, padding, margin, gap, border, radius);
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

    pub fn is_empty(&self) -> bool {
        *self == StyleRefinement::default()
    }

    pub(crate) fn uses_theme(&self) -> bool {
        let token = |color: &Option<Color>| color.is_some_and(|color| color.is_token());
        let fill = match &self.bg {
            Some(Some(Fill::Color(color))) => color.is_token(),
            Some(Some(Fill::Linear(_, stops))) => stops.iter().any(|(_, color)| color.is_token()),
            _ => false,
        };
        fill || token(&self.border_color)
            || token(&self.ring_color)
            || token(&self.text_color)
            || self.radius.iter().any(|radius| *radius == Some(CornerRadius::Theme))
    }

    /// Set every property this refinement sets on `style`.
    pub(crate) fn apply(&self, s: &mut Style, theme: &Theme) {
        macro_rules! set {
            ($($field:ident),*) => { $(if let Some(value) = self.$field { s.$field = value; })* };
        }
        set!(display, wrap, grid_cols, col_span, position, width, height, min_w, min_h, max_w, max_h, aspect, justify, items, self_align, grow, z, dashed, opacity, clip);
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
            if let Some(value) = self.radius[index] {
                s.radius[index] = match value {
                    CornerRadius::Px(px) => px,
                    CornerRadius::Theme => theme.radius,
                };
            }
        }
        s.center_anchor[0] |= self.center_anchor[0];
        s.center_anchor[1] |= self.center_anchor[1];
        for axis in 0..2 {
            if let Some(gap) = self.gap[axis] {
                s.gap[axis] = gap;
            }
        }
        if let Some(fill) = &self.bg {
            s.bg = fill.as_ref().map(|fill| match fill {
                Fill::Color(color) => Background::Solid(color.resolve(theme)),
                Fill::Linear(angle, stops) => Background::Linear(*angle, stops.iter().map(|(at, color)| (*at, color.resolve(theme))).collect()),
            });
        }
        if let Some(color) = self.border_color {
            s.border_color = Some(color.resolve(theme));
        }
        if let Some(shadow) = self.shadow {
            s.shadow = shadow;
        }
        if let Some(ring) = self.ring {
            s.ring = ring;
        }
        if let Some(color) = self.ring_color {
            s.ring_color = Some(color.resolve(theme));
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
        if let Some(nowrap) = self.nowrap {
            s.text.nowrap = Some(nowrap);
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
            s.visible = visible;
        }
    }
}
