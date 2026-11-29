//! Styles, built with GPUI's [`Styled`] methods, which take Tailwind's names
//! and scales (`.flex().gap_4().p_2().rounded_lg()`).
//!
//! An element's computed [`Style`] is the default style refined by the
//! operations its builder recorded ([`StyleRefinement`]). Layout fields
//! become [`craft_layout::LayoutParams`]; the rest are painted.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
pub mod palette;
mod refinement;
mod styled;

pub use refinement::{Color, Fill, FontWeight, InsetValue, StyleRefinement, linear_gradient};
pub(crate) use refinement::{ALL, B, BL, BR, L, R, T, TL, TR};
#[doc(hidden)]
pub use refinement::Op;
pub use styled::{Styled, StyledExt};

use craft_layout::{Anchor, Arrange, Axis, ChildrenLayout, LayoutParams, MainAxisCellSize, Margin, Pos, Size, TextContent, Xy};

/// A color with straight alpha, channels in `0..=1`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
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

/// A color from `0xRRGGBBAA`, as GPUI's `rgba`.
pub const fn rgba(hex: u32) -> Rgba {
    let color = rgb(hex >> 8);
    Rgba { a: (hex & 0xff) as f32 / 255.0, ..color }
}

impl Rgba {
    pub const WHITE: Rgba = rgb(0xffffff);
    pub const BLACK: Rgba = rgb(0x000000);
    pub const TRANSPARENT: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

    pub fn with_alpha(self, a: f32) -> Rgba {
        Rgba { a: self.a * a, ..self }
    }

    /// `#rrggbb` for the color channels.
    pub fn hex(&self) -> String {
        let channel = |v: f32| crate::math::round(v.clamp(0.0, 1.0) * 255.0) as u8;
        format!("#{:02x}{:02x}{:02x}", channel(self.r), channel(self.g), channel(self.b))
    }
}

/// A length on one axis.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Length {
    /// Sized by the parent's layout: stretched or fitted to content.
    #[default]
    Auto,
    Px(f32),
    /// A fraction of the parent.
    Frac(f32),
    /// The window's extent.
    Screen,
    /// The content's extent.
    Fit,
}

/// A length in logical pixels, as GPUI's `px`.
pub const fn px(value: f32) -> Length {
    Length::Px(value)
}

/// A fraction of the parent, as GPUI's `relative`.
pub const fn relative(fraction: f32) -> Length {
    Length::Frac(fraction)
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Display {
    #[default]
    Block,
    Flex,
    Grid,
    Hidden,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Direction {
    #[default]
    Row,
    Column,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Justify {
    #[default]
    Start,
    End,
    Center,
    Between,
    Around,
    Evenly,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Align {
    #[default]
    Stretch,
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Position {
    #[default]
    Static,
    Relative,
    Absolute,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Inset {
    Px(f32),
    Frac(f32),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MarginValue {
    Px(f32),
    Auto,
}

impl Default for MarginValue {
    fn default() -> Self {
        MarginValue::Px(0.0)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Decoration {
    None,
    Underline,
    LineThrough,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Transform {
    None,
    Upper,
    Lower,
    Capitalize,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum LineHeight {
    /// A multiple of the font size.
    Relative(f32),
    Px(f32),
}

/// A drop shadow: its offset, blur and opacity.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shadow {
    pub y: f32,
    pub blur: f32,
    pub alpha: f32,
}

/// Inherited text properties. `None` inherits from the parent.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct TextStyle {
    pub size: Option<f32>,
    pub line_height: Option<LineHeight>,
    pub weight: Option<u16>,
    pub color: Option<Rgba>,
    pub align: Option<TextAlign>,
    pub italic: Option<bool>,
    pub decoration: Option<Decoration>,
    pub transform: Option<Transform>,
    /// Letter spacing in em.
    pub tracking: Option<f32>,
    pub nowrap: Option<bool>,
    pub ellipsis: Option<bool>,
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
            nowrap: self.nowrap.unwrap_or(parent.nowrap),
            ellipsis: self.ellipsis.unwrap_or(parent.ellipsis),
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
    pub size: f32,
    pub line_height: f32,
    pub weight: u16,
    pub color: Rgba,
    pub align: TextAlign,
    pub italic: bool,
    pub decoration: Decoration,
    pub transform: Transform,
    pub tracking: f32,
    pub nowrap: bool,
    pub ellipsis: bool,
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
            nowrap: false,
            ellipsis: false,
        }
    }
}

/// An element's computed style.
#[derive(Clone, PartialEq, Debug)]
pub struct Style {
    pub display: Display,
    pub direction: Direction,
    pub reverse: bool,
    pub wrap: bool,
    pub grid_cols: u16,
    pub col_span: u16,
    pub position: Position,
    /// Top, right, bottom, left.
    pub inset: [Option<Inset>; 4],
    /// `-translate-x-1/2` and `-translate-y-1/2`: anchor at the center.
    pub center_anchor: [bool; 2],
    pub width: Length,
    pub height: Length,
    pub min_w: Option<Length>,
    pub min_h: Option<Length>,
    pub max_w: Option<Length>,
    pub max_h: Option<Length>,
    /// Width over height.
    pub aspect: Option<f32>,
    /// Top, right, bottom, left.
    pub padding: [f32; 4],
    pub margin: [MarginValue; 4],
    /// Column gap and row gap.
    pub gap: [f32; 2],
    pub justify: Justify,
    pub items: Align,
    pub self_align: Option<Align>,
    pub grow: f32,
    pub z: i32,
    pub bg: Option<Background>,
    pub border: [f32; 4],
    pub border_color: Option<Rgba>,
    pub dashed: bool,
    /// Top-left, top-right, bottom-right, bottom-left.
    pub radius: [f32; 4],
    pub shadow: Option<Shadow>,
    pub ring: f32,
    pub ring_color: Option<Rgba>,
    pub opacity: f32,
    pub clip: bool,
    pub text: TextStyle,
    pub cursor_pointer: bool,
    pub pointer_events: bool,
    /// `invisible()`: laid out but not painted or hit.
    pub visible: bool,
}

/// A resolved fill.
#[derive(Clone, Debug, PartialEq)]
pub enum Background {
    Solid(Rgba),
    /// A CSS linear gradient: its angle in degrees and its color stops.
    Linear(f32, Vec<(f32, Rgba)>),
}

impl Default for Style {
    fn default() -> Self {
        Self {
            display: Display::Block,
            direction: Direction::Row,
            reverse: false,
            wrap: false,
            grid_cols: 1,
            col_span: 1,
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
            items: Align::Stretch,
            self_align: None,
            grow: 0.0,
            z: 0,
            bg: None,
            border: [0.0; 4],
            border_color: None,
            dashed: false,
            radius: [0.0; 4],
            shadow: None,
            ring: 0.0,
            ring_color: None,
            opacity: 1.0,
            clip: false,
            text: TextStyle::default(),
            cursor_pointer: false,
            pointer_events: true,
            visible: true,
        }
    }
}

impl Style {
    /// Whether this element's children are laid out along `axis`.
    fn main_axis(&self) -> Option<Axis> {
        match self.display {
            Display::Flex => Some(match self.direction {
                Direction::Row => Axis::X,
                Direction::Column => Axis::Y,
            }),
            Display::Block | Display::Hidden => Some(Axis::Y),
            Display::Grid => None,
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

pub(crate) struct ParamsContext {
    pub kind: NodeKind,
    pub viewport: Xy<f32>,
    /// Hidden by a boundary, such as a `loading` boundary showing its fallback.
    pub hidden: bool,
    pub nowrap: bool,
    /// Whether the parent's size on each axis comes from its content. A
    /// stretched child of such a parent keeps its content size as a minimum,
    /// so the parent takes the widest child's size and every child stretches
    /// to it, as CSS stretch does in a shrink-to-fit box.
    pub parent_fit: [bool; 2],
}

/// Whether `params` sizes its node from content on `axis`.
pub(crate) fn content_sized(params: &LayoutParams, axis: Axis) -> bool {
    params.size[axis] == Size::FitContent || (params.size[axis] == Size::Fill && params.min_size[axis] == Some(Size::FitContent))
}

fn size_of(length: Length, viewport: f32) -> Option<Size> {
    match length {
        Length::Auto => None,
        Length::Px(value) => Some(Size::Pixels(value)),
        Length::Frac(fraction) => Some(Size::Frac(fraction)),
        Length::Screen => Some(Size::Pixels(viewport)),
        Length::Fit => Some(Size::FitContent),
    }
}

fn margin_of(value: MarginValue) -> Margin {
    match value {
        MarginValue::Px(value) => Margin::px(value).unwrap_or(Margin::ZERO),
        MarginValue::Auto => Margin::AUTO,
    }
}

/// The craft layout parameters for an element with `style` under a parent
/// with `parent` (`None` under the window).
pub(crate) fn layout_params(style: &Style, parent: Option<&Style>, context: &ParamsContext) -> LayoutParams {
    let mut params = LayoutParams::DEFAULT;
    if context.kind == NodeKind::Anchor {
        params.disabled = true;
        params.size = Xy::new(Size::Pixels(0.0), Size::Pixels(0.0));
        return params;
    }
    params.disabled = context.hidden || style.display == Display::Hidden;
    let gap = Xy::new(style.gap[0], style.gap[1]);
    let arrange = match style.justify {
        Justify::Start => Arrange::Start,
        Justify::End => Arrange::End,
        Justify::Center => Arrange::Center,
        Justify::Between => Arrange::SpaceBetween,
        Justify::Around => Arrange::SpaceAround,
        Justify::Evenly => Arrange::SpaceEvenly,
    };
    params.children_layout = match (style.display, style.main_axis()) {
        (Display::Grid, _) => ChildrenLayout::Grid {
            columns: MainAxisCellSize::Count(u32::from(style.grid_cols.max(1))),
            spacing_x: gap.x,
            spacing_y: gap.y,
            main_axis: Axis::X,
            backfill: false,
        },
        (Display::Flex, Some(axis)) if style.wrap => {
            ChildrenLayout::Wrap { axis, arrange, spacing: gap[axis], line_spacing: gap[axis.other()] }
        }
        (_, Some(axis)) => ChildrenLayout::Stack { axis, arrange, spacing: gap[axis] },
        (_, None) => ChildrenLayout::Free,
    };
    if style.reverse
        && let Some(axis) = style.main_axis()
    {
        params.children_origin_flipped[axis] = true;
    }
    let [top, right, bottom, left] = style.padding;
    let [border_top, border_right, border_bottom, border_left] = style.border;
    params.padding = Xy::new([left + border_left, right + border_right], [top + border_top, bottom + border_bottom]);
    let [margin_top, margin_right, margin_bottom, margin_left] = style.margin;

    if context.kind == NodeKind::Body {
        params.size = Xy::new(Size::Fill, Size::Fill);
        params.position = Xy::new(Pos::Start, Pos::Start);
        params.anchor = Xy::new(Anchor::Start, Anchor::Start);
        return params;
    }

    let absolute = style.position == Position::Absolute;
    params.free_placement = absolute;
    params.text = match context.kind {
        NodeKind::Text if context.nowrap => TextContent::Fixed,
        NodeKind::Text => TextContent::Wrapping,
        _ => TextContent::None,
    };
    if style.grow > 0.0 {
        params.fill_weight = style.grow;
    }
    params.grid_span = Xy::new(style.col_span.max(1), 1);

    // Margins apply in flow. `mx-auto` in a block centers instead, since
    // block children here are laid out as a vertical stack.
    let auto_x = margin_left == MarginValue::Auto && margin_right == MarginValue::Auto;
    params.margin = Xy::new(
        if auto_x { [Margin::ZERO; 2] } else { [margin_of(margin_left), margin_of(margin_right)] },
        [margin_of(margin_top), margin_of(margin_bottom)],
    );

    let parent_main = parent.and_then(Style::main_axis);
    let parent_grid = parent.is_some_and(|parent| parent.display == Display::Grid);
    let alignment = style.self_align.unwrap_or_else(|| parent.map_or(Align::Stretch, |parent| parent.items));
    let lengths = Xy::new(style.width, style.height);
    for axis in [Axis::X, Axis::Y] {
        let explicit = size_of(lengths[axis], context.viewport[axis]);
        params.size[axis] = explicit.unwrap_or_else(|| {
            if absolute {
                let (start, end) = if axis == Axis::X { (style.inset[3], style.inset[1]) } else { (style.inset[0], style.inset[2]) };
                return if start.is_some() && end.is_some() { Size::Fill } else { Size::FitContent };
            }
            if parent_grid {
                return Size::Fill;
            }
            match parent_main {
                Some(main) if main == axis => {
                    if style.grow > 0.0 { Size::Fill } else { Size::FitContent }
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
        params.min_size[axis] = min.and_then(|length| size_of(length, context.viewport[axis]));
        params.max_size[axis] = max.and_then(|length| size_of(length, context.viewport[axis]));
        // An auto-width item of a row shrinks to fit, down to nothing (CSS
        // `flex-shrink: 1` without the `min-width: auto` floor people work
        // around with `min-w-0`): its content width, capped by its share of
        // the row. Text then wraps instead of overflowing. Columns keep their
        // items' content heights, so text never overlaps.
        if explicit.is_none() && !absolute && !parent_grid && style.grow == 0.0 && params.max_size[axis].is_none()
            && parent_main == Some(axis) && axis == Axis::X && !(parent.is_some_and(|parent| parent.wrap))
        {
            params.max_size[axis] = Some(Size::Fill);
        }
        let stretched = explicit.is_none() && params.size[axis] == Size::Fill && style.grow == 0.0 && !absolute;
        // A stretched child of a content-sized parent: its content counts
        // toward the parent's size, and it then takes exactly the parent's
        // inner size (content, held between Fill and Fill), as CSS stretch
        // does in a shrink-to-fit box. Its content is no floor, so a parent
        // that shrinks takes it along and its text wraps.
        if stretched && context.parent_fit[if axis == Axis::X { 0 } else { 1 }] && params.min_size[axis].is_none()
            && params.max_size[axis].is_none()
        {
            params.size[axis] = Size::FitContent;
            params.min_size[axis] = Some(Size::Fill);
            params.max_size[axis] = Some(Size::Fill);
        }
    }
    if let Some(ratio) = style.aspect {
        // The auto axis follows the other one.
        if style.height == Length::Auto {
            params.size.y = Size::AspectRatio(ratio);
        } else if style.width == Length::Auto {
            params.size.x = Size::AspectRatio(ratio);
        }
    }

    params.position = Xy::new(Pos::Start, Pos::Start);
    params.anchor = Xy::new(Anchor::Start, Anchor::Start);
    if absolute {
        for axis in [Axis::X, Axis::Y] {
            let (start, end) = if axis == Axis::X { (style.inset[3], style.inset[1]) } else { (style.inset[0], style.inset[2]) };
            let center = style.center_anchor[if axis == Axis::X { 0 } else { 1 }];
            let (position, anchor) = match (start, end) {
                (Some(Inset::Px(value)), _) => (Pos::Pixels(value), Anchor::Start),
                (Some(Inset::Frac(fraction)), _) => (Pos::Frac(fraction), Anchor::Start),
                // From the far side, as CSS `right` and `bottom`.
                (None, Some(Inset::Px(value))) => (Pos::PixelsFromEnd(value), Anchor::End),
                (None, Some(Inset::Frac(fraction))) => (Pos::Frac(1.0 - fraction), Anchor::End),
                (None, None) => (Pos::Start, Anchor::Start),
            };
            params.position[axis] = position;
            params.anchor[axis] = if center { Anchor::Center } else { anchor };
        }
    } else if let Some(main) = parent_main {
        let cross = main.other();
        params.position[cross] = match alignment {
            Align::Start | Align::Stretch => Pos::Start,
            Align::Center => Pos::Center,
            Align::End => Pos::End,
        };
        params.anchor[cross] = match alignment {
            Align::Start | Align::Stretch => Anchor::Start,
            Align::Center => Anchor::Center,
            Align::End => Anchor::End,
        };
        if auto_x && cross == Axis::X {
            params.position.x = Pos::Center;
            params.anchor.x = Anchor::Center;
        }
    }
    params
}
