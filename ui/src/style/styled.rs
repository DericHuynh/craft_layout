//! GPUI's `Styled` builder methods: Tailwind's names and scales as typed
//! methods (`p_4`, `w_1_2`, `mx_auto`, `rounded_lg`, `border_t_2`,
//! `shadow_md`). The box, corner, border and shadow families are generated
//! from GPUI's suffix tables; spacing suffixes are multiples of 4px, `px` is
//! 1px, `full` and `a_b` are fractions of the parent.
//!
//! Every method is `#[inline(always)]`. Each takes the element by value, and
//! at `opt-level = "z"` LLVM otherwise calls them out of line, copying the
//! element through every call. Inlined, a chain of constant styles folds into
//! the stores that build the element (see `wasm-demo`'s `probe_chain`).

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::*;

/// Typed style methods, as GPUI's `Styled`. Each call records an operation
/// in the element's [`StyleRefinement`].
pub trait Styled: Sized {
    /// The refinement the builder methods write to.
    fn style_mut(&mut self) -> &mut StyleRefinement;
    /// Apply a reusable style: `refinement`'s fields over this one's
    /// (later calls win). A design system's shared styles are plain
    /// values:
    ///
    /// ```ignore
    /// fn card() -> StyleRefinement { style().p_4().rounded_xl().border_1().bg(ColorToken::Background) }
    /// column().style(card()).gap_3()
    /// ```
    #[inline(always)]
    fn style(mut self, refinement: impl core::borrow::Borrow<StyleRefinement>) -> Self {
        self.style_mut().refine(refinement.borrow());
        self
    }

    /// A style while `condition` holds: a state (`State::Hover`), a
    /// group's or a peer's (`State::group(Card::Row, State::FocusWithin)`),
    /// a preference, a container's size, these combined, or a `bool`
    /// applied now. On a component it reaches the element the component
    /// puts in its parent, as its other styles do.
    fn when(mut self, condition: impl crate::condition::StyleWhen, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        condition.layer(self.style_mut(), f(StyleRefinement::default()));
        self
    }

    /// Style while an enabled element is under the pointer.
    #[inline(always)]
    fn hover(self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.when(crate::a11y::State::Hover, f)
    }

    /// Style while the element has focus.
    #[inline(always)]
    fn focused(self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.when(crate::a11y::State::Focus, f)
    }

    /// Style while the focus ring is visible.
    #[inline(always)]
    fn focus_visible(self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.when(crate::a11y::State::FocusVisible, f)
    }

    /// Style while a drag is in progress.
    #[inline(always)]
    fn dragging(self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.when(crate::a11y::State::Dragging, f)
    }

    /// Style while the pointer is pressed on the element.
    #[inline(always)]
    fn when_pressed(self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.when(crate::a11y::State::Pressed, f)
    }

    /// Style while the element is selected.
    #[inline(always)]
    fn when_selected(self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.when(crate::a11y::State::Selected, f)
    }

    /// Style while the element is disabled.
    #[inline(always)]
    fn when_disabled(self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.when(crate::a11y::State::Disabled, f)
    }

    /// Style while the element is checked.
    #[inline(always)]
    fn when_checked(self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.when(crate::a11y::State::Checked, f)
    }

    /// Ease the colors, opacity and paint transforms of this component,
    /// respecting the current theme and reduced-motion preference. On
    /// elements use `transition_all` or `transition(props, motion)`.
    #[inline(always)]
    fn transition(self, motion: crate::motion::Motion) -> Self { self.transition_all(motion) }

    /// Like [`Styled::transition`], also usable on elements.
    #[inline(always)]
    fn transition_all(mut self, motion: crate::motion::Motion) -> Self {
        self.style_mut().rare.get_or_insert_with(Default::default).transition = Some(motion);
        self
    }

    #[doc(hidden)]
    #[inline(always)]
    fn op(mut self, op: Op) -> Self {
        self.style_mut().push(op);
        self
    }

    /// Refine a component or element below a window width in logical pixels.
    /// The original style is restored at the breakpoint. For a parent-relative
    /// breakpoint use a container query with [`Styled::when`].
    #[inline(always)]
    fn below(self, width: impl Into<f64>, style: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.when(crate::condition::Condition::window_below(width.into() as f32), style)
    }

    /// Below 700 logical pixels, the phone range.
    #[inline(always)]
    fn mobile(self, style: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.below(700, style)
    }

    /// From 700 inclusive to 1024 exclusive, in logical pixels.
    #[inline(always)]
    fn tablet(self, style: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        use crate::condition::Condition;
        self.when(!Condition::window_below(700.0) & Condition::window_below(1024.0), style)
    }

    /// At least 1024 logical pixels wide.
    #[inline(always)]
    fn desktop(self, style: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.when(!crate::condition::Condition::window_below(1024.0), style)
    }

    /// Keep mounted but take no space on tablet and desktop.
    #[inline(always)]
    fn mobile_only(self) -> Self {
        self.when(!crate::condition::Condition::window_below(700.0), |s| s.display(Display::Hidden))
    }

    /// Width over height.
    #[inline(always)]
    fn aspect_ratio(self, ratio: f32) -> Self { self.op(Op::Aspect(Some(ratio))) }
    /// Change this element's layout rules (`LayoutDefaults`) over the ones
    /// it inherits; a full `LayoutDefaults` sets them all. They pass on to
    /// its children while `inherit` is on.
    #[inline(always)]
    fn with_layout_edits(self, edit: impl Into<crate::style::LayoutEdit>) -> Self { self.op(Op::LayoutEdit(edit.into())) }
    /// Which way rows and text run in this element and what it holds (HTML's
    /// `dir`): `Dir::Rtl` mirrors the layout (see `Dir`). A layout rule, so
    /// it passes down as the others do.
    #[inline(always)]
    fn dir(self, dir: crate::style::Dir) -> Self { self.op(Op::LayoutEdit(crate::style::LayoutEdit::new().dir(dir))) }
    /// Change the layout rules this element's children receive, for example
    /// `LayoutEdit::new().inherit(false)` so their own children start again
    /// from the window's.
    #[inline(always)]
    fn with_child_layout_edits(self, edit: impl Into<crate::style::LayoutEdit>) -> Self { self.op(Op::ChildrenLayout(edit.into())) }
    /// Read and tab through the children as laid out (`Visual`) or as listed
    /// (`Source`, the default).
    #[inline(always)]
    fn reading_order(self, reading: crate::style::ReadingOrder) -> Self { self.op(Op::ReadingOrder(reading)) }

    /// The background: a color or a gradient.
    #[inline(always)]
    fn bg(self, fill: impl Into<Fill>) -> Self { self.op(Op::Bg(Some(fill.into()))) }
    /// The text color.
    #[inline(always)]
    fn text_color(self, color: impl Into<Color>) -> Self { self.op(Op::TextColor(color.into())) }
    /// `color` mixed into the background it has here, by `amount` (0 none,
    /// 1 all): a hover that keeps whatever color the element has
    /// (`.when(State::Hover, |s| s.tint(ColorToken::Foreground, 0.06))`).
    /// Over no background, `color` at `amount`'s opacity.
    fn tint(mut self, color: impl Into<Color>, amount: f32) -> Self {
        self.style_mut().rare.get_or_insert_with(Default::default).tint = Some(crate::style::Tint::Color(color.into(), amount));
        self
    }
    /// The element's opacity, from 0 (invisible) to 1 (opaque).
    #[inline(always)]
    fn opacity(self, opacity: f32) -> Self { self.op(Op::Opacity(opacity)) }
    /// The stacking order among siblings: higher draws on top.
    #[inline(always)]
    fn z_order(self, z: i32) -> Self { self.op(Op::Z(z)) }
    /// Read by assistive technology but not drawn (React Aria's
    /// `VisuallyHidden`, CSS's "screen reader only"): one pixel, clipped
    /// and transparent, its words still in the accessibility tree.
    fn visually_hidden(self) -> Self {
        self.op(Op::Width(Length::Px(1.0))).op(Op::Height(Length::Px(1.0))).op(Op::Clip(true)).op(Op::Opacity(0.0))
    }
    /// Visually hidden until it, or something in it, has focus, then
    /// drawn as it is: a "skip to content" link (React Aria's
    /// `VisuallyHidden isFocusable`).
    fn visually_hidden_until_focus(self) -> Self {
        self.visually_hidden().when(crate::a11y::State::FocusWithin, |s| s.op(Op::Width(Length::Auto)).op(Op::Height(Length::Auto)).op(Op::Clip(false)).op(Op::Opacity(1.0)))
    }
    /// Take pointer events `px` logical pixels past the painted shape on
    /// every side (React Native's `hitSlop`): a small control's touch
    /// target grows without changing how it looks or lays out. Rounded
    /// corners grow with it, so a circular button's target stays a circle.
    /// Where targets overlap, the one painted later wins, as always.
    #[inline(always)]
    fn hit_slop(self, px: f32) -> Self { self.op(Op::HitSlop(px)) }
    /// The font weight.
    #[inline(always)]
    fn font_weight(self, weight: FontWeight) -> Self { self.op(Op::Weight(weight.0)) }
    /// The text's font families, tried in order: one family here (CSS
    /// `font-family`); `system-ui`, `sans-serif` and `monospace` are
    /// generic. Prefer [`font`](Styled::font) with a theme role.
    #[inline(always)]
    fn font_family(self, family: &str) -> Self { self.op(Op::Font(crate::style::FontChoice::Stack(crate::text::font_stack(&[family])))) }
    /// The theme's font families for `role` (`FontToken::Sans`, `Mono`).
    #[inline(always)]
    fn font(self, role: crate::theme::FontToken) -> Self { self.op(Op::Font(crate::style::FontChoice::Token(role))) }
    /// Turn an OpenType feature on (`font-feature-settings`).
    #[inline(always)]
    fn font_feature(self, feature: crate::text::FontFeature) -> Self { self.op(Op::Feature(feature.bit(), true)) }
    /// The width axis of a variable font, in percent of normal (CSS
    /// `font-stretch`, Tailwind's `font-stretch-*`): 75 condensed, 125
    /// expanded. A font without the axis keeps its width.
    #[inline(always)]
    fn font_stretch(self, percent: f32) -> Self { self.op(Op::Stretch(percent)) }
    /// At most `lines` lines of text, the last ending in an ellipsis when
    /// the text is longer (CSS `line-clamp`); the box is as tall as the
    /// lines shown. 0 removes the limit.
    #[inline(always)]
    fn line_clamp(self, lines: usize) -> Self { self.op(Op::LineClamp(lines.min(usize::from(u16::MAX)) as u16)).op(Op::Clip(true)) }
    /// Move what the element draws by `x` and `y` pixels, at paint time
    /// (CSS `translate`): layout keeps its place; hit testing and
    /// assistive technology follow the drawing.
    #[inline(always)]
    fn translate(self, x: f32, y: f32) -> Self { self.op(Op::Translate(0, x)).op(Op::Translate(1, y)) }
    /// Move what the element draws by `x` pixels, at paint time.
    #[inline(always)]
    fn translate_x(self, x: f32) -> Self { self.op(Op::Translate(0, x)) }
    /// Move what the element draws by `y` pixels, at paint time.
    #[inline(always)]
    fn translate_y(self, y: f32) -> Self { self.op(Op::Translate(1, y)) }
    /// Scale what the element draws about its origin (CSS `scale`, WPF
    /// `RenderTransform`), at paint time: layout keeps its place, so it
    /// animates without relayout. A transform with a layout counterpart
    /// says which it is: `visual_` here (see `GEOMETRY.md` §2.1).
    #[inline(always)]
    fn visual_scale(self, factor: f32) -> Self { self.op(Op::Scale(3, factor)) }
    /// Scale what the element draws horizontally, at paint time.
    #[inline(always)]
    fn visual_scale_x(self, factor: f32) -> Self { self.op(Op::Scale(1, factor)) }
    /// Scale what the element draws vertically, at paint time.
    #[inline(always)]
    fn visual_scale_y(self, factor: f32) -> Self { self.op(Op::Scale(2, factor)) }
    /// Rotate what the element draws by `degrees` clockwise about its
    /// origin (CSS `rotate`, WPF `RenderTransform`), at paint time: layout
    /// keeps its place, and hit testing follows the rotated shape.
    #[inline(always)]
    fn visual_rotate(self, degrees: f32) -> Self { self.op(Op::Rotate(degrees)) }
    /// Rotate the element's layout by `degrees` clockwise (WPF
    /// `LayoutTransform`, `GEOMETRY.md` §2): it is laid out in its own frame
    /// and takes its rotated footprint in its parent, so its neighbours make
    /// room for it. A quarter turn is exact: a 90° label takes its width as
    /// its height there, and its text wraps at the height its parent gives
    /// it. Other angles take the bounds of its rotated shape (its rounded
    /// corners held), and its `Fill` takes the largest box whose rotated
    /// bounds fit. It is drawn and hit rotated. Changing it is a layout
    /// change; `visual_rotate` is the one to animate.
    #[inline(always)]
    fn layout_rotate(self, degrees: f32) -> Self { self.op(Op::LayoutLinear(craft_flat::declare::Linear::rotation(crate::math::factor(degrees)))) }
    /// Scale the element's layout (WPF `LayoutTransform`): it is laid out
    /// at its own size and takes its scaled footprint in its parent.
    #[inline(always)]
    fn layout_scale(self, factor: f32) -> Self { self.op(Op::LayoutLinear(craft_flat::declare::Linear::scale(crate::math::factor(factor), crate::math::factor(factor)))) }
    /// `layout_scale` across only.
    #[inline(always)]
    fn layout_scale_x(self, factor: f32) -> Self { self.op(Op::LayoutLinear(craft_flat::declare::Linear::scale(crate::math::factor(factor), craft_flat::declare::Factor::ONE))) }
    /// `layout_scale` down only.
    #[inline(always)]
    fn layout_scale_y(self, factor: f32) -> Self { self.op(Op::LayoutLinear(craft_flat::declare::Linear::scale(craft_flat::declare::Factor::ONE, crate::math::factor(factor)))) }
    /// Skew the element's layout by angles from the y axis (`x_degrees`) and
    /// the x axis (`y_degrees`), as CSS `skew`, before layout.
    #[inline(always)]
    fn layout_skew(self, x_degrees: f32, y_degrees: f32) -> Self { self.op(Op::LayoutLinear(craft_flat::declare::Linear::skew(crate::math::factor(x_degrees), crate::math::factor(y_degrees)))) }
    /// The shape of the element's rounded corners, as CSS `corner-shape:
    /// superellipse(K)`: each corner is the curve `|x/r|ⁿ + |y/r|ⁿ = 1` with
    /// `n = 2^K`. `K = 1` is round (the default), 2 a squircle, 0 a bevel,
    /// larger nearly square; below 0 concave, the curve of `−K` mirrored
    /// about the box's corner: −1 a scoop (`scoop`), `−∞` a notch
    /// (`notch`). Painting, clipping, hit testing and layout's shape all
    /// read it: footprints hold its hull, corner avoidance and text that
    /// follows it read its curve, and contour spacing keeps its box.
    #[inline(always)]
    fn corner_shape(self, k: f32) -> Self { self.op(Op::Corners(libm::powf(2.0, k))) }
    /// How a layout transform fills the space its parent gives
    /// (`GEOMETRY.md` §2.3): `Fit::MaxArea` (the default, WPF's rule) takes
    /// the largest box whose transformed bounds fit; `Fit::Scale` the
    /// largest of its aspect ratio (`aspect_ratio`), so fixed-aspect content
    /// scales uniformly. Its `Fill` sizes read the box.
    #[inline(always)]
    fn layout_fit(self, fit: craft_flat::declare::Fit) -> Self { self.op(Op::LayoutFit(fit)) }
    /// Apply a linear map to the element's layout (WPF `LayoutTransform`
    /// without its offset): the general form of `layout_rotate`,
    /// `layout_scale` and `layout_skew`, applied after any before it.
    #[inline(always)]
    fn layout_transform(self, linear: craft_flat::declare::Linear) -> Self { self.op(Op::LayoutLinear(linear)) }
    /// Sticky at the top (CSS `position: sticky; top: …`): shown where it is
    /// laid out until scrolling its nearest scroll container would take its
    /// top above `inset` from the container's top, then held there while
    /// its parent is in view. A paint-time offset, as `translate` is: hit
    /// testing and the accessibility bounds follow it, layout does not.
    #[inline(always)]
    fn sticky_top(self, inset: f32) -> Self { self.op(Op::Sticky(0, inset)) }
    /// Sticky at the right (`sticky_top` on that side).
    #[inline(always)]
    fn sticky_right(self, inset: f32) -> Self { self.op(Op::Sticky(1, inset)) }
    /// Sticky at the bottom (`sticky_top` on that side).
    #[inline(always)]
    fn sticky_bottom(self, inset: f32) -> Self { self.op(Op::Sticky(2, inset)) }
    /// Sticky at the left (`sticky_top` on that side).
    #[inline(always)]
    fn sticky_left(self, inset: f32) -> Self { self.op(Op::Sticky(3, inset)) }
    /// Where the visual transforms (`visual_scale`, `visual_rotate`) are
    /// centered, as fractions of the box (CSS `transform-origin`; the
    /// center by default).
    #[inline(always)]
    fn transform_origin(self, x: f32, y: f32) -> Self { self.op(Op::Origin([x, y])) }
    /// Box shadows, as CSS `box-shadow` lists them (the first on top).
    #[inline(always)]
    fn shadows(self, shadows: impl IntoIterator<Item = Shadow>) -> Self { self.op(Op::Shadows(shadows.into_iter().collect())) }
    /// The outline's color.
    #[inline(always)]
    fn outline_color(self, color: impl Into<Color>) -> Self { self.op(Op::OutlineColor(color.into())) }
    /// The gap between the border box and the outline (`outline-offset`);
    /// negative draws it inside.
    #[inline(always)]
    fn outline_offset(self, offset: f32) -> Self { self.op(Op::OutlineOffset(offset)) }
    /// Shown or not, and how it lays out (`Display::Hidden`: no box at all).
    #[inline(always)]
    fn display(self, display: Display) -> Self { self.op(Op::Display(display)) }
    /// Drawn or not; it keeps its place either way.
    #[inline(always)]
    fn visibility(self, visibility: Visibility) -> Self { self.op(Op::Visible(visibility == Visibility::Visible)) }
    /// Its size along `axes`: pixels, a fraction of the parent
    /// (`relative`), or a `Length` such as `Length::Fit`.
    #[inline(always)]
    fn size(self, axes: Axes, length: impl Into<Length>) -> Self {
        let length = length.into();
        let s = if axes.contains(Axes::X) { self.op(Op::Width(length)) } else { self };
        if axes.contains(Axes::Y) { s.op(Op::Height(length)) } else { s }
    }
    /// Take the available space on both axes.
    #[inline(always)]
    fn fill(self) -> Self { self.size(Axes::BOTH, Length::Fill) }

    /// Size to content on both axes, without stretching to the cross axis.
    #[inline(always)]
    fn fit_content(self) -> Self {
        self.size(Axes::BOTH, Length::Fit).op(Op::Grow(0.0))
    }

    /// Take one share of the remaining space in a row or column. Also
    /// resets full-size defaults on components such as `ScrollArea` and
    /// allows their content to shrink to fit the available space.
    #[inline(always)]
    fn fill_remaining(self) -> Self { self.weight(1.0) }

    /// Like [`Styled::fill_remaining`], with a relative weight among siblings.
    #[inline(always)]
    fn weight(mut self, shares: f32) -> Self {
        let style = self.style_mut();
        style.width = Some(Length::Auto);
        style.height = Some(Length::Auto);
        style.grow = Some(shares.max(0.0));
        style.min_w.get_or_insert(Some(Length::Px(0.0)));
        style.min_h.get_or_insert(Some(Length::Px(0.0)));
        self
    }

    /// A fixed width in a row or a fixed height in a column, in logical pixels.
    #[inline(always)]
    fn fixed(self, size: f32) -> Self {
        self.op(Op::Basis(Length::Px(size.max(0.0)))).op(Op::Grow(0.0)).op(Op::Shrink(false))
    }

    /// Limit width in a row or height in a column, including when the
    /// parent changes direction. Both ends are inclusive, in logical pixels.
    #[inline(always)]
    fn constrain(self, range: core::ops::RangeInclusive<f32>) -> Self {
        let (min, max) = range.into_inner();
        let min = min.max(0.0);
        self.min_size(Axes::BOTH, Length::MainPx(min))
            .max_size(Axes::BOTH, Length::MainPx(max.max(min)))
    }

    /// Center children on both axes.
    #[inline(always)]
    fn center(self) -> Self { self.op(Op::Justify(Justify::Center)).op(Op::Items(Align::Center)) }

    /// Width in logical pixels.
    #[inline(always)]
    fn width(self, width: f32) -> Self { self.op(Op::Width(Length::Px(width))) }
    /// Height in logical pixels.
    #[inline(always)]
    fn height(self, height: f32) -> Self { self.op(Op::Height(Length::Px(height))) }
    /// Lower bound on width in logical pixels.
    #[inline(always)]
    fn min_width(self, width: f32) -> Self { self.op(Op::MinW(Some(Length::Px(width)))) }
    /// Upper bound on width in logical pixels.
    #[inline(always)]
    fn max_width(self, width: f32) -> Self { self.op(Op::MaxW(Some(Length::Px(width)))) }
    /// Lower bound on height in logical pixels.
    #[inline(always)]
    fn min_height(self, height: f32) -> Self { self.op(Op::MinH(Some(Length::Px(height)))) }
    /// Upper bound on height in logical pixels.
    #[inline(always)]
    fn max_height(self, height: f32) -> Self { self.op(Op::MaxH(Some(Length::Px(height)))) }

    /// The least size along `axes`.
    #[inline(always)]
    fn min_size(self, axes: Axes, length: impl Into<Length>) -> Self {
        let length = length.into();
        let s = if axes.contains(Axes::X) { self.op(Op::MinW(Some(length))) } else { self };
        if axes.contains(Axes::Y) { s.op(Op::MinH(Some(length))) } else { s }
    }
    /// The greatest size along `axes`.
    #[inline(always)]
    fn max_size(self, axes: Axes, length: impl Into<Length>) -> Self {
        let length = length.into();
        let s = if axes.contains(Axes::X) { self.op(Op::MaxW(Some(length))) } else { self };
        if axes.contains(Axes::Y) { s.op(Op::MaxH(Some(length))) } else { s }
    }
    /// The space inside its border on `sides`, in pixels
    /// (`padding(Sides::X, space(3.0))`).
    #[inline(always)]
    fn padding(self, sides: Sides, px: impl Into<Px>) -> Self { self.op(Op::Padding(sides.0, px.into().0)) }
    /// Its border's width on `sides`, in pixels.
    #[inline(always)]
    fn border(self, sides: Sides, width: impl Into<Px>) -> Self { self.op(Op::BorderWidth(sides.0, width.into().0)) }
    /// Its border's color on `sides`.
    #[inline(always)]
    fn border_color(self, sides: Sides, color: impl Into<Color>) -> Self { self.op(Op::BorderColor(sides.0, color.into())) }
    /// How its border is drawn.
    #[inline(always)]
    fn border_style(self, style: BorderStyle) -> Self { self.op(Op::Dashed(style == BorderStyle::Dashed)) }
    /// The radius of `corners`: pixels, the theme's, or concentric with the
    /// parent's.
    #[inline(always)]
    fn radius(self, corners: Corners, radius: impl Into<Radius>) -> Self {
        match radius.into() {
            Radius::Px(px) => self.op(Op::Radius(corners.0, px)),
            Radius::Theme => self.op(Op::ThemeRadius(corners.0)),
            Radius::Concentric => self.op(Op::ConcentricRadius(corners.0)),
        }
    }
    /// Whether it clips what overflows it (CSS `overflow: hidden`).
    #[inline(always)]
    fn clip(self, clip: bool) -> Self { self.op(Op::Clip(clip)) }
    /// The pointer's shape over it.
    #[inline(always)]
    fn cursor(self, cursor: Cursor) -> Self { self.op(Op::Cursor(cursor == Cursor::Pointer)) }
    /// Whether it takes pointer events (`false`: they pass to what is
    /// underneath).
    #[inline(always)]
    fn pointer_events(self, on: bool) -> Self { self.op(Op::PointerEvents(on)) }
    /// How its content keeps off its rounded corners.
    #[inline(always)]
    fn containment(self, containment: craft_flat::declare::Containment) -> Self { self.op(Op::Containment(containment)) }
    /// Its text's size, in pixels; the line height stays the font's.
    #[inline(always)]
    fn font_size(self, size: impl Into<Px>) -> Self { self.op(Op::TextSize(size.into().0, None)) }
    /// Its text's line height: pixels, or a multiple of the font size
    /// (`relative(1.5)`).
    #[inline(always)]
    fn line_height(self, height: impl Into<LineHeight>) -> Self { self.op(Op::Leading(height.into())) }
    /// Upright or italic text.
    #[inline(always)]
    fn font_style(self, style: FontStyle) -> Self { self.op(Op::Italic(style == FontStyle::Italic)) }
    /// A line under or through its text.
    #[inline(always)]
    fn text_decoration(self, decoration: Decoration) -> Self { self.op(Op::Decoration(decoration)) }
    /// Its text in upper, lower or title case.
    #[inline(always)]
    fn text_transform(self, transform: Transform) -> Self { self.op(Op::Transform(transform)) }
    /// Extra space between letters, in ems (`-0.025` is Tailwind's tight).
    #[inline(always)]
    fn letter_spacing(self, em: f32) -> Self { self.op(Op::Tracking(em)) }
    /// Which edge its lines align to.
    #[inline(always)]
    fn text_align(self, align: TextAlign) -> Self { self.op(Op::TextAlign(align)) }
    /// How its lines break (CSS `text-wrap-style`: greedy, balanced,
    /// pretty).
    #[inline(always)]
    fn text_wrap_style(self, wrap: crate::text::TextWrap) -> Self { self.op(Op::TextWrap(wrap)) }
    /// Whether its text wraps at its edge.
    #[inline(always)]
    fn white_space(self, white_space: WhiteSpace) -> Self { self.op(Op::NoWrap(white_space == WhiteSpace::NoWrap)) }
    /// What its text shows where it is cut.
    #[inline(always)]
    fn text_overflow(self, overflow: TextOverflow) -> Self {
        self.op(Op::Ellipsis(overflow != TextOverflow::Clip)).op(Op::Middle(overflow == TextOverflow::EllipsisMiddle))
    }
    /// Whether its text shrinks to fit its box on one line.
    #[inline(always)]
    fn fit_text(self, fit: bool) -> Self { self.op(Op::Fit(fit)) }
    /// Its outline's width on `sides`, in pixels.
    #[inline(always)]
    fn outline_width(self, sides: Sides, width: impl Into<Px>) -> Self { self.op(Op::OutlineWidth(sides.0, width.into().0)) }
    /// How its outline is drawn.
    #[inline(always)]
    fn outline_style(self, style: BorderStyle) -> Self { self.op(Op::OutlineDashed(style == BorderStyle::Dashed)) }
}



impl Styled for StyleRefinement {
    #[inline(always)]
    fn style_mut(&mut self) -> &mut StyleRefinement {
        self
    }
}

// A refinement (a condition's, a look's) is applied to whatever element it
// is given, so it takes every container's parameters; an element's own
// builder takes only its arrangement's.
impl SequenceStyle for StyleRefinement {}
impl GridStyle for StyleRefinement {}
impl ContainerStyle for StyleRefinement {}



/// A sequence container's own parameters (`row`, `column`, `sequence`): its
/// direction, line wrapping and how it shares free space along a line.
/// Only a sequence reads them, so only a sequence has them
/// (`docs/history/LAYOUT.md` §2.3): `grid().flex_wrap()` does not compile.
pub trait SequenceStyle: Styled {

    /// Along `axis`: a row (`Axis::X`) or a column (`Axis::Y`).
    #[inline(always)]
    fn axis(self, axis: craft_flat::declare::Axis) -> Self {
        self.op(Op::Direction(match axis { craft_flat::declare::Axis::X => Direction::Row, craft_flat::declare::Axis::Y => Direction::Column }, false))
    }
    /// How a wrap's last line is arranged when lines come before it
    /// (`LastLine::Start` keeps an incomplete last row of a centered or
    /// spread wrap at the start, like a grid's).
    #[inline(always)]
    fn wrap_last_line(self, last: craft_flat::declare::LastLine) -> Self { self.op(Op::WrapLines(crate::style::WrapLines { last_line: last, ..crate::style::WrapLines::DEFAULT })) }
    /// Its children's horizontal alignment, whatever its direction: in a
    /// row along it, in a column across it (`justify_*` and `items_*`
    /// follow the direction instead; the CSS WG lists flexbox alignment
    /// relative to `flex-flow` among its mistakes).
    #[inline(always)]
    fn align_x(self, align: crate::style::Align) -> Self { self.op(Op::AlignAxis(0, align)) }
    /// Its children's vertical alignment, whatever its direction.
    #[inline(always)]
    fn align_y(self, align: crate::style::Align) -> Self { self.op(Op::AlignAxis(1, align)) }
    /// The way its children run, reversed or not.
    #[inline(always)]
    fn direction(self, direction: Direction, reversed: bool) -> Self { self.op(Op::Direction(direction, reversed)) }
    /// Whether its children wrap onto more lines.
    #[inline(always)]
    fn wrap_children(self, wrap: bool) -> Self { self.op(Op::Wrap(wrap)) }
    /// How its children share the free space along a line.
    #[inline(always)]
    fn justify_content(self, justify: Justify) -> Self { self.op(Op::Justify(justify)) }
    /// Whether the gaps between its children are measured between their
    /// shapes rather than their boxes.
    #[inline(always)]
    fn contour_gaps(self, on: bool) -> Self { self.op(Op::ContourSpacing(on)) }
}

/// A grid container's own parameters: its columns, lanes and named areas.
pub trait GridStyle: Styled {

    /// The grid's columns, as one track list: a count of equal columns
    /// (`grid_cols(3)`), or a `GridTemplate` (`list` of `Track::px`/`fr`/
    /// `minmax`, `repeat`, `auto_fill`, `auto_fit`, `subgrid`). A `Track::fr`
    /// shrinks to nothing rather than to its content, unlike CSS's `1fr`.
    #[inline(always)]
    fn grid_cols(self, columns: impl Into<craft_flat::declare::GridTemplate>) -> Self { self.op(Op::GridColumns(columns.into().columns())) }
    /// The grid's rows, sized from its height as its columns are from its
    /// width: `Track::px`, `fr` and `minmax` (CSS `grid-template-rows`). In a
    /// grid sized by its content each `fr` row is as tall as its tallest
    /// item per `fr`. Without it the rows share the grid evenly.
    #[inline(always)]
    #[track_caller]
    fn grid_rows(self, rows: &[craft_flat::declare::Track]) -> Self {
        match craft_flat::declare::GridTracks::new(rows) {
            Some(rows) => self.op(Op::GridRows(rows)),
            None => {
                crate::log::warn_here(alloc::format!("grid_rows takes 1 to {} tracks", craft_flat::declare::MAX_GRID_TRACKS));
                self
            }
        }
    }

    /// This grid's named areas: items name the one they fill (`.area(key)`).
    /// Without `grid_cols`, the grid takes the template's columns.
    #[inline(always)]
    fn grid_areas(self, areas: crate::style::GridAreas) -> Self { self.op(Op::GridAreas(alloc::sync::Arc::new(areas))) }
    /// Whether its rows pack as lanes (masonry).
    #[inline(always)]
    fn lanes(self, on: bool) -> Self { self.op(Op::Lanes(on)) }
    /// Whether its rows are its parent grid's.
    #[inline(always)]
    fn subgrid_rows(self, on: bool) -> Self { self.op(Op::SubgridRows(on)) }
}

/// Parameters every container with lines of items has: the gaps between
/// them, the lines drawn in those gaps, and where the items sit across a
/// line by default (a sequence's cross axis, a grid cell's vertical).
pub trait ContainerStyle: Styled {
    /// Lines in the gaps between columns (vertical lines): in a grid, along
    /// its tracks; in a row, between its items.
    #[inline(always)]
    fn column_rules(self, rule: crate::style::GapRule) -> Self { self.op(Op::GapRule(0, rule)) }
    /// Lines in the gaps between rows (horizontal lines).
    #[inline(always)]
    fn row_rules(self, rule: crate::style::GapRule) -> Self { self.op(Op::GapRule(1, rule)) }
    /// The space between its children along `axes`, in pixels.
    #[inline(always)]
    /// The room between its children on `axes`: a length (`px(12.0)`), or
    /// a spacing token (`SpaceToken::Md`) that the element's theme
    /// resolves, so a subtree's theme respaces it in place.
    fn gap(self, axes: Axes, space: impl Into<Spacing>) -> Self {
        match space.into() {
            Spacing::Px(px) => self.op(Op::Gap(axes.0, px)),
            Spacing::Token(token) => self.op(Op::GapToken(axes.0, token)),
        }
    }
    /// How its children align across the line.
    #[inline(always)]
    fn align_items(self, align: Align) -> Self { self.op(Op::Items(align)) }
}

/// An item under construction: what a parent says about one child, typed
/// by the parent's arrangement (`view::arrange`'s items; an element takes
/// the same properties as styles, `.child(search.flex_1())`). Each call
/// records an operation in the item's refinement.
pub trait ItemOps: Sized {
    #[doc(hidden)]
    fn item_op(self, op: Op) -> Self;
}

/// Margins around an item: in a sequence or a grid they space it from its
/// neighbors; out of flow (`.overlay`) they move it from its insets, as CSS
/// moves an absolutely positioned box.
pub trait Margins: ItemOps {
    /// The space around it on `sides`: pixels, or `MarginValue::Auto`.
    #[inline(always)]
    fn margin(self, sides: Sides, margin: impl Into<MarginValue>) -> Self { self.item_op(Op::Margin(sides.0, margin.into())) }
}

/// Insets of an item out of flow (`.overlay`): where its sides sit in the
/// parent's padding box.
pub trait Insets: ItemOps {
    /// Its distance from the parent's edge on `sides`: pixels, a fraction
    /// of the parent (`relative`), or `InsetValue::Auto`.
    #[inline(always)]
    fn inset(self, sides: Sides, inset: impl Into<InsetValue>) -> Self { self.item_op(Op::Inset(sides.0, inset.into())) }
    /// Centered on its inset along `axes` (it moves back by half its size).
    #[inline(always)]
    fn center_anchor(self, axes: Axes) -> Self {
        let s = if axes.contains(Axes::X) { self.item_op(Op::CenterAnchor(0)) } else { self };
        if axes.contains(Axes::Y) { s.item_op(Op::CenterAnchor(1)) } else { s }
    }
}

/// How a sequence's item grows into the free space along it or shrinks
/// when the line overflows.
pub trait Grows: ItemOps {
    /// Grow with `weight` into the free space along the sequence, against
    /// the other growing items (`grow(1.0)` is `flex_1`).
    #[inline(always)]
    fn grow(self, weight: f32) -> Self { self.item_op(Op::Grow(weight)) }
    /// The item's size along its parent's main axis before it grows or
    /// shrinks, over its width or height there. A growing item takes at
    /// least its basis.
    #[inline(always)]
    fn flex_basis(self, basis: impl Into<Length>) -> Self { self.item_op(Op::Basis(basis.into())) }
    /// Whether it shrinks with its line.
    #[inline(always)]
    fn shrink(self, shrink: bool) -> Self { self.item_op(Op::Shrink(shrink)) }
}

/// Where an item sits across its line (a sequence) or its cell (a grid,
/// vertically), over the container's `items_*`.
pub trait Aligns: ItemOps {
    /// Where it sits across its line or cell (`Align::Center` is `self_center`).
    #[inline(always)]
    fn align(self, align: Align) -> Self { self.item_op(Op::SelfAlign(Some(align))) }
}

/// The cells a grid item covers.
pub trait Spans: ItemOps {
    /// The columns and rows it covers.
    #[inline(always)]
    fn span(self, columns: u16, rows: u16) -> Self { self.item_op(Op::ColSpan(columns)).item_op(Op::GridLine(2, rows)) }
    /// Columns a grid item spans (Tailwind's `col-span-n`).
    #[inline(always)]
    fn col_span(self, span: u16) -> Self { self.item_op(Op::ColSpan(span)) }

    /// Rows a grid item spans (Tailwind's `row-span-n`).
    #[inline(always)]
    fn row_span(self, span: u16) -> Self { self.item_op(Op::GridLine(2, span)) }

    /// The column line a grid item starts at, from 1 (`col-start-n`). With
    /// `row_start` too it takes that cell before the auto-placed items,
    /// which fill around it; alone it is auto-placed down that column, as
    /// CSS places it.
    #[inline(always)]
    fn col_start(self, line: u16) -> Self { self.item_op(Op::GridLine(0, line)) }

    /// The row line a grid item starts at, from 1 (`row-start-n`); alone,
    /// the item is auto-placed along that row.
    #[inline(always)]
    fn row_start(self, line: u16) -> Self { self.item_op(Op::GridLine(1, line)) }

    /// The cell a grid item starts at, both lines from 1.
    #[inline(always)]
    fn grid_cell(self, col: u16, row: u16) -> Self { self.item_op(Op::GridLine(0, col)).item_op(Op::GridLine(1, row)) }
}

/// Where an item goes among its siblings for layout and paint.
pub trait Orders: ItemOps {
    /// Lay the element out (and paint it) at `order` among its siblings,
    /// ties in source order (CSS `order`). It is still read and tabbed to in
    /// source order unless the parent sets `reading_order(Visual)`.
    #[inline(always)]
    fn order(self, order: i32) -> Self { self.item_op(Op::Order(order)) }
}

// Every styled builder (an element, a component, a refinement) takes its
// item properties directly: `div().flex_1().mx_auto()`. They are style like
// the rest; the parent's arrangement reads the ones it has.
impl<T: Styled> ItemOps for T {
    #[inline(always)]
    fn item_op(self, op: Op) -> Self { Styled::op(self, op) }
}
impl<T: Styled> Margins for T {}
impl<T: Styled> Insets for T {}
impl<T: Styled> Grows for T {}
impl<T: Styled> Aligns for T {}
impl<T: Styled> Spans for T {}
impl<T: Styled> Orders for T {}
