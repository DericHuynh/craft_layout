//! Tailwind's names (the `tailwind` feature), as GPUI's `Styled`: `p_4`,
//! `w_1_2`, `mx_auto`, `rounded_lg`, `border_t_2`, `shadow_md`. Each sets
//! what one call to the style core sets (`p_4` is
//! `padding(Sides::ALL, space(4.0))`). Spacing suffixes are multiples of
//! 4 px, `px` is 1 px, `full` and `a_b` are fractions of the parent.
//!
//! The sizing, padding, corner, border, gap, margin and inset families
//! (each trait's `@generated` region) come from one table,
//! `tests/style_table.rs`: edit the table, not the region. Its tests
//! check the regions are current and that every helper sets what its core
//! call sets.
//!
//! Every method is `#[inline(always)]`: each takes the element by value,
//! and at `opt-level = "z"` a chain of constant styles then folds into the
//! stores that build the element.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::*;

/// Tailwind's names for an element's own style.
pub trait Tailwind: Styled {

    /// Remove the element from layout. Use [`Self::invisible`] to reserve its space.
    #[inline(always)]
    fn hidden(self) -> Self { self.op(Op::Display(Display::Hidden)) }
    /// Restore drawing after [`Self::invisible`]. The display mode stays unchanged.
    #[inline(always)]
    fn visible(self) -> Self { self.op(Op::Visible(true)) }
    /// Hide the element while keeping its space in layout.
    #[inline(always)]
    fn invisible(self) -> Self { self.op(Op::Visible(false)) }
    /// Never narrower than the content's longest word, here and in what it
    /// contains (CSS `min-width: min-content`).
    #[inline(always)]
    fn min_w_content(self) -> Self { self.op(Op::MinW(Some(Length::MinContent))) }
    /// Set a square aspect ratio.
    #[inline(always)]
    fn aspect_square(self) -> Self { self.op(Op::Aspect(Some(1.0))) }
    /// Set the width to height ratio to 16∶9.
    #[inline(always)]
    fn aspect_video(self) -> Self { self.op(Op::Aspect(Some(16.0 / 9.0))) }
    /// Clear the background fill.
    #[inline(always)]
    fn bg_none(self) -> Self { self.op(Op::Bg(None)) }
    /// Draw the border with dashes.
    #[inline(always)]
    fn border_dashed(self) -> Self { self.op(Op::Dashed(true)) }
    /// Clip content that extends outside the element on either axis.
    #[inline(always)]
    fn overflow_hidden(self) -> Self { self.op(Op::Clip(true)) }
    /// Alias of [`Self::overflow_hidden`]. Clipping currently applies to both axes.
    #[inline(always)]
    fn overflow_x_hidden(self) -> Self { self.op(Op::Clip(true)) }
    /// Alias of [`Self::overflow_hidden`]. Clipping currently applies to both axes.
    #[inline(always)]
    fn overflow_y_hidden(self) -> Self { self.op(Op::Clip(true)) }

    /// Show a pointing hand over the element.
    #[inline(always)]
    fn cursor_pointer(self) -> Self { self.op(Op::Cursor(true)) }
    /// Clear the pointing hand and let the host choose the default cursor.
    #[inline(always)]
    fn cursor_default(self) -> Self { self.op(Op::Cursor(false)) }
    /// Tailwind's `cursor-text` currently behaves like [`Self::cursor_default`].
    #[inline(always)]
    fn cursor_text(self) -> Self { self.op(Op::Cursor(false)) }
    /// Tailwind's `cursor-move` currently behaves like [`Self::cursor_default`].
    #[inline(always)]
    fn cursor_move(self) -> Self { self.op(Op::Cursor(false)) }
    /// Tailwind's `cursor-not-allowed` currently behaves like [`Self::cursor_default`].
    #[inline(always)]
    fn cursor_not_allowed(self) -> Self { self.op(Op::Cursor(false)) }
    /// Tailwind's `cursor-grab` currently behaves like [`Self::cursor_default`].
    #[inline(always)]
    fn cursor_grab(self) -> Self { self.op(Op::Cursor(false)) }
    /// Tailwind's `cursor-col-resize` currently behaves like [`Self::cursor_default`].
    #[inline(always)]
    fn cursor_col_resize(self) -> Self { self.op(Op::Cursor(false)) }
    /// Tailwind's `cursor-row-resize` currently behaves like [`Self::cursor_default`].
    #[inline(always)]
    fn cursor_row_resize(self) -> Self { self.op(Op::Cursor(false)) }
    /// Let pointer events pass through to what is underneath.
    #[inline(always)]
    fn pointer_events_none(self) -> Self { self.op(Op::PointerEvents(false)) }
    /// Set the font size in logical pixels and use the font's line height.
    #[inline(always)]
    fn text_size(self, px: impl Into<Px>) -> Self { self.font_size(px) }
    /// Set 12 px text with a 16 px line height.
    #[inline(always)]
    fn text_xs(self) -> Self { self.op(Op::TextSize(12.0, Some(16.0))) }
    /// Set 14 px text with a 20 px line height.
    #[inline(always)]
    fn text_sm(self) -> Self { self.op(Op::TextSize(14.0, Some(20.0))) }
    /// Set 16 px text with a 24 px line height.
    #[inline(always)]
    fn text_base(self) -> Self { self.op(Op::TextSize(16.0, Some(24.0))) }
    /// Set 18 px text with a 28 px line height.
    #[inline(always)]
    fn text_lg(self) -> Self { self.op(Op::TextSize(18.0, Some(28.0))) }
    /// Set 20 px text with a 28 px line height.
    #[inline(always)]
    fn text_xl(self) -> Self { self.op(Op::TextSize(20.0, Some(28.0))) }
    /// Set 24 px text with a 32 px line height.
    #[inline(always)]
    fn text_2xl(self) -> Self { self.op(Op::TextSize(24.0, Some(32.0))) }
    /// Set 30 px text with a 36 px line height.
    #[inline(always)]
    fn text_3xl(self) -> Self { self.op(Op::TextSize(30.0, Some(36.0))) }
    /// The theme's sans-serif families (Tailwind's `font-sans`).
    #[inline(always)]
    fn font_sans(self) -> Self { self.font(crate::theme::FontToken::Sans) }
    /// The theme's monospace families (Tailwind's `font-mono`).
    #[inline(always)]
    fn font_mono(self) -> Self { self.font(crate::theme::FontToken::Mono) }
    /// Figures of one width, for columns of numbers (Tailwind's `tabular-nums`).
    #[inline(always)]
    fn tabular_nums(self) -> Self { self.font_feature(crate::text::FontFeature::TabularNums) }
    /// Figures of their own widths (`proportional-nums`).
    #[inline(always)]
    fn proportional_nums(self) -> Self { self.font_feature(crate::text::FontFeature::ProportionalNums) }
    /// Figures as tall as capitals (`lining-nums`).
    #[inline(always)]
    fn lining_nums(self) -> Self { self.font_feature(crate::text::FontFeature::LiningNums) }
    /// Figures for running text (`oldstyle-nums`).
    #[inline(always)]
    fn oldstyle_nums(self) -> Self { self.font_feature(crate::text::FontFeature::OldstyleNums) }
    /// A slashed zero (`slashed-zero`).
    #[inline(always)]
    fn slashed_zero(self) -> Self { self.font_feature(crate::text::FontFeature::SlashedZero) }
    /// Ordinal markers (`ordinal`).
    #[inline(always)]
    fn ordinal(self) -> Self { self.font_feature(crate::text::FontFeature::Ordinal) }
    /// Fractions (`diagonal-fractions`).
    #[inline(always)]
    fn diagonal_fractions(self) -> Self { self.font_feature(crate::text::FontFeature::DiagonalFractions) }
    /// Every numeric feature off (`normal-nums`).
    #[inline(always)]
    fn normal_nums(self) -> Self {
        use crate::text::FontFeature as F;
        let bits = [F::TabularNums, F::ProportionalNums, F::LiningNums, F::OldstyleNums, F::SlashedZero, F::Ordinal, F::DiagonalFractions].iter().fold(0, |b, f| b | f.bit());
        self.op(Op::Feature(bits, false))
    }
    /// Lowercase as small capitals (CSS `font-variant-caps: small-caps`).
    #[inline(always)]
    fn small_caps(self) -> Self { self.font_feature(crate::text::FontFeature::SmallCaps) }
    /// Request italic text.
    #[inline(always)]
    fn italic(self) -> Self { self.op(Op::Italic(true)) }
    /// Request upright text.
    #[inline(always)]
    fn not_italic(self) -> Self { self.op(Op::Italic(false)) }
    /// Draw a line beneath the text.
    #[inline(always)]
    fn underline(self) -> Self { self.op(Op::Decoration(Decoration::Underline)) }
    /// Strike through the text.
    #[inline(always)]
    fn line_through(self) -> Self { self.op(Op::Decoration(Decoration::LineThrough)) }
    /// Remove the underline or strikethrough.
    #[inline(always)]
    fn text_decoration_none(self) -> Self { self.op(Op::Decoration(Decoration::None)) }
    /// Align text to the left in left-to-right layouts and to the right in right-to-left layouts.
    #[inline(always)]
    fn text_left(self) -> Self { self.op(Op::TextAlign(TextAlign::Left)) }
    /// Center each line of text horizontally.
    #[inline(always)]
    fn text_center(self) -> Self { self.op(Op::TextAlign(TextAlign::Center)) }
    /// Align text to the right in left-to-right layouts and to the left in right-to-left layouts.
    #[inline(always)]
    fn text_right(self) -> Self { self.op(Op::TextAlign(TextAlign::Right)) }
    /// Lines as full as they go (the default; Tailwind's `text-wrap`).
    ///
    /// Wrapping is one setting, `text_wrap` / `text_balance` /
    /// `text_pretty` / `text_no_wrap`, the last call winning: not part of
    /// whitespace handling (the CSS WG lists `white-space` carrying line
    /// wrapping, and a separate `overflow-wrap`, among its mistakes).
    #[inline(always)]
    fn text_wrap(self) -> Self { self.op(Op::NoWrap(false)).op(Op::TextWrap(crate::text::TextWrap::Greedy)) }
    /// One line, never wrapped (Tailwind's `text-nowrap`).
    #[inline(always)]
    fn text_no_wrap(self) -> Self { self.op(Op::NoWrap(true)) }
    /// Mark clipped text with an ellipsis. Use [`Self::truncate`] to also force a single line.
    #[inline(always)]
    fn text_ellipsis(self) -> Self { self.op(Op::Ellipsis(true)) }
    /// A single line, cut with an ellipsis.
    #[inline(always)]
    fn truncate(self) -> Self { self.op(Op::NoWrap(true)).op(Op::Ellipsis(true)).op(Op::Clip(true)) }
    /// Wrapped lines of about equal width (CSS `text-wrap: balance`,
    /// Tailwind's `text-balance`), for headings: the narrowest wrap that
    /// keeps the line count. The box keeps its size.
    #[inline(always)]
    fn text_balance(self) -> Self { self.op(Op::NoWrap(false)).op(Op::TextWrap(crate::text::TextWrap::Balance)) }
    /// No short last line (CSS `text-wrap: pretty`, Tailwind's
    /// `text-pretty`): words move down while the line count holds.
    #[inline(always)]
    fn text_pretty(self) -> Self { self.op(Op::NoWrap(false)).op(Op::TextWrap(crate::text::TextWrap::Pretty)) }
    /// One line that keeps its start and its end around an ellipsis, for
    /// paths and file names (`…/src/main.rs`). Text with right-to-left runs
    /// is cut at its end.
    #[inline(always)]
    fn truncate_middle(self) -> Self { self.op(Op::NoWrap(true)).op(Op::Ellipsis(true)).op(Op::Middle(true)).op(Op::Clip(true)) }
    /// The font shrinks so the text fits its box on one line (never grows
    /// past its size): for numbers and labels in fixed-width tiles.
    #[inline(always)]
    fn text_fit(self) -> Self { self.op(Op::Fit(true)) }

    /// Debugging hooks of GPUI; no effect.
    #[inline(always)]
    fn debug(self) -> Self { self }
    /// GPUI compatibility hook for debugging descendants. Leaves the style unchanged.
    #[inline(always)]
    fn debug_below(self) -> Self { self }

    /// As wide as its content (`Length::Fit`): not stretched across a column;
    /// along a row it shrinks as an auto width does.
    #[inline(always)]
    fn w_fit(self) -> Self { self.op(Op::Width(Length::Fit)) }
    /// As tall as its content (`Length::Fit`): not stretched across a row.
    #[inline(always)]
    fn h_fit(self) -> Self { self.op(Op::Height(Length::Fit)) }
    /// As wide as its parent gives it (`Length::Fill`): stretched across a
    /// column whatever its `items_*`.
    #[inline(always)]
    fn w_fill(self) -> Self { self.op(Op::Width(Length::Fill)) }
    /// As tall as its parent gives it (`Length::Fill`): stretched across a
    /// row whatever its `items_*` (a vertical rule in a centered row).
    #[inline(always)]
    fn h_fill(self) -> Self { self.op(Op::Height(Length::Fill)) }
    /// Sets the width.
    #[inline(always)]
    fn w(self, length: impl Into<Length>) -> Self { self.size(Axes::X, length) }
    /// CSS `width: clamp(lo, preferred, hi)`: `preferred`, held between
    /// the two (the engine's minimum and maximum widths).
    #[inline(always)]
    fn w_clamp(self, lo: impl Into<Length>, preferred: impl Into<Length>, hi: impl Into<Length>) -> Self { self.size(Axes::X, preferred).min_size(Axes::X, lo).max_size(Axes::X, hi) }
    /// CSS `width: min(a, b)`: `a`, never wider than `b`.
    #[inline(always)]
    fn w_min_of(self, a: impl Into<Length>, b: impl Into<Length>) -> Self { self.size(Axes::X, a).max_size(Axes::X, b) }
    /// CSS `width: max(a, b)`: `a`, never narrower than `b`.
    #[inline(always)]
    fn w_max_of(self, a: impl Into<Length>, b: impl Into<Length>) -> Self { self.size(Axes::X, a).min_size(Axes::X, b) }
    /// Sets the height.
    #[inline(always)]
    fn h(self, length: impl Into<Length>) -> Self { self.size(Axes::Y, length) }
    /// CSS `height: clamp(lo, preferred, hi)`.
    #[inline(always)]
    fn h_clamp(self, lo: impl Into<Length>, preferred: impl Into<Length>, hi: impl Into<Length>) -> Self { self.size(Axes::Y, preferred).min_size(Axes::Y, lo).max_size(Axes::Y, hi) }
    /// CSS `height: min(a, b)`.
    #[inline(always)]
    fn h_min_of(self, a: impl Into<Length>, b: impl Into<Length>) -> Self { self.size(Axes::Y, a).max_size(Axes::Y, b) }
    /// CSS `height: max(a, b)`.
    #[inline(always)]
    fn h_max_of(self, a: impl Into<Length>, b: impl Into<Length>) -> Self { self.size(Axes::Y, a).min_size(Axes::Y, b) }
    /// Sets the minimum width.
    #[inline(always)]
    fn min_w(self, length: impl Into<Length>) -> Self { self.min_size(Axes::X, length) }
    /// Sets the minimum height.
    #[inline(always)]
    fn min_h(self, length: impl Into<Length>) -> Self { self.min_size(Axes::Y, length) }
    /// Sets the maximum width.
    #[inline(always)]
    fn max_w(self, length: impl Into<Length>) -> Self { self.max_size(Axes::X, length) }
    /// Sets the maximum height.
    #[inline(always)]
    fn max_h(self, length: impl Into<Length>) -> Self { self.max_size(Axes::Y, length) }
    /// Sets the padding.
    #[inline(always)]
    fn p(self, px: impl Into<Px>) -> Self { self.padding(Sides::ALL, px) }
    /// Sets the top padding.
    #[inline(always)]
    fn pt(self, px: impl Into<Px>) -> Self { self.padding(Sides::TOP, px) }
    /// Sets the bottom padding.
    #[inline(always)]
    fn pb(self, px: impl Into<Px>) -> Self { self.padding(Sides::BOTTOM, px) }
    /// Sets the left padding.
    #[inline(always)]
    fn pl(self, px: impl Into<Px>) -> Self { self.padding(Sides::LEFT, px) }
    /// Sets the right padding.
    #[inline(always)]
    fn pr(self, px: impl Into<Px>) -> Self { self.padding(Sides::RIGHT, px) }
    /// Sets the horizontal padding.
    #[inline(always)]
    fn px(self, px: impl Into<Px>) -> Self { self.padding(Sides::X, px) }
    /// Sets the vertical padding.
    #[inline(always)]
    fn py(self, px: impl Into<Px>) -> Self { self.padding(Sides::Y, px) }
    /// Corners concentric with the nearest rounded ancestor's: each the
    /// ancestor's radius less this element's distance in from that corner
    /// (`R − max(dx, dy)`, `shape::concentric`), so an image inside a card
    /// with 24 px corners and 8 px of padding gets 16 px corners, and
    /// follows when either changes. A corner far from the ancestor's is
    /// square. Painting only: layout is unchanged.
    #[inline(always)]
    fn rounded_concentric(self) -> Self { self.op(Op::ConcentricRadius(TL | TR | BR | BL)) }
    /// Every corner radius.
    #[inline(always)]
    fn rounded(self, px: impl Into<Px>) -> Self { self.radius(Corners::ALL, Radius::Px(px.into().0)) }
    /// A 1px border, as GPUI's `border_t_1`.
    #[inline(always)]
    fn border_t(self, px: impl Into<Px>) -> Self { self.border(Sides::TOP, px) }
    /// A 1px border, as GPUI's `border_b_1`.
    #[inline(always)]
    fn border_b(self, px: impl Into<Px>) -> Self { self.border(Sides::BOTTOM, px) }
    /// A 1px border, as GPUI's `border_l_1`.
    #[inline(always)]
    fn border_l(self, px: impl Into<Px>) -> Self { self.border(Sides::LEFT, px) }
    /// A 1px border, as GPUI's `border_r_1`.
    #[inline(always)]
    fn border_r(self, px: impl Into<Px>) -> Self { self.border(Sides::RIGHT, px) }
    /// A 1px border, as GPUI's `border_x_1`.
    #[inline(always)]
    fn border_x(self, px: impl Into<Px>) -> Self { self.border(Sides::X, px) }
    /// A 1px border, as GPUI's `border_y_1`.
    #[inline(always)]
    fn border_y(self, px: impl Into<Px>) -> Self { self.border(Sides::Y, px) }
    /// Cast a 5% black shadow 1 px down with a 2 px blur.
    #[inline(always)]
    fn shadow_2xs(self) -> Self { self.op(Op::Shadows(vec![Shadow::drop(1.0, 2.0, 0.05)])) }
    /// Cast a 5% black shadow 1 px down with a 2 px blur.
    #[inline(always)]
    fn shadow_xs(self) -> Self { self.op(Op::Shadows(vec![Shadow::drop(1.0, 2.0, 0.05)])) }
    /// Cast a 10% black shadow 1 px down with a 3 px blur.
    #[inline(always)]
    fn shadow_sm(self) -> Self { self.op(Op::Shadows(vec![Shadow::drop(1.0, 3.0, 0.1)])) }
    /// Cast a 10% black shadow 4 px down with a 6 px blur.
    #[inline(always)]
    fn shadow_md(self) -> Self { self.op(Op::Shadows(vec![Shadow::drop(4.0, 6.0, 0.1)])) }
    /// Cast a 10% black shadow 10 px down with a 15 px blur.
    #[inline(always)]
    fn shadow_lg(self) -> Self { self.op(Op::Shadows(vec![Shadow::drop(10.0, 15.0, 0.1)])) }
    /// Cast a 10% black shadow 20 px down with a 25 px blur.
    #[inline(always)]
    fn shadow_xl(self) -> Self { self.op(Op::Shadows(vec![Shadow::drop(20.0, 25.0, 0.1)])) }
    /// Cast a 25% black shadow 25 px down with a 50 px blur.
    #[inline(always)]
    fn shadow_2xl(self) -> Self { self.op(Op::Shadows(vec![Shadow::drop(25.0, 50.0, 0.25)])) }
    /// Remove all box shadows.
    #[inline(always)]
    fn shadow_none(self) -> Self { self.op(Op::Shadows(Vec::new())) }
    /// Scooped corners: `corner_shape(-1.0)`, a quarter circle cut from each
    /// rounded corner.
    #[inline(always)]
    fn scoop(self) -> Self { self.op(Op::Corners(0.5)) }
    /// Notched corners: `corner_shape(f32::NEG_INFINITY)`, each rounded
    /// corner's square cut out.
    #[inline(always)]
    fn notch(self) -> Self { self.op(Op::Corners(0.0)) }
    /// Squircle corners: `corner_shape(2.0)`, a superellipse of exponent 4.
    #[inline(always)]
    fn squircle(self) -> Self { self.op(Op::Corners(4.0)) }
    /// Keep the element's children off its rounded corners (`GEOMETRY.md`
    /// §4): each side's inset is at least what its corners need, so the
    /// content box's corners lie inside the rounded shape, and a
    /// content-sized element grows just enough to hold its content. Padding
    /// wider than a corner needs is kept. The kit's panels do this.
    ///
    /// Each axis reads the element's declared size on the other to bound
    /// its corners: give a pill a fixed height (`h_8`), or its ends read half
    /// its width and grow with its label. A round element sized by its
    /// content takes each axis from its own content; `aspect_square` keeps
    /// it a circle. Rows or images that should run to the edges want
    /// `overflow_hidden` instead: this rule keeps their boxes off the curve.
    #[inline(always)]
    fn avoid_corners(self) -> Self { self.op(Op::Containment(craft_flat::declare::Containment::AvoidCorners)) }
    /// `avoid_corners`, item by item (`GEOMETRY.md` §4): in a row or
    /// column, only the first and last items clear the corners in full; the
    /// others take only what the rounded edge reaches past the first and
    /// last gaps, so a list's middle rows keep their width. In a grid, cell
    /// by cell: its tracks keep the whole-box insets, and an item on an
    /// edge track reaches past its cell toward that edge as far as the
    /// corners allow at its distance from them (where the grid's
    /// declarations fix how many tracks lie beyond it).
    #[inline(always)]
    fn avoid_corners_by_item(self) -> Self { self.op(Op::Containment(craft_flat::declare::Containment::AvoidCornersPerItem)) }
    /// Flow the element's text along its outline (`GEOMETRY.md` §6): each
    /// line takes the width its rounded shape leaves over the line's band,
    /// starting at the shape's edge, so text in a round badge reads as a
    /// round block. Its lines break greedily (`craft_flat::declare::shaped_lines`,
    /// verified); rows the shape leaves no room on are skipped, as is a row
    /// too narrow for the next word when a later row holds it, and lines
    /// past the shape take the full width. Text starts at the top: a block
    /// with more lines than the shape holds runs past it. Give it a definite
    /// height: a content-sized one is measured with box-wide lines.
    #[inline(always)]
    fn follow_shape(self) -> Self { self.op(Op::Containment(craft_flat::declare::Containment::FollowShape)) }
    /// `follow_shape`, with the text block centred down the shape: it starts
    /// on the row that keeps every line inside the shape with the most even
    /// room above and below, as a round sticker or badge sets its words. A
    /// block too long for the shape starts at the top, as `follow_shape`;
    /// with `text_ellipsis` either ends inside the shape, its last line cut
    /// with an ellipsis.
    #[inline(always)]
    fn follow_shape_center(self) -> Self { self.op(Op::Containment(craft_flat::declare::Containment::FollowShapeCenter)) }
    /// A color for the top border only (`border-t-color`).
    #[inline(always)]
    fn border_t_color(self, color: impl Into<Color>) -> Self { self.op(Op::BorderColor(T, color.into())) }
    /// Set the color of the right border only.
    #[inline(always)]
    fn border_r_color(self, color: impl Into<Color>) -> Self { self.op(Op::BorderColor(R, color.into())) }
    /// Set the color of the bottom border only.
    #[inline(always)]
    fn border_b_color(self, color: impl Into<Color>) -> Self { self.op(Op::BorderColor(B, color.into())) }
    /// Set the color of the left border only.
    #[inline(always)]
    fn border_l_color(self, color: impl Into<Color>) -> Self { self.op(Op::BorderColor(L, color.into())) }
    /// Request a font weight of 100 (thin).
    #[inline(always)]
    fn font_thin(self) -> Self { self.font_weight(FontWeight::THIN) }
    /// Request a font weight of 300 (light).
    #[inline(always)]
    fn font_light(self) -> Self { self.font_weight(FontWeight::LIGHT) }
    /// Request a font weight of 400 (normal).
    #[inline(always)]
    fn font_normal(self) -> Self { self.font_weight(FontWeight::NORMAL) }
    /// Request a font weight of 500 (medium).
    #[inline(always)]
    fn font_medium(self) -> Self { self.font_weight(FontWeight::MEDIUM) }
    /// Request a font weight of 600 (semibold).
    #[inline(always)]
    fn font_semibold(self) -> Self { self.font_weight(FontWeight::SEMIBOLD) }
    /// Request a font weight of 700 (bold).
    #[inline(always)]
    fn font_bold(self) -> Self { self.font_weight(FontWeight::BOLD) }
    /// Request a font weight of 800 (extrabold).
    #[inline(always)]
    fn font_extrabold(self) -> Self { self.font_weight(FontWeight::EXTRA_BOLD) }
    /// Set 36 px text with a 40 px line height.
    #[inline(always)]
    fn text_4xl(self) -> Self { self.op(Op::TextSize(36.0, Some(40.0))) }
    /// Set 48 px text with a 48 px line height.
    #[inline(always)]
    fn text_5xl(self) -> Self { self.op(Op::TextSize(48.0, Some(48.0))) }
    /// Set 60 px text with a 60 px line height.
    #[inline(always)]
    fn text_6xl(self) -> Self { self.op(Op::TextSize(60.0, Some(60.0))) }
    /// Display the text in uppercase.
    #[inline(always)]
    fn uppercase(self) -> Self { self.op(Op::Transform(Transform::Upper)) }
    /// Display the text in lowercase.
    #[inline(always)]
    fn lowercase(self) -> Self { self.op(Op::Transform(Transform::Lower)) }
    /// Uppercase the first character of each space-separated word.
    #[inline(always)]
    fn capitalize(self) -> Self { self.op(Op::Transform(Transform::Capitalize)) }
    /// Set letter spacing to -0.025 em.
    #[inline(always)]
    fn tracking_tight(self) -> Self { self.op(Op::Tracking(-0.025)) }
    /// Set letter spacing to 0.025 em.
    #[inline(always)]
    fn tracking_wide(self) -> Self { self.op(Op::Tracking(0.025)) }
    /// Set letter spacing to 0.05 em.
    #[inline(always)]
    fn tracking_wider(self) -> Self { self.op(Op::Tracking(0.05)) }
    /// Match the line height to the font size.
    #[inline(always)]
    fn leading_none(self) -> Self { self.op(Op::Leading(LineHeight::Relative(1.0))) }
    /// Set the line height to 1.25 times the font size.
    #[inline(always)]
    fn leading_tight(self) -> Self { self.op(Op::Leading(LineHeight::Relative(1.25))) }
    /// Set the line height to 1.375 times the font size.
    #[inline(always)]
    fn leading_snug(self) -> Self { self.op(Op::Leading(LineHeight::Relative(1.375))) }
    /// Set the line height to 1.5 times the font size.
    #[inline(always)]
    fn leading_normal(self) -> Self { self.op(Op::Leading(LineHeight::Relative(1.5))) }
    /// Set the line height to 1.625 times the font size.
    #[inline(always)]
    fn leading_relaxed(self) -> Self { self.op(Op::Leading(LineHeight::Relative(1.625))) }
    /// A ring right outside the border, as Tailwind's `ring-{width}`: an
    /// outline on every side with no offset.
    #[inline(always)]
    fn ring(self, width: f32, color: impl Into<Color>) -> Self { self.op(Op::OutlineWidth(ALL, width)).op(Op::OutlineOffset(0.0)).op(Op::OutlineColor(color.into())) }
    /// An outline on every side, as CSS `outline: {width} solid {color}`.
    /// It is drawn outside the border box and takes no room.
    #[inline(always)]
    fn outline(self, width: f32, color: impl Into<Color>) -> Self { self.op(Op::OutlineWidth(ALL, width)).op(Op::OutlineColor(color.into())) }
    /// The outline's width on the top only, like `border-t`.
    #[inline(always)]
    fn outline_t(self, width: f32) -> Self { self.op(Op::OutlineWidth(T, width)) }
    /// Set the right outline width in logical pixels.
    #[inline(always)]
    fn outline_r(self, width: f32) -> Self { self.op(Op::OutlineWidth(R, width)) }
    /// Set the bottom outline width in logical pixels.
    #[inline(always)]
    fn outline_b(self, width: f32) -> Self { self.op(Op::OutlineWidth(B, width)) }
    /// Set the left outline width in logical pixels.
    #[inline(always)]
    fn outline_l(self, width: f32) -> Self { self.op(Op::OutlineWidth(L, width)) }
    /// Left and right.
    #[inline(always)]
    fn outline_x(self, width: f32) -> Self { self.op(Op::OutlineWidth(L | R, width)) }
    /// Top and bottom.
    #[inline(always)]
    fn outline_y(self, width: f32) -> Self { self.op(Op::OutlineWidth(T | B, width)) }
    /// No outline on any side.
    #[inline(always)]
    fn outline_none(self) -> Self { self.op(Op::OutlineWidth(ALL, 0.0)) }
    /// Draw the outline with dashes.
    #[inline(always)]
    fn outline_dashed(self) -> Self { self.op(Op::OutlineDashed(true)) }
    /// The popover surface of GPUI-Kit: popover colors, border, radius and shadow.
    #[inline(always)]
    fn popover_style(self) -> Self {
        let colors = crate::theme::colors();
        self.bg(colors.popover).text_color(colors.popover_foreground).border_1().border_color(crate::style::Sides::ALL, colors.border).rounded_theme().shadow_lg()
    }
    // @generated begin: from tests/style_table.rs, `STYLE_TABLE_WRITE=1 cargo test --test style_table`
    /// Width: 0 px.
    #[inline(always)]
    fn w_0(self) -> Self { self.op(Op::Width(Length::Px(0.0))) }
    /// Width: 1 px.
    #[inline(always)]
    fn w_px(self) -> Self { self.op(Op::Width(Length::Px(1.0))) }
    /// Width: 2 px.
    #[inline(always)]
    fn w_0p5(self) -> Self { self.op(Op::Width(Length::Px(2.0))) }
    /// Width: 4 px.
    #[inline(always)]
    fn w_1(self) -> Self { self.op(Op::Width(Length::Px(4.0))) }
    /// Width: 6 px.
    #[inline(always)]
    fn w_1p5(self) -> Self { self.op(Op::Width(Length::Px(6.0))) }
    /// Width: 8 px.
    #[inline(always)]
    fn w_2(self) -> Self { self.op(Op::Width(Length::Px(8.0))) }
    /// Width: 10 px.
    #[inline(always)]
    fn w_2p5(self) -> Self { self.op(Op::Width(Length::Px(10.0))) }
    /// Width: 12 px.
    #[inline(always)]
    fn w_3(self) -> Self { self.op(Op::Width(Length::Px(12.0))) }
    /// Width: 14 px.
    #[inline(always)]
    fn w_3p5(self) -> Self { self.op(Op::Width(Length::Px(14.0))) }
    /// Width: 16 px.
    #[inline(always)]
    fn w_4(self) -> Self { self.op(Op::Width(Length::Px(16.0))) }
    /// Width: 20 px.
    #[inline(always)]
    fn w_5(self) -> Self { self.op(Op::Width(Length::Px(20.0))) }
    /// Width: 24 px.
    #[inline(always)]
    fn w_6(self) -> Self { self.op(Op::Width(Length::Px(24.0))) }
    /// Width: 28 px.
    #[inline(always)]
    fn w_7(self) -> Self { self.op(Op::Width(Length::Px(28.0))) }
    /// Width: 32 px.
    #[inline(always)]
    fn w_8(self) -> Self { self.op(Op::Width(Length::Px(32.0))) }
    /// Width: 36 px.
    #[inline(always)]
    fn w_9(self) -> Self { self.op(Op::Width(Length::Px(36.0))) }
    /// Width: 40 px.
    #[inline(always)]
    fn w_10(self) -> Self { self.op(Op::Width(Length::Px(40.0))) }
    /// Width: 44 px.
    #[inline(always)]
    fn w_11(self) -> Self { self.op(Op::Width(Length::Px(44.0))) }
    /// Width: 48 px.
    #[inline(always)]
    fn w_12(self) -> Self { self.op(Op::Width(Length::Px(48.0))) }
    /// Width: 56 px.
    #[inline(always)]
    fn w_14(self) -> Self { self.op(Op::Width(Length::Px(56.0))) }
    /// Width: 64 px.
    #[inline(always)]
    fn w_16(self) -> Self { self.op(Op::Width(Length::Px(64.0))) }
    /// Width: 80 px.
    #[inline(always)]
    fn w_20(self) -> Self { self.op(Op::Width(Length::Px(80.0))) }
    /// Width: 96 px.
    #[inline(always)]
    fn w_24(self) -> Self { self.op(Op::Width(Length::Px(96.0))) }
    /// Width: 112 px.
    #[inline(always)]
    fn w_28(self) -> Self { self.op(Op::Width(Length::Px(112.0))) }
    /// Width: 128 px.
    #[inline(always)]
    fn w_32(self) -> Self { self.op(Op::Width(Length::Px(128.0))) }
    /// Width: 144 px.
    #[inline(always)]
    fn w_36(self) -> Self { self.op(Op::Width(Length::Px(144.0))) }
    /// Width: 160 px.
    #[inline(always)]
    fn w_40(self) -> Self { self.op(Op::Width(Length::Px(160.0))) }
    /// Width: 176 px.
    #[inline(always)]
    fn w_44(self) -> Self { self.op(Op::Width(Length::Px(176.0))) }
    /// Width: 192 px.
    #[inline(always)]
    fn w_48(self) -> Self { self.op(Op::Width(Length::Px(192.0))) }
    /// Width: 208 px.
    #[inline(always)]
    fn w_52(self) -> Self { self.op(Op::Width(Length::Px(208.0))) }
    /// Width: 224 px.
    #[inline(always)]
    fn w_56(self) -> Self { self.op(Op::Width(Length::Px(224.0))) }
    /// Width: 240 px.
    #[inline(always)]
    fn w_60(self) -> Self { self.op(Op::Width(Length::Px(240.0))) }
    /// Width: 256 px.
    #[inline(always)]
    fn w_64(self) -> Self { self.op(Op::Width(Length::Px(256.0))) }
    /// Width: 288 px.
    #[inline(always)]
    fn w_72(self) -> Self { self.op(Op::Width(Length::Px(288.0))) }
    /// Width: 320 px.
    #[inline(always)]
    fn w_80(self) -> Self { self.op(Op::Width(Length::Px(320.0))) }
    /// Width: 384 px.
    #[inline(always)]
    fn w_96(self) -> Self { self.op(Op::Width(Length::Px(384.0))) }
    /// Width: 448 px.
    #[inline(always)]
    fn w_112(self) -> Self { self.op(Op::Width(Length::Px(448.0))) }
    /// Width: 512 px.
    #[inline(always)]
    fn w_128(self) -> Self { self.op(Op::Width(Length::Px(512.0))) }
    /// Width: 1/2 of the parent's.
    #[inline(always)]
    fn w_1_2(self) -> Self { self.op(Op::Width(Length::Frac(1.0 / 2.0))) }
    /// Width: 1/3 of the parent's.
    #[inline(always)]
    fn w_1_3(self) -> Self { self.op(Op::Width(Length::Frac(1.0 / 3.0))) }
    /// Width: 2/3 of the parent's.
    #[inline(always)]
    fn w_2_3(self) -> Self { self.op(Op::Width(Length::Frac(2.0 / 3.0))) }
    /// Width: 1/4 of the parent's.
    #[inline(always)]
    fn w_1_4(self) -> Self { self.op(Op::Width(Length::Frac(1.0 / 4.0))) }
    /// Width: 2/4 of the parent's.
    #[inline(always)]
    fn w_2_4(self) -> Self { self.op(Op::Width(Length::Frac(2.0 / 4.0))) }
    /// Width: 3/4 of the parent's.
    #[inline(always)]
    fn w_3_4(self) -> Self { self.op(Op::Width(Length::Frac(3.0 / 4.0))) }
    /// Width: 1/5 of the parent's.
    #[inline(always)]
    fn w_1_5(self) -> Self { self.op(Op::Width(Length::Frac(1.0 / 5.0))) }
    /// Width: 2/5 of the parent's.
    #[inline(always)]
    fn w_2_5(self) -> Self { self.op(Op::Width(Length::Frac(2.0 / 5.0))) }
    /// Width: 3/5 of the parent's.
    #[inline(always)]
    fn w_3_5(self) -> Self { self.op(Op::Width(Length::Frac(3.0 / 5.0))) }
    /// Width: 4/5 of the parent's.
    #[inline(always)]
    fn w_4_5(self) -> Self { self.op(Op::Width(Length::Frac(4.0 / 5.0))) }
    /// Width: 1/6 of the parent's.
    #[inline(always)]
    fn w_1_6(self) -> Self { self.op(Op::Width(Length::Frac(1.0 / 6.0))) }
    /// Width: 5/6 of the parent's.
    #[inline(always)]
    fn w_5_6(self) -> Self { self.op(Op::Width(Length::Frac(5.0 / 6.0))) }
    /// Width: 1/12 of the parent's.
    #[inline(always)]
    fn w_1_12(self) -> Self { self.op(Op::Width(Length::Frac(1.0 / 12.0))) }
    /// Width: the parent's.
    #[inline(always)]
    fn w_full(self) -> Self { self.op(Op::Width(Length::Frac(1.0))) }
    /// Width: auto.
    #[inline(always)]
    fn w_auto(self) -> Self { self.op(Op::Width(Length::Auto)) }
    /// Height: 0 px.
    #[inline(always)]
    fn h_0(self) -> Self { self.op(Op::Height(Length::Px(0.0))) }
    /// Height: 1 px.
    #[inline(always)]
    fn h_px(self) -> Self { self.op(Op::Height(Length::Px(1.0))) }
    /// Height: 2 px.
    #[inline(always)]
    fn h_0p5(self) -> Self { self.op(Op::Height(Length::Px(2.0))) }
    /// Height: 4 px.
    #[inline(always)]
    fn h_1(self) -> Self { self.op(Op::Height(Length::Px(4.0))) }
    /// Height: 6 px.
    #[inline(always)]
    fn h_1p5(self) -> Self { self.op(Op::Height(Length::Px(6.0))) }
    /// Height: 8 px.
    #[inline(always)]
    fn h_2(self) -> Self { self.op(Op::Height(Length::Px(8.0))) }
    /// Height: 10 px.
    #[inline(always)]
    fn h_2p5(self) -> Self { self.op(Op::Height(Length::Px(10.0))) }
    /// Height: 12 px.
    #[inline(always)]
    fn h_3(self) -> Self { self.op(Op::Height(Length::Px(12.0))) }
    /// Height: 14 px.
    #[inline(always)]
    fn h_3p5(self) -> Self { self.op(Op::Height(Length::Px(14.0))) }
    /// Height: 16 px.
    #[inline(always)]
    fn h_4(self) -> Self { self.op(Op::Height(Length::Px(16.0))) }
    /// Height: 20 px.
    #[inline(always)]
    fn h_5(self) -> Self { self.op(Op::Height(Length::Px(20.0))) }
    /// Height: 24 px.
    #[inline(always)]
    fn h_6(self) -> Self { self.op(Op::Height(Length::Px(24.0))) }
    /// Height: 28 px.
    #[inline(always)]
    fn h_7(self) -> Self { self.op(Op::Height(Length::Px(28.0))) }
    /// Height: 32 px.
    #[inline(always)]
    fn h_8(self) -> Self { self.op(Op::Height(Length::Px(32.0))) }
    /// Height: 36 px.
    #[inline(always)]
    fn h_9(self) -> Self { self.op(Op::Height(Length::Px(36.0))) }
    /// Height: 40 px.
    #[inline(always)]
    fn h_10(self) -> Self { self.op(Op::Height(Length::Px(40.0))) }
    /// Height: 44 px.
    #[inline(always)]
    fn h_11(self) -> Self { self.op(Op::Height(Length::Px(44.0))) }
    /// Height: 48 px.
    #[inline(always)]
    fn h_12(self) -> Self { self.op(Op::Height(Length::Px(48.0))) }
    /// Height: 56 px.
    #[inline(always)]
    fn h_14(self) -> Self { self.op(Op::Height(Length::Px(56.0))) }
    /// Height: 64 px.
    #[inline(always)]
    fn h_16(self) -> Self { self.op(Op::Height(Length::Px(64.0))) }
    /// Height: 80 px.
    #[inline(always)]
    fn h_20(self) -> Self { self.op(Op::Height(Length::Px(80.0))) }
    /// Height: 96 px.
    #[inline(always)]
    fn h_24(self) -> Self { self.op(Op::Height(Length::Px(96.0))) }
    /// Height: 112 px.
    #[inline(always)]
    fn h_28(self) -> Self { self.op(Op::Height(Length::Px(112.0))) }
    /// Height: 128 px.
    #[inline(always)]
    fn h_32(self) -> Self { self.op(Op::Height(Length::Px(128.0))) }
    /// Height: 144 px.
    #[inline(always)]
    fn h_36(self) -> Self { self.op(Op::Height(Length::Px(144.0))) }
    /// Height: 160 px.
    #[inline(always)]
    fn h_40(self) -> Self { self.op(Op::Height(Length::Px(160.0))) }
    /// Height: 176 px.
    #[inline(always)]
    fn h_44(self) -> Self { self.op(Op::Height(Length::Px(176.0))) }
    /// Height: 192 px.
    #[inline(always)]
    fn h_48(self) -> Self { self.op(Op::Height(Length::Px(192.0))) }
    /// Height: 208 px.
    #[inline(always)]
    fn h_52(self) -> Self { self.op(Op::Height(Length::Px(208.0))) }
    /// Height: 224 px.
    #[inline(always)]
    fn h_56(self) -> Self { self.op(Op::Height(Length::Px(224.0))) }
    /// Height: 240 px.
    #[inline(always)]
    fn h_60(self) -> Self { self.op(Op::Height(Length::Px(240.0))) }
    /// Height: 256 px.
    #[inline(always)]
    fn h_64(self) -> Self { self.op(Op::Height(Length::Px(256.0))) }
    /// Height: 288 px.
    #[inline(always)]
    fn h_72(self) -> Self { self.op(Op::Height(Length::Px(288.0))) }
    /// Height: 320 px.
    #[inline(always)]
    fn h_80(self) -> Self { self.op(Op::Height(Length::Px(320.0))) }
    /// Height: 384 px.
    #[inline(always)]
    fn h_96(self) -> Self { self.op(Op::Height(Length::Px(384.0))) }
    /// Height: 448 px.
    #[inline(always)]
    fn h_112(self) -> Self { self.op(Op::Height(Length::Px(448.0))) }
    /// Height: 512 px.
    #[inline(always)]
    fn h_128(self) -> Self { self.op(Op::Height(Length::Px(512.0))) }
    /// Height: 1/2 of the parent's.
    #[inline(always)]
    fn h_1_2(self) -> Self { self.op(Op::Height(Length::Frac(1.0 / 2.0))) }
    /// Height: 1/3 of the parent's.
    #[inline(always)]
    fn h_1_3(self) -> Self { self.op(Op::Height(Length::Frac(1.0 / 3.0))) }
    /// Height: 2/3 of the parent's.
    #[inline(always)]
    fn h_2_3(self) -> Self { self.op(Op::Height(Length::Frac(2.0 / 3.0))) }
    /// Height: 1/4 of the parent's.
    #[inline(always)]
    fn h_1_4(self) -> Self { self.op(Op::Height(Length::Frac(1.0 / 4.0))) }
    /// Height: 2/4 of the parent's.
    #[inline(always)]
    fn h_2_4(self) -> Self { self.op(Op::Height(Length::Frac(2.0 / 4.0))) }
    /// Height: 3/4 of the parent's.
    #[inline(always)]
    fn h_3_4(self) -> Self { self.op(Op::Height(Length::Frac(3.0 / 4.0))) }
    /// Height: 1/5 of the parent's.
    #[inline(always)]
    fn h_1_5(self) -> Self { self.op(Op::Height(Length::Frac(1.0 / 5.0))) }
    /// Height: 2/5 of the parent's.
    #[inline(always)]
    fn h_2_5(self) -> Self { self.op(Op::Height(Length::Frac(2.0 / 5.0))) }
    /// Height: 3/5 of the parent's.
    #[inline(always)]
    fn h_3_5(self) -> Self { self.op(Op::Height(Length::Frac(3.0 / 5.0))) }
    /// Height: 4/5 of the parent's.
    #[inline(always)]
    fn h_4_5(self) -> Self { self.op(Op::Height(Length::Frac(4.0 / 5.0))) }
    /// Height: 1/6 of the parent's.
    #[inline(always)]
    fn h_1_6(self) -> Self { self.op(Op::Height(Length::Frac(1.0 / 6.0))) }
    /// Height: 5/6 of the parent's.
    #[inline(always)]
    fn h_5_6(self) -> Self { self.op(Op::Height(Length::Frac(5.0 / 6.0))) }
    /// Height: 1/12 of the parent's.
    #[inline(always)]
    fn h_1_12(self) -> Self { self.op(Op::Height(Length::Frac(1.0 / 12.0))) }
    /// Height: the parent's.
    #[inline(always)]
    fn h_full(self) -> Self { self.op(Op::Height(Length::Frac(1.0))) }
    /// Height: auto.
    #[inline(always)]
    fn h_auto(self) -> Self { self.op(Op::Height(Length::Auto)) }
    /// Width and height: 0 px.
    #[inline(always)]
    fn size_0(self) -> Self { self.op(Op::Width(Length::Px(0.0))).op(Op::Height(Length::Px(0.0))) }
    /// Width and height: 1 px.
    #[inline(always)]
    fn size_px(self) -> Self { self.op(Op::Width(Length::Px(1.0))).op(Op::Height(Length::Px(1.0))) }
    /// Width and height: 2 px.
    #[inline(always)]
    fn size_0p5(self) -> Self { self.op(Op::Width(Length::Px(2.0))).op(Op::Height(Length::Px(2.0))) }
    /// Width and height: 4 px.
    #[inline(always)]
    fn size_1(self) -> Self { self.op(Op::Width(Length::Px(4.0))).op(Op::Height(Length::Px(4.0))) }
    /// Width and height: 6 px.
    #[inline(always)]
    fn size_1p5(self) -> Self { self.op(Op::Width(Length::Px(6.0))).op(Op::Height(Length::Px(6.0))) }
    /// Width and height: 8 px.
    #[inline(always)]
    fn size_2(self) -> Self { self.op(Op::Width(Length::Px(8.0))).op(Op::Height(Length::Px(8.0))) }
    /// Width and height: 10 px.
    #[inline(always)]
    fn size_2p5(self) -> Self { self.op(Op::Width(Length::Px(10.0))).op(Op::Height(Length::Px(10.0))) }
    /// Width and height: 12 px.
    #[inline(always)]
    fn size_3(self) -> Self { self.op(Op::Width(Length::Px(12.0))).op(Op::Height(Length::Px(12.0))) }
    /// Width and height: 14 px.
    #[inline(always)]
    fn size_3p5(self) -> Self { self.op(Op::Width(Length::Px(14.0))).op(Op::Height(Length::Px(14.0))) }
    /// Width and height: 16 px.
    #[inline(always)]
    fn size_4(self) -> Self { self.op(Op::Width(Length::Px(16.0))).op(Op::Height(Length::Px(16.0))) }
    /// Width and height: 20 px.
    #[inline(always)]
    fn size_5(self) -> Self { self.op(Op::Width(Length::Px(20.0))).op(Op::Height(Length::Px(20.0))) }
    /// Width and height: 24 px.
    #[inline(always)]
    fn size_6(self) -> Self { self.op(Op::Width(Length::Px(24.0))).op(Op::Height(Length::Px(24.0))) }
    /// Width and height: 28 px.
    #[inline(always)]
    fn size_7(self) -> Self { self.op(Op::Width(Length::Px(28.0))).op(Op::Height(Length::Px(28.0))) }
    /// Width and height: 32 px.
    #[inline(always)]
    fn size_8(self) -> Self { self.op(Op::Width(Length::Px(32.0))).op(Op::Height(Length::Px(32.0))) }
    /// Width and height: 36 px.
    #[inline(always)]
    fn size_9(self) -> Self { self.op(Op::Width(Length::Px(36.0))).op(Op::Height(Length::Px(36.0))) }
    /// Width and height: 40 px.
    #[inline(always)]
    fn size_10(self) -> Self { self.op(Op::Width(Length::Px(40.0))).op(Op::Height(Length::Px(40.0))) }
    /// Width and height: 44 px.
    #[inline(always)]
    fn size_11(self) -> Self { self.op(Op::Width(Length::Px(44.0))).op(Op::Height(Length::Px(44.0))) }
    /// Width and height: 48 px.
    #[inline(always)]
    fn size_12(self) -> Self { self.op(Op::Width(Length::Px(48.0))).op(Op::Height(Length::Px(48.0))) }
    /// Width and height: 56 px.
    #[inline(always)]
    fn size_14(self) -> Self { self.op(Op::Width(Length::Px(56.0))).op(Op::Height(Length::Px(56.0))) }
    /// Width and height: 64 px.
    #[inline(always)]
    fn size_16(self) -> Self { self.op(Op::Width(Length::Px(64.0))).op(Op::Height(Length::Px(64.0))) }
    /// Width and height: 80 px.
    #[inline(always)]
    fn size_20(self) -> Self { self.op(Op::Width(Length::Px(80.0))).op(Op::Height(Length::Px(80.0))) }
    /// Width and height: 96 px.
    #[inline(always)]
    fn size_24(self) -> Self { self.op(Op::Width(Length::Px(96.0))).op(Op::Height(Length::Px(96.0))) }
    /// Width and height: 112 px.
    #[inline(always)]
    fn size_28(self) -> Self { self.op(Op::Width(Length::Px(112.0))).op(Op::Height(Length::Px(112.0))) }
    /// Width and height: 128 px.
    #[inline(always)]
    fn size_32(self) -> Self { self.op(Op::Width(Length::Px(128.0))).op(Op::Height(Length::Px(128.0))) }
    /// Width and height: 144 px.
    #[inline(always)]
    fn size_36(self) -> Self { self.op(Op::Width(Length::Px(144.0))).op(Op::Height(Length::Px(144.0))) }
    /// Width and height: 160 px.
    #[inline(always)]
    fn size_40(self) -> Self { self.op(Op::Width(Length::Px(160.0))).op(Op::Height(Length::Px(160.0))) }
    /// Width and height: 176 px.
    #[inline(always)]
    fn size_44(self) -> Self { self.op(Op::Width(Length::Px(176.0))).op(Op::Height(Length::Px(176.0))) }
    /// Width and height: 192 px.
    #[inline(always)]
    fn size_48(self) -> Self { self.op(Op::Width(Length::Px(192.0))).op(Op::Height(Length::Px(192.0))) }
    /// Width and height: 208 px.
    #[inline(always)]
    fn size_52(self) -> Self { self.op(Op::Width(Length::Px(208.0))).op(Op::Height(Length::Px(208.0))) }
    /// Width and height: 224 px.
    #[inline(always)]
    fn size_56(self) -> Self { self.op(Op::Width(Length::Px(224.0))).op(Op::Height(Length::Px(224.0))) }
    /// Width and height: 240 px.
    #[inline(always)]
    fn size_60(self) -> Self { self.op(Op::Width(Length::Px(240.0))).op(Op::Height(Length::Px(240.0))) }
    /// Width and height: 256 px.
    #[inline(always)]
    fn size_64(self) -> Self { self.op(Op::Width(Length::Px(256.0))).op(Op::Height(Length::Px(256.0))) }
    /// Width and height: 288 px.
    #[inline(always)]
    fn size_72(self) -> Self { self.op(Op::Width(Length::Px(288.0))).op(Op::Height(Length::Px(288.0))) }
    /// Width and height: 320 px.
    #[inline(always)]
    fn size_80(self) -> Self { self.op(Op::Width(Length::Px(320.0))).op(Op::Height(Length::Px(320.0))) }
    /// Width and height: 384 px.
    #[inline(always)]
    fn size_96(self) -> Self { self.op(Op::Width(Length::Px(384.0))).op(Op::Height(Length::Px(384.0))) }
    /// Width and height: 448 px.
    #[inline(always)]
    fn size_112(self) -> Self { self.op(Op::Width(Length::Px(448.0))).op(Op::Height(Length::Px(448.0))) }
    /// Width and height: 512 px.
    #[inline(always)]
    fn size_128(self) -> Self { self.op(Op::Width(Length::Px(512.0))).op(Op::Height(Length::Px(512.0))) }
    /// Width and height: 1/2 of the parent's.
    #[inline(always)]
    fn size_1_2(self) -> Self { self.op(Op::Width(Length::Frac(1.0 / 2.0))).op(Op::Height(Length::Frac(1.0 / 2.0))) }
    /// Width and height: 1/3 of the parent's.
    #[inline(always)]
    fn size_1_3(self) -> Self { self.op(Op::Width(Length::Frac(1.0 / 3.0))).op(Op::Height(Length::Frac(1.0 / 3.0))) }
    /// Width and height: 2/3 of the parent's.
    #[inline(always)]
    fn size_2_3(self) -> Self { self.op(Op::Width(Length::Frac(2.0 / 3.0))).op(Op::Height(Length::Frac(2.0 / 3.0))) }
    /// Width and height: 1/4 of the parent's.
    #[inline(always)]
    fn size_1_4(self) -> Self { self.op(Op::Width(Length::Frac(1.0 / 4.0))).op(Op::Height(Length::Frac(1.0 / 4.0))) }
    /// Width and height: 2/4 of the parent's.
    #[inline(always)]
    fn size_2_4(self) -> Self { self.op(Op::Width(Length::Frac(2.0 / 4.0))).op(Op::Height(Length::Frac(2.0 / 4.0))) }
    /// Width and height: 3/4 of the parent's.
    #[inline(always)]
    fn size_3_4(self) -> Self { self.op(Op::Width(Length::Frac(3.0 / 4.0))).op(Op::Height(Length::Frac(3.0 / 4.0))) }
    /// Width and height: 1/5 of the parent's.
    #[inline(always)]
    fn size_1_5(self) -> Self { self.op(Op::Width(Length::Frac(1.0 / 5.0))).op(Op::Height(Length::Frac(1.0 / 5.0))) }
    /// Width and height: 2/5 of the parent's.
    #[inline(always)]
    fn size_2_5(self) -> Self { self.op(Op::Width(Length::Frac(2.0 / 5.0))).op(Op::Height(Length::Frac(2.0 / 5.0))) }
    /// Width and height: 3/5 of the parent's.
    #[inline(always)]
    fn size_3_5(self) -> Self { self.op(Op::Width(Length::Frac(3.0 / 5.0))).op(Op::Height(Length::Frac(3.0 / 5.0))) }
    /// Width and height: 4/5 of the parent's.
    #[inline(always)]
    fn size_4_5(self) -> Self { self.op(Op::Width(Length::Frac(4.0 / 5.0))).op(Op::Height(Length::Frac(4.0 / 5.0))) }
    /// Width and height: 1/6 of the parent's.
    #[inline(always)]
    fn size_1_6(self) -> Self { self.op(Op::Width(Length::Frac(1.0 / 6.0))).op(Op::Height(Length::Frac(1.0 / 6.0))) }
    /// Width and height: 5/6 of the parent's.
    #[inline(always)]
    fn size_5_6(self) -> Self { self.op(Op::Width(Length::Frac(5.0 / 6.0))).op(Op::Height(Length::Frac(5.0 / 6.0))) }
    /// Width and height: 1/12 of the parent's.
    #[inline(always)]
    fn size_1_12(self) -> Self { self.op(Op::Width(Length::Frac(1.0 / 12.0))).op(Op::Height(Length::Frac(1.0 / 12.0))) }
    /// Width and height: the parent's.
    #[inline(always)]
    fn size_full(self) -> Self { self.op(Op::Width(Length::Frac(1.0))).op(Op::Height(Length::Frac(1.0))) }
    /// Width and height: auto.
    #[inline(always)]
    fn size_auto(self) -> Self { self.op(Op::Width(Length::Auto)).op(Op::Height(Length::Auto)) }
    /// Least width: 0 px.
    #[inline(always)]
    fn min_w_0(self) -> Self { self.op(Op::MinW(Some(Length::Px(0.0)))) }
    /// Least width: 1 px.
    #[inline(always)]
    fn min_w_px(self) -> Self { self.op(Op::MinW(Some(Length::Px(1.0)))) }
    /// Least width: 2 px.
    #[inline(always)]
    fn min_w_0p5(self) -> Self { self.op(Op::MinW(Some(Length::Px(2.0)))) }
    /// Least width: 4 px.
    #[inline(always)]
    fn min_w_1(self) -> Self { self.op(Op::MinW(Some(Length::Px(4.0)))) }
    /// Least width: 6 px.
    #[inline(always)]
    fn min_w_1p5(self) -> Self { self.op(Op::MinW(Some(Length::Px(6.0)))) }
    /// Least width: 8 px.
    #[inline(always)]
    fn min_w_2(self) -> Self { self.op(Op::MinW(Some(Length::Px(8.0)))) }
    /// Least width: 10 px.
    #[inline(always)]
    fn min_w_2p5(self) -> Self { self.op(Op::MinW(Some(Length::Px(10.0)))) }
    /// Least width: 12 px.
    #[inline(always)]
    fn min_w_3(self) -> Self { self.op(Op::MinW(Some(Length::Px(12.0)))) }
    /// Least width: 14 px.
    #[inline(always)]
    fn min_w_3p5(self) -> Self { self.op(Op::MinW(Some(Length::Px(14.0)))) }
    /// Least width: 16 px.
    #[inline(always)]
    fn min_w_4(self) -> Self { self.op(Op::MinW(Some(Length::Px(16.0)))) }
    /// Least width: 20 px.
    #[inline(always)]
    fn min_w_5(self) -> Self { self.op(Op::MinW(Some(Length::Px(20.0)))) }
    /// Least width: 24 px.
    #[inline(always)]
    fn min_w_6(self) -> Self { self.op(Op::MinW(Some(Length::Px(24.0)))) }
    /// Least width: 28 px.
    #[inline(always)]
    fn min_w_7(self) -> Self { self.op(Op::MinW(Some(Length::Px(28.0)))) }
    /// Least width: 32 px.
    #[inline(always)]
    fn min_w_8(self) -> Self { self.op(Op::MinW(Some(Length::Px(32.0)))) }
    /// Least width: 36 px.
    #[inline(always)]
    fn min_w_9(self) -> Self { self.op(Op::MinW(Some(Length::Px(36.0)))) }
    /// Least width: 40 px.
    #[inline(always)]
    fn min_w_10(self) -> Self { self.op(Op::MinW(Some(Length::Px(40.0)))) }
    /// Least width: 44 px.
    #[inline(always)]
    fn min_w_11(self) -> Self { self.op(Op::MinW(Some(Length::Px(44.0)))) }
    /// Least width: 48 px.
    #[inline(always)]
    fn min_w_12(self) -> Self { self.op(Op::MinW(Some(Length::Px(48.0)))) }
    /// Least width: 56 px.
    #[inline(always)]
    fn min_w_14(self) -> Self { self.op(Op::MinW(Some(Length::Px(56.0)))) }
    /// Least width: 64 px.
    #[inline(always)]
    fn min_w_16(self) -> Self { self.op(Op::MinW(Some(Length::Px(64.0)))) }
    /// Least width: 80 px.
    #[inline(always)]
    fn min_w_20(self) -> Self { self.op(Op::MinW(Some(Length::Px(80.0)))) }
    /// Least width: 96 px.
    #[inline(always)]
    fn min_w_24(self) -> Self { self.op(Op::MinW(Some(Length::Px(96.0)))) }
    /// Least width: 112 px.
    #[inline(always)]
    fn min_w_28(self) -> Self { self.op(Op::MinW(Some(Length::Px(112.0)))) }
    /// Least width: 128 px.
    #[inline(always)]
    fn min_w_32(self) -> Self { self.op(Op::MinW(Some(Length::Px(128.0)))) }
    /// Least width: 144 px.
    #[inline(always)]
    fn min_w_36(self) -> Self { self.op(Op::MinW(Some(Length::Px(144.0)))) }
    /// Least width: 160 px.
    #[inline(always)]
    fn min_w_40(self) -> Self { self.op(Op::MinW(Some(Length::Px(160.0)))) }
    /// Least width: 176 px.
    #[inline(always)]
    fn min_w_44(self) -> Self { self.op(Op::MinW(Some(Length::Px(176.0)))) }
    /// Least width: 192 px.
    #[inline(always)]
    fn min_w_48(self) -> Self { self.op(Op::MinW(Some(Length::Px(192.0)))) }
    /// Least width: 208 px.
    #[inline(always)]
    fn min_w_52(self) -> Self { self.op(Op::MinW(Some(Length::Px(208.0)))) }
    /// Least width: 224 px.
    #[inline(always)]
    fn min_w_56(self) -> Self { self.op(Op::MinW(Some(Length::Px(224.0)))) }
    /// Least width: 240 px.
    #[inline(always)]
    fn min_w_60(self) -> Self { self.op(Op::MinW(Some(Length::Px(240.0)))) }
    /// Least width: 256 px.
    #[inline(always)]
    fn min_w_64(self) -> Self { self.op(Op::MinW(Some(Length::Px(256.0)))) }
    /// Least width: 288 px.
    #[inline(always)]
    fn min_w_72(self) -> Self { self.op(Op::MinW(Some(Length::Px(288.0)))) }
    /// Least width: 320 px.
    #[inline(always)]
    fn min_w_80(self) -> Self { self.op(Op::MinW(Some(Length::Px(320.0)))) }
    /// Least width: 384 px.
    #[inline(always)]
    fn min_w_96(self) -> Self { self.op(Op::MinW(Some(Length::Px(384.0)))) }
    /// Least width: 448 px.
    #[inline(always)]
    fn min_w_112(self) -> Self { self.op(Op::MinW(Some(Length::Px(448.0)))) }
    /// Least width: 512 px.
    #[inline(always)]
    fn min_w_128(self) -> Self { self.op(Op::MinW(Some(Length::Px(512.0)))) }
    /// Least width: 1/2 of the parent's.
    #[inline(always)]
    fn min_w_1_2(self) -> Self { self.op(Op::MinW(Some(Length::Frac(1.0 / 2.0)))) }
    /// Least width: 1/3 of the parent's.
    #[inline(always)]
    fn min_w_1_3(self) -> Self { self.op(Op::MinW(Some(Length::Frac(1.0 / 3.0)))) }
    /// Least width: 2/3 of the parent's.
    #[inline(always)]
    fn min_w_2_3(self) -> Self { self.op(Op::MinW(Some(Length::Frac(2.0 / 3.0)))) }
    /// Least width: 1/4 of the parent's.
    #[inline(always)]
    fn min_w_1_4(self) -> Self { self.op(Op::MinW(Some(Length::Frac(1.0 / 4.0)))) }
    /// Least width: 2/4 of the parent's.
    #[inline(always)]
    fn min_w_2_4(self) -> Self { self.op(Op::MinW(Some(Length::Frac(2.0 / 4.0)))) }
    /// Least width: 3/4 of the parent's.
    #[inline(always)]
    fn min_w_3_4(self) -> Self { self.op(Op::MinW(Some(Length::Frac(3.0 / 4.0)))) }
    /// Least width: 1/5 of the parent's.
    #[inline(always)]
    fn min_w_1_5(self) -> Self { self.op(Op::MinW(Some(Length::Frac(1.0 / 5.0)))) }
    /// Least width: 2/5 of the parent's.
    #[inline(always)]
    fn min_w_2_5(self) -> Self { self.op(Op::MinW(Some(Length::Frac(2.0 / 5.0)))) }
    /// Least width: 3/5 of the parent's.
    #[inline(always)]
    fn min_w_3_5(self) -> Self { self.op(Op::MinW(Some(Length::Frac(3.0 / 5.0)))) }
    /// Least width: 4/5 of the parent's.
    #[inline(always)]
    fn min_w_4_5(self) -> Self { self.op(Op::MinW(Some(Length::Frac(4.0 / 5.0)))) }
    /// Least width: 1/6 of the parent's.
    #[inline(always)]
    fn min_w_1_6(self) -> Self { self.op(Op::MinW(Some(Length::Frac(1.0 / 6.0)))) }
    /// Least width: 5/6 of the parent's.
    #[inline(always)]
    fn min_w_5_6(self) -> Self { self.op(Op::MinW(Some(Length::Frac(5.0 / 6.0)))) }
    /// Least width: 1/12 of the parent's.
    #[inline(always)]
    fn min_w_1_12(self) -> Self { self.op(Op::MinW(Some(Length::Frac(1.0 / 12.0)))) }
    /// Least width: the parent's.
    #[inline(always)]
    fn min_w_full(self) -> Self { self.op(Op::MinW(Some(Length::Frac(1.0)))) }
    /// Least width: auto.
    #[inline(always)]
    fn min_w_auto(self) -> Self { self.op(Op::MinW(Some(Length::Auto))) }
    /// Least height: 0 px.
    #[inline(always)]
    fn min_h_0(self) -> Self { self.op(Op::MinH(Some(Length::Px(0.0)))) }
    /// Least height: 1 px.
    #[inline(always)]
    fn min_h_px(self) -> Self { self.op(Op::MinH(Some(Length::Px(1.0)))) }
    /// Least height: 2 px.
    #[inline(always)]
    fn min_h_0p5(self) -> Self { self.op(Op::MinH(Some(Length::Px(2.0)))) }
    /// Least height: 4 px.
    #[inline(always)]
    fn min_h_1(self) -> Self { self.op(Op::MinH(Some(Length::Px(4.0)))) }
    /// Least height: 6 px.
    #[inline(always)]
    fn min_h_1p5(self) -> Self { self.op(Op::MinH(Some(Length::Px(6.0)))) }
    /// Least height: 8 px.
    #[inline(always)]
    fn min_h_2(self) -> Self { self.op(Op::MinH(Some(Length::Px(8.0)))) }
    /// Least height: 10 px.
    #[inline(always)]
    fn min_h_2p5(self) -> Self { self.op(Op::MinH(Some(Length::Px(10.0)))) }
    /// Least height: 12 px.
    #[inline(always)]
    fn min_h_3(self) -> Self { self.op(Op::MinH(Some(Length::Px(12.0)))) }
    /// Least height: 14 px.
    #[inline(always)]
    fn min_h_3p5(self) -> Self { self.op(Op::MinH(Some(Length::Px(14.0)))) }
    /// Least height: 16 px.
    #[inline(always)]
    fn min_h_4(self) -> Self { self.op(Op::MinH(Some(Length::Px(16.0)))) }
    /// Least height: 20 px.
    #[inline(always)]
    fn min_h_5(self) -> Self { self.op(Op::MinH(Some(Length::Px(20.0)))) }
    /// Least height: 24 px.
    #[inline(always)]
    fn min_h_6(self) -> Self { self.op(Op::MinH(Some(Length::Px(24.0)))) }
    /// Least height: 28 px.
    #[inline(always)]
    fn min_h_7(self) -> Self { self.op(Op::MinH(Some(Length::Px(28.0)))) }
    /// Least height: 32 px.
    #[inline(always)]
    fn min_h_8(self) -> Self { self.op(Op::MinH(Some(Length::Px(32.0)))) }
    /// Least height: 36 px.
    #[inline(always)]
    fn min_h_9(self) -> Self { self.op(Op::MinH(Some(Length::Px(36.0)))) }
    /// Least height: 40 px.
    #[inline(always)]
    fn min_h_10(self) -> Self { self.op(Op::MinH(Some(Length::Px(40.0)))) }
    /// Least height: 44 px.
    #[inline(always)]
    fn min_h_11(self) -> Self { self.op(Op::MinH(Some(Length::Px(44.0)))) }
    /// Least height: 48 px.
    #[inline(always)]
    fn min_h_12(self) -> Self { self.op(Op::MinH(Some(Length::Px(48.0)))) }
    /// Least height: 56 px.
    #[inline(always)]
    fn min_h_14(self) -> Self { self.op(Op::MinH(Some(Length::Px(56.0)))) }
    /// Least height: 64 px.
    #[inline(always)]
    fn min_h_16(self) -> Self { self.op(Op::MinH(Some(Length::Px(64.0)))) }
    /// Least height: 80 px.
    #[inline(always)]
    fn min_h_20(self) -> Self { self.op(Op::MinH(Some(Length::Px(80.0)))) }
    /// Least height: 96 px.
    #[inline(always)]
    fn min_h_24(self) -> Self { self.op(Op::MinH(Some(Length::Px(96.0)))) }
    /// Least height: 112 px.
    #[inline(always)]
    fn min_h_28(self) -> Self { self.op(Op::MinH(Some(Length::Px(112.0)))) }
    /// Least height: 128 px.
    #[inline(always)]
    fn min_h_32(self) -> Self { self.op(Op::MinH(Some(Length::Px(128.0)))) }
    /// Least height: 144 px.
    #[inline(always)]
    fn min_h_36(self) -> Self { self.op(Op::MinH(Some(Length::Px(144.0)))) }
    /// Least height: 160 px.
    #[inline(always)]
    fn min_h_40(self) -> Self { self.op(Op::MinH(Some(Length::Px(160.0)))) }
    /// Least height: 176 px.
    #[inline(always)]
    fn min_h_44(self) -> Self { self.op(Op::MinH(Some(Length::Px(176.0)))) }
    /// Least height: 192 px.
    #[inline(always)]
    fn min_h_48(self) -> Self { self.op(Op::MinH(Some(Length::Px(192.0)))) }
    /// Least height: 208 px.
    #[inline(always)]
    fn min_h_52(self) -> Self { self.op(Op::MinH(Some(Length::Px(208.0)))) }
    /// Least height: 224 px.
    #[inline(always)]
    fn min_h_56(self) -> Self { self.op(Op::MinH(Some(Length::Px(224.0)))) }
    /// Least height: 240 px.
    #[inline(always)]
    fn min_h_60(self) -> Self { self.op(Op::MinH(Some(Length::Px(240.0)))) }
    /// Least height: 256 px.
    #[inline(always)]
    fn min_h_64(self) -> Self { self.op(Op::MinH(Some(Length::Px(256.0)))) }
    /// Least height: 288 px.
    #[inline(always)]
    fn min_h_72(self) -> Self { self.op(Op::MinH(Some(Length::Px(288.0)))) }
    /// Least height: 320 px.
    #[inline(always)]
    fn min_h_80(self) -> Self { self.op(Op::MinH(Some(Length::Px(320.0)))) }
    /// Least height: 384 px.
    #[inline(always)]
    fn min_h_96(self) -> Self { self.op(Op::MinH(Some(Length::Px(384.0)))) }
    /// Least height: 448 px.
    #[inline(always)]
    fn min_h_112(self) -> Self { self.op(Op::MinH(Some(Length::Px(448.0)))) }
    /// Least height: 512 px.
    #[inline(always)]
    fn min_h_128(self) -> Self { self.op(Op::MinH(Some(Length::Px(512.0)))) }
    /// Least height: 1/2 of the parent's.
    #[inline(always)]
    fn min_h_1_2(self) -> Self { self.op(Op::MinH(Some(Length::Frac(1.0 / 2.0)))) }
    /// Least height: 1/3 of the parent's.
    #[inline(always)]
    fn min_h_1_3(self) -> Self { self.op(Op::MinH(Some(Length::Frac(1.0 / 3.0)))) }
    /// Least height: 2/3 of the parent's.
    #[inline(always)]
    fn min_h_2_3(self) -> Self { self.op(Op::MinH(Some(Length::Frac(2.0 / 3.0)))) }
    /// Least height: 1/4 of the parent's.
    #[inline(always)]
    fn min_h_1_4(self) -> Self { self.op(Op::MinH(Some(Length::Frac(1.0 / 4.0)))) }
    /// Least height: 2/4 of the parent's.
    #[inline(always)]
    fn min_h_2_4(self) -> Self { self.op(Op::MinH(Some(Length::Frac(2.0 / 4.0)))) }
    /// Least height: 3/4 of the parent's.
    #[inline(always)]
    fn min_h_3_4(self) -> Self { self.op(Op::MinH(Some(Length::Frac(3.0 / 4.0)))) }
    /// Least height: 1/5 of the parent's.
    #[inline(always)]
    fn min_h_1_5(self) -> Self { self.op(Op::MinH(Some(Length::Frac(1.0 / 5.0)))) }
    /// Least height: 2/5 of the parent's.
    #[inline(always)]
    fn min_h_2_5(self) -> Self { self.op(Op::MinH(Some(Length::Frac(2.0 / 5.0)))) }
    /// Least height: 3/5 of the parent's.
    #[inline(always)]
    fn min_h_3_5(self) -> Self { self.op(Op::MinH(Some(Length::Frac(3.0 / 5.0)))) }
    /// Least height: 4/5 of the parent's.
    #[inline(always)]
    fn min_h_4_5(self) -> Self { self.op(Op::MinH(Some(Length::Frac(4.0 / 5.0)))) }
    /// Least height: 1/6 of the parent's.
    #[inline(always)]
    fn min_h_1_6(self) -> Self { self.op(Op::MinH(Some(Length::Frac(1.0 / 6.0)))) }
    /// Least height: 5/6 of the parent's.
    #[inline(always)]
    fn min_h_5_6(self) -> Self { self.op(Op::MinH(Some(Length::Frac(5.0 / 6.0)))) }
    /// Least height: 1/12 of the parent's.
    #[inline(always)]
    fn min_h_1_12(self) -> Self { self.op(Op::MinH(Some(Length::Frac(1.0 / 12.0)))) }
    /// Least height: the parent's.
    #[inline(always)]
    fn min_h_full(self) -> Self { self.op(Op::MinH(Some(Length::Frac(1.0)))) }
    /// Least height: auto.
    #[inline(always)]
    fn min_h_auto(self) -> Self { self.op(Op::MinH(Some(Length::Auto))) }
    /// Least width and height: 0 px.
    #[inline(always)]
    fn min_size_0(self) -> Self { self.op(Op::MinW(Some(Length::Px(0.0)))).op(Op::MinH(Some(Length::Px(0.0)))) }
    /// Least width and height: 1 px.
    #[inline(always)]
    fn min_size_px(self) -> Self { self.op(Op::MinW(Some(Length::Px(1.0)))).op(Op::MinH(Some(Length::Px(1.0)))) }
    /// Least width and height: 2 px.
    #[inline(always)]
    fn min_size_0p5(self) -> Self { self.op(Op::MinW(Some(Length::Px(2.0)))).op(Op::MinH(Some(Length::Px(2.0)))) }
    /// Least width and height: 4 px.
    #[inline(always)]
    fn min_size_1(self) -> Self { self.op(Op::MinW(Some(Length::Px(4.0)))).op(Op::MinH(Some(Length::Px(4.0)))) }
    /// Least width and height: 6 px.
    #[inline(always)]
    fn min_size_1p5(self) -> Self { self.op(Op::MinW(Some(Length::Px(6.0)))).op(Op::MinH(Some(Length::Px(6.0)))) }
    /// Least width and height: 8 px.
    #[inline(always)]
    fn min_size_2(self) -> Self { self.op(Op::MinW(Some(Length::Px(8.0)))).op(Op::MinH(Some(Length::Px(8.0)))) }
    /// Least width and height: 10 px.
    #[inline(always)]
    fn min_size_2p5(self) -> Self { self.op(Op::MinW(Some(Length::Px(10.0)))).op(Op::MinH(Some(Length::Px(10.0)))) }
    /// Least width and height: 12 px.
    #[inline(always)]
    fn min_size_3(self) -> Self { self.op(Op::MinW(Some(Length::Px(12.0)))).op(Op::MinH(Some(Length::Px(12.0)))) }
    /// Least width and height: 14 px.
    #[inline(always)]
    fn min_size_3p5(self) -> Self { self.op(Op::MinW(Some(Length::Px(14.0)))).op(Op::MinH(Some(Length::Px(14.0)))) }
    /// Least width and height: 16 px.
    #[inline(always)]
    fn min_size_4(self) -> Self { self.op(Op::MinW(Some(Length::Px(16.0)))).op(Op::MinH(Some(Length::Px(16.0)))) }
    /// Least width and height: 20 px.
    #[inline(always)]
    fn min_size_5(self) -> Self { self.op(Op::MinW(Some(Length::Px(20.0)))).op(Op::MinH(Some(Length::Px(20.0)))) }
    /// Least width and height: 24 px.
    #[inline(always)]
    fn min_size_6(self) -> Self { self.op(Op::MinW(Some(Length::Px(24.0)))).op(Op::MinH(Some(Length::Px(24.0)))) }
    /// Least width and height: 28 px.
    #[inline(always)]
    fn min_size_7(self) -> Self { self.op(Op::MinW(Some(Length::Px(28.0)))).op(Op::MinH(Some(Length::Px(28.0)))) }
    /// Least width and height: 32 px.
    #[inline(always)]
    fn min_size_8(self) -> Self { self.op(Op::MinW(Some(Length::Px(32.0)))).op(Op::MinH(Some(Length::Px(32.0)))) }
    /// Least width and height: 36 px.
    #[inline(always)]
    fn min_size_9(self) -> Self { self.op(Op::MinW(Some(Length::Px(36.0)))).op(Op::MinH(Some(Length::Px(36.0)))) }
    /// Least width and height: 40 px.
    #[inline(always)]
    fn min_size_10(self) -> Self { self.op(Op::MinW(Some(Length::Px(40.0)))).op(Op::MinH(Some(Length::Px(40.0)))) }
    /// Least width and height: 44 px.
    #[inline(always)]
    fn min_size_11(self) -> Self { self.op(Op::MinW(Some(Length::Px(44.0)))).op(Op::MinH(Some(Length::Px(44.0)))) }
    /// Least width and height: 48 px.
    #[inline(always)]
    fn min_size_12(self) -> Self { self.op(Op::MinW(Some(Length::Px(48.0)))).op(Op::MinH(Some(Length::Px(48.0)))) }
    /// Least width and height: 56 px.
    #[inline(always)]
    fn min_size_14(self) -> Self { self.op(Op::MinW(Some(Length::Px(56.0)))).op(Op::MinH(Some(Length::Px(56.0)))) }
    /// Least width and height: 64 px.
    #[inline(always)]
    fn min_size_16(self) -> Self { self.op(Op::MinW(Some(Length::Px(64.0)))).op(Op::MinH(Some(Length::Px(64.0)))) }
    /// Least width and height: 80 px.
    #[inline(always)]
    fn min_size_20(self) -> Self { self.op(Op::MinW(Some(Length::Px(80.0)))).op(Op::MinH(Some(Length::Px(80.0)))) }
    /// Least width and height: 96 px.
    #[inline(always)]
    fn min_size_24(self) -> Self { self.op(Op::MinW(Some(Length::Px(96.0)))).op(Op::MinH(Some(Length::Px(96.0)))) }
    /// Least width and height: 112 px.
    #[inline(always)]
    fn min_size_28(self) -> Self { self.op(Op::MinW(Some(Length::Px(112.0)))).op(Op::MinH(Some(Length::Px(112.0)))) }
    /// Least width and height: 128 px.
    #[inline(always)]
    fn min_size_32(self) -> Self { self.op(Op::MinW(Some(Length::Px(128.0)))).op(Op::MinH(Some(Length::Px(128.0)))) }
    /// Least width and height: 144 px.
    #[inline(always)]
    fn min_size_36(self) -> Self { self.op(Op::MinW(Some(Length::Px(144.0)))).op(Op::MinH(Some(Length::Px(144.0)))) }
    /// Least width and height: 160 px.
    #[inline(always)]
    fn min_size_40(self) -> Self { self.op(Op::MinW(Some(Length::Px(160.0)))).op(Op::MinH(Some(Length::Px(160.0)))) }
    /// Least width and height: 176 px.
    #[inline(always)]
    fn min_size_44(self) -> Self { self.op(Op::MinW(Some(Length::Px(176.0)))).op(Op::MinH(Some(Length::Px(176.0)))) }
    /// Least width and height: 192 px.
    #[inline(always)]
    fn min_size_48(self) -> Self { self.op(Op::MinW(Some(Length::Px(192.0)))).op(Op::MinH(Some(Length::Px(192.0)))) }
    /// Least width and height: 208 px.
    #[inline(always)]
    fn min_size_52(self) -> Self { self.op(Op::MinW(Some(Length::Px(208.0)))).op(Op::MinH(Some(Length::Px(208.0)))) }
    /// Least width and height: 224 px.
    #[inline(always)]
    fn min_size_56(self) -> Self { self.op(Op::MinW(Some(Length::Px(224.0)))).op(Op::MinH(Some(Length::Px(224.0)))) }
    /// Least width and height: 240 px.
    #[inline(always)]
    fn min_size_60(self) -> Self { self.op(Op::MinW(Some(Length::Px(240.0)))).op(Op::MinH(Some(Length::Px(240.0)))) }
    /// Least width and height: 256 px.
    #[inline(always)]
    fn min_size_64(self) -> Self { self.op(Op::MinW(Some(Length::Px(256.0)))).op(Op::MinH(Some(Length::Px(256.0)))) }
    /// Least width and height: 288 px.
    #[inline(always)]
    fn min_size_72(self) -> Self { self.op(Op::MinW(Some(Length::Px(288.0)))).op(Op::MinH(Some(Length::Px(288.0)))) }
    /// Least width and height: 320 px.
    #[inline(always)]
    fn min_size_80(self) -> Self { self.op(Op::MinW(Some(Length::Px(320.0)))).op(Op::MinH(Some(Length::Px(320.0)))) }
    /// Least width and height: 384 px.
    #[inline(always)]
    fn min_size_96(self) -> Self { self.op(Op::MinW(Some(Length::Px(384.0)))).op(Op::MinH(Some(Length::Px(384.0)))) }
    /// Least width and height: 448 px.
    #[inline(always)]
    fn min_size_112(self) -> Self { self.op(Op::MinW(Some(Length::Px(448.0)))).op(Op::MinH(Some(Length::Px(448.0)))) }
    /// Least width and height: 512 px.
    #[inline(always)]
    fn min_size_128(self) -> Self { self.op(Op::MinW(Some(Length::Px(512.0)))).op(Op::MinH(Some(Length::Px(512.0)))) }
    /// Least width and height: 1/2 of the parent's.
    #[inline(always)]
    fn min_size_1_2(self) -> Self { self.op(Op::MinW(Some(Length::Frac(1.0 / 2.0)))).op(Op::MinH(Some(Length::Frac(1.0 / 2.0)))) }
    /// Least width and height: 1/3 of the parent's.
    #[inline(always)]
    fn min_size_1_3(self) -> Self { self.op(Op::MinW(Some(Length::Frac(1.0 / 3.0)))).op(Op::MinH(Some(Length::Frac(1.0 / 3.0)))) }
    /// Least width and height: 2/3 of the parent's.
    #[inline(always)]
    fn min_size_2_3(self) -> Self { self.op(Op::MinW(Some(Length::Frac(2.0 / 3.0)))).op(Op::MinH(Some(Length::Frac(2.0 / 3.0)))) }
    /// Least width and height: 1/4 of the parent's.
    #[inline(always)]
    fn min_size_1_4(self) -> Self { self.op(Op::MinW(Some(Length::Frac(1.0 / 4.0)))).op(Op::MinH(Some(Length::Frac(1.0 / 4.0)))) }
    /// Least width and height: 2/4 of the parent's.
    #[inline(always)]
    fn min_size_2_4(self) -> Self { self.op(Op::MinW(Some(Length::Frac(2.0 / 4.0)))).op(Op::MinH(Some(Length::Frac(2.0 / 4.0)))) }
    /// Least width and height: 3/4 of the parent's.
    #[inline(always)]
    fn min_size_3_4(self) -> Self { self.op(Op::MinW(Some(Length::Frac(3.0 / 4.0)))).op(Op::MinH(Some(Length::Frac(3.0 / 4.0)))) }
    /// Least width and height: 1/5 of the parent's.
    #[inline(always)]
    fn min_size_1_5(self) -> Self { self.op(Op::MinW(Some(Length::Frac(1.0 / 5.0)))).op(Op::MinH(Some(Length::Frac(1.0 / 5.0)))) }
    /// Least width and height: 2/5 of the parent's.
    #[inline(always)]
    fn min_size_2_5(self) -> Self { self.op(Op::MinW(Some(Length::Frac(2.0 / 5.0)))).op(Op::MinH(Some(Length::Frac(2.0 / 5.0)))) }
    /// Least width and height: 3/5 of the parent's.
    #[inline(always)]
    fn min_size_3_5(self) -> Self { self.op(Op::MinW(Some(Length::Frac(3.0 / 5.0)))).op(Op::MinH(Some(Length::Frac(3.0 / 5.0)))) }
    /// Least width and height: 4/5 of the parent's.
    #[inline(always)]
    fn min_size_4_5(self) -> Self { self.op(Op::MinW(Some(Length::Frac(4.0 / 5.0)))).op(Op::MinH(Some(Length::Frac(4.0 / 5.0)))) }
    /// Least width and height: 1/6 of the parent's.
    #[inline(always)]
    fn min_size_1_6(self) -> Self { self.op(Op::MinW(Some(Length::Frac(1.0 / 6.0)))).op(Op::MinH(Some(Length::Frac(1.0 / 6.0)))) }
    /// Least width and height: 5/6 of the parent's.
    #[inline(always)]
    fn min_size_5_6(self) -> Self { self.op(Op::MinW(Some(Length::Frac(5.0 / 6.0)))).op(Op::MinH(Some(Length::Frac(5.0 / 6.0)))) }
    /// Least width and height: 1/12 of the parent's.
    #[inline(always)]
    fn min_size_1_12(self) -> Self { self.op(Op::MinW(Some(Length::Frac(1.0 / 12.0)))).op(Op::MinH(Some(Length::Frac(1.0 / 12.0)))) }
    /// Least width and height: the parent's.
    #[inline(always)]
    fn min_size_full(self) -> Self { self.op(Op::MinW(Some(Length::Frac(1.0)))).op(Op::MinH(Some(Length::Frac(1.0)))) }
    /// Least width and height: auto.
    #[inline(always)]
    fn min_size_auto(self) -> Self { self.op(Op::MinW(Some(Length::Auto))).op(Op::MinH(Some(Length::Auto))) }
    /// Greatest width: 0 px.
    #[inline(always)]
    fn max_w_0(self) -> Self { self.op(Op::MaxW(Some(Length::Px(0.0)))) }
    /// Greatest width: 1 px.
    #[inline(always)]
    fn max_w_px(self) -> Self { self.op(Op::MaxW(Some(Length::Px(1.0)))) }
    /// Greatest width: 2 px.
    #[inline(always)]
    fn max_w_0p5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(2.0)))) }
    /// Greatest width: 4 px.
    #[inline(always)]
    fn max_w_1(self) -> Self { self.op(Op::MaxW(Some(Length::Px(4.0)))) }
    /// Greatest width: 6 px.
    #[inline(always)]
    fn max_w_1p5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(6.0)))) }
    /// Greatest width: 8 px.
    #[inline(always)]
    fn max_w_2(self) -> Self { self.op(Op::MaxW(Some(Length::Px(8.0)))) }
    /// Greatest width: 10 px.
    #[inline(always)]
    fn max_w_2p5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(10.0)))) }
    /// Greatest width: 12 px.
    #[inline(always)]
    fn max_w_3(self) -> Self { self.op(Op::MaxW(Some(Length::Px(12.0)))) }
    /// Greatest width: 14 px.
    #[inline(always)]
    fn max_w_3p5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(14.0)))) }
    /// Greatest width: 16 px.
    #[inline(always)]
    fn max_w_4(self) -> Self { self.op(Op::MaxW(Some(Length::Px(16.0)))) }
    /// Greatest width: 20 px.
    #[inline(always)]
    fn max_w_5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(20.0)))) }
    /// Greatest width: 24 px.
    #[inline(always)]
    fn max_w_6(self) -> Self { self.op(Op::MaxW(Some(Length::Px(24.0)))) }
    /// Greatest width: 28 px.
    #[inline(always)]
    fn max_w_7(self) -> Self { self.op(Op::MaxW(Some(Length::Px(28.0)))) }
    /// Greatest width: 32 px.
    #[inline(always)]
    fn max_w_8(self) -> Self { self.op(Op::MaxW(Some(Length::Px(32.0)))) }
    /// Greatest width: 36 px.
    #[inline(always)]
    fn max_w_9(self) -> Self { self.op(Op::MaxW(Some(Length::Px(36.0)))) }
    /// Greatest width: 40 px.
    #[inline(always)]
    fn max_w_10(self) -> Self { self.op(Op::MaxW(Some(Length::Px(40.0)))) }
    /// Greatest width: 44 px.
    #[inline(always)]
    fn max_w_11(self) -> Self { self.op(Op::MaxW(Some(Length::Px(44.0)))) }
    /// Greatest width: 48 px.
    #[inline(always)]
    fn max_w_12(self) -> Self { self.op(Op::MaxW(Some(Length::Px(48.0)))) }
    /// Greatest width: 56 px.
    #[inline(always)]
    fn max_w_14(self) -> Self { self.op(Op::MaxW(Some(Length::Px(56.0)))) }
    /// Greatest width: 64 px.
    #[inline(always)]
    fn max_w_16(self) -> Self { self.op(Op::MaxW(Some(Length::Px(64.0)))) }
    /// Greatest width: 80 px.
    #[inline(always)]
    fn max_w_20(self) -> Self { self.op(Op::MaxW(Some(Length::Px(80.0)))) }
    /// Greatest width: 96 px.
    #[inline(always)]
    fn max_w_24(self) -> Self { self.op(Op::MaxW(Some(Length::Px(96.0)))) }
    /// Greatest width: 112 px.
    #[inline(always)]
    fn max_w_28(self) -> Self { self.op(Op::MaxW(Some(Length::Px(112.0)))) }
    /// Greatest width: 128 px.
    #[inline(always)]
    fn max_w_32(self) -> Self { self.op(Op::MaxW(Some(Length::Px(128.0)))) }
    /// Greatest width: 144 px.
    #[inline(always)]
    fn max_w_36(self) -> Self { self.op(Op::MaxW(Some(Length::Px(144.0)))) }
    /// Greatest width: 160 px.
    #[inline(always)]
    fn max_w_40(self) -> Self { self.op(Op::MaxW(Some(Length::Px(160.0)))) }
    /// Greatest width: 176 px.
    #[inline(always)]
    fn max_w_44(self) -> Self { self.op(Op::MaxW(Some(Length::Px(176.0)))) }
    /// Greatest width: 192 px.
    #[inline(always)]
    fn max_w_48(self) -> Self { self.op(Op::MaxW(Some(Length::Px(192.0)))) }
    /// Greatest width: 208 px.
    #[inline(always)]
    fn max_w_52(self) -> Self { self.op(Op::MaxW(Some(Length::Px(208.0)))) }
    /// Greatest width: 224 px.
    #[inline(always)]
    fn max_w_56(self) -> Self { self.op(Op::MaxW(Some(Length::Px(224.0)))) }
    /// Greatest width: 240 px.
    #[inline(always)]
    fn max_w_60(self) -> Self { self.op(Op::MaxW(Some(Length::Px(240.0)))) }
    /// Greatest width: 256 px.
    #[inline(always)]
    fn max_w_64(self) -> Self { self.op(Op::MaxW(Some(Length::Px(256.0)))) }
    /// Greatest width: 288 px.
    #[inline(always)]
    fn max_w_72(self) -> Self { self.op(Op::MaxW(Some(Length::Px(288.0)))) }
    /// Greatest width: 320 px.
    #[inline(always)]
    fn max_w_80(self) -> Self { self.op(Op::MaxW(Some(Length::Px(320.0)))) }
    /// Greatest width: 384 px.
    #[inline(always)]
    fn max_w_96(self) -> Self { self.op(Op::MaxW(Some(Length::Px(384.0)))) }
    /// Greatest width: 448 px.
    #[inline(always)]
    fn max_w_112(self) -> Self { self.op(Op::MaxW(Some(Length::Px(448.0)))) }
    /// Greatest width: 512 px.
    #[inline(always)]
    fn max_w_128(self) -> Self { self.op(Op::MaxW(Some(Length::Px(512.0)))) }
    /// Greatest width: 1/2 of the parent's.
    #[inline(always)]
    fn max_w_1_2(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(1.0 / 2.0)))) }
    /// Greatest width: 1/3 of the parent's.
    #[inline(always)]
    fn max_w_1_3(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(1.0 / 3.0)))) }
    /// Greatest width: 2/3 of the parent's.
    #[inline(always)]
    fn max_w_2_3(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(2.0 / 3.0)))) }
    /// Greatest width: 1/4 of the parent's.
    #[inline(always)]
    fn max_w_1_4(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(1.0 / 4.0)))) }
    /// Greatest width: 2/4 of the parent's.
    #[inline(always)]
    fn max_w_2_4(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(2.0 / 4.0)))) }
    /// Greatest width: 3/4 of the parent's.
    #[inline(always)]
    fn max_w_3_4(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(3.0 / 4.0)))) }
    /// Greatest width: 1/5 of the parent's.
    #[inline(always)]
    fn max_w_1_5(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(1.0 / 5.0)))) }
    /// Greatest width: 2/5 of the parent's.
    #[inline(always)]
    fn max_w_2_5(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(2.0 / 5.0)))) }
    /// Greatest width: 3/5 of the parent's.
    #[inline(always)]
    fn max_w_3_5(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(3.0 / 5.0)))) }
    /// Greatest width: 4/5 of the parent's.
    #[inline(always)]
    fn max_w_4_5(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(4.0 / 5.0)))) }
    /// Greatest width: 1/6 of the parent's.
    #[inline(always)]
    fn max_w_1_6(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(1.0 / 6.0)))) }
    /// Greatest width: 5/6 of the parent's.
    #[inline(always)]
    fn max_w_5_6(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(5.0 / 6.0)))) }
    /// Greatest width: 1/12 of the parent's.
    #[inline(always)]
    fn max_w_1_12(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(1.0 / 12.0)))) }
    /// Greatest width: the parent's.
    #[inline(always)]
    fn max_w_full(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(1.0)))) }
    /// Greatest width: auto.
    #[inline(always)]
    fn max_w_auto(self) -> Self { self.op(Op::MaxW(Some(Length::Auto))) }
    /// Greatest height: 0 px.
    #[inline(always)]
    fn max_h_0(self) -> Self { self.op(Op::MaxH(Some(Length::Px(0.0)))) }
    /// Greatest height: 1 px.
    #[inline(always)]
    fn max_h_px(self) -> Self { self.op(Op::MaxH(Some(Length::Px(1.0)))) }
    /// Greatest height: 2 px.
    #[inline(always)]
    fn max_h_0p5(self) -> Self { self.op(Op::MaxH(Some(Length::Px(2.0)))) }
    /// Greatest height: 4 px.
    #[inline(always)]
    fn max_h_1(self) -> Self { self.op(Op::MaxH(Some(Length::Px(4.0)))) }
    /// Greatest height: 6 px.
    #[inline(always)]
    fn max_h_1p5(self) -> Self { self.op(Op::MaxH(Some(Length::Px(6.0)))) }
    /// Greatest height: 8 px.
    #[inline(always)]
    fn max_h_2(self) -> Self { self.op(Op::MaxH(Some(Length::Px(8.0)))) }
    /// Greatest height: 10 px.
    #[inline(always)]
    fn max_h_2p5(self) -> Self { self.op(Op::MaxH(Some(Length::Px(10.0)))) }
    /// Greatest height: 12 px.
    #[inline(always)]
    fn max_h_3(self) -> Self { self.op(Op::MaxH(Some(Length::Px(12.0)))) }
    /// Greatest height: 14 px.
    #[inline(always)]
    fn max_h_3p5(self) -> Self { self.op(Op::MaxH(Some(Length::Px(14.0)))) }
    /// Greatest height: 16 px.
    #[inline(always)]
    fn max_h_4(self) -> Self { self.op(Op::MaxH(Some(Length::Px(16.0)))) }
    /// Greatest height: 20 px.
    #[inline(always)]
    fn max_h_5(self) -> Self { self.op(Op::MaxH(Some(Length::Px(20.0)))) }
    /// Greatest height: 24 px.
    #[inline(always)]
    fn max_h_6(self) -> Self { self.op(Op::MaxH(Some(Length::Px(24.0)))) }
    /// Greatest height: 28 px.
    #[inline(always)]
    fn max_h_7(self) -> Self { self.op(Op::MaxH(Some(Length::Px(28.0)))) }
    /// Greatest height: 32 px.
    #[inline(always)]
    fn max_h_8(self) -> Self { self.op(Op::MaxH(Some(Length::Px(32.0)))) }
    /// Greatest height: 36 px.
    #[inline(always)]
    fn max_h_9(self) -> Self { self.op(Op::MaxH(Some(Length::Px(36.0)))) }
    /// Greatest height: 40 px.
    #[inline(always)]
    fn max_h_10(self) -> Self { self.op(Op::MaxH(Some(Length::Px(40.0)))) }
    /// Greatest height: 44 px.
    #[inline(always)]
    fn max_h_11(self) -> Self { self.op(Op::MaxH(Some(Length::Px(44.0)))) }
    /// Greatest height: 48 px.
    #[inline(always)]
    fn max_h_12(self) -> Self { self.op(Op::MaxH(Some(Length::Px(48.0)))) }
    /// Greatest height: 56 px.
    #[inline(always)]
    fn max_h_14(self) -> Self { self.op(Op::MaxH(Some(Length::Px(56.0)))) }
    /// Greatest height: 64 px.
    #[inline(always)]
    fn max_h_16(self) -> Self { self.op(Op::MaxH(Some(Length::Px(64.0)))) }
    /// Greatest height: 80 px.
    #[inline(always)]
    fn max_h_20(self) -> Self { self.op(Op::MaxH(Some(Length::Px(80.0)))) }
    /// Greatest height: 96 px.
    #[inline(always)]
    fn max_h_24(self) -> Self { self.op(Op::MaxH(Some(Length::Px(96.0)))) }
    /// Greatest height: 112 px.
    #[inline(always)]
    fn max_h_28(self) -> Self { self.op(Op::MaxH(Some(Length::Px(112.0)))) }
    /// Greatest height: 128 px.
    #[inline(always)]
    fn max_h_32(self) -> Self { self.op(Op::MaxH(Some(Length::Px(128.0)))) }
    /// Greatest height: 144 px.
    #[inline(always)]
    fn max_h_36(self) -> Self { self.op(Op::MaxH(Some(Length::Px(144.0)))) }
    /// Greatest height: 160 px.
    #[inline(always)]
    fn max_h_40(self) -> Self { self.op(Op::MaxH(Some(Length::Px(160.0)))) }
    /// Greatest height: 176 px.
    #[inline(always)]
    fn max_h_44(self) -> Self { self.op(Op::MaxH(Some(Length::Px(176.0)))) }
    /// Greatest height: 192 px.
    #[inline(always)]
    fn max_h_48(self) -> Self { self.op(Op::MaxH(Some(Length::Px(192.0)))) }
    /// Greatest height: 208 px.
    #[inline(always)]
    fn max_h_52(self) -> Self { self.op(Op::MaxH(Some(Length::Px(208.0)))) }
    /// Greatest height: 224 px.
    #[inline(always)]
    fn max_h_56(self) -> Self { self.op(Op::MaxH(Some(Length::Px(224.0)))) }
    /// Greatest height: 240 px.
    #[inline(always)]
    fn max_h_60(self) -> Self { self.op(Op::MaxH(Some(Length::Px(240.0)))) }
    /// Greatest height: 256 px.
    #[inline(always)]
    fn max_h_64(self) -> Self { self.op(Op::MaxH(Some(Length::Px(256.0)))) }
    /// Greatest height: 288 px.
    #[inline(always)]
    fn max_h_72(self) -> Self { self.op(Op::MaxH(Some(Length::Px(288.0)))) }
    /// Greatest height: 320 px.
    #[inline(always)]
    fn max_h_80(self) -> Self { self.op(Op::MaxH(Some(Length::Px(320.0)))) }
    /// Greatest height: 384 px.
    #[inline(always)]
    fn max_h_96(self) -> Self { self.op(Op::MaxH(Some(Length::Px(384.0)))) }
    /// Greatest height: 448 px.
    #[inline(always)]
    fn max_h_112(self) -> Self { self.op(Op::MaxH(Some(Length::Px(448.0)))) }
    /// Greatest height: 512 px.
    #[inline(always)]
    fn max_h_128(self) -> Self { self.op(Op::MaxH(Some(Length::Px(512.0)))) }
    /// Greatest height: 1/2 of the parent's.
    #[inline(always)]
    fn max_h_1_2(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(1.0 / 2.0)))) }
    /// Greatest height: 1/3 of the parent's.
    #[inline(always)]
    fn max_h_1_3(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(1.0 / 3.0)))) }
    /// Greatest height: 2/3 of the parent's.
    #[inline(always)]
    fn max_h_2_3(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(2.0 / 3.0)))) }
    /// Greatest height: 1/4 of the parent's.
    #[inline(always)]
    fn max_h_1_4(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(1.0 / 4.0)))) }
    /// Greatest height: 2/4 of the parent's.
    #[inline(always)]
    fn max_h_2_4(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(2.0 / 4.0)))) }
    /// Greatest height: 3/4 of the parent's.
    #[inline(always)]
    fn max_h_3_4(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(3.0 / 4.0)))) }
    /// Greatest height: 1/5 of the parent's.
    #[inline(always)]
    fn max_h_1_5(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(1.0 / 5.0)))) }
    /// Greatest height: 2/5 of the parent's.
    #[inline(always)]
    fn max_h_2_5(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(2.0 / 5.0)))) }
    /// Greatest height: 3/5 of the parent's.
    #[inline(always)]
    fn max_h_3_5(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(3.0 / 5.0)))) }
    /// Greatest height: 4/5 of the parent's.
    #[inline(always)]
    fn max_h_4_5(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(4.0 / 5.0)))) }
    /// Greatest height: 1/6 of the parent's.
    #[inline(always)]
    fn max_h_1_6(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(1.0 / 6.0)))) }
    /// Greatest height: 5/6 of the parent's.
    #[inline(always)]
    fn max_h_5_6(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(5.0 / 6.0)))) }
    /// Greatest height: 1/12 of the parent's.
    #[inline(always)]
    fn max_h_1_12(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(1.0 / 12.0)))) }
    /// Greatest height: the parent's.
    #[inline(always)]
    fn max_h_full(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(1.0)))) }
    /// Greatest height: auto.
    #[inline(always)]
    fn max_h_auto(self) -> Self { self.op(Op::MaxH(Some(Length::Auto))) }
    /// Greatest width and height: 0 px.
    #[inline(always)]
    fn max_size_0(self) -> Self { self.op(Op::MaxW(Some(Length::Px(0.0)))).op(Op::MaxH(Some(Length::Px(0.0)))) }
    /// Greatest width and height: 1 px.
    #[inline(always)]
    fn max_size_px(self) -> Self { self.op(Op::MaxW(Some(Length::Px(1.0)))).op(Op::MaxH(Some(Length::Px(1.0)))) }
    /// Greatest width and height: 2 px.
    #[inline(always)]
    fn max_size_0p5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(2.0)))).op(Op::MaxH(Some(Length::Px(2.0)))) }
    /// Greatest width and height: 4 px.
    #[inline(always)]
    fn max_size_1(self) -> Self { self.op(Op::MaxW(Some(Length::Px(4.0)))).op(Op::MaxH(Some(Length::Px(4.0)))) }
    /// Greatest width and height: 6 px.
    #[inline(always)]
    fn max_size_1p5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(6.0)))).op(Op::MaxH(Some(Length::Px(6.0)))) }
    /// Greatest width and height: 8 px.
    #[inline(always)]
    fn max_size_2(self) -> Self { self.op(Op::MaxW(Some(Length::Px(8.0)))).op(Op::MaxH(Some(Length::Px(8.0)))) }
    /// Greatest width and height: 10 px.
    #[inline(always)]
    fn max_size_2p5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(10.0)))).op(Op::MaxH(Some(Length::Px(10.0)))) }
    /// Greatest width and height: 12 px.
    #[inline(always)]
    fn max_size_3(self) -> Self { self.op(Op::MaxW(Some(Length::Px(12.0)))).op(Op::MaxH(Some(Length::Px(12.0)))) }
    /// Greatest width and height: 14 px.
    #[inline(always)]
    fn max_size_3p5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(14.0)))).op(Op::MaxH(Some(Length::Px(14.0)))) }
    /// Greatest width and height: 16 px.
    #[inline(always)]
    fn max_size_4(self) -> Self { self.op(Op::MaxW(Some(Length::Px(16.0)))).op(Op::MaxH(Some(Length::Px(16.0)))) }
    /// Greatest width and height: 20 px.
    #[inline(always)]
    fn max_size_5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(20.0)))).op(Op::MaxH(Some(Length::Px(20.0)))) }
    /// Greatest width and height: 24 px.
    #[inline(always)]
    fn max_size_6(self) -> Self { self.op(Op::MaxW(Some(Length::Px(24.0)))).op(Op::MaxH(Some(Length::Px(24.0)))) }
    /// Greatest width and height: 28 px.
    #[inline(always)]
    fn max_size_7(self) -> Self { self.op(Op::MaxW(Some(Length::Px(28.0)))).op(Op::MaxH(Some(Length::Px(28.0)))) }
    /// Greatest width and height: 32 px.
    #[inline(always)]
    fn max_size_8(self) -> Self { self.op(Op::MaxW(Some(Length::Px(32.0)))).op(Op::MaxH(Some(Length::Px(32.0)))) }
    /// Greatest width and height: 36 px.
    #[inline(always)]
    fn max_size_9(self) -> Self { self.op(Op::MaxW(Some(Length::Px(36.0)))).op(Op::MaxH(Some(Length::Px(36.0)))) }
    /// Greatest width and height: 40 px.
    #[inline(always)]
    fn max_size_10(self) -> Self { self.op(Op::MaxW(Some(Length::Px(40.0)))).op(Op::MaxH(Some(Length::Px(40.0)))) }
    /// Greatest width and height: 44 px.
    #[inline(always)]
    fn max_size_11(self) -> Self { self.op(Op::MaxW(Some(Length::Px(44.0)))).op(Op::MaxH(Some(Length::Px(44.0)))) }
    /// Greatest width and height: 48 px.
    #[inline(always)]
    fn max_size_12(self) -> Self { self.op(Op::MaxW(Some(Length::Px(48.0)))).op(Op::MaxH(Some(Length::Px(48.0)))) }
    /// Greatest width and height: 56 px.
    #[inline(always)]
    fn max_size_14(self) -> Self { self.op(Op::MaxW(Some(Length::Px(56.0)))).op(Op::MaxH(Some(Length::Px(56.0)))) }
    /// Greatest width and height: 64 px.
    #[inline(always)]
    fn max_size_16(self) -> Self { self.op(Op::MaxW(Some(Length::Px(64.0)))).op(Op::MaxH(Some(Length::Px(64.0)))) }
    /// Greatest width and height: 80 px.
    #[inline(always)]
    fn max_size_20(self) -> Self { self.op(Op::MaxW(Some(Length::Px(80.0)))).op(Op::MaxH(Some(Length::Px(80.0)))) }
    /// Greatest width and height: 96 px.
    #[inline(always)]
    fn max_size_24(self) -> Self { self.op(Op::MaxW(Some(Length::Px(96.0)))).op(Op::MaxH(Some(Length::Px(96.0)))) }
    /// Greatest width and height: 112 px.
    #[inline(always)]
    fn max_size_28(self) -> Self { self.op(Op::MaxW(Some(Length::Px(112.0)))).op(Op::MaxH(Some(Length::Px(112.0)))) }
    /// Greatest width and height: 128 px.
    #[inline(always)]
    fn max_size_32(self) -> Self { self.op(Op::MaxW(Some(Length::Px(128.0)))).op(Op::MaxH(Some(Length::Px(128.0)))) }
    /// Greatest width and height: 144 px.
    #[inline(always)]
    fn max_size_36(self) -> Self { self.op(Op::MaxW(Some(Length::Px(144.0)))).op(Op::MaxH(Some(Length::Px(144.0)))) }
    /// Greatest width and height: 160 px.
    #[inline(always)]
    fn max_size_40(self) -> Self { self.op(Op::MaxW(Some(Length::Px(160.0)))).op(Op::MaxH(Some(Length::Px(160.0)))) }
    /// Greatest width and height: 176 px.
    #[inline(always)]
    fn max_size_44(self) -> Self { self.op(Op::MaxW(Some(Length::Px(176.0)))).op(Op::MaxH(Some(Length::Px(176.0)))) }
    /// Greatest width and height: 192 px.
    #[inline(always)]
    fn max_size_48(self) -> Self { self.op(Op::MaxW(Some(Length::Px(192.0)))).op(Op::MaxH(Some(Length::Px(192.0)))) }
    /// Greatest width and height: 208 px.
    #[inline(always)]
    fn max_size_52(self) -> Self { self.op(Op::MaxW(Some(Length::Px(208.0)))).op(Op::MaxH(Some(Length::Px(208.0)))) }
    /// Greatest width and height: 224 px.
    #[inline(always)]
    fn max_size_56(self) -> Self { self.op(Op::MaxW(Some(Length::Px(224.0)))).op(Op::MaxH(Some(Length::Px(224.0)))) }
    /// Greatest width and height: 240 px.
    #[inline(always)]
    fn max_size_60(self) -> Self { self.op(Op::MaxW(Some(Length::Px(240.0)))).op(Op::MaxH(Some(Length::Px(240.0)))) }
    /// Greatest width and height: 256 px.
    #[inline(always)]
    fn max_size_64(self) -> Self { self.op(Op::MaxW(Some(Length::Px(256.0)))).op(Op::MaxH(Some(Length::Px(256.0)))) }
    /// Greatest width and height: 288 px.
    #[inline(always)]
    fn max_size_72(self) -> Self { self.op(Op::MaxW(Some(Length::Px(288.0)))).op(Op::MaxH(Some(Length::Px(288.0)))) }
    /// Greatest width and height: 320 px.
    #[inline(always)]
    fn max_size_80(self) -> Self { self.op(Op::MaxW(Some(Length::Px(320.0)))).op(Op::MaxH(Some(Length::Px(320.0)))) }
    /// Greatest width and height: 384 px.
    #[inline(always)]
    fn max_size_96(self) -> Self { self.op(Op::MaxW(Some(Length::Px(384.0)))).op(Op::MaxH(Some(Length::Px(384.0)))) }
    /// Greatest width and height: 448 px.
    #[inline(always)]
    fn max_size_112(self) -> Self { self.op(Op::MaxW(Some(Length::Px(448.0)))).op(Op::MaxH(Some(Length::Px(448.0)))) }
    /// Greatest width and height: 512 px.
    #[inline(always)]
    fn max_size_128(self) -> Self { self.op(Op::MaxW(Some(Length::Px(512.0)))).op(Op::MaxH(Some(Length::Px(512.0)))) }
    /// Greatest width and height: 1/2 of the parent's.
    #[inline(always)]
    fn max_size_1_2(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(1.0 / 2.0)))).op(Op::MaxH(Some(Length::Frac(1.0 / 2.0)))) }
    /// Greatest width and height: 1/3 of the parent's.
    #[inline(always)]
    fn max_size_1_3(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(1.0 / 3.0)))).op(Op::MaxH(Some(Length::Frac(1.0 / 3.0)))) }
    /// Greatest width and height: 2/3 of the parent's.
    #[inline(always)]
    fn max_size_2_3(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(2.0 / 3.0)))).op(Op::MaxH(Some(Length::Frac(2.0 / 3.0)))) }
    /// Greatest width and height: 1/4 of the parent's.
    #[inline(always)]
    fn max_size_1_4(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(1.0 / 4.0)))).op(Op::MaxH(Some(Length::Frac(1.0 / 4.0)))) }
    /// Greatest width and height: 2/4 of the parent's.
    #[inline(always)]
    fn max_size_2_4(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(2.0 / 4.0)))).op(Op::MaxH(Some(Length::Frac(2.0 / 4.0)))) }
    /// Greatest width and height: 3/4 of the parent's.
    #[inline(always)]
    fn max_size_3_4(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(3.0 / 4.0)))).op(Op::MaxH(Some(Length::Frac(3.0 / 4.0)))) }
    /// Greatest width and height: 1/5 of the parent's.
    #[inline(always)]
    fn max_size_1_5(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(1.0 / 5.0)))).op(Op::MaxH(Some(Length::Frac(1.0 / 5.0)))) }
    /// Greatest width and height: 2/5 of the parent's.
    #[inline(always)]
    fn max_size_2_5(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(2.0 / 5.0)))).op(Op::MaxH(Some(Length::Frac(2.0 / 5.0)))) }
    /// Greatest width and height: 3/5 of the parent's.
    #[inline(always)]
    fn max_size_3_5(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(3.0 / 5.0)))).op(Op::MaxH(Some(Length::Frac(3.0 / 5.0)))) }
    /// Greatest width and height: 4/5 of the parent's.
    #[inline(always)]
    fn max_size_4_5(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(4.0 / 5.0)))).op(Op::MaxH(Some(Length::Frac(4.0 / 5.0)))) }
    /// Greatest width and height: 1/6 of the parent's.
    #[inline(always)]
    fn max_size_1_6(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(1.0 / 6.0)))).op(Op::MaxH(Some(Length::Frac(1.0 / 6.0)))) }
    /// Greatest width and height: 5/6 of the parent's.
    #[inline(always)]
    fn max_size_5_6(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(5.0 / 6.0)))).op(Op::MaxH(Some(Length::Frac(5.0 / 6.0)))) }
    /// Greatest width and height: 1/12 of the parent's.
    #[inline(always)]
    fn max_size_1_12(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(1.0 / 12.0)))).op(Op::MaxH(Some(Length::Frac(1.0 / 12.0)))) }
    /// Greatest width and height: the parent's.
    #[inline(always)]
    fn max_size_full(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(1.0)))).op(Op::MaxH(Some(Length::Frac(1.0)))) }
    /// Greatest width and height: auto.
    #[inline(always)]
    fn max_size_auto(self) -> Self { self.op(Op::MaxW(Some(Length::Auto))).op(Op::MaxH(Some(Length::Auto))) }
    /// Padding: 0 px.
    #[inline(always)]
    fn p_0(self) -> Self { self.op(Op::Padding(ALL, 0.0)) }
    /// Padding: 1 px.
    #[inline(always)]
    fn p_px(self) -> Self { self.op(Op::Padding(ALL, 1.0)) }
    /// Padding: 2 px.
    #[inline(always)]
    fn p_0p5(self) -> Self { self.op(Op::Padding(ALL, 2.0)) }
    /// Padding: 4 px.
    #[inline(always)]
    fn p_1(self) -> Self { self.op(Op::Padding(ALL, 4.0)) }
    /// Padding: 6 px.
    #[inline(always)]
    fn p_1p5(self) -> Self { self.op(Op::Padding(ALL, 6.0)) }
    /// Padding: 8 px.
    #[inline(always)]
    fn p_2(self) -> Self { self.op(Op::Padding(ALL, 8.0)) }
    /// Padding: 10 px.
    #[inline(always)]
    fn p_2p5(self) -> Self { self.op(Op::Padding(ALL, 10.0)) }
    /// Padding: 12 px.
    #[inline(always)]
    fn p_3(self) -> Self { self.op(Op::Padding(ALL, 12.0)) }
    /// Padding: 14 px.
    #[inline(always)]
    fn p_3p5(self) -> Self { self.op(Op::Padding(ALL, 14.0)) }
    /// Padding: 16 px.
    #[inline(always)]
    fn p_4(self) -> Self { self.op(Op::Padding(ALL, 16.0)) }
    /// Padding: 20 px.
    #[inline(always)]
    fn p_5(self) -> Self { self.op(Op::Padding(ALL, 20.0)) }
    /// Padding: 24 px.
    #[inline(always)]
    fn p_6(self) -> Self { self.op(Op::Padding(ALL, 24.0)) }
    /// Padding: 28 px.
    #[inline(always)]
    fn p_7(self) -> Self { self.op(Op::Padding(ALL, 28.0)) }
    /// Padding: 32 px.
    #[inline(always)]
    fn p_8(self) -> Self { self.op(Op::Padding(ALL, 32.0)) }
    /// Padding: 36 px.
    #[inline(always)]
    fn p_9(self) -> Self { self.op(Op::Padding(ALL, 36.0)) }
    /// Padding: 40 px.
    #[inline(always)]
    fn p_10(self) -> Self { self.op(Op::Padding(ALL, 40.0)) }
    /// Padding: 44 px.
    #[inline(always)]
    fn p_11(self) -> Self { self.op(Op::Padding(ALL, 44.0)) }
    /// Padding: 48 px.
    #[inline(always)]
    fn p_12(self) -> Self { self.op(Op::Padding(ALL, 48.0)) }
    /// Padding: 56 px.
    #[inline(always)]
    fn p_14(self) -> Self { self.op(Op::Padding(ALL, 56.0)) }
    /// Padding: 64 px.
    #[inline(always)]
    fn p_16(self) -> Self { self.op(Op::Padding(ALL, 64.0)) }
    /// Padding: 80 px.
    #[inline(always)]
    fn p_20(self) -> Self { self.op(Op::Padding(ALL, 80.0)) }
    /// Padding: 96 px.
    #[inline(always)]
    fn p_24(self) -> Self { self.op(Op::Padding(ALL, 96.0)) }
    /// Padding: 112 px.
    #[inline(always)]
    fn p_28(self) -> Self { self.op(Op::Padding(ALL, 112.0)) }
    /// Padding: 128 px.
    #[inline(always)]
    fn p_32(self) -> Self { self.op(Op::Padding(ALL, 128.0)) }
    /// Padding: 144 px.
    #[inline(always)]
    fn p_36(self) -> Self { self.op(Op::Padding(ALL, 144.0)) }
    /// Padding: 160 px.
    #[inline(always)]
    fn p_40(self) -> Self { self.op(Op::Padding(ALL, 160.0)) }
    /// Padding: 176 px.
    #[inline(always)]
    fn p_44(self) -> Self { self.op(Op::Padding(ALL, 176.0)) }
    /// Padding: 192 px.
    #[inline(always)]
    fn p_48(self) -> Self { self.op(Op::Padding(ALL, 192.0)) }
    /// Padding: 208 px.
    #[inline(always)]
    fn p_52(self) -> Self { self.op(Op::Padding(ALL, 208.0)) }
    /// Padding: 224 px.
    #[inline(always)]
    fn p_56(self) -> Self { self.op(Op::Padding(ALL, 224.0)) }
    /// Padding: 240 px.
    #[inline(always)]
    fn p_60(self) -> Self { self.op(Op::Padding(ALL, 240.0)) }
    /// Padding: 256 px.
    #[inline(always)]
    fn p_64(self) -> Self { self.op(Op::Padding(ALL, 256.0)) }
    /// Padding: 288 px.
    #[inline(always)]
    fn p_72(self) -> Self { self.op(Op::Padding(ALL, 288.0)) }
    /// Padding: 320 px.
    #[inline(always)]
    fn p_80(self) -> Self { self.op(Op::Padding(ALL, 320.0)) }
    /// Padding: 384 px.
    #[inline(always)]
    fn p_96(self) -> Self { self.op(Op::Padding(ALL, 384.0)) }
    /// Padding: 448 px.
    #[inline(always)]
    fn p_112(self) -> Self { self.op(Op::Padding(ALL, 448.0)) }
    /// Padding: 512 px.
    #[inline(always)]
    fn p_128(self) -> Self { self.op(Op::Padding(ALL, 512.0)) }
    /// Top padding: 0 px.
    #[inline(always)]
    fn pt_0(self) -> Self { self.op(Op::Padding(T, 0.0)) }
    /// Top padding: 1 px.
    #[inline(always)]
    fn pt_px(self) -> Self { self.op(Op::Padding(T, 1.0)) }
    /// Top padding: 2 px.
    #[inline(always)]
    fn pt_0p5(self) -> Self { self.op(Op::Padding(T, 2.0)) }
    /// Top padding: 4 px.
    #[inline(always)]
    fn pt_1(self) -> Self { self.op(Op::Padding(T, 4.0)) }
    /// Top padding: 6 px.
    #[inline(always)]
    fn pt_1p5(self) -> Self { self.op(Op::Padding(T, 6.0)) }
    /// Top padding: 8 px.
    #[inline(always)]
    fn pt_2(self) -> Self { self.op(Op::Padding(T, 8.0)) }
    /// Top padding: 10 px.
    #[inline(always)]
    fn pt_2p5(self) -> Self { self.op(Op::Padding(T, 10.0)) }
    /// Top padding: 12 px.
    #[inline(always)]
    fn pt_3(self) -> Self { self.op(Op::Padding(T, 12.0)) }
    /// Top padding: 14 px.
    #[inline(always)]
    fn pt_3p5(self) -> Self { self.op(Op::Padding(T, 14.0)) }
    /// Top padding: 16 px.
    #[inline(always)]
    fn pt_4(self) -> Self { self.op(Op::Padding(T, 16.0)) }
    /// Top padding: 20 px.
    #[inline(always)]
    fn pt_5(self) -> Self { self.op(Op::Padding(T, 20.0)) }
    /// Top padding: 24 px.
    #[inline(always)]
    fn pt_6(self) -> Self { self.op(Op::Padding(T, 24.0)) }
    /// Top padding: 28 px.
    #[inline(always)]
    fn pt_7(self) -> Self { self.op(Op::Padding(T, 28.0)) }
    /// Top padding: 32 px.
    #[inline(always)]
    fn pt_8(self) -> Self { self.op(Op::Padding(T, 32.0)) }
    /// Top padding: 36 px.
    #[inline(always)]
    fn pt_9(self) -> Self { self.op(Op::Padding(T, 36.0)) }
    /// Top padding: 40 px.
    #[inline(always)]
    fn pt_10(self) -> Self { self.op(Op::Padding(T, 40.0)) }
    /// Top padding: 44 px.
    #[inline(always)]
    fn pt_11(self) -> Self { self.op(Op::Padding(T, 44.0)) }
    /// Top padding: 48 px.
    #[inline(always)]
    fn pt_12(self) -> Self { self.op(Op::Padding(T, 48.0)) }
    /// Top padding: 56 px.
    #[inline(always)]
    fn pt_14(self) -> Self { self.op(Op::Padding(T, 56.0)) }
    /// Top padding: 64 px.
    #[inline(always)]
    fn pt_16(self) -> Self { self.op(Op::Padding(T, 64.0)) }
    /// Top padding: 80 px.
    #[inline(always)]
    fn pt_20(self) -> Self { self.op(Op::Padding(T, 80.0)) }
    /// Top padding: 96 px.
    #[inline(always)]
    fn pt_24(self) -> Self { self.op(Op::Padding(T, 96.0)) }
    /// Top padding: 112 px.
    #[inline(always)]
    fn pt_28(self) -> Self { self.op(Op::Padding(T, 112.0)) }
    /// Top padding: 128 px.
    #[inline(always)]
    fn pt_32(self) -> Self { self.op(Op::Padding(T, 128.0)) }
    /// Top padding: 144 px.
    #[inline(always)]
    fn pt_36(self) -> Self { self.op(Op::Padding(T, 144.0)) }
    /// Top padding: 160 px.
    #[inline(always)]
    fn pt_40(self) -> Self { self.op(Op::Padding(T, 160.0)) }
    /// Top padding: 176 px.
    #[inline(always)]
    fn pt_44(self) -> Self { self.op(Op::Padding(T, 176.0)) }
    /// Top padding: 192 px.
    #[inline(always)]
    fn pt_48(self) -> Self { self.op(Op::Padding(T, 192.0)) }
    /// Top padding: 208 px.
    #[inline(always)]
    fn pt_52(self) -> Self { self.op(Op::Padding(T, 208.0)) }
    /// Top padding: 224 px.
    #[inline(always)]
    fn pt_56(self) -> Self { self.op(Op::Padding(T, 224.0)) }
    /// Top padding: 240 px.
    #[inline(always)]
    fn pt_60(self) -> Self { self.op(Op::Padding(T, 240.0)) }
    /// Top padding: 256 px.
    #[inline(always)]
    fn pt_64(self) -> Self { self.op(Op::Padding(T, 256.0)) }
    /// Top padding: 288 px.
    #[inline(always)]
    fn pt_72(self) -> Self { self.op(Op::Padding(T, 288.0)) }
    /// Top padding: 320 px.
    #[inline(always)]
    fn pt_80(self) -> Self { self.op(Op::Padding(T, 320.0)) }
    /// Top padding: 384 px.
    #[inline(always)]
    fn pt_96(self) -> Self { self.op(Op::Padding(T, 384.0)) }
    /// Top padding: 448 px.
    #[inline(always)]
    fn pt_112(self) -> Self { self.op(Op::Padding(T, 448.0)) }
    /// Top padding: 512 px.
    #[inline(always)]
    fn pt_128(self) -> Self { self.op(Op::Padding(T, 512.0)) }
    /// Right padding: 0 px.
    #[inline(always)]
    fn pr_0(self) -> Self { self.op(Op::Padding(R, 0.0)) }
    /// Right padding: 1 px.
    #[inline(always)]
    fn pr_px(self) -> Self { self.op(Op::Padding(R, 1.0)) }
    /// Right padding: 2 px.
    #[inline(always)]
    fn pr_0p5(self) -> Self { self.op(Op::Padding(R, 2.0)) }
    /// Right padding: 4 px.
    #[inline(always)]
    fn pr_1(self) -> Self { self.op(Op::Padding(R, 4.0)) }
    /// Right padding: 6 px.
    #[inline(always)]
    fn pr_1p5(self) -> Self { self.op(Op::Padding(R, 6.0)) }
    /// Right padding: 8 px.
    #[inline(always)]
    fn pr_2(self) -> Self { self.op(Op::Padding(R, 8.0)) }
    /// Right padding: 10 px.
    #[inline(always)]
    fn pr_2p5(self) -> Self { self.op(Op::Padding(R, 10.0)) }
    /// Right padding: 12 px.
    #[inline(always)]
    fn pr_3(self) -> Self { self.op(Op::Padding(R, 12.0)) }
    /// Right padding: 14 px.
    #[inline(always)]
    fn pr_3p5(self) -> Self { self.op(Op::Padding(R, 14.0)) }
    /// Right padding: 16 px.
    #[inline(always)]
    fn pr_4(self) -> Self { self.op(Op::Padding(R, 16.0)) }
    /// Right padding: 20 px.
    #[inline(always)]
    fn pr_5(self) -> Self { self.op(Op::Padding(R, 20.0)) }
    /// Right padding: 24 px.
    #[inline(always)]
    fn pr_6(self) -> Self { self.op(Op::Padding(R, 24.0)) }
    /// Right padding: 28 px.
    #[inline(always)]
    fn pr_7(self) -> Self { self.op(Op::Padding(R, 28.0)) }
    /// Right padding: 32 px.
    #[inline(always)]
    fn pr_8(self) -> Self { self.op(Op::Padding(R, 32.0)) }
    /// Right padding: 36 px.
    #[inline(always)]
    fn pr_9(self) -> Self { self.op(Op::Padding(R, 36.0)) }
    /// Right padding: 40 px.
    #[inline(always)]
    fn pr_10(self) -> Self { self.op(Op::Padding(R, 40.0)) }
    /// Right padding: 44 px.
    #[inline(always)]
    fn pr_11(self) -> Self { self.op(Op::Padding(R, 44.0)) }
    /// Right padding: 48 px.
    #[inline(always)]
    fn pr_12(self) -> Self { self.op(Op::Padding(R, 48.0)) }
    /// Right padding: 56 px.
    #[inline(always)]
    fn pr_14(self) -> Self { self.op(Op::Padding(R, 56.0)) }
    /// Right padding: 64 px.
    #[inline(always)]
    fn pr_16(self) -> Self { self.op(Op::Padding(R, 64.0)) }
    /// Right padding: 80 px.
    #[inline(always)]
    fn pr_20(self) -> Self { self.op(Op::Padding(R, 80.0)) }
    /// Right padding: 96 px.
    #[inline(always)]
    fn pr_24(self) -> Self { self.op(Op::Padding(R, 96.0)) }
    /// Right padding: 112 px.
    #[inline(always)]
    fn pr_28(self) -> Self { self.op(Op::Padding(R, 112.0)) }
    /// Right padding: 128 px.
    #[inline(always)]
    fn pr_32(self) -> Self { self.op(Op::Padding(R, 128.0)) }
    /// Right padding: 144 px.
    #[inline(always)]
    fn pr_36(self) -> Self { self.op(Op::Padding(R, 144.0)) }
    /// Right padding: 160 px.
    #[inline(always)]
    fn pr_40(self) -> Self { self.op(Op::Padding(R, 160.0)) }
    /// Right padding: 176 px.
    #[inline(always)]
    fn pr_44(self) -> Self { self.op(Op::Padding(R, 176.0)) }
    /// Right padding: 192 px.
    #[inline(always)]
    fn pr_48(self) -> Self { self.op(Op::Padding(R, 192.0)) }
    /// Right padding: 208 px.
    #[inline(always)]
    fn pr_52(self) -> Self { self.op(Op::Padding(R, 208.0)) }
    /// Right padding: 224 px.
    #[inline(always)]
    fn pr_56(self) -> Self { self.op(Op::Padding(R, 224.0)) }
    /// Right padding: 240 px.
    #[inline(always)]
    fn pr_60(self) -> Self { self.op(Op::Padding(R, 240.0)) }
    /// Right padding: 256 px.
    #[inline(always)]
    fn pr_64(self) -> Self { self.op(Op::Padding(R, 256.0)) }
    /// Right padding: 288 px.
    #[inline(always)]
    fn pr_72(self) -> Self { self.op(Op::Padding(R, 288.0)) }
    /// Right padding: 320 px.
    #[inline(always)]
    fn pr_80(self) -> Self { self.op(Op::Padding(R, 320.0)) }
    /// Right padding: 384 px.
    #[inline(always)]
    fn pr_96(self) -> Self { self.op(Op::Padding(R, 384.0)) }
    /// Right padding: 448 px.
    #[inline(always)]
    fn pr_112(self) -> Self { self.op(Op::Padding(R, 448.0)) }
    /// Right padding: 512 px.
    #[inline(always)]
    fn pr_128(self) -> Self { self.op(Op::Padding(R, 512.0)) }
    /// Bottom padding: 0 px.
    #[inline(always)]
    fn pb_0(self) -> Self { self.op(Op::Padding(B, 0.0)) }
    /// Bottom padding: 1 px.
    #[inline(always)]
    fn pb_px(self) -> Self { self.op(Op::Padding(B, 1.0)) }
    /// Bottom padding: 2 px.
    #[inline(always)]
    fn pb_0p5(self) -> Self { self.op(Op::Padding(B, 2.0)) }
    /// Bottom padding: 4 px.
    #[inline(always)]
    fn pb_1(self) -> Self { self.op(Op::Padding(B, 4.0)) }
    /// Bottom padding: 6 px.
    #[inline(always)]
    fn pb_1p5(self) -> Self { self.op(Op::Padding(B, 6.0)) }
    /// Bottom padding: 8 px.
    #[inline(always)]
    fn pb_2(self) -> Self { self.op(Op::Padding(B, 8.0)) }
    /// Bottom padding: 10 px.
    #[inline(always)]
    fn pb_2p5(self) -> Self { self.op(Op::Padding(B, 10.0)) }
    /// Bottom padding: 12 px.
    #[inline(always)]
    fn pb_3(self) -> Self { self.op(Op::Padding(B, 12.0)) }
    /// Bottom padding: 14 px.
    #[inline(always)]
    fn pb_3p5(self) -> Self { self.op(Op::Padding(B, 14.0)) }
    /// Bottom padding: 16 px.
    #[inline(always)]
    fn pb_4(self) -> Self { self.op(Op::Padding(B, 16.0)) }
    /// Bottom padding: 20 px.
    #[inline(always)]
    fn pb_5(self) -> Self { self.op(Op::Padding(B, 20.0)) }
    /// Bottom padding: 24 px.
    #[inline(always)]
    fn pb_6(self) -> Self { self.op(Op::Padding(B, 24.0)) }
    /// Bottom padding: 28 px.
    #[inline(always)]
    fn pb_7(self) -> Self { self.op(Op::Padding(B, 28.0)) }
    /// Bottom padding: 32 px.
    #[inline(always)]
    fn pb_8(self) -> Self { self.op(Op::Padding(B, 32.0)) }
    /// Bottom padding: 36 px.
    #[inline(always)]
    fn pb_9(self) -> Self { self.op(Op::Padding(B, 36.0)) }
    /// Bottom padding: 40 px.
    #[inline(always)]
    fn pb_10(self) -> Self { self.op(Op::Padding(B, 40.0)) }
    /// Bottom padding: 44 px.
    #[inline(always)]
    fn pb_11(self) -> Self { self.op(Op::Padding(B, 44.0)) }
    /// Bottom padding: 48 px.
    #[inline(always)]
    fn pb_12(self) -> Self { self.op(Op::Padding(B, 48.0)) }
    /// Bottom padding: 56 px.
    #[inline(always)]
    fn pb_14(self) -> Self { self.op(Op::Padding(B, 56.0)) }
    /// Bottom padding: 64 px.
    #[inline(always)]
    fn pb_16(self) -> Self { self.op(Op::Padding(B, 64.0)) }
    /// Bottom padding: 80 px.
    #[inline(always)]
    fn pb_20(self) -> Self { self.op(Op::Padding(B, 80.0)) }
    /// Bottom padding: 96 px.
    #[inline(always)]
    fn pb_24(self) -> Self { self.op(Op::Padding(B, 96.0)) }
    /// Bottom padding: 112 px.
    #[inline(always)]
    fn pb_28(self) -> Self { self.op(Op::Padding(B, 112.0)) }
    /// Bottom padding: 128 px.
    #[inline(always)]
    fn pb_32(self) -> Self { self.op(Op::Padding(B, 128.0)) }
    /// Bottom padding: 144 px.
    #[inline(always)]
    fn pb_36(self) -> Self { self.op(Op::Padding(B, 144.0)) }
    /// Bottom padding: 160 px.
    #[inline(always)]
    fn pb_40(self) -> Self { self.op(Op::Padding(B, 160.0)) }
    /// Bottom padding: 176 px.
    #[inline(always)]
    fn pb_44(self) -> Self { self.op(Op::Padding(B, 176.0)) }
    /// Bottom padding: 192 px.
    #[inline(always)]
    fn pb_48(self) -> Self { self.op(Op::Padding(B, 192.0)) }
    /// Bottom padding: 208 px.
    #[inline(always)]
    fn pb_52(self) -> Self { self.op(Op::Padding(B, 208.0)) }
    /// Bottom padding: 224 px.
    #[inline(always)]
    fn pb_56(self) -> Self { self.op(Op::Padding(B, 224.0)) }
    /// Bottom padding: 240 px.
    #[inline(always)]
    fn pb_60(self) -> Self { self.op(Op::Padding(B, 240.0)) }
    /// Bottom padding: 256 px.
    #[inline(always)]
    fn pb_64(self) -> Self { self.op(Op::Padding(B, 256.0)) }
    /// Bottom padding: 288 px.
    #[inline(always)]
    fn pb_72(self) -> Self { self.op(Op::Padding(B, 288.0)) }
    /// Bottom padding: 320 px.
    #[inline(always)]
    fn pb_80(self) -> Self { self.op(Op::Padding(B, 320.0)) }
    /// Bottom padding: 384 px.
    #[inline(always)]
    fn pb_96(self) -> Self { self.op(Op::Padding(B, 384.0)) }
    /// Bottom padding: 448 px.
    #[inline(always)]
    fn pb_112(self) -> Self { self.op(Op::Padding(B, 448.0)) }
    /// Bottom padding: 512 px.
    #[inline(always)]
    fn pb_128(self) -> Self { self.op(Op::Padding(B, 512.0)) }
    /// Left padding: 0 px.
    #[inline(always)]
    fn pl_0(self) -> Self { self.op(Op::Padding(L, 0.0)) }
    /// Left padding: 1 px.
    #[inline(always)]
    fn pl_px(self) -> Self { self.op(Op::Padding(L, 1.0)) }
    /// Left padding: 2 px.
    #[inline(always)]
    fn pl_0p5(self) -> Self { self.op(Op::Padding(L, 2.0)) }
    /// Left padding: 4 px.
    #[inline(always)]
    fn pl_1(self) -> Self { self.op(Op::Padding(L, 4.0)) }
    /// Left padding: 6 px.
    #[inline(always)]
    fn pl_1p5(self) -> Self { self.op(Op::Padding(L, 6.0)) }
    /// Left padding: 8 px.
    #[inline(always)]
    fn pl_2(self) -> Self { self.op(Op::Padding(L, 8.0)) }
    /// Left padding: 10 px.
    #[inline(always)]
    fn pl_2p5(self) -> Self { self.op(Op::Padding(L, 10.0)) }
    /// Left padding: 12 px.
    #[inline(always)]
    fn pl_3(self) -> Self { self.op(Op::Padding(L, 12.0)) }
    /// Left padding: 14 px.
    #[inline(always)]
    fn pl_3p5(self) -> Self { self.op(Op::Padding(L, 14.0)) }
    /// Left padding: 16 px.
    #[inline(always)]
    fn pl_4(self) -> Self { self.op(Op::Padding(L, 16.0)) }
    /// Left padding: 20 px.
    #[inline(always)]
    fn pl_5(self) -> Self { self.op(Op::Padding(L, 20.0)) }
    /// Left padding: 24 px.
    #[inline(always)]
    fn pl_6(self) -> Self { self.op(Op::Padding(L, 24.0)) }
    /// Left padding: 28 px.
    #[inline(always)]
    fn pl_7(self) -> Self { self.op(Op::Padding(L, 28.0)) }
    /// Left padding: 32 px.
    #[inline(always)]
    fn pl_8(self) -> Self { self.op(Op::Padding(L, 32.0)) }
    /// Left padding: 36 px.
    #[inline(always)]
    fn pl_9(self) -> Self { self.op(Op::Padding(L, 36.0)) }
    /// Left padding: 40 px.
    #[inline(always)]
    fn pl_10(self) -> Self { self.op(Op::Padding(L, 40.0)) }
    /// Left padding: 44 px.
    #[inline(always)]
    fn pl_11(self) -> Self { self.op(Op::Padding(L, 44.0)) }
    /// Left padding: 48 px.
    #[inline(always)]
    fn pl_12(self) -> Self { self.op(Op::Padding(L, 48.0)) }
    /// Left padding: 56 px.
    #[inline(always)]
    fn pl_14(self) -> Self { self.op(Op::Padding(L, 56.0)) }
    /// Left padding: 64 px.
    #[inline(always)]
    fn pl_16(self) -> Self { self.op(Op::Padding(L, 64.0)) }
    /// Left padding: 80 px.
    #[inline(always)]
    fn pl_20(self) -> Self { self.op(Op::Padding(L, 80.0)) }
    /// Left padding: 96 px.
    #[inline(always)]
    fn pl_24(self) -> Self { self.op(Op::Padding(L, 96.0)) }
    /// Left padding: 112 px.
    #[inline(always)]
    fn pl_28(self) -> Self { self.op(Op::Padding(L, 112.0)) }
    /// Left padding: 128 px.
    #[inline(always)]
    fn pl_32(self) -> Self { self.op(Op::Padding(L, 128.0)) }
    /// Left padding: 144 px.
    #[inline(always)]
    fn pl_36(self) -> Self { self.op(Op::Padding(L, 144.0)) }
    /// Left padding: 160 px.
    #[inline(always)]
    fn pl_40(self) -> Self { self.op(Op::Padding(L, 160.0)) }
    /// Left padding: 176 px.
    #[inline(always)]
    fn pl_44(self) -> Self { self.op(Op::Padding(L, 176.0)) }
    /// Left padding: 192 px.
    #[inline(always)]
    fn pl_48(self) -> Self { self.op(Op::Padding(L, 192.0)) }
    /// Left padding: 208 px.
    #[inline(always)]
    fn pl_52(self) -> Self { self.op(Op::Padding(L, 208.0)) }
    /// Left padding: 224 px.
    #[inline(always)]
    fn pl_56(self) -> Self { self.op(Op::Padding(L, 224.0)) }
    /// Left padding: 240 px.
    #[inline(always)]
    fn pl_60(self) -> Self { self.op(Op::Padding(L, 240.0)) }
    /// Left padding: 256 px.
    #[inline(always)]
    fn pl_64(self) -> Self { self.op(Op::Padding(L, 256.0)) }
    /// Left padding: 288 px.
    #[inline(always)]
    fn pl_72(self) -> Self { self.op(Op::Padding(L, 288.0)) }
    /// Left padding: 320 px.
    #[inline(always)]
    fn pl_80(self) -> Self { self.op(Op::Padding(L, 320.0)) }
    /// Left padding: 384 px.
    #[inline(always)]
    fn pl_96(self) -> Self { self.op(Op::Padding(L, 384.0)) }
    /// Left padding: 448 px.
    #[inline(always)]
    fn pl_112(self) -> Self { self.op(Op::Padding(L, 448.0)) }
    /// Left padding: 512 px.
    #[inline(always)]
    fn pl_128(self) -> Self { self.op(Op::Padding(L, 512.0)) }
    /// Left and right padding: 0 px.
    #[inline(always)]
    fn px_0(self) -> Self { self.op(Op::Padding(L | R, 0.0)) }
    /// Left and right padding: 1 px.
    #[inline(always)]
    fn px_px(self) -> Self { self.op(Op::Padding(L | R, 1.0)) }
    /// Left and right padding: 2 px.
    #[inline(always)]
    fn px_0p5(self) -> Self { self.op(Op::Padding(L | R, 2.0)) }
    /// Left and right padding: 4 px.
    #[inline(always)]
    fn px_1(self) -> Self { self.op(Op::Padding(L | R, 4.0)) }
    /// Left and right padding: 6 px.
    #[inline(always)]
    fn px_1p5(self) -> Self { self.op(Op::Padding(L | R, 6.0)) }
    /// Left and right padding: 8 px.
    #[inline(always)]
    fn px_2(self) -> Self { self.op(Op::Padding(L | R, 8.0)) }
    /// Left and right padding: 10 px.
    #[inline(always)]
    fn px_2p5(self) -> Self { self.op(Op::Padding(L | R, 10.0)) }
    /// Left and right padding: 12 px.
    #[inline(always)]
    fn px_3(self) -> Self { self.op(Op::Padding(L | R, 12.0)) }
    /// Left and right padding: 14 px.
    #[inline(always)]
    fn px_3p5(self) -> Self { self.op(Op::Padding(L | R, 14.0)) }
    /// Left and right padding: 16 px.
    #[inline(always)]
    fn px_4(self) -> Self { self.op(Op::Padding(L | R, 16.0)) }
    /// Left and right padding: 20 px.
    #[inline(always)]
    fn px_5(self) -> Self { self.op(Op::Padding(L | R, 20.0)) }
    /// Left and right padding: 24 px.
    #[inline(always)]
    fn px_6(self) -> Self { self.op(Op::Padding(L | R, 24.0)) }
    /// Left and right padding: 28 px.
    #[inline(always)]
    fn px_7(self) -> Self { self.op(Op::Padding(L | R, 28.0)) }
    /// Left and right padding: 32 px.
    #[inline(always)]
    fn px_8(self) -> Self { self.op(Op::Padding(L | R, 32.0)) }
    /// Left and right padding: 36 px.
    #[inline(always)]
    fn px_9(self) -> Self { self.op(Op::Padding(L | R, 36.0)) }
    /// Left and right padding: 40 px.
    #[inline(always)]
    fn px_10(self) -> Self { self.op(Op::Padding(L | R, 40.0)) }
    /// Left and right padding: 44 px.
    #[inline(always)]
    fn px_11(self) -> Self { self.op(Op::Padding(L | R, 44.0)) }
    /// Left and right padding: 48 px.
    #[inline(always)]
    fn px_12(self) -> Self { self.op(Op::Padding(L | R, 48.0)) }
    /// Left and right padding: 56 px.
    #[inline(always)]
    fn px_14(self) -> Self { self.op(Op::Padding(L | R, 56.0)) }
    /// Left and right padding: 64 px.
    #[inline(always)]
    fn px_16(self) -> Self { self.op(Op::Padding(L | R, 64.0)) }
    /// Left and right padding: 80 px.
    #[inline(always)]
    fn px_20(self) -> Self { self.op(Op::Padding(L | R, 80.0)) }
    /// Left and right padding: 96 px.
    #[inline(always)]
    fn px_24(self) -> Self { self.op(Op::Padding(L | R, 96.0)) }
    /// Left and right padding: 112 px.
    #[inline(always)]
    fn px_28(self) -> Self { self.op(Op::Padding(L | R, 112.0)) }
    /// Left and right padding: 128 px.
    #[inline(always)]
    fn px_32(self) -> Self { self.op(Op::Padding(L | R, 128.0)) }
    /// Left and right padding: 144 px.
    #[inline(always)]
    fn px_36(self) -> Self { self.op(Op::Padding(L | R, 144.0)) }
    /// Left and right padding: 160 px.
    #[inline(always)]
    fn px_40(self) -> Self { self.op(Op::Padding(L | R, 160.0)) }
    /// Left and right padding: 176 px.
    #[inline(always)]
    fn px_44(self) -> Self { self.op(Op::Padding(L | R, 176.0)) }
    /// Left and right padding: 192 px.
    #[inline(always)]
    fn px_48(self) -> Self { self.op(Op::Padding(L | R, 192.0)) }
    /// Left and right padding: 208 px.
    #[inline(always)]
    fn px_52(self) -> Self { self.op(Op::Padding(L | R, 208.0)) }
    /// Left and right padding: 224 px.
    #[inline(always)]
    fn px_56(self) -> Self { self.op(Op::Padding(L | R, 224.0)) }
    /// Left and right padding: 240 px.
    #[inline(always)]
    fn px_60(self) -> Self { self.op(Op::Padding(L | R, 240.0)) }
    /// Left and right padding: 256 px.
    #[inline(always)]
    fn px_64(self) -> Self { self.op(Op::Padding(L | R, 256.0)) }
    /// Left and right padding: 288 px.
    #[inline(always)]
    fn px_72(self) -> Self { self.op(Op::Padding(L | R, 288.0)) }
    /// Left and right padding: 320 px.
    #[inline(always)]
    fn px_80(self) -> Self { self.op(Op::Padding(L | R, 320.0)) }
    /// Left and right padding: 384 px.
    #[inline(always)]
    fn px_96(self) -> Self { self.op(Op::Padding(L | R, 384.0)) }
    /// Left and right padding: 448 px.
    #[inline(always)]
    fn px_112(self) -> Self { self.op(Op::Padding(L | R, 448.0)) }
    /// Left and right padding: 512 px.
    #[inline(always)]
    fn px_128(self) -> Self { self.op(Op::Padding(L | R, 512.0)) }
    /// Top and bottom padding: 0 px.
    #[inline(always)]
    fn py_0(self) -> Self { self.op(Op::Padding(T | B, 0.0)) }
    /// Top and bottom padding: 1 px.
    #[inline(always)]
    fn py_px(self) -> Self { self.op(Op::Padding(T | B, 1.0)) }
    /// Top and bottom padding: 2 px.
    #[inline(always)]
    fn py_0p5(self) -> Self { self.op(Op::Padding(T | B, 2.0)) }
    /// Top and bottom padding: 4 px.
    #[inline(always)]
    fn py_1(self) -> Self { self.op(Op::Padding(T | B, 4.0)) }
    /// Top and bottom padding: 6 px.
    #[inline(always)]
    fn py_1p5(self) -> Self { self.op(Op::Padding(T | B, 6.0)) }
    /// Top and bottom padding: 8 px.
    #[inline(always)]
    fn py_2(self) -> Self { self.op(Op::Padding(T | B, 8.0)) }
    /// Top and bottom padding: 10 px.
    #[inline(always)]
    fn py_2p5(self) -> Self { self.op(Op::Padding(T | B, 10.0)) }
    /// Top and bottom padding: 12 px.
    #[inline(always)]
    fn py_3(self) -> Self { self.op(Op::Padding(T | B, 12.0)) }
    /// Top and bottom padding: 14 px.
    #[inline(always)]
    fn py_3p5(self) -> Self { self.op(Op::Padding(T | B, 14.0)) }
    /// Top and bottom padding: 16 px.
    #[inline(always)]
    fn py_4(self) -> Self { self.op(Op::Padding(T | B, 16.0)) }
    /// Top and bottom padding: 20 px.
    #[inline(always)]
    fn py_5(self) -> Self { self.op(Op::Padding(T | B, 20.0)) }
    /// Top and bottom padding: 24 px.
    #[inline(always)]
    fn py_6(self) -> Self { self.op(Op::Padding(T | B, 24.0)) }
    /// Top and bottom padding: 28 px.
    #[inline(always)]
    fn py_7(self) -> Self { self.op(Op::Padding(T | B, 28.0)) }
    /// Top and bottom padding: 32 px.
    #[inline(always)]
    fn py_8(self) -> Self { self.op(Op::Padding(T | B, 32.0)) }
    /// Top and bottom padding: 36 px.
    #[inline(always)]
    fn py_9(self) -> Self { self.op(Op::Padding(T | B, 36.0)) }
    /// Top and bottom padding: 40 px.
    #[inline(always)]
    fn py_10(self) -> Self { self.op(Op::Padding(T | B, 40.0)) }
    /// Top and bottom padding: 44 px.
    #[inline(always)]
    fn py_11(self) -> Self { self.op(Op::Padding(T | B, 44.0)) }
    /// Top and bottom padding: 48 px.
    #[inline(always)]
    fn py_12(self) -> Self { self.op(Op::Padding(T | B, 48.0)) }
    /// Top and bottom padding: 56 px.
    #[inline(always)]
    fn py_14(self) -> Self { self.op(Op::Padding(T | B, 56.0)) }
    /// Top and bottom padding: 64 px.
    #[inline(always)]
    fn py_16(self) -> Self { self.op(Op::Padding(T | B, 64.0)) }
    /// Top and bottom padding: 80 px.
    #[inline(always)]
    fn py_20(self) -> Self { self.op(Op::Padding(T | B, 80.0)) }
    /// Top and bottom padding: 96 px.
    #[inline(always)]
    fn py_24(self) -> Self { self.op(Op::Padding(T | B, 96.0)) }
    /// Top and bottom padding: 112 px.
    #[inline(always)]
    fn py_28(self) -> Self { self.op(Op::Padding(T | B, 112.0)) }
    /// Top and bottom padding: 128 px.
    #[inline(always)]
    fn py_32(self) -> Self { self.op(Op::Padding(T | B, 128.0)) }
    /// Top and bottom padding: 144 px.
    #[inline(always)]
    fn py_36(self) -> Self { self.op(Op::Padding(T | B, 144.0)) }
    /// Top and bottom padding: 160 px.
    #[inline(always)]
    fn py_40(self) -> Self { self.op(Op::Padding(T | B, 160.0)) }
    /// Top and bottom padding: 176 px.
    #[inline(always)]
    fn py_44(self) -> Self { self.op(Op::Padding(T | B, 176.0)) }
    /// Top and bottom padding: 192 px.
    #[inline(always)]
    fn py_48(self) -> Self { self.op(Op::Padding(T | B, 192.0)) }
    /// Top and bottom padding: 208 px.
    #[inline(always)]
    fn py_52(self) -> Self { self.op(Op::Padding(T | B, 208.0)) }
    /// Top and bottom padding: 224 px.
    #[inline(always)]
    fn py_56(self) -> Self { self.op(Op::Padding(T | B, 224.0)) }
    /// Top and bottom padding: 240 px.
    #[inline(always)]
    fn py_60(self) -> Self { self.op(Op::Padding(T | B, 240.0)) }
    /// Top and bottom padding: 256 px.
    #[inline(always)]
    fn py_64(self) -> Self { self.op(Op::Padding(T | B, 256.0)) }
    /// Top and bottom padding: 288 px.
    #[inline(always)]
    fn py_72(self) -> Self { self.op(Op::Padding(T | B, 288.0)) }
    /// Top and bottom padding: 320 px.
    #[inline(always)]
    fn py_80(self) -> Self { self.op(Op::Padding(T | B, 320.0)) }
    /// Top and bottom padding: 384 px.
    #[inline(always)]
    fn py_96(self) -> Self { self.op(Op::Padding(T | B, 384.0)) }
    /// Top and bottom padding: 448 px.
    #[inline(always)]
    fn py_112(self) -> Self { self.op(Op::Padding(T | B, 448.0)) }
    /// Top and bottom padding: 512 px.
    #[inline(always)]
    fn py_128(self) -> Self { self.op(Op::Padding(T | B, 512.0)) }
    /// Corner radius: 0 px.
    #[inline(always)]
    fn rounded_none(self) -> Self { self.op(Op::Radius(TL | TR | BR | BL, 0.0)) }
    /// Corner radius: 2 px.
    #[inline(always)]
    fn rounded_xs(self) -> Self { self.op(Op::Radius(TL | TR | BR | BL, 2.0)) }
    /// Corner radius: 4 px.
    #[inline(always)]
    fn rounded_sm(self) -> Self { self.op(Op::Radius(TL | TR | BR | BL, 4.0)) }
    /// Corner radius: 6 px.
    #[inline(always)]
    fn rounded_md(self) -> Self { self.op(Op::Radius(TL | TR | BR | BL, 6.0)) }
    /// Corner radius: 8 px.
    #[inline(always)]
    fn rounded_lg(self) -> Self { self.op(Op::Radius(TL | TR | BR | BL, 8.0)) }
    /// Corner radius: 12 px.
    #[inline(always)]
    fn rounded_xl(self) -> Self { self.op(Op::Radius(TL | TR | BR | BL, 12.0)) }
    /// Corner radius: 16 px.
    #[inline(always)]
    fn rounded_2xl(self) -> Self { self.op(Op::Radius(TL | TR | BR | BL, 16.0)) }
    /// Corner radius: 24 px.
    #[inline(always)]
    fn rounded_3xl(self) -> Self { self.op(Op::Radius(TL | TR | BR | BL, 24.0)) }
    /// Corner radius: 9999 px.
    #[inline(always)]
    fn rounded_full(self) -> Self { self.op(Op::Radius(TL | TR | BR | BL, 9999.0)) }
    /// Corner radius: the theme's.
    #[inline(always)]
    fn rounded_theme(self) -> Self { self.op(Op::ThemeRadius(TL | TR | BR | BL)) }
    /// Top corners' radius: 0 px.
    #[inline(always)]
    fn rounded_t_none(self) -> Self { self.op(Op::Radius(TL | TR, 0.0)) }
    /// Top corners' radius: 2 px.
    #[inline(always)]
    fn rounded_t_xs(self) -> Self { self.op(Op::Radius(TL | TR, 2.0)) }
    /// Top corners' radius: 4 px.
    #[inline(always)]
    fn rounded_t_sm(self) -> Self { self.op(Op::Radius(TL | TR, 4.0)) }
    /// Top corners' radius: 6 px.
    #[inline(always)]
    fn rounded_t_md(self) -> Self { self.op(Op::Radius(TL | TR, 6.0)) }
    /// Top corners' radius: 8 px.
    #[inline(always)]
    fn rounded_t_lg(self) -> Self { self.op(Op::Radius(TL | TR, 8.0)) }
    /// Top corners' radius: 12 px.
    #[inline(always)]
    fn rounded_t_xl(self) -> Self { self.op(Op::Radius(TL | TR, 12.0)) }
    /// Top corners' radius: 16 px.
    #[inline(always)]
    fn rounded_t_2xl(self) -> Self { self.op(Op::Radius(TL | TR, 16.0)) }
    /// Top corners' radius: 24 px.
    #[inline(always)]
    fn rounded_t_3xl(self) -> Self { self.op(Op::Radius(TL | TR, 24.0)) }
    /// Top corners' radius: 9999 px.
    #[inline(always)]
    fn rounded_t_full(self) -> Self { self.op(Op::Radius(TL | TR, 9999.0)) }
    /// Top corners' radius: the theme's.
    #[inline(always)]
    fn rounded_t_theme(self) -> Self { self.op(Op::ThemeRadius(TL | TR)) }
    /// Right corners' radius: 0 px.
    #[inline(always)]
    fn rounded_r_none(self) -> Self { self.op(Op::Radius(TR | BR, 0.0)) }
    /// Right corners' radius: 2 px.
    #[inline(always)]
    fn rounded_r_xs(self) -> Self { self.op(Op::Radius(TR | BR, 2.0)) }
    /// Right corners' radius: 4 px.
    #[inline(always)]
    fn rounded_r_sm(self) -> Self { self.op(Op::Radius(TR | BR, 4.0)) }
    /// Right corners' radius: 6 px.
    #[inline(always)]
    fn rounded_r_md(self) -> Self { self.op(Op::Radius(TR | BR, 6.0)) }
    /// Right corners' radius: 8 px.
    #[inline(always)]
    fn rounded_r_lg(self) -> Self { self.op(Op::Radius(TR | BR, 8.0)) }
    /// Right corners' radius: 12 px.
    #[inline(always)]
    fn rounded_r_xl(self) -> Self { self.op(Op::Radius(TR | BR, 12.0)) }
    /// Right corners' radius: 16 px.
    #[inline(always)]
    fn rounded_r_2xl(self) -> Self { self.op(Op::Radius(TR | BR, 16.0)) }
    /// Right corners' radius: 24 px.
    #[inline(always)]
    fn rounded_r_3xl(self) -> Self { self.op(Op::Radius(TR | BR, 24.0)) }
    /// Right corners' radius: 9999 px.
    #[inline(always)]
    fn rounded_r_full(self) -> Self { self.op(Op::Radius(TR | BR, 9999.0)) }
    /// Right corners' radius: the theme's.
    #[inline(always)]
    fn rounded_r_theme(self) -> Self { self.op(Op::ThemeRadius(TR | BR)) }
    /// Bottom corners' radius: 0 px.
    #[inline(always)]
    fn rounded_b_none(self) -> Self { self.op(Op::Radius(BR | BL, 0.0)) }
    /// Bottom corners' radius: 2 px.
    #[inline(always)]
    fn rounded_b_xs(self) -> Self { self.op(Op::Radius(BR | BL, 2.0)) }
    /// Bottom corners' radius: 4 px.
    #[inline(always)]
    fn rounded_b_sm(self) -> Self { self.op(Op::Radius(BR | BL, 4.0)) }
    /// Bottom corners' radius: 6 px.
    #[inline(always)]
    fn rounded_b_md(self) -> Self { self.op(Op::Radius(BR | BL, 6.0)) }
    /// Bottom corners' radius: 8 px.
    #[inline(always)]
    fn rounded_b_lg(self) -> Self { self.op(Op::Radius(BR | BL, 8.0)) }
    /// Bottom corners' radius: 12 px.
    #[inline(always)]
    fn rounded_b_xl(self) -> Self { self.op(Op::Radius(BR | BL, 12.0)) }
    /// Bottom corners' radius: 16 px.
    #[inline(always)]
    fn rounded_b_2xl(self) -> Self { self.op(Op::Radius(BR | BL, 16.0)) }
    /// Bottom corners' radius: 24 px.
    #[inline(always)]
    fn rounded_b_3xl(self) -> Self { self.op(Op::Radius(BR | BL, 24.0)) }
    /// Bottom corners' radius: 9999 px.
    #[inline(always)]
    fn rounded_b_full(self) -> Self { self.op(Op::Radius(BR | BL, 9999.0)) }
    /// Bottom corners' radius: the theme's.
    #[inline(always)]
    fn rounded_b_theme(self) -> Self { self.op(Op::ThemeRadius(BR | BL)) }
    /// Left corners' radius: 0 px.
    #[inline(always)]
    fn rounded_l_none(self) -> Self { self.op(Op::Radius(TL | BL, 0.0)) }
    /// Left corners' radius: 2 px.
    #[inline(always)]
    fn rounded_l_xs(self) -> Self { self.op(Op::Radius(TL | BL, 2.0)) }
    /// Left corners' radius: 4 px.
    #[inline(always)]
    fn rounded_l_sm(self) -> Self { self.op(Op::Radius(TL | BL, 4.0)) }
    /// Left corners' radius: 6 px.
    #[inline(always)]
    fn rounded_l_md(self) -> Self { self.op(Op::Radius(TL | BL, 6.0)) }
    /// Left corners' radius: 8 px.
    #[inline(always)]
    fn rounded_l_lg(self) -> Self { self.op(Op::Radius(TL | BL, 8.0)) }
    /// Left corners' radius: 12 px.
    #[inline(always)]
    fn rounded_l_xl(self) -> Self { self.op(Op::Radius(TL | BL, 12.0)) }
    /// Left corners' radius: 16 px.
    #[inline(always)]
    fn rounded_l_2xl(self) -> Self { self.op(Op::Radius(TL | BL, 16.0)) }
    /// Left corners' radius: 24 px.
    #[inline(always)]
    fn rounded_l_3xl(self) -> Self { self.op(Op::Radius(TL | BL, 24.0)) }
    /// Left corners' radius: 9999 px.
    #[inline(always)]
    fn rounded_l_full(self) -> Self { self.op(Op::Radius(TL | BL, 9999.0)) }
    /// Left corners' radius: the theme's.
    #[inline(always)]
    fn rounded_l_theme(self) -> Self { self.op(Op::ThemeRadius(TL | BL)) }
    /// Top left corner's radius: 0 px.
    #[inline(always)]
    fn rounded_tl_none(self) -> Self { self.op(Op::Radius(TL, 0.0)) }
    /// Top left corner's radius: 2 px.
    #[inline(always)]
    fn rounded_tl_xs(self) -> Self { self.op(Op::Radius(TL, 2.0)) }
    /// Top left corner's radius: 4 px.
    #[inline(always)]
    fn rounded_tl_sm(self) -> Self { self.op(Op::Radius(TL, 4.0)) }
    /// Top left corner's radius: 6 px.
    #[inline(always)]
    fn rounded_tl_md(self) -> Self { self.op(Op::Radius(TL, 6.0)) }
    /// Top left corner's radius: 8 px.
    #[inline(always)]
    fn rounded_tl_lg(self) -> Self { self.op(Op::Radius(TL, 8.0)) }
    /// Top left corner's radius: 12 px.
    #[inline(always)]
    fn rounded_tl_xl(self) -> Self { self.op(Op::Radius(TL, 12.0)) }
    /// Top left corner's radius: 16 px.
    #[inline(always)]
    fn rounded_tl_2xl(self) -> Self { self.op(Op::Radius(TL, 16.0)) }
    /// Top left corner's radius: 24 px.
    #[inline(always)]
    fn rounded_tl_3xl(self) -> Self { self.op(Op::Radius(TL, 24.0)) }
    /// Top left corner's radius: 9999 px.
    #[inline(always)]
    fn rounded_tl_full(self) -> Self { self.op(Op::Radius(TL, 9999.0)) }
    /// Top left corner's radius: the theme's.
    #[inline(always)]
    fn rounded_tl_theme(self) -> Self { self.op(Op::ThemeRadius(TL)) }
    /// Top right corner's radius: 0 px.
    #[inline(always)]
    fn rounded_tr_none(self) -> Self { self.op(Op::Radius(TR, 0.0)) }
    /// Top right corner's radius: 2 px.
    #[inline(always)]
    fn rounded_tr_xs(self) -> Self { self.op(Op::Radius(TR, 2.0)) }
    /// Top right corner's radius: 4 px.
    #[inline(always)]
    fn rounded_tr_sm(self) -> Self { self.op(Op::Radius(TR, 4.0)) }
    /// Top right corner's radius: 6 px.
    #[inline(always)]
    fn rounded_tr_md(self) -> Self { self.op(Op::Radius(TR, 6.0)) }
    /// Top right corner's radius: 8 px.
    #[inline(always)]
    fn rounded_tr_lg(self) -> Self { self.op(Op::Radius(TR, 8.0)) }
    /// Top right corner's radius: 12 px.
    #[inline(always)]
    fn rounded_tr_xl(self) -> Self { self.op(Op::Radius(TR, 12.0)) }
    /// Top right corner's radius: 16 px.
    #[inline(always)]
    fn rounded_tr_2xl(self) -> Self { self.op(Op::Radius(TR, 16.0)) }
    /// Top right corner's radius: 24 px.
    #[inline(always)]
    fn rounded_tr_3xl(self) -> Self { self.op(Op::Radius(TR, 24.0)) }
    /// Top right corner's radius: 9999 px.
    #[inline(always)]
    fn rounded_tr_full(self) -> Self { self.op(Op::Radius(TR, 9999.0)) }
    /// Top right corner's radius: the theme's.
    #[inline(always)]
    fn rounded_tr_theme(self) -> Self { self.op(Op::ThemeRadius(TR)) }
    /// Bottom right corner's radius: 0 px.
    #[inline(always)]
    fn rounded_br_none(self) -> Self { self.op(Op::Radius(BR, 0.0)) }
    /// Bottom right corner's radius: 2 px.
    #[inline(always)]
    fn rounded_br_xs(self) -> Self { self.op(Op::Radius(BR, 2.0)) }
    /// Bottom right corner's radius: 4 px.
    #[inline(always)]
    fn rounded_br_sm(self) -> Self { self.op(Op::Radius(BR, 4.0)) }
    /// Bottom right corner's radius: 6 px.
    #[inline(always)]
    fn rounded_br_md(self) -> Self { self.op(Op::Radius(BR, 6.0)) }
    /// Bottom right corner's radius: 8 px.
    #[inline(always)]
    fn rounded_br_lg(self) -> Self { self.op(Op::Radius(BR, 8.0)) }
    /// Bottom right corner's radius: 12 px.
    #[inline(always)]
    fn rounded_br_xl(self) -> Self { self.op(Op::Radius(BR, 12.0)) }
    /// Bottom right corner's radius: 16 px.
    #[inline(always)]
    fn rounded_br_2xl(self) -> Self { self.op(Op::Radius(BR, 16.0)) }
    /// Bottom right corner's radius: 24 px.
    #[inline(always)]
    fn rounded_br_3xl(self) -> Self { self.op(Op::Radius(BR, 24.0)) }
    /// Bottom right corner's radius: 9999 px.
    #[inline(always)]
    fn rounded_br_full(self) -> Self { self.op(Op::Radius(BR, 9999.0)) }
    /// Bottom right corner's radius: the theme's.
    #[inline(always)]
    fn rounded_br_theme(self) -> Self { self.op(Op::ThemeRadius(BR)) }
    /// Bottom left corner's radius: 0 px.
    #[inline(always)]
    fn rounded_bl_none(self) -> Self { self.op(Op::Radius(BL, 0.0)) }
    /// Bottom left corner's radius: 2 px.
    #[inline(always)]
    fn rounded_bl_xs(self) -> Self { self.op(Op::Radius(BL, 2.0)) }
    /// Bottom left corner's radius: 4 px.
    #[inline(always)]
    fn rounded_bl_sm(self) -> Self { self.op(Op::Radius(BL, 4.0)) }
    /// Bottom left corner's radius: 6 px.
    #[inline(always)]
    fn rounded_bl_md(self) -> Self { self.op(Op::Radius(BL, 6.0)) }
    /// Bottom left corner's radius: 8 px.
    #[inline(always)]
    fn rounded_bl_lg(self) -> Self { self.op(Op::Radius(BL, 8.0)) }
    /// Bottom left corner's radius: 12 px.
    #[inline(always)]
    fn rounded_bl_xl(self) -> Self { self.op(Op::Radius(BL, 12.0)) }
    /// Bottom left corner's radius: 16 px.
    #[inline(always)]
    fn rounded_bl_2xl(self) -> Self { self.op(Op::Radius(BL, 16.0)) }
    /// Bottom left corner's radius: 24 px.
    #[inline(always)]
    fn rounded_bl_3xl(self) -> Self { self.op(Op::Radius(BL, 24.0)) }
    /// Bottom left corner's radius: 9999 px.
    #[inline(always)]
    fn rounded_bl_full(self) -> Self { self.op(Op::Radius(BL, 9999.0)) }
    /// Bottom left corner's radius: the theme's.
    #[inline(always)]
    fn rounded_bl_theme(self) -> Self { self.op(Op::ThemeRadius(BL)) }
    /// Border width: 0 px.
    #[inline(always)]
    fn border_0(self) -> Self { self.op(Op::BorderWidth(ALL, 0.0)) }
    /// Border width: 1 px.
    #[inline(always)]
    fn border_1(self) -> Self { self.op(Op::BorderWidth(ALL, 1.0)) }
    /// Border width: 2 px.
    #[inline(always)]
    fn border_2(self) -> Self { self.op(Op::BorderWidth(ALL, 2.0)) }
    /// Border width: 3 px.
    #[inline(always)]
    fn border_3(self) -> Self { self.op(Op::BorderWidth(ALL, 3.0)) }
    /// Border width: 4 px.
    #[inline(always)]
    fn border_4(self) -> Self { self.op(Op::BorderWidth(ALL, 4.0)) }
    /// Border width: 5 px.
    #[inline(always)]
    fn border_5(self) -> Self { self.op(Op::BorderWidth(ALL, 5.0)) }
    /// Border width: 6 px.
    #[inline(always)]
    fn border_6(self) -> Self { self.op(Op::BorderWidth(ALL, 6.0)) }
    /// Border width: 7 px.
    #[inline(always)]
    fn border_7(self) -> Self { self.op(Op::BorderWidth(ALL, 7.0)) }
    /// Border width: 8 px.
    #[inline(always)]
    fn border_8(self) -> Self { self.op(Op::BorderWidth(ALL, 8.0)) }
    /// Top border width: 0 px.
    #[inline(always)]
    fn border_t_0(self) -> Self { self.op(Op::BorderWidth(T, 0.0)) }
    /// Top border width: 1 px.
    #[inline(always)]
    fn border_t_1(self) -> Self { self.op(Op::BorderWidth(T, 1.0)) }
    /// Top border width: 2 px.
    #[inline(always)]
    fn border_t_2(self) -> Self { self.op(Op::BorderWidth(T, 2.0)) }
    /// Top border width: 3 px.
    #[inline(always)]
    fn border_t_3(self) -> Self { self.op(Op::BorderWidth(T, 3.0)) }
    /// Top border width: 4 px.
    #[inline(always)]
    fn border_t_4(self) -> Self { self.op(Op::BorderWidth(T, 4.0)) }
    /// Top border width: 5 px.
    #[inline(always)]
    fn border_t_5(self) -> Self { self.op(Op::BorderWidth(T, 5.0)) }
    /// Top border width: 6 px.
    #[inline(always)]
    fn border_t_6(self) -> Self { self.op(Op::BorderWidth(T, 6.0)) }
    /// Top border width: 7 px.
    #[inline(always)]
    fn border_t_7(self) -> Self { self.op(Op::BorderWidth(T, 7.0)) }
    /// Top border width: 8 px.
    #[inline(always)]
    fn border_t_8(self) -> Self { self.op(Op::BorderWidth(T, 8.0)) }
    /// Right border width: 0 px.
    #[inline(always)]
    fn border_r_0(self) -> Self { self.op(Op::BorderWidth(R, 0.0)) }
    /// Right border width: 1 px.
    #[inline(always)]
    fn border_r_1(self) -> Self { self.op(Op::BorderWidth(R, 1.0)) }
    /// Right border width: 2 px.
    #[inline(always)]
    fn border_r_2(self) -> Self { self.op(Op::BorderWidth(R, 2.0)) }
    /// Right border width: 3 px.
    #[inline(always)]
    fn border_r_3(self) -> Self { self.op(Op::BorderWidth(R, 3.0)) }
    /// Right border width: 4 px.
    #[inline(always)]
    fn border_r_4(self) -> Self { self.op(Op::BorderWidth(R, 4.0)) }
    /// Right border width: 5 px.
    #[inline(always)]
    fn border_r_5(self) -> Self { self.op(Op::BorderWidth(R, 5.0)) }
    /// Right border width: 6 px.
    #[inline(always)]
    fn border_r_6(self) -> Self { self.op(Op::BorderWidth(R, 6.0)) }
    /// Right border width: 7 px.
    #[inline(always)]
    fn border_r_7(self) -> Self { self.op(Op::BorderWidth(R, 7.0)) }
    /// Right border width: 8 px.
    #[inline(always)]
    fn border_r_8(self) -> Self { self.op(Op::BorderWidth(R, 8.0)) }
    /// Bottom border width: 0 px.
    #[inline(always)]
    fn border_b_0(self) -> Self { self.op(Op::BorderWidth(B, 0.0)) }
    /// Bottom border width: 1 px.
    #[inline(always)]
    fn border_b_1(self) -> Self { self.op(Op::BorderWidth(B, 1.0)) }
    /// Bottom border width: 2 px.
    #[inline(always)]
    fn border_b_2(self) -> Self { self.op(Op::BorderWidth(B, 2.0)) }
    /// Bottom border width: 3 px.
    #[inline(always)]
    fn border_b_3(self) -> Self { self.op(Op::BorderWidth(B, 3.0)) }
    /// Bottom border width: 4 px.
    #[inline(always)]
    fn border_b_4(self) -> Self { self.op(Op::BorderWidth(B, 4.0)) }
    /// Bottom border width: 5 px.
    #[inline(always)]
    fn border_b_5(self) -> Self { self.op(Op::BorderWidth(B, 5.0)) }
    /// Bottom border width: 6 px.
    #[inline(always)]
    fn border_b_6(self) -> Self { self.op(Op::BorderWidth(B, 6.0)) }
    /// Bottom border width: 7 px.
    #[inline(always)]
    fn border_b_7(self) -> Self { self.op(Op::BorderWidth(B, 7.0)) }
    /// Bottom border width: 8 px.
    #[inline(always)]
    fn border_b_8(self) -> Self { self.op(Op::BorderWidth(B, 8.0)) }
    /// Left border width: 0 px.
    #[inline(always)]
    fn border_l_0(self) -> Self { self.op(Op::BorderWidth(L, 0.0)) }
    /// Left border width: 1 px.
    #[inline(always)]
    fn border_l_1(self) -> Self { self.op(Op::BorderWidth(L, 1.0)) }
    /// Left border width: 2 px.
    #[inline(always)]
    fn border_l_2(self) -> Self { self.op(Op::BorderWidth(L, 2.0)) }
    /// Left border width: 3 px.
    #[inline(always)]
    fn border_l_3(self) -> Self { self.op(Op::BorderWidth(L, 3.0)) }
    /// Left border width: 4 px.
    #[inline(always)]
    fn border_l_4(self) -> Self { self.op(Op::BorderWidth(L, 4.0)) }
    /// Left border width: 5 px.
    #[inline(always)]
    fn border_l_5(self) -> Self { self.op(Op::BorderWidth(L, 5.0)) }
    /// Left border width: 6 px.
    #[inline(always)]
    fn border_l_6(self) -> Self { self.op(Op::BorderWidth(L, 6.0)) }
    /// Left border width: 7 px.
    #[inline(always)]
    fn border_l_7(self) -> Self { self.op(Op::BorderWidth(L, 7.0)) }
    /// Left border width: 8 px.
    #[inline(always)]
    fn border_l_8(self) -> Self { self.op(Op::BorderWidth(L, 8.0)) }
    /// Left and right border width: 0 px.
    #[inline(always)]
    fn border_x_0(self) -> Self { self.op(Op::BorderWidth(L | R, 0.0)) }
    /// Left and right border width: 1 px.
    #[inline(always)]
    fn border_x_1(self) -> Self { self.op(Op::BorderWidth(L | R, 1.0)) }
    /// Left and right border width: 2 px.
    #[inline(always)]
    fn border_x_2(self) -> Self { self.op(Op::BorderWidth(L | R, 2.0)) }
    /// Left and right border width: 3 px.
    #[inline(always)]
    fn border_x_3(self) -> Self { self.op(Op::BorderWidth(L | R, 3.0)) }
    /// Left and right border width: 4 px.
    #[inline(always)]
    fn border_x_4(self) -> Self { self.op(Op::BorderWidth(L | R, 4.0)) }
    /// Left and right border width: 5 px.
    #[inline(always)]
    fn border_x_5(self) -> Self { self.op(Op::BorderWidth(L | R, 5.0)) }
    /// Left and right border width: 6 px.
    #[inline(always)]
    fn border_x_6(self) -> Self { self.op(Op::BorderWidth(L | R, 6.0)) }
    /// Left and right border width: 7 px.
    #[inline(always)]
    fn border_x_7(self) -> Self { self.op(Op::BorderWidth(L | R, 7.0)) }
    /// Left and right border width: 8 px.
    #[inline(always)]
    fn border_x_8(self) -> Self { self.op(Op::BorderWidth(L | R, 8.0)) }
    /// Top and bottom border width: 0 px.
    #[inline(always)]
    fn border_y_0(self) -> Self { self.op(Op::BorderWidth(T | B, 0.0)) }
    /// Top and bottom border width: 1 px.
    #[inline(always)]
    fn border_y_1(self) -> Self { self.op(Op::BorderWidth(T | B, 1.0)) }
    /// Top and bottom border width: 2 px.
    #[inline(always)]
    fn border_y_2(self) -> Self { self.op(Op::BorderWidth(T | B, 2.0)) }
    /// Top and bottom border width: 3 px.
    #[inline(always)]
    fn border_y_3(self) -> Self { self.op(Op::BorderWidth(T | B, 3.0)) }
    /// Top and bottom border width: 4 px.
    #[inline(always)]
    fn border_y_4(self) -> Self { self.op(Op::BorderWidth(T | B, 4.0)) }
    /// Top and bottom border width: 5 px.
    #[inline(always)]
    fn border_y_5(self) -> Self { self.op(Op::BorderWidth(T | B, 5.0)) }
    /// Top and bottom border width: 6 px.
    #[inline(always)]
    fn border_y_6(self) -> Self { self.op(Op::BorderWidth(T | B, 6.0)) }
    /// Top and bottom border width: 7 px.
    #[inline(always)]
    fn border_y_7(self) -> Self { self.op(Op::BorderWidth(T | B, 7.0)) }
    /// Top and bottom border width: 8 px.
    #[inline(always)]
    fn border_y_8(self) -> Self { self.op(Op::BorderWidth(T | B, 8.0)) }
    // @generated end
}

impl<T: Styled> Tailwind for T {}

/// Tailwind's names for a sequence's parameters (`flex_row`, `justify_between`).
pub trait TailwindSequence: SequenceStyle {
    /// Measure the gaps between the children's shapes, not their boxes
    /// (`GEOMETRY.md` §5): each child moves back toward the one before it
    /// as far as their rounded shapes keep the gap, so a small round badge
    /// nestles into a larger one's curve. A content-sized sequence measures
    /// those advances when its children's sizes are fixed and they sit at
    /// the start across; otherwise it keeps box gaps, which hold them.
    /// Children centred across (`items_center`) of one shape nestle nowhere.
    /// A negative gap is an overlap between shapes: a facepile's avatars
    /// reach into each other by at most the gap's size.
    #[inline(always)]
    fn contour_spacing(self) -> Self { self.op(Op::ContourSpacing(true)) }

    /// Arrange children horizontally in the reading direction.
    #[inline(always)]
    fn flex_row(self) -> Self { self.op(Op::Direction(Direction::Row, false)) }
    /// Arrange children horizontally in reverse reading order.
    #[inline(always)]
    fn flex_row_reverse(self) -> Self { self.op(Op::Direction(Direction::Row, true)) }
    /// Stack children from top to bottom.
    #[inline(always)]
    fn flex_col(self) -> Self { self.op(Op::Direction(Direction::Column, false)) }
    /// Stack children from bottom to top.
    #[inline(always)]
    fn flex_col_reverse(self) -> Self { self.op(Op::Direction(Direction::Column, true)) }
    /// Wrap items onto a new line when they no longer fit.
    #[inline(always)]
    fn flex_wrap(self) -> Self { self.op(Op::Wrap(true)) }
    /// Wrapped lines of similar length (as `text-wrap: balance` for words):
    /// four equal items with room for three make two lines of two, not
    /// three and one. Implies `flex_wrap`.
    #[inline(always)]
    fn flex_wrap_balance(self) -> Self { self.op(Op::Wrap(true)).op(Op::WrapLines(crate::style::WrapLines { balance: true, ..crate::style::WrapLines::DEFAULT })) }
    /// Alias of [`Self::flex_wrap`]. Wrapped lines keep their original order.
    #[inline(always)]
    fn flex_wrap_reverse(self) -> Self { self.op(Op::Wrap(true)) }
    /// Keep the items on one line.
    #[inline(always)]
    fn flex_no_wrap(self) -> Self { self.op(Op::Wrap(false)) }
    /// Pack items at the start of the main axis.
    #[inline(always)]
    fn justify_start(self) -> Self { self.op(Op::Justify(Justify::Start)) }
    /// Pack items at the end of the main axis.
    #[inline(always)]
    fn justify_end(self) -> Self { self.op(Op::Justify(Justify::End)) }
    /// Center the group of items along the main axis.
    #[inline(always)]
    fn justify_center(self) -> Self { self.op(Op::Justify(Justify::Center)) }
    /// Distribute free space equally between adjacent items.
    #[inline(always)]
    fn justify_between(self) -> Self { self.op(Op::Justify(Justify::Between)) }
    /// Distribute free space around each item, leaving half a gap at each end.
    #[inline(always)]
    fn justify_around(self) -> Self { self.op(Op::Justify(Justify::Around)) }
    /// Distribute free space equally between items and at both ends.
    #[inline(always)]
    fn justify_evenly(self) -> Self { self.op(Op::Justify(Justify::Evenly)) }
    /// Line alignment of wrapped content; craft wraps from the start.
    #[inline(always)]
    fn content_normal(self) -> Self { self }
    /// Tailwind's `content-center` has no effect. Craft stacks wrapped lines from the start.
    #[inline(always)]
    fn content_center(self) -> Self { self }
    /// Tailwind's `content-start` has no effect. Craft stacks wrapped lines from the start.
    #[inline(always)]
    fn content_start(self) -> Self { self }
    /// Tailwind's `content-end` has no effect. Craft stacks wrapped lines from the start.
    #[inline(always)]
    fn content_end(self) -> Self { self }
    /// Tailwind's `content-between` has no effect. Craft stacks wrapped lines from the start.
    #[inline(always)]
    fn content_between(self) -> Self { self }
    /// Tailwind's `content-around` has no effect. Craft stacks wrapped lines from the start.
    #[inline(always)]
    fn content_around(self) -> Self { self }
    /// Tailwind's `content-evenly` has no effect. Craft stacks wrapped lines from the start.
    #[inline(always)]
    fn content_evenly(self) -> Self { self }
    /// Tailwind's `content-stretch` has no effect. Craft stacks wrapped lines from the start.
    #[inline(always)]
    fn content_stretch(self) -> Self { self }
}

impl<T: SequenceStyle> TailwindSequence for T {}

/// Tailwind's names for a grid's parameters.
pub trait TailwindGrid: GridStyle {

    /// This grid's rows are its parent grid's rows that it spans, with the
    /// parent's gap between them (CSS `grid-template-rows: subgrid`): the
    /// parts of cards side by side line up row by row. It takes effect in a
    /// grid item (its parent gives it `row_span(n)`) whose parent has `grid_rows`; its own
    /// `grid_rows` is then not read.
    #[inline(always)]
    fn grid_rows_subgrid(self) -> Self { self.op(Op::SubgridRows(true)) }

    /// Lay this grid out in lanes (masonry, CSS's `grid-lanes`): each column is
    /// a lane, and items in order go to the lane that ends highest, keeping
    /// their content height. With a track template (`GridTemplate::list`) the
    /// lanes have its tracks' widths: an item is as wide as the lane it
    /// lands in, so its height can follow from that width. A subgrid's
    /// lanes are not supported: it warns and lays out rows.
    #[inline(always)]
    fn grid_lanes(self) -> Self { self.op(Op::Lanes(true)) }
}

impl<T: GridStyle> TailwindGrid for T {}

/// Tailwind's names for a container's parameters (`gap_2`, `items_center`).
pub trait TailwindContainer: ContainerStyle {

    /// Align children to the start of the cross axis.
    #[inline(always)]
    fn items_start(self) -> Self { self.op(Op::Items(Align::Start)) }
    /// Align children to the end of the cross axis.
    #[inline(always)]
    fn items_end(self) -> Self { self.op(Op::Items(Align::End)) }
    /// Center each child on the cross axis.
    #[inline(always)]
    fn items_center(self) -> Self { self.op(Op::Items(Align::Center)) }
    /// Currently uses [`Self::items_start`]. Text baselines can differ.
    #[inline(always)]
    fn items_baseline(self) -> Self { self.op(Op::Items(Align::Start)) }
    /// Stretch children to fill their line or cell on the cross axis.
    #[inline(always)]
    fn items_stretch(self) -> Self { self.op(Op::Items(Align::Stretch)) }
    /// Sets the gap between columns.
    #[inline(always)]
    fn gap_x(self, space: impl Into<Spacing>) -> Self { self.gap(Axes::X, space) }
    /// Sets the gap between rows.
    #[inline(always)]
    fn gap_y(self, space: impl Into<Spacing>) -> Self { self.gap(Axes::Y, space) }
    // @generated begin: from tests/style_table.rs, `STYLE_TABLE_WRITE=1 cargo test --test style_table`
    /// Gap between children: 0 px.
    #[inline(always)]
    fn gap_0(self) -> Self { self.op(Op::Gap(3, 0.0)) }
    /// Gap between children: 1 px.
    #[inline(always)]
    fn gap_px(self) -> Self { self.op(Op::Gap(3, 1.0)) }
    /// Gap between children: 2 px.
    #[inline(always)]
    fn gap_0p5(self) -> Self { self.op(Op::Gap(3, 2.0)) }
    /// Gap between children: 4 px.
    #[inline(always)]
    fn gap_1(self) -> Self { self.op(Op::Gap(3, 4.0)) }
    /// Gap between children: 6 px.
    #[inline(always)]
    fn gap_1p5(self) -> Self { self.op(Op::Gap(3, 6.0)) }
    /// Gap between children: 8 px.
    #[inline(always)]
    fn gap_2(self) -> Self { self.op(Op::Gap(3, 8.0)) }
    /// Gap between children: 10 px.
    #[inline(always)]
    fn gap_2p5(self) -> Self { self.op(Op::Gap(3, 10.0)) }
    /// Gap between children: 12 px.
    #[inline(always)]
    fn gap_3(self) -> Self { self.op(Op::Gap(3, 12.0)) }
    /// Gap between children: 14 px.
    #[inline(always)]
    fn gap_3p5(self) -> Self { self.op(Op::Gap(3, 14.0)) }
    /// Gap between children: 16 px.
    #[inline(always)]
    fn gap_4(self) -> Self { self.op(Op::Gap(3, 16.0)) }
    /// Gap between children: 20 px.
    #[inline(always)]
    fn gap_5(self) -> Self { self.op(Op::Gap(3, 20.0)) }
    /// Gap between children: 24 px.
    #[inline(always)]
    fn gap_6(self) -> Self { self.op(Op::Gap(3, 24.0)) }
    /// Gap between children: 28 px.
    #[inline(always)]
    fn gap_7(self) -> Self { self.op(Op::Gap(3, 28.0)) }
    /// Gap between children: 32 px.
    #[inline(always)]
    fn gap_8(self) -> Self { self.op(Op::Gap(3, 32.0)) }
    /// Gap between children: 36 px.
    #[inline(always)]
    fn gap_9(self) -> Self { self.op(Op::Gap(3, 36.0)) }
    /// Gap between children: 40 px.
    #[inline(always)]
    fn gap_10(self) -> Self { self.op(Op::Gap(3, 40.0)) }
    /// Gap between children: 44 px.
    #[inline(always)]
    fn gap_11(self) -> Self { self.op(Op::Gap(3, 44.0)) }
    /// Gap between children: 48 px.
    #[inline(always)]
    fn gap_12(self) -> Self { self.op(Op::Gap(3, 48.0)) }
    /// Gap between children: 56 px.
    #[inline(always)]
    fn gap_14(self) -> Self { self.op(Op::Gap(3, 56.0)) }
    /// Gap between children: 64 px.
    #[inline(always)]
    fn gap_16(self) -> Self { self.op(Op::Gap(3, 64.0)) }
    /// Gap between children: 80 px.
    #[inline(always)]
    fn gap_20(self) -> Self { self.op(Op::Gap(3, 80.0)) }
    /// Gap between children: 96 px.
    #[inline(always)]
    fn gap_24(self) -> Self { self.op(Op::Gap(3, 96.0)) }
    /// Gap between children: 112 px.
    #[inline(always)]
    fn gap_28(self) -> Self { self.op(Op::Gap(3, 112.0)) }
    /// Gap between children: 128 px.
    #[inline(always)]
    fn gap_32(self) -> Self { self.op(Op::Gap(3, 128.0)) }
    /// Gap between children: 144 px.
    #[inline(always)]
    fn gap_36(self) -> Self { self.op(Op::Gap(3, 144.0)) }
    /// Gap between children: 160 px.
    #[inline(always)]
    fn gap_40(self) -> Self { self.op(Op::Gap(3, 160.0)) }
    /// Gap between children: 176 px.
    #[inline(always)]
    fn gap_44(self) -> Self { self.op(Op::Gap(3, 176.0)) }
    /// Gap between children: 192 px.
    #[inline(always)]
    fn gap_48(self) -> Self { self.op(Op::Gap(3, 192.0)) }
    /// Gap between children: 208 px.
    #[inline(always)]
    fn gap_52(self) -> Self { self.op(Op::Gap(3, 208.0)) }
    /// Gap between children: 224 px.
    #[inline(always)]
    fn gap_56(self) -> Self { self.op(Op::Gap(3, 224.0)) }
    /// Gap between children: 240 px.
    #[inline(always)]
    fn gap_60(self) -> Self { self.op(Op::Gap(3, 240.0)) }
    /// Gap between children: 256 px.
    #[inline(always)]
    fn gap_64(self) -> Self { self.op(Op::Gap(3, 256.0)) }
    /// Gap between children: 288 px.
    #[inline(always)]
    fn gap_72(self) -> Self { self.op(Op::Gap(3, 288.0)) }
    /// Gap between children: 320 px.
    #[inline(always)]
    fn gap_80(self) -> Self { self.op(Op::Gap(3, 320.0)) }
    /// Gap between children: 384 px.
    #[inline(always)]
    fn gap_96(self) -> Self { self.op(Op::Gap(3, 384.0)) }
    /// Gap between children: 448 px.
    #[inline(always)]
    fn gap_112(self) -> Self { self.op(Op::Gap(3, 448.0)) }
    /// Gap between children: 512 px.
    #[inline(always)]
    fn gap_128(self) -> Self { self.op(Op::Gap(3, 512.0)) }
    /// Gap between columns: 0 px.
    #[inline(always)]
    fn gap_x_0(self) -> Self { self.op(Op::Gap(1, 0.0)) }
    /// Gap between columns: 1 px.
    #[inline(always)]
    fn gap_x_px(self) -> Self { self.op(Op::Gap(1, 1.0)) }
    /// Gap between columns: 2 px.
    #[inline(always)]
    fn gap_x_0p5(self) -> Self { self.op(Op::Gap(1, 2.0)) }
    /// Gap between columns: 4 px.
    #[inline(always)]
    fn gap_x_1(self) -> Self { self.op(Op::Gap(1, 4.0)) }
    /// Gap between columns: 6 px.
    #[inline(always)]
    fn gap_x_1p5(self) -> Self { self.op(Op::Gap(1, 6.0)) }
    /// Gap between columns: 8 px.
    #[inline(always)]
    fn gap_x_2(self) -> Self { self.op(Op::Gap(1, 8.0)) }
    /// Gap between columns: 10 px.
    #[inline(always)]
    fn gap_x_2p5(self) -> Self { self.op(Op::Gap(1, 10.0)) }
    /// Gap between columns: 12 px.
    #[inline(always)]
    fn gap_x_3(self) -> Self { self.op(Op::Gap(1, 12.0)) }
    /// Gap between columns: 14 px.
    #[inline(always)]
    fn gap_x_3p5(self) -> Self { self.op(Op::Gap(1, 14.0)) }
    /// Gap between columns: 16 px.
    #[inline(always)]
    fn gap_x_4(self) -> Self { self.op(Op::Gap(1, 16.0)) }
    /// Gap between columns: 20 px.
    #[inline(always)]
    fn gap_x_5(self) -> Self { self.op(Op::Gap(1, 20.0)) }
    /// Gap between columns: 24 px.
    #[inline(always)]
    fn gap_x_6(self) -> Self { self.op(Op::Gap(1, 24.0)) }
    /// Gap between columns: 28 px.
    #[inline(always)]
    fn gap_x_7(self) -> Self { self.op(Op::Gap(1, 28.0)) }
    /// Gap between columns: 32 px.
    #[inline(always)]
    fn gap_x_8(self) -> Self { self.op(Op::Gap(1, 32.0)) }
    /// Gap between columns: 36 px.
    #[inline(always)]
    fn gap_x_9(self) -> Self { self.op(Op::Gap(1, 36.0)) }
    /// Gap between columns: 40 px.
    #[inline(always)]
    fn gap_x_10(self) -> Self { self.op(Op::Gap(1, 40.0)) }
    /// Gap between columns: 44 px.
    #[inline(always)]
    fn gap_x_11(self) -> Self { self.op(Op::Gap(1, 44.0)) }
    /// Gap between columns: 48 px.
    #[inline(always)]
    fn gap_x_12(self) -> Self { self.op(Op::Gap(1, 48.0)) }
    /// Gap between columns: 56 px.
    #[inline(always)]
    fn gap_x_14(self) -> Self { self.op(Op::Gap(1, 56.0)) }
    /// Gap between columns: 64 px.
    #[inline(always)]
    fn gap_x_16(self) -> Self { self.op(Op::Gap(1, 64.0)) }
    /// Gap between columns: 80 px.
    #[inline(always)]
    fn gap_x_20(self) -> Self { self.op(Op::Gap(1, 80.0)) }
    /// Gap between columns: 96 px.
    #[inline(always)]
    fn gap_x_24(self) -> Self { self.op(Op::Gap(1, 96.0)) }
    /// Gap between columns: 112 px.
    #[inline(always)]
    fn gap_x_28(self) -> Self { self.op(Op::Gap(1, 112.0)) }
    /// Gap between columns: 128 px.
    #[inline(always)]
    fn gap_x_32(self) -> Self { self.op(Op::Gap(1, 128.0)) }
    /// Gap between columns: 144 px.
    #[inline(always)]
    fn gap_x_36(self) -> Self { self.op(Op::Gap(1, 144.0)) }
    /// Gap between columns: 160 px.
    #[inline(always)]
    fn gap_x_40(self) -> Self { self.op(Op::Gap(1, 160.0)) }
    /// Gap between columns: 176 px.
    #[inline(always)]
    fn gap_x_44(self) -> Self { self.op(Op::Gap(1, 176.0)) }
    /// Gap between columns: 192 px.
    #[inline(always)]
    fn gap_x_48(self) -> Self { self.op(Op::Gap(1, 192.0)) }
    /// Gap between columns: 208 px.
    #[inline(always)]
    fn gap_x_52(self) -> Self { self.op(Op::Gap(1, 208.0)) }
    /// Gap between columns: 224 px.
    #[inline(always)]
    fn gap_x_56(self) -> Self { self.op(Op::Gap(1, 224.0)) }
    /// Gap between columns: 240 px.
    #[inline(always)]
    fn gap_x_60(self) -> Self { self.op(Op::Gap(1, 240.0)) }
    /// Gap between columns: 256 px.
    #[inline(always)]
    fn gap_x_64(self) -> Self { self.op(Op::Gap(1, 256.0)) }
    /// Gap between columns: 288 px.
    #[inline(always)]
    fn gap_x_72(self) -> Self { self.op(Op::Gap(1, 288.0)) }
    /// Gap between columns: 320 px.
    #[inline(always)]
    fn gap_x_80(self) -> Self { self.op(Op::Gap(1, 320.0)) }
    /// Gap between columns: 384 px.
    #[inline(always)]
    fn gap_x_96(self) -> Self { self.op(Op::Gap(1, 384.0)) }
    /// Gap between columns: 448 px.
    #[inline(always)]
    fn gap_x_112(self) -> Self { self.op(Op::Gap(1, 448.0)) }
    /// Gap between columns: 512 px.
    #[inline(always)]
    fn gap_x_128(self) -> Self { self.op(Op::Gap(1, 512.0)) }
    /// Gap between rows: 0 px.
    #[inline(always)]
    fn gap_y_0(self) -> Self { self.op(Op::Gap(2, 0.0)) }
    /// Gap between rows: 1 px.
    #[inline(always)]
    fn gap_y_px(self) -> Self { self.op(Op::Gap(2, 1.0)) }
    /// Gap between rows: 2 px.
    #[inline(always)]
    fn gap_y_0p5(self) -> Self { self.op(Op::Gap(2, 2.0)) }
    /// Gap between rows: 4 px.
    #[inline(always)]
    fn gap_y_1(self) -> Self { self.op(Op::Gap(2, 4.0)) }
    /// Gap between rows: 6 px.
    #[inline(always)]
    fn gap_y_1p5(self) -> Self { self.op(Op::Gap(2, 6.0)) }
    /// Gap between rows: 8 px.
    #[inline(always)]
    fn gap_y_2(self) -> Self { self.op(Op::Gap(2, 8.0)) }
    /// Gap between rows: 10 px.
    #[inline(always)]
    fn gap_y_2p5(self) -> Self { self.op(Op::Gap(2, 10.0)) }
    /// Gap between rows: 12 px.
    #[inline(always)]
    fn gap_y_3(self) -> Self { self.op(Op::Gap(2, 12.0)) }
    /// Gap between rows: 14 px.
    #[inline(always)]
    fn gap_y_3p5(self) -> Self { self.op(Op::Gap(2, 14.0)) }
    /// Gap between rows: 16 px.
    #[inline(always)]
    fn gap_y_4(self) -> Self { self.op(Op::Gap(2, 16.0)) }
    /// Gap between rows: 20 px.
    #[inline(always)]
    fn gap_y_5(self) -> Self { self.op(Op::Gap(2, 20.0)) }
    /// Gap between rows: 24 px.
    #[inline(always)]
    fn gap_y_6(self) -> Self { self.op(Op::Gap(2, 24.0)) }
    /// Gap between rows: 28 px.
    #[inline(always)]
    fn gap_y_7(self) -> Self { self.op(Op::Gap(2, 28.0)) }
    /// Gap between rows: 32 px.
    #[inline(always)]
    fn gap_y_8(self) -> Self { self.op(Op::Gap(2, 32.0)) }
    /// Gap between rows: 36 px.
    #[inline(always)]
    fn gap_y_9(self) -> Self { self.op(Op::Gap(2, 36.0)) }
    /// Gap between rows: 40 px.
    #[inline(always)]
    fn gap_y_10(self) -> Self { self.op(Op::Gap(2, 40.0)) }
    /// Gap between rows: 44 px.
    #[inline(always)]
    fn gap_y_11(self) -> Self { self.op(Op::Gap(2, 44.0)) }
    /// Gap between rows: 48 px.
    #[inline(always)]
    fn gap_y_12(self) -> Self { self.op(Op::Gap(2, 48.0)) }
    /// Gap between rows: 56 px.
    #[inline(always)]
    fn gap_y_14(self) -> Self { self.op(Op::Gap(2, 56.0)) }
    /// Gap between rows: 64 px.
    #[inline(always)]
    fn gap_y_16(self) -> Self { self.op(Op::Gap(2, 64.0)) }
    /// Gap between rows: 80 px.
    #[inline(always)]
    fn gap_y_20(self) -> Self { self.op(Op::Gap(2, 80.0)) }
    /// Gap between rows: 96 px.
    #[inline(always)]
    fn gap_y_24(self) -> Self { self.op(Op::Gap(2, 96.0)) }
    /// Gap between rows: 112 px.
    #[inline(always)]
    fn gap_y_28(self) -> Self { self.op(Op::Gap(2, 112.0)) }
    /// Gap between rows: 128 px.
    #[inline(always)]
    fn gap_y_32(self) -> Self { self.op(Op::Gap(2, 128.0)) }
    /// Gap between rows: 144 px.
    #[inline(always)]
    fn gap_y_36(self) -> Self { self.op(Op::Gap(2, 144.0)) }
    /// Gap between rows: 160 px.
    #[inline(always)]
    fn gap_y_40(self) -> Self { self.op(Op::Gap(2, 160.0)) }
    /// Gap between rows: 176 px.
    #[inline(always)]
    fn gap_y_44(self) -> Self { self.op(Op::Gap(2, 176.0)) }
    /// Gap between rows: 192 px.
    #[inline(always)]
    fn gap_y_48(self) -> Self { self.op(Op::Gap(2, 192.0)) }
    /// Gap between rows: 208 px.
    #[inline(always)]
    fn gap_y_52(self) -> Self { self.op(Op::Gap(2, 208.0)) }
    /// Gap between rows: 224 px.
    #[inline(always)]
    fn gap_y_56(self) -> Self { self.op(Op::Gap(2, 224.0)) }
    /// Gap between rows: 240 px.
    #[inline(always)]
    fn gap_y_60(self) -> Self { self.op(Op::Gap(2, 240.0)) }
    /// Gap between rows: 256 px.
    #[inline(always)]
    fn gap_y_64(self) -> Self { self.op(Op::Gap(2, 256.0)) }
    /// Gap between rows: 288 px.
    #[inline(always)]
    fn gap_y_72(self) -> Self { self.op(Op::Gap(2, 288.0)) }
    /// Gap between rows: 320 px.
    #[inline(always)]
    fn gap_y_80(self) -> Self { self.op(Op::Gap(2, 320.0)) }
    /// Gap between rows: 384 px.
    #[inline(always)]
    fn gap_y_96(self) -> Self { self.op(Op::Gap(2, 384.0)) }
    /// Gap between rows: 448 px.
    #[inline(always)]
    fn gap_y_112(self) -> Self { self.op(Op::Gap(2, 448.0)) }
    /// Gap between rows: 512 px.
    #[inline(always)]
    fn gap_y_128(self) -> Self { self.op(Op::Gap(2, 512.0)) }
    // @generated end
}

impl<T: ContainerStyle> TailwindContainer for T {}

/// Tailwind's names for an item's margins (`mt_2`, `mx_auto`).
pub trait TailwindMargins: Margins {
    /// Sets the margin.
    #[inline(always)]
    fn m(self, margin: impl Into<MarginValue>) -> Self { self.margin(Sides::ALL, margin) }
    /// Sets the top margin.
    #[inline(always)]
    fn mt(self, margin: impl Into<MarginValue>) -> Self { self.margin(Sides::TOP, margin) }
    /// Sets the bottom margin.
    #[inline(always)]
    fn mb(self, margin: impl Into<MarginValue>) -> Self { self.margin(Sides::BOTTOM, margin) }
    /// Sets the left margin.
    #[inline(always)]
    fn ml(self, margin: impl Into<MarginValue>) -> Self { self.margin(Sides::LEFT, margin) }
    /// Sets the right margin.
    #[inline(always)]
    fn mr(self, margin: impl Into<MarginValue>) -> Self { self.margin(Sides::RIGHT, margin) }
    /// Sets the horizontal margin.
    #[inline(always)]
    fn mx(self, margin: impl Into<MarginValue>) -> Self { self.margin(Sides::X, margin) }
    /// Sets the vertical margin.
    #[inline(always)]
    fn my(self, margin: impl Into<MarginValue>) -> Self { self.margin(Sides::Y, margin) }
    // @generated begin: from tests/style_table.rs, `STYLE_TABLE_WRITE=1 cargo test --test style_table`
    /// Margin: 0 px.
    #[inline(always)]
    fn m_0(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(0.0))) }
    /// Margin: -0 px.
    #[inline(always)]
    fn m_neg_0(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-0.0))) }
    /// Margin: 1 px.
    #[inline(always)]
    fn m_px(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(1.0))) }
    /// Margin: -1 px.
    #[inline(always)]
    fn m_neg_px(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-1.0))) }
    /// Margin: 2 px.
    #[inline(always)]
    fn m_0p5(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(2.0))) }
    /// Margin: -2 px.
    #[inline(always)]
    fn m_neg_0p5(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-2.0))) }
    /// Margin: 4 px.
    #[inline(always)]
    fn m_1(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(4.0))) }
    /// Margin: -4 px.
    #[inline(always)]
    fn m_neg_1(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-4.0))) }
    /// Margin: 6 px.
    #[inline(always)]
    fn m_1p5(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(6.0))) }
    /// Margin: -6 px.
    #[inline(always)]
    fn m_neg_1p5(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-6.0))) }
    /// Margin: 8 px.
    #[inline(always)]
    fn m_2(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(8.0))) }
    /// Margin: -8 px.
    #[inline(always)]
    fn m_neg_2(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-8.0))) }
    /// Margin: 10 px.
    #[inline(always)]
    fn m_2p5(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(10.0))) }
    /// Margin: -10 px.
    #[inline(always)]
    fn m_neg_2p5(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-10.0))) }
    /// Margin: 12 px.
    #[inline(always)]
    fn m_3(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(12.0))) }
    /// Margin: -12 px.
    #[inline(always)]
    fn m_neg_3(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-12.0))) }
    /// Margin: 14 px.
    #[inline(always)]
    fn m_3p5(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(14.0))) }
    /// Margin: -14 px.
    #[inline(always)]
    fn m_neg_3p5(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-14.0))) }
    /// Margin: 16 px.
    #[inline(always)]
    fn m_4(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(16.0))) }
    /// Margin: -16 px.
    #[inline(always)]
    fn m_neg_4(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-16.0))) }
    /// Margin: 20 px.
    #[inline(always)]
    fn m_5(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(20.0))) }
    /// Margin: -20 px.
    #[inline(always)]
    fn m_neg_5(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-20.0))) }
    /// Margin: 24 px.
    #[inline(always)]
    fn m_6(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(24.0))) }
    /// Margin: -24 px.
    #[inline(always)]
    fn m_neg_6(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-24.0))) }
    /// Margin: 28 px.
    #[inline(always)]
    fn m_7(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(28.0))) }
    /// Margin: -28 px.
    #[inline(always)]
    fn m_neg_7(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-28.0))) }
    /// Margin: 32 px.
    #[inline(always)]
    fn m_8(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(32.0))) }
    /// Margin: -32 px.
    #[inline(always)]
    fn m_neg_8(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-32.0))) }
    /// Margin: 36 px.
    #[inline(always)]
    fn m_9(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(36.0))) }
    /// Margin: -36 px.
    #[inline(always)]
    fn m_neg_9(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-36.0))) }
    /// Margin: 40 px.
    #[inline(always)]
    fn m_10(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(40.0))) }
    /// Margin: -40 px.
    #[inline(always)]
    fn m_neg_10(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-40.0))) }
    /// Margin: 44 px.
    #[inline(always)]
    fn m_11(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(44.0))) }
    /// Margin: -44 px.
    #[inline(always)]
    fn m_neg_11(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-44.0))) }
    /// Margin: 48 px.
    #[inline(always)]
    fn m_12(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(48.0))) }
    /// Margin: -48 px.
    #[inline(always)]
    fn m_neg_12(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-48.0))) }
    /// Margin: 56 px.
    #[inline(always)]
    fn m_14(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(56.0))) }
    /// Margin: -56 px.
    #[inline(always)]
    fn m_neg_14(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-56.0))) }
    /// Margin: 64 px.
    #[inline(always)]
    fn m_16(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(64.0))) }
    /// Margin: -64 px.
    #[inline(always)]
    fn m_neg_16(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-64.0))) }
    /// Margin: 80 px.
    #[inline(always)]
    fn m_20(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(80.0))) }
    /// Margin: -80 px.
    #[inline(always)]
    fn m_neg_20(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-80.0))) }
    /// Margin: 96 px.
    #[inline(always)]
    fn m_24(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(96.0))) }
    /// Margin: -96 px.
    #[inline(always)]
    fn m_neg_24(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-96.0))) }
    /// Margin: 112 px.
    #[inline(always)]
    fn m_28(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(112.0))) }
    /// Margin: -112 px.
    #[inline(always)]
    fn m_neg_28(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-112.0))) }
    /// Margin: 128 px.
    #[inline(always)]
    fn m_32(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(128.0))) }
    /// Margin: -128 px.
    #[inline(always)]
    fn m_neg_32(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-128.0))) }
    /// Margin: 144 px.
    #[inline(always)]
    fn m_36(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(144.0))) }
    /// Margin: -144 px.
    #[inline(always)]
    fn m_neg_36(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-144.0))) }
    /// Margin: 160 px.
    #[inline(always)]
    fn m_40(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(160.0))) }
    /// Margin: -160 px.
    #[inline(always)]
    fn m_neg_40(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-160.0))) }
    /// Margin: 176 px.
    #[inline(always)]
    fn m_44(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(176.0))) }
    /// Margin: -176 px.
    #[inline(always)]
    fn m_neg_44(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-176.0))) }
    /// Margin: 192 px.
    #[inline(always)]
    fn m_48(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(192.0))) }
    /// Margin: -192 px.
    #[inline(always)]
    fn m_neg_48(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-192.0))) }
    /// Margin: 208 px.
    #[inline(always)]
    fn m_52(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(208.0))) }
    /// Margin: -208 px.
    #[inline(always)]
    fn m_neg_52(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-208.0))) }
    /// Margin: 224 px.
    #[inline(always)]
    fn m_56(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(224.0))) }
    /// Margin: -224 px.
    #[inline(always)]
    fn m_neg_56(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-224.0))) }
    /// Margin: 240 px.
    #[inline(always)]
    fn m_60(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(240.0))) }
    /// Margin: -240 px.
    #[inline(always)]
    fn m_neg_60(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-240.0))) }
    /// Margin: 256 px.
    #[inline(always)]
    fn m_64(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(256.0))) }
    /// Margin: -256 px.
    #[inline(always)]
    fn m_neg_64(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-256.0))) }
    /// Margin: 288 px.
    #[inline(always)]
    fn m_72(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(288.0))) }
    /// Margin: -288 px.
    #[inline(always)]
    fn m_neg_72(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-288.0))) }
    /// Margin: 320 px.
    #[inline(always)]
    fn m_80(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(320.0))) }
    /// Margin: -320 px.
    #[inline(always)]
    fn m_neg_80(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-320.0))) }
    /// Margin: 384 px.
    #[inline(always)]
    fn m_96(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(384.0))) }
    /// Margin: -384 px.
    #[inline(always)]
    fn m_neg_96(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-384.0))) }
    /// Margin: 448 px.
    #[inline(always)]
    fn m_112(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(448.0))) }
    /// Margin: -448 px.
    #[inline(always)]
    fn m_neg_112(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-448.0))) }
    /// Margin: 512 px.
    #[inline(always)]
    fn m_128(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(512.0))) }
    /// Margin: -512 px.
    #[inline(always)]
    fn m_neg_128(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Px(-512.0))) }
    /// Margin: auto.
    #[inline(always)]
    fn m_auto(self) -> Self { self.item_op(Op::Margin(ALL, MarginValue::Auto)) }
    /// Top margin: 0 px.
    #[inline(always)]
    fn mt_0(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(0.0))) }
    /// Top margin: -0 px.
    #[inline(always)]
    fn mt_neg_0(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-0.0))) }
    /// Top margin: 1 px.
    #[inline(always)]
    fn mt_px(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(1.0))) }
    /// Top margin: -1 px.
    #[inline(always)]
    fn mt_neg_px(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-1.0))) }
    /// Top margin: 2 px.
    #[inline(always)]
    fn mt_0p5(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(2.0))) }
    /// Top margin: -2 px.
    #[inline(always)]
    fn mt_neg_0p5(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-2.0))) }
    /// Top margin: 4 px.
    #[inline(always)]
    fn mt_1(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(4.0))) }
    /// Top margin: -4 px.
    #[inline(always)]
    fn mt_neg_1(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-4.0))) }
    /// Top margin: 6 px.
    #[inline(always)]
    fn mt_1p5(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(6.0))) }
    /// Top margin: -6 px.
    #[inline(always)]
    fn mt_neg_1p5(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-6.0))) }
    /// Top margin: 8 px.
    #[inline(always)]
    fn mt_2(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(8.0))) }
    /// Top margin: -8 px.
    #[inline(always)]
    fn mt_neg_2(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-8.0))) }
    /// Top margin: 10 px.
    #[inline(always)]
    fn mt_2p5(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(10.0))) }
    /// Top margin: -10 px.
    #[inline(always)]
    fn mt_neg_2p5(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-10.0))) }
    /// Top margin: 12 px.
    #[inline(always)]
    fn mt_3(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(12.0))) }
    /// Top margin: -12 px.
    #[inline(always)]
    fn mt_neg_3(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-12.0))) }
    /// Top margin: 14 px.
    #[inline(always)]
    fn mt_3p5(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(14.0))) }
    /// Top margin: -14 px.
    #[inline(always)]
    fn mt_neg_3p5(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-14.0))) }
    /// Top margin: 16 px.
    #[inline(always)]
    fn mt_4(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(16.0))) }
    /// Top margin: -16 px.
    #[inline(always)]
    fn mt_neg_4(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-16.0))) }
    /// Top margin: 20 px.
    #[inline(always)]
    fn mt_5(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(20.0))) }
    /// Top margin: -20 px.
    #[inline(always)]
    fn mt_neg_5(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-20.0))) }
    /// Top margin: 24 px.
    #[inline(always)]
    fn mt_6(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(24.0))) }
    /// Top margin: -24 px.
    #[inline(always)]
    fn mt_neg_6(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-24.0))) }
    /// Top margin: 28 px.
    #[inline(always)]
    fn mt_7(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(28.0))) }
    /// Top margin: -28 px.
    #[inline(always)]
    fn mt_neg_7(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-28.0))) }
    /// Top margin: 32 px.
    #[inline(always)]
    fn mt_8(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(32.0))) }
    /// Top margin: -32 px.
    #[inline(always)]
    fn mt_neg_8(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-32.0))) }
    /// Top margin: 36 px.
    #[inline(always)]
    fn mt_9(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(36.0))) }
    /// Top margin: -36 px.
    #[inline(always)]
    fn mt_neg_9(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-36.0))) }
    /// Top margin: 40 px.
    #[inline(always)]
    fn mt_10(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(40.0))) }
    /// Top margin: -40 px.
    #[inline(always)]
    fn mt_neg_10(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-40.0))) }
    /// Top margin: 44 px.
    #[inline(always)]
    fn mt_11(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(44.0))) }
    /// Top margin: -44 px.
    #[inline(always)]
    fn mt_neg_11(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-44.0))) }
    /// Top margin: 48 px.
    #[inline(always)]
    fn mt_12(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(48.0))) }
    /// Top margin: -48 px.
    #[inline(always)]
    fn mt_neg_12(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-48.0))) }
    /// Top margin: 56 px.
    #[inline(always)]
    fn mt_14(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(56.0))) }
    /// Top margin: -56 px.
    #[inline(always)]
    fn mt_neg_14(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-56.0))) }
    /// Top margin: 64 px.
    #[inline(always)]
    fn mt_16(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(64.0))) }
    /// Top margin: -64 px.
    #[inline(always)]
    fn mt_neg_16(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-64.0))) }
    /// Top margin: 80 px.
    #[inline(always)]
    fn mt_20(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(80.0))) }
    /// Top margin: -80 px.
    #[inline(always)]
    fn mt_neg_20(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-80.0))) }
    /// Top margin: 96 px.
    #[inline(always)]
    fn mt_24(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(96.0))) }
    /// Top margin: -96 px.
    #[inline(always)]
    fn mt_neg_24(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-96.0))) }
    /// Top margin: 112 px.
    #[inline(always)]
    fn mt_28(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(112.0))) }
    /// Top margin: -112 px.
    #[inline(always)]
    fn mt_neg_28(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-112.0))) }
    /// Top margin: 128 px.
    #[inline(always)]
    fn mt_32(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(128.0))) }
    /// Top margin: -128 px.
    #[inline(always)]
    fn mt_neg_32(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-128.0))) }
    /// Top margin: 144 px.
    #[inline(always)]
    fn mt_36(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(144.0))) }
    /// Top margin: -144 px.
    #[inline(always)]
    fn mt_neg_36(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-144.0))) }
    /// Top margin: 160 px.
    #[inline(always)]
    fn mt_40(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(160.0))) }
    /// Top margin: -160 px.
    #[inline(always)]
    fn mt_neg_40(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-160.0))) }
    /// Top margin: 176 px.
    #[inline(always)]
    fn mt_44(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(176.0))) }
    /// Top margin: -176 px.
    #[inline(always)]
    fn mt_neg_44(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-176.0))) }
    /// Top margin: 192 px.
    #[inline(always)]
    fn mt_48(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(192.0))) }
    /// Top margin: -192 px.
    #[inline(always)]
    fn mt_neg_48(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-192.0))) }
    /// Top margin: 208 px.
    #[inline(always)]
    fn mt_52(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(208.0))) }
    /// Top margin: -208 px.
    #[inline(always)]
    fn mt_neg_52(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-208.0))) }
    /// Top margin: 224 px.
    #[inline(always)]
    fn mt_56(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(224.0))) }
    /// Top margin: -224 px.
    #[inline(always)]
    fn mt_neg_56(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-224.0))) }
    /// Top margin: 240 px.
    #[inline(always)]
    fn mt_60(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(240.0))) }
    /// Top margin: -240 px.
    #[inline(always)]
    fn mt_neg_60(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-240.0))) }
    /// Top margin: 256 px.
    #[inline(always)]
    fn mt_64(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(256.0))) }
    /// Top margin: -256 px.
    #[inline(always)]
    fn mt_neg_64(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-256.0))) }
    /// Top margin: 288 px.
    #[inline(always)]
    fn mt_72(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(288.0))) }
    /// Top margin: -288 px.
    #[inline(always)]
    fn mt_neg_72(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-288.0))) }
    /// Top margin: 320 px.
    #[inline(always)]
    fn mt_80(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(320.0))) }
    /// Top margin: -320 px.
    #[inline(always)]
    fn mt_neg_80(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-320.0))) }
    /// Top margin: 384 px.
    #[inline(always)]
    fn mt_96(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(384.0))) }
    /// Top margin: -384 px.
    #[inline(always)]
    fn mt_neg_96(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-384.0))) }
    /// Top margin: 448 px.
    #[inline(always)]
    fn mt_112(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(448.0))) }
    /// Top margin: -448 px.
    #[inline(always)]
    fn mt_neg_112(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-448.0))) }
    /// Top margin: 512 px.
    #[inline(always)]
    fn mt_128(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(512.0))) }
    /// Top margin: -512 px.
    #[inline(always)]
    fn mt_neg_128(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Px(-512.0))) }
    /// Top margin: auto.
    #[inline(always)]
    fn mt_auto(self) -> Self { self.item_op(Op::Margin(T, MarginValue::Auto)) }
    /// Right margin: 0 px.
    #[inline(always)]
    fn mr_0(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(0.0))) }
    /// Right margin: -0 px.
    #[inline(always)]
    fn mr_neg_0(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-0.0))) }
    /// Right margin: 1 px.
    #[inline(always)]
    fn mr_px(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(1.0))) }
    /// Right margin: -1 px.
    #[inline(always)]
    fn mr_neg_px(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-1.0))) }
    /// Right margin: 2 px.
    #[inline(always)]
    fn mr_0p5(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(2.0))) }
    /// Right margin: -2 px.
    #[inline(always)]
    fn mr_neg_0p5(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-2.0))) }
    /// Right margin: 4 px.
    #[inline(always)]
    fn mr_1(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(4.0))) }
    /// Right margin: -4 px.
    #[inline(always)]
    fn mr_neg_1(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-4.0))) }
    /// Right margin: 6 px.
    #[inline(always)]
    fn mr_1p5(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(6.0))) }
    /// Right margin: -6 px.
    #[inline(always)]
    fn mr_neg_1p5(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-6.0))) }
    /// Right margin: 8 px.
    #[inline(always)]
    fn mr_2(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(8.0))) }
    /// Right margin: -8 px.
    #[inline(always)]
    fn mr_neg_2(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-8.0))) }
    /// Right margin: 10 px.
    #[inline(always)]
    fn mr_2p5(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(10.0))) }
    /// Right margin: -10 px.
    #[inline(always)]
    fn mr_neg_2p5(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-10.0))) }
    /// Right margin: 12 px.
    #[inline(always)]
    fn mr_3(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(12.0))) }
    /// Right margin: -12 px.
    #[inline(always)]
    fn mr_neg_3(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-12.0))) }
    /// Right margin: 14 px.
    #[inline(always)]
    fn mr_3p5(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(14.0))) }
    /// Right margin: -14 px.
    #[inline(always)]
    fn mr_neg_3p5(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-14.0))) }
    /// Right margin: 16 px.
    #[inline(always)]
    fn mr_4(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(16.0))) }
    /// Right margin: -16 px.
    #[inline(always)]
    fn mr_neg_4(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-16.0))) }
    /// Right margin: 20 px.
    #[inline(always)]
    fn mr_5(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(20.0))) }
    /// Right margin: -20 px.
    #[inline(always)]
    fn mr_neg_5(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-20.0))) }
    /// Right margin: 24 px.
    #[inline(always)]
    fn mr_6(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(24.0))) }
    /// Right margin: -24 px.
    #[inline(always)]
    fn mr_neg_6(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-24.0))) }
    /// Right margin: 28 px.
    #[inline(always)]
    fn mr_7(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(28.0))) }
    /// Right margin: -28 px.
    #[inline(always)]
    fn mr_neg_7(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-28.0))) }
    /// Right margin: 32 px.
    #[inline(always)]
    fn mr_8(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(32.0))) }
    /// Right margin: -32 px.
    #[inline(always)]
    fn mr_neg_8(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-32.0))) }
    /// Right margin: 36 px.
    #[inline(always)]
    fn mr_9(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(36.0))) }
    /// Right margin: -36 px.
    #[inline(always)]
    fn mr_neg_9(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-36.0))) }
    /// Right margin: 40 px.
    #[inline(always)]
    fn mr_10(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(40.0))) }
    /// Right margin: -40 px.
    #[inline(always)]
    fn mr_neg_10(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-40.0))) }
    /// Right margin: 44 px.
    #[inline(always)]
    fn mr_11(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(44.0))) }
    /// Right margin: -44 px.
    #[inline(always)]
    fn mr_neg_11(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-44.0))) }
    /// Right margin: 48 px.
    #[inline(always)]
    fn mr_12(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(48.0))) }
    /// Right margin: -48 px.
    #[inline(always)]
    fn mr_neg_12(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-48.0))) }
    /// Right margin: 56 px.
    #[inline(always)]
    fn mr_14(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(56.0))) }
    /// Right margin: -56 px.
    #[inline(always)]
    fn mr_neg_14(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-56.0))) }
    /// Right margin: 64 px.
    #[inline(always)]
    fn mr_16(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(64.0))) }
    /// Right margin: -64 px.
    #[inline(always)]
    fn mr_neg_16(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-64.0))) }
    /// Right margin: 80 px.
    #[inline(always)]
    fn mr_20(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(80.0))) }
    /// Right margin: -80 px.
    #[inline(always)]
    fn mr_neg_20(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-80.0))) }
    /// Right margin: 96 px.
    #[inline(always)]
    fn mr_24(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(96.0))) }
    /// Right margin: -96 px.
    #[inline(always)]
    fn mr_neg_24(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-96.0))) }
    /// Right margin: 112 px.
    #[inline(always)]
    fn mr_28(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(112.0))) }
    /// Right margin: -112 px.
    #[inline(always)]
    fn mr_neg_28(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-112.0))) }
    /// Right margin: 128 px.
    #[inline(always)]
    fn mr_32(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(128.0))) }
    /// Right margin: -128 px.
    #[inline(always)]
    fn mr_neg_32(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-128.0))) }
    /// Right margin: 144 px.
    #[inline(always)]
    fn mr_36(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(144.0))) }
    /// Right margin: -144 px.
    #[inline(always)]
    fn mr_neg_36(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-144.0))) }
    /// Right margin: 160 px.
    #[inline(always)]
    fn mr_40(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(160.0))) }
    /// Right margin: -160 px.
    #[inline(always)]
    fn mr_neg_40(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-160.0))) }
    /// Right margin: 176 px.
    #[inline(always)]
    fn mr_44(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(176.0))) }
    /// Right margin: -176 px.
    #[inline(always)]
    fn mr_neg_44(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-176.0))) }
    /// Right margin: 192 px.
    #[inline(always)]
    fn mr_48(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(192.0))) }
    /// Right margin: -192 px.
    #[inline(always)]
    fn mr_neg_48(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-192.0))) }
    /// Right margin: 208 px.
    #[inline(always)]
    fn mr_52(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(208.0))) }
    /// Right margin: -208 px.
    #[inline(always)]
    fn mr_neg_52(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-208.0))) }
    /// Right margin: 224 px.
    #[inline(always)]
    fn mr_56(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(224.0))) }
    /// Right margin: -224 px.
    #[inline(always)]
    fn mr_neg_56(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-224.0))) }
    /// Right margin: 240 px.
    #[inline(always)]
    fn mr_60(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(240.0))) }
    /// Right margin: -240 px.
    #[inline(always)]
    fn mr_neg_60(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-240.0))) }
    /// Right margin: 256 px.
    #[inline(always)]
    fn mr_64(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(256.0))) }
    /// Right margin: -256 px.
    #[inline(always)]
    fn mr_neg_64(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-256.0))) }
    /// Right margin: 288 px.
    #[inline(always)]
    fn mr_72(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(288.0))) }
    /// Right margin: -288 px.
    #[inline(always)]
    fn mr_neg_72(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-288.0))) }
    /// Right margin: 320 px.
    #[inline(always)]
    fn mr_80(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(320.0))) }
    /// Right margin: -320 px.
    #[inline(always)]
    fn mr_neg_80(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-320.0))) }
    /// Right margin: 384 px.
    #[inline(always)]
    fn mr_96(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(384.0))) }
    /// Right margin: -384 px.
    #[inline(always)]
    fn mr_neg_96(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-384.0))) }
    /// Right margin: 448 px.
    #[inline(always)]
    fn mr_112(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(448.0))) }
    /// Right margin: -448 px.
    #[inline(always)]
    fn mr_neg_112(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-448.0))) }
    /// Right margin: 512 px.
    #[inline(always)]
    fn mr_128(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(512.0))) }
    /// Right margin: -512 px.
    #[inline(always)]
    fn mr_neg_128(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Px(-512.0))) }
    /// Right margin: auto.
    #[inline(always)]
    fn mr_auto(self) -> Self { self.item_op(Op::Margin(R, MarginValue::Auto)) }
    /// Bottom margin: 0 px.
    #[inline(always)]
    fn mb_0(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(0.0))) }
    /// Bottom margin: -0 px.
    #[inline(always)]
    fn mb_neg_0(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-0.0))) }
    /// Bottom margin: 1 px.
    #[inline(always)]
    fn mb_px(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(1.0))) }
    /// Bottom margin: -1 px.
    #[inline(always)]
    fn mb_neg_px(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-1.0))) }
    /// Bottom margin: 2 px.
    #[inline(always)]
    fn mb_0p5(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(2.0))) }
    /// Bottom margin: -2 px.
    #[inline(always)]
    fn mb_neg_0p5(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-2.0))) }
    /// Bottom margin: 4 px.
    #[inline(always)]
    fn mb_1(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(4.0))) }
    /// Bottom margin: -4 px.
    #[inline(always)]
    fn mb_neg_1(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-4.0))) }
    /// Bottom margin: 6 px.
    #[inline(always)]
    fn mb_1p5(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(6.0))) }
    /// Bottom margin: -6 px.
    #[inline(always)]
    fn mb_neg_1p5(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-6.0))) }
    /// Bottom margin: 8 px.
    #[inline(always)]
    fn mb_2(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(8.0))) }
    /// Bottom margin: -8 px.
    #[inline(always)]
    fn mb_neg_2(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-8.0))) }
    /// Bottom margin: 10 px.
    #[inline(always)]
    fn mb_2p5(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(10.0))) }
    /// Bottom margin: -10 px.
    #[inline(always)]
    fn mb_neg_2p5(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-10.0))) }
    /// Bottom margin: 12 px.
    #[inline(always)]
    fn mb_3(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(12.0))) }
    /// Bottom margin: -12 px.
    #[inline(always)]
    fn mb_neg_3(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-12.0))) }
    /// Bottom margin: 14 px.
    #[inline(always)]
    fn mb_3p5(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(14.0))) }
    /// Bottom margin: -14 px.
    #[inline(always)]
    fn mb_neg_3p5(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-14.0))) }
    /// Bottom margin: 16 px.
    #[inline(always)]
    fn mb_4(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(16.0))) }
    /// Bottom margin: -16 px.
    #[inline(always)]
    fn mb_neg_4(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-16.0))) }
    /// Bottom margin: 20 px.
    #[inline(always)]
    fn mb_5(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(20.0))) }
    /// Bottom margin: -20 px.
    #[inline(always)]
    fn mb_neg_5(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-20.0))) }
    /// Bottom margin: 24 px.
    #[inline(always)]
    fn mb_6(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(24.0))) }
    /// Bottom margin: -24 px.
    #[inline(always)]
    fn mb_neg_6(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-24.0))) }
    /// Bottom margin: 28 px.
    #[inline(always)]
    fn mb_7(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(28.0))) }
    /// Bottom margin: -28 px.
    #[inline(always)]
    fn mb_neg_7(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-28.0))) }
    /// Bottom margin: 32 px.
    #[inline(always)]
    fn mb_8(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(32.0))) }
    /// Bottom margin: -32 px.
    #[inline(always)]
    fn mb_neg_8(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-32.0))) }
    /// Bottom margin: 36 px.
    #[inline(always)]
    fn mb_9(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(36.0))) }
    /// Bottom margin: -36 px.
    #[inline(always)]
    fn mb_neg_9(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-36.0))) }
    /// Bottom margin: 40 px.
    #[inline(always)]
    fn mb_10(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(40.0))) }
    /// Bottom margin: -40 px.
    #[inline(always)]
    fn mb_neg_10(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-40.0))) }
    /// Bottom margin: 44 px.
    #[inline(always)]
    fn mb_11(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(44.0))) }
    /// Bottom margin: -44 px.
    #[inline(always)]
    fn mb_neg_11(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-44.0))) }
    /// Bottom margin: 48 px.
    #[inline(always)]
    fn mb_12(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(48.0))) }
    /// Bottom margin: -48 px.
    #[inline(always)]
    fn mb_neg_12(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-48.0))) }
    /// Bottom margin: 56 px.
    #[inline(always)]
    fn mb_14(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(56.0))) }
    /// Bottom margin: -56 px.
    #[inline(always)]
    fn mb_neg_14(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-56.0))) }
    /// Bottom margin: 64 px.
    #[inline(always)]
    fn mb_16(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(64.0))) }
    /// Bottom margin: -64 px.
    #[inline(always)]
    fn mb_neg_16(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-64.0))) }
    /// Bottom margin: 80 px.
    #[inline(always)]
    fn mb_20(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(80.0))) }
    /// Bottom margin: -80 px.
    #[inline(always)]
    fn mb_neg_20(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-80.0))) }
    /// Bottom margin: 96 px.
    #[inline(always)]
    fn mb_24(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(96.0))) }
    /// Bottom margin: -96 px.
    #[inline(always)]
    fn mb_neg_24(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-96.0))) }
    /// Bottom margin: 112 px.
    #[inline(always)]
    fn mb_28(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(112.0))) }
    /// Bottom margin: -112 px.
    #[inline(always)]
    fn mb_neg_28(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-112.0))) }
    /// Bottom margin: 128 px.
    #[inline(always)]
    fn mb_32(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(128.0))) }
    /// Bottom margin: -128 px.
    #[inline(always)]
    fn mb_neg_32(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-128.0))) }
    /// Bottom margin: 144 px.
    #[inline(always)]
    fn mb_36(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(144.0))) }
    /// Bottom margin: -144 px.
    #[inline(always)]
    fn mb_neg_36(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-144.0))) }
    /// Bottom margin: 160 px.
    #[inline(always)]
    fn mb_40(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(160.0))) }
    /// Bottom margin: -160 px.
    #[inline(always)]
    fn mb_neg_40(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-160.0))) }
    /// Bottom margin: 176 px.
    #[inline(always)]
    fn mb_44(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(176.0))) }
    /// Bottom margin: -176 px.
    #[inline(always)]
    fn mb_neg_44(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-176.0))) }
    /// Bottom margin: 192 px.
    #[inline(always)]
    fn mb_48(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(192.0))) }
    /// Bottom margin: -192 px.
    #[inline(always)]
    fn mb_neg_48(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-192.0))) }
    /// Bottom margin: 208 px.
    #[inline(always)]
    fn mb_52(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(208.0))) }
    /// Bottom margin: -208 px.
    #[inline(always)]
    fn mb_neg_52(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-208.0))) }
    /// Bottom margin: 224 px.
    #[inline(always)]
    fn mb_56(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(224.0))) }
    /// Bottom margin: -224 px.
    #[inline(always)]
    fn mb_neg_56(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-224.0))) }
    /// Bottom margin: 240 px.
    #[inline(always)]
    fn mb_60(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(240.0))) }
    /// Bottom margin: -240 px.
    #[inline(always)]
    fn mb_neg_60(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-240.0))) }
    /// Bottom margin: 256 px.
    #[inline(always)]
    fn mb_64(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(256.0))) }
    /// Bottom margin: -256 px.
    #[inline(always)]
    fn mb_neg_64(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-256.0))) }
    /// Bottom margin: 288 px.
    #[inline(always)]
    fn mb_72(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(288.0))) }
    /// Bottom margin: -288 px.
    #[inline(always)]
    fn mb_neg_72(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-288.0))) }
    /// Bottom margin: 320 px.
    #[inline(always)]
    fn mb_80(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(320.0))) }
    /// Bottom margin: -320 px.
    #[inline(always)]
    fn mb_neg_80(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-320.0))) }
    /// Bottom margin: 384 px.
    #[inline(always)]
    fn mb_96(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(384.0))) }
    /// Bottom margin: -384 px.
    #[inline(always)]
    fn mb_neg_96(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-384.0))) }
    /// Bottom margin: 448 px.
    #[inline(always)]
    fn mb_112(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(448.0))) }
    /// Bottom margin: -448 px.
    #[inline(always)]
    fn mb_neg_112(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-448.0))) }
    /// Bottom margin: 512 px.
    #[inline(always)]
    fn mb_128(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(512.0))) }
    /// Bottom margin: -512 px.
    #[inline(always)]
    fn mb_neg_128(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Px(-512.0))) }
    /// Bottom margin: auto.
    #[inline(always)]
    fn mb_auto(self) -> Self { self.item_op(Op::Margin(B, MarginValue::Auto)) }
    /// Left margin: 0 px.
    #[inline(always)]
    fn ml_0(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(0.0))) }
    /// Left margin: -0 px.
    #[inline(always)]
    fn ml_neg_0(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-0.0))) }
    /// Left margin: 1 px.
    #[inline(always)]
    fn ml_px(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(1.0))) }
    /// Left margin: -1 px.
    #[inline(always)]
    fn ml_neg_px(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-1.0))) }
    /// Left margin: 2 px.
    #[inline(always)]
    fn ml_0p5(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(2.0))) }
    /// Left margin: -2 px.
    #[inline(always)]
    fn ml_neg_0p5(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-2.0))) }
    /// Left margin: 4 px.
    #[inline(always)]
    fn ml_1(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(4.0))) }
    /// Left margin: -4 px.
    #[inline(always)]
    fn ml_neg_1(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-4.0))) }
    /// Left margin: 6 px.
    #[inline(always)]
    fn ml_1p5(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(6.0))) }
    /// Left margin: -6 px.
    #[inline(always)]
    fn ml_neg_1p5(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-6.0))) }
    /// Left margin: 8 px.
    #[inline(always)]
    fn ml_2(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(8.0))) }
    /// Left margin: -8 px.
    #[inline(always)]
    fn ml_neg_2(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-8.0))) }
    /// Left margin: 10 px.
    #[inline(always)]
    fn ml_2p5(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(10.0))) }
    /// Left margin: -10 px.
    #[inline(always)]
    fn ml_neg_2p5(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-10.0))) }
    /// Left margin: 12 px.
    #[inline(always)]
    fn ml_3(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(12.0))) }
    /// Left margin: -12 px.
    #[inline(always)]
    fn ml_neg_3(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-12.0))) }
    /// Left margin: 14 px.
    #[inline(always)]
    fn ml_3p5(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(14.0))) }
    /// Left margin: -14 px.
    #[inline(always)]
    fn ml_neg_3p5(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-14.0))) }
    /// Left margin: 16 px.
    #[inline(always)]
    fn ml_4(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(16.0))) }
    /// Left margin: -16 px.
    #[inline(always)]
    fn ml_neg_4(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-16.0))) }
    /// Left margin: 20 px.
    #[inline(always)]
    fn ml_5(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(20.0))) }
    /// Left margin: -20 px.
    #[inline(always)]
    fn ml_neg_5(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-20.0))) }
    /// Left margin: 24 px.
    #[inline(always)]
    fn ml_6(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(24.0))) }
    /// Left margin: -24 px.
    #[inline(always)]
    fn ml_neg_6(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-24.0))) }
    /// Left margin: 28 px.
    #[inline(always)]
    fn ml_7(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(28.0))) }
    /// Left margin: -28 px.
    #[inline(always)]
    fn ml_neg_7(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-28.0))) }
    /// Left margin: 32 px.
    #[inline(always)]
    fn ml_8(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(32.0))) }
    /// Left margin: -32 px.
    #[inline(always)]
    fn ml_neg_8(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-32.0))) }
    /// Left margin: 36 px.
    #[inline(always)]
    fn ml_9(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(36.0))) }
    /// Left margin: -36 px.
    #[inline(always)]
    fn ml_neg_9(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-36.0))) }
    /// Left margin: 40 px.
    #[inline(always)]
    fn ml_10(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(40.0))) }
    /// Left margin: -40 px.
    #[inline(always)]
    fn ml_neg_10(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-40.0))) }
    /// Left margin: 44 px.
    #[inline(always)]
    fn ml_11(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(44.0))) }
    /// Left margin: -44 px.
    #[inline(always)]
    fn ml_neg_11(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-44.0))) }
    /// Left margin: 48 px.
    #[inline(always)]
    fn ml_12(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(48.0))) }
    /// Left margin: -48 px.
    #[inline(always)]
    fn ml_neg_12(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-48.0))) }
    /// Left margin: 56 px.
    #[inline(always)]
    fn ml_14(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(56.0))) }
    /// Left margin: -56 px.
    #[inline(always)]
    fn ml_neg_14(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-56.0))) }
    /// Left margin: 64 px.
    #[inline(always)]
    fn ml_16(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(64.0))) }
    /// Left margin: -64 px.
    #[inline(always)]
    fn ml_neg_16(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-64.0))) }
    /// Left margin: 80 px.
    #[inline(always)]
    fn ml_20(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(80.0))) }
    /// Left margin: -80 px.
    #[inline(always)]
    fn ml_neg_20(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-80.0))) }
    /// Left margin: 96 px.
    #[inline(always)]
    fn ml_24(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(96.0))) }
    /// Left margin: -96 px.
    #[inline(always)]
    fn ml_neg_24(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-96.0))) }
    /// Left margin: 112 px.
    #[inline(always)]
    fn ml_28(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(112.0))) }
    /// Left margin: -112 px.
    #[inline(always)]
    fn ml_neg_28(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-112.0))) }
    /// Left margin: 128 px.
    #[inline(always)]
    fn ml_32(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(128.0))) }
    /// Left margin: -128 px.
    #[inline(always)]
    fn ml_neg_32(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-128.0))) }
    /// Left margin: 144 px.
    #[inline(always)]
    fn ml_36(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(144.0))) }
    /// Left margin: -144 px.
    #[inline(always)]
    fn ml_neg_36(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-144.0))) }
    /// Left margin: 160 px.
    #[inline(always)]
    fn ml_40(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(160.0))) }
    /// Left margin: -160 px.
    #[inline(always)]
    fn ml_neg_40(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-160.0))) }
    /// Left margin: 176 px.
    #[inline(always)]
    fn ml_44(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(176.0))) }
    /// Left margin: -176 px.
    #[inline(always)]
    fn ml_neg_44(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-176.0))) }
    /// Left margin: 192 px.
    #[inline(always)]
    fn ml_48(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(192.0))) }
    /// Left margin: -192 px.
    #[inline(always)]
    fn ml_neg_48(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-192.0))) }
    /// Left margin: 208 px.
    #[inline(always)]
    fn ml_52(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(208.0))) }
    /// Left margin: -208 px.
    #[inline(always)]
    fn ml_neg_52(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-208.0))) }
    /// Left margin: 224 px.
    #[inline(always)]
    fn ml_56(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(224.0))) }
    /// Left margin: -224 px.
    #[inline(always)]
    fn ml_neg_56(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-224.0))) }
    /// Left margin: 240 px.
    #[inline(always)]
    fn ml_60(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(240.0))) }
    /// Left margin: -240 px.
    #[inline(always)]
    fn ml_neg_60(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-240.0))) }
    /// Left margin: 256 px.
    #[inline(always)]
    fn ml_64(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(256.0))) }
    /// Left margin: -256 px.
    #[inline(always)]
    fn ml_neg_64(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-256.0))) }
    /// Left margin: 288 px.
    #[inline(always)]
    fn ml_72(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(288.0))) }
    /// Left margin: -288 px.
    #[inline(always)]
    fn ml_neg_72(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-288.0))) }
    /// Left margin: 320 px.
    #[inline(always)]
    fn ml_80(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(320.0))) }
    /// Left margin: -320 px.
    #[inline(always)]
    fn ml_neg_80(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-320.0))) }
    /// Left margin: 384 px.
    #[inline(always)]
    fn ml_96(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(384.0))) }
    /// Left margin: -384 px.
    #[inline(always)]
    fn ml_neg_96(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-384.0))) }
    /// Left margin: 448 px.
    #[inline(always)]
    fn ml_112(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(448.0))) }
    /// Left margin: -448 px.
    #[inline(always)]
    fn ml_neg_112(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-448.0))) }
    /// Left margin: 512 px.
    #[inline(always)]
    fn ml_128(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(512.0))) }
    /// Left margin: -512 px.
    #[inline(always)]
    fn ml_neg_128(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Px(-512.0))) }
    /// Left margin: auto.
    #[inline(always)]
    fn ml_auto(self) -> Self { self.item_op(Op::Margin(L, MarginValue::Auto)) }
    /// Left and right margin: 0 px.
    #[inline(always)]
    fn mx_0(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(0.0))) }
    /// Left and right margin: -0 px.
    #[inline(always)]
    fn mx_neg_0(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-0.0))) }
    /// Left and right margin: 1 px.
    #[inline(always)]
    fn mx_px(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(1.0))) }
    /// Left and right margin: -1 px.
    #[inline(always)]
    fn mx_neg_px(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-1.0))) }
    /// Left and right margin: 2 px.
    #[inline(always)]
    fn mx_0p5(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(2.0))) }
    /// Left and right margin: -2 px.
    #[inline(always)]
    fn mx_neg_0p5(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-2.0))) }
    /// Left and right margin: 4 px.
    #[inline(always)]
    fn mx_1(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(4.0))) }
    /// Left and right margin: -4 px.
    #[inline(always)]
    fn mx_neg_1(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-4.0))) }
    /// Left and right margin: 6 px.
    #[inline(always)]
    fn mx_1p5(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(6.0))) }
    /// Left and right margin: -6 px.
    #[inline(always)]
    fn mx_neg_1p5(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-6.0))) }
    /// Left and right margin: 8 px.
    #[inline(always)]
    fn mx_2(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(8.0))) }
    /// Left and right margin: -8 px.
    #[inline(always)]
    fn mx_neg_2(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-8.0))) }
    /// Left and right margin: 10 px.
    #[inline(always)]
    fn mx_2p5(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(10.0))) }
    /// Left and right margin: -10 px.
    #[inline(always)]
    fn mx_neg_2p5(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-10.0))) }
    /// Left and right margin: 12 px.
    #[inline(always)]
    fn mx_3(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(12.0))) }
    /// Left and right margin: -12 px.
    #[inline(always)]
    fn mx_neg_3(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-12.0))) }
    /// Left and right margin: 14 px.
    #[inline(always)]
    fn mx_3p5(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(14.0))) }
    /// Left and right margin: -14 px.
    #[inline(always)]
    fn mx_neg_3p5(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-14.0))) }
    /// Left and right margin: 16 px.
    #[inline(always)]
    fn mx_4(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(16.0))) }
    /// Left and right margin: -16 px.
    #[inline(always)]
    fn mx_neg_4(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-16.0))) }
    /// Left and right margin: 20 px.
    #[inline(always)]
    fn mx_5(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(20.0))) }
    /// Left and right margin: -20 px.
    #[inline(always)]
    fn mx_neg_5(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-20.0))) }
    /// Left and right margin: 24 px.
    #[inline(always)]
    fn mx_6(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(24.0))) }
    /// Left and right margin: -24 px.
    #[inline(always)]
    fn mx_neg_6(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-24.0))) }
    /// Left and right margin: 28 px.
    #[inline(always)]
    fn mx_7(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(28.0))) }
    /// Left and right margin: -28 px.
    #[inline(always)]
    fn mx_neg_7(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-28.0))) }
    /// Left and right margin: 32 px.
    #[inline(always)]
    fn mx_8(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(32.0))) }
    /// Left and right margin: -32 px.
    #[inline(always)]
    fn mx_neg_8(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-32.0))) }
    /// Left and right margin: 36 px.
    #[inline(always)]
    fn mx_9(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(36.0))) }
    /// Left and right margin: -36 px.
    #[inline(always)]
    fn mx_neg_9(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-36.0))) }
    /// Left and right margin: 40 px.
    #[inline(always)]
    fn mx_10(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(40.0))) }
    /// Left and right margin: -40 px.
    #[inline(always)]
    fn mx_neg_10(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-40.0))) }
    /// Left and right margin: 44 px.
    #[inline(always)]
    fn mx_11(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(44.0))) }
    /// Left and right margin: -44 px.
    #[inline(always)]
    fn mx_neg_11(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-44.0))) }
    /// Left and right margin: 48 px.
    #[inline(always)]
    fn mx_12(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(48.0))) }
    /// Left and right margin: -48 px.
    #[inline(always)]
    fn mx_neg_12(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-48.0))) }
    /// Left and right margin: 56 px.
    #[inline(always)]
    fn mx_14(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(56.0))) }
    /// Left and right margin: -56 px.
    #[inline(always)]
    fn mx_neg_14(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-56.0))) }
    /// Left and right margin: 64 px.
    #[inline(always)]
    fn mx_16(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(64.0))) }
    /// Left and right margin: -64 px.
    #[inline(always)]
    fn mx_neg_16(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-64.0))) }
    /// Left and right margin: 80 px.
    #[inline(always)]
    fn mx_20(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(80.0))) }
    /// Left and right margin: -80 px.
    #[inline(always)]
    fn mx_neg_20(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-80.0))) }
    /// Left and right margin: 96 px.
    #[inline(always)]
    fn mx_24(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(96.0))) }
    /// Left and right margin: -96 px.
    #[inline(always)]
    fn mx_neg_24(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-96.0))) }
    /// Left and right margin: 112 px.
    #[inline(always)]
    fn mx_28(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(112.0))) }
    /// Left and right margin: -112 px.
    #[inline(always)]
    fn mx_neg_28(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-112.0))) }
    /// Left and right margin: 128 px.
    #[inline(always)]
    fn mx_32(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(128.0))) }
    /// Left and right margin: -128 px.
    #[inline(always)]
    fn mx_neg_32(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-128.0))) }
    /// Left and right margin: 144 px.
    #[inline(always)]
    fn mx_36(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(144.0))) }
    /// Left and right margin: -144 px.
    #[inline(always)]
    fn mx_neg_36(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-144.0))) }
    /// Left and right margin: 160 px.
    #[inline(always)]
    fn mx_40(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(160.0))) }
    /// Left and right margin: -160 px.
    #[inline(always)]
    fn mx_neg_40(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-160.0))) }
    /// Left and right margin: 176 px.
    #[inline(always)]
    fn mx_44(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(176.0))) }
    /// Left and right margin: -176 px.
    #[inline(always)]
    fn mx_neg_44(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-176.0))) }
    /// Left and right margin: 192 px.
    #[inline(always)]
    fn mx_48(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(192.0))) }
    /// Left and right margin: -192 px.
    #[inline(always)]
    fn mx_neg_48(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-192.0))) }
    /// Left and right margin: 208 px.
    #[inline(always)]
    fn mx_52(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(208.0))) }
    /// Left and right margin: -208 px.
    #[inline(always)]
    fn mx_neg_52(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-208.0))) }
    /// Left and right margin: 224 px.
    #[inline(always)]
    fn mx_56(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(224.0))) }
    /// Left and right margin: -224 px.
    #[inline(always)]
    fn mx_neg_56(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-224.0))) }
    /// Left and right margin: 240 px.
    #[inline(always)]
    fn mx_60(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(240.0))) }
    /// Left and right margin: -240 px.
    #[inline(always)]
    fn mx_neg_60(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-240.0))) }
    /// Left and right margin: 256 px.
    #[inline(always)]
    fn mx_64(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(256.0))) }
    /// Left and right margin: -256 px.
    #[inline(always)]
    fn mx_neg_64(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-256.0))) }
    /// Left and right margin: 288 px.
    #[inline(always)]
    fn mx_72(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(288.0))) }
    /// Left and right margin: -288 px.
    #[inline(always)]
    fn mx_neg_72(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-288.0))) }
    /// Left and right margin: 320 px.
    #[inline(always)]
    fn mx_80(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(320.0))) }
    /// Left and right margin: -320 px.
    #[inline(always)]
    fn mx_neg_80(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-320.0))) }
    /// Left and right margin: 384 px.
    #[inline(always)]
    fn mx_96(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(384.0))) }
    /// Left and right margin: -384 px.
    #[inline(always)]
    fn mx_neg_96(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-384.0))) }
    /// Left and right margin: 448 px.
    #[inline(always)]
    fn mx_112(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(448.0))) }
    /// Left and right margin: -448 px.
    #[inline(always)]
    fn mx_neg_112(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-448.0))) }
    /// Left and right margin: 512 px.
    #[inline(always)]
    fn mx_128(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(512.0))) }
    /// Left and right margin: -512 px.
    #[inline(always)]
    fn mx_neg_128(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Px(-512.0))) }
    /// Left and right margin: auto.
    #[inline(always)]
    fn mx_auto(self) -> Self { self.item_op(Op::Margin(L | R, MarginValue::Auto)) }
    /// Top and bottom margin: 0 px.
    #[inline(always)]
    fn my_0(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(0.0))) }
    /// Top and bottom margin: -0 px.
    #[inline(always)]
    fn my_neg_0(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-0.0))) }
    /// Top and bottom margin: 1 px.
    #[inline(always)]
    fn my_px(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(1.0))) }
    /// Top and bottom margin: -1 px.
    #[inline(always)]
    fn my_neg_px(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-1.0))) }
    /// Top and bottom margin: 2 px.
    #[inline(always)]
    fn my_0p5(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(2.0))) }
    /// Top and bottom margin: -2 px.
    #[inline(always)]
    fn my_neg_0p5(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-2.0))) }
    /// Top and bottom margin: 4 px.
    #[inline(always)]
    fn my_1(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(4.0))) }
    /// Top and bottom margin: -4 px.
    #[inline(always)]
    fn my_neg_1(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-4.0))) }
    /// Top and bottom margin: 6 px.
    #[inline(always)]
    fn my_1p5(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(6.0))) }
    /// Top and bottom margin: -6 px.
    #[inline(always)]
    fn my_neg_1p5(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-6.0))) }
    /// Top and bottom margin: 8 px.
    #[inline(always)]
    fn my_2(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(8.0))) }
    /// Top and bottom margin: -8 px.
    #[inline(always)]
    fn my_neg_2(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-8.0))) }
    /// Top and bottom margin: 10 px.
    #[inline(always)]
    fn my_2p5(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(10.0))) }
    /// Top and bottom margin: -10 px.
    #[inline(always)]
    fn my_neg_2p5(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-10.0))) }
    /// Top and bottom margin: 12 px.
    #[inline(always)]
    fn my_3(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(12.0))) }
    /// Top and bottom margin: -12 px.
    #[inline(always)]
    fn my_neg_3(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-12.0))) }
    /// Top and bottom margin: 14 px.
    #[inline(always)]
    fn my_3p5(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(14.0))) }
    /// Top and bottom margin: -14 px.
    #[inline(always)]
    fn my_neg_3p5(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-14.0))) }
    /// Top and bottom margin: 16 px.
    #[inline(always)]
    fn my_4(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(16.0))) }
    /// Top and bottom margin: -16 px.
    #[inline(always)]
    fn my_neg_4(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-16.0))) }
    /// Top and bottom margin: 20 px.
    #[inline(always)]
    fn my_5(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(20.0))) }
    /// Top and bottom margin: -20 px.
    #[inline(always)]
    fn my_neg_5(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-20.0))) }
    /// Top and bottom margin: 24 px.
    #[inline(always)]
    fn my_6(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(24.0))) }
    /// Top and bottom margin: -24 px.
    #[inline(always)]
    fn my_neg_6(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-24.0))) }
    /// Top and bottom margin: 28 px.
    #[inline(always)]
    fn my_7(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(28.0))) }
    /// Top and bottom margin: -28 px.
    #[inline(always)]
    fn my_neg_7(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-28.0))) }
    /// Top and bottom margin: 32 px.
    #[inline(always)]
    fn my_8(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(32.0))) }
    /// Top and bottom margin: -32 px.
    #[inline(always)]
    fn my_neg_8(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-32.0))) }
    /// Top and bottom margin: 36 px.
    #[inline(always)]
    fn my_9(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(36.0))) }
    /// Top and bottom margin: -36 px.
    #[inline(always)]
    fn my_neg_9(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-36.0))) }
    /// Top and bottom margin: 40 px.
    #[inline(always)]
    fn my_10(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(40.0))) }
    /// Top and bottom margin: -40 px.
    #[inline(always)]
    fn my_neg_10(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-40.0))) }
    /// Top and bottom margin: 44 px.
    #[inline(always)]
    fn my_11(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(44.0))) }
    /// Top and bottom margin: -44 px.
    #[inline(always)]
    fn my_neg_11(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-44.0))) }
    /// Top and bottom margin: 48 px.
    #[inline(always)]
    fn my_12(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(48.0))) }
    /// Top and bottom margin: -48 px.
    #[inline(always)]
    fn my_neg_12(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-48.0))) }
    /// Top and bottom margin: 56 px.
    #[inline(always)]
    fn my_14(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(56.0))) }
    /// Top and bottom margin: -56 px.
    #[inline(always)]
    fn my_neg_14(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-56.0))) }
    /// Top and bottom margin: 64 px.
    #[inline(always)]
    fn my_16(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(64.0))) }
    /// Top and bottom margin: -64 px.
    #[inline(always)]
    fn my_neg_16(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-64.0))) }
    /// Top and bottom margin: 80 px.
    #[inline(always)]
    fn my_20(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(80.0))) }
    /// Top and bottom margin: -80 px.
    #[inline(always)]
    fn my_neg_20(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-80.0))) }
    /// Top and bottom margin: 96 px.
    #[inline(always)]
    fn my_24(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(96.0))) }
    /// Top and bottom margin: -96 px.
    #[inline(always)]
    fn my_neg_24(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-96.0))) }
    /// Top and bottom margin: 112 px.
    #[inline(always)]
    fn my_28(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(112.0))) }
    /// Top and bottom margin: -112 px.
    #[inline(always)]
    fn my_neg_28(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-112.0))) }
    /// Top and bottom margin: 128 px.
    #[inline(always)]
    fn my_32(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(128.0))) }
    /// Top and bottom margin: -128 px.
    #[inline(always)]
    fn my_neg_32(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-128.0))) }
    /// Top and bottom margin: 144 px.
    #[inline(always)]
    fn my_36(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(144.0))) }
    /// Top and bottom margin: -144 px.
    #[inline(always)]
    fn my_neg_36(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-144.0))) }
    /// Top and bottom margin: 160 px.
    #[inline(always)]
    fn my_40(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(160.0))) }
    /// Top and bottom margin: -160 px.
    #[inline(always)]
    fn my_neg_40(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-160.0))) }
    /// Top and bottom margin: 176 px.
    #[inline(always)]
    fn my_44(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(176.0))) }
    /// Top and bottom margin: -176 px.
    #[inline(always)]
    fn my_neg_44(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-176.0))) }
    /// Top and bottom margin: 192 px.
    #[inline(always)]
    fn my_48(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(192.0))) }
    /// Top and bottom margin: -192 px.
    #[inline(always)]
    fn my_neg_48(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-192.0))) }
    /// Top and bottom margin: 208 px.
    #[inline(always)]
    fn my_52(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(208.0))) }
    /// Top and bottom margin: -208 px.
    #[inline(always)]
    fn my_neg_52(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-208.0))) }
    /// Top and bottom margin: 224 px.
    #[inline(always)]
    fn my_56(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(224.0))) }
    /// Top and bottom margin: -224 px.
    #[inline(always)]
    fn my_neg_56(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-224.0))) }
    /// Top and bottom margin: 240 px.
    #[inline(always)]
    fn my_60(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(240.0))) }
    /// Top and bottom margin: -240 px.
    #[inline(always)]
    fn my_neg_60(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-240.0))) }
    /// Top and bottom margin: 256 px.
    #[inline(always)]
    fn my_64(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(256.0))) }
    /// Top and bottom margin: -256 px.
    #[inline(always)]
    fn my_neg_64(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-256.0))) }
    /// Top and bottom margin: 288 px.
    #[inline(always)]
    fn my_72(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(288.0))) }
    /// Top and bottom margin: -288 px.
    #[inline(always)]
    fn my_neg_72(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-288.0))) }
    /// Top and bottom margin: 320 px.
    #[inline(always)]
    fn my_80(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(320.0))) }
    /// Top and bottom margin: -320 px.
    #[inline(always)]
    fn my_neg_80(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-320.0))) }
    /// Top and bottom margin: 384 px.
    #[inline(always)]
    fn my_96(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(384.0))) }
    /// Top and bottom margin: -384 px.
    #[inline(always)]
    fn my_neg_96(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-384.0))) }
    /// Top and bottom margin: 448 px.
    #[inline(always)]
    fn my_112(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(448.0))) }
    /// Top and bottom margin: -448 px.
    #[inline(always)]
    fn my_neg_112(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-448.0))) }
    /// Top and bottom margin: 512 px.
    #[inline(always)]
    fn my_128(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(512.0))) }
    /// Top and bottom margin: -512 px.
    #[inline(always)]
    fn my_neg_128(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Px(-512.0))) }
    /// Top and bottom margin: auto.
    #[inline(always)]
    fn my_auto(self) -> Self { self.item_op(Op::Margin(T | B, MarginValue::Auto)) }
    // @generated end
}

impl<T: Margins> TailwindMargins for T {}

/// Tailwind's names for an item's insets (`top_4`, `inset_0`).
pub trait TailwindInsets: Insets {
    /// Sets the top inset of a positioned element.
    #[inline(always)]
    fn top(self, inset: impl Into<InsetValue>) -> Self { self.inset(Sides::TOP, inset) }
    /// Sets the bottom inset of a positioned element.
    #[inline(always)]
    fn bottom(self, inset: impl Into<InsetValue>) -> Self { self.inset(Sides::BOTTOM, inset) }
    /// Sets the left inset of a positioned element.
    #[inline(always)]
    fn left(self, inset: impl Into<InsetValue>) -> Self { self.inset(Sides::LEFT, inset) }
    /// Sets the right inset of a positioned element.
    #[inline(always)]
    fn right(self, inset: impl Into<InsetValue>) -> Self { self.inset(Sides::RIGHT, inset) }
    /// Center a positioned element on its insets, as `-translate-x-1/2`
    /// and `-translate-y-1/2`.
    #[inline(always)]
    fn translate_center_x(self) -> Self { self.item_op(Op::CenterAnchor(0)) }
    /// Move a positioned item back by half its height to center it on its vertical inset.
    #[inline(always)]
    fn translate_center_y(self) -> Self { self.item_op(Op::CenterAnchor(1)) }
    // @generated begin: from tests/style_table.rs, `STYLE_TABLE_WRITE=1 cargo test --test style_table`
    /// Every inset of a positioned element: 0 px.
    #[inline(always)]
    fn inset_0(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(0.0))) }
    /// Every inset of a positioned element: -0 px.
    #[inline(always)]
    fn inset_neg_0(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-0.0))) }
    /// Every inset of a positioned element: 1 px.
    #[inline(always)]
    fn inset_px(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(1.0))) }
    /// Every inset of a positioned element: -1 px.
    #[inline(always)]
    fn inset_neg_px(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-1.0))) }
    /// Every inset of a positioned element: 2 px.
    #[inline(always)]
    fn inset_0p5(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(2.0))) }
    /// Every inset of a positioned element: -2 px.
    #[inline(always)]
    fn inset_neg_0p5(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-2.0))) }
    /// Every inset of a positioned element: 4 px.
    #[inline(always)]
    fn inset_1(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(4.0))) }
    /// Every inset of a positioned element: -4 px.
    #[inline(always)]
    fn inset_neg_1(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-4.0))) }
    /// Every inset of a positioned element: 6 px.
    #[inline(always)]
    fn inset_1p5(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(6.0))) }
    /// Every inset of a positioned element: -6 px.
    #[inline(always)]
    fn inset_neg_1p5(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-6.0))) }
    /// Every inset of a positioned element: 8 px.
    #[inline(always)]
    fn inset_2(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(8.0))) }
    /// Every inset of a positioned element: -8 px.
    #[inline(always)]
    fn inset_neg_2(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-8.0))) }
    /// Every inset of a positioned element: 10 px.
    #[inline(always)]
    fn inset_2p5(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(10.0))) }
    /// Every inset of a positioned element: -10 px.
    #[inline(always)]
    fn inset_neg_2p5(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-10.0))) }
    /// Every inset of a positioned element: 12 px.
    #[inline(always)]
    fn inset_3(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(12.0))) }
    /// Every inset of a positioned element: -12 px.
    #[inline(always)]
    fn inset_neg_3(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-12.0))) }
    /// Every inset of a positioned element: 14 px.
    #[inline(always)]
    fn inset_3p5(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(14.0))) }
    /// Every inset of a positioned element: -14 px.
    #[inline(always)]
    fn inset_neg_3p5(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-14.0))) }
    /// Every inset of a positioned element: 16 px.
    #[inline(always)]
    fn inset_4(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(16.0))) }
    /// Every inset of a positioned element: -16 px.
    #[inline(always)]
    fn inset_neg_4(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-16.0))) }
    /// Every inset of a positioned element: 20 px.
    #[inline(always)]
    fn inset_5(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(20.0))) }
    /// Every inset of a positioned element: -20 px.
    #[inline(always)]
    fn inset_neg_5(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-20.0))) }
    /// Every inset of a positioned element: 24 px.
    #[inline(always)]
    fn inset_6(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(24.0))) }
    /// Every inset of a positioned element: -24 px.
    #[inline(always)]
    fn inset_neg_6(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-24.0))) }
    /// Every inset of a positioned element: 28 px.
    #[inline(always)]
    fn inset_7(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(28.0))) }
    /// Every inset of a positioned element: -28 px.
    #[inline(always)]
    fn inset_neg_7(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-28.0))) }
    /// Every inset of a positioned element: 32 px.
    #[inline(always)]
    fn inset_8(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(32.0))) }
    /// Every inset of a positioned element: -32 px.
    #[inline(always)]
    fn inset_neg_8(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-32.0))) }
    /// Every inset of a positioned element: 36 px.
    #[inline(always)]
    fn inset_9(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(36.0))) }
    /// Every inset of a positioned element: -36 px.
    #[inline(always)]
    fn inset_neg_9(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-36.0))) }
    /// Every inset of a positioned element: 40 px.
    #[inline(always)]
    fn inset_10(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(40.0))) }
    /// Every inset of a positioned element: -40 px.
    #[inline(always)]
    fn inset_neg_10(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-40.0))) }
    /// Every inset of a positioned element: 44 px.
    #[inline(always)]
    fn inset_11(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(44.0))) }
    /// Every inset of a positioned element: -44 px.
    #[inline(always)]
    fn inset_neg_11(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-44.0))) }
    /// Every inset of a positioned element: 48 px.
    #[inline(always)]
    fn inset_12(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(48.0))) }
    /// Every inset of a positioned element: -48 px.
    #[inline(always)]
    fn inset_neg_12(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-48.0))) }
    /// Every inset of a positioned element: 56 px.
    #[inline(always)]
    fn inset_14(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(56.0))) }
    /// Every inset of a positioned element: -56 px.
    #[inline(always)]
    fn inset_neg_14(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-56.0))) }
    /// Every inset of a positioned element: 64 px.
    #[inline(always)]
    fn inset_16(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(64.0))) }
    /// Every inset of a positioned element: -64 px.
    #[inline(always)]
    fn inset_neg_16(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-64.0))) }
    /// Every inset of a positioned element: 80 px.
    #[inline(always)]
    fn inset_20(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(80.0))) }
    /// Every inset of a positioned element: -80 px.
    #[inline(always)]
    fn inset_neg_20(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-80.0))) }
    /// Every inset of a positioned element: 96 px.
    #[inline(always)]
    fn inset_24(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(96.0))) }
    /// Every inset of a positioned element: -96 px.
    #[inline(always)]
    fn inset_neg_24(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-96.0))) }
    /// Every inset of a positioned element: 112 px.
    #[inline(always)]
    fn inset_28(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(112.0))) }
    /// Every inset of a positioned element: -112 px.
    #[inline(always)]
    fn inset_neg_28(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-112.0))) }
    /// Every inset of a positioned element: 128 px.
    #[inline(always)]
    fn inset_32(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(128.0))) }
    /// Every inset of a positioned element: -128 px.
    #[inline(always)]
    fn inset_neg_32(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-128.0))) }
    /// Every inset of a positioned element: 144 px.
    #[inline(always)]
    fn inset_36(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(144.0))) }
    /// Every inset of a positioned element: -144 px.
    #[inline(always)]
    fn inset_neg_36(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-144.0))) }
    /// Every inset of a positioned element: 160 px.
    #[inline(always)]
    fn inset_40(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(160.0))) }
    /// Every inset of a positioned element: -160 px.
    #[inline(always)]
    fn inset_neg_40(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-160.0))) }
    /// Every inset of a positioned element: 176 px.
    #[inline(always)]
    fn inset_44(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(176.0))) }
    /// Every inset of a positioned element: -176 px.
    #[inline(always)]
    fn inset_neg_44(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-176.0))) }
    /// Every inset of a positioned element: 192 px.
    #[inline(always)]
    fn inset_48(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(192.0))) }
    /// Every inset of a positioned element: -192 px.
    #[inline(always)]
    fn inset_neg_48(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-192.0))) }
    /// Every inset of a positioned element: 208 px.
    #[inline(always)]
    fn inset_52(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(208.0))) }
    /// Every inset of a positioned element: -208 px.
    #[inline(always)]
    fn inset_neg_52(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-208.0))) }
    /// Every inset of a positioned element: 224 px.
    #[inline(always)]
    fn inset_56(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(224.0))) }
    /// Every inset of a positioned element: -224 px.
    #[inline(always)]
    fn inset_neg_56(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-224.0))) }
    /// Every inset of a positioned element: 240 px.
    #[inline(always)]
    fn inset_60(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(240.0))) }
    /// Every inset of a positioned element: -240 px.
    #[inline(always)]
    fn inset_neg_60(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-240.0))) }
    /// Every inset of a positioned element: 256 px.
    #[inline(always)]
    fn inset_64(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(256.0))) }
    /// Every inset of a positioned element: -256 px.
    #[inline(always)]
    fn inset_neg_64(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-256.0))) }
    /// Every inset of a positioned element: 288 px.
    #[inline(always)]
    fn inset_72(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(288.0))) }
    /// Every inset of a positioned element: -288 px.
    #[inline(always)]
    fn inset_neg_72(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-288.0))) }
    /// Every inset of a positioned element: 320 px.
    #[inline(always)]
    fn inset_80(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(320.0))) }
    /// Every inset of a positioned element: -320 px.
    #[inline(always)]
    fn inset_neg_80(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-320.0))) }
    /// Every inset of a positioned element: 384 px.
    #[inline(always)]
    fn inset_96(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(384.0))) }
    /// Every inset of a positioned element: -384 px.
    #[inline(always)]
    fn inset_neg_96(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-384.0))) }
    /// Every inset of a positioned element: 448 px.
    #[inline(always)]
    fn inset_112(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(448.0))) }
    /// Every inset of a positioned element: -448 px.
    #[inline(always)]
    fn inset_neg_112(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-448.0))) }
    /// Every inset of a positioned element: 512 px.
    #[inline(always)]
    fn inset_128(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(512.0))) }
    /// Every inset of a positioned element: -512 px.
    #[inline(always)]
    fn inset_neg_128(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Px(-512.0))) }
    /// Every inset of a positioned element: 1/2 of the parent's.
    #[inline(always)]
    fn inset_1_2(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(1.0 / 2.0))) }
    /// Every inset of a positioned element: -1/2 of the parent's.
    #[inline(always)]
    fn inset_neg_1_2(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(-1.0 / 2.0))) }
    /// Every inset of a positioned element: 1/3 of the parent's.
    #[inline(always)]
    fn inset_1_3(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(1.0 / 3.0))) }
    /// Every inset of a positioned element: -1/3 of the parent's.
    #[inline(always)]
    fn inset_neg_1_3(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(-1.0 / 3.0))) }
    /// Every inset of a positioned element: 2/3 of the parent's.
    #[inline(always)]
    fn inset_2_3(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(2.0 / 3.0))) }
    /// Every inset of a positioned element: -2/3 of the parent's.
    #[inline(always)]
    fn inset_neg_2_3(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(-2.0 / 3.0))) }
    /// Every inset of a positioned element: 1/4 of the parent's.
    #[inline(always)]
    fn inset_1_4(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(1.0 / 4.0))) }
    /// Every inset of a positioned element: -1/4 of the parent's.
    #[inline(always)]
    fn inset_neg_1_4(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(-1.0 / 4.0))) }
    /// Every inset of a positioned element: 2/4 of the parent's.
    #[inline(always)]
    fn inset_2_4(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(2.0 / 4.0))) }
    /// Every inset of a positioned element: -2/4 of the parent's.
    #[inline(always)]
    fn inset_neg_2_4(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(-2.0 / 4.0))) }
    /// Every inset of a positioned element: 3/4 of the parent's.
    #[inline(always)]
    fn inset_3_4(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(3.0 / 4.0))) }
    /// Every inset of a positioned element: -3/4 of the parent's.
    #[inline(always)]
    fn inset_neg_3_4(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(-3.0 / 4.0))) }
    /// Every inset of a positioned element: 1/5 of the parent's.
    #[inline(always)]
    fn inset_1_5(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(1.0 / 5.0))) }
    /// Every inset of a positioned element: -1/5 of the parent's.
    #[inline(always)]
    fn inset_neg_1_5(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(-1.0 / 5.0))) }
    /// Every inset of a positioned element: 2/5 of the parent's.
    #[inline(always)]
    fn inset_2_5(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(2.0 / 5.0))) }
    /// Every inset of a positioned element: -2/5 of the parent's.
    #[inline(always)]
    fn inset_neg_2_5(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(-2.0 / 5.0))) }
    /// Every inset of a positioned element: 3/5 of the parent's.
    #[inline(always)]
    fn inset_3_5(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(3.0 / 5.0))) }
    /// Every inset of a positioned element: -3/5 of the parent's.
    #[inline(always)]
    fn inset_neg_3_5(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(-3.0 / 5.0))) }
    /// Every inset of a positioned element: 4/5 of the parent's.
    #[inline(always)]
    fn inset_4_5(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(4.0 / 5.0))) }
    /// Every inset of a positioned element: -4/5 of the parent's.
    #[inline(always)]
    fn inset_neg_4_5(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(-4.0 / 5.0))) }
    /// Every inset of a positioned element: 1/6 of the parent's.
    #[inline(always)]
    fn inset_1_6(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(1.0 / 6.0))) }
    /// Every inset of a positioned element: -1/6 of the parent's.
    #[inline(always)]
    fn inset_neg_1_6(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(-1.0 / 6.0))) }
    /// Every inset of a positioned element: 5/6 of the parent's.
    #[inline(always)]
    fn inset_5_6(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(5.0 / 6.0))) }
    /// Every inset of a positioned element: -5/6 of the parent's.
    #[inline(always)]
    fn inset_neg_5_6(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(-5.0 / 6.0))) }
    /// Every inset of a positioned element: 1/12 of the parent's.
    #[inline(always)]
    fn inset_1_12(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(1.0 / 12.0))) }
    /// Every inset of a positioned element: -1/12 of the parent's.
    #[inline(always)]
    fn inset_neg_1_12(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(-1.0 / 12.0))) }
    /// Every inset of a positioned element: the parent's.
    #[inline(always)]
    fn inset_full(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(1.0))) }
    /// Every inset of a positioned element: -the parent's.
    #[inline(always)]
    fn inset_neg_full(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Frac(-1.0))) }
    /// Every inset of a positioned element: auto.
    #[inline(always)]
    fn inset_auto(self) -> Self { self.item_op(Op::Inset(ALL, InsetValue::Auto)) }
    /// Top inset of a positioned element: 0 px.
    #[inline(always)]
    fn top_0(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(0.0))) }
    /// Top inset of a positioned element: -0 px.
    #[inline(always)]
    fn top_neg_0(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-0.0))) }
    /// Top inset of a positioned element: 1 px.
    #[inline(always)]
    fn top_px(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(1.0))) }
    /// Top inset of a positioned element: -1 px.
    #[inline(always)]
    fn top_neg_px(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-1.0))) }
    /// Top inset of a positioned element: 2 px.
    #[inline(always)]
    fn top_0p5(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(2.0))) }
    /// Top inset of a positioned element: -2 px.
    #[inline(always)]
    fn top_neg_0p5(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-2.0))) }
    /// Top inset of a positioned element: 4 px.
    #[inline(always)]
    fn top_1(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(4.0))) }
    /// Top inset of a positioned element: -4 px.
    #[inline(always)]
    fn top_neg_1(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-4.0))) }
    /// Top inset of a positioned element: 6 px.
    #[inline(always)]
    fn top_1p5(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(6.0))) }
    /// Top inset of a positioned element: -6 px.
    #[inline(always)]
    fn top_neg_1p5(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-6.0))) }
    /// Top inset of a positioned element: 8 px.
    #[inline(always)]
    fn top_2(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(8.0))) }
    /// Top inset of a positioned element: -8 px.
    #[inline(always)]
    fn top_neg_2(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-8.0))) }
    /// Top inset of a positioned element: 10 px.
    #[inline(always)]
    fn top_2p5(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(10.0))) }
    /// Top inset of a positioned element: -10 px.
    #[inline(always)]
    fn top_neg_2p5(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-10.0))) }
    /// Top inset of a positioned element: 12 px.
    #[inline(always)]
    fn top_3(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(12.0))) }
    /// Top inset of a positioned element: -12 px.
    #[inline(always)]
    fn top_neg_3(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-12.0))) }
    /// Top inset of a positioned element: 14 px.
    #[inline(always)]
    fn top_3p5(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(14.0))) }
    /// Top inset of a positioned element: -14 px.
    #[inline(always)]
    fn top_neg_3p5(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-14.0))) }
    /// Top inset of a positioned element: 16 px.
    #[inline(always)]
    fn top_4(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(16.0))) }
    /// Top inset of a positioned element: -16 px.
    #[inline(always)]
    fn top_neg_4(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-16.0))) }
    /// Top inset of a positioned element: 20 px.
    #[inline(always)]
    fn top_5(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(20.0))) }
    /// Top inset of a positioned element: -20 px.
    #[inline(always)]
    fn top_neg_5(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-20.0))) }
    /// Top inset of a positioned element: 24 px.
    #[inline(always)]
    fn top_6(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(24.0))) }
    /// Top inset of a positioned element: -24 px.
    #[inline(always)]
    fn top_neg_6(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-24.0))) }
    /// Top inset of a positioned element: 28 px.
    #[inline(always)]
    fn top_7(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(28.0))) }
    /// Top inset of a positioned element: -28 px.
    #[inline(always)]
    fn top_neg_7(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-28.0))) }
    /// Top inset of a positioned element: 32 px.
    #[inline(always)]
    fn top_8(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(32.0))) }
    /// Top inset of a positioned element: -32 px.
    #[inline(always)]
    fn top_neg_8(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-32.0))) }
    /// Top inset of a positioned element: 36 px.
    #[inline(always)]
    fn top_9(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(36.0))) }
    /// Top inset of a positioned element: -36 px.
    #[inline(always)]
    fn top_neg_9(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-36.0))) }
    /// Top inset of a positioned element: 40 px.
    #[inline(always)]
    fn top_10(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(40.0))) }
    /// Top inset of a positioned element: -40 px.
    #[inline(always)]
    fn top_neg_10(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-40.0))) }
    /// Top inset of a positioned element: 44 px.
    #[inline(always)]
    fn top_11(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(44.0))) }
    /// Top inset of a positioned element: -44 px.
    #[inline(always)]
    fn top_neg_11(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-44.0))) }
    /// Top inset of a positioned element: 48 px.
    #[inline(always)]
    fn top_12(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(48.0))) }
    /// Top inset of a positioned element: -48 px.
    #[inline(always)]
    fn top_neg_12(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-48.0))) }
    /// Top inset of a positioned element: 56 px.
    #[inline(always)]
    fn top_14(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(56.0))) }
    /// Top inset of a positioned element: -56 px.
    #[inline(always)]
    fn top_neg_14(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-56.0))) }
    /// Top inset of a positioned element: 64 px.
    #[inline(always)]
    fn top_16(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(64.0))) }
    /// Top inset of a positioned element: -64 px.
    #[inline(always)]
    fn top_neg_16(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-64.0))) }
    /// Top inset of a positioned element: 80 px.
    #[inline(always)]
    fn top_20(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(80.0))) }
    /// Top inset of a positioned element: -80 px.
    #[inline(always)]
    fn top_neg_20(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-80.0))) }
    /// Top inset of a positioned element: 96 px.
    #[inline(always)]
    fn top_24(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(96.0))) }
    /// Top inset of a positioned element: -96 px.
    #[inline(always)]
    fn top_neg_24(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-96.0))) }
    /// Top inset of a positioned element: 112 px.
    #[inline(always)]
    fn top_28(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(112.0))) }
    /// Top inset of a positioned element: -112 px.
    #[inline(always)]
    fn top_neg_28(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-112.0))) }
    /// Top inset of a positioned element: 128 px.
    #[inline(always)]
    fn top_32(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(128.0))) }
    /// Top inset of a positioned element: -128 px.
    #[inline(always)]
    fn top_neg_32(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-128.0))) }
    /// Top inset of a positioned element: 144 px.
    #[inline(always)]
    fn top_36(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(144.0))) }
    /// Top inset of a positioned element: -144 px.
    #[inline(always)]
    fn top_neg_36(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-144.0))) }
    /// Top inset of a positioned element: 160 px.
    #[inline(always)]
    fn top_40(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(160.0))) }
    /// Top inset of a positioned element: -160 px.
    #[inline(always)]
    fn top_neg_40(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-160.0))) }
    /// Top inset of a positioned element: 176 px.
    #[inline(always)]
    fn top_44(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(176.0))) }
    /// Top inset of a positioned element: -176 px.
    #[inline(always)]
    fn top_neg_44(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-176.0))) }
    /// Top inset of a positioned element: 192 px.
    #[inline(always)]
    fn top_48(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(192.0))) }
    /// Top inset of a positioned element: -192 px.
    #[inline(always)]
    fn top_neg_48(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-192.0))) }
    /// Top inset of a positioned element: 208 px.
    #[inline(always)]
    fn top_52(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(208.0))) }
    /// Top inset of a positioned element: -208 px.
    #[inline(always)]
    fn top_neg_52(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-208.0))) }
    /// Top inset of a positioned element: 224 px.
    #[inline(always)]
    fn top_56(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(224.0))) }
    /// Top inset of a positioned element: -224 px.
    #[inline(always)]
    fn top_neg_56(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-224.0))) }
    /// Top inset of a positioned element: 240 px.
    #[inline(always)]
    fn top_60(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(240.0))) }
    /// Top inset of a positioned element: -240 px.
    #[inline(always)]
    fn top_neg_60(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-240.0))) }
    /// Top inset of a positioned element: 256 px.
    #[inline(always)]
    fn top_64(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(256.0))) }
    /// Top inset of a positioned element: -256 px.
    #[inline(always)]
    fn top_neg_64(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-256.0))) }
    /// Top inset of a positioned element: 288 px.
    #[inline(always)]
    fn top_72(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(288.0))) }
    /// Top inset of a positioned element: -288 px.
    #[inline(always)]
    fn top_neg_72(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-288.0))) }
    /// Top inset of a positioned element: 320 px.
    #[inline(always)]
    fn top_80(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(320.0))) }
    /// Top inset of a positioned element: -320 px.
    #[inline(always)]
    fn top_neg_80(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-320.0))) }
    /// Top inset of a positioned element: 384 px.
    #[inline(always)]
    fn top_96(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(384.0))) }
    /// Top inset of a positioned element: -384 px.
    #[inline(always)]
    fn top_neg_96(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-384.0))) }
    /// Top inset of a positioned element: 448 px.
    #[inline(always)]
    fn top_112(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(448.0))) }
    /// Top inset of a positioned element: -448 px.
    #[inline(always)]
    fn top_neg_112(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-448.0))) }
    /// Top inset of a positioned element: 512 px.
    #[inline(always)]
    fn top_128(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(512.0))) }
    /// Top inset of a positioned element: -512 px.
    #[inline(always)]
    fn top_neg_128(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Px(-512.0))) }
    /// Top inset of a positioned element: 1/2 of the parent's.
    #[inline(always)]
    fn top_1_2(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(1.0 / 2.0))) }
    /// Top inset of a positioned element: -1/2 of the parent's.
    #[inline(always)]
    fn top_neg_1_2(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(-1.0 / 2.0))) }
    /// Top inset of a positioned element: 1/3 of the parent's.
    #[inline(always)]
    fn top_1_3(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(1.0 / 3.0))) }
    /// Top inset of a positioned element: -1/3 of the parent's.
    #[inline(always)]
    fn top_neg_1_3(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(-1.0 / 3.0))) }
    /// Top inset of a positioned element: 2/3 of the parent's.
    #[inline(always)]
    fn top_2_3(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(2.0 / 3.0))) }
    /// Top inset of a positioned element: -2/3 of the parent's.
    #[inline(always)]
    fn top_neg_2_3(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(-2.0 / 3.0))) }
    /// Top inset of a positioned element: 1/4 of the parent's.
    #[inline(always)]
    fn top_1_4(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(1.0 / 4.0))) }
    /// Top inset of a positioned element: -1/4 of the parent's.
    #[inline(always)]
    fn top_neg_1_4(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(-1.0 / 4.0))) }
    /// Top inset of a positioned element: 2/4 of the parent's.
    #[inline(always)]
    fn top_2_4(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(2.0 / 4.0))) }
    /// Top inset of a positioned element: -2/4 of the parent's.
    #[inline(always)]
    fn top_neg_2_4(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(-2.0 / 4.0))) }
    /// Top inset of a positioned element: 3/4 of the parent's.
    #[inline(always)]
    fn top_3_4(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(3.0 / 4.0))) }
    /// Top inset of a positioned element: -3/4 of the parent's.
    #[inline(always)]
    fn top_neg_3_4(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(-3.0 / 4.0))) }
    /// Top inset of a positioned element: 1/5 of the parent's.
    #[inline(always)]
    fn top_1_5(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(1.0 / 5.0))) }
    /// Top inset of a positioned element: -1/5 of the parent's.
    #[inline(always)]
    fn top_neg_1_5(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(-1.0 / 5.0))) }
    /// Top inset of a positioned element: 2/5 of the parent's.
    #[inline(always)]
    fn top_2_5(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(2.0 / 5.0))) }
    /// Top inset of a positioned element: -2/5 of the parent's.
    #[inline(always)]
    fn top_neg_2_5(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(-2.0 / 5.0))) }
    /// Top inset of a positioned element: 3/5 of the parent's.
    #[inline(always)]
    fn top_3_5(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(3.0 / 5.0))) }
    /// Top inset of a positioned element: -3/5 of the parent's.
    #[inline(always)]
    fn top_neg_3_5(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(-3.0 / 5.0))) }
    /// Top inset of a positioned element: 4/5 of the parent's.
    #[inline(always)]
    fn top_4_5(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(4.0 / 5.0))) }
    /// Top inset of a positioned element: -4/5 of the parent's.
    #[inline(always)]
    fn top_neg_4_5(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(-4.0 / 5.0))) }
    /// Top inset of a positioned element: 1/6 of the parent's.
    #[inline(always)]
    fn top_1_6(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(1.0 / 6.0))) }
    /// Top inset of a positioned element: -1/6 of the parent's.
    #[inline(always)]
    fn top_neg_1_6(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(-1.0 / 6.0))) }
    /// Top inset of a positioned element: 5/6 of the parent's.
    #[inline(always)]
    fn top_5_6(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(5.0 / 6.0))) }
    /// Top inset of a positioned element: -5/6 of the parent's.
    #[inline(always)]
    fn top_neg_5_6(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(-5.0 / 6.0))) }
    /// Top inset of a positioned element: 1/12 of the parent's.
    #[inline(always)]
    fn top_1_12(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(1.0 / 12.0))) }
    /// Top inset of a positioned element: -1/12 of the parent's.
    #[inline(always)]
    fn top_neg_1_12(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(-1.0 / 12.0))) }
    /// Top inset of a positioned element: the parent's.
    #[inline(always)]
    fn top_full(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(1.0))) }
    /// Top inset of a positioned element: -the parent's.
    #[inline(always)]
    fn top_neg_full(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Frac(-1.0))) }
    /// Top inset of a positioned element: auto.
    #[inline(always)]
    fn top_auto(self) -> Self { self.item_op(Op::Inset(T, InsetValue::Auto)) }
    /// Right inset of a positioned element: 0 px.
    #[inline(always)]
    fn right_0(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(0.0))) }
    /// Right inset of a positioned element: -0 px.
    #[inline(always)]
    fn right_neg_0(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-0.0))) }
    /// Right inset of a positioned element: 1 px.
    #[inline(always)]
    fn right_px(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(1.0))) }
    /// Right inset of a positioned element: -1 px.
    #[inline(always)]
    fn right_neg_px(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-1.0))) }
    /// Right inset of a positioned element: 2 px.
    #[inline(always)]
    fn right_0p5(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(2.0))) }
    /// Right inset of a positioned element: -2 px.
    #[inline(always)]
    fn right_neg_0p5(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-2.0))) }
    /// Right inset of a positioned element: 4 px.
    #[inline(always)]
    fn right_1(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(4.0))) }
    /// Right inset of a positioned element: -4 px.
    #[inline(always)]
    fn right_neg_1(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-4.0))) }
    /// Right inset of a positioned element: 6 px.
    #[inline(always)]
    fn right_1p5(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(6.0))) }
    /// Right inset of a positioned element: -6 px.
    #[inline(always)]
    fn right_neg_1p5(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-6.0))) }
    /// Right inset of a positioned element: 8 px.
    #[inline(always)]
    fn right_2(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(8.0))) }
    /// Right inset of a positioned element: -8 px.
    #[inline(always)]
    fn right_neg_2(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-8.0))) }
    /// Right inset of a positioned element: 10 px.
    #[inline(always)]
    fn right_2p5(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(10.0))) }
    /// Right inset of a positioned element: -10 px.
    #[inline(always)]
    fn right_neg_2p5(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-10.0))) }
    /// Right inset of a positioned element: 12 px.
    #[inline(always)]
    fn right_3(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(12.0))) }
    /// Right inset of a positioned element: -12 px.
    #[inline(always)]
    fn right_neg_3(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-12.0))) }
    /// Right inset of a positioned element: 14 px.
    #[inline(always)]
    fn right_3p5(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(14.0))) }
    /// Right inset of a positioned element: -14 px.
    #[inline(always)]
    fn right_neg_3p5(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-14.0))) }
    /// Right inset of a positioned element: 16 px.
    #[inline(always)]
    fn right_4(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(16.0))) }
    /// Right inset of a positioned element: -16 px.
    #[inline(always)]
    fn right_neg_4(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-16.0))) }
    /// Right inset of a positioned element: 20 px.
    #[inline(always)]
    fn right_5(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(20.0))) }
    /// Right inset of a positioned element: -20 px.
    #[inline(always)]
    fn right_neg_5(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-20.0))) }
    /// Right inset of a positioned element: 24 px.
    #[inline(always)]
    fn right_6(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(24.0))) }
    /// Right inset of a positioned element: -24 px.
    #[inline(always)]
    fn right_neg_6(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-24.0))) }
    /// Right inset of a positioned element: 28 px.
    #[inline(always)]
    fn right_7(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(28.0))) }
    /// Right inset of a positioned element: -28 px.
    #[inline(always)]
    fn right_neg_7(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-28.0))) }
    /// Right inset of a positioned element: 32 px.
    #[inline(always)]
    fn right_8(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(32.0))) }
    /// Right inset of a positioned element: -32 px.
    #[inline(always)]
    fn right_neg_8(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-32.0))) }
    /// Right inset of a positioned element: 36 px.
    #[inline(always)]
    fn right_9(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(36.0))) }
    /// Right inset of a positioned element: -36 px.
    #[inline(always)]
    fn right_neg_9(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-36.0))) }
    /// Right inset of a positioned element: 40 px.
    #[inline(always)]
    fn right_10(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(40.0))) }
    /// Right inset of a positioned element: -40 px.
    #[inline(always)]
    fn right_neg_10(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-40.0))) }
    /// Right inset of a positioned element: 44 px.
    #[inline(always)]
    fn right_11(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(44.0))) }
    /// Right inset of a positioned element: -44 px.
    #[inline(always)]
    fn right_neg_11(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-44.0))) }
    /// Right inset of a positioned element: 48 px.
    #[inline(always)]
    fn right_12(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(48.0))) }
    /// Right inset of a positioned element: -48 px.
    #[inline(always)]
    fn right_neg_12(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-48.0))) }
    /// Right inset of a positioned element: 56 px.
    #[inline(always)]
    fn right_14(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(56.0))) }
    /// Right inset of a positioned element: -56 px.
    #[inline(always)]
    fn right_neg_14(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-56.0))) }
    /// Right inset of a positioned element: 64 px.
    #[inline(always)]
    fn right_16(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(64.0))) }
    /// Right inset of a positioned element: -64 px.
    #[inline(always)]
    fn right_neg_16(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-64.0))) }
    /// Right inset of a positioned element: 80 px.
    #[inline(always)]
    fn right_20(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(80.0))) }
    /// Right inset of a positioned element: -80 px.
    #[inline(always)]
    fn right_neg_20(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-80.0))) }
    /// Right inset of a positioned element: 96 px.
    #[inline(always)]
    fn right_24(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(96.0))) }
    /// Right inset of a positioned element: -96 px.
    #[inline(always)]
    fn right_neg_24(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-96.0))) }
    /// Right inset of a positioned element: 112 px.
    #[inline(always)]
    fn right_28(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(112.0))) }
    /// Right inset of a positioned element: -112 px.
    #[inline(always)]
    fn right_neg_28(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-112.0))) }
    /// Right inset of a positioned element: 128 px.
    #[inline(always)]
    fn right_32(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(128.0))) }
    /// Right inset of a positioned element: -128 px.
    #[inline(always)]
    fn right_neg_32(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-128.0))) }
    /// Right inset of a positioned element: 144 px.
    #[inline(always)]
    fn right_36(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(144.0))) }
    /// Right inset of a positioned element: -144 px.
    #[inline(always)]
    fn right_neg_36(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-144.0))) }
    /// Right inset of a positioned element: 160 px.
    #[inline(always)]
    fn right_40(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(160.0))) }
    /// Right inset of a positioned element: -160 px.
    #[inline(always)]
    fn right_neg_40(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-160.0))) }
    /// Right inset of a positioned element: 176 px.
    #[inline(always)]
    fn right_44(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(176.0))) }
    /// Right inset of a positioned element: -176 px.
    #[inline(always)]
    fn right_neg_44(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-176.0))) }
    /// Right inset of a positioned element: 192 px.
    #[inline(always)]
    fn right_48(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(192.0))) }
    /// Right inset of a positioned element: -192 px.
    #[inline(always)]
    fn right_neg_48(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-192.0))) }
    /// Right inset of a positioned element: 208 px.
    #[inline(always)]
    fn right_52(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(208.0))) }
    /// Right inset of a positioned element: -208 px.
    #[inline(always)]
    fn right_neg_52(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-208.0))) }
    /// Right inset of a positioned element: 224 px.
    #[inline(always)]
    fn right_56(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(224.0))) }
    /// Right inset of a positioned element: -224 px.
    #[inline(always)]
    fn right_neg_56(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-224.0))) }
    /// Right inset of a positioned element: 240 px.
    #[inline(always)]
    fn right_60(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(240.0))) }
    /// Right inset of a positioned element: -240 px.
    #[inline(always)]
    fn right_neg_60(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-240.0))) }
    /// Right inset of a positioned element: 256 px.
    #[inline(always)]
    fn right_64(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(256.0))) }
    /// Right inset of a positioned element: -256 px.
    #[inline(always)]
    fn right_neg_64(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-256.0))) }
    /// Right inset of a positioned element: 288 px.
    #[inline(always)]
    fn right_72(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(288.0))) }
    /// Right inset of a positioned element: -288 px.
    #[inline(always)]
    fn right_neg_72(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-288.0))) }
    /// Right inset of a positioned element: 320 px.
    #[inline(always)]
    fn right_80(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(320.0))) }
    /// Right inset of a positioned element: -320 px.
    #[inline(always)]
    fn right_neg_80(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-320.0))) }
    /// Right inset of a positioned element: 384 px.
    #[inline(always)]
    fn right_96(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(384.0))) }
    /// Right inset of a positioned element: -384 px.
    #[inline(always)]
    fn right_neg_96(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-384.0))) }
    /// Right inset of a positioned element: 448 px.
    #[inline(always)]
    fn right_112(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(448.0))) }
    /// Right inset of a positioned element: -448 px.
    #[inline(always)]
    fn right_neg_112(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-448.0))) }
    /// Right inset of a positioned element: 512 px.
    #[inline(always)]
    fn right_128(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(512.0))) }
    /// Right inset of a positioned element: -512 px.
    #[inline(always)]
    fn right_neg_128(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Px(-512.0))) }
    /// Right inset of a positioned element: 1/2 of the parent's.
    #[inline(always)]
    fn right_1_2(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(1.0 / 2.0))) }
    /// Right inset of a positioned element: -1/2 of the parent's.
    #[inline(always)]
    fn right_neg_1_2(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(-1.0 / 2.0))) }
    /// Right inset of a positioned element: 1/3 of the parent's.
    #[inline(always)]
    fn right_1_3(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(1.0 / 3.0))) }
    /// Right inset of a positioned element: -1/3 of the parent's.
    #[inline(always)]
    fn right_neg_1_3(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(-1.0 / 3.0))) }
    /// Right inset of a positioned element: 2/3 of the parent's.
    #[inline(always)]
    fn right_2_3(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(2.0 / 3.0))) }
    /// Right inset of a positioned element: -2/3 of the parent's.
    #[inline(always)]
    fn right_neg_2_3(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(-2.0 / 3.0))) }
    /// Right inset of a positioned element: 1/4 of the parent's.
    #[inline(always)]
    fn right_1_4(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(1.0 / 4.0))) }
    /// Right inset of a positioned element: -1/4 of the parent's.
    #[inline(always)]
    fn right_neg_1_4(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(-1.0 / 4.0))) }
    /// Right inset of a positioned element: 2/4 of the parent's.
    #[inline(always)]
    fn right_2_4(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(2.0 / 4.0))) }
    /// Right inset of a positioned element: -2/4 of the parent's.
    #[inline(always)]
    fn right_neg_2_4(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(-2.0 / 4.0))) }
    /// Right inset of a positioned element: 3/4 of the parent's.
    #[inline(always)]
    fn right_3_4(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(3.0 / 4.0))) }
    /// Right inset of a positioned element: -3/4 of the parent's.
    #[inline(always)]
    fn right_neg_3_4(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(-3.0 / 4.0))) }
    /// Right inset of a positioned element: 1/5 of the parent's.
    #[inline(always)]
    fn right_1_5(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(1.0 / 5.0))) }
    /// Right inset of a positioned element: -1/5 of the parent's.
    #[inline(always)]
    fn right_neg_1_5(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(-1.0 / 5.0))) }
    /// Right inset of a positioned element: 2/5 of the parent's.
    #[inline(always)]
    fn right_2_5(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(2.0 / 5.0))) }
    /// Right inset of a positioned element: -2/5 of the parent's.
    #[inline(always)]
    fn right_neg_2_5(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(-2.0 / 5.0))) }
    /// Right inset of a positioned element: 3/5 of the parent's.
    #[inline(always)]
    fn right_3_5(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(3.0 / 5.0))) }
    /// Right inset of a positioned element: -3/5 of the parent's.
    #[inline(always)]
    fn right_neg_3_5(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(-3.0 / 5.0))) }
    /// Right inset of a positioned element: 4/5 of the parent's.
    #[inline(always)]
    fn right_4_5(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(4.0 / 5.0))) }
    /// Right inset of a positioned element: -4/5 of the parent's.
    #[inline(always)]
    fn right_neg_4_5(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(-4.0 / 5.0))) }
    /// Right inset of a positioned element: 1/6 of the parent's.
    #[inline(always)]
    fn right_1_6(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(1.0 / 6.0))) }
    /// Right inset of a positioned element: -1/6 of the parent's.
    #[inline(always)]
    fn right_neg_1_6(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(-1.0 / 6.0))) }
    /// Right inset of a positioned element: 5/6 of the parent's.
    #[inline(always)]
    fn right_5_6(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(5.0 / 6.0))) }
    /// Right inset of a positioned element: -5/6 of the parent's.
    #[inline(always)]
    fn right_neg_5_6(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(-5.0 / 6.0))) }
    /// Right inset of a positioned element: 1/12 of the parent's.
    #[inline(always)]
    fn right_1_12(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(1.0 / 12.0))) }
    /// Right inset of a positioned element: -1/12 of the parent's.
    #[inline(always)]
    fn right_neg_1_12(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(-1.0 / 12.0))) }
    /// Right inset of a positioned element: the parent's.
    #[inline(always)]
    fn right_full(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(1.0))) }
    /// Right inset of a positioned element: -the parent's.
    #[inline(always)]
    fn right_neg_full(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Frac(-1.0))) }
    /// Right inset of a positioned element: auto.
    #[inline(always)]
    fn right_auto(self) -> Self { self.item_op(Op::Inset(R, InsetValue::Auto)) }
    /// Bottom inset of a positioned element: 0 px.
    #[inline(always)]
    fn bottom_0(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(0.0))) }
    /// Bottom inset of a positioned element: -0 px.
    #[inline(always)]
    fn bottom_neg_0(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-0.0))) }
    /// Bottom inset of a positioned element: 1 px.
    #[inline(always)]
    fn bottom_px(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(1.0))) }
    /// Bottom inset of a positioned element: -1 px.
    #[inline(always)]
    fn bottom_neg_px(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-1.0))) }
    /// Bottom inset of a positioned element: 2 px.
    #[inline(always)]
    fn bottom_0p5(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(2.0))) }
    /// Bottom inset of a positioned element: -2 px.
    #[inline(always)]
    fn bottom_neg_0p5(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-2.0))) }
    /// Bottom inset of a positioned element: 4 px.
    #[inline(always)]
    fn bottom_1(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(4.0))) }
    /// Bottom inset of a positioned element: -4 px.
    #[inline(always)]
    fn bottom_neg_1(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-4.0))) }
    /// Bottom inset of a positioned element: 6 px.
    #[inline(always)]
    fn bottom_1p5(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(6.0))) }
    /// Bottom inset of a positioned element: -6 px.
    #[inline(always)]
    fn bottom_neg_1p5(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-6.0))) }
    /// Bottom inset of a positioned element: 8 px.
    #[inline(always)]
    fn bottom_2(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(8.0))) }
    /// Bottom inset of a positioned element: -8 px.
    #[inline(always)]
    fn bottom_neg_2(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-8.0))) }
    /// Bottom inset of a positioned element: 10 px.
    #[inline(always)]
    fn bottom_2p5(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(10.0))) }
    /// Bottom inset of a positioned element: -10 px.
    #[inline(always)]
    fn bottom_neg_2p5(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-10.0))) }
    /// Bottom inset of a positioned element: 12 px.
    #[inline(always)]
    fn bottom_3(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(12.0))) }
    /// Bottom inset of a positioned element: -12 px.
    #[inline(always)]
    fn bottom_neg_3(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-12.0))) }
    /// Bottom inset of a positioned element: 14 px.
    #[inline(always)]
    fn bottom_3p5(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(14.0))) }
    /// Bottom inset of a positioned element: -14 px.
    #[inline(always)]
    fn bottom_neg_3p5(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-14.0))) }
    /// Bottom inset of a positioned element: 16 px.
    #[inline(always)]
    fn bottom_4(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(16.0))) }
    /// Bottom inset of a positioned element: -16 px.
    #[inline(always)]
    fn bottom_neg_4(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-16.0))) }
    /// Bottom inset of a positioned element: 20 px.
    #[inline(always)]
    fn bottom_5(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(20.0))) }
    /// Bottom inset of a positioned element: -20 px.
    #[inline(always)]
    fn bottom_neg_5(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-20.0))) }
    /// Bottom inset of a positioned element: 24 px.
    #[inline(always)]
    fn bottom_6(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(24.0))) }
    /// Bottom inset of a positioned element: -24 px.
    #[inline(always)]
    fn bottom_neg_6(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-24.0))) }
    /// Bottom inset of a positioned element: 28 px.
    #[inline(always)]
    fn bottom_7(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(28.0))) }
    /// Bottom inset of a positioned element: -28 px.
    #[inline(always)]
    fn bottom_neg_7(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-28.0))) }
    /// Bottom inset of a positioned element: 32 px.
    #[inline(always)]
    fn bottom_8(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(32.0))) }
    /// Bottom inset of a positioned element: -32 px.
    #[inline(always)]
    fn bottom_neg_8(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-32.0))) }
    /// Bottom inset of a positioned element: 36 px.
    #[inline(always)]
    fn bottom_9(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(36.0))) }
    /// Bottom inset of a positioned element: -36 px.
    #[inline(always)]
    fn bottom_neg_9(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-36.0))) }
    /// Bottom inset of a positioned element: 40 px.
    #[inline(always)]
    fn bottom_10(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(40.0))) }
    /// Bottom inset of a positioned element: -40 px.
    #[inline(always)]
    fn bottom_neg_10(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-40.0))) }
    /// Bottom inset of a positioned element: 44 px.
    #[inline(always)]
    fn bottom_11(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(44.0))) }
    /// Bottom inset of a positioned element: -44 px.
    #[inline(always)]
    fn bottom_neg_11(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-44.0))) }
    /// Bottom inset of a positioned element: 48 px.
    #[inline(always)]
    fn bottom_12(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(48.0))) }
    /// Bottom inset of a positioned element: -48 px.
    #[inline(always)]
    fn bottom_neg_12(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-48.0))) }
    /// Bottom inset of a positioned element: 56 px.
    #[inline(always)]
    fn bottom_14(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(56.0))) }
    /// Bottom inset of a positioned element: -56 px.
    #[inline(always)]
    fn bottom_neg_14(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-56.0))) }
    /// Bottom inset of a positioned element: 64 px.
    #[inline(always)]
    fn bottom_16(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(64.0))) }
    /// Bottom inset of a positioned element: -64 px.
    #[inline(always)]
    fn bottom_neg_16(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-64.0))) }
    /// Bottom inset of a positioned element: 80 px.
    #[inline(always)]
    fn bottom_20(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(80.0))) }
    /// Bottom inset of a positioned element: -80 px.
    #[inline(always)]
    fn bottom_neg_20(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-80.0))) }
    /// Bottom inset of a positioned element: 96 px.
    #[inline(always)]
    fn bottom_24(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(96.0))) }
    /// Bottom inset of a positioned element: -96 px.
    #[inline(always)]
    fn bottom_neg_24(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-96.0))) }
    /// Bottom inset of a positioned element: 112 px.
    #[inline(always)]
    fn bottom_28(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(112.0))) }
    /// Bottom inset of a positioned element: -112 px.
    #[inline(always)]
    fn bottom_neg_28(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-112.0))) }
    /// Bottom inset of a positioned element: 128 px.
    #[inline(always)]
    fn bottom_32(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(128.0))) }
    /// Bottom inset of a positioned element: -128 px.
    #[inline(always)]
    fn bottom_neg_32(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-128.0))) }
    /// Bottom inset of a positioned element: 144 px.
    #[inline(always)]
    fn bottom_36(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(144.0))) }
    /// Bottom inset of a positioned element: -144 px.
    #[inline(always)]
    fn bottom_neg_36(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-144.0))) }
    /// Bottom inset of a positioned element: 160 px.
    #[inline(always)]
    fn bottom_40(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(160.0))) }
    /// Bottom inset of a positioned element: -160 px.
    #[inline(always)]
    fn bottom_neg_40(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-160.0))) }
    /// Bottom inset of a positioned element: 176 px.
    #[inline(always)]
    fn bottom_44(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(176.0))) }
    /// Bottom inset of a positioned element: -176 px.
    #[inline(always)]
    fn bottom_neg_44(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-176.0))) }
    /// Bottom inset of a positioned element: 192 px.
    #[inline(always)]
    fn bottom_48(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(192.0))) }
    /// Bottom inset of a positioned element: -192 px.
    #[inline(always)]
    fn bottom_neg_48(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-192.0))) }
    /// Bottom inset of a positioned element: 208 px.
    #[inline(always)]
    fn bottom_52(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(208.0))) }
    /// Bottom inset of a positioned element: -208 px.
    #[inline(always)]
    fn bottom_neg_52(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-208.0))) }
    /// Bottom inset of a positioned element: 224 px.
    #[inline(always)]
    fn bottom_56(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(224.0))) }
    /// Bottom inset of a positioned element: -224 px.
    #[inline(always)]
    fn bottom_neg_56(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-224.0))) }
    /// Bottom inset of a positioned element: 240 px.
    #[inline(always)]
    fn bottom_60(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(240.0))) }
    /// Bottom inset of a positioned element: -240 px.
    #[inline(always)]
    fn bottom_neg_60(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-240.0))) }
    /// Bottom inset of a positioned element: 256 px.
    #[inline(always)]
    fn bottom_64(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(256.0))) }
    /// Bottom inset of a positioned element: -256 px.
    #[inline(always)]
    fn bottom_neg_64(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-256.0))) }
    /// Bottom inset of a positioned element: 288 px.
    #[inline(always)]
    fn bottom_72(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(288.0))) }
    /// Bottom inset of a positioned element: -288 px.
    #[inline(always)]
    fn bottom_neg_72(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-288.0))) }
    /// Bottom inset of a positioned element: 320 px.
    #[inline(always)]
    fn bottom_80(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(320.0))) }
    /// Bottom inset of a positioned element: -320 px.
    #[inline(always)]
    fn bottom_neg_80(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-320.0))) }
    /// Bottom inset of a positioned element: 384 px.
    #[inline(always)]
    fn bottom_96(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(384.0))) }
    /// Bottom inset of a positioned element: -384 px.
    #[inline(always)]
    fn bottom_neg_96(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-384.0))) }
    /// Bottom inset of a positioned element: 448 px.
    #[inline(always)]
    fn bottom_112(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(448.0))) }
    /// Bottom inset of a positioned element: -448 px.
    #[inline(always)]
    fn bottom_neg_112(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-448.0))) }
    /// Bottom inset of a positioned element: 512 px.
    #[inline(always)]
    fn bottom_128(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(512.0))) }
    /// Bottom inset of a positioned element: -512 px.
    #[inline(always)]
    fn bottom_neg_128(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Px(-512.0))) }
    /// Bottom inset of a positioned element: 1/2 of the parent's.
    #[inline(always)]
    fn bottom_1_2(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(1.0 / 2.0))) }
    /// Bottom inset of a positioned element: -1/2 of the parent's.
    #[inline(always)]
    fn bottom_neg_1_2(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(-1.0 / 2.0))) }
    /// Bottom inset of a positioned element: 1/3 of the parent's.
    #[inline(always)]
    fn bottom_1_3(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(1.0 / 3.0))) }
    /// Bottom inset of a positioned element: -1/3 of the parent's.
    #[inline(always)]
    fn bottom_neg_1_3(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(-1.0 / 3.0))) }
    /// Bottom inset of a positioned element: 2/3 of the parent's.
    #[inline(always)]
    fn bottom_2_3(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(2.0 / 3.0))) }
    /// Bottom inset of a positioned element: -2/3 of the parent's.
    #[inline(always)]
    fn bottom_neg_2_3(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(-2.0 / 3.0))) }
    /// Bottom inset of a positioned element: 1/4 of the parent's.
    #[inline(always)]
    fn bottom_1_4(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(1.0 / 4.0))) }
    /// Bottom inset of a positioned element: -1/4 of the parent's.
    #[inline(always)]
    fn bottom_neg_1_4(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(-1.0 / 4.0))) }
    /// Bottom inset of a positioned element: 2/4 of the parent's.
    #[inline(always)]
    fn bottom_2_4(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(2.0 / 4.0))) }
    /// Bottom inset of a positioned element: -2/4 of the parent's.
    #[inline(always)]
    fn bottom_neg_2_4(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(-2.0 / 4.0))) }
    /// Bottom inset of a positioned element: 3/4 of the parent's.
    #[inline(always)]
    fn bottom_3_4(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(3.0 / 4.0))) }
    /// Bottom inset of a positioned element: -3/4 of the parent's.
    #[inline(always)]
    fn bottom_neg_3_4(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(-3.0 / 4.0))) }
    /// Bottom inset of a positioned element: 1/5 of the parent's.
    #[inline(always)]
    fn bottom_1_5(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(1.0 / 5.0))) }
    /// Bottom inset of a positioned element: -1/5 of the parent's.
    #[inline(always)]
    fn bottom_neg_1_5(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(-1.0 / 5.0))) }
    /// Bottom inset of a positioned element: 2/5 of the parent's.
    #[inline(always)]
    fn bottom_2_5(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(2.0 / 5.0))) }
    /// Bottom inset of a positioned element: -2/5 of the parent's.
    #[inline(always)]
    fn bottom_neg_2_5(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(-2.0 / 5.0))) }
    /// Bottom inset of a positioned element: 3/5 of the parent's.
    #[inline(always)]
    fn bottom_3_5(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(3.0 / 5.0))) }
    /// Bottom inset of a positioned element: -3/5 of the parent's.
    #[inline(always)]
    fn bottom_neg_3_5(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(-3.0 / 5.0))) }
    /// Bottom inset of a positioned element: 4/5 of the parent's.
    #[inline(always)]
    fn bottom_4_5(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(4.0 / 5.0))) }
    /// Bottom inset of a positioned element: -4/5 of the parent's.
    #[inline(always)]
    fn bottom_neg_4_5(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(-4.0 / 5.0))) }
    /// Bottom inset of a positioned element: 1/6 of the parent's.
    #[inline(always)]
    fn bottom_1_6(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(1.0 / 6.0))) }
    /// Bottom inset of a positioned element: -1/6 of the parent's.
    #[inline(always)]
    fn bottom_neg_1_6(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(-1.0 / 6.0))) }
    /// Bottom inset of a positioned element: 5/6 of the parent's.
    #[inline(always)]
    fn bottom_5_6(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(5.0 / 6.0))) }
    /// Bottom inset of a positioned element: -5/6 of the parent's.
    #[inline(always)]
    fn bottom_neg_5_6(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(-5.0 / 6.0))) }
    /// Bottom inset of a positioned element: 1/12 of the parent's.
    #[inline(always)]
    fn bottom_1_12(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(1.0 / 12.0))) }
    /// Bottom inset of a positioned element: -1/12 of the parent's.
    #[inline(always)]
    fn bottom_neg_1_12(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(-1.0 / 12.0))) }
    /// Bottom inset of a positioned element: the parent's.
    #[inline(always)]
    fn bottom_full(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(1.0))) }
    /// Bottom inset of a positioned element: -the parent's.
    #[inline(always)]
    fn bottom_neg_full(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Frac(-1.0))) }
    /// Bottom inset of a positioned element: auto.
    #[inline(always)]
    fn bottom_auto(self) -> Self { self.item_op(Op::Inset(B, InsetValue::Auto)) }
    /// Left inset of a positioned element: 0 px.
    #[inline(always)]
    fn left_0(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(0.0))) }
    /// Left inset of a positioned element: -0 px.
    #[inline(always)]
    fn left_neg_0(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-0.0))) }
    /// Left inset of a positioned element: 1 px.
    #[inline(always)]
    fn left_px(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(1.0))) }
    /// Left inset of a positioned element: -1 px.
    #[inline(always)]
    fn left_neg_px(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-1.0))) }
    /// Left inset of a positioned element: 2 px.
    #[inline(always)]
    fn left_0p5(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(2.0))) }
    /// Left inset of a positioned element: -2 px.
    #[inline(always)]
    fn left_neg_0p5(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-2.0))) }
    /// Left inset of a positioned element: 4 px.
    #[inline(always)]
    fn left_1(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(4.0))) }
    /// Left inset of a positioned element: -4 px.
    #[inline(always)]
    fn left_neg_1(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-4.0))) }
    /// Left inset of a positioned element: 6 px.
    #[inline(always)]
    fn left_1p5(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(6.0))) }
    /// Left inset of a positioned element: -6 px.
    #[inline(always)]
    fn left_neg_1p5(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-6.0))) }
    /// Left inset of a positioned element: 8 px.
    #[inline(always)]
    fn left_2(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(8.0))) }
    /// Left inset of a positioned element: -8 px.
    #[inline(always)]
    fn left_neg_2(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-8.0))) }
    /// Left inset of a positioned element: 10 px.
    #[inline(always)]
    fn left_2p5(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(10.0))) }
    /// Left inset of a positioned element: -10 px.
    #[inline(always)]
    fn left_neg_2p5(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-10.0))) }
    /// Left inset of a positioned element: 12 px.
    #[inline(always)]
    fn left_3(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(12.0))) }
    /// Left inset of a positioned element: -12 px.
    #[inline(always)]
    fn left_neg_3(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-12.0))) }
    /// Left inset of a positioned element: 14 px.
    #[inline(always)]
    fn left_3p5(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(14.0))) }
    /// Left inset of a positioned element: -14 px.
    #[inline(always)]
    fn left_neg_3p5(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-14.0))) }
    /// Left inset of a positioned element: 16 px.
    #[inline(always)]
    fn left_4(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(16.0))) }
    /// Left inset of a positioned element: -16 px.
    #[inline(always)]
    fn left_neg_4(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-16.0))) }
    /// Left inset of a positioned element: 20 px.
    #[inline(always)]
    fn left_5(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(20.0))) }
    /// Left inset of a positioned element: -20 px.
    #[inline(always)]
    fn left_neg_5(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-20.0))) }
    /// Left inset of a positioned element: 24 px.
    #[inline(always)]
    fn left_6(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(24.0))) }
    /// Left inset of a positioned element: -24 px.
    #[inline(always)]
    fn left_neg_6(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-24.0))) }
    /// Left inset of a positioned element: 28 px.
    #[inline(always)]
    fn left_7(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(28.0))) }
    /// Left inset of a positioned element: -28 px.
    #[inline(always)]
    fn left_neg_7(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-28.0))) }
    /// Left inset of a positioned element: 32 px.
    #[inline(always)]
    fn left_8(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(32.0))) }
    /// Left inset of a positioned element: -32 px.
    #[inline(always)]
    fn left_neg_8(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-32.0))) }
    /// Left inset of a positioned element: 36 px.
    #[inline(always)]
    fn left_9(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(36.0))) }
    /// Left inset of a positioned element: -36 px.
    #[inline(always)]
    fn left_neg_9(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-36.0))) }
    /// Left inset of a positioned element: 40 px.
    #[inline(always)]
    fn left_10(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(40.0))) }
    /// Left inset of a positioned element: -40 px.
    #[inline(always)]
    fn left_neg_10(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-40.0))) }
    /// Left inset of a positioned element: 44 px.
    #[inline(always)]
    fn left_11(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(44.0))) }
    /// Left inset of a positioned element: -44 px.
    #[inline(always)]
    fn left_neg_11(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-44.0))) }
    /// Left inset of a positioned element: 48 px.
    #[inline(always)]
    fn left_12(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(48.0))) }
    /// Left inset of a positioned element: -48 px.
    #[inline(always)]
    fn left_neg_12(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-48.0))) }
    /// Left inset of a positioned element: 56 px.
    #[inline(always)]
    fn left_14(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(56.0))) }
    /// Left inset of a positioned element: -56 px.
    #[inline(always)]
    fn left_neg_14(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-56.0))) }
    /// Left inset of a positioned element: 64 px.
    #[inline(always)]
    fn left_16(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(64.0))) }
    /// Left inset of a positioned element: -64 px.
    #[inline(always)]
    fn left_neg_16(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-64.0))) }
    /// Left inset of a positioned element: 80 px.
    #[inline(always)]
    fn left_20(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(80.0))) }
    /// Left inset of a positioned element: -80 px.
    #[inline(always)]
    fn left_neg_20(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-80.0))) }
    /// Left inset of a positioned element: 96 px.
    #[inline(always)]
    fn left_24(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(96.0))) }
    /// Left inset of a positioned element: -96 px.
    #[inline(always)]
    fn left_neg_24(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-96.0))) }
    /// Left inset of a positioned element: 112 px.
    #[inline(always)]
    fn left_28(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(112.0))) }
    /// Left inset of a positioned element: -112 px.
    #[inline(always)]
    fn left_neg_28(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-112.0))) }
    /// Left inset of a positioned element: 128 px.
    #[inline(always)]
    fn left_32(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(128.0))) }
    /// Left inset of a positioned element: -128 px.
    #[inline(always)]
    fn left_neg_32(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-128.0))) }
    /// Left inset of a positioned element: 144 px.
    #[inline(always)]
    fn left_36(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(144.0))) }
    /// Left inset of a positioned element: -144 px.
    #[inline(always)]
    fn left_neg_36(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-144.0))) }
    /// Left inset of a positioned element: 160 px.
    #[inline(always)]
    fn left_40(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(160.0))) }
    /// Left inset of a positioned element: -160 px.
    #[inline(always)]
    fn left_neg_40(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-160.0))) }
    /// Left inset of a positioned element: 176 px.
    #[inline(always)]
    fn left_44(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(176.0))) }
    /// Left inset of a positioned element: -176 px.
    #[inline(always)]
    fn left_neg_44(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-176.0))) }
    /// Left inset of a positioned element: 192 px.
    #[inline(always)]
    fn left_48(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(192.0))) }
    /// Left inset of a positioned element: -192 px.
    #[inline(always)]
    fn left_neg_48(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-192.0))) }
    /// Left inset of a positioned element: 208 px.
    #[inline(always)]
    fn left_52(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(208.0))) }
    /// Left inset of a positioned element: -208 px.
    #[inline(always)]
    fn left_neg_52(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-208.0))) }
    /// Left inset of a positioned element: 224 px.
    #[inline(always)]
    fn left_56(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(224.0))) }
    /// Left inset of a positioned element: -224 px.
    #[inline(always)]
    fn left_neg_56(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-224.0))) }
    /// Left inset of a positioned element: 240 px.
    #[inline(always)]
    fn left_60(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(240.0))) }
    /// Left inset of a positioned element: -240 px.
    #[inline(always)]
    fn left_neg_60(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-240.0))) }
    /// Left inset of a positioned element: 256 px.
    #[inline(always)]
    fn left_64(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(256.0))) }
    /// Left inset of a positioned element: -256 px.
    #[inline(always)]
    fn left_neg_64(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-256.0))) }
    /// Left inset of a positioned element: 288 px.
    #[inline(always)]
    fn left_72(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(288.0))) }
    /// Left inset of a positioned element: -288 px.
    #[inline(always)]
    fn left_neg_72(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-288.0))) }
    /// Left inset of a positioned element: 320 px.
    #[inline(always)]
    fn left_80(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(320.0))) }
    /// Left inset of a positioned element: -320 px.
    #[inline(always)]
    fn left_neg_80(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-320.0))) }
    /// Left inset of a positioned element: 384 px.
    #[inline(always)]
    fn left_96(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(384.0))) }
    /// Left inset of a positioned element: -384 px.
    #[inline(always)]
    fn left_neg_96(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-384.0))) }
    /// Left inset of a positioned element: 448 px.
    #[inline(always)]
    fn left_112(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(448.0))) }
    /// Left inset of a positioned element: -448 px.
    #[inline(always)]
    fn left_neg_112(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-448.0))) }
    /// Left inset of a positioned element: 512 px.
    #[inline(always)]
    fn left_128(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(512.0))) }
    /// Left inset of a positioned element: -512 px.
    #[inline(always)]
    fn left_neg_128(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Px(-512.0))) }
    /// Left inset of a positioned element: 1/2 of the parent's.
    #[inline(always)]
    fn left_1_2(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(1.0 / 2.0))) }
    /// Left inset of a positioned element: -1/2 of the parent's.
    #[inline(always)]
    fn left_neg_1_2(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(-1.0 / 2.0))) }
    /// Left inset of a positioned element: 1/3 of the parent's.
    #[inline(always)]
    fn left_1_3(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(1.0 / 3.0))) }
    /// Left inset of a positioned element: -1/3 of the parent's.
    #[inline(always)]
    fn left_neg_1_3(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(-1.0 / 3.0))) }
    /// Left inset of a positioned element: 2/3 of the parent's.
    #[inline(always)]
    fn left_2_3(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(2.0 / 3.0))) }
    /// Left inset of a positioned element: -2/3 of the parent's.
    #[inline(always)]
    fn left_neg_2_3(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(-2.0 / 3.0))) }
    /// Left inset of a positioned element: 1/4 of the parent's.
    #[inline(always)]
    fn left_1_4(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(1.0 / 4.0))) }
    /// Left inset of a positioned element: -1/4 of the parent's.
    #[inline(always)]
    fn left_neg_1_4(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(-1.0 / 4.0))) }
    /// Left inset of a positioned element: 2/4 of the parent's.
    #[inline(always)]
    fn left_2_4(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(2.0 / 4.0))) }
    /// Left inset of a positioned element: -2/4 of the parent's.
    #[inline(always)]
    fn left_neg_2_4(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(-2.0 / 4.0))) }
    /// Left inset of a positioned element: 3/4 of the parent's.
    #[inline(always)]
    fn left_3_4(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(3.0 / 4.0))) }
    /// Left inset of a positioned element: -3/4 of the parent's.
    #[inline(always)]
    fn left_neg_3_4(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(-3.0 / 4.0))) }
    /// Left inset of a positioned element: 1/5 of the parent's.
    #[inline(always)]
    fn left_1_5(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(1.0 / 5.0))) }
    /// Left inset of a positioned element: -1/5 of the parent's.
    #[inline(always)]
    fn left_neg_1_5(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(-1.0 / 5.0))) }
    /// Left inset of a positioned element: 2/5 of the parent's.
    #[inline(always)]
    fn left_2_5(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(2.0 / 5.0))) }
    /// Left inset of a positioned element: -2/5 of the parent's.
    #[inline(always)]
    fn left_neg_2_5(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(-2.0 / 5.0))) }
    /// Left inset of a positioned element: 3/5 of the parent's.
    #[inline(always)]
    fn left_3_5(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(3.0 / 5.0))) }
    /// Left inset of a positioned element: -3/5 of the parent's.
    #[inline(always)]
    fn left_neg_3_5(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(-3.0 / 5.0))) }
    /// Left inset of a positioned element: 4/5 of the parent's.
    #[inline(always)]
    fn left_4_5(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(4.0 / 5.0))) }
    /// Left inset of a positioned element: -4/5 of the parent's.
    #[inline(always)]
    fn left_neg_4_5(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(-4.0 / 5.0))) }
    /// Left inset of a positioned element: 1/6 of the parent's.
    #[inline(always)]
    fn left_1_6(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(1.0 / 6.0))) }
    /// Left inset of a positioned element: -1/6 of the parent's.
    #[inline(always)]
    fn left_neg_1_6(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(-1.0 / 6.0))) }
    /// Left inset of a positioned element: 5/6 of the parent's.
    #[inline(always)]
    fn left_5_6(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(5.0 / 6.0))) }
    /// Left inset of a positioned element: -5/6 of the parent's.
    #[inline(always)]
    fn left_neg_5_6(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(-5.0 / 6.0))) }
    /// Left inset of a positioned element: 1/12 of the parent's.
    #[inline(always)]
    fn left_1_12(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(1.0 / 12.0))) }
    /// Left inset of a positioned element: -1/12 of the parent's.
    #[inline(always)]
    fn left_neg_1_12(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(-1.0 / 12.0))) }
    /// Left inset of a positioned element: the parent's.
    #[inline(always)]
    fn left_full(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(1.0))) }
    /// Left inset of a positioned element: -the parent's.
    #[inline(always)]
    fn left_neg_full(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Frac(-1.0))) }
    /// Left inset of a positioned element: auto.
    #[inline(always)]
    fn left_auto(self) -> Self { self.item_op(Op::Inset(L, InsetValue::Auto)) }
    // @generated end
}

impl<T: Insets> TailwindInsets for T {}

/// Tailwind's names for how an item grows and shrinks (`flex_1`).
pub trait TailwindGrows: Grows {
    /// Keep its size when the line overflows (`flex_shrink_0`).
    #[inline(always)]
    fn no_shrink(self) -> Self { self.item_op(Op::Shrink(false)) }
    /// Grow to fill the free space, as `flex: 1 1 0%`.
    #[inline(always)]
    fn flex_1(self) -> Self { self.item_op(Op::Grow(1.0)) }
    /// Set the grow weight to one, leaving the shrink setting unchanged.
    #[inline(always)]
    fn flex_auto(self) -> Self { self.item_op(Op::Grow(1.0)) }
    /// Keep the item at its preferred size unless it needs to shrink.
    #[inline(always)]
    fn flex_initial(self) -> Self { self.item_op(Op::Grow(0.0)).item_op(Op::Shrink(true)) }
    /// Neither grow nor shrink, as `flex: none`.
    #[inline(always)]
    fn flex_none(self) -> Self { self.item_op(Op::Grow(0.0)).item_op(Op::Shrink(false)) }
    /// Give the item one share of the free space along the main axis.
    #[inline(always)]
    fn flex_grow(self) -> Self { self.item_op(Op::Grow(1.0)) }
    /// Keep the item from growing into free space.
    #[inline(always)]
    fn flex_grow_0(self) -> Self { self.item_op(Op::Grow(0.0)) }
    /// Set the grow weight to one, as in [`Self::flex_grow`].
    #[inline(always)]
    fn flex_grow_1(self) -> Self { self.item_op(Op::Grow(1.0)) }
    /// Grow with `weight` against the other growing siblings.
    #[inline(always)]
    fn flex_grow_by(self, weight: f32) -> Self { self.item_op(Op::Grow(weight)) }
    /// Shrink when the row overflows, in proportion to the item's size,
    /// also with an explicit width (items sized by their content shrink
    /// already).
    #[inline(always)]
    fn flex_shrink(self) -> Self { self.item_op(Op::Shrink(true)) }
    /// Never shrink below the item's size.
    #[inline(always)]
    fn flex_shrink_0(self) -> Self { self.item_op(Op::Shrink(false)) }
    /// Allow this item to shrink when the line overflows, as in [`Self::flex_shrink`].
    #[inline(always)]
    fn flex_shrink_1(self) -> Self { self.item_op(Op::Shrink(true)) }
}

impl<T: Grows> TailwindGrows for T {}

/// Tailwind's names for an item's own alignment (`self_center`).
pub trait TailwindAligns: Aligns {
    /// Align this item to the start of the cross axis.
    #[inline(always)]
    fn self_start(self) -> Self { self.item_op(Op::SelfAlign(Some(Align::Start))) }
    /// Align this item to the end of the cross axis.
    #[inline(always)]
    fn self_end(self) -> Self { self.item_op(Op::SelfAlign(Some(Align::End))) }
    /// Alias of [`Self::self_start`].
    #[inline(always)]
    fn self_flex_start(self) -> Self { self.item_op(Op::SelfAlign(Some(Align::Start))) }
    /// Alias of [`Self::self_end`].
    #[inline(always)]
    fn self_flex_end(self) -> Self { self.item_op(Op::SelfAlign(Some(Align::End))) }
    /// Center this item on the cross axis.
    #[inline(always)]
    fn self_center(self) -> Self { self.item_op(Op::SelfAlign(Some(Align::Center))) }
    /// Currently uses [`Self::self_start`]. Text baselines can differ.
    #[inline(always)]
    fn self_baseline(self) -> Self { self.item_op(Op::SelfAlign(Some(Align::Start))) }
    /// Stretch this item across its line or cell.
    #[inline(always)]
    fn self_stretch(self) -> Self { self.item_op(Op::SelfAlign(Some(Align::Stretch))) }
}

impl<T: Aligns> TailwindAligns for T {}

/// Tailwind's names for a grid item's span.
pub trait TailwindSpans: Spans {
    /// Span all columns of the parent grid.
    #[inline(always)]
    fn col_span_full(self) -> Self { self.item_op(Op::ColSpan(u16::MAX / 2)) }

    /// The named area this item fills, from its grid's `grid_areas`.
    #[inline(always)]
    fn area<A: crate::name::Names<crate::name::kind::Area>>(self, area: A) -> Self { self.item_op(Op::Area(crate::name::intern(&area))) }
}

impl<T: Spans> TailwindSpans for T {}
