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
    fn style(&mut self) -> &mut StyleRefinement;

    #[doc(hidden)]
    #[inline(always)]
    fn op(mut self, op: Op) -> Self {
        self.style().push(op);
        self
    }


    /// Apply a reusable style: `refinement`'s fields over this one's
    /// (later calls win). A design system's shared styles are plain
    /// values:
    ///
    /// ```ignore
    /// fn card() -> StyleRefinement { style().p_4().rounded_xl().border_1().bg(ColorToken::Background) }
    /// column().refine_style(card()).gap_3()
    /// ```
    #[inline(always)]
    fn refine_style(mut self, refinement: impl core::borrow::Borrow<StyleRefinement>) -> Self {
        self.style().refine(refinement.borrow());
        self
    }
    #[inline(always)]
    fn hidden(self) -> Self { self.op(Op::Display(Display::Hidden)) }
    #[inline(always)]
    fn visible(self) -> Self { self.op(Op::Visible(true)) }
    #[inline(always)]
    fn invisible(self) -> Self { self.op(Op::Visible(false)) }
    /// Never narrower than the content's longest word, here and in what it
    /// contains (CSS `min-width: min-content`).
    #[inline(always)]
    fn min_w_content(self) -> Self { self.op(Op::MinW(Some(Length::MinContent))) }

    /// Width over height.
    #[inline(always)]
    fn aspect_ratio(self, ratio: f32) -> Self { self.op(Op::Aspect(Some(ratio))) }
    #[inline(always)]
    fn aspect_square(self) -> Self { self.op(Op::Aspect(Some(1.0))) }
    #[inline(always)]
    fn aspect_video(self) -> Self { self.op(Op::Aspect(Some(16.0 / 9.0))) }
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
    #[inline(always)]
    fn bg_none(self) -> Self { self.op(Op::Bg(None)) }
    #[inline(always)]
    fn text_color(self, color: impl Into<Color>) -> Self { self.op(Op::TextColor(color.into())) }
    #[inline(always)]
    fn border_color(self, color: impl Into<Color>) -> Self { self.op(Op::BorderColor(ALL, color.into())) }
    #[inline(always)]
    fn border_dashed(self) -> Self { self.op(Op::Dashed(true)) }
    #[inline(always)]
    fn opacity(self, opacity: f32) -> Self { self.op(Op::Opacity(opacity)) }
    #[inline(always)]
    fn overflow_hidden(self) -> Self { self.op(Op::Clip(true)) }
    #[inline(always)]
    fn overflow_x_hidden(self) -> Self { self.op(Op::Clip(true)) }
    #[inline(always)]
    fn overflow_y_hidden(self) -> Self { self.op(Op::Clip(true)) }
    #[inline(always)]
    fn z_order(self, z: i32) -> Self { self.op(Op::Z(z)) }

    #[inline(always)]
    fn cursor_pointer(self) -> Self { self.op(Op::Cursor(true)) }
    #[inline(always)]
    fn cursor_default(self) -> Self { self.op(Op::Cursor(false)) }
    #[inline(always)]
    fn cursor_text(self) -> Self { self.op(Op::Cursor(false)) }
    #[inline(always)]
    fn cursor_move(self) -> Self { self.op(Op::Cursor(false)) }
    #[inline(always)]
    fn cursor_not_allowed(self) -> Self { self.op(Op::Cursor(false)) }
    #[inline(always)]
    fn cursor_grab(self) -> Self { self.op(Op::Cursor(false)) }
    #[inline(always)]
    fn cursor_col_resize(self) -> Self { self.op(Op::Cursor(false)) }
    #[inline(always)]
    fn cursor_row_resize(self) -> Self { self.op(Op::Cursor(false)) }
    /// Let pointer events pass through to what is underneath.
    #[inline(always)]
    fn pointer_events_none(self) -> Self { self.op(Op::PointerEvents(false)) }
    /// Take pointer events `px` logical pixels past the painted shape on
    /// every side (React Native's `hitSlop`): a small control's touch
    /// target grows without changing how it looks or lays out. Rounded
    /// corners grow with it, so a circular button's target stays a circle.
    /// Where targets overlap, the one painted later wins, as always.
    #[inline(always)]
    fn hit_slop(self, px: f32) -> Self { self.op(Op::HitSlop(px)) }

    #[inline(always)]
    fn text_size(self, size: Length) -> Self {
        match size {
            Length::Px(px) => self.op(Op::TextSize(px, None)),
            _ => self,
        }
    }
    #[inline(always)]
    fn text_xs(self) -> Self { self.op(Op::TextSize(12.0, Some(16.0))) }
    #[inline(always)]
    fn text_sm(self) -> Self { self.op(Op::TextSize(14.0, Some(20.0))) }
    #[inline(always)]
    fn text_base(self) -> Self { self.op(Op::TextSize(16.0, Some(24.0))) }
    #[inline(always)]
    fn text_lg(self) -> Self { self.op(Op::TextSize(18.0, Some(28.0))) }
    #[inline(always)]
    fn text_xl(self) -> Self { self.op(Op::TextSize(20.0, Some(28.0))) }
    #[inline(always)]
    fn text_2xl(self) -> Self { self.op(Op::TextSize(24.0, Some(32.0))) }
    #[inline(always)]
    fn text_3xl(self) -> Self { self.op(Op::TextSize(30.0, Some(36.0))) }
    #[inline(always)]
    fn line_height(self, height: Length) -> Self {
        match height {
            Length::Px(px) => self.op(Op::Leading(LineHeight::Px(px))),
            Length::Frac(factor) => self.op(Op::Leading(LineHeight::Relative(factor))),
            _ => self,
        }
    }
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
    /// The theme's sans-serif families (Tailwind's `font-sans`).
    #[inline(always)]
    fn font_sans(self) -> Self { self.font(crate::theme::FontToken::Sans) }
    /// The theme's monospace families (Tailwind's `font-mono`).
    #[inline(always)]
    fn font_mono(self) -> Self { self.font(crate::theme::FontToken::Mono) }
    /// Turn an OpenType feature on (`font-feature-settings`).
    #[inline(always)]
    fn font_feature(self, feature: crate::text::FontFeature) -> Self { self.op(Op::Feature(feature.bit(), true)) }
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
    /// The width axis of a variable font, in percent of normal (CSS
    /// `font-stretch`, Tailwind's `font-stretch-*`): 75 condensed, 125
    /// expanded. A font without the axis keeps its width.
    #[inline(always)]
    fn font_stretch(self, percent: f32) -> Self { self.op(Op::Stretch(percent)) }
    #[inline(always)]
    fn italic(self) -> Self { self.op(Op::Italic(true)) }
    #[inline(always)]
    fn not_italic(self) -> Self { self.op(Op::Italic(false)) }
    #[inline(always)]
    fn underline(self) -> Self { self.op(Op::Decoration(Decoration::Underline)) }
    #[inline(always)]
    fn line_through(self) -> Self { self.op(Op::Decoration(Decoration::LineThrough)) }
    #[inline(always)]
    fn text_decoration_none(self) -> Self { self.op(Op::Decoration(Decoration::None)) }
    #[inline(always)]
    fn text_left(self) -> Self { self.op(Op::TextAlign(TextAlign::Left)) }
    #[inline(always)]
    fn text_center(self) -> Self { self.op(Op::TextAlign(TextAlign::Center)) }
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
    /// At most `lines` lines of text, the last ending in an ellipsis when
    /// the text is longer (CSS `line-clamp`); the box is as tall as the
    /// lines shown. 0 removes the limit.
    #[inline(always)]
    fn line_clamp(self, lines: usize) -> Self { self.op(Op::LineClamp(lines.min(usize::from(u16::MAX)) as u16)).op(Op::Clip(true)) }

    /// Debugging hooks of GPUI; no effect.
    #[inline(always)]
    fn debug(self) -> Self { self }
    #[inline(always)]
    fn debug_below(self) -> Self { self }

    /// Sets the width. `0`.
    #[inline(always)]
    fn w_0(self) -> Self { self.op(Op::Width(Length::Px(0.0))) }
    /// Sets the width. `0p5`.
    #[inline(always)]
    fn w_0p5(self) -> Self { self.op(Op::Width(Length::Px(2.0))) }
    /// Sets the width. `1`.
    #[inline(always)]
    fn w_1(self) -> Self { self.op(Op::Width(Length::Px(4.0))) }
    /// Sets the width. `1p5`.
    #[inline(always)]
    fn w_1p5(self) -> Self { self.op(Op::Width(Length::Px(6.0))) }
    /// Sets the width. `2`.
    #[inline(always)]
    fn w_2(self) -> Self { self.op(Op::Width(Length::Px(8.0))) }
    /// Sets the width. `2p5`.
    #[inline(always)]
    fn w_2p5(self) -> Self { self.op(Op::Width(Length::Px(10.0))) }
    /// Sets the width. `3`.
    #[inline(always)]
    fn w_3(self) -> Self { self.op(Op::Width(Length::Px(12.0))) }
    /// Sets the width. `3p5`.
    #[inline(always)]
    fn w_3p5(self) -> Self { self.op(Op::Width(Length::Px(14.0))) }
    /// Sets the width. `4`.
    #[inline(always)]
    fn w_4(self) -> Self { self.op(Op::Width(Length::Px(16.0))) }
    /// Sets the width. `5`.
    #[inline(always)]
    fn w_5(self) -> Self { self.op(Op::Width(Length::Px(20.0))) }
    /// Sets the width. `6`.
    #[inline(always)]
    fn w_6(self) -> Self { self.op(Op::Width(Length::Px(24.0))) }
    /// Sets the width. `7`.
    #[inline(always)]
    fn w_7(self) -> Self { self.op(Op::Width(Length::Px(28.0))) }
    /// Sets the width. `8`.
    #[inline(always)]
    fn w_8(self) -> Self { self.op(Op::Width(Length::Px(32.0))) }
    /// Sets the width. `9`.
    #[inline(always)]
    fn w_9(self) -> Self { self.op(Op::Width(Length::Px(36.0))) }
    /// Sets the width. `10`.
    #[inline(always)]
    fn w_10(self) -> Self { self.op(Op::Width(Length::Px(40.0))) }
    /// Sets the width. `11`.
    #[inline(always)]
    fn w_11(self) -> Self { self.op(Op::Width(Length::Px(44.0))) }
    /// Sets the width. `12`.
    #[inline(always)]
    fn w_12(self) -> Self { self.op(Op::Width(Length::Px(48.0))) }
    /// Sets the width. `16`.
    #[inline(always)]
    fn w_16(self) -> Self { self.op(Op::Width(Length::Px(64.0))) }
    /// Sets the width. `20`.
    #[inline(always)]
    fn w_20(self) -> Self { self.op(Op::Width(Length::Px(80.0))) }
    /// Sets the width. `24`.
    #[inline(always)]
    fn w_24(self) -> Self { self.op(Op::Width(Length::Px(96.0))) }
    /// Sets the width. `32`.
    #[inline(always)]
    fn w_32(self) -> Self { self.op(Op::Width(Length::Px(128.0))) }
    /// Sets the width. `40`.
    #[inline(always)]
    fn w_40(self) -> Self { self.op(Op::Width(Length::Px(160.0))) }
    /// Sets the width. `48`.
    #[inline(always)]
    fn w_48(self) -> Self { self.op(Op::Width(Length::Px(192.0))) }
    /// Sets the width. `56`.
    #[inline(always)]
    fn w_56(self) -> Self { self.op(Op::Width(Length::Px(224.0))) }
    /// Sets the width. `64`.
    #[inline(always)]
    fn w_64(self) -> Self { self.op(Op::Width(Length::Px(256.0))) }
    /// Sets the width. `72`.
    #[inline(always)]
    fn w_72(self) -> Self { self.op(Op::Width(Length::Px(288.0))) }
    /// Sets the width. `80`.
    #[inline(always)]
    fn w_80(self) -> Self { self.op(Op::Width(Length::Px(320.0))) }
    /// Sets the width. `96`.
    #[inline(always)]
    fn w_96(self) -> Self { self.op(Op::Width(Length::Px(384.0))) }
    /// Sets the width. `112`.
    #[inline(always)]
    fn w_112(self) -> Self { self.op(Op::Width(Length::Px(448.0))) }
    /// Sets the width. `128`.
    #[inline(always)]
    fn w_128(self) -> Self { self.op(Op::Width(Length::Px(512.0))) }
    /// Sets the width. `auto`.
    #[inline(always)]
    fn w_auto(self) -> Self { self.op(Op::Width(Length::Auto)) }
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
    /// Sets the width. `px`.
    #[inline(always)]
    fn w_px(self) -> Self { self.op(Op::Width(Length::Px(1.0))) }
    /// Sets the width. `full`.
    #[inline(always)]
    fn w_full(self) -> Self { self.op(Op::Width(Length::Frac(1.0))) }
    /// Sets the width. `1_2`.
    #[inline(always)]
    fn w_1_2(self) -> Self { self.op(Op::Width(Length::Frac(0.5))) }
    /// Sets the width. `1_3`.
    #[inline(always)]
    fn w_1_3(self) -> Self { self.op(Op::Width(Length::Frac(0.3333333333333333))) }
    /// Sets the width. `2_3`.
    #[inline(always)]
    fn w_2_3(self) -> Self { self.op(Op::Width(Length::Frac(0.6666666666666666))) }
    /// Sets the width. `1_4`.
    #[inline(always)]
    fn w_1_4(self) -> Self { self.op(Op::Width(Length::Frac(0.25))) }
    /// Sets the width. `2_4`.
    #[inline(always)]
    fn w_2_4(self) -> Self { self.op(Op::Width(Length::Frac(0.5))) }
    /// Sets the width. `3_4`.
    #[inline(always)]
    fn w_3_4(self) -> Self { self.op(Op::Width(Length::Frac(0.75))) }
    /// Sets the width. `1_5`.
    #[inline(always)]
    fn w_1_5(self) -> Self { self.op(Op::Width(Length::Frac(0.2))) }
    /// Sets the width. `2_5`.
    #[inline(always)]
    fn w_2_5(self) -> Self { self.op(Op::Width(Length::Frac(0.4))) }
    /// Sets the width. `3_5`.
    #[inline(always)]
    fn w_3_5(self) -> Self { self.op(Op::Width(Length::Frac(0.6))) }
    /// Sets the width. `4_5`.
    #[inline(always)]
    fn w_4_5(self) -> Self { self.op(Op::Width(Length::Frac(0.8))) }
    /// Sets the width. `1_6`.
    #[inline(always)]
    fn w_1_6(self) -> Self { self.op(Op::Width(Length::Frac(0.16666666666666666))) }
    /// Sets the width. `5_6`.
    #[inline(always)]
    fn w_5_6(self) -> Self { self.op(Op::Width(Length::Frac(0.8333333333333334))) }
    /// Sets the width. `1_12`.
    #[inline(always)]
    fn w_1_12(self) -> Self { self.op(Op::Width(Length::Frac(0.08333333333333333))) }
    /// Sets the width.
    #[inline(always)]
    fn w(self, length: Length) -> Self { self.op(Op::Width(length)) }
    /// CSS `width: clamp(lo, preferred, hi)`: `preferred`, held between
    /// the two (the engine's minimum and maximum widths).
    #[inline(always)]
    fn w_clamp(self, lo: Length, preferred: Length, hi: Length) -> Self { self.op(Op::Width(preferred)).op(Op::MinW(Some(lo))).op(Op::MaxW(Some(hi))) }
    /// CSS `width: min(a, b)`: `a`, never wider than `b`.
    #[inline(always)]
    fn w_min_of(self, a: Length, b: Length) -> Self { self.op(Op::Width(a)).op(Op::MaxW(Some(b))) }
    /// CSS `width: max(a, b)`: `a`, never narrower than `b`.
    #[inline(always)]
    fn w_max_of(self, a: Length, b: Length) -> Self { self.op(Op::Width(a)).op(Op::MinW(Some(b))) }
    /// Sets the height. `0`.
    #[inline(always)]
    fn h_0(self) -> Self { self.op(Op::Height(Length::Px(0.0))) }
    /// Sets the height. `0p5`.
    #[inline(always)]
    fn h_0p5(self) -> Self { self.op(Op::Height(Length::Px(2.0))) }
    /// Sets the height. `1`.
    #[inline(always)]
    fn h_1(self) -> Self { self.op(Op::Height(Length::Px(4.0))) }
    /// Sets the height. `1p5`.
    #[inline(always)]
    fn h_1p5(self) -> Self { self.op(Op::Height(Length::Px(6.0))) }
    /// Sets the height. `2`.
    #[inline(always)]
    fn h_2(self) -> Self { self.op(Op::Height(Length::Px(8.0))) }
    /// Sets the height. `2p5`.
    #[inline(always)]
    fn h_2p5(self) -> Self { self.op(Op::Height(Length::Px(10.0))) }
    /// Sets the height. `3`.
    #[inline(always)]
    fn h_3(self) -> Self { self.op(Op::Height(Length::Px(12.0))) }
    /// Sets the height. `3p5`.
    #[inline(always)]
    fn h_3p5(self) -> Self { self.op(Op::Height(Length::Px(14.0))) }
    /// Sets the height. `4`.
    #[inline(always)]
    fn h_4(self) -> Self { self.op(Op::Height(Length::Px(16.0))) }
    /// Sets the height. `5`.
    #[inline(always)]
    fn h_5(self) -> Self { self.op(Op::Height(Length::Px(20.0))) }
    /// Sets the height. `6`.
    #[inline(always)]
    fn h_6(self) -> Self { self.op(Op::Height(Length::Px(24.0))) }
    /// Sets the height. `7`.
    #[inline(always)]
    fn h_7(self) -> Self { self.op(Op::Height(Length::Px(28.0))) }
    /// Sets the height. `8`.
    #[inline(always)]
    fn h_8(self) -> Self { self.op(Op::Height(Length::Px(32.0))) }
    /// Sets the height. `9`.
    #[inline(always)]
    fn h_9(self) -> Self { self.op(Op::Height(Length::Px(36.0))) }
    /// Sets the height. `10`.
    #[inline(always)]
    fn h_10(self) -> Self { self.op(Op::Height(Length::Px(40.0))) }
    /// Sets the height. `11`.
    #[inline(always)]
    fn h_11(self) -> Self { self.op(Op::Height(Length::Px(44.0))) }
    /// Sets the height. `12`.
    #[inline(always)]
    fn h_12(self) -> Self { self.op(Op::Height(Length::Px(48.0))) }
    /// Sets the height. `16`.
    #[inline(always)]
    fn h_16(self) -> Self { self.op(Op::Height(Length::Px(64.0))) }
    /// Sets the height. `20`.
    #[inline(always)]
    fn h_20(self) -> Self { self.op(Op::Height(Length::Px(80.0))) }
    /// Sets the height. `24`.
    #[inline(always)]
    fn h_24(self) -> Self { self.op(Op::Height(Length::Px(96.0))) }
    /// Sets the height. `32`.
    #[inline(always)]
    fn h_32(self) -> Self { self.op(Op::Height(Length::Px(128.0))) }
    /// Sets the height. `40`.
    #[inline(always)]
    fn h_40(self) -> Self { self.op(Op::Height(Length::Px(160.0))) }
    /// Sets the height. `48`.
    #[inline(always)]
    fn h_48(self) -> Self { self.op(Op::Height(Length::Px(192.0))) }
    /// Sets the height. `56`.
    #[inline(always)]
    fn h_56(self) -> Self { self.op(Op::Height(Length::Px(224.0))) }
    /// Sets the height. `64`.
    #[inline(always)]
    fn h_64(self) -> Self { self.op(Op::Height(Length::Px(256.0))) }
    /// Sets the height. `72`.
    #[inline(always)]
    fn h_72(self) -> Self { self.op(Op::Height(Length::Px(288.0))) }
    /// Sets the height. `80`.
    #[inline(always)]
    fn h_80(self) -> Self { self.op(Op::Height(Length::Px(320.0))) }
    /// Sets the height. `96`.
    #[inline(always)]
    fn h_96(self) -> Self { self.op(Op::Height(Length::Px(384.0))) }
    /// Sets the height. `112`.
    #[inline(always)]
    fn h_112(self) -> Self { self.op(Op::Height(Length::Px(448.0))) }
    /// Sets the height. `128`.
    #[inline(always)]
    fn h_128(self) -> Self { self.op(Op::Height(Length::Px(512.0))) }
    /// Sets the height. `auto`.
    #[inline(always)]
    fn h_auto(self) -> Self { self.op(Op::Height(Length::Auto)) }
    /// Sets the height. `px`.
    #[inline(always)]
    fn h_px(self) -> Self { self.op(Op::Height(Length::Px(1.0))) }
    /// Sets the height. `full`.
    #[inline(always)]
    fn h_full(self) -> Self { self.op(Op::Height(Length::Frac(1.0))) }
    /// Sets the height. `1_2`.
    #[inline(always)]
    fn h_1_2(self) -> Self { self.op(Op::Height(Length::Frac(0.5))) }
    /// Sets the height. `1_3`.
    #[inline(always)]
    fn h_1_3(self) -> Self { self.op(Op::Height(Length::Frac(0.3333333333333333))) }
    /// Sets the height. `2_3`.
    #[inline(always)]
    fn h_2_3(self) -> Self { self.op(Op::Height(Length::Frac(0.6666666666666666))) }
    /// Sets the height. `1_4`.
    #[inline(always)]
    fn h_1_4(self) -> Self { self.op(Op::Height(Length::Frac(0.25))) }
    /// Sets the height. `2_4`.
    #[inline(always)]
    fn h_2_4(self) -> Self { self.op(Op::Height(Length::Frac(0.5))) }
    /// Sets the height. `3_4`.
    #[inline(always)]
    fn h_3_4(self) -> Self { self.op(Op::Height(Length::Frac(0.75))) }
    /// Sets the height. `1_5`.
    #[inline(always)]
    fn h_1_5(self) -> Self { self.op(Op::Height(Length::Frac(0.2))) }
    /// Sets the height. `2_5`.
    #[inline(always)]
    fn h_2_5(self) -> Self { self.op(Op::Height(Length::Frac(0.4))) }
    /// Sets the height. `3_5`.
    #[inline(always)]
    fn h_3_5(self) -> Self { self.op(Op::Height(Length::Frac(0.6))) }
    /// Sets the height. `4_5`.
    #[inline(always)]
    fn h_4_5(self) -> Self { self.op(Op::Height(Length::Frac(0.8))) }
    /// Sets the height. `1_6`.
    #[inline(always)]
    fn h_1_6(self) -> Self { self.op(Op::Height(Length::Frac(0.16666666666666666))) }
    /// Sets the height. `5_6`.
    #[inline(always)]
    fn h_5_6(self) -> Self { self.op(Op::Height(Length::Frac(0.8333333333333334))) }
    /// Sets the height. `1_12`.
    #[inline(always)]
    fn h_1_12(self) -> Self { self.op(Op::Height(Length::Frac(0.08333333333333333))) }
    /// Sets the height.
    #[inline(always)]
    fn h(self, length: Length) -> Self { self.op(Op::Height(length)) }
    /// CSS `height: clamp(lo, preferred, hi)`.
    #[inline(always)]
    fn h_clamp(self, lo: Length, preferred: Length, hi: Length) -> Self { self.op(Op::Height(preferred)).op(Op::MinH(Some(lo))).op(Op::MaxH(Some(hi))) }
    /// CSS `height: min(a, b)`.
    #[inline(always)]
    fn h_min_of(self, a: Length, b: Length) -> Self { self.op(Op::Height(a)).op(Op::MaxH(Some(b))) }
    /// CSS `height: max(a, b)`.
    #[inline(always)]
    fn h_max_of(self, a: Length, b: Length) -> Self { self.op(Op::Height(a)).op(Op::MinH(Some(b))) }
    /// Sets the width and height. `0`.
    #[inline(always)]
    fn size_0(self) -> Self { self.op(Op::Width(Length::Px(0.0))).op(Op::Height(Length::Px(0.0))) }
    /// Sets the width and height. `0p5`.
    #[inline(always)]
    fn size_0p5(self) -> Self { self.op(Op::Width(Length::Px(2.0))).op(Op::Height(Length::Px(2.0))) }
    /// Sets the width and height. `1`.
    #[inline(always)]
    fn size_1(self) -> Self { self.op(Op::Width(Length::Px(4.0))).op(Op::Height(Length::Px(4.0))) }
    /// Sets the width and height. `1p5`.
    #[inline(always)]
    fn size_1p5(self) -> Self { self.op(Op::Width(Length::Px(6.0))).op(Op::Height(Length::Px(6.0))) }
    /// Sets the width and height. `2`.
    #[inline(always)]
    fn size_2(self) -> Self { self.op(Op::Width(Length::Px(8.0))).op(Op::Height(Length::Px(8.0))) }
    /// Sets the width and height. `2p5`.
    #[inline(always)]
    fn size_2p5(self) -> Self { self.op(Op::Width(Length::Px(10.0))).op(Op::Height(Length::Px(10.0))) }
    /// Sets the width and height. `3`.
    #[inline(always)]
    fn size_3(self) -> Self { self.op(Op::Width(Length::Px(12.0))).op(Op::Height(Length::Px(12.0))) }
    /// Sets the width and height. `3p5`.
    #[inline(always)]
    fn size_3p5(self) -> Self { self.op(Op::Width(Length::Px(14.0))).op(Op::Height(Length::Px(14.0))) }
    /// Sets the width and height. `4`.
    #[inline(always)]
    fn size_4(self) -> Self { self.op(Op::Width(Length::Px(16.0))).op(Op::Height(Length::Px(16.0))) }
    /// Sets the width and height. `5`.
    #[inline(always)]
    fn size_5(self) -> Self { self.op(Op::Width(Length::Px(20.0))).op(Op::Height(Length::Px(20.0))) }
    /// Sets the width and height. `6`.
    #[inline(always)]
    fn size_6(self) -> Self { self.op(Op::Width(Length::Px(24.0))).op(Op::Height(Length::Px(24.0))) }
    /// Sets the width and height. `7`.
    #[inline(always)]
    fn size_7(self) -> Self { self.op(Op::Width(Length::Px(28.0))).op(Op::Height(Length::Px(28.0))) }
    /// Sets the width and height. `8`.
    #[inline(always)]
    fn size_8(self) -> Self { self.op(Op::Width(Length::Px(32.0))).op(Op::Height(Length::Px(32.0))) }
    /// Sets the width and height. `9`.
    #[inline(always)]
    fn size_9(self) -> Self { self.op(Op::Width(Length::Px(36.0))).op(Op::Height(Length::Px(36.0))) }
    /// Sets the width and height. `10`.
    #[inline(always)]
    fn size_10(self) -> Self { self.op(Op::Width(Length::Px(40.0))).op(Op::Height(Length::Px(40.0))) }
    /// Sets the width and height. `11`.
    #[inline(always)]
    fn size_11(self) -> Self { self.op(Op::Width(Length::Px(44.0))).op(Op::Height(Length::Px(44.0))) }
    /// Sets the width and height. `12`.
    #[inline(always)]
    fn size_12(self) -> Self { self.op(Op::Width(Length::Px(48.0))).op(Op::Height(Length::Px(48.0))) }
    /// Sets the width and height. `16`.
    #[inline(always)]
    fn size_16(self) -> Self { self.op(Op::Width(Length::Px(64.0))).op(Op::Height(Length::Px(64.0))) }
    /// Sets the width and height. `20`.
    #[inline(always)]
    fn size_20(self) -> Self { self.op(Op::Width(Length::Px(80.0))).op(Op::Height(Length::Px(80.0))) }
    /// Sets the width and height. `24`.
    #[inline(always)]
    fn size_24(self) -> Self { self.op(Op::Width(Length::Px(96.0))).op(Op::Height(Length::Px(96.0))) }
    /// Sets the width and height. `32`.
    #[inline(always)]
    fn size_32(self) -> Self { self.op(Op::Width(Length::Px(128.0))).op(Op::Height(Length::Px(128.0))) }
    /// Sets the width and height. `40`.
    #[inline(always)]
    fn size_40(self) -> Self { self.op(Op::Width(Length::Px(160.0))).op(Op::Height(Length::Px(160.0))) }
    /// Sets the width and height. `48`.
    #[inline(always)]
    fn size_48(self) -> Self { self.op(Op::Width(Length::Px(192.0))).op(Op::Height(Length::Px(192.0))) }
    /// Sets the width and height. `56`.
    #[inline(always)]
    fn size_56(self) -> Self { self.op(Op::Width(Length::Px(224.0))).op(Op::Height(Length::Px(224.0))) }
    /// Sets the width and height. `64`.
    #[inline(always)]
    fn size_64(self) -> Self { self.op(Op::Width(Length::Px(256.0))).op(Op::Height(Length::Px(256.0))) }
    /// Sets the width and height. `72`.
    #[inline(always)]
    fn size_72(self) -> Self { self.op(Op::Width(Length::Px(288.0))).op(Op::Height(Length::Px(288.0))) }
    /// Sets the width and height. `80`.
    #[inline(always)]
    fn size_80(self) -> Self { self.op(Op::Width(Length::Px(320.0))).op(Op::Height(Length::Px(320.0))) }
    /// Sets the width and height. `96`.
    #[inline(always)]
    fn size_96(self) -> Self { self.op(Op::Width(Length::Px(384.0))).op(Op::Height(Length::Px(384.0))) }
    /// Sets the width and height. `112`.
    #[inline(always)]
    fn size_112(self) -> Self { self.op(Op::Width(Length::Px(448.0))).op(Op::Height(Length::Px(448.0))) }
    /// Sets the width and height. `128`.
    #[inline(always)]
    fn size_128(self) -> Self { self.op(Op::Width(Length::Px(512.0))).op(Op::Height(Length::Px(512.0))) }
    /// Sets the width and height. `auto`.
    #[inline(always)]
    fn size_auto(self) -> Self { self.op(Op::Width(Length::Auto)).op(Op::Height(Length::Auto)) }
    /// Sets the width and height. `px`.
    #[inline(always)]
    fn size_px(self) -> Self { self.op(Op::Width(Length::Px(1.0))).op(Op::Height(Length::Px(1.0))) }
    /// Sets the width and height. `full`.
    #[inline(always)]
    fn size_full(self) -> Self { self.op(Op::Width(Length::Frac(1.0))).op(Op::Height(Length::Frac(1.0))) }
    /// Sets the width and height. `1_2`.
    #[inline(always)]
    fn size_1_2(self) -> Self { self.op(Op::Width(Length::Frac(0.5))).op(Op::Height(Length::Frac(0.5))) }
    /// Sets the width and height. `1_3`.
    #[inline(always)]
    fn size_1_3(self) -> Self { self.op(Op::Width(Length::Frac(0.3333333333333333))).op(Op::Height(Length::Frac(0.3333333333333333))) }
    /// Sets the width and height. `2_3`.
    #[inline(always)]
    fn size_2_3(self) -> Self { self.op(Op::Width(Length::Frac(0.6666666666666666))).op(Op::Height(Length::Frac(0.6666666666666666))) }
    /// Sets the width and height. `1_4`.
    #[inline(always)]
    fn size_1_4(self) -> Self { self.op(Op::Width(Length::Frac(0.25))).op(Op::Height(Length::Frac(0.25))) }
    /// Sets the width and height. `2_4`.
    #[inline(always)]
    fn size_2_4(self) -> Self { self.op(Op::Width(Length::Frac(0.5))).op(Op::Height(Length::Frac(0.5))) }
    /// Sets the width and height. `3_4`.
    #[inline(always)]
    fn size_3_4(self) -> Self { self.op(Op::Width(Length::Frac(0.75))).op(Op::Height(Length::Frac(0.75))) }
    /// Sets the width and height. `1_5`.
    #[inline(always)]
    fn size_1_5(self) -> Self { self.op(Op::Width(Length::Frac(0.2))).op(Op::Height(Length::Frac(0.2))) }
    /// Sets the width and height. `2_5`.
    #[inline(always)]
    fn size_2_5(self) -> Self { self.op(Op::Width(Length::Frac(0.4))).op(Op::Height(Length::Frac(0.4))) }
    /// Sets the width and height. `3_5`.
    #[inline(always)]
    fn size_3_5(self) -> Self { self.op(Op::Width(Length::Frac(0.6))).op(Op::Height(Length::Frac(0.6))) }
    /// Sets the width and height. `4_5`.
    #[inline(always)]
    fn size_4_5(self) -> Self { self.op(Op::Width(Length::Frac(0.8))).op(Op::Height(Length::Frac(0.8))) }
    /// Sets the width and height. `1_6`.
    #[inline(always)]
    fn size_1_6(self) -> Self { self.op(Op::Width(Length::Frac(0.16666666666666666))).op(Op::Height(Length::Frac(0.16666666666666666))) }
    /// Sets the width and height. `5_6`.
    #[inline(always)]
    fn size_5_6(self) -> Self { self.op(Op::Width(Length::Frac(0.8333333333333334))).op(Op::Height(Length::Frac(0.8333333333333334))) }
    /// Sets the width and height. `1_12`.
    #[inline(always)]
    fn size_1_12(self) -> Self { self.op(Op::Width(Length::Frac(0.08333333333333333))).op(Op::Height(Length::Frac(0.08333333333333333))) }
    /// Sets the width and height.
    #[inline(always)]
    fn size(self, length: Length) -> Self { self.op(Op::Width(length)).op(Op::Height(length)) }
    /// Sets the minimum width. `0`.
    #[inline(always)]
    fn min_w_0(self) -> Self { self.op(Op::MinW(Some(Length::Px(0.0)))) }
    /// Sets the minimum width. `0p5`.
    #[inline(always)]
    fn min_w_0p5(self) -> Self { self.op(Op::MinW(Some(Length::Px(2.0)))) }
    /// Sets the minimum width. `1`.
    #[inline(always)]
    fn min_w_1(self) -> Self { self.op(Op::MinW(Some(Length::Px(4.0)))) }
    /// Sets the minimum width. `1p5`.
    #[inline(always)]
    fn min_w_1p5(self) -> Self { self.op(Op::MinW(Some(Length::Px(6.0)))) }
    /// Sets the minimum width. `2`.
    #[inline(always)]
    fn min_w_2(self) -> Self { self.op(Op::MinW(Some(Length::Px(8.0)))) }
    /// Sets the minimum width. `2p5`.
    #[inline(always)]
    fn min_w_2p5(self) -> Self { self.op(Op::MinW(Some(Length::Px(10.0)))) }
    /// Sets the minimum width. `3`.
    #[inline(always)]
    fn min_w_3(self) -> Self { self.op(Op::MinW(Some(Length::Px(12.0)))) }
    /// Sets the minimum width. `3p5`.
    #[inline(always)]
    fn min_w_3p5(self) -> Self { self.op(Op::MinW(Some(Length::Px(14.0)))) }
    /// Sets the minimum width. `4`.
    #[inline(always)]
    fn min_w_4(self) -> Self { self.op(Op::MinW(Some(Length::Px(16.0)))) }
    /// Sets the minimum width. `5`.
    #[inline(always)]
    fn min_w_5(self) -> Self { self.op(Op::MinW(Some(Length::Px(20.0)))) }
    /// Sets the minimum width. `6`.
    #[inline(always)]
    fn min_w_6(self) -> Self { self.op(Op::MinW(Some(Length::Px(24.0)))) }
    /// Sets the minimum width. `7`.
    #[inline(always)]
    fn min_w_7(self) -> Self { self.op(Op::MinW(Some(Length::Px(28.0)))) }
    /// Sets the minimum width. `8`.
    #[inline(always)]
    fn min_w_8(self) -> Self { self.op(Op::MinW(Some(Length::Px(32.0)))) }
    /// Sets the minimum width. `9`.
    #[inline(always)]
    fn min_w_9(self) -> Self { self.op(Op::MinW(Some(Length::Px(36.0)))) }
    /// Sets the minimum width. `10`.
    #[inline(always)]
    fn min_w_10(self) -> Self { self.op(Op::MinW(Some(Length::Px(40.0)))) }
    /// Sets the minimum width. `11`.
    #[inline(always)]
    fn min_w_11(self) -> Self { self.op(Op::MinW(Some(Length::Px(44.0)))) }
    /// Sets the minimum width. `12`.
    #[inline(always)]
    fn min_w_12(self) -> Self { self.op(Op::MinW(Some(Length::Px(48.0)))) }
    /// Sets the minimum width. `16`.
    #[inline(always)]
    fn min_w_16(self) -> Self { self.op(Op::MinW(Some(Length::Px(64.0)))) }
    /// Sets the minimum width. `20`.
    #[inline(always)]
    fn min_w_20(self) -> Self { self.op(Op::MinW(Some(Length::Px(80.0)))) }
    /// Sets the minimum width. `24`.
    #[inline(always)]
    fn min_w_24(self) -> Self { self.op(Op::MinW(Some(Length::Px(96.0)))) }
    /// Sets the minimum width. `32`.
    #[inline(always)]
    fn min_w_32(self) -> Self { self.op(Op::MinW(Some(Length::Px(128.0)))) }
    /// Sets the minimum width. `40`.
    #[inline(always)]
    fn min_w_40(self) -> Self { self.op(Op::MinW(Some(Length::Px(160.0)))) }
    /// Sets the minimum width. `48`.
    #[inline(always)]
    fn min_w_48(self) -> Self { self.op(Op::MinW(Some(Length::Px(192.0)))) }
    /// Sets the minimum width. `56`.
    #[inline(always)]
    fn min_w_56(self) -> Self { self.op(Op::MinW(Some(Length::Px(224.0)))) }
    /// Sets the minimum width. `64`.
    #[inline(always)]
    fn min_w_64(self) -> Self { self.op(Op::MinW(Some(Length::Px(256.0)))) }
    /// Sets the minimum width. `72`.
    #[inline(always)]
    fn min_w_72(self) -> Self { self.op(Op::MinW(Some(Length::Px(288.0)))) }
    /// Sets the minimum width. `80`.
    #[inline(always)]
    fn min_w_80(self) -> Self { self.op(Op::MinW(Some(Length::Px(320.0)))) }
    /// Sets the minimum width. `96`.
    #[inline(always)]
    fn min_w_96(self) -> Self { self.op(Op::MinW(Some(Length::Px(384.0)))) }
    /// Sets the minimum width. `112`.
    #[inline(always)]
    fn min_w_112(self) -> Self { self.op(Op::MinW(Some(Length::Px(448.0)))) }
    /// Sets the minimum width. `128`.
    #[inline(always)]
    fn min_w_128(self) -> Self { self.op(Op::MinW(Some(Length::Px(512.0)))) }
    /// Sets the minimum width. `auto`.
    #[inline(always)]
    fn min_w_auto(self) -> Self { self.op(Op::MinW(Some(Length::Auto))) }
    /// Sets the minimum width. `px`.
    #[inline(always)]
    fn min_w_px(self) -> Self { self.op(Op::MinW(Some(Length::Px(1.0)))) }
    /// Sets the minimum width. `full`.
    #[inline(always)]
    fn min_w_full(self) -> Self { self.op(Op::MinW(Some(Length::Frac(1.0)))) }
    /// Sets the minimum width. `1_2`.
    #[inline(always)]
    fn min_w_1_2(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.5)))) }
    /// Sets the minimum width. `1_3`.
    #[inline(always)]
    fn min_w_1_3(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.3333333333333333)))) }
    /// Sets the minimum width. `2_3`.
    #[inline(always)]
    fn min_w_2_3(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.6666666666666666)))) }
    /// Sets the minimum width. `1_4`.
    #[inline(always)]
    fn min_w_1_4(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.25)))) }
    /// Sets the minimum width. `2_4`.
    #[inline(always)]
    fn min_w_2_4(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.5)))) }
    /// Sets the minimum width. `3_4`.
    #[inline(always)]
    fn min_w_3_4(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.75)))) }
    /// Sets the minimum width. `1_5`.
    #[inline(always)]
    fn min_w_1_5(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.2)))) }
    /// Sets the minimum width. `2_5`.
    #[inline(always)]
    fn min_w_2_5(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.4)))) }
    /// Sets the minimum width. `3_5`.
    #[inline(always)]
    fn min_w_3_5(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.6)))) }
    /// Sets the minimum width. `4_5`.
    #[inline(always)]
    fn min_w_4_5(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.8)))) }
    /// Sets the minimum width. `1_6`.
    #[inline(always)]
    fn min_w_1_6(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.16666666666666666)))) }
    /// Sets the minimum width. `5_6`.
    #[inline(always)]
    fn min_w_5_6(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.8333333333333334)))) }
    /// Sets the minimum width. `1_12`.
    #[inline(always)]
    fn min_w_1_12(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.08333333333333333)))) }
    /// Sets the minimum width.
    #[inline(always)]
    fn min_w(self, length: Length) -> Self { self.op(Op::MinW(Some(length))) }
    /// Sets the minimum height. `0`.
    #[inline(always)]
    fn min_h_0(self) -> Self { self.op(Op::MinH(Some(Length::Px(0.0)))) }
    /// Sets the minimum height. `0p5`.
    #[inline(always)]
    fn min_h_0p5(self) -> Self { self.op(Op::MinH(Some(Length::Px(2.0)))) }
    /// Sets the minimum height. `1`.
    #[inline(always)]
    fn min_h_1(self) -> Self { self.op(Op::MinH(Some(Length::Px(4.0)))) }
    /// Sets the minimum height. `1p5`.
    #[inline(always)]
    fn min_h_1p5(self) -> Self { self.op(Op::MinH(Some(Length::Px(6.0)))) }
    /// Sets the minimum height. `2`.
    #[inline(always)]
    fn min_h_2(self) -> Self { self.op(Op::MinH(Some(Length::Px(8.0)))) }
    /// Sets the minimum height. `2p5`.
    #[inline(always)]
    fn min_h_2p5(self) -> Self { self.op(Op::MinH(Some(Length::Px(10.0)))) }
    /// Sets the minimum height. `3`.
    #[inline(always)]
    fn min_h_3(self) -> Self { self.op(Op::MinH(Some(Length::Px(12.0)))) }
    /// Sets the minimum height. `3p5`.
    #[inline(always)]
    fn min_h_3p5(self) -> Self { self.op(Op::MinH(Some(Length::Px(14.0)))) }
    /// Sets the minimum height. `4`.
    #[inline(always)]
    fn min_h_4(self) -> Self { self.op(Op::MinH(Some(Length::Px(16.0)))) }
    /// Sets the minimum height. `5`.
    #[inline(always)]
    fn min_h_5(self) -> Self { self.op(Op::MinH(Some(Length::Px(20.0)))) }
    /// Sets the minimum height. `6`.
    #[inline(always)]
    fn min_h_6(self) -> Self { self.op(Op::MinH(Some(Length::Px(24.0)))) }
    /// Sets the minimum height. `7`.
    #[inline(always)]
    fn min_h_7(self) -> Self { self.op(Op::MinH(Some(Length::Px(28.0)))) }
    /// Sets the minimum height. `8`.
    #[inline(always)]
    fn min_h_8(self) -> Self { self.op(Op::MinH(Some(Length::Px(32.0)))) }
    /// Sets the minimum height. `9`.
    #[inline(always)]
    fn min_h_9(self) -> Self { self.op(Op::MinH(Some(Length::Px(36.0)))) }
    /// Sets the minimum height. `10`.
    #[inline(always)]
    fn min_h_10(self) -> Self { self.op(Op::MinH(Some(Length::Px(40.0)))) }
    /// Sets the minimum height. `11`.
    #[inline(always)]
    fn min_h_11(self) -> Self { self.op(Op::MinH(Some(Length::Px(44.0)))) }
    /// Sets the minimum height. `12`.
    #[inline(always)]
    fn min_h_12(self) -> Self { self.op(Op::MinH(Some(Length::Px(48.0)))) }
    /// Sets the minimum height. `16`.
    #[inline(always)]
    fn min_h_16(self) -> Self { self.op(Op::MinH(Some(Length::Px(64.0)))) }
    /// Sets the minimum height. `20`.
    #[inline(always)]
    fn min_h_20(self) -> Self { self.op(Op::MinH(Some(Length::Px(80.0)))) }
    /// Sets the minimum height. `24`.
    #[inline(always)]
    fn min_h_24(self) -> Self { self.op(Op::MinH(Some(Length::Px(96.0)))) }
    /// Sets the minimum height. `32`.
    #[inline(always)]
    fn min_h_32(self) -> Self { self.op(Op::MinH(Some(Length::Px(128.0)))) }
    /// Sets the minimum height. `40`.
    #[inline(always)]
    fn min_h_40(self) -> Self { self.op(Op::MinH(Some(Length::Px(160.0)))) }
    /// Sets the minimum height. `48`.
    #[inline(always)]
    fn min_h_48(self) -> Self { self.op(Op::MinH(Some(Length::Px(192.0)))) }
    /// Sets the minimum height. `56`.
    #[inline(always)]
    fn min_h_56(self) -> Self { self.op(Op::MinH(Some(Length::Px(224.0)))) }
    /// Sets the minimum height. `64`.
    #[inline(always)]
    fn min_h_64(self) -> Self { self.op(Op::MinH(Some(Length::Px(256.0)))) }
    /// Sets the minimum height. `72`.
    #[inline(always)]
    fn min_h_72(self) -> Self { self.op(Op::MinH(Some(Length::Px(288.0)))) }
    /// Sets the minimum height. `80`.
    #[inline(always)]
    fn min_h_80(self) -> Self { self.op(Op::MinH(Some(Length::Px(320.0)))) }
    /// Sets the minimum height. `96`.
    #[inline(always)]
    fn min_h_96(self) -> Self { self.op(Op::MinH(Some(Length::Px(384.0)))) }
    /// Sets the minimum height. `112`.
    #[inline(always)]
    fn min_h_112(self) -> Self { self.op(Op::MinH(Some(Length::Px(448.0)))) }
    /// Sets the minimum height. `128`.
    #[inline(always)]
    fn min_h_128(self) -> Self { self.op(Op::MinH(Some(Length::Px(512.0)))) }
    /// Sets the minimum height. `auto`.
    #[inline(always)]
    fn min_h_auto(self) -> Self { self.op(Op::MinH(Some(Length::Auto))) }
    /// Sets the minimum height. `px`.
    #[inline(always)]
    fn min_h_px(self) -> Self { self.op(Op::MinH(Some(Length::Px(1.0)))) }
    /// Sets the minimum height. `full`.
    #[inline(always)]
    fn min_h_full(self) -> Self { self.op(Op::MinH(Some(Length::Frac(1.0)))) }
    /// Sets the minimum height. `1_2`.
    #[inline(always)]
    fn min_h_1_2(self) -> Self { self.op(Op::MinH(Some(Length::Frac(0.5)))) }
    /// Sets the minimum height. `1_3`.
    #[inline(always)]
    fn min_h_1_3(self) -> Self { self.op(Op::MinH(Some(Length::Frac(0.3333333333333333)))) }
    /// Sets the minimum height. `2_3`.
    #[inline(always)]
    fn min_h_2_3(self) -> Self { self.op(Op::MinH(Some(Length::Frac(0.6666666666666666)))) }
    /// Sets the minimum height. `1_4`.
    #[inline(always)]
    fn min_h_1_4(self) -> Self { self.op(Op::MinH(Some(Length::Frac(0.25)))) }
    /// Sets the minimum height. `2_4`.
    #[inline(always)]
    fn min_h_2_4(self) -> Self { self.op(Op::MinH(Some(Length::Frac(0.5)))) }
    /// Sets the minimum height. `3_4`.
    #[inline(always)]
    fn min_h_3_4(self) -> Self { self.op(Op::MinH(Some(Length::Frac(0.75)))) }
    /// Sets the minimum height. `1_5`.
    #[inline(always)]
    fn min_h_1_5(self) -> Self { self.op(Op::MinH(Some(Length::Frac(0.2)))) }
    /// Sets the minimum height. `2_5`.
    #[inline(always)]
    fn min_h_2_5(self) -> Self { self.op(Op::MinH(Some(Length::Frac(0.4)))) }
    /// Sets the minimum height. `3_5`.
    #[inline(always)]
    fn min_h_3_5(self) -> Self { self.op(Op::MinH(Some(Length::Frac(0.6)))) }
    /// Sets the minimum height. `4_5`.
    #[inline(always)]
    fn min_h_4_5(self) -> Self { self.op(Op::MinH(Some(Length::Frac(0.8)))) }
    /// Sets the minimum height. `1_6`.
    #[inline(always)]
    fn min_h_1_6(self) -> Self { self.op(Op::MinH(Some(Length::Frac(0.16666666666666666)))) }
    /// Sets the minimum height. `5_6`.
    #[inline(always)]
    fn min_h_5_6(self) -> Self { self.op(Op::MinH(Some(Length::Frac(0.8333333333333334)))) }
    /// Sets the minimum height. `1_12`.
    #[inline(always)]
    fn min_h_1_12(self) -> Self { self.op(Op::MinH(Some(Length::Frac(0.08333333333333333)))) }
    /// Sets the minimum height.
    #[inline(always)]
    fn min_h(self, length: Length) -> Self { self.op(Op::MinH(Some(length))) }
    /// Sets the minimum width and height. `0`.
    #[inline(always)]
    fn min_size_0(self) -> Self { self.op(Op::MinW(Some(Length::Px(0.0)))).op(Op::MinH(Some(Length::Px(0.0)))) }
    /// Sets the minimum width and height. `0p5`.
    #[inline(always)]
    fn min_size_0p5(self) -> Self { self.op(Op::MinW(Some(Length::Px(2.0)))).op(Op::MinH(Some(Length::Px(2.0)))) }
    /// Sets the minimum width and height. `1`.
    #[inline(always)]
    fn min_size_1(self) -> Self { self.op(Op::MinW(Some(Length::Px(4.0)))).op(Op::MinH(Some(Length::Px(4.0)))) }
    /// Sets the minimum width and height. `1p5`.
    #[inline(always)]
    fn min_size_1p5(self) -> Self { self.op(Op::MinW(Some(Length::Px(6.0)))).op(Op::MinH(Some(Length::Px(6.0)))) }
    /// Sets the minimum width and height. `2`.
    #[inline(always)]
    fn min_size_2(self) -> Self { self.op(Op::MinW(Some(Length::Px(8.0)))).op(Op::MinH(Some(Length::Px(8.0)))) }
    /// Sets the minimum width and height. `2p5`.
    #[inline(always)]
    fn min_size_2p5(self) -> Self { self.op(Op::MinW(Some(Length::Px(10.0)))).op(Op::MinH(Some(Length::Px(10.0)))) }
    /// Sets the minimum width and height. `3`.
    #[inline(always)]
    fn min_size_3(self) -> Self { self.op(Op::MinW(Some(Length::Px(12.0)))).op(Op::MinH(Some(Length::Px(12.0)))) }
    /// Sets the minimum width and height. `3p5`.
    #[inline(always)]
    fn min_size_3p5(self) -> Self { self.op(Op::MinW(Some(Length::Px(14.0)))).op(Op::MinH(Some(Length::Px(14.0)))) }
    /// Sets the minimum width and height. `4`.
    #[inline(always)]
    fn min_size_4(self) -> Self { self.op(Op::MinW(Some(Length::Px(16.0)))).op(Op::MinH(Some(Length::Px(16.0)))) }
    /// Sets the minimum width and height. `5`.
    #[inline(always)]
    fn min_size_5(self) -> Self { self.op(Op::MinW(Some(Length::Px(20.0)))).op(Op::MinH(Some(Length::Px(20.0)))) }
    /// Sets the minimum width and height. `6`.
    #[inline(always)]
    fn min_size_6(self) -> Self { self.op(Op::MinW(Some(Length::Px(24.0)))).op(Op::MinH(Some(Length::Px(24.0)))) }
    /// Sets the minimum width and height. `7`.
    #[inline(always)]
    fn min_size_7(self) -> Self { self.op(Op::MinW(Some(Length::Px(28.0)))).op(Op::MinH(Some(Length::Px(28.0)))) }
    /// Sets the minimum width and height. `8`.
    #[inline(always)]
    fn min_size_8(self) -> Self { self.op(Op::MinW(Some(Length::Px(32.0)))).op(Op::MinH(Some(Length::Px(32.0)))) }
    /// Sets the minimum width and height. `9`.
    #[inline(always)]
    fn min_size_9(self) -> Self { self.op(Op::MinW(Some(Length::Px(36.0)))).op(Op::MinH(Some(Length::Px(36.0)))) }
    /// Sets the minimum width and height. `10`.
    #[inline(always)]
    fn min_size_10(self) -> Self { self.op(Op::MinW(Some(Length::Px(40.0)))).op(Op::MinH(Some(Length::Px(40.0)))) }
    /// Sets the minimum width and height. `11`.
    #[inline(always)]
    fn min_size_11(self) -> Self { self.op(Op::MinW(Some(Length::Px(44.0)))).op(Op::MinH(Some(Length::Px(44.0)))) }
    /// Sets the minimum width and height. `12`.
    #[inline(always)]
    fn min_size_12(self) -> Self { self.op(Op::MinW(Some(Length::Px(48.0)))).op(Op::MinH(Some(Length::Px(48.0)))) }
    /// Sets the minimum width and height. `16`.
    #[inline(always)]
    fn min_size_16(self) -> Self { self.op(Op::MinW(Some(Length::Px(64.0)))).op(Op::MinH(Some(Length::Px(64.0)))) }
    /// Sets the minimum width and height. `20`.
    #[inline(always)]
    fn min_size_20(self) -> Self { self.op(Op::MinW(Some(Length::Px(80.0)))).op(Op::MinH(Some(Length::Px(80.0)))) }
    /// Sets the minimum width and height. `24`.
    #[inline(always)]
    fn min_size_24(self) -> Self { self.op(Op::MinW(Some(Length::Px(96.0)))).op(Op::MinH(Some(Length::Px(96.0)))) }
    /// Sets the minimum width and height. `32`.
    #[inline(always)]
    fn min_size_32(self) -> Self { self.op(Op::MinW(Some(Length::Px(128.0)))).op(Op::MinH(Some(Length::Px(128.0)))) }
    /// Sets the minimum width and height. `40`.
    #[inline(always)]
    fn min_size_40(self) -> Self { self.op(Op::MinW(Some(Length::Px(160.0)))).op(Op::MinH(Some(Length::Px(160.0)))) }
    /// Sets the minimum width and height. `48`.
    #[inline(always)]
    fn min_size_48(self) -> Self { self.op(Op::MinW(Some(Length::Px(192.0)))).op(Op::MinH(Some(Length::Px(192.0)))) }
    /// Sets the minimum width and height. `56`.
    #[inline(always)]
    fn min_size_56(self) -> Self { self.op(Op::MinW(Some(Length::Px(224.0)))).op(Op::MinH(Some(Length::Px(224.0)))) }
    /// Sets the minimum width and height. `64`.
    #[inline(always)]
    fn min_size_64(self) -> Self { self.op(Op::MinW(Some(Length::Px(256.0)))).op(Op::MinH(Some(Length::Px(256.0)))) }
    /// Sets the minimum width and height. `72`.
    #[inline(always)]
    fn min_size_72(self) -> Self { self.op(Op::MinW(Some(Length::Px(288.0)))).op(Op::MinH(Some(Length::Px(288.0)))) }
    /// Sets the minimum width and height. `80`.
    #[inline(always)]
    fn min_size_80(self) -> Self { self.op(Op::MinW(Some(Length::Px(320.0)))).op(Op::MinH(Some(Length::Px(320.0)))) }
    /// Sets the minimum width and height. `96`.
    #[inline(always)]
    fn min_size_96(self) -> Self { self.op(Op::MinW(Some(Length::Px(384.0)))).op(Op::MinH(Some(Length::Px(384.0)))) }
    /// Sets the minimum width and height. `112`.
    #[inline(always)]
    fn min_size_112(self) -> Self { self.op(Op::MinW(Some(Length::Px(448.0)))).op(Op::MinH(Some(Length::Px(448.0)))) }
    /// Sets the minimum width and height. `128`.
    #[inline(always)]
    fn min_size_128(self) -> Self { self.op(Op::MinW(Some(Length::Px(512.0)))).op(Op::MinH(Some(Length::Px(512.0)))) }
    /// Sets the minimum width and height. `auto`.
    #[inline(always)]
    fn min_size_auto(self) -> Self { self.op(Op::MinW(Some(Length::Auto))).op(Op::MinH(Some(Length::Auto))) }
    /// Sets the minimum width and height. `px`.
    #[inline(always)]
    fn min_size_px(self) -> Self { self.op(Op::MinW(Some(Length::Px(1.0)))).op(Op::MinH(Some(Length::Px(1.0)))) }
    /// Sets the minimum width and height. `full`.
    #[inline(always)]
    fn min_size_full(self) -> Self { self.op(Op::MinW(Some(Length::Frac(1.0)))).op(Op::MinH(Some(Length::Frac(1.0)))) }
    /// Sets the minimum width and height. `1_2`.
    #[inline(always)]
    fn min_size_1_2(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.5)))).op(Op::MinH(Some(Length::Frac(0.5)))) }
    /// Sets the minimum width and height. `1_3`.
    #[inline(always)]
    fn min_size_1_3(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.3333333333333333)))).op(Op::MinH(Some(Length::Frac(0.3333333333333333)))) }
    /// Sets the minimum width and height. `2_3`.
    #[inline(always)]
    fn min_size_2_3(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.6666666666666666)))).op(Op::MinH(Some(Length::Frac(0.6666666666666666)))) }
    /// Sets the minimum width and height. `1_4`.
    #[inline(always)]
    fn min_size_1_4(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.25)))).op(Op::MinH(Some(Length::Frac(0.25)))) }
    /// Sets the minimum width and height. `2_4`.
    #[inline(always)]
    fn min_size_2_4(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.5)))).op(Op::MinH(Some(Length::Frac(0.5)))) }
    /// Sets the minimum width and height. `3_4`.
    #[inline(always)]
    fn min_size_3_4(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.75)))).op(Op::MinH(Some(Length::Frac(0.75)))) }
    /// Sets the minimum width and height. `1_5`.
    #[inline(always)]
    fn min_size_1_5(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.2)))).op(Op::MinH(Some(Length::Frac(0.2)))) }
    /// Sets the minimum width and height. `2_5`.
    #[inline(always)]
    fn min_size_2_5(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.4)))).op(Op::MinH(Some(Length::Frac(0.4)))) }
    /// Sets the minimum width and height. `3_5`.
    #[inline(always)]
    fn min_size_3_5(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.6)))).op(Op::MinH(Some(Length::Frac(0.6)))) }
    /// Sets the minimum width and height. `4_5`.
    #[inline(always)]
    fn min_size_4_5(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.8)))).op(Op::MinH(Some(Length::Frac(0.8)))) }
    /// Sets the minimum width and height. `1_6`.
    #[inline(always)]
    fn min_size_1_6(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.16666666666666666)))).op(Op::MinH(Some(Length::Frac(0.16666666666666666)))) }
    /// Sets the minimum width and height. `5_6`.
    #[inline(always)]
    fn min_size_5_6(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.8333333333333334)))).op(Op::MinH(Some(Length::Frac(0.8333333333333334)))) }
    /// Sets the minimum width and height. `1_12`.
    #[inline(always)]
    fn min_size_1_12(self) -> Self { self.op(Op::MinW(Some(Length::Frac(0.08333333333333333)))).op(Op::MinH(Some(Length::Frac(0.08333333333333333)))) }
    /// Sets the minimum width and height.
    #[inline(always)]
    fn min_size(self, length: Length) -> Self { self.op(Op::MinW(Some(length))).op(Op::MinH(Some(length))) }
    /// Sets the maximum width. `0`.
    #[inline(always)]
    fn max_w_0(self) -> Self { self.op(Op::MaxW(Some(Length::Px(0.0)))) }
    /// Sets the maximum width. `0p5`.
    #[inline(always)]
    fn max_w_0p5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(2.0)))) }
    /// Sets the maximum width. `1`.
    #[inline(always)]
    fn max_w_1(self) -> Self { self.op(Op::MaxW(Some(Length::Px(4.0)))) }
    /// Sets the maximum width. `1p5`.
    #[inline(always)]
    fn max_w_1p5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(6.0)))) }
    /// Sets the maximum width. `2`.
    #[inline(always)]
    fn max_w_2(self) -> Self { self.op(Op::MaxW(Some(Length::Px(8.0)))) }
    /// Sets the maximum width. `2p5`.
    #[inline(always)]
    fn max_w_2p5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(10.0)))) }
    /// Sets the maximum width. `3`.
    #[inline(always)]
    fn max_w_3(self) -> Self { self.op(Op::MaxW(Some(Length::Px(12.0)))) }
    /// Sets the maximum width. `3p5`.
    #[inline(always)]
    fn max_w_3p5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(14.0)))) }
    /// Sets the maximum width. `4`.
    #[inline(always)]
    fn max_w_4(self) -> Self { self.op(Op::MaxW(Some(Length::Px(16.0)))) }
    /// Sets the maximum width. `5`.
    #[inline(always)]
    fn max_w_5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(20.0)))) }
    /// Sets the maximum width. `6`.
    #[inline(always)]
    fn max_w_6(self) -> Self { self.op(Op::MaxW(Some(Length::Px(24.0)))) }
    /// Sets the maximum width. `7`.
    #[inline(always)]
    fn max_w_7(self) -> Self { self.op(Op::MaxW(Some(Length::Px(28.0)))) }
    /// Sets the maximum width. `8`.
    #[inline(always)]
    fn max_w_8(self) -> Self { self.op(Op::MaxW(Some(Length::Px(32.0)))) }
    /// Sets the maximum width. `9`.
    #[inline(always)]
    fn max_w_9(self) -> Self { self.op(Op::MaxW(Some(Length::Px(36.0)))) }
    /// Sets the maximum width. `10`.
    #[inline(always)]
    fn max_w_10(self) -> Self { self.op(Op::MaxW(Some(Length::Px(40.0)))) }
    /// Sets the maximum width. `11`.
    #[inline(always)]
    fn max_w_11(self) -> Self { self.op(Op::MaxW(Some(Length::Px(44.0)))) }
    /// Sets the maximum width. `12`.
    #[inline(always)]
    fn max_w_12(self) -> Self { self.op(Op::MaxW(Some(Length::Px(48.0)))) }
    /// Sets the maximum width. `16`.
    #[inline(always)]
    fn max_w_16(self) -> Self { self.op(Op::MaxW(Some(Length::Px(64.0)))) }
    /// Sets the maximum width. `20`.
    #[inline(always)]
    fn max_w_20(self) -> Self { self.op(Op::MaxW(Some(Length::Px(80.0)))) }
    /// Sets the maximum width. `24`.
    #[inline(always)]
    fn max_w_24(self) -> Self { self.op(Op::MaxW(Some(Length::Px(96.0)))) }
    /// Sets the maximum width. `32`.
    #[inline(always)]
    fn max_w_32(self) -> Self { self.op(Op::MaxW(Some(Length::Px(128.0)))) }
    /// Sets the maximum width. `40`.
    #[inline(always)]
    fn max_w_40(self) -> Self { self.op(Op::MaxW(Some(Length::Px(160.0)))) }
    /// Sets the maximum width. `48`.
    #[inline(always)]
    fn max_w_48(self) -> Self { self.op(Op::MaxW(Some(Length::Px(192.0)))) }
    /// Sets the maximum width. `56`.
    #[inline(always)]
    fn max_w_56(self) -> Self { self.op(Op::MaxW(Some(Length::Px(224.0)))) }
    /// Sets the maximum width. `64`.
    #[inline(always)]
    fn max_w_64(self) -> Self { self.op(Op::MaxW(Some(Length::Px(256.0)))) }
    /// Sets the maximum width. `72`.
    #[inline(always)]
    fn max_w_72(self) -> Self { self.op(Op::MaxW(Some(Length::Px(288.0)))) }
    /// Sets the maximum width. `80`.
    #[inline(always)]
    fn max_w_80(self) -> Self { self.op(Op::MaxW(Some(Length::Px(320.0)))) }
    /// Sets the maximum width. `96`.
    #[inline(always)]
    fn max_w_96(self) -> Self { self.op(Op::MaxW(Some(Length::Px(384.0)))) }
    /// Sets the maximum width. `112`.
    #[inline(always)]
    fn max_w_112(self) -> Self { self.op(Op::MaxW(Some(Length::Px(448.0)))) }
    /// Sets the maximum width. `128`.
    #[inline(always)]
    fn max_w_128(self) -> Self { self.op(Op::MaxW(Some(Length::Px(512.0)))) }
    /// Sets the maximum width. `auto`.
    #[inline(always)]
    fn max_w_auto(self) -> Self { self.op(Op::MaxW(Some(Length::Auto))) }
    /// Sets the maximum width. `px`.
    #[inline(always)]
    fn max_w_px(self) -> Self { self.op(Op::MaxW(Some(Length::Px(1.0)))) }
    /// Sets the maximum width. `full`.
    #[inline(always)]
    fn max_w_full(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(1.0)))) }
    /// Sets the maximum width. `1_2`.
    #[inline(always)]
    fn max_w_1_2(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.5)))) }
    /// Sets the maximum width. `1_3`.
    #[inline(always)]
    fn max_w_1_3(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.3333333333333333)))) }
    /// Sets the maximum width. `2_3`.
    #[inline(always)]
    fn max_w_2_3(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.6666666666666666)))) }
    /// Sets the maximum width. `1_4`.
    #[inline(always)]
    fn max_w_1_4(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.25)))) }
    /// Sets the maximum width. `2_4`.
    #[inline(always)]
    fn max_w_2_4(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.5)))) }
    /// Sets the maximum width. `3_4`.
    #[inline(always)]
    fn max_w_3_4(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.75)))) }
    /// Sets the maximum width. `1_5`.
    #[inline(always)]
    fn max_w_1_5(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.2)))) }
    /// Sets the maximum width. `2_5`.
    #[inline(always)]
    fn max_w_2_5(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.4)))) }
    /// Sets the maximum width. `3_5`.
    #[inline(always)]
    fn max_w_3_5(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.6)))) }
    /// Sets the maximum width. `4_5`.
    #[inline(always)]
    fn max_w_4_5(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.8)))) }
    /// Sets the maximum width. `1_6`.
    #[inline(always)]
    fn max_w_1_6(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.16666666666666666)))) }
    /// Sets the maximum width. `5_6`.
    #[inline(always)]
    fn max_w_5_6(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.8333333333333334)))) }
    /// Sets the maximum width. `1_12`.
    #[inline(always)]
    fn max_w_1_12(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.08333333333333333)))) }
    /// Sets the maximum width.
    #[inline(always)]
    fn max_w(self, length: Length) -> Self { self.op(Op::MaxW(Some(length))) }
    /// Sets the maximum height. `0`.
    #[inline(always)]
    fn max_h_0(self) -> Self { self.op(Op::MaxH(Some(Length::Px(0.0)))) }
    /// Sets the maximum height. `0p5`.
    #[inline(always)]
    fn max_h_0p5(self) -> Self { self.op(Op::MaxH(Some(Length::Px(2.0)))) }
    /// Sets the maximum height. `1`.
    #[inline(always)]
    fn max_h_1(self) -> Self { self.op(Op::MaxH(Some(Length::Px(4.0)))) }
    /// Sets the maximum height. `1p5`.
    #[inline(always)]
    fn max_h_1p5(self) -> Self { self.op(Op::MaxH(Some(Length::Px(6.0)))) }
    /// Sets the maximum height. `2`.
    #[inline(always)]
    fn max_h_2(self) -> Self { self.op(Op::MaxH(Some(Length::Px(8.0)))) }
    /// Sets the maximum height. `2p5`.
    #[inline(always)]
    fn max_h_2p5(self) -> Self { self.op(Op::MaxH(Some(Length::Px(10.0)))) }
    /// Sets the maximum height. `3`.
    #[inline(always)]
    fn max_h_3(self) -> Self { self.op(Op::MaxH(Some(Length::Px(12.0)))) }
    /// Sets the maximum height. `3p5`.
    #[inline(always)]
    fn max_h_3p5(self) -> Self { self.op(Op::MaxH(Some(Length::Px(14.0)))) }
    /// Sets the maximum height. `4`.
    #[inline(always)]
    fn max_h_4(self) -> Self { self.op(Op::MaxH(Some(Length::Px(16.0)))) }
    /// Sets the maximum height. `5`.
    #[inline(always)]
    fn max_h_5(self) -> Self { self.op(Op::MaxH(Some(Length::Px(20.0)))) }
    /// Sets the maximum height. `6`.
    #[inline(always)]
    fn max_h_6(self) -> Self { self.op(Op::MaxH(Some(Length::Px(24.0)))) }
    /// Sets the maximum height. `7`.
    #[inline(always)]
    fn max_h_7(self) -> Self { self.op(Op::MaxH(Some(Length::Px(28.0)))) }
    /// Sets the maximum height. `8`.
    #[inline(always)]
    fn max_h_8(self) -> Self { self.op(Op::MaxH(Some(Length::Px(32.0)))) }
    /// Sets the maximum height. `9`.
    #[inline(always)]
    fn max_h_9(self) -> Self { self.op(Op::MaxH(Some(Length::Px(36.0)))) }
    /// Sets the maximum height. `10`.
    #[inline(always)]
    fn max_h_10(self) -> Self { self.op(Op::MaxH(Some(Length::Px(40.0)))) }
    /// Sets the maximum height. `11`.
    #[inline(always)]
    fn max_h_11(self) -> Self { self.op(Op::MaxH(Some(Length::Px(44.0)))) }
    /// Sets the maximum height. `12`.
    #[inline(always)]
    fn max_h_12(self) -> Self { self.op(Op::MaxH(Some(Length::Px(48.0)))) }
    /// Sets the maximum height. `16`.
    #[inline(always)]
    fn max_h_16(self) -> Self { self.op(Op::MaxH(Some(Length::Px(64.0)))) }
    /// Sets the maximum height. `20`.
    #[inline(always)]
    fn max_h_20(self) -> Self { self.op(Op::MaxH(Some(Length::Px(80.0)))) }
    /// Sets the maximum height. `24`.
    #[inline(always)]
    fn max_h_24(self) -> Self { self.op(Op::MaxH(Some(Length::Px(96.0)))) }
    /// Sets the maximum height. `32`.
    #[inline(always)]
    fn max_h_32(self) -> Self { self.op(Op::MaxH(Some(Length::Px(128.0)))) }
    /// Sets the maximum height. `40`.
    #[inline(always)]
    fn max_h_40(self) -> Self { self.op(Op::MaxH(Some(Length::Px(160.0)))) }
    /// Sets the maximum height. `48`.
    #[inline(always)]
    fn max_h_48(self) -> Self { self.op(Op::MaxH(Some(Length::Px(192.0)))) }
    /// Sets the maximum height. `56`.
    #[inline(always)]
    fn max_h_56(self) -> Self { self.op(Op::MaxH(Some(Length::Px(224.0)))) }
    /// Sets the maximum height. `64`.
    #[inline(always)]
    fn max_h_64(self) -> Self { self.op(Op::MaxH(Some(Length::Px(256.0)))) }
    /// Sets the maximum height. `72`.
    #[inline(always)]
    fn max_h_72(self) -> Self { self.op(Op::MaxH(Some(Length::Px(288.0)))) }
    /// Sets the maximum height. `80`.
    #[inline(always)]
    fn max_h_80(self) -> Self { self.op(Op::MaxH(Some(Length::Px(320.0)))) }
    /// Sets the maximum height. `96`.
    #[inline(always)]
    fn max_h_96(self) -> Self { self.op(Op::MaxH(Some(Length::Px(384.0)))) }
    /// Sets the maximum height. `112`.
    #[inline(always)]
    fn max_h_112(self) -> Self { self.op(Op::MaxH(Some(Length::Px(448.0)))) }
    /// Sets the maximum height. `128`.
    #[inline(always)]
    fn max_h_128(self) -> Self { self.op(Op::MaxH(Some(Length::Px(512.0)))) }
    /// Sets the maximum height. `auto`.
    #[inline(always)]
    fn max_h_auto(self) -> Self { self.op(Op::MaxH(Some(Length::Auto))) }
    /// Sets the maximum height. `px`.
    #[inline(always)]
    fn max_h_px(self) -> Self { self.op(Op::MaxH(Some(Length::Px(1.0)))) }
    /// Sets the maximum height. `full`.
    #[inline(always)]
    fn max_h_full(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(1.0)))) }
    /// Sets the maximum height. `1_2`.
    #[inline(always)]
    fn max_h_1_2(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(0.5)))) }
    /// Sets the maximum height. `1_3`.
    #[inline(always)]
    fn max_h_1_3(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(0.3333333333333333)))) }
    /// Sets the maximum height. `2_3`.
    #[inline(always)]
    fn max_h_2_3(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(0.6666666666666666)))) }
    /// Sets the maximum height. `1_4`.
    #[inline(always)]
    fn max_h_1_4(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(0.25)))) }
    /// Sets the maximum height. `2_4`.
    #[inline(always)]
    fn max_h_2_4(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(0.5)))) }
    /// Sets the maximum height. `3_4`.
    #[inline(always)]
    fn max_h_3_4(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(0.75)))) }
    /// Sets the maximum height. `1_5`.
    #[inline(always)]
    fn max_h_1_5(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(0.2)))) }
    /// Sets the maximum height. `2_5`.
    #[inline(always)]
    fn max_h_2_5(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(0.4)))) }
    /// Sets the maximum height. `3_5`.
    #[inline(always)]
    fn max_h_3_5(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(0.6)))) }
    /// Sets the maximum height. `4_5`.
    #[inline(always)]
    fn max_h_4_5(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(0.8)))) }
    /// Sets the maximum height. `1_6`.
    #[inline(always)]
    fn max_h_1_6(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(0.16666666666666666)))) }
    /// Sets the maximum height. `5_6`.
    #[inline(always)]
    fn max_h_5_6(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(0.8333333333333334)))) }
    /// Sets the maximum height. `1_12`.
    #[inline(always)]
    fn max_h_1_12(self) -> Self { self.op(Op::MaxH(Some(Length::Frac(0.08333333333333333)))) }
    /// Sets the maximum height.
    #[inline(always)]
    fn max_h(self, length: Length) -> Self { self.op(Op::MaxH(Some(length))) }
    /// Sets the maximum width and height. `0`.
    #[inline(always)]
    fn max_size_0(self) -> Self { self.op(Op::MaxW(Some(Length::Px(0.0)))).op(Op::MaxH(Some(Length::Px(0.0)))) }
    /// Sets the maximum width and height. `0p5`.
    #[inline(always)]
    fn max_size_0p5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(2.0)))).op(Op::MaxH(Some(Length::Px(2.0)))) }
    /// Sets the maximum width and height. `1`.
    #[inline(always)]
    fn max_size_1(self) -> Self { self.op(Op::MaxW(Some(Length::Px(4.0)))).op(Op::MaxH(Some(Length::Px(4.0)))) }
    /// Sets the maximum width and height. `1p5`.
    #[inline(always)]
    fn max_size_1p5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(6.0)))).op(Op::MaxH(Some(Length::Px(6.0)))) }
    /// Sets the maximum width and height. `2`.
    #[inline(always)]
    fn max_size_2(self) -> Self { self.op(Op::MaxW(Some(Length::Px(8.0)))).op(Op::MaxH(Some(Length::Px(8.0)))) }
    /// Sets the maximum width and height. `2p5`.
    #[inline(always)]
    fn max_size_2p5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(10.0)))).op(Op::MaxH(Some(Length::Px(10.0)))) }
    /// Sets the maximum width and height. `3`.
    #[inline(always)]
    fn max_size_3(self) -> Self { self.op(Op::MaxW(Some(Length::Px(12.0)))).op(Op::MaxH(Some(Length::Px(12.0)))) }
    /// Sets the maximum width and height. `3p5`.
    #[inline(always)]
    fn max_size_3p5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(14.0)))).op(Op::MaxH(Some(Length::Px(14.0)))) }
    /// Sets the maximum width and height. `4`.
    #[inline(always)]
    fn max_size_4(self) -> Self { self.op(Op::MaxW(Some(Length::Px(16.0)))).op(Op::MaxH(Some(Length::Px(16.0)))) }
    /// Sets the maximum width and height. `5`.
    #[inline(always)]
    fn max_size_5(self) -> Self { self.op(Op::MaxW(Some(Length::Px(20.0)))).op(Op::MaxH(Some(Length::Px(20.0)))) }
    /// Sets the maximum width and height. `6`.
    #[inline(always)]
    fn max_size_6(self) -> Self { self.op(Op::MaxW(Some(Length::Px(24.0)))).op(Op::MaxH(Some(Length::Px(24.0)))) }
    /// Sets the maximum width and height. `7`.
    #[inline(always)]
    fn max_size_7(self) -> Self { self.op(Op::MaxW(Some(Length::Px(28.0)))).op(Op::MaxH(Some(Length::Px(28.0)))) }
    /// Sets the maximum width and height. `8`.
    #[inline(always)]
    fn max_size_8(self) -> Self { self.op(Op::MaxW(Some(Length::Px(32.0)))).op(Op::MaxH(Some(Length::Px(32.0)))) }
    /// Sets the maximum width and height. `9`.
    #[inline(always)]
    fn max_size_9(self) -> Self { self.op(Op::MaxW(Some(Length::Px(36.0)))).op(Op::MaxH(Some(Length::Px(36.0)))) }
    /// Sets the maximum width and height. `10`.
    #[inline(always)]
    fn max_size_10(self) -> Self { self.op(Op::MaxW(Some(Length::Px(40.0)))).op(Op::MaxH(Some(Length::Px(40.0)))) }
    /// Sets the maximum width and height. `11`.
    #[inline(always)]
    fn max_size_11(self) -> Self { self.op(Op::MaxW(Some(Length::Px(44.0)))).op(Op::MaxH(Some(Length::Px(44.0)))) }
    /// Sets the maximum width and height. `12`.
    #[inline(always)]
    fn max_size_12(self) -> Self { self.op(Op::MaxW(Some(Length::Px(48.0)))).op(Op::MaxH(Some(Length::Px(48.0)))) }
    /// Sets the maximum width and height. `16`.
    #[inline(always)]
    fn max_size_16(self) -> Self { self.op(Op::MaxW(Some(Length::Px(64.0)))).op(Op::MaxH(Some(Length::Px(64.0)))) }
    /// Sets the maximum width and height. `20`.
    #[inline(always)]
    fn max_size_20(self) -> Self { self.op(Op::MaxW(Some(Length::Px(80.0)))).op(Op::MaxH(Some(Length::Px(80.0)))) }
    /// Sets the maximum width and height. `24`.
    #[inline(always)]
    fn max_size_24(self) -> Self { self.op(Op::MaxW(Some(Length::Px(96.0)))).op(Op::MaxH(Some(Length::Px(96.0)))) }
    /// Sets the maximum width and height. `32`.
    #[inline(always)]
    fn max_size_32(self) -> Self { self.op(Op::MaxW(Some(Length::Px(128.0)))).op(Op::MaxH(Some(Length::Px(128.0)))) }
    /// Sets the maximum width and height. `40`.
    #[inline(always)]
    fn max_size_40(self) -> Self { self.op(Op::MaxW(Some(Length::Px(160.0)))).op(Op::MaxH(Some(Length::Px(160.0)))) }
    /// Sets the maximum width and height. `48`.
    #[inline(always)]
    fn max_size_48(self) -> Self { self.op(Op::MaxW(Some(Length::Px(192.0)))).op(Op::MaxH(Some(Length::Px(192.0)))) }
    /// Sets the maximum width and height. `56`.
    #[inline(always)]
    fn max_size_56(self) -> Self { self.op(Op::MaxW(Some(Length::Px(224.0)))).op(Op::MaxH(Some(Length::Px(224.0)))) }
    /// Sets the maximum width and height. `64`.
    #[inline(always)]
    fn max_size_64(self) -> Self { self.op(Op::MaxW(Some(Length::Px(256.0)))).op(Op::MaxH(Some(Length::Px(256.0)))) }
    /// Sets the maximum width and height. `72`.
    #[inline(always)]
    fn max_size_72(self) -> Self { self.op(Op::MaxW(Some(Length::Px(288.0)))).op(Op::MaxH(Some(Length::Px(288.0)))) }
    /// Sets the maximum width and height. `80`.
    #[inline(always)]
    fn max_size_80(self) -> Self { self.op(Op::MaxW(Some(Length::Px(320.0)))).op(Op::MaxH(Some(Length::Px(320.0)))) }
    /// Sets the maximum width and height. `96`.
    #[inline(always)]
    fn max_size_96(self) -> Self { self.op(Op::MaxW(Some(Length::Px(384.0)))).op(Op::MaxH(Some(Length::Px(384.0)))) }
    /// Sets the maximum width and height. `112`.
    #[inline(always)]
    fn max_size_112(self) -> Self { self.op(Op::MaxW(Some(Length::Px(448.0)))).op(Op::MaxH(Some(Length::Px(448.0)))) }
    /// Sets the maximum width and height. `128`.
    #[inline(always)]
    fn max_size_128(self) -> Self { self.op(Op::MaxW(Some(Length::Px(512.0)))).op(Op::MaxH(Some(Length::Px(512.0)))) }
    /// Sets the maximum width and height. `auto`.
    #[inline(always)]
    fn max_size_auto(self) -> Self { self.op(Op::MaxW(Some(Length::Auto))).op(Op::MaxH(Some(Length::Auto))) }
    /// Sets the maximum width and height. `px`.
    #[inline(always)]
    fn max_size_px(self) -> Self { self.op(Op::MaxW(Some(Length::Px(1.0)))).op(Op::MaxH(Some(Length::Px(1.0)))) }
    /// Sets the maximum width and height. `full`.
    #[inline(always)]
    fn max_size_full(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(1.0)))).op(Op::MaxH(Some(Length::Frac(1.0)))) }
    /// Sets the maximum width and height. `1_2`.
    #[inline(always)]
    fn max_size_1_2(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.5)))).op(Op::MaxH(Some(Length::Frac(0.5)))) }
    /// Sets the maximum width and height. `1_3`.
    #[inline(always)]
    fn max_size_1_3(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.3333333333333333)))).op(Op::MaxH(Some(Length::Frac(0.3333333333333333)))) }
    /// Sets the maximum width and height. `2_3`.
    #[inline(always)]
    fn max_size_2_3(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.6666666666666666)))).op(Op::MaxH(Some(Length::Frac(0.6666666666666666)))) }
    /// Sets the maximum width and height. `1_4`.
    #[inline(always)]
    fn max_size_1_4(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.25)))).op(Op::MaxH(Some(Length::Frac(0.25)))) }
    /// Sets the maximum width and height. `2_4`.
    #[inline(always)]
    fn max_size_2_4(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.5)))).op(Op::MaxH(Some(Length::Frac(0.5)))) }
    /// Sets the maximum width and height. `3_4`.
    #[inline(always)]
    fn max_size_3_4(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.75)))).op(Op::MaxH(Some(Length::Frac(0.75)))) }
    /// Sets the maximum width and height. `1_5`.
    #[inline(always)]
    fn max_size_1_5(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.2)))).op(Op::MaxH(Some(Length::Frac(0.2)))) }
    /// Sets the maximum width and height. `2_5`.
    #[inline(always)]
    fn max_size_2_5(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.4)))).op(Op::MaxH(Some(Length::Frac(0.4)))) }
    /// Sets the maximum width and height. `3_5`.
    #[inline(always)]
    fn max_size_3_5(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.6)))).op(Op::MaxH(Some(Length::Frac(0.6)))) }
    /// Sets the maximum width and height. `4_5`.
    #[inline(always)]
    fn max_size_4_5(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.8)))).op(Op::MaxH(Some(Length::Frac(0.8)))) }
    /// Sets the maximum width and height. `1_6`.
    #[inline(always)]
    fn max_size_1_6(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.16666666666666666)))).op(Op::MaxH(Some(Length::Frac(0.16666666666666666)))) }
    /// Sets the maximum width and height. `5_6`.
    #[inline(always)]
    fn max_size_5_6(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.8333333333333334)))).op(Op::MaxH(Some(Length::Frac(0.8333333333333334)))) }
    /// Sets the maximum width and height. `1_12`.
    #[inline(always)]
    fn max_size_1_12(self) -> Self { self.op(Op::MaxW(Some(Length::Frac(0.08333333333333333)))).op(Op::MaxH(Some(Length::Frac(0.08333333333333333)))) }
    /// Sets the maximum width and height.
    #[inline(always)]
    fn max_size(self, length: Length) -> Self { self.op(Op::MaxW(Some(length))).op(Op::MaxH(Some(length))) }
    /// Sets the padding. `0`.
    #[inline(always)]
    fn p_0(self) -> Self { self.op(Op::Padding(ALL, 0.0)) }
    /// Sets the padding. `0p5`.
    #[inline(always)]
    fn p_0p5(self) -> Self { self.op(Op::Padding(ALL, 2.0)) }
    /// Sets the padding. `1`.
    #[inline(always)]
    fn p_1(self) -> Self { self.op(Op::Padding(ALL, 4.0)) }
    /// Sets the padding. `1p5`.
    #[inline(always)]
    fn p_1p5(self) -> Self { self.op(Op::Padding(ALL, 6.0)) }
    /// Sets the padding. `2`.
    #[inline(always)]
    fn p_2(self) -> Self { self.op(Op::Padding(ALL, 8.0)) }
    /// Sets the padding. `2p5`.
    #[inline(always)]
    fn p_2p5(self) -> Self { self.op(Op::Padding(ALL, 10.0)) }
    /// Sets the padding. `3`.
    #[inline(always)]
    fn p_3(self) -> Self { self.op(Op::Padding(ALL, 12.0)) }
    /// Sets the padding. `3p5`.
    #[inline(always)]
    fn p_3p5(self) -> Self { self.op(Op::Padding(ALL, 14.0)) }
    /// Sets the padding. `4`.
    #[inline(always)]
    fn p_4(self) -> Self { self.op(Op::Padding(ALL, 16.0)) }
    /// Sets the padding. `5`.
    #[inline(always)]
    fn p_5(self) -> Self { self.op(Op::Padding(ALL, 20.0)) }
    /// Sets the padding. `6`.
    #[inline(always)]
    fn p_6(self) -> Self { self.op(Op::Padding(ALL, 24.0)) }
    /// Sets the padding. `7`.
    #[inline(always)]
    fn p_7(self) -> Self { self.op(Op::Padding(ALL, 28.0)) }
    /// Sets the padding. `8`.
    #[inline(always)]
    fn p_8(self) -> Self { self.op(Op::Padding(ALL, 32.0)) }
    /// Sets the padding. `9`.
    #[inline(always)]
    fn p_9(self) -> Self { self.op(Op::Padding(ALL, 36.0)) }
    /// Sets the padding. `10`.
    #[inline(always)]
    fn p_10(self) -> Self { self.op(Op::Padding(ALL, 40.0)) }
    /// Sets the padding. `11`.
    #[inline(always)]
    fn p_11(self) -> Self { self.op(Op::Padding(ALL, 44.0)) }
    /// Sets the padding. `12`.
    #[inline(always)]
    fn p_12(self) -> Self { self.op(Op::Padding(ALL, 48.0)) }
    /// Sets the padding. `16`.
    #[inline(always)]
    fn p_16(self) -> Self { self.op(Op::Padding(ALL, 64.0)) }
    /// Sets the padding. `20`.
    #[inline(always)]
    fn p_20(self) -> Self { self.op(Op::Padding(ALL, 80.0)) }
    /// Sets the padding. `24`.
    #[inline(always)]
    fn p_24(self) -> Self { self.op(Op::Padding(ALL, 96.0)) }
    /// Sets the padding. `32`.
    #[inline(always)]
    fn p_32(self) -> Self { self.op(Op::Padding(ALL, 128.0)) }
    /// Sets the padding. `40`.
    #[inline(always)]
    fn p_40(self) -> Self { self.op(Op::Padding(ALL, 160.0)) }
    /// Sets the padding. `48`.
    #[inline(always)]
    fn p_48(self) -> Self { self.op(Op::Padding(ALL, 192.0)) }
    /// Sets the padding. `56`.
    #[inline(always)]
    fn p_56(self) -> Self { self.op(Op::Padding(ALL, 224.0)) }
    /// Sets the padding. `64`.
    #[inline(always)]
    fn p_64(self) -> Self { self.op(Op::Padding(ALL, 256.0)) }
    /// Sets the padding. `72`.
    #[inline(always)]
    fn p_72(self) -> Self { self.op(Op::Padding(ALL, 288.0)) }
    /// Sets the padding. `80`.
    #[inline(always)]
    fn p_80(self) -> Self { self.op(Op::Padding(ALL, 320.0)) }
    /// Sets the padding. `96`.
    #[inline(always)]
    fn p_96(self) -> Self { self.op(Op::Padding(ALL, 384.0)) }
    /// Sets the padding. `112`.
    #[inline(always)]
    fn p_112(self) -> Self { self.op(Op::Padding(ALL, 448.0)) }
    /// Sets the padding. `128`.
    #[inline(always)]
    fn p_128(self) -> Self { self.op(Op::Padding(ALL, 512.0)) }
    /// Sets the padding. `px`.
    #[inline(always)]
    fn p_px(self) -> Self { self.op(Op::Padding(ALL, 1.0)) }
    /// Sets the padding.
    #[inline(always)]
    fn p(self, length: Length) -> Self { match length { Length::Px(px) => self.op(Op::Padding(ALL, px)), _ => self } }
    /// Sets the top padding. `0`.
    #[inline(always)]
    fn pt_0(self) -> Self { self.op(Op::Padding(T, 0.0)) }
    /// Sets the top padding. `0p5`.
    #[inline(always)]
    fn pt_0p5(self) -> Self { self.op(Op::Padding(T, 2.0)) }
    /// Sets the top padding. `1`.
    #[inline(always)]
    fn pt_1(self) -> Self { self.op(Op::Padding(T, 4.0)) }
    /// Sets the top padding. `1p5`.
    #[inline(always)]
    fn pt_1p5(self) -> Self { self.op(Op::Padding(T, 6.0)) }
    /// Sets the top padding. `2`.
    #[inline(always)]
    fn pt_2(self) -> Self { self.op(Op::Padding(T, 8.0)) }
    /// Sets the top padding. `2p5`.
    #[inline(always)]
    fn pt_2p5(self) -> Self { self.op(Op::Padding(T, 10.0)) }
    /// Sets the top padding. `3`.
    #[inline(always)]
    fn pt_3(self) -> Self { self.op(Op::Padding(T, 12.0)) }
    /// Sets the top padding. `3p5`.
    #[inline(always)]
    fn pt_3p5(self) -> Self { self.op(Op::Padding(T, 14.0)) }
    /// Sets the top padding. `4`.
    #[inline(always)]
    fn pt_4(self) -> Self { self.op(Op::Padding(T, 16.0)) }
    /// Sets the top padding. `5`.
    #[inline(always)]
    fn pt_5(self) -> Self { self.op(Op::Padding(T, 20.0)) }
    /// Sets the top padding. `6`.
    #[inline(always)]
    fn pt_6(self) -> Self { self.op(Op::Padding(T, 24.0)) }
    /// Sets the top padding. `7`.
    #[inline(always)]
    fn pt_7(self) -> Self { self.op(Op::Padding(T, 28.0)) }
    /// Sets the top padding. `8`.
    #[inline(always)]
    fn pt_8(self) -> Self { self.op(Op::Padding(T, 32.0)) }
    /// Sets the top padding. `9`.
    #[inline(always)]
    fn pt_9(self) -> Self { self.op(Op::Padding(T, 36.0)) }
    /// Sets the top padding. `10`.
    #[inline(always)]
    fn pt_10(self) -> Self { self.op(Op::Padding(T, 40.0)) }
    /// Sets the top padding. `11`.
    #[inline(always)]
    fn pt_11(self) -> Self { self.op(Op::Padding(T, 44.0)) }
    /// Sets the top padding. `12`.
    #[inline(always)]
    fn pt_12(self) -> Self { self.op(Op::Padding(T, 48.0)) }
    /// Sets the top padding. `16`.
    #[inline(always)]
    fn pt_16(self) -> Self { self.op(Op::Padding(T, 64.0)) }
    /// Sets the top padding. `20`.
    #[inline(always)]
    fn pt_20(self) -> Self { self.op(Op::Padding(T, 80.0)) }
    /// Sets the top padding. `24`.
    #[inline(always)]
    fn pt_24(self) -> Self { self.op(Op::Padding(T, 96.0)) }
    /// Sets the top padding. `32`.
    #[inline(always)]
    fn pt_32(self) -> Self { self.op(Op::Padding(T, 128.0)) }
    /// Sets the top padding. `40`.
    #[inline(always)]
    fn pt_40(self) -> Self { self.op(Op::Padding(T, 160.0)) }
    /// Sets the top padding. `48`.
    #[inline(always)]
    fn pt_48(self) -> Self { self.op(Op::Padding(T, 192.0)) }
    /// Sets the top padding. `56`.
    #[inline(always)]
    fn pt_56(self) -> Self { self.op(Op::Padding(T, 224.0)) }
    /// Sets the top padding. `64`.
    #[inline(always)]
    fn pt_64(self) -> Self { self.op(Op::Padding(T, 256.0)) }
    /// Sets the top padding. `72`.
    #[inline(always)]
    fn pt_72(self) -> Self { self.op(Op::Padding(T, 288.0)) }
    /// Sets the top padding. `80`.
    #[inline(always)]
    fn pt_80(self) -> Self { self.op(Op::Padding(T, 320.0)) }
    /// Sets the top padding. `96`.
    #[inline(always)]
    fn pt_96(self) -> Self { self.op(Op::Padding(T, 384.0)) }
    /// Sets the top padding. `112`.
    #[inline(always)]
    fn pt_112(self) -> Self { self.op(Op::Padding(T, 448.0)) }
    /// Sets the top padding. `128`.
    #[inline(always)]
    fn pt_128(self) -> Self { self.op(Op::Padding(T, 512.0)) }
    /// Sets the top padding. `px`.
    #[inline(always)]
    fn pt_px(self) -> Self { self.op(Op::Padding(T, 1.0)) }
    /// Sets the top padding.
    #[inline(always)]
    fn pt(self, length: Length) -> Self { match length { Length::Px(px) => self.op(Op::Padding(T, px)), _ => self } }
    /// Sets the bottom padding. `0`.
    #[inline(always)]
    fn pb_0(self) -> Self { self.op(Op::Padding(B, 0.0)) }
    /// Sets the bottom padding. `0p5`.
    #[inline(always)]
    fn pb_0p5(self) -> Self { self.op(Op::Padding(B, 2.0)) }
    /// Sets the bottom padding. `1`.
    #[inline(always)]
    fn pb_1(self) -> Self { self.op(Op::Padding(B, 4.0)) }
    /// Sets the bottom padding. `1p5`.
    #[inline(always)]
    fn pb_1p5(self) -> Self { self.op(Op::Padding(B, 6.0)) }
    /// Sets the bottom padding. `2`.
    #[inline(always)]
    fn pb_2(self) -> Self { self.op(Op::Padding(B, 8.0)) }
    /// Sets the bottom padding. `2p5`.
    #[inline(always)]
    fn pb_2p5(self) -> Self { self.op(Op::Padding(B, 10.0)) }
    /// Sets the bottom padding. `3`.
    #[inline(always)]
    fn pb_3(self) -> Self { self.op(Op::Padding(B, 12.0)) }
    /// Sets the bottom padding. `3p5`.
    #[inline(always)]
    fn pb_3p5(self) -> Self { self.op(Op::Padding(B, 14.0)) }
    /// Sets the bottom padding. `4`.
    #[inline(always)]
    fn pb_4(self) -> Self { self.op(Op::Padding(B, 16.0)) }
    /// Sets the bottom padding. `5`.
    #[inline(always)]
    fn pb_5(self) -> Self { self.op(Op::Padding(B, 20.0)) }
    /// Sets the bottom padding. `6`.
    #[inline(always)]
    fn pb_6(self) -> Self { self.op(Op::Padding(B, 24.0)) }
    /// Sets the bottom padding. `7`.
    #[inline(always)]
    fn pb_7(self) -> Self { self.op(Op::Padding(B, 28.0)) }
    /// Sets the bottom padding. `8`.
    #[inline(always)]
    fn pb_8(self) -> Self { self.op(Op::Padding(B, 32.0)) }
    /// Sets the bottom padding. `9`.
    #[inline(always)]
    fn pb_9(self) -> Self { self.op(Op::Padding(B, 36.0)) }
    /// Sets the bottom padding. `10`.
    #[inline(always)]
    fn pb_10(self) -> Self { self.op(Op::Padding(B, 40.0)) }
    /// Sets the bottom padding. `11`.
    #[inline(always)]
    fn pb_11(self) -> Self { self.op(Op::Padding(B, 44.0)) }
    /// Sets the bottom padding. `12`.
    #[inline(always)]
    fn pb_12(self) -> Self { self.op(Op::Padding(B, 48.0)) }
    /// Sets the bottom padding. `16`.
    #[inline(always)]
    fn pb_16(self) -> Self { self.op(Op::Padding(B, 64.0)) }
    /// Sets the bottom padding. `20`.
    #[inline(always)]
    fn pb_20(self) -> Self { self.op(Op::Padding(B, 80.0)) }
    /// Sets the bottom padding. `24`.
    #[inline(always)]
    fn pb_24(self) -> Self { self.op(Op::Padding(B, 96.0)) }
    /// Sets the bottom padding. `32`.
    #[inline(always)]
    fn pb_32(self) -> Self { self.op(Op::Padding(B, 128.0)) }
    /// Sets the bottom padding. `40`.
    #[inline(always)]
    fn pb_40(self) -> Self { self.op(Op::Padding(B, 160.0)) }
    /// Sets the bottom padding. `48`.
    #[inline(always)]
    fn pb_48(self) -> Self { self.op(Op::Padding(B, 192.0)) }
    /// Sets the bottom padding. `56`.
    #[inline(always)]
    fn pb_56(self) -> Self { self.op(Op::Padding(B, 224.0)) }
    /// Sets the bottom padding. `64`.
    #[inline(always)]
    fn pb_64(self) -> Self { self.op(Op::Padding(B, 256.0)) }
    /// Sets the bottom padding. `72`.
    #[inline(always)]
    fn pb_72(self) -> Self { self.op(Op::Padding(B, 288.0)) }
    /// Sets the bottom padding. `80`.
    #[inline(always)]
    fn pb_80(self) -> Self { self.op(Op::Padding(B, 320.0)) }
    /// Sets the bottom padding. `96`.
    #[inline(always)]
    fn pb_96(self) -> Self { self.op(Op::Padding(B, 384.0)) }
    /// Sets the bottom padding. `112`.
    #[inline(always)]
    fn pb_112(self) -> Self { self.op(Op::Padding(B, 448.0)) }
    /// Sets the bottom padding. `128`.
    #[inline(always)]
    fn pb_128(self) -> Self { self.op(Op::Padding(B, 512.0)) }
    /// Sets the bottom padding. `px`.
    #[inline(always)]
    fn pb_px(self) -> Self { self.op(Op::Padding(B, 1.0)) }
    /// Sets the bottom padding.
    #[inline(always)]
    fn pb(self, length: Length) -> Self { match length { Length::Px(px) => self.op(Op::Padding(B, px)), _ => self } }
    /// Sets the left padding. `0`.
    #[inline(always)]
    fn pl_0(self) -> Self { self.op(Op::Padding(L, 0.0)) }
    /// Sets the left padding. `0p5`.
    #[inline(always)]
    fn pl_0p5(self) -> Self { self.op(Op::Padding(L, 2.0)) }
    /// Sets the left padding. `1`.
    #[inline(always)]
    fn pl_1(self) -> Self { self.op(Op::Padding(L, 4.0)) }
    /// Sets the left padding. `1p5`.
    #[inline(always)]
    fn pl_1p5(self) -> Self { self.op(Op::Padding(L, 6.0)) }
    /// Sets the left padding. `2`.
    #[inline(always)]
    fn pl_2(self) -> Self { self.op(Op::Padding(L, 8.0)) }
    /// Sets the left padding. `2p5`.
    #[inline(always)]
    fn pl_2p5(self) -> Self { self.op(Op::Padding(L, 10.0)) }
    /// Sets the left padding. `3`.
    #[inline(always)]
    fn pl_3(self) -> Self { self.op(Op::Padding(L, 12.0)) }
    /// Sets the left padding. `3p5`.
    #[inline(always)]
    fn pl_3p5(self) -> Self { self.op(Op::Padding(L, 14.0)) }
    /// Sets the left padding. `4`.
    #[inline(always)]
    fn pl_4(self) -> Self { self.op(Op::Padding(L, 16.0)) }
    /// Sets the left padding. `5`.
    #[inline(always)]
    fn pl_5(self) -> Self { self.op(Op::Padding(L, 20.0)) }
    /// Sets the left padding. `6`.
    #[inline(always)]
    fn pl_6(self) -> Self { self.op(Op::Padding(L, 24.0)) }
    /// Sets the left padding. `7`.
    #[inline(always)]
    fn pl_7(self) -> Self { self.op(Op::Padding(L, 28.0)) }
    /// Sets the left padding. `8`.
    #[inline(always)]
    fn pl_8(self) -> Self { self.op(Op::Padding(L, 32.0)) }
    /// Sets the left padding. `9`.
    #[inline(always)]
    fn pl_9(self) -> Self { self.op(Op::Padding(L, 36.0)) }
    /// Sets the left padding. `10`.
    #[inline(always)]
    fn pl_10(self) -> Self { self.op(Op::Padding(L, 40.0)) }
    /// Sets the left padding. `11`.
    #[inline(always)]
    fn pl_11(self) -> Self { self.op(Op::Padding(L, 44.0)) }
    /// Sets the left padding. `12`.
    #[inline(always)]
    fn pl_12(self) -> Self { self.op(Op::Padding(L, 48.0)) }
    /// Sets the left padding. `16`.
    #[inline(always)]
    fn pl_16(self) -> Self { self.op(Op::Padding(L, 64.0)) }
    /// Sets the left padding. `20`.
    #[inline(always)]
    fn pl_20(self) -> Self { self.op(Op::Padding(L, 80.0)) }
    /// Sets the left padding. `24`.
    #[inline(always)]
    fn pl_24(self) -> Self { self.op(Op::Padding(L, 96.0)) }
    /// Sets the left padding. `32`.
    #[inline(always)]
    fn pl_32(self) -> Self { self.op(Op::Padding(L, 128.0)) }
    /// Sets the left padding. `40`.
    #[inline(always)]
    fn pl_40(self) -> Self { self.op(Op::Padding(L, 160.0)) }
    /// Sets the left padding. `48`.
    #[inline(always)]
    fn pl_48(self) -> Self { self.op(Op::Padding(L, 192.0)) }
    /// Sets the left padding. `56`.
    #[inline(always)]
    fn pl_56(self) -> Self { self.op(Op::Padding(L, 224.0)) }
    /// Sets the left padding. `64`.
    #[inline(always)]
    fn pl_64(self) -> Self { self.op(Op::Padding(L, 256.0)) }
    /// Sets the left padding. `72`.
    #[inline(always)]
    fn pl_72(self) -> Self { self.op(Op::Padding(L, 288.0)) }
    /// Sets the left padding. `80`.
    #[inline(always)]
    fn pl_80(self) -> Self { self.op(Op::Padding(L, 320.0)) }
    /// Sets the left padding. `96`.
    #[inline(always)]
    fn pl_96(self) -> Self { self.op(Op::Padding(L, 384.0)) }
    /// Sets the left padding. `112`.
    #[inline(always)]
    fn pl_112(self) -> Self { self.op(Op::Padding(L, 448.0)) }
    /// Sets the left padding. `128`.
    #[inline(always)]
    fn pl_128(self) -> Self { self.op(Op::Padding(L, 512.0)) }
    /// Sets the left padding. `px`.
    #[inline(always)]
    fn pl_px(self) -> Self { self.op(Op::Padding(L, 1.0)) }
    /// Sets the left padding.
    #[inline(always)]
    fn pl(self, length: Length) -> Self { match length { Length::Px(px) => self.op(Op::Padding(L, px)), _ => self } }
    /// Sets the right padding. `0`.
    #[inline(always)]
    fn pr_0(self) -> Self { self.op(Op::Padding(R, 0.0)) }
    /// Sets the right padding. `0p5`.
    #[inline(always)]
    fn pr_0p5(self) -> Self { self.op(Op::Padding(R, 2.0)) }
    /// Sets the right padding. `1`.
    #[inline(always)]
    fn pr_1(self) -> Self { self.op(Op::Padding(R, 4.0)) }
    /// Sets the right padding. `1p5`.
    #[inline(always)]
    fn pr_1p5(self) -> Self { self.op(Op::Padding(R, 6.0)) }
    /// Sets the right padding. `2`.
    #[inline(always)]
    fn pr_2(self) -> Self { self.op(Op::Padding(R, 8.0)) }
    /// Sets the right padding. `2p5`.
    #[inline(always)]
    fn pr_2p5(self) -> Self { self.op(Op::Padding(R, 10.0)) }
    /// Sets the right padding. `3`.
    #[inline(always)]
    fn pr_3(self) -> Self { self.op(Op::Padding(R, 12.0)) }
    /// Sets the right padding. `3p5`.
    #[inline(always)]
    fn pr_3p5(self) -> Self { self.op(Op::Padding(R, 14.0)) }
    /// Sets the right padding. `4`.
    #[inline(always)]
    fn pr_4(self) -> Self { self.op(Op::Padding(R, 16.0)) }
    /// Sets the right padding. `5`.
    #[inline(always)]
    fn pr_5(self) -> Self { self.op(Op::Padding(R, 20.0)) }
    /// Sets the right padding. `6`.
    #[inline(always)]
    fn pr_6(self) -> Self { self.op(Op::Padding(R, 24.0)) }
    /// Sets the right padding. `7`.
    #[inline(always)]
    fn pr_7(self) -> Self { self.op(Op::Padding(R, 28.0)) }
    /// Sets the right padding. `8`.
    #[inline(always)]
    fn pr_8(self) -> Self { self.op(Op::Padding(R, 32.0)) }
    /// Sets the right padding. `9`.
    #[inline(always)]
    fn pr_9(self) -> Self { self.op(Op::Padding(R, 36.0)) }
    /// Sets the right padding. `10`.
    #[inline(always)]
    fn pr_10(self) -> Self { self.op(Op::Padding(R, 40.0)) }
    /// Sets the right padding. `11`.
    #[inline(always)]
    fn pr_11(self) -> Self { self.op(Op::Padding(R, 44.0)) }
    /// Sets the right padding. `12`.
    #[inline(always)]
    fn pr_12(self) -> Self { self.op(Op::Padding(R, 48.0)) }
    /// Sets the right padding. `16`.
    #[inline(always)]
    fn pr_16(self) -> Self { self.op(Op::Padding(R, 64.0)) }
    /// Sets the right padding. `20`.
    #[inline(always)]
    fn pr_20(self) -> Self { self.op(Op::Padding(R, 80.0)) }
    /// Sets the right padding. `24`.
    #[inline(always)]
    fn pr_24(self) -> Self { self.op(Op::Padding(R, 96.0)) }
    /// Sets the right padding. `32`.
    #[inline(always)]
    fn pr_32(self) -> Self { self.op(Op::Padding(R, 128.0)) }
    /// Sets the right padding. `40`.
    #[inline(always)]
    fn pr_40(self) -> Self { self.op(Op::Padding(R, 160.0)) }
    /// Sets the right padding. `48`.
    #[inline(always)]
    fn pr_48(self) -> Self { self.op(Op::Padding(R, 192.0)) }
    /// Sets the right padding. `56`.
    #[inline(always)]
    fn pr_56(self) -> Self { self.op(Op::Padding(R, 224.0)) }
    /// Sets the right padding. `64`.
    #[inline(always)]
    fn pr_64(self) -> Self { self.op(Op::Padding(R, 256.0)) }
    /// Sets the right padding. `72`.
    #[inline(always)]
    fn pr_72(self) -> Self { self.op(Op::Padding(R, 288.0)) }
    /// Sets the right padding. `80`.
    #[inline(always)]
    fn pr_80(self) -> Self { self.op(Op::Padding(R, 320.0)) }
    /// Sets the right padding. `96`.
    #[inline(always)]
    fn pr_96(self) -> Self { self.op(Op::Padding(R, 384.0)) }
    /// Sets the right padding. `112`.
    #[inline(always)]
    fn pr_112(self) -> Self { self.op(Op::Padding(R, 448.0)) }
    /// Sets the right padding. `128`.
    #[inline(always)]
    fn pr_128(self) -> Self { self.op(Op::Padding(R, 512.0)) }
    /// Sets the right padding. `px`.
    #[inline(always)]
    fn pr_px(self) -> Self { self.op(Op::Padding(R, 1.0)) }
    /// Sets the right padding.
    #[inline(always)]
    fn pr(self, length: Length) -> Self { match length { Length::Px(px) => self.op(Op::Padding(R, px)), _ => self } }
    /// Sets the horizontal padding. `0`.
    #[inline(always)]
    fn px_0(self) -> Self { self.op(Op::Padding(L | R, 0.0)) }
    /// Sets the horizontal padding. `0p5`.
    #[inline(always)]
    fn px_0p5(self) -> Self { self.op(Op::Padding(L | R, 2.0)) }
    /// Sets the horizontal padding. `1`.
    #[inline(always)]
    fn px_1(self) -> Self { self.op(Op::Padding(L | R, 4.0)) }
    /// Sets the horizontal padding. `1p5`.
    #[inline(always)]
    fn px_1p5(self) -> Self { self.op(Op::Padding(L | R, 6.0)) }
    /// Sets the horizontal padding. `2`.
    #[inline(always)]
    fn px_2(self) -> Self { self.op(Op::Padding(L | R, 8.0)) }
    /// Sets the horizontal padding. `2p5`.
    #[inline(always)]
    fn px_2p5(self) -> Self { self.op(Op::Padding(L | R, 10.0)) }
    /// Sets the horizontal padding. `3`.
    #[inline(always)]
    fn px_3(self) -> Self { self.op(Op::Padding(L | R, 12.0)) }
    /// Sets the horizontal padding. `3p5`.
    #[inline(always)]
    fn px_3p5(self) -> Self { self.op(Op::Padding(L | R, 14.0)) }
    /// Sets the horizontal padding. `4`.
    #[inline(always)]
    fn px_4(self) -> Self { self.op(Op::Padding(L | R, 16.0)) }
    /// Sets the horizontal padding. `5`.
    #[inline(always)]
    fn px_5(self) -> Self { self.op(Op::Padding(L | R, 20.0)) }
    /// Sets the horizontal padding. `6`.
    #[inline(always)]
    fn px_6(self) -> Self { self.op(Op::Padding(L | R, 24.0)) }
    /// Sets the horizontal padding. `7`.
    #[inline(always)]
    fn px_7(self) -> Self { self.op(Op::Padding(L | R, 28.0)) }
    /// Sets the horizontal padding. `8`.
    #[inline(always)]
    fn px_8(self) -> Self { self.op(Op::Padding(L | R, 32.0)) }
    /// Sets the horizontal padding. `9`.
    #[inline(always)]
    fn px_9(self) -> Self { self.op(Op::Padding(L | R, 36.0)) }
    /// Sets the horizontal padding. `10`.
    #[inline(always)]
    fn px_10(self) -> Self { self.op(Op::Padding(L | R, 40.0)) }
    /// Sets the horizontal padding. `11`.
    #[inline(always)]
    fn px_11(self) -> Self { self.op(Op::Padding(L | R, 44.0)) }
    /// Sets the horizontal padding. `12`.
    #[inline(always)]
    fn px_12(self) -> Self { self.op(Op::Padding(L | R, 48.0)) }
    /// Sets the horizontal padding. `16`.
    #[inline(always)]
    fn px_16(self) -> Self { self.op(Op::Padding(L | R, 64.0)) }
    /// Sets the horizontal padding. `20`.
    #[inline(always)]
    fn px_20(self) -> Self { self.op(Op::Padding(L | R, 80.0)) }
    /// Sets the horizontal padding. `24`.
    #[inline(always)]
    fn px_24(self) -> Self { self.op(Op::Padding(L | R, 96.0)) }
    /// Sets the horizontal padding. `32`.
    #[inline(always)]
    fn px_32(self) -> Self { self.op(Op::Padding(L | R, 128.0)) }
    /// Sets the horizontal padding. `40`.
    #[inline(always)]
    fn px_40(self) -> Self { self.op(Op::Padding(L | R, 160.0)) }
    /// Sets the horizontal padding. `48`.
    #[inline(always)]
    fn px_48(self) -> Self { self.op(Op::Padding(L | R, 192.0)) }
    /// Sets the horizontal padding. `56`.
    #[inline(always)]
    fn px_56(self) -> Self { self.op(Op::Padding(L | R, 224.0)) }
    /// Sets the horizontal padding. `64`.
    #[inline(always)]
    fn px_64(self) -> Self { self.op(Op::Padding(L | R, 256.0)) }
    /// Sets the horizontal padding. `72`.
    #[inline(always)]
    fn px_72(self) -> Self { self.op(Op::Padding(L | R, 288.0)) }
    /// Sets the horizontal padding. `80`.
    #[inline(always)]
    fn px_80(self) -> Self { self.op(Op::Padding(L | R, 320.0)) }
    /// Sets the horizontal padding. `96`.
    #[inline(always)]
    fn px_96(self) -> Self { self.op(Op::Padding(L | R, 384.0)) }
    /// Sets the horizontal padding. `112`.
    #[inline(always)]
    fn px_112(self) -> Self { self.op(Op::Padding(L | R, 448.0)) }
    /// Sets the horizontal padding. `128`.
    #[inline(always)]
    fn px_128(self) -> Self { self.op(Op::Padding(L | R, 512.0)) }
    /// Sets the horizontal padding. `px`.
    #[inline(always)]
    fn px_px(self) -> Self { self.op(Op::Padding(L | R, 1.0)) }
    /// Sets the horizontal padding.
    #[inline(always)]
    fn px(self, length: Length) -> Self { match length { Length::Px(px) => self.op(Op::Padding(L | R, px)), _ => self } }
    /// Sets the vertical padding. `0`.
    #[inline(always)]
    fn py_0(self) -> Self { self.op(Op::Padding(T | B, 0.0)) }
    /// Sets the vertical padding. `0p5`.
    #[inline(always)]
    fn py_0p5(self) -> Self { self.op(Op::Padding(T | B, 2.0)) }
    /// Sets the vertical padding. `1`.
    #[inline(always)]
    fn py_1(self) -> Self { self.op(Op::Padding(T | B, 4.0)) }
    /// Sets the vertical padding. `1p5`.
    #[inline(always)]
    fn py_1p5(self) -> Self { self.op(Op::Padding(T | B, 6.0)) }
    /// Sets the vertical padding. `2`.
    #[inline(always)]
    fn py_2(self) -> Self { self.op(Op::Padding(T | B, 8.0)) }
    /// Sets the vertical padding. `2p5`.
    #[inline(always)]
    fn py_2p5(self) -> Self { self.op(Op::Padding(T | B, 10.0)) }
    /// Sets the vertical padding. `3`.
    #[inline(always)]
    fn py_3(self) -> Self { self.op(Op::Padding(T | B, 12.0)) }
    /// Sets the vertical padding. `3p5`.
    #[inline(always)]
    fn py_3p5(self) -> Self { self.op(Op::Padding(T | B, 14.0)) }
    /// Sets the vertical padding. `4`.
    #[inline(always)]
    fn py_4(self) -> Self { self.op(Op::Padding(T | B, 16.0)) }
    /// Sets the vertical padding. `5`.
    #[inline(always)]
    fn py_5(self) -> Self { self.op(Op::Padding(T | B, 20.0)) }
    /// Sets the vertical padding. `6`.
    #[inline(always)]
    fn py_6(self) -> Self { self.op(Op::Padding(T | B, 24.0)) }
    /// Sets the vertical padding. `7`.
    #[inline(always)]
    fn py_7(self) -> Self { self.op(Op::Padding(T | B, 28.0)) }
    /// Sets the vertical padding. `8`.
    #[inline(always)]
    fn py_8(self) -> Self { self.op(Op::Padding(T | B, 32.0)) }
    /// Sets the vertical padding. `9`.
    #[inline(always)]
    fn py_9(self) -> Self { self.op(Op::Padding(T | B, 36.0)) }
    /// Sets the vertical padding. `10`.
    #[inline(always)]
    fn py_10(self) -> Self { self.op(Op::Padding(T | B, 40.0)) }
    /// Sets the vertical padding. `11`.
    #[inline(always)]
    fn py_11(self) -> Self { self.op(Op::Padding(T | B, 44.0)) }
    /// Sets the vertical padding. `12`.
    #[inline(always)]
    fn py_12(self) -> Self { self.op(Op::Padding(T | B, 48.0)) }
    /// Sets the vertical padding. `16`.
    #[inline(always)]
    fn py_16(self) -> Self { self.op(Op::Padding(T | B, 64.0)) }
    /// Sets the vertical padding. `20`.
    #[inline(always)]
    fn py_20(self) -> Self { self.op(Op::Padding(T | B, 80.0)) }
    /// Sets the vertical padding. `24`.
    #[inline(always)]
    fn py_24(self) -> Self { self.op(Op::Padding(T | B, 96.0)) }
    /// Sets the vertical padding. `32`.
    #[inline(always)]
    fn py_32(self) -> Self { self.op(Op::Padding(T | B, 128.0)) }
    /// Sets the vertical padding. `40`.
    #[inline(always)]
    fn py_40(self) -> Self { self.op(Op::Padding(T | B, 160.0)) }
    /// Sets the vertical padding. `48`.
    #[inline(always)]
    fn py_48(self) -> Self { self.op(Op::Padding(T | B, 192.0)) }
    /// Sets the vertical padding. `56`.
    #[inline(always)]
    fn py_56(self) -> Self { self.op(Op::Padding(T | B, 224.0)) }
    /// Sets the vertical padding. `64`.
    #[inline(always)]
    fn py_64(self) -> Self { self.op(Op::Padding(T | B, 256.0)) }
    /// Sets the vertical padding. `72`.
    #[inline(always)]
    fn py_72(self) -> Self { self.op(Op::Padding(T | B, 288.0)) }
    /// Sets the vertical padding. `80`.
    #[inline(always)]
    fn py_80(self) -> Self { self.op(Op::Padding(T | B, 320.0)) }
    /// Sets the vertical padding. `96`.
    #[inline(always)]
    fn py_96(self) -> Self { self.op(Op::Padding(T | B, 384.0)) }
    /// Sets the vertical padding. `112`.
    #[inline(always)]
    fn py_112(self) -> Self { self.op(Op::Padding(T | B, 448.0)) }
    /// Sets the vertical padding. `128`.
    #[inline(always)]
    fn py_128(self) -> Self { self.op(Op::Padding(T | B, 512.0)) }
    /// Sets the vertical padding. `px`.
    #[inline(always)]
    fn py_px(self) -> Self { self.op(Op::Padding(T | B, 1.0)) }
    /// Sets the vertical padding.
    #[inline(always)]
    fn py(self, length: Length) -> Self { match length { Length::Px(px) => self.op(Op::Padding(T | B, px)), _ => self } }
    /// Corner radius 0px.
    #[inline(always)]
    fn rounded_none(self) -> Self { self.op(Op::Radius(TL | TR | BR | BL, 0.0)) }
    /// Corner radius 2px.
    #[inline(always)]
    fn rounded_xs(self) -> Self { self.op(Op::Radius(TL | TR | BR | BL, 2.0)) }
    /// Corner radius 4px.
    #[inline(always)]
    fn rounded_sm(self) -> Self { self.op(Op::Radius(TL | TR | BR | BL, 4.0)) }
    /// Corner radius 6px.
    #[inline(always)]
    fn rounded_md(self) -> Self { self.op(Op::Radius(TL | TR | BR | BL, 6.0)) }
    /// Corner radius 8px.
    #[inline(always)]
    fn rounded_lg(self) -> Self { self.op(Op::Radius(TL | TR | BR | BL, 8.0)) }
    /// Corner radius 12px.
    #[inline(always)]
    fn rounded_xl(self) -> Self { self.op(Op::Radius(TL | TR | BR | BL, 12.0)) }
    /// Corner radius 16px.
    #[inline(always)]
    fn rounded_2xl(self) -> Self { self.op(Op::Radius(TL | TR | BR | BL, 16.0)) }
    /// Corner radius 24px.
    #[inline(always)]
    fn rounded_3xl(self) -> Self { self.op(Op::Radius(TL | TR | BR | BL, 24.0)) }
    /// Corner radius 9999px.
    #[inline(always)]
    fn rounded_full(self) -> Self { self.op(Op::Radius(TL | TR | BR | BL, 9999.0)) }
    /// The theme's corner radius.
    #[inline(always)]
    fn rounded_theme(self) -> Self { self.op(Op::ThemeRadius(TL | TR | BR | BL)) }
    /// Corners concentric with the nearest rounded ancestor's: each the
    /// ancestor's radius less this element's distance in from that corner
    /// (`R − max(dx, dy)`, `shape::concentric`), so an image inside a card
    /// with 24 px corners and 8 px of padding gets 16 px corners, and
    /// follows when either changes. A corner far from the ancestor's is
    /// square. Painting only: layout is unchanged.
    #[inline(always)]
    fn rounded_concentric(self) -> Self { self.op(Op::ConcentricRadius(TL | TR | BR | BL)) }
    /// Corner radius 0px.
    #[inline(always)]
    fn rounded_t_none(self) -> Self { self.op(Op::Radius(TL | TR, 0.0)) }
    /// Corner radius 2px.
    #[inline(always)]
    fn rounded_t_xs(self) -> Self { self.op(Op::Radius(TL | TR, 2.0)) }
    /// Corner radius 4px.
    #[inline(always)]
    fn rounded_t_sm(self) -> Self { self.op(Op::Radius(TL | TR, 4.0)) }
    /// Corner radius 6px.
    #[inline(always)]
    fn rounded_t_md(self) -> Self { self.op(Op::Radius(TL | TR, 6.0)) }
    /// Corner radius 8px.
    #[inline(always)]
    fn rounded_t_lg(self) -> Self { self.op(Op::Radius(TL | TR, 8.0)) }
    /// Corner radius 12px.
    #[inline(always)]
    fn rounded_t_xl(self) -> Self { self.op(Op::Radius(TL | TR, 12.0)) }
    /// Corner radius 16px.
    #[inline(always)]
    fn rounded_t_2xl(self) -> Self { self.op(Op::Radius(TL | TR, 16.0)) }
    /// Corner radius 24px.
    #[inline(always)]
    fn rounded_t_3xl(self) -> Self { self.op(Op::Radius(TL | TR, 24.0)) }
    /// Corner radius 9999px.
    #[inline(always)]
    fn rounded_t_full(self) -> Self { self.op(Op::Radius(TL | TR, 9999.0)) }
    /// The theme's corner radius.
    #[inline(always)]
    fn rounded_t_theme(self) -> Self { self.op(Op::ThemeRadius(TL | TR)) }
    /// Corner radius 0px.
    #[inline(always)]
    fn rounded_b_none(self) -> Self { self.op(Op::Radius(BR | BL, 0.0)) }
    /// Corner radius 2px.
    #[inline(always)]
    fn rounded_b_xs(self) -> Self { self.op(Op::Radius(BR | BL, 2.0)) }
    /// Corner radius 4px.
    #[inline(always)]
    fn rounded_b_sm(self) -> Self { self.op(Op::Radius(BR | BL, 4.0)) }
    /// Corner radius 6px.
    #[inline(always)]
    fn rounded_b_md(self) -> Self { self.op(Op::Radius(BR | BL, 6.0)) }
    /// Corner radius 8px.
    #[inline(always)]
    fn rounded_b_lg(self) -> Self { self.op(Op::Radius(BR | BL, 8.0)) }
    /// Corner radius 12px.
    #[inline(always)]
    fn rounded_b_xl(self) -> Self { self.op(Op::Radius(BR | BL, 12.0)) }
    /// Corner radius 16px.
    #[inline(always)]
    fn rounded_b_2xl(self) -> Self { self.op(Op::Radius(BR | BL, 16.0)) }
    /// Corner radius 24px.
    #[inline(always)]
    fn rounded_b_3xl(self) -> Self { self.op(Op::Radius(BR | BL, 24.0)) }
    /// Corner radius 9999px.
    #[inline(always)]
    fn rounded_b_full(self) -> Self { self.op(Op::Radius(BR | BL, 9999.0)) }
    /// The theme's corner radius.
    #[inline(always)]
    fn rounded_b_theme(self) -> Self { self.op(Op::ThemeRadius(BR | BL)) }
    /// Corner radius 0px.
    #[inline(always)]
    fn rounded_l_none(self) -> Self { self.op(Op::Radius(TL | BL, 0.0)) }
    /// Corner radius 2px.
    #[inline(always)]
    fn rounded_l_xs(self) -> Self { self.op(Op::Radius(TL | BL, 2.0)) }
    /// Corner radius 4px.
    #[inline(always)]
    fn rounded_l_sm(self) -> Self { self.op(Op::Radius(TL | BL, 4.0)) }
    /// Corner radius 6px.
    #[inline(always)]
    fn rounded_l_md(self) -> Self { self.op(Op::Radius(TL | BL, 6.0)) }
    /// Corner radius 8px.
    #[inline(always)]
    fn rounded_l_lg(self) -> Self { self.op(Op::Radius(TL | BL, 8.0)) }
    /// Corner radius 12px.
    #[inline(always)]
    fn rounded_l_xl(self) -> Self { self.op(Op::Radius(TL | BL, 12.0)) }
    /// Corner radius 16px.
    #[inline(always)]
    fn rounded_l_2xl(self) -> Self { self.op(Op::Radius(TL | BL, 16.0)) }
    /// Corner radius 24px.
    #[inline(always)]
    fn rounded_l_3xl(self) -> Self { self.op(Op::Radius(TL | BL, 24.0)) }
    /// Corner radius 9999px.
    #[inline(always)]
    fn rounded_l_full(self) -> Self { self.op(Op::Radius(TL | BL, 9999.0)) }
    /// The theme's corner radius.
    #[inline(always)]
    fn rounded_l_theme(self) -> Self { self.op(Op::ThemeRadius(TL | BL)) }
    /// Corner radius 0px.
    #[inline(always)]
    fn rounded_r_none(self) -> Self { self.op(Op::Radius(TR | BR, 0.0)) }
    /// Corner radius 2px.
    #[inline(always)]
    fn rounded_r_xs(self) -> Self { self.op(Op::Radius(TR | BR, 2.0)) }
    /// Corner radius 4px.
    #[inline(always)]
    fn rounded_r_sm(self) -> Self { self.op(Op::Radius(TR | BR, 4.0)) }
    /// Corner radius 6px.
    #[inline(always)]
    fn rounded_r_md(self) -> Self { self.op(Op::Radius(TR | BR, 6.0)) }
    /// Corner radius 8px.
    #[inline(always)]
    fn rounded_r_lg(self) -> Self { self.op(Op::Radius(TR | BR, 8.0)) }
    /// Corner radius 12px.
    #[inline(always)]
    fn rounded_r_xl(self) -> Self { self.op(Op::Radius(TR | BR, 12.0)) }
    /// Corner radius 16px.
    #[inline(always)]
    fn rounded_r_2xl(self) -> Self { self.op(Op::Radius(TR | BR, 16.0)) }
    /// Corner radius 24px.
    #[inline(always)]
    fn rounded_r_3xl(self) -> Self { self.op(Op::Radius(TR | BR, 24.0)) }
    /// Corner radius 9999px.
    #[inline(always)]
    fn rounded_r_full(self) -> Self { self.op(Op::Radius(TR | BR, 9999.0)) }
    /// The theme's corner radius.
    #[inline(always)]
    fn rounded_r_theme(self) -> Self { self.op(Op::ThemeRadius(TR | BR)) }
    /// Corner radius 0px.
    #[inline(always)]
    fn rounded_tl_none(self) -> Self { self.op(Op::Radius(TL, 0.0)) }
    /// Corner radius 2px.
    #[inline(always)]
    fn rounded_tl_xs(self) -> Self { self.op(Op::Radius(TL, 2.0)) }
    /// Corner radius 4px.
    #[inline(always)]
    fn rounded_tl_sm(self) -> Self { self.op(Op::Radius(TL, 4.0)) }
    /// Corner radius 6px.
    #[inline(always)]
    fn rounded_tl_md(self) -> Self { self.op(Op::Radius(TL, 6.0)) }
    /// Corner radius 8px.
    #[inline(always)]
    fn rounded_tl_lg(self) -> Self { self.op(Op::Radius(TL, 8.0)) }
    /// Corner radius 12px.
    #[inline(always)]
    fn rounded_tl_xl(self) -> Self { self.op(Op::Radius(TL, 12.0)) }
    /// Corner radius 16px.
    #[inline(always)]
    fn rounded_tl_2xl(self) -> Self { self.op(Op::Radius(TL, 16.0)) }
    /// Corner radius 24px.
    #[inline(always)]
    fn rounded_tl_3xl(self) -> Self { self.op(Op::Radius(TL, 24.0)) }
    /// Corner radius 9999px.
    #[inline(always)]
    fn rounded_tl_full(self) -> Self { self.op(Op::Radius(TL, 9999.0)) }
    /// The theme's corner radius.
    #[inline(always)]
    fn rounded_tl_theme(self) -> Self { self.op(Op::ThemeRadius(TL)) }
    /// Corner radius 0px.
    #[inline(always)]
    fn rounded_tr_none(self) -> Self { self.op(Op::Radius(TR, 0.0)) }
    /// Corner radius 2px.
    #[inline(always)]
    fn rounded_tr_xs(self) -> Self { self.op(Op::Radius(TR, 2.0)) }
    /// Corner radius 4px.
    #[inline(always)]
    fn rounded_tr_sm(self) -> Self { self.op(Op::Radius(TR, 4.0)) }
    /// Corner radius 6px.
    #[inline(always)]
    fn rounded_tr_md(self) -> Self { self.op(Op::Radius(TR, 6.0)) }
    /// Corner radius 8px.
    #[inline(always)]
    fn rounded_tr_lg(self) -> Self { self.op(Op::Radius(TR, 8.0)) }
    /// Corner radius 12px.
    #[inline(always)]
    fn rounded_tr_xl(self) -> Self { self.op(Op::Radius(TR, 12.0)) }
    /// Corner radius 16px.
    #[inline(always)]
    fn rounded_tr_2xl(self) -> Self { self.op(Op::Radius(TR, 16.0)) }
    /// Corner radius 24px.
    #[inline(always)]
    fn rounded_tr_3xl(self) -> Self { self.op(Op::Radius(TR, 24.0)) }
    /// Corner radius 9999px.
    #[inline(always)]
    fn rounded_tr_full(self) -> Self { self.op(Op::Radius(TR, 9999.0)) }
    /// The theme's corner radius.
    #[inline(always)]
    fn rounded_tr_theme(self) -> Self { self.op(Op::ThemeRadius(TR)) }
    /// Corner radius 0px.
    #[inline(always)]
    fn rounded_br_none(self) -> Self { self.op(Op::Radius(BR, 0.0)) }
    /// Corner radius 2px.
    #[inline(always)]
    fn rounded_br_xs(self) -> Self { self.op(Op::Radius(BR, 2.0)) }
    /// Corner radius 4px.
    #[inline(always)]
    fn rounded_br_sm(self) -> Self { self.op(Op::Radius(BR, 4.0)) }
    /// Corner radius 6px.
    #[inline(always)]
    fn rounded_br_md(self) -> Self { self.op(Op::Radius(BR, 6.0)) }
    /// Corner radius 8px.
    #[inline(always)]
    fn rounded_br_lg(self) -> Self { self.op(Op::Radius(BR, 8.0)) }
    /// Corner radius 12px.
    #[inline(always)]
    fn rounded_br_xl(self) -> Self { self.op(Op::Radius(BR, 12.0)) }
    /// Corner radius 16px.
    #[inline(always)]
    fn rounded_br_2xl(self) -> Self { self.op(Op::Radius(BR, 16.0)) }
    /// Corner radius 24px.
    #[inline(always)]
    fn rounded_br_3xl(self) -> Self { self.op(Op::Radius(BR, 24.0)) }
    /// Corner radius 9999px.
    #[inline(always)]
    fn rounded_br_full(self) -> Self { self.op(Op::Radius(BR, 9999.0)) }
    /// The theme's corner radius.
    #[inline(always)]
    fn rounded_br_theme(self) -> Self { self.op(Op::ThemeRadius(BR)) }
    /// Corner radius 0px.
    #[inline(always)]
    fn rounded_bl_none(self) -> Self { self.op(Op::Radius(BL, 0.0)) }
    /// Corner radius 2px.
    #[inline(always)]
    fn rounded_bl_xs(self) -> Self { self.op(Op::Radius(BL, 2.0)) }
    /// Corner radius 4px.
    #[inline(always)]
    fn rounded_bl_sm(self) -> Self { self.op(Op::Radius(BL, 4.0)) }
    /// Corner radius 6px.
    #[inline(always)]
    fn rounded_bl_md(self) -> Self { self.op(Op::Radius(BL, 6.0)) }
    /// Corner radius 8px.
    #[inline(always)]
    fn rounded_bl_lg(self) -> Self { self.op(Op::Radius(BL, 8.0)) }
    /// Corner radius 12px.
    #[inline(always)]
    fn rounded_bl_xl(self) -> Self { self.op(Op::Radius(BL, 12.0)) }
    /// Corner radius 16px.
    #[inline(always)]
    fn rounded_bl_2xl(self) -> Self { self.op(Op::Radius(BL, 16.0)) }
    /// Corner radius 24px.
    #[inline(always)]
    fn rounded_bl_3xl(self) -> Self { self.op(Op::Radius(BL, 24.0)) }
    /// Corner radius 9999px.
    #[inline(always)]
    fn rounded_bl_full(self) -> Self { self.op(Op::Radius(BL, 9999.0)) }
    /// The theme's corner radius.
    #[inline(always)]
    fn rounded_bl_theme(self) -> Self { self.op(Op::ThemeRadius(BL)) }
    /// Every corner radius.
    #[inline(always)]
    fn rounded(self, radius: Length) -> Self { match radius { Length::Px(px) => self.op(Op::Radius(TL | TR | BR | BL, px)), _ => self } }
    /// Border width 0px.
    #[inline(always)]
    fn border_0(self) -> Self { self.op(Op::BorderWidth(ALL, 0.0)) }
    /// Border width 1px.
    #[inline(always)]
    fn border_1(self) -> Self { self.op(Op::BorderWidth(ALL, 1.0)) }
    /// Border width 2px.
    #[inline(always)]
    fn border_2(self) -> Self { self.op(Op::BorderWidth(ALL, 2.0)) }
    /// Border width 3px.
    #[inline(always)]
    fn border_3(self) -> Self { self.op(Op::BorderWidth(ALL, 3.0)) }
    /// Border width 4px.
    #[inline(always)]
    fn border_4(self) -> Self { self.op(Op::BorderWidth(ALL, 4.0)) }
    /// Border width 5px.
    #[inline(always)]
    fn border_5(self) -> Self { self.op(Op::BorderWidth(ALL, 5.0)) }
    /// Border width 6px.
    #[inline(always)]
    fn border_6(self) -> Self { self.op(Op::BorderWidth(ALL, 6.0)) }
    /// Border width 7px.
    #[inline(always)]
    fn border_7(self) -> Self { self.op(Op::BorderWidth(ALL, 7.0)) }
    /// Border width 8px.
    #[inline(always)]
    fn border_8(self) -> Self { self.op(Op::BorderWidth(ALL, 8.0)) }
    /// A 1px border, as GPUI's `border_1`.
    #[inline(always)]
    fn border(self, width: Length) -> Self { match width { Length::Px(px) => self.op(Op::BorderWidth(ALL, px)), _ => self } }
    /// Border width 0px.
    #[inline(always)]
    fn border_t_0(self) -> Self { self.op(Op::BorderWidth(T, 0.0)) }
    /// Border width 1px.
    #[inline(always)]
    fn border_t_1(self) -> Self { self.op(Op::BorderWidth(T, 1.0)) }
    /// Border width 2px.
    #[inline(always)]
    fn border_t_2(self) -> Self { self.op(Op::BorderWidth(T, 2.0)) }
    /// Border width 3px.
    #[inline(always)]
    fn border_t_3(self) -> Self { self.op(Op::BorderWidth(T, 3.0)) }
    /// Border width 4px.
    #[inline(always)]
    fn border_t_4(self) -> Self { self.op(Op::BorderWidth(T, 4.0)) }
    /// Border width 5px.
    #[inline(always)]
    fn border_t_5(self) -> Self { self.op(Op::BorderWidth(T, 5.0)) }
    /// Border width 6px.
    #[inline(always)]
    fn border_t_6(self) -> Self { self.op(Op::BorderWidth(T, 6.0)) }
    /// Border width 7px.
    #[inline(always)]
    fn border_t_7(self) -> Self { self.op(Op::BorderWidth(T, 7.0)) }
    /// Border width 8px.
    #[inline(always)]
    fn border_t_8(self) -> Self { self.op(Op::BorderWidth(T, 8.0)) }
    /// A 1px border, as GPUI's `border_t_1`.
    #[inline(always)]
    fn border_t(self, width: Length) -> Self { match width { Length::Px(px) => self.op(Op::BorderWidth(T, px)), _ => self } }
    /// Border width 0px.
    #[inline(always)]
    fn border_b_0(self) -> Self { self.op(Op::BorderWidth(B, 0.0)) }
    /// Border width 1px.
    #[inline(always)]
    fn border_b_1(self) -> Self { self.op(Op::BorderWidth(B, 1.0)) }
    /// Border width 2px.
    #[inline(always)]
    fn border_b_2(self) -> Self { self.op(Op::BorderWidth(B, 2.0)) }
    /// Border width 3px.
    #[inline(always)]
    fn border_b_3(self) -> Self { self.op(Op::BorderWidth(B, 3.0)) }
    /// Border width 4px.
    #[inline(always)]
    fn border_b_4(self) -> Self { self.op(Op::BorderWidth(B, 4.0)) }
    /// Border width 5px.
    #[inline(always)]
    fn border_b_5(self) -> Self { self.op(Op::BorderWidth(B, 5.0)) }
    /// Border width 6px.
    #[inline(always)]
    fn border_b_6(self) -> Self { self.op(Op::BorderWidth(B, 6.0)) }
    /// Border width 7px.
    #[inline(always)]
    fn border_b_7(self) -> Self { self.op(Op::BorderWidth(B, 7.0)) }
    /// Border width 8px.
    #[inline(always)]
    fn border_b_8(self) -> Self { self.op(Op::BorderWidth(B, 8.0)) }
    /// A 1px border, as GPUI's `border_b_1`.
    #[inline(always)]
    fn border_b(self, width: Length) -> Self { match width { Length::Px(px) => self.op(Op::BorderWidth(B, px)), _ => self } }
    /// Border width 0px.
    #[inline(always)]
    fn border_l_0(self) -> Self { self.op(Op::BorderWidth(L, 0.0)) }
    /// Border width 1px.
    #[inline(always)]
    fn border_l_1(self) -> Self { self.op(Op::BorderWidth(L, 1.0)) }
    /// Border width 2px.
    #[inline(always)]
    fn border_l_2(self) -> Self { self.op(Op::BorderWidth(L, 2.0)) }
    /// Border width 3px.
    #[inline(always)]
    fn border_l_3(self) -> Self { self.op(Op::BorderWidth(L, 3.0)) }
    /// Border width 4px.
    #[inline(always)]
    fn border_l_4(self) -> Self { self.op(Op::BorderWidth(L, 4.0)) }
    /// Border width 5px.
    #[inline(always)]
    fn border_l_5(self) -> Self { self.op(Op::BorderWidth(L, 5.0)) }
    /// Border width 6px.
    #[inline(always)]
    fn border_l_6(self) -> Self { self.op(Op::BorderWidth(L, 6.0)) }
    /// Border width 7px.
    #[inline(always)]
    fn border_l_7(self) -> Self { self.op(Op::BorderWidth(L, 7.0)) }
    /// Border width 8px.
    #[inline(always)]
    fn border_l_8(self) -> Self { self.op(Op::BorderWidth(L, 8.0)) }
    /// A 1px border, as GPUI's `border_l_1`.
    #[inline(always)]
    fn border_l(self, width: Length) -> Self { match width { Length::Px(px) => self.op(Op::BorderWidth(L, px)), _ => self } }
    /// Border width 0px.
    #[inline(always)]
    fn border_r_0(self) -> Self { self.op(Op::BorderWidth(R, 0.0)) }
    /// Border width 1px.
    #[inline(always)]
    fn border_r_1(self) -> Self { self.op(Op::BorderWidth(R, 1.0)) }
    /// Border width 2px.
    #[inline(always)]
    fn border_r_2(self) -> Self { self.op(Op::BorderWidth(R, 2.0)) }
    /// Border width 3px.
    #[inline(always)]
    fn border_r_3(self) -> Self { self.op(Op::BorderWidth(R, 3.0)) }
    /// Border width 4px.
    #[inline(always)]
    fn border_r_4(self) -> Self { self.op(Op::BorderWidth(R, 4.0)) }
    /// Border width 5px.
    #[inline(always)]
    fn border_r_5(self) -> Self { self.op(Op::BorderWidth(R, 5.0)) }
    /// Border width 6px.
    #[inline(always)]
    fn border_r_6(self) -> Self { self.op(Op::BorderWidth(R, 6.0)) }
    /// Border width 7px.
    #[inline(always)]
    fn border_r_7(self) -> Self { self.op(Op::BorderWidth(R, 7.0)) }
    /// Border width 8px.
    #[inline(always)]
    fn border_r_8(self) -> Self { self.op(Op::BorderWidth(R, 8.0)) }
    /// A 1px border, as GPUI's `border_r_1`.
    #[inline(always)]
    fn border_r(self, width: Length) -> Self { match width { Length::Px(px) => self.op(Op::BorderWidth(R, px)), _ => self } }
    /// Border width 0px.
    #[inline(always)]
    fn border_x_0(self) -> Self { self.op(Op::BorderWidth(L | R, 0.0)) }
    /// Border width 1px.
    #[inline(always)]
    fn border_x_1(self) -> Self { self.op(Op::BorderWidth(L | R, 1.0)) }
    /// Border width 2px.
    #[inline(always)]
    fn border_x_2(self) -> Self { self.op(Op::BorderWidth(L | R, 2.0)) }
    /// Border width 3px.
    #[inline(always)]
    fn border_x_3(self) -> Self { self.op(Op::BorderWidth(L | R, 3.0)) }
    /// Border width 4px.
    #[inline(always)]
    fn border_x_4(self) -> Self { self.op(Op::BorderWidth(L | R, 4.0)) }
    /// Border width 5px.
    #[inline(always)]
    fn border_x_5(self) -> Self { self.op(Op::BorderWidth(L | R, 5.0)) }
    /// Border width 6px.
    #[inline(always)]
    fn border_x_6(self) -> Self { self.op(Op::BorderWidth(L | R, 6.0)) }
    /// Border width 7px.
    #[inline(always)]
    fn border_x_7(self) -> Self { self.op(Op::BorderWidth(L | R, 7.0)) }
    /// Border width 8px.
    #[inline(always)]
    fn border_x_8(self) -> Self { self.op(Op::BorderWidth(L | R, 8.0)) }
    /// A 1px border, as GPUI's `border_x_1`.
    #[inline(always)]
    fn border_x(self, width: Length) -> Self { match width { Length::Px(px) => self.op(Op::BorderWidth(L | R, px)), _ => self } }
    /// Border width 0px.
    #[inline(always)]
    fn border_y_0(self) -> Self { self.op(Op::BorderWidth(T | B, 0.0)) }
    /// Border width 1px.
    #[inline(always)]
    fn border_y_1(self) -> Self { self.op(Op::BorderWidth(T | B, 1.0)) }
    /// Border width 2px.
    #[inline(always)]
    fn border_y_2(self) -> Self { self.op(Op::BorderWidth(T | B, 2.0)) }
    /// Border width 3px.
    #[inline(always)]
    fn border_y_3(self) -> Self { self.op(Op::BorderWidth(T | B, 3.0)) }
    /// Border width 4px.
    #[inline(always)]
    fn border_y_4(self) -> Self { self.op(Op::BorderWidth(T | B, 4.0)) }
    /// Border width 5px.
    #[inline(always)]
    fn border_y_5(self) -> Self { self.op(Op::BorderWidth(T | B, 5.0)) }
    /// Border width 6px.
    #[inline(always)]
    fn border_y_6(self) -> Self { self.op(Op::BorderWidth(T | B, 6.0)) }
    /// Border width 7px.
    #[inline(always)]
    fn border_y_7(self) -> Self { self.op(Op::BorderWidth(T | B, 7.0)) }
    /// Border width 8px.
    #[inline(always)]
    fn border_y_8(self) -> Self { self.op(Op::BorderWidth(T | B, 8.0)) }
    /// A 1px border, as GPUI's `border_y_1`.
    #[inline(always)]
    fn border_y(self, width: Length) -> Self { match width { Length::Px(px) => self.op(Op::BorderWidth(T | B, px)), _ => self } }
    #[inline(always)]
    fn shadow_2xs(self) -> Self { self.op(Op::Shadows(vec![Shadow::drop(1.0, 2.0, 0.05)])) }
    #[inline(always)]
    fn shadow_xs(self) -> Self { self.op(Op::Shadows(vec![Shadow::drop(1.0, 2.0, 0.05)])) }
    #[inline(always)]
    fn shadow_sm(self) -> Self { self.op(Op::Shadows(vec![Shadow::drop(1.0, 3.0, 0.1)])) }
    #[inline(always)]
    fn shadow_md(self) -> Self { self.op(Op::Shadows(vec![Shadow::drop(4.0, 6.0, 0.1)])) }
    #[inline(always)]
    fn shadow_lg(self) -> Self { self.op(Op::Shadows(vec![Shadow::drop(10.0, 15.0, 0.1)])) }
    #[inline(always)]
    fn shadow_xl(self) -> Self { self.op(Op::Shadows(vec![Shadow::drop(20.0, 25.0, 0.1)])) }
    #[inline(always)]
    fn shadow_2xl(self) -> Self { self.op(Op::Shadows(vec![Shadow::drop(25.0, 50.0, 0.25)])) }
    #[inline(always)]
    fn shadow_none(self) -> Self { self.op(Op::Shadows(Vec::new())) }
    /// Move what the element draws by `x` and `y` pixels, at paint time
    /// (CSS `translate`): layout keeps its place; hit testing and
    /// assistive technology follow the drawing.
    #[inline(always)]
    fn translate(self, x: f32, y: f32) -> Self { self.op(Op::Translate(0, x)).op(Op::Translate(1, y)) }
    #[inline(always)]
    fn translate_x(self, x: f32) -> Self { self.op(Op::Translate(0, x)) }
    #[inline(always)]
    fn translate_y(self, y: f32) -> Self { self.op(Op::Translate(1, y)) }
    /// Scale what the element draws about its origin (CSS `scale`, WPF
    /// `RenderTransform`), at paint time: layout keeps its place, so it
    /// animates without relayout. A transform with a layout counterpart
    /// says which it is: `visual_` here (see `GEOMETRY.md` §2.1).
    #[inline(always)]
    fn visual_scale(self, factor: f32) -> Self { self.op(Op::Scale(3, factor)) }
    #[inline(always)]
    fn visual_scale_x(self, factor: f32) -> Self { self.op(Op::Scale(1, factor)) }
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
    fn layout_rotate(self, degrees: f32) -> Self { self.op(Op::LayoutLinear(craft_layout::Linear::rotation(crate::math::lu(degrees)))) }
    /// Scale the element's layout (WPF `LayoutTransform`): it is laid out
    /// at its own size and takes its scaled footprint in its parent.
    #[inline(always)]
    fn layout_scale(self, factor: f32) -> Self { self.op(Op::LayoutLinear(craft_layout::Linear::scale(crate::math::lu(factor), crate::math::lu(factor)))) }
    /// `layout_scale` across only.
    #[inline(always)]
    fn layout_scale_x(self, factor: f32) -> Self { self.op(Op::LayoutLinear(craft_layout::Linear::scale(crate::math::lu(factor), craft_layout::Lu::ONE))) }
    /// `layout_scale` down only.
    #[inline(always)]
    fn layout_scale_y(self, factor: f32) -> Self { self.op(Op::LayoutLinear(craft_layout::Linear::scale(craft_layout::Lu::ONE, crate::math::lu(factor)))) }
    /// Skew the element's layout by angles from the y axis (`x_degrees`) and
    /// the x axis (`y_degrees`), as CSS `skew`, before layout.
    #[inline(always)]
    fn layout_skew(self, x_degrees: f32, y_degrees: f32) -> Self { self.op(Op::LayoutLinear(craft_layout::Linear::skew(crate::math::lu(x_degrees), crate::math::lu(y_degrees)))) }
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
    fn avoid_corners(self) -> Self { self.op(Op::Containment(craft_layout::Containment::AvoidCorners)) }
    /// `avoid_corners`, item by item (`GEOMETRY.md` §4): in a row or
    /// column, only the first and last items clear the corners in full; the
    /// others take only what the rounded edge reaches past the first and
    /// last gaps, so a list's middle rows keep their width. In a grid, cell
    /// by cell: its tracks keep the whole-box insets, and an item on an
    /// edge track reaches past its cell toward that edge as far as the
    /// corners allow at its distance from them (where the grid's
    /// declarations fix how many tracks lie beyond it).
    #[inline(always)]
    fn avoid_corners_by_item(self) -> Self { self.op(Op::Containment(craft_layout::Containment::AvoidCornersPerItem)) }
    /// Flow the element's text along its outline (`GEOMETRY.md` §6): each
    /// line takes the width its rounded shape leaves over the line's band,
    /// starting at the shape's edge, so text in a round badge reads as a
    /// round block. Its lines break greedily (`craft_layout::shaped_lines`,
    /// verified); rows the shape leaves no room on are skipped, as is a row
    /// too narrow for the next word when a later row holds it, and lines
    /// past the shape take the full width. Text starts at the top: a block
    /// with more lines than the shape holds runs past it. Give it a definite
    /// height: a content-sized one is measured with box-wide lines.
    #[inline(always)]
    fn follow_shape(self) -> Self { self.op(Op::Containment(craft_layout::Containment::FollowShape)) }
    /// `follow_shape`, with the text block centred down the shape: it starts
    /// on the row that keeps every line inside the shape with the most even
    /// room above and below, as a round sticker or badge sets its words. A
    /// block too long for the shape starts at the top, as `follow_shape`;
    /// with `text_ellipsis` either ends inside the shape, its last line cut
    /// with an ellipsis.
    #[inline(always)]
    fn follow_shape_center(self) -> Self { self.op(Op::Containment(craft_layout::Containment::FollowShapeCenter)) }
    /// How a layout transform fills the space its parent gives
    /// (`GEOMETRY.md` §2.3): `Fit::MaxArea` (the default, WPF's rule) takes
    /// the largest box whose transformed bounds fit; `Fit::Scale` the
    /// largest of its aspect ratio (`aspect_ratio`), so fixed-aspect content
    /// scales uniformly. Its `Fill` sizes read the box.
    #[inline(always)]
    fn layout_fit(self, fit: craft_layout::Fit) -> Self { self.op(Op::LayoutFit(fit)) }
    /// Apply a linear map to the element's layout (WPF `LayoutTransform`
    /// without its offset): the general form of `layout_rotate`,
    /// `layout_scale` and `layout_skew`, applied after any before it.
    #[inline(always)]
    fn layout_transform(self, linear: craft_layout::Linear) -> Self { self.op(Op::LayoutLinear(linear)) }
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
    /// A color for the top border only (`border-t-color`).
    #[inline(always)]
    fn border_t_color(self, color: impl Into<Color>) -> Self { self.op(Op::BorderColor(T, color.into())) }
    #[inline(always)]
    fn border_r_color(self, color: impl Into<Color>) -> Self { self.op(Op::BorderColor(R, color.into())) }
    #[inline(always)]
    fn border_b_color(self, color: impl Into<Color>) -> Self { self.op(Op::BorderColor(B, color.into())) }
    #[inline(always)]
    fn border_l_color(self, color: impl Into<Color>) -> Self { self.op(Op::BorderColor(L, color.into())) }
}

/// GPUI-Kit's `StyledExt` helpers.
pub trait StyledExt: Styled {
    #[inline(always)]
    fn font_thin(self) -> Self { self.font_weight(FontWeight::THIN) }
    #[inline(always)]
    fn font_light(self) -> Self { self.font_weight(FontWeight::LIGHT) }
    #[inline(always)]
    fn font_normal(self) -> Self { self.font_weight(FontWeight::NORMAL) }
    #[inline(always)]
    fn font_medium(self) -> Self { self.font_weight(FontWeight::MEDIUM) }
    #[inline(always)]
    fn font_semibold(self) -> Self { self.font_weight(FontWeight::SEMIBOLD) }
    #[inline(always)]
    fn font_bold(self) -> Self { self.font_weight(FontWeight::BOLD) }
    #[inline(always)]
    fn font_extrabold(self) -> Self { self.font_weight(FontWeight::EXTRA_BOLD) }
    #[inline(always)]
    fn text_4xl(self) -> Self { self.op(Op::TextSize(36.0, Some(40.0))) }
    #[inline(always)]
    fn text_5xl(self) -> Self { self.op(Op::TextSize(48.0, Some(48.0))) }
    #[inline(always)]
    fn text_6xl(self) -> Self { self.op(Op::TextSize(60.0, Some(60.0))) }
    #[inline(always)]
    fn uppercase(self) -> Self { self.op(Op::Transform(Transform::Upper)) }
    #[inline(always)]
    fn lowercase(self) -> Self { self.op(Op::Transform(Transform::Lower)) }
    #[inline(always)]
    fn capitalize(self) -> Self { self.op(Op::Transform(Transform::Capitalize)) }
    #[inline(always)]
    fn tracking_tight(self) -> Self { self.op(Op::Tracking(-0.025)) }
    #[inline(always)]
    fn tracking_wide(self) -> Self { self.op(Op::Tracking(0.025)) }
    #[inline(always)]
    fn tracking_wider(self) -> Self { self.op(Op::Tracking(0.05)) }
    #[inline(always)]
    fn leading_none(self) -> Self { self.op(Op::Leading(LineHeight::Relative(1.0))) }
    #[inline(always)]
    fn leading_tight(self) -> Self { self.op(Op::Leading(LineHeight::Relative(1.25))) }
    #[inline(always)]
    fn leading_snug(self) -> Self { self.op(Op::Leading(LineHeight::Relative(1.375))) }
    #[inline(always)]
    fn leading_normal(self) -> Self { self.op(Op::Leading(LineHeight::Relative(1.5))) }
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
    /// The outline's width on every side.
    #[inline(always)]
    fn outline_width(self, width: f32) -> Self { self.op(Op::OutlineWidth(ALL, width)) }
    /// The outline's width on the top only, like `border-t`.
    #[inline(always)]
    fn outline_t(self, width: f32) -> Self { self.op(Op::OutlineWidth(T, width)) }
    #[inline(always)]
    fn outline_r(self, width: f32) -> Self { self.op(Op::OutlineWidth(R, width)) }
    #[inline(always)]
    fn outline_b(self, width: f32) -> Self { self.op(Op::OutlineWidth(B, width)) }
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
    #[inline(always)]
    fn outline_color(self, color: impl Into<Color>) -> Self { self.op(Op::OutlineColor(color.into())) }
    /// The gap between the border box and the outline (`outline-offset`);
    /// negative draws it inside.
    #[inline(always)]
    fn outline_offset(self, offset: f32) -> Self { self.op(Op::OutlineOffset(offset)) }
    #[inline(always)]
    fn outline_dashed(self) -> Self { self.op(Op::OutlineDashed(true)) }
    /// The popover surface of GPUI-Kit: popover colors, border, radius and shadow.
    #[inline(always)]
    fn popover_style(self) -> Self {
        let colors = crate::theme::colors();
        self.bg(colors.popover).text_color(colors.popover_foreground).border_1().border_color(colors.border).rounded_theme().shadow_lg()
    }
}

impl<T: Styled> StyledExt for T {}

impl Styled for StyleRefinement {
    #[inline(always)]
    fn style(&mut self) -> &mut StyleRefinement {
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
/// (`LAYOUT.md` §2.3): `grid().flex_wrap()` does not compile.
pub trait SequenceStyle: Styled {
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

    /// Along `axis`: a row (`Axis::X`) or a column (`Axis::Y`).
    #[inline(always)]
    fn axis(self, axis: craft_layout::Axis) -> Self {
        self.op(Op::Direction(match axis { craft_layout::Axis::X => Direction::Row, craft_layout::Axis::Y => Direction::Column }, false))
    }

    #[inline(always)]
    fn flex_row(self) -> Self { self.op(Op::Direction(Direction::Row, false)) }
    #[inline(always)]
    fn flex_row_reverse(self) -> Self { self.op(Op::Direction(Direction::Row, true)) }
    #[inline(always)]
    fn flex_col(self) -> Self { self.op(Op::Direction(Direction::Column, false)) }
    #[inline(always)]
    fn flex_col_reverse(self) -> Self { self.op(Op::Direction(Direction::Column, true)) }
    #[inline(always)]
    fn flex_wrap(self) -> Self { self.op(Op::Wrap(true)) }
    /// Wrapped lines of similar length (as `text-wrap: balance` for words):
    /// four equal items with room for three make two lines of two, not
    /// three and one. Implies `flex_wrap`.
    #[inline(always)]
    fn flex_wrap_balance(self) -> Self { self.op(Op::Wrap(true)).op(Op::WrapLines(crate::style::WrapLines { balance: true, ..crate::style::WrapLines::DEFAULT })) }
    /// How a wrap's last line is arranged when lines come before it
    /// (`LastLine::Start` keeps an incomplete last row of a centered or
    /// spread wrap at the start, like a grid's).
    #[inline(always)]
    fn wrap_last_line(self, last: craft_layout::LastLine) -> Self { self.op(Op::WrapLines(crate::style::WrapLines { last_line: last, ..crate::style::WrapLines::DEFAULT })) }
    #[inline(always)]
    fn flex_wrap_reverse(self) -> Self { self.op(Op::Wrap(true)) }
    /// Keep the items on one line.
    #[inline(always)]
    fn flex_no_wrap(self) -> Self { self.op(Op::Wrap(false)) }
    #[inline(always)]
    fn justify_start(self) -> Self { self.op(Op::Justify(Justify::Start)) }
    #[inline(always)]
    fn justify_end(self) -> Self { self.op(Op::Justify(Justify::End)) }
    #[inline(always)]
    fn justify_center(self) -> Self { self.op(Op::Justify(Justify::Center)) }
    /// Its children's horizontal alignment, whatever its direction: in a
    /// row along it, in a column across it (`justify_*` and `items_*`
    /// follow the direction instead; the CSS WG lists flexbox alignment
    /// relative to `flex-flow` among its mistakes).
    #[inline(always)]
    fn align_x(self, align: crate::style::Align) -> Self { self.op(Op::AlignAxis(0, align)) }
    /// Its children's vertical alignment, whatever its direction.
    #[inline(always)]
    fn align_y(self, align: crate::style::Align) -> Self { self.op(Op::AlignAxis(1, align)) }
    #[inline(always)]
    fn justify_between(self) -> Self { self.op(Op::Justify(Justify::Between)) }
    #[inline(always)]
    fn justify_around(self) -> Self { self.op(Op::Justify(Justify::Around)) }
    #[inline(always)]
    fn justify_evenly(self) -> Self { self.op(Op::Justify(Justify::Evenly)) }
    /// Line alignment of wrapped content; craft wraps from the start.
    #[inline(always)]
    fn content_normal(self) -> Self { self }
    #[inline(always)]
    fn content_center(self) -> Self { self }
    #[inline(always)]
    fn content_start(self) -> Self { self }
    #[inline(always)]
    fn content_end(self) -> Self { self }
    #[inline(always)]
    fn content_between(self) -> Self { self }
    #[inline(always)]
    fn content_around(self) -> Self { self }
    #[inline(always)]
    fn content_evenly(self) -> Self { self }
    #[inline(always)]
    fn content_stretch(self) -> Self { self }
}

/// A grid container's own parameters: its columns, lanes and named areas.
pub trait GridStyle: Styled {

    /// The grid's columns, as one track list: a count of equal columns
    /// (`grid_cols(3)`), or a `GridTemplate` (`list` of `Track::px`/`fr`/
    /// `minmax`, `repeat`, `auto_fill`, `auto_fit`, `subgrid`). A `Track::fr`
    /// shrinks to nothing rather than to its content, unlike CSS's `1fr`.
    #[inline(always)]
    fn grid_cols(self, columns: impl Into<craft_layout::GridTemplate>) -> Self { self.op(Op::GridColumns(columns.into().columns())) }
    /// The grid's rows, sized from its height as its columns are from its
    /// width: `Track::px`, `fr` and `minmax` (CSS `grid-template-rows`). In a
    /// grid sized by its content each `fr` row is as tall as its tallest
    /// item per `fr`. Without it the rows share the grid evenly.
    #[inline(always)]
    fn grid_rows(self, rows: &[craft_layout::Track]) -> Self {
        match craft_layout::GridTracks::new(rows) {
            Some(rows) => self.op(Op::GridRows(rows)),
            None => {
                crate::log::warn(alloc::format!("grid_rows takes 1 to {} tracks", craft_layout::MAX_GRID_TRACKS));
                self
            }
        }
    }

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

    /// This grid's named areas: items name the one they fill (`.area(key)`).
    /// Without `grid_cols`, the grid takes the template's columns.
    #[inline(always)]
    fn grid_areas(self, areas: crate::style::GridAreas) -> Self { self.op(Op::GridAreas(alloc::rc::Rc::new(areas))) }
}

/// Parameters every container with lines of items has: the gaps between
/// them, the lines drawn in those gaps, and where the items sit across a
/// line by default (a sequence's cross axis, a grid cell's vertical).
pub trait ContainerStyle: Styled {

    #[inline(always)]
    fn items_start(self) -> Self { self.op(Op::Items(Align::Start)) }
    #[inline(always)]
    fn items_end(self) -> Self { self.op(Op::Items(Align::End)) }
    #[inline(always)]
    fn items_center(self) -> Self { self.op(Op::Items(Align::Center)) }
    #[inline(always)]
    fn items_baseline(self) -> Self { self.op(Op::Items(Align::Start)) }
    #[inline(always)]
    fn items_stretch(self) -> Self { self.op(Op::Items(Align::Stretch)) }
    /// Lines in the gaps between columns (vertical lines): in a grid, along
    /// its tracks; in a row, between its items.
    #[inline(always)]
    fn column_rules(self, rule: crate::style::GapRule) -> Self { self.op(Op::GapRule(0, rule)) }
    /// Lines in the gaps between rows (horizontal lines).
    #[inline(always)]
    fn row_rules(self, rule: crate::style::GapRule) -> Self { self.op(Op::GapRule(1, rule)) }
    /// Sets the gap between children. `0`.
    #[inline(always)]
    fn gap_0(self) -> Self { self.op(Op::Gap(3, 0.0)) }
    /// Sets the gap between children. `0p5`.
    #[inline(always)]
    fn gap_0p5(self) -> Self { self.op(Op::Gap(3, 2.0)) }
    /// Sets the gap between children. `1`.
    #[inline(always)]
    fn gap_1(self) -> Self { self.op(Op::Gap(3, 4.0)) }
    /// Sets the gap between children. `1p5`.
    #[inline(always)]
    fn gap_1p5(self) -> Self { self.op(Op::Gap(3, 6.0)) }
    /// Sets the gap between children. `2`.
    #[inline(always)]
    fn gap_2(self) -> Self { self.op(Op::Gap(3, 8.0)) }
    /// Sets the gap between children. `2p5`.
    #[inline(always)]
    fn gap_2p5(self) -> Self { self.op(Op::Gap(3, 10.0)) }
    /// Sets the gap between children. `3`.
    #[inline(always)]
    fn gap_3(self) -> Self { self.op(Op::Gap(3, 12.0)) }
    /// Sets the gap between children. `3p5`.
    #[inline(always)]
    fn gap_3p5(self) -> Self { self.op(Op::Gap(3, 14.0)) }
    /// Sets the gap between children. `4`.
    #[inline(always)]
    fn gap_4(self) -> Self { self.op(Op::Gap(3, 16.0)) }
    /// Sets the gap between children. `5`.
    #[inline(always)]
    fn gap_5(self) -> Self { self.op(Op::Gap(3, 20.0)) }
    /// Sets the gap between children. `6`.
    #[inline(always)]
    fn gap_6(self) -> Self { self.op(Op::Gap(3, 24.0)) }
    /// Sets the gap between children. `7`.
    #[inline(always)]
    fn gap_7(self) -> Self { self.op(Op::Gap(3, 28.0)) }
    /// Sets the gap between children. `8`.
    #[inline(always)]
    fn gap_8(self) -> Self { self.op(Op::Gap(3, 32.0)) }
    /// Sets the gap between children. `9`.
    #[inline(always)]
    fn gap_9(self) -> Self { self.op(Op::Gap(3, 36.0)) }
    /// Sets the gap between children. `10`.
    #[inline(always)]
    fn gap_10(self) -> Self { self.op(Op::Gap(3, 40.0)) }
    /// Sets the gap between children. `11`.
    #[inline(always)]
    fn gap_11(self) -> Self { self.op(Op::Gap(3, 44.0)) }
    /// Sets the gap between children. `12`.
    #[inline(always)]
    fn gap_12(self) -> Self { self.op(Op::Gap(3, 48.0)) }
    /// Sets the gap between children. `16`.
    #[inline(always)]
    fn gap_16(self) -> Self { self.op(Op::Gap(3, 64.0)) }
    /// Sets the gap between children. `20`.
    #[inline(always)]
    fn gap_20(self) -> Self { self.op(Op::Gap(3, 80.0)) }
    /// Sets the gap between children. `24`.
    #[inline(always)]
    fn gap_24(self) -> Self { self.op(Op::Gap(3, 96.0)) }
    /// Sets the gap between children. `32`.
    #[inline(always)]
    fn gap_32(self) -> Self { self.op(Op::Gap(3, 128.0)) }
    /// Sets the gap between children. `40`.
    #[inline(always)]
    fn gap_40(self) -> Self { self.op(Op::Gap(3, 160.0)) }
    /// Sets the gap between children. `48`.
    #[inline(always)]
    fn gap_48(self) -> Self { self.op(Op::Gap(3, 192.0)) }
    /// Sets the gap between children. `56`.
    #[inline(always)]
    fn gap_56(self) -> Self { self.op(Op::Gap(3, 224.0)) }
    /// Sets the gap between children. `64`.
    #[inline(always)]
    fn gap_64(self) -> Self { self.op(Op::Gap(3, 256.0)) }
    /// Sets the gap between children. `72`.
    #[inline(always)]
    fn gap_72(self) -> Self { self.op(Op::Gap(3, 288.0)) }
    /// Sets the gap between children. `80`.
    #[inline(always)]
    fn gap_80(self) -> Self { self.op(Op::Gap(3, 320.0)) }
    /// Sets the gap between children. `96`.
    #[inline(always)]
    fn gap_96(self) -> Self { self.op(Op::Gap(3, 384.0)) }
    /// Sets the gap between children. `112`.
    #[inline(always)]
    fn gap_112(self) -> Self { self.op(Op::Gap(3, 448.0)) }
    /// Sets the gap between children. `128`.
    #[inline(always)]
    fn gap_128(self) -> Self { self.op(Op::Gap(3, 512.0)) }
    /// Sets the gap between children. `px`.
    #[inline(always)]
    fn gap_px(self) -> Self { self.op(Op::Gap(3, 1.0)) }
    /// Sets the gap between children.
    #[inline(always)]
    fn gap(self, length: Length) -> Self { match length { Length::Px(px) => self.op(Op::Gap(3, px)), _ => self } }
    /// Sets the gap between columns. `0`.
    #[inline(always)]
    fn gap_x_0(self) -> Self { self.op(Op::Gap(1, 0.0)) }
    /// Sets the gap between columns. `0p5`.
    #[inline(always)]
    fn gap_x_0p5(self) -> Self { self.op(Op::Gap(1, 2.0)) }
    /// Sets the gap between columns. `1`.
    #[inline(always)]
    fn gap_x_1(self) -> Self { self.op(Op::Gap(1, 4.0)) }
    /// Sets the gap between columns. `1p5`.
    #[inline(always)]
    fn gap_x_1p5(self) -> Self { self.op(Op::Gap(1, 6.0)) }
    /// Sets the gap between columns. `2`.
    #[inline(always)]
    fn gap_x_2(self) -> Self { self.op(Op::Gap(1, 8.0)) }
    /// Sets the gap between columns. `2p5`.
    #[inline(always)]
    fn gap_x_2p5(self) -> Self { self.op(Op::Gap(1, 10.0)) }
    /// Sets the gap between columns. `3`.
    #[inline(always)]
    fn gap_x_3(self) -> Self { self.op(Op::Gap(1, 12.0)) }
    /// Sets the gap between columns. `3p5`.
    #[inline(always)]
    fn gap_x_3p5(self) -> Self { self.op(Op::Gap(1, 14.0)) }
    /// Sets the gap between columns. `4`.
    #[inline(always)]
    fn gap_x_4(self) -> Self { self.op(Op::Gap(1, 16.0)) }
    /// Sets the gap between columns. `5`.
    #[inline(always)]
    fn gap_x_5(self) -> Self { self.op(Op::Gap(1, 20.0)) }
    /// Sets the gap between columns. `6`.
    #[inline(always)]
    fn gap_x_6(self) -> Self { self.op(Op::Gap(1, 24.0)) }
    /// Sets the gap between columns. `7`.
    #[inline(always)]
    fn gap_x_7(self) -> Self { self.op(Op::Gap(1, 28.0)) }
    /// Sets the gap between columns. `8`.
    #[inline(always)]
    fn gap_x_8(self) -> Self { self.op(Op::Gap(1, 32.0)) }
    /// Sets the gap between columns. `9`.
    #[inline(always)]
    fn gap_x_9(self) -> Self { self.op(Op::Gap(1, 36.0)) }
    /// Sets the gap between columns. `10`.
    #[inline(always)]
    fn gap_x_10(self) -> Self { self.op(Op::Gap(1, 40.0)) }
    /// Sets the gap between columns. `11`.
    #[inline(always)]
    fn gap_x_11(self) -> Self { self.op(Op::Gap(1, 44.0)) }
    /// Sets the gap between columns. `12`.
    #[inline(always)]
    fn gap_x_12(self) -> Self { self.op(Op::Gap(1, 48.0)) }
    /// Sets the gap between columns. `16`.
    #[inline(always)]
    fn gap_x_16(self) -> Self { self.op(Op::Gap(1, 64.0)) }
    /// Sets the gap between columns. `20`.
    #[inline(always)]
    fn gap_x_20(self) -> Self { self.op(Op::Gap(1, 80.0)) }
    /// Sets the gap between columns. `24`.
    #[inline(always)]
    fn gap_x_24(self) -> Self { self.op(Op::Gap(1, 96.0)) }
    /// Sets the gap between columns. `32`.
    #[inline(always)]
    fn gap_x_32(self) -> Self { self.op(Op::Gap(1, 128.0)) }
    /// Sets the gap between columns. `40`.
    #[inline(always)]
    fn gap_x_40(self) -> Self { self.op(Op::Gap(1, 160.0)) }
    /// Sets the gap between columns. `48`.
    #[inline(always)]
    fn gap_x_48(self) -> Self { self.op(Op::Gap(1, 192.0)) }
    /// Sets the gap between columns. `56`.
    #[inline(always)]
    fn gap_x_56(self) -> Self { self.op(Op::Gap(1, 224.0)) }
    /// Sets the gap between columns. `64`.
    #[inline(always)]
    fn gap_x_64(self) -> Self { self.op(Op::Gap(1, 256.0)) }
    /// Sets the gap between columns. `72`.
    #[inline(always)]
    fn gap_x_72(self) -> Self { self.op(Op::Gap(1, 288.0)) }
    /// Sets the gap between columns. `80`.
    #[inline(always)]
    fn gap_x_80(self) -> Self { self.op(Op::Gap(1, 320.0)) }
    /// Sets the gap between columns. `96`.
    #[inline(always)]
    fn gap_x_96(self) -> Self { self.op(Op::Gap(1, 384.0)) }
    /// Sets the gap between columns. `112`.
    #[inline(always)]
    fn gap_x_112(self) -> Self { self.op(Op::Gap(1, 448.0)) }
    /// Sets the gap between columns. `128`.
    #[inline(always)]
    fn gap_x_128(self) -> Self { self.op(Op::Gap(1, 512.0)) }
    /// Sets the gap between columns. `px`.
    #[inline(always)]
    fn gap_x_px(self) -> Self { self.op(Op::Gap(1, 1.0)) }
    /// Sets the gap between columns.
    #[inline(always)]
    fn gap_x(self, length: Length) -> Self { match length { Length::Px(px) => self.op(Op::Gap(1, px)), _ => self } }
    /// Sets the gap between rows. `0`.
    #[inline(always)]
    fn gap_y_0(self) -> Self { self.op(Op::Gap(2, 0.0)) }
    /// Sets the gap between rows. `0p5`.
    #[inline(always)]
    fn gap_y_0p5(self) -> Self { self.op(Op::Gap(2, 2.0)) }
    /// Sets the gap between rows. `1`.
    #[inline(always)]
    fn gap_y_1(self) -> Self { self.op(Op::Gap(2, 4.0)) }
    /// Sets the gap between rows. `1p5`.
    #[inline(always)]
    fn gap_y_1p5(self) -> Self { self.op(Op::Gap(2, 6.0)) }
    /// Sets the gap between rows. `2`.
    #[inline(always)]
    fn gap_y_2(self) -> Self { self.op(Op::Gap(2, 8.0)) }
    /// Sets the gap between rows. `2p5`.
    #[inline(always)]
    fn gap_y_2p5(self) -> Self { self.op(Op::Gap(2, 10.0)) }
    /// Sets the gap between rows. `3`.
    #[inline(always)]
    fn gap_y_3(self) -> Self { self.op(Op::Gap(2, 12.0)) }
    /// Sets the gap between rows. `3p5`.
    #[inline(always)]
    fn gap_y_3p5(self) -> Self { self.op(Op::Gap(2, 14.0)) }
    /// Sets the gap between rows. `4`.
    #[inline(always)]
    fn gap_y_4(self) -> Self { self.op(Op::Gap(2, 16.0)) }
    /// Sets the gap between rows. `5`.
    #[inline(always)]
    fn gap_y_5(self) -> Self { self.op(Op::Gap(2, 20.0)) }
    /// Sets the gap between rows. `6`.
    #[inline(always)]
    fn gap_y_6(self) -> Self { self.op(Op::Gap(2, 24.0)) }
    /// Sets the gap between rows. `7`.
    #[inline(always)]
    fn gap_y_7(self) -> Self { self.op(Op::Gap(2, 28.0)) }
    /// Sets the gap between rows. `8`.
    #[inline(always)]
    fn gap_y_8(self) -> Self { self.op(Op::Gap(2, 32.0)) }
    /// Sets the gap between rows. `9`.
    #[inline(always)]
    fn gap_y_9(self) -> Self { self.op(Op::Gap(2, 36.0)) }
    /// Sets the gap between rows. `10`.
    #[inline(always)]
    fn gap_y_10(self) -> Self { self.op(Op::Gap(2, 40.0)) }
    /// Sets the gap between rows. `11`.
    #[inline(always)]
    fn gap_y_11(self) -> Self { self.op(Op::Gap(2, 44.0)) }
    /// Sets the gap between rows. `12`.
    #[inline(always)]
    fn gap_y_12(self) -> Self { self.op(Op::Gap(2, 48.0)) }
    /// Sets the gap between rows. `16`.
    #[inline(always)]
    fn gap_y_16(self) -> Self { self.op(Op::Gap(2, 64.0)) }
    /// Sets the gap between rows. `20`.
    #[inline(always)]
    fn gap_y_20(self) -> Self { self.op(Op::Gap(2, 80.0)) }
    /// Sets the gap between rows. `24`.
    #[inline(always)]
    fn gap_y_24(self) -> Self { self.op(Op::Gap(2, 96.0)) }
    /// Sets the gap between rows. `32`.
    #[inline(always)]
    fn gap_y_32(self) -> Self { self.op(Op::Gap(2, 128.0)) }
    /// Sets the gap between rows. `40`.
    #[inline(always)]
    fn gap_y_40(self) -> Self { self.op(Op::Gap(2, 160.0)) }
    /// Sets the gap between rows. `48`.
    #[inline(always)]
    fn gap_y_48(self) -> Self { self.op(Op::Gap(2, 192.0)) }
    /// Sets the gap between rows. `56`.
    #[inline(always)]
    fn gap_y_56(self) -> Self { self.op(Op::Gap(2, 224.0)) }
    /// Sets the gap between rows. `64`.
    #[inline(always)]
    fn gap_y_64(self) -> Self { self.op(Op::Gap(2, 256.0)) }
    /// Sets the gap between rows. `72`.
    #[inline(always)]
    fn gap_y_72(self) -> Self { self.op(Op::Gap(2, 288.0)) }
    /// Sets the gap between rows. `80`.
    #[inline(always)]
    fn gap_y_80(self) -> Self { self.op(Op::Gap(2, 320.0)) }
    /// Sets the gap between rows. `96`.
    #[inline(always)]
    fn gap_y_96(self) -> Self { self.op(Op::Gap(2, 384.0)) }
    /// Sets the gap between rows. `112`.
    #[inline(always)]
    fn gap_y_112(self) -> Self { self.op(Op::Gap(2, 448.0)) }
    /// Sets the gap between rows. `128`.
    #[inline(always)]
    fn gap_y_128(self) -> Self { self.op(Op::Gap(2, 512.0)) }
    /// Sets the gap between rows. `px`.
    #[inline(always)]
    fn gap_y_px(self) -> Self { self.op(Op::Gap(2, 1.0)) }
    /// Sets the gap between rows.
    #[inline(always)]
    fn gap_y(self, length: Length) -> Self { match length { Length::Px(px) => self.op(Op::Gap(2, px)), _ => self } }
}

/// An item under construction: what a parent says about one child
/// (`.item(child, |it| ..)`), typed by the parent's arrangement. Each call
/// records an operation in the item's refinement.
pub trait ItemOps: Sized {
    #[doc(hidden)]
    fn op(self, op: Op) -> Self;
}

/// Margins around an item: in a sequence or a grid they space it from its
/// neighbors; out of flow (`.overlay`) they move it from its insets, as CSS
/// moves an absolutely positioned box.
pub trait Margins: ItemOps {
    /// Sets the margin. `0`.
    #[inline(always)]
    fn m_0(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(0.0))) }
    /// Sets the margin. `0`.
    #[inline(always)]
    fn m_neg_0(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-0.0))) }
    /// Sets the margin. `0p5`.
    #[inline(always)]
    fn m_0p5(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(2.0))) }
    /// Sets the margin. `0p5`.
    #[inline(always)]
    fn m_neg_0p5(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-2.0))) }
    /// Sets the margin. `1`.
    #[inline(always)]
    fn m_1(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(4.0))) }
    /// Sets the margin. `1`.
    #[inline(always)]
    fn m_neg_1(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-4.0))) }
    /// Sets the margin. `1p5`.
    #[inline(always)]
    fn m_1p5(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(6.0))) }
    /// Sets the margin. `1p5`.
    #[inline(always)]
    fn m_neg_1p5(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-6.0))) }
    /// Sets the margin. `2`.
    #[inline(always)]
    fn m_2(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(8.0))) }
    /// Sets the margin. `2`.
    #[inline(always)]
    fn m_neg_2(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-8.0))) }
    /// Sets the margin. `2p5`.
    #[inline(always)]
    fn m_2p5(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(10.0))) }
    /// Sets the margin. `2p5`.
    #[inline(always)]
    fn m_neg_2p5(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-10.0))) }
    /// Sets the margin. `3`.
    #[inline(always)]
    fn m_3(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(12.0))) }
    /// Sets the margin. `3`.
    #[inline(always)]
    fn m_neg_3(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-12.0))) }
    /// Sets the margin. `3p5`.
    #[inline(always)]
    fn m_3p5(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(14.0))) }
    /// Sets the margin. `3p5`.
    #[inline(always)]
    fn m_neg_3p5(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-14.0))) }
    /// Sets the margin. `4`.
    #[inline(always)]
    fn m_4(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(16.0))) }
    /// Sets the margin. `4`.
    #[inline(always)]
    fn m_neg_4(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-16.0))) }
    /// Sets the margin. `5`.
    #[inline(always)]
    fn m_5(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(20.0))) }
    /// Sets the margin. `5`.
    #[inline(always)]
    fn m_neg_5(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-20.0))) }
    /// Sets the margin. `6`.
    #[inline(always)]
    fn m_6(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(24.0))) }
    /// Sets the margin. `6`.
    #[inline(always)]
    fn m_neg_6(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-24.0))) }
    /// Sets the margin. `7`.
    #[inline(always)]
    fn m_7(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(28.0))) }
    /// Sets the margin. `7`.
    #[inline(always)]
    fn m_neg_7(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-28.0))) }
    /// Sets the margin. `8`.
    #[inline(always)]
    fn m_8(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(32.0))) }
    /// Sets the margin. `8`.
    #[inline(always)]
    fn m_neg_8(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-32.0))) }
    /// Sets the margin. `9`.
    #[inline(always)]
    fn m_9(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(36.0))) }
    /// Sets the margin. `9`.
    #[inline(always)]
    fn m_neg_9(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-36.0))) }
    /// Sets the margin. `10`.
    #[inline(always)]
    fn m_10(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(40.0))) }
    /// Sets the margin. `10`.
    #[inline(always)]
    fn m_neg_10(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-40.0))) }
    /// Sets the margin. `11`.
    #[inline(always)]
    fn m_11(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(44.0))) }
    /// Sets the margin. `11`.
    #[inline(always)]
    fn m_neg_11(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-44.0))) }
    /// Sets the margin. `12`.
    #[inline(always)]
    fn m_12(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(48.0))) }
    /// Sets the margin. `12`.
    #[inline(always)]
    fn m_neg_12(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-48.0))) }
    /// Sets the margin. `16`.
    #[inline(always)]
    fn m_16(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(64.0))) }
    /// Sets the margin. `16`.
    #[inline(always)]
    fn m_neg_16(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-64.0))) }
    /// Sets the margin. `20`.
    #[inline(always)]
    fn m_20(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(80.0))) }
    /// Sets the margin. `20`.
    #[inline(always)]
    fn m_neg_20(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-80.0))) }
    /// Sets the margin. `24`.
    #[inline(always)]
    fn m_24(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(96.0))) }
    /// Sets the margin. `24`.
    #[inline(always)]
    fn m_neg_24(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-96.0))) }
    /// Sets the margin. `32`.
    #[inline(always)]
    fn m_32(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(128.0))) }
    /// Sets the margin. `32`.
    #[inline(always)]
    fn m_neg_32(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-128.0))) }
    /// Sets the margin. `40`.
    #[inline(always)]
    fn m_40(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(160.0))) }
    /// Sets the margin. `40`.
    #[inline(always)]
    fn m_neg_40(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-160.0))) }
    /// Sets the margin. `48`.
    #[inline(always)]
    fn m_48(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(192.0))) }
    /// Sets the margin. `48`.
    #[inline(always)]
    fn m_neg_48(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-192.0))) }
    /// Sets the margin. `56`.
    #[inline(always)]
    fn m_56(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(224.0))) }
    /// Sets the margin. `56`.
    #[inline(always)]
    fn m_neg_56(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-224.0))) }
    /// Sets the margin. `64`.
    #[inline(always)]
    fn m_64(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(256.0))) }
    /// Sets the margin. `64`.
    #[inline(always)]
    fn m_neg_64(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-256.0))) }
    /// Sets the margin. `72`.
    #[inline(always)]
    fn m_72(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(288.0))) }
    /// Sets the margin. `72`.
    #[inline(always)]
    fn m_neg_72(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-288.0))) }
    /// Sets the margin. `80`.
    #[inline(always)]
    fn m_80(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(320.0))) }
    /// Sets the margin. `80`.
    #[inline(always)]
    fn m_neg_80(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-320.0))) }
    /// Sets the margin. `96`.
    #[inline(always)]
    fn m_96(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(384.0))) }
    /// Sets the margin. `96`.
    #[inline(always)]
    fn m_neg_96(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-384.0))) }
    /// Sets the margin. `112`.
    #[inline(always)]
    fn m_112(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(448.0))) }
    /// Sets the margin. `112`.
    #[inline(always)]
    fn m_neg_112(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-448.0))) }
    /// Sets the margin. `128`.
    #[inline(always)]
    fn m_128(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(512.0))) }
    /// Sets the margin. `128`.
    #[inline(always)]
    fn m_neg_128(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-512.0))) }
    /// Sets the margin. `auto`.
    #[inline(always)]
    fn m_auto(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Auto)) }
    /// Sets the margin. `px`.
    #[inline(always)]
    fn m_px(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(1.0))) }
    /// Sets the margin. `px`.
    #[inline(always)]
    fn m_neg_px(self) -> Self { self.op(Op::Margin(ALL, MarginValue::Px(-1.0))) }
    /// Sets the margin.
    #[inline(always)]
    fn m(self, length: Length) -> Self { match length { Length::Px(px) => self.op(Op::Margin(ALL, MarginValue::Px(px))), Length::Auto => self.op(Op::Margin(ALL, MarginValue::Auto)), _ => self } }
    /// Sets the top margin. `0`.
    #[inline(always)]
    fn mt_0(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(0.0))) }
    /// Sets the top margin. `0`.
    #[inline(always)]
    fn mt_neg_0(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-0.0))) }
    /// Sets the top margin. `0p5`.
    #[inline(always)]
    fn mt_0p5(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(2.0))) }
    /// Sets the top margin. `0p5`.
    #[inline(always)]
    fn mt_neg_0p5(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-2.0))) }
    /// Sets the top margin. `1`.
    #[inline(always)]
    fn mt_1(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(4.0))) }
    /// Sets the top margin. `1`.
    #[inline(always)]
    fn mt_neg_1(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-4.0))) }
    /// Sets the top margin. `1p5`.
    #[inline(always)]
    fn mt_1p5(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(6.0))) }
    /// Sets the top margin. `1p5`.
    #[inline(always)]
    fn mt_neg_1p5(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-6.0))) }
    /// Sets the top margin. `2`.
    #[inline(always)]
    fn mt_2(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(8.0))) }
    /// Sets the top margin. `2`.
    #[inline(always)]
    fn mt_neg_2(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-8.0))) }
    /// Sets the top margin. `2p5`.
    #[inline(always)]
    fn mt_2p5(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(10.0))) }
    /// Sets the top margin. `2p5`.
    #[inline(always)]
    fn mt_neg_2p5(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-10.0))) }
    /// Sets the top margin. `3`.
    #[inline(always)]
    fn mt_3(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(12.0))) }
    /// Sets the top margin. `3`.
    #[inline(always)]
    fn mt_neg_3(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-12.0))) }
    /// Sets the top margin. `3p5`.
    #[inline(always)]
    fn mt_3p5(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(14.0))) }
    /// Sets the top margin. `3p5`.
    #[inline(always)]
    fn mt_neg_3p5(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-14.0))) }
    /// Sets the top margin. `4`.
    #[inline(always)]
    fn mt_4(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(16.0))) }
    /// Sets the top margin. `4`.
    #[inline(always)]
    fn mt_neg_4(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-16.0))) }
    /// Sets the top margin. `5`.
    #[inline(always)]
    fn mt_5(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(20.0))) }
    /// Sets the top margin. `5`.
    #[inline(always)]
    fn mt_neg_5(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-20.0))) }
    /// Sets the top margin. `6`.
    #[inline(always)]
    fn mt_6(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(24.0))) }
    /// Sets the top margin. `6`.
    #[inline(always)]
    fn mt_neg_6(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-24.0))) }
    /// Sets the top margin. `7`.
    #[inline(always)]
    fn mt_7(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(28.0))) }
    /// Sets the top margin. `7`.
    #[inline(always)]
    fn mt_neg_7(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-28.0))) }
    /// Sets the top margin. `8`.
    #[inline(always)]
    fn mt_8(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(32.0))) }
    /// Sets the top margin. `8`.
    #[inline(always)]
    fn mt_neg_8(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-32.0))) }
    /// Sets the top margin. `9`.
    #[inline(always)]
    fn mt_9(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(36.0))) }
    /// Sets the top margin. `9`.
    #[inline(always)]
    fn mt_neg_9(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-36.0))) }
    /// Sets the top margin. `10`.
    #[inline(always)]
    fn mt_10(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(40.0))) }
    /// Sets the top margin. `10`.
    #[inline(always)]
    fn mt_neg_10(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-40.0))) }
    /// Sets the top margin. `11`.
    #[inline(always)]
    fn mt_11(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(44.0))) }
    /// Sets the top margin. `11`.
    #[inline(always)]
    fn mt_neg_11(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-44.0))) }
    /// Sets the top margin. `12`.
    #[inline(always)]
    fn mt_12(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(48.0))) }
    /// Sets the top margin. `12`.
    #[inline(always)]
    fn mt_neg_12(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-48.0))) }
    /// Sets the top margin. `16`.
    #[inline(always)]
    fn mt_16(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(64.0))) }
    /// Sets the top margin. `16`.
    #[inline(always)]
    fn mt_neg_16(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-64.0))) }
    /// Sets the top margin. `20`.
    #[inline(always)]
    fn mt_20(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(80.0))) }
    /// Sets the top margin. `20`.
    #[inline(always)]
    fn mt_neg_20(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-80.0))) }
    /// Sets the top margin. `24`.
    #[inline(always)]
    fn mt_24(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(96.0))) }
    /// Sets the top margin. `24`.
    #[inline(always)]
    fn mt_neg_24(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-96.0))) }
    /// Sets the top margin. `32`.
    #[inline(always)]
    fn mt_32(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(128.0))) }
    /// Sets the top margin. `32`.
    #[inline(always)]
    fn mt_neg_32(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-128.0))) }
    /// Sets the top margin. `40`.
    #[inline(always)]
    fn mt_40(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(160.0))) }
    /// Sets the top margin. `40`.
    #[inline(always)]
    fn mt_neg_40(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-160.0))) }
    /// Sets the top margin. `48`.
    #[inline(always)]
    fn mt_48(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(192.0))) }
    /// Sets the top margin. `48`.
    #[inline(always)]
    fn mt_neg_48(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-192.0))) }
    /// Sets the top margin. `56`.
    #[inline(always)]
    fn mt_56(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(224.0))) }
    /// Sets the top margin. `56`.
    #[inline(always)]
    fn mt_neg_56(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-224.0))) }
    /// Sets the top margin. `64`.
    #[inline(always)]
    fn mt_64(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(256.0))) }
    /// Sets the top margin. `64`.
    #[inline(always)]
    fn mt_neg_64(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-256.0))) }
    /// Sets the top margin. `72`.
    #[inline(always)]
    fn mt_72(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(288.0))) }
    /// Sets the top margin. `72`.
    #[inline(always)]
    fn mt_neg_72(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-288.0))) }
    /// Sets the top margin. `80`.
    #[inline(always)]
    fn mt_80(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(320.0))) }
    /// Sets the top margin. `80`.
    #[inline(always)]
    fn mt_neg_80(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-320.0))) }
    /// Sets the top margin. `96`.
    #[inline(always)]
    fn mt_96(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(384.0))) }
    /// Sets the top margin. `96`.
    #[inline(always)]
    fn mt_neg_96(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-384.0))) }
    /// Sets the top margin. `112`.
    #[inline(always)]
    fn mt_112(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(448.0))) }
    /// Sets the top margin. `112`.
    #[inline(always)]
    fn mt_neg_112(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-448.0))) }
    /// Sets the top margin. `128`.
    #[inline(always)]
    fn mt_128(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(512.0))) }
    /// Sets the top margin. `128`.
    #[inline(always)]
    fn mt_neg_128(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-512.0))) }
    /// Sets the top margin. `auto`.
    #[inline(always)]
    fn mt_auto(self) -> Self { self.op(Op::Margin(T, MarginValue::Auto)) }
    /// Sets the top margin. `px`.
    #[inline(always)]
    fn mt_px(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(1.0))) }
    /// Sets the top margin. `px`.
    #[inline(always)]
    fn mt_neg_px(self) -> Self { self.op(Op::Margin(T, MarginValue::Px(-1.0))) }
    /// Sets the top margin.
    #[inline(always)]
    fn mt(self, length: Length) -> Self { match length { Length::Px(px) => self.op(Op::Margin(T, MarginValue::Px(px))), Length::Auto => self.op(Op::Margin(T, MarginValue::Auto)), _ => self } }
    /// Sets the bottom margin. `0`.
    #[inline(always)]
    fn mb_0(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(0.0))) }
    /// Sets the bottom margin. `0`.
    #[inline(always)]
    fn mb_neg_0(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-0.0))) }
    /// Sets the bottom margin. `0p5`.
    #[inline(always)]
    fn mb_0p5(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(2.0))) }
    /// Sets the bottom margin. `0p5`.
    #[inline(always)]
    fn mb_neg_0p5(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-2.0))) }
    /// Sets the bottom margin. `1`.
    #[inline(always)]
    fn mb_1(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(4.0))) }
    /// Sets the bottom margin. `1`.
    #[inline(always)]
    fn mb_neg_1(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-4.0))) }
    /// Sets the bottom margin. `1p5`.
    #[inline(always)]
    fn mb_1p5(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(6.0))) }
    /// Sets the bottom margin. `1p5`.
    #[inline(always)]
    fn mb_neg_1p5(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-6.0))) }
    /// Sets the bottom margin. `2`.
    #[inline(always)]
    fn mb_2(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(8.0))) }
    /// Sets the bottom margin. `2`.
    #[inline(always)]
    fn mb_neg_2(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-8.0))) }
    /// Sets the bottom margin. `2p5`.
    #[inline(always)]
    fn mb_2p5(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(10.0))) }
    /// Sets the bottom margin. `2p5`.
    #[inline(always)]
    fn mb_neg_2p5(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-10.0))) }
    /// Sets the bottom margin. `3`.
    #[inline(always)]
    fn mb_3(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(12.0))) }
    /// Sets the bottom margin. `3`.
    #[inline(always)]
    fn mb_neg_3(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-12.0))) }
    /// Sets the bottom margin. `3p5`.
    #[inline(always)]
    fn mb_3p5(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(14.0))) }
    /// Sets the bottom margin. `3p5`.
    #[inline(always)]
    fn mb_neg_3p5(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-14.0))) }
    /// Sets the bottom margin. `4`.
    #[inline(always)]
    fn mb_4(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(16.0))) }
    /// Sets the bottom margin. `4`.
    #[inline(always)]
    fn mb_neg_4(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-16.0))) }
    /// Sets the bottom margin. `5`.
    #[inline(always)]
    fn mb_5(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(20.0))) }
    /// Sets the bottom margin. `5`.
    #[inline(always)]
    fn mb_neg_5(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-20.0))) }
    /// Sets the bottom margin. `6`.
    #[inline(always)]
    fn mb_6(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(24.0))) }
    /// Sets the bottom margin. `6`.
    #[inline(always)]
    fn mb_neg_6(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-24.0))) }
    /// Sets the bottom margin. `7`.
    #[inline(always)]
    fn mb_7(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(28.0))) }
    /// Sets the bottom margin. `7`.
    #[inline(always)]
    fn mb_neg_7(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-28.0))) }
    /// Sets the bottom margin. `8`.
    #[inline(always)]
    fn mb_8(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(32.0))) }
    /// Sets the bottom margin. `8`.
    #[inline(always)]
    fn mb_neg_8(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-32.0))) }
    /// Sets the bottom margin. `9`.
    #[inline(always)]
    fn mb_9(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(36.0))) }
    /// Sets the bottom margin. `9`.
    #[inline(always)]
    fn mb_neg_9(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-36.0))) }
    /// Sets the bottom margin. `10`.
    #[inline(always)]
    fn mb_10(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(40.0))) }
    /// Sets the bottom margin. `10`.
    #[inline(always)]
    fn mb_neg_10(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-40.0))) }
    /// Sets the bottom margin. `11`.
    #[inline(always)]
    fn mb_11(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(44.0))) }
    /// Sets the bottom margin. `11`.
    #[inline(always)]
    fn mb_neg_11(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-44.0))) }
    /// Sets the bottom margin. `12`.
    #[inline(always)]
    fn mb_12(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(48.0))) }
    /// Sets the bottom margin. `12`.
    #[inline(always)]
    fn mb_neg_12(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-48.0))) }
    /// Sets the bottom margin. `16`.
    #[inline(always)]
    fn mb_16(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(64.0))) }
    /// Sets the bottom margin. `16`.
    #[inline(always)]
    fn mb_neg_16(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-64.0))) }
    /// Sets the bottom margin. `20`.
    #[inline(always)]
    fn mb_20(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(80.0))) }
    /// Sets the bottom margin. `20`.
    #[inline(always)]
    fn mb_neg_20(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-80.0))) }
    /// Sets the bottom margin. `24`.
    #[inline(always)]
    fn mb_24(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(96.0))) }
    /// Sets the bottom margin. `24`.
    #[inline(always)]
    fn mb_neg_24(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-96.0))) }
    /// Sets the bottom margin. `32`.
    #[inline(always)]
    fn mb_32(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(128.0))) }
    /// Sets the bottom margin. `32`.
    #[inline(always)]
    fn mb_neg_32(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-128.0))) }
    /// Sets the bottom margin. `40`.
    #[inline(always)]
    fn mb_40(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(160.0))) }
    /// Sets the bottom margin. `40`.
    #[inline(always)]
    fn mb_neg_40(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-160.0))) }
    /// Sets the bottom margin. `48`.
    #[inline(always)]
    fn mb_48(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(192.0))) }
    /// Sets the bottom margin. `48`.
    #[inline(always)]
    fn mb_neg_48(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-192.0))) }
    /// Sets the bottom margin. `56`.
    #[inline(always)]
    fn mb_56(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(224.0))) }
    /// Sets the bottom margin. `56`.
    #[inline(always)]
    fn mb_neg_56(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-224.0))) }
    /// Sets the bottom margin. `64`.
    #[inline(always)]
    fn mb_64(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(256.0))) }
    /// Sets the bottom margin. `64`.
    #[inline(always)]
    fn mb_neg_64(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-256.0))) }
    /// Sets the bottom margin. `72`.
    #[inline(always)]
    fn mb_72(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(288.0))) }
    /// Sets the bottom margin. `72`.
    #[inline(always)]
    fn mb_neg_72(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-288.0))) }
    /// Sets the bottom margin. `80`.
    #[inline(always)]
    fn mb_80(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(320.0))) }
    /// Sets the bottom margin. `80`.
    #[inline(always)]
    fn mb_neg_80(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-320.0))) }
    /// Sets the bottom margin. `96`.
    #[inline(always)]
    fn mb_96(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(384.0))) }
    /// Sets the bottom margin. `96`.
    #[inline(always)]
    fn mb_neg_96(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-384.0))) }
    /// Sets the bottom margin. `112`.
    #[inline(always)]
    fn mb_112(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(448.0))) }
    /// Sets the bottom margin. `112`.
    #[inline(always)]
    fn mb_neg_112(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-448.0))) }
    /// Sets the bottom margin. `128`.
    #[inline(always)]
    fn mb_128(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(512.0))) }
    /// Sets the bottom margin. `128`.
    #[inline(always)]
    fn mb_neg_128(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-512.0))) }
    /// Sets the bottom margin. `auto`.
    #[inline(always)]
    fn mb_auto(self) -> Self { self.op(Op::Margin(B, MarginValue::Auto)) }
    /// Sets the bottom margin. `px`.
    #[inline(always)]
    fn mb_px(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(1.0))) }
    /// Sets the bottom margin. `px`.
    #[inline(always)]
    fn mb_neg_px(self) -> Self { self.op(Op::Margin(B, MarginValue::Px(-1.0))) }
    /// Sets the bottom margin.
    #[inline(always)]
    fn mb(self, length: Length) -> Self { match length { Length::Px(px) => self.op(Op::Margin(B, MarginValue::Px(px))), Length::Auto => self.op(Op::Margin(B, MarginValue::Auto)), _ => self } }
    /// Sets the left margin. `0`.
    #[inline(always)]
    fn ml_0(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(0.0))) }
    /// Sets the left margin. `0`.
    #[inline(always)]
    fn ml_neg_0(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-0.0))) }
    /// Sets the left margin. `0p5`.
    #[inline(always)]
    fn ml_0p5(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(2.0))) }
    /// Sets the left margin. `0p5`.
    #[inline(always)]
    fn ml_neg_0p5(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-2.0))) }
    /// Sets the left margin. `1`.
    #[inline(always)]
    fn ml_1(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(4.0))) }
    /// Sets the left margin. `1`.
    #[inline(always)]
    fn ml_neg_1(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-4.0))) }
    /// Sets the left margin. `1p5`.
    #[inline(always)]
    fn ml_1p5(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(6.0))) }
    /// Sets the left margin. `1p5`.
    #[inline(always)]
    fn ml_neg_1p5(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-6.0))) }
    /// Sets the left margin. `2`.
    #[inline(always)]
    fn ml_2(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(8.0))) }
    /// Sets the left margin. `2`.
    #[inline(always)]
    fn ml_neg_2(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-8.0))) }
    /// Sets the left margin. `2p5`.
    #[inline(always)]
    fn ml_2p5(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(10.0))) }
    /// Sets the left margin. `2p5`.
    #[inline(always)]
    fn ml_neg_2p5(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-10.0))) }
    /// Sets the left margin. `3`.
    #[inline(always)]
    fn ml_3(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(12.0))) }
    /// Sets the left margin. `3`.
    #[inline(always)]
    fn ml_neg_3(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-12.0))) }
    /// Sets the left margin. `3p5`.
    #[inline(always)]
    fn ml_3p5(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(14.0))) }
    /// Sets the left margin. `3p5`.
    #[inline(always)]
    fn ml_neg_3p5(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-14.0))) }
    /// Sets the left margin. `4`.
    #[inline(always)]
    fn ml_4(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(16.0))) }
    /// Sets the left margin. `4`.
    #[inline(always)]
    fn ml_neg_4(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-16.0))) }
    /// Sets the left margin. `5`.
    #[inline(always)]
    fn ml_5(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(20.0))) }
    /// Sets the left margin. `5`.
    #[inline(always)]
    fn ml_neg_5(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-20.0))) }
    /// Sets the left margin. `6`.
    #[inline(always)]
    fn ml_6(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(24.0))) }
    /// Sets the left margin. `6`.
    #[inline(always)]
    fn ml_neg_6(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-24.0))) }
    /// Sets the left margin. `7`.
    #[inline(always)]
    fn ml_7(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(28.0))) }
    /// Sets the left margin. `7`.
    #[inline(always)]
    fn ml_neg_7(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-28.0))) }
    /// Sets the left margin. `8`.
    #[inline(always)]
    fn ml_8(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(32.0))) }
    /// Sets the left margin. `8`.
    #[inline(always)]
    fn ml_neg_8(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-32.0))) }
    /// Sets the left margin. `9`.
    #[inline(always)]
    fn ml_9(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(36.0))) }
    /// Sets the left margin. `9`.
    #[inline(always)]
    fn ml_neg_9(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-36.0))) }
    /// Sets the left margin. `10`.
    #[inline(always)]
    fn ml_10(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(40.0))) }
    /// Sets the left margin. `10`.
    #[inline(always)]
    fn ml_neg_10(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-40.0))) }
    /// Sets the left margin. `11`.
    #[inline(always)]
    fn ml_11(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(44.0))) }
    /// Sets the left margin. `11`.
    #[inline(always)]
    fn ml_neg_11(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-44.0))) }
    /// Sets the left margin. `12`.
    #[inline(always)]
    fn ml_12(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(48.0))) }
    /// Sets the left margin. `12`.
    #[inline(always)]
    fn ml_neg_12(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-48.0))) }
    /// Sets the left margin. `16`.
    #[inline(always)]
    fn ml_16(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(64.0))) }
    /// Sets the left margin. `16`.
    #[inline(always)]
    fn ml_neg_16(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-64.0))) }
    /// Sets the left margin. `20`.
    #[inline(always)]
    fn ml_20(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(80.0))) }
    /// Sets the left margin. `20`.
    #[inline(always)]
    fn ml_neg_20(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-80.0))) }
    /// Sets the left margin. `24`.
    #[inline(always)]
    fn ml_24(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(96.0))) }
    /// Sets the left margin. `24`.
    #[inline(always)]
    fn ml_neg_24(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-96.0))) }
    /// Sets the left margin. `32`.
    #[inline(always)]
    fn ml_32(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(128.0))) }
    /// Sets the left margin. `32`.
    #[inline(always)]
    fn ml_neg_32(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-128.0))) }
    /// Sets the left margin. `40`.
    #[inline(always)]
    fn ml_40(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(160.0))) }
    /// Sets the left margin. `40`.
    #[inline(always)]
    fn ml_neg_40(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-160.0))) }
    /// Sets the left margin. `48`.
    #[inline(always)]
    fn ml_48(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(192.0))) }
    /// Sets the left margin. `48`.
    #[inline(always)]
    fn ml_neg_48(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-192.0))) }
    /// Sets the left margin. `56`.
    #[inline(always)]
    fn ml_56(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(224.0))) }
    /// Sets the left margin. `56`.
    #[inline(always)]
    fn ml_neg_56(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-224.0))) }
    /// Sets the left margin. `64`.
    #[inline(always)]
    fn ml_64(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(256.0))) }
    /// Sets the left margin. `64`.
    #[inline(always)]
    fn ml_neg_64(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-256.0))) }
    /// Sets the left margin. `72`.
    #[inline(always)]
    fn ml_72(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(288.0))) }
    /// Sets the left margin. `72`.
    #[inline(always)]
    fn ml_neg_72(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-288.0))) }
    /// Sets the left margin. `80`.
    #[inline(always)]
    fn ml_80(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(320.0))) }
    /// Sets the left margin. `80`.
    #[inline(always)]
    fn ml_neg_80(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-320.0))) }
    /// Sets the left margin. `96`.
    #[inline(always)]
    fn ml_96(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(384.0))) }
    /// Sets the left margin. `96`.
    #[inline(always)]
    fn ml_neg_96(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-384.0))) }
    /// Sets the left margin. `112`.
    #[inline(always)]
    fn ml_112(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(448.0))) }
    /// Sets the left margin. `112`.
    #[inline(always)]
    fn ml_neg_112(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-448.0))) }
    /// Sets the left margin. `128`.
    #[inline(always)]
    fn ml_128(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(512.0))) }
    /// Sets the left margin. `128`.
    #[inline(always)]
    fn ml_neg_128(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-512.0))) }
    /// Sets the left margin. `auto`.
    #[inline(always)]
    fn ml_auto(self) -> Self { self.op(Op::Margin(L, MarginValue::Auto)) }
    /// Sets the left margin. `px`.
    #[inline(always)]
    fn ml_px(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(1.0))) }
    /// Sets the left margin. `px`.
    #[inline(always)]
    fn ml_neg_px(self) -> Self { self.op(Op::Margin(L, MarginValue::Px(-1.0))) }
    /// Sets the left margin.
    #[inline(always)]
    fn ml(self, length: Length) -> Self { match length { Length::Px(px) => self.op(Op::Margin(L, MarginValue::Px(px))), Length::Auto => self.op(Op::Margin(L, MarginValue::Auto)), _ => self } }
    /// Sets the right margin. `0`.
    #[inline(always)]
    fn mr_0(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(0.0))) }
    /// Sets the right margin. `0`.
    #[inline(always)]
    fn mr_neg_0(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-0.0))) }
    /// Sets the right margin. `0p5`.
    #[inline(always)]
    fn mr_0p5(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(2.0))) }
    /// Sets the right margin. `0p5`.
    #[inline(always)]
    fn mr_neg_0p5(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-2.0))) }
    /// Sets the right margin. `1`.
    #[inline(always)]
    fn mr_1(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(4.0))) }
    /// Sets the right margin. `1`.
    #[inline(always)]
    fn mr_neg_1(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-4.0))) }
    /// Sets the right margin. `1p5`.
    #[inline(always)]
    fn mr_1p5(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(6.0))) }
    /// Sets the right margin. `1p5`.
    #[inline(always)]
    fn mr_neg_1p5(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-6.0))) }
    /// Sets the right margin. `2`.
    #[inline(always)]
    fn mr_2(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(8.0))) }
    /// Sets the right margin. `2`.
    #[inline(always)]
    fn mr_neg_2(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-8.0))) }
    /// Sets the right margin. `2p5`.
    #[inline(always)]
    fn mr_2p5(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(10.0))) }
    /// Sets the right margin. `2p5`.
    #[inline(always)]
    fn mr_neg_2p5(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-10.0))) }
    /// Sets the right margin. `3`.
    #[inline(always)]
    fn mr_3(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(12.0))) }
    /// Sets the right margin. `3`.
    #[inline(always)]
    fn mr_neg_3(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-12.0))) }
    /// Sets the right margin. `3p5`.
    #[inline(always)]
    fn mr_3p5(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(14.0))) }
    /// Sets the right margin. `3p5`.
    #[inline(always)]
    fn mr_neg_3p5(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-14.0))) }
    /// Sets the right margin. `4`.
    #[inline(always)]
    fn mr_4(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(16.0))) }
    /// Sets the right margin. `4`.
    #[inline(always)]
    fn mr_neg_4(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-16.0))) }
    /// Sets the right margin. `5`.
    #[inline(always)]
    fn mr_5(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(20.0))) }
    /// Sets the right margin. `5`.
    #[inline(always)]
    fn mr_neg_5(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-20.0))) }
    /// Sets the right margin. `6`.
    #[inline(always)]
    fn mr_6(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(24.0))) }
    /// Sets the right margin. `6`.
    #[inline(always)]
    fn mr_neg_6(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-24.0))) }
    /// Sets the right margin. `7`.
    #[inline(always)]
    fn mr_7(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(28.0))) }
    /// Sets the right margin. `7`.
    #[inline(always)]
    fn mr_neg_7(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-28.0))) }
    /// Sets the right margin. `8`.
    #[inline(always)]
    fn mr_8(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(32.0))) }
    /// Sets the right margin. `8`.
    #[inline(always)]
    fn mr_neg_8(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-32.0))) }
    /// Sets the right margin. `9`.
    #[inline(always)]
    fn mr_9(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(36.0))) }
    /// Sets the right margin. `9`.
    #[inline(always)]
    fn mr_neg_9(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-36.0))) }
    /// Sets the right margin. `10`.
    #[inline(always)]
    fn mr_10(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(40.0))) }
    /// Sets the right margin. `10`.
    #[inline(always)]
    fn mr_neg_10(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-40.0))) }
    /// Sets the right margin. `11`.
    #[inline(always)]
    fn mr_11(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(44.0))) }
    /// Sets the right margin. `11`.
    #[inline(always)]
    fn mr_neg_11(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-44.0))) }
    /// Sets the right margin. `12`.
    #[inline(always)]
    fn mr_12(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(48.0))) }
    /// Sets the right margin. `12`.
    #[inline(always)]
    fn mr_neg_12(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-48.0))) }
    /// Sets the right margin. `16`.
    #[inline(always)]
    fn mr_16(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(64.0))) }
    /// Sets the right margin. `16`.
    #[inline(always)]
    fn mr_neg_16(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-64.0))) }
    /// Sets the right margin. `20`.
    #[inline(always)]
    fn mr_20(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(80.0))) }
    /// Sets the right margin. `20`.
    #[inline(always)]
    fn mr_neg_20(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-80.0))) }
    /// Sets the right margin. `24`.
    #[inline(always)]
    fn mr_24(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(96.0))) }
    /// Sets the right margin. `24`.
    #[inline(always)]
    fn mr_neg_24(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-96.0))) }
    /// Sets the right margin. `32`.
    #[inline(always)]
    fn mr_32(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(128.0))) }
    /// Sets the right margin. `32`.
    #[inline(always)]
    fn mr_neg_32(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-128.0))) }
    /// Sets the right margin. `40`.
    #[inline(always)]
    fn mr_40(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(160.0))) }
    /// Sets the right margin. `40`.
    #[inline(always)]
    fn mr_neg_40(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-160.0))) }
    /// Sets the right margin. `48`.
    #[inline(always)]
    fn mr_48(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(192.0))) }
    /// Sets the right margin. `48`.
    #[inline(always)]
    fn mr_neg_48(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-192.0))) }
    /// Sets the right margin. `56`.
    #[inline(always)]
    fn mr_56(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(224.0))) }
    /// Sets the right margin. `56`.
    #[inline(always)]
    fn mr_neg_56(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-224.0))) }
    /// Sets the right margin. `64`.
    #[inline(always)]
    fn mr_64(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(256.0))) }
    /// Sets the right margin. `64`.
    #[inline(always)]
    fn mr_neg_64(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-256.0))) }
    /// Sets the right margin. `72`.
    #[inline(always)]
    fn mr_72(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(288.0))) }
    /// Sets the right margin. `72`.
    #[inline(always)]
    fn mr_neg_72(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-288.0))) }
    /// Sets the right margin. `80`.
    #[inline(always)]
    fn mr_80(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(320.0))) }
    /// Sets the right margin. `80`.
    #[inline(always)]
    fn mr_neg_80(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-320.0))) }
    /// Sets the right margin. `96`.
    #[inline(always)]
    fn mr_96(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(384.0))) }
    /// Sets the right margin. `96`.
    #[inline(always)]
    fn mr_neg_96(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-384.0))) }
    /// Sets the right margin. `112`.
    #[inline(always)]
    fn mr_112(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(448.0))) }
    /// Sets the right margin. `112`.
    #[inline(always)]
    fn mr_neg_112(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-448.0))) }
    /// Sets the right margin. `128`.
    #[inline(always)]
    fn mr_128(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(512.0))) }
    /// Sets the right margin. `128`.
    #[inline(always)]
    fn mr_neg_128(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-512.0))) }
    /// Sets the right margin. `auto`.
    #[inline(always)]
    fn mr_auto(self) -> Self { self.op(Op::Margin(R, MarginValue::Auto)) }
    /// Sets the right margin. `px`.
    #[inline(always)]
    fn mr_px(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(1.0))) }
    /// Sets the right margin. `px`.
    #[inline(always)]
    fn mr_neg_px(self) -> Self { self.op(Op::Margin(R, MarginValue::Px(-1.0))) }
    /// Sets the right margin.
    #[inline(always)]
    fn mr(self, length: Length) -> Self { match length { Length::Px(px) => self.op(Op::Margin(R, MarginValue::Px(px))), Length::Auto => self.op(Op::Margin(R, MarginValue::Auto)), _ => self } }
    /// Sets the horizontal margin. `0`.
    #[inline(always)]
    fn mx_0(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(0.0))) }
    /// Sets the horizontal margin. `0`.
    #[inline(always)]
    fn mx_neg_0(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-0.0))) }
    /// Sets the horizontal margin. `0p5`.
    #[inline(always)]
    fn mx_0p5(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(2.0))) }
    /// Sets the horizontal margin. `0p5`.
    #[inline(always)]
    fn mx_neg_0p5(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-2.0))) }
    /// Sets the horizontal margin. `1`.
    #[inline(always)]
    fn mx_1(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(4.0))) }
    /// Sets the horizontal margin. `1`.
    #[inline(always)]
    fn mx_neg_1(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-4.0))) }
    /// Sets the horizontal margin. `1p5`.
    #[inline(always)]
    fn mx_1p5(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(6.0))) }
    /// Sets the horizontal margin. `1p5`.
    #[inline(always)]
    fn mx_neg_1p5(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-6.0))) }
    /// Sets the horizontal margin. `2`.
    #[inline(always)]
    fn mx_2(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(8.0))) }
    /// Sets the horizontal margin. `2`.
    #[inline(always)]
    fn mx_neg_2(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-8.0))) }
    /// Sets the horizontal margin. `2p5`.
    #[inline(always)]
    fn mx_2p5(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(10.0))) }
    /// Sets the horizontal margin. `2p5`.
    #[inline(always)]
    fn mx_neg_2p5(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-10.0))) }
    /// Sets the horizontal margin. `3`.
    #[inline(always)]
    fn mx_3(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(12.0))) }
    /// Sets the horizontal margin. `3`.
    #[inline(always)]
    fn mx_neg_3(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-12.0))) }
    /// Sets the horizontal margin. `3p5`.
    #[inline(always)]
    fn mx_3p5(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(14.0))) }
    /// Sets the horizontal margin. `3p5`.
    #[inline(always)]
    fn mx_neg_3p5(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-14.0))) }
    /// Sets the horizontal margin. `4`.
    #[inline(always)]
    fn mx_4(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(16.0))) }
    /// Sets the horizontal margin. `4`.
    #[inline(always)]
    fn mx_neg_4(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-16.0))) }
    /// Sets the horizontal margin. `5`.
    #[inline(always)]
    fn mx_5(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(20.0))) }
    /// Sets the horizontal margin. `5`.
    #[inline(always)]
    fn mx_neg_5(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-20.0))) }
    /// Sets the horizontal margin. `6`.
    #[inline(always)]
    fn mx_6(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(24.0))) }
    /// Sets the horizontal margin. `6`.
    #[inline(always)]
    fn mx_neg_6(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-24.0))) }
    /// Sets the horizontal margin. `7`.
    #[inline(always)]
    fn mx_7(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(28.0))) }
    /// Sets the horizontal margin. `7`.
    #[inline(always)]
    fn mx_neg_7(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-28.0))) }
    /// Sets the horizontal margin. `8`.
    #[inline(always)]
    fn mx_8(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(32.0))) }
    /// Sets the horizontal margin. `8`.
    #[inline(always)]
    fn mx_neg_8(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-32.0))) }
    /// Sets the horizontal margin. `9`.
    #[inline(always)]
    fn mx_9(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(36.0))) }
    /// Sets the horizontal margin. `9`.
    #[inline(always)]
    fn mx_neg_9(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-36.0))) }
    /// Sets the horizontal margin. `10`.
    #[inline(always)]
    fn mx_10(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(40.0))) }
    /// Sets the horizontal margin. `10`.
    #[inline(always)]
    fn mx_neg_10(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-40.0))) }
    /// Sets the horizontal margin. `11`.
    #[inline(always)]
    fn mx_11(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(44.0))) }
    /// Sets the horizontal margin. `11`.
    #[inline(always)]
    fn mx_neg_11(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-44.0))) }
    /// Sets the horizontal margin. `12`.
    #[inline(always)]
    fn mx_12(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(48.0))) }
    /// Sets the horizontal margin. `12`.
    #[inline(always)]
    fn mx_neg_12(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-48.0))) }
    /// Sets the horizontal margin. `16`.
    #[inline(always)]
    fn mx_16(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(64.0))) }
    /// Sets the horizontal margin. `16`.
    #[inline(always)]
    fn mx_neg_16(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-64.0))) }
    /// Sets the horizontal margin. `20`.
    #[inline(always)]
    fn mx_20(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(80.0))) }
    /// Sets the horizontal margin. `20`.
    #[inline(always)]
    fn mx_neg_20(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-80.0))) }
    /// Sets the horizontal margin. `24`.
    #[inline(always)]
    fn mx_24(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(96.0))) }
    /// Sets the horizontal margin. `24`.
    #[inline(always)]
    fn mx_neg_24(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-96.0))) }
    /// Sets the horizontal margin. `32`.
    #[inline(always)]
    fn mx_32(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(128.0))) }
    /// Sets the horizontal margin. `32`.
    #[inline(always)]
    fn mx_neg_32(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-128.0))) }
    /// Sets the horizontal margin. `40`.
    #[inline(always)]
    fn mx_40(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(160.0))) }
    /// Sets the horizontal margin. `40`.
    #[inline(always)]
    fn mx_neg_40(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-160.0))) }
    /// Sets the horizontal margin. `48`.
    #[inline(always)]
    fn mx_48(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(192.0))) }
    /// Sets the horizontal margin. `48`.
    #[inline(always)]
    fn mx_neg_48(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-192.0))) }
    /// Sets the horizontal margin. `56`.
    #[inline(always)]
    fn mx_56(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(224.0))) }
    /// Sets the horizontal margin. `56`.
    #[inline(always)]
    fn mx_neg_56(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-224.0))) }
    /// Sets the horizontal margin. `64`.
    #[inline(always)]
    fn mx_64(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(256.0))) }
    /// Sets the horizontal margin. `64`.
    #[inline(always)]
    fn mx_neg_64(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-256.0))) }
    /// Sets the horizontal margin. `72`.
    #[inline(always)]
    fn mx_72(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(288.0))) }
    /// Sets the horizontal margin. `72`.
    #[inline(always)]
    fn mx_neg_72(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-288.0))) }
    /// Sets the horizontal margin. `80`.
    #[inline(always)]
    fn mx_80(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(320.0))) }
    /// Sets the horizontal margin. `80`.
    #[inline(always)]
    fn mx_neg_80(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-320.0))) }
    /// Sets the horizontal margin. `96`.
    #[inline(always)]
    fn mx_96(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(384.0))) }
    /// Sets the horizontal margin. `96`.
    #[inline(always)]
    fn mx_neg_96(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-384.0))) }
    /// Sets the horizontal margin. `112`.
    #[inline(always)]
    fn mx_112(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(448.0))) }
    /// Sets the horizontal margin. `112`.
    #[inline(always)]
    fn mx_neg_112(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-448.0))) }
    /// Sets the horizontal margin. `128`.
    #[inline(always)]
    fn mx_128(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(512.0))) }
    /// Sets the horizontal margin. `128`.
    #[inline(always)]
    fn mx_neg_128(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-512.0))) }
    /// Sets the horizontal margin. `auto`.
    #[inline(always)]
    fn mx_auto(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Auto)) }
    /// Sets the horizontal margin. `px`.
    #[inline(always)]
    fn mx_px(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(1.0))) }
    /// Sets the horizontal margin. `px`.
    #[inline(always)]
    fn mx_neg_px(self) -> Self { self.op(Op::Margin(L | R, MarginValue::Px(-1.0))) }
    /// Sets the horizontal margin.
    #[inline(always)]
    fn mx(self, length: Length) -> Self { match length { Length::Px(px) => self.op(Op::Margin(L | R, MarginValue::Px(px))), Length::Auto => self.op(Op::Margin(L | R, MarginValue::Auto)), _ => self } }
    /// Sets the vertical margin. `0`.
    #[inline(always)]
    fn my_0(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(0.0))) }
    /// Sets the vertical margin. `0`.
    #[inline(always)]
    fn my_neg_0(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-0.0))) }
    /// Sets the vertical margin. `0p5`.
    #[inline(always)]
    fn my_0p5(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(2.0))) }
    /// Sets the vertical margin. `0p5`.
    #[inline(always)]
    fn my_neg_0p5(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-2.0))) }
    /// Sets the vertical margin. `1`.
    #[inline(always)]
    fn my_1(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(4.0))) }
    /// Sets the vertical margin. `1`.
    #[inline(always)]
    fn my_neg_1(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-4.0))) }
    /// Sets the vertical margin. `1p5`.
    #[inline(always)]
    fn my_1p5(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(6.0))) }
    /// Sets the vertical margin. `1p5`.
    #[inline(always)]
    fn my_neg_1p5(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-6.0))) }
    /// Sets the vertical margin. `2`.
    #[inline(always)]
    fn my_2(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(8.0))) }
    /// Sets the vertical margin. `2`.
    #[inline(always)]
    fn my_neg_2(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-8.0))) }
    /// Sets the vertical margin. `2p5`.
    #[inline(always)]
    fn my_2p5(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(10.0))) }
    /// Sets the vertical margin. `2p5`.
    #[inline(always)]
    fn my_neg_2p5(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-10.0))) }
    /// Sets the vertical margin. `3`.
    #[inline(always)]
    fn my_3(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(12.0))) }
    /// Sets the vertical margin. `3`.
    #[inline(always)]
    fn my_neg_3(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-12.0))) }
    /// Sets the vertical margin. `3p5`.
    #[inline(always)]
    fn my_3p5(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(14.0))) }
    /// Sets the vertical margin. `3p5`.
    #[inline(always)]
    fn my_neg_3p5(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-14.0))) }
    /// Sets the vertical margin. `4`.
    #[inline(always)]
    fn my_4(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(16.0))) }
    /// Sets the vertical margin. `4`.
    #[inline(always)]
    fn my_neg_4(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-16.0))) }
    /// Sets the vertical margin. `5`.
    #[inline(always)]
    fn my_5(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(20.0))) }
    /// Sets the vertical margin. `5`.
    #[inline(always)]
    fn my_neg_5(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-20.0))) }
    /// Sets the vertical margin. `6`.
    #[inline(always)]
    fn my_6(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(24.0))) }
    /// Sets the vertical margin. `6`.
    #[inline(always)]
    fn my_neg_6(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-24.0))) }
    /// Sets the vertical margin. `7`.
    #[inline(always)]
    fn my_7(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(28.0))) }
    /// Sets the vertical margin. `7`.
    #[inline(always)]
    fn my_neg_7(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-28.0))) }
    /// Sets the vertical margin. `8`.
    #[inline(always)]
    fn my_8(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(32.0))) }
    /// Sets the vertical margin. `8`.
    #[inline(always)]
    fn my_neg_8(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-32.0))) }
    /// Sets the vertical margin. `9`.
    #[inline(always)]
    fn my_9(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(36.0))) }
    /// Sets the vertical margin. `9`.
    #[inline(always)]
    fn my_neg_9(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-36.0))) }
    /// Sets the vertical margin. `10`.
    #[inline(always)]
    fn my_10(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(40.0))) }
    /// Sets the vertical margin. `10`.
    #[inline(always)]
    fn my_neg_10(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-40.0))) }
    /// Sets the vertical margin. `11`.
    #[inline(always)]
    fn my_11(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(44.0))) }
    /// Sets the vertical margin. `11`.
    #[inline(always)]
    fn my_neg_11(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-44.0))) }
    /// Sets the vertical margin. `12`.
    #[inline(always)]
    fn my_12(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(48.0))) }
    /// Sets the vertical margin. `12`.
    #[inline(always)]
    fn my_neg_12(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-48.0))) }
    /// Sets the vertical margin. `16`.
    #[inline(always)]
    fn my_16(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(64.0))) }
    /// Sets the vertical margin. `16`.
    #[inline(always)]
    fn my_neg_16(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-64.0))) }
    /// Sets the vertical margin. `20`.
    #[inline(always)]
    fn my_20(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(80.0))) }
    /// Sets the vertical margin. `20`.
    #[inline(always)]
    fn my_neg_20(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-80.0))) }
    /// Sets the vertical margin. `24`.
    #[inline(always)]
    fn my_24(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(96.0))) }
    /// Sets the vertical margin. `24`.
    #[inline(always)]
    fn my_neg_24(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-96.0))) }
    /// Sets the vertical margin. `32`.
    #[inline(always)]
    fn my_32(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(128.0))) }
    /// Sets the vertical margin. `32`.
    #[inline(always)]
    fn my_neg_32(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-128.0))) }
    /// Sets the vertical margin. `40`.
    #[inline(always)]
    fn my_40(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(160.0))) }
    /// Sets the vertical margin. `40`.
    #[inline(always)]
    fn my_neg_40(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-160.0))) }
    /// Sets the vertical margin. `48`.
    #[inline(always)]
    fn my_48(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(192.0))) }
    /// Sets the vertical margin. `48`.
    #[inline(always)]
    fn my_neg_48(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-192.0))) }
    /// Sets the vertical margin. `56`.
    #[inline(always)]
    fn my_56(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(224.0))) }
    /// Sets the vertical margin. `56`.
    #[inline(always)]
    fn my_neg_56(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-224.0))) }
    /// Sets the vertical margin. `64`.
    #[inline(always)]
    fn my_64(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(256.0))) }
    /// Sets the vertical margin. `64`.
    #[inline(always)]
    fn my_neg_64(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-256.0))) }
    /// Sets the vertical margin. `72`.
    #[inline(always)]
    fn my_72(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(288.0))) }
    /// Sets the vertical margin. `72`.
    #[inline(always)]
    fn my_neg_72(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-288.0))) }
    /// Sets the vertical margin. `80`.
    #[inline(always)]
    fn my_80(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(320.0))) }
    /// Sets the vertical margin. `80`.
    #[inline(always)]
    fn my_neg_80(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-320.0))) }
    /// Sets the vertical margin. `96`.
    #[inline(always)]
    fn my_96(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(384.0))) }
    /// Sets the vertical margin. `96`.
    #[inline(always)]
    fn my_neg_96(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-384.0))) }
    /// Sets the vertical margin. `112`.
    #[inline(always)]
    fn my_112(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(448.0))) }
    /// Sets the vertical margin. `112`.
    #[inline(always)]
    fn my_neg_112(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-448.0))) }
    /// Sets the vertical margin. `128`.
    #[inline(always)]
    fn my_128(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(512.0))) }
    /// Sets the vertical margin. `128`.
    #[inline(always)]
    fn my_neg_128(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-512.0))) }
    /// Sets the vertical margin. `auto`.
    #[inline(always)]
    fn my_auto(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Auto)) }
    /// Sets the vertical margin. `px`.
    #[inline(always)]
    fn my_px(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(1.0))) }
    /// Sets the vertical margin. `px`.
    #[inline(always)]
    fn my_neg_px(self) -> Self { self.op(Op::Margin(T | B, MarginValue::Px(-1.0))) }
    /// Sets the vertical margin.
    #[inline(always)]
    fn my(self, length: Length) -> Self { match length { Length::Px(px) => self.op(Op::Margin(T | B, MarginValue::Px(px))), Length::Auto => self.op(Op::Margin(T | B, MarginValue::Auto)), _ => self } }
}

/// Insets of an item out of flow (`.overlay`): where its sides sit in the
/// parent's padding box.
pub trait Insets: ItemOps {
    /// Sets every inset of a positioned element. `0`.
    #[inline(always)]
    fn inset_0(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(0.0))) }
    /// Sets every inset of a positioned element. `0`.
    #[inline(always)]
    fn inset_neg_0(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-0.0))) }
    /// Sets every inset of a positioned element. `0p5`.
    #[inline(always)]
    fn inset_0p5(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(2.0))) }
    /// Sets every inset of a positioned element. `0p5`.
    #[inline(always)]
    fn inset_neg_0p5(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-2.0))) }
    /// Sets every inset of a positioned element. `1`.
    #[inline(always)]
    fn inset_1(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(4.0))) }
    /// Sets every inset of a positioned element. `1`.
    #[inline(always)]
    fn inset_neg_1(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-4.0))) }
    /// Sets every inset of a positioned element. `1p5`.
    #[inline(always)]
    fn inset_1p5(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(6.0))) }
    /// Sets every inset of a positioned element. `1p5`.
    #[inline(always)]
    fn inset_neg_1p5(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-6.0))) }
    /// Sets every inset of a positioned element. `2`.
    #[inline(always)]
    fn inset_2(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(8.0))) }
    /// Sets every inset of a positioned element. `2`.
    #[inline(always)]
    fn inset_neg_2(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-8.0))) }
    /// Sets every inset of a positioned element. `2p5`.
    #[inline(always)]
    fn inset_2p5(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(10.0))) }
    /// Sets every inset of a positioned element. `2p5`.
    #[inline(always)]
    fn inset_neg_2p5(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-10.0))) }
    /// Sets every inset of a positioned element. `3`.
    #[inline(always)]
    fn inset_3(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(12.0))) }
    /// Sets every inset of a positioned element. `3`.
    #[inline(always)]
    fn inset_neg_3(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-12.0))) }
    /// Sets every inset of a positioned element. `3p5`.
    #[inline(always)]
    fn inset_3p5(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(14.0))) }
    /// Sets every inset of a positioned element. `3p5`.
    #[inline(always)]
    fn inset_neg_3p5(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-14.0))) }
    /// Sets every inset of a positioned element. `4`.
    #[inline(always)]
    fn inset_4(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(16.0))) }
    /// Sets every inset of a positioned element. `4`.
    #[inline(always)]
    fn inset_neg_4(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-16.0))) }
    /// Sets every inset of a positioned element. `5`.
    #[inline(always)]
    fn inset_5(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(20.0))) }
    /// Sets every inset of a positioned element. `5`.
    #[inline(always)]
    fn inset_neg_5(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-20.0))) }
    /// Sets every inset of a positioned element. `6`.
    #[inline(always)]
    fn inset_6(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(24.0))) }
    /// Sets every inset of a positioned element. `6`.
    #[inline(always)]
    fn inset_neg_6(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-24.0))) }
    /// Sets every inset of a positioned element. `7`.
    #[inline(always)]
    fn inset_7(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(28.0))) }
    /// Sets every inset of a positioned element. `7`.
    #[inline(always)]
    fn inset_neg_7(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-28.0))) }
    /// Sets every inset of a positioned element. `8`.
    #[inline(always)]
    fn inset_8(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(32.0))) }
    /// Sets every inset of a positioned element. `8`.
    #[inline(always)]
    fn inset_neg_8(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-32.0))) }
    /// Sets every inset of a positioned element. `9`.
    #[inline(always)]
    fn inset_9(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(36.0))) }
    /// Sets every inset of a positioned element. `9`.
    #[inline(always)]
    fn inset_neg_9(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-36.0))) }
    /// Sets every inset of a positioned element. `10`.
    #[inline(always)]
    fn inset_10(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(40.0))) }
    /// Sets every inset of a positioned element. `10`.
    #[inline(always)]
    fn inset_neg_10(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-40.0))) }
    /// Sets every inset of a positioned element. `11`.
    #[inline(always)]
    fn inset_11(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(44.0))) }
    /// Sets every inset of a positioned element. `11`.
    #[inline(always)]
    fn inset_neg_11(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-44.0))) }
    /// Sets every inset of a positioned element. `12`.
    #[inline(always)]
    fn inset_12(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(48.0))) }
    /// Sets every inset of a positioned element. `12`.
    #[inline(always)]
    fn inset_neg_12(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-48.0))) }
    /// Sets every inset of a positioned element. `16`.
    #[inline(always)]
    fn inset_16(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(64.0))) }
    /// Sets every inset of a positioned element. `16`.
    #[inline(always)]
    fn inset_neg_16(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-64.0))) }
    /// Sets every inset of a positioned element. `20`.
    #[inline(always)]
    fn inset_20(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(80.0))) }
    /// Sets every inset of a positioned element. `20`.
    #[inline(always)]
    fn inset_neg_20(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-80.0))) }
    /// Sets every inset of a positioned element. `24`.
    #[inline(always)]
    fn inset_24(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(96.0))) }
    /// Sets every inset of a positioned element. `24`.
    #[inline(always)]
    fn inset_neg_24(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-96.0))) }
    /// Sets every inset of a positioned element. `32`.
    #[inline(always)]
    fn inset_32(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(128.0))) }
    /// Sets every inset of a positioned element. `32`.
    #[inline(always)]
    fn inset_neg_32(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-128.0))) }
    /// Sets every inset of a positioned element. `40`.
    #[inline(always)]
    fn inset_40(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(160.0))) }
    /// Sets every inset of a positioned element. `40`.
    #[inline(always)]
    fn inset_neg_40(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-160.0))) }
    /// Sets every inset of a positioned element. `48`.
    #[inline(always)]
    fn inset_48(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(192.0))) }
    /// Sets every inset of a positioned element. `48`.
    #[inline(always)]
    fn inset_neg_48(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-192.0))) }
    /// Sets every inset of a positioned element. `56`.
    #[inline(always)]
    fn inset_56(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(224.0))) }
    /// Sets every inset of a positioned element. `56`.
    #[inline(always)]
    fn inset_neg_56(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-224.0))) }
    /// Sets every inset of a positioned element. `64`.
    #[inline(always)]
    fn inset_64(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(256.0))) }
    /// Sets every inset of a positioned element. `64`.
    #[inline(always)]
    fn inset_neg_64(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-256.0))) }
    /// Sets every inset of a positioned element. `72`.
    #[inline(always)]
    fn inset_72(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(288.0))) }
    /// Sets every inset of a positioned element. `72`.
    #[inline(always)]
    fn inset_neg_72(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-288.0))) }
    /// Sets every inset of a positioned element. `80`.
    #[inline(always)]
    fn inset_80(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(320.0))) }
    /// Sets every inset of a positioned element. `80`.
    #[inline(always)]
    fn inset_neg_80(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-320.0))) }
    /// Sets every inset of a positioned element. `96`.
    #[inline(always)]
    fn inset_96(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(384.0))) }
    /// Sets every inset of a positioned element. `96`.
    #[inline(always)]
    fn inset_neg_96(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-384.0))) }
    /// Sets every inset of a positioned element. `112`.
    #[inline(always)]
    fn inset_112(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(448.0))) }
    /// Sets every inset of a positioned element. `112`.
    #[inline(always)]
    fn inset_neg_112(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-448.0))) }
    /// Sets every inset of a positioned element. `128`.
    #[inline(always)]
    fn inset_128(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(512.0))) }
    /// Sets every inset of a positioned element. `128`.
    #[inline(always)]
    fn inset_neg_128(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-512.0))) }
    /// Sets every inset of a positioned element. `auto`.
    #[inline(always)]
    fn inset_auto(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Auto)) }
    /// Sets every inset of a positioned element. `px`.
    #[inline(always)]
    fn inset_px(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(1.0))) }
    /// Sets every inset of a positioned element. `px`.
    #[inline(always)]
    fn inset_neg_px(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Px(-1.0))) }
    /// Sets every inset of a positioned element. `full`.
    #[inline(always)]
    fn inset_full(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(1.0))) }
    /// Sets every inset of a positioned element. `full`.
    #[inline(always)]
    fn inset_neg_full(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(-1.0))) }
    /// Sets every inset of a positioned element. `1_2`.
    #[inline(always)]
    fn inset_1_2(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(0.5))) }
    /// Sets every inset of a positioned element. `1_2`.
    #[inline(always)]
    fn inset_neg_1_2(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(-0.5))) }
    /// Sets every inset of a positioned element. `1_3`.
    #[inline(always)]
    fn inset_1_3(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(0.3333333333333333))) }
    /// Sets every inset of a positioned element. `1_3`.
    #[inline(always)]
    fn inset_neg_1_3(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(-0.3333333333333333))) }
    /// Sets every inset of a positioned element. `2_3`.
    #[inline(always)]
    fn inset_2_3(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(0.6666666666666666))) }
    /// Sets every inset of a positioned element. `2_3`.
    #[inline(always)]
    fn inset_neg_2_3(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(-0.6666666666666666))) }
    /// Sets every inset of a positioned element. `1_4`.
    #[inline(always)]
    fn inset_1_4(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(0.25))) }
    /// Sets every inset of a positioned element. `1_4`.
    #[inline(always)]
    fn inset_neg_1_4(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(-0.25))) }
    /// Sets every inset of a positioned element. `2_4`.
    #[inline(always)]
    fn inset_2_4(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(0.5))) }
    /// Sets every inset of a positioned element. `2_4`.
    #[inline(always)]
    fn inset_neg_2_4(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(-0.5))) }
    /// Sets every inset of a positioned element. `3_4`.
    #[inline(always)]
    fn inset_3_4(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(0.75))) }
    /// Sets every inset of a positioned element. `3_4`.
    #[inline(always)]
    fn inset_neg_3_4(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(-0.75))) }
    /// Sets every inset of a positioned element. `1_5`.
    #[inline(always)]
    fn inset_1_5(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(0.2))) }
    /// Sets every inset of a positioned element. `1_5`.
    #[inline(always)]
    fn inset_neg_1_5(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(-0.2))) }
    /// Sets every inset of a positioned element. `2_5`.
    #[inline(always)]
    fn inset_2_5(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(0.4))) }
    /// Sets every inset of a positioned element. `2_5`.
    #[inline(always)]
    fn inset_neg_2_5(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(-0.4))) }
    /// Sets every inset of a positioned element. `3_5`.
    #[inline(always)]
    fn inset_3_5(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(0.6))) }
    /// Sets every inset of a positioned element. `3_5`.
    #[inline(always)]
    fn inset_neg_3_5(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(-0.6))) }
    /// Sets every inset of a positioned element. `4_5`.
    #[inline(always)]
    fn inset_4_5(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(0.8))) }
    /// Sets every inset of a positioned element. `4_5`.
    #[inline(always)]
    fn inset_neg_4_5(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(-0.8))) }
    /// Sets every inset of a positioned element. `1_6`.
    #[inline(always)]
    fn inset_1_6(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(0.16666666666666666))) }
    /// Sets every inset of a positioned element. `1_6`.
    #[inline(always)]
    fn inset_neg_1_6(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(-0.16666666666666666))) }
    /// Sets every inset of a positioned element. `5_6`.
    #[inline(always)]
    fn inset_5_6(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(0.8333333333333334))) }
    /// Sets every inset of a positioned element. `5_6`.
    #[inline(always)]
    fn inset_neg_5_6(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(-0.8333333333333334))) }
    /// Sets every inset of a positioned element. `1_12`.
    #[inline(always)]
    fn inset_1_12(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(0.08333333333333333))) }
    /// Sets every inset of a positioned element. `1_12`.
    #[inline(always)]
    fn inset_neg_1_12(self) -> Self { self.op(Op::Inset(ALL, InsetValue::Frac(-0.08333333333333333))) }
    /// Sets every inset of a positioned element.
    #[inline(always)]
    fn inset(self, length: Length) -> Self { self.op(Op::Inset(ALL, length.into())) }
    /// Sets the top inset of a positioned element. `0`.
    #[inline(always)]
    fn top_0(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(0.0))) }
    /// Sets the top inset of a positioned element. `0`.
    #[inline(always)]
    fn top_neg_0(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-0.0))) }
    /// Sets the top inset of a positioned element. `0p5`.
    #[inline(always)]
    fn top_0p5(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(2.0))) }
    /// Sets the top inset of a positioned element. `0p5`.
    #[inline(always)]
    fn top_neg_0p5(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-2.0))) }
    /// Sets the top inset of a positioned element. `1`.
    #[inline(always)]
    fn top_1(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(4.0))) }
    /// Sets the top inset of a positioned element. `1`.
    #[inline(always)]
    fn top_neg_1(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-4.0))) }
    /// Sets the top inset of a positioned element. `1p5`.
    #[inline(always)]
    fn top_1p5(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(6.0))) }
    /// Sets the top inset of a positioned element. `1p5`.
    #[inline(always)]
    fn top_neg_1p5(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-6.0))) }
    /// Sets the top inset of a positioned element. `2`.
    #[inline(always)]
    fn top_2(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(8.0))) }
    /// Sets the top inset of a positioned element. `2`.
    #[inline(always)]
    fn top_neg_2(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-8.0))) }
    /// Sets the top inset of a positioned element. `2p5`.
    #[inline(always)]
    fn top_2p5(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(10.0))) }
    /// Sets the top inset of a positioned element. `2p5`.
    #[inline(always)]
    fn top_neg_2p5(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-10.0))) }
    /// Sets the top inset of a positioned element. `3`.
    #[inline(always)]
    fn top_3(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(12.0))) }
    /// Sets the top inset of a positioned element. `3`.
    #[inline(always)]
    fn top_neg_3(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-12.0))) }
    /// Sets the top inset of a positioned element. `3p5`.
    #[inline(always)]
    fn top_3p5(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(14.0))) }
    /// Sets the top inset of a positioned element. `3p5`.
    #[inline(always)]
    fn top_neg_3p5(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-14.0))) }
    /// Sets the top inset of a positioned element. `4`.
    #[inline(always)]
    fn top_4(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(16.0))) }
    /// Sets the top inset of a positioned element. `4`.
    #[inline(always)]
    fn top_neg_4(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-16.0))) }
    /// Sets the top inset of a positioned element. `5`.
    #[inline(always)]
    fn top_5(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(20.0))) }
    /// Sets the top inset of a positioned element. `5`.
    #[inline(always)]
    fn top_neg_5(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-20.0))) }
    /// Sets the top inset of a positioned element. `6`.
    #[inline(always)]
    fn top_6(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(24.0))) }
    /// Sets the top inset of a positioned element. `6`.
    #[inline(always)]
    fn top_neg_6(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-24.0))) }
    /// Sets the top inset of a positioned element. `7`.
    #[inline(always)]
    fn top_7(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(28.0))) }
    /// Sets the top inset of a positioned element. `7`.
    #[inline(always)]
    fn top_neg_7(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-28.0))) }
    /// Sets the top inset of a positioned element. `8`.
    #[inline(always)]
    fn top_8(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(32.0))) }
    /// Sets the top inset of a positioned element. `8`.
    #[inline(always)]
    fn top_neg_8(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-32.0))) }
    /// Sets the top inset of a positioned element. `9`.
    #[inline(always)]
    fn top_9(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(36.0))) }
    /// Sets the top inset of a positioned element. `9`.
    #[inline(always)]
    fn top_neg_9(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-36.0))) }
    /// Sets the top inset of a positioned element. `10`.
    #[inline(always)]
    fn top_10(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(40.0))) }
    /// Sets the top inset of a positioned element. `10`.
    #[inline(always)]
    fn top_neg_10(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-40.0))) }
    /// Sets the top inset of a positioned element. `11`.
    #[inline(always)]
    fn top_11(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(44.0))) }
    /// Sets the top inset of a positioned element. `11`.
    #[inline(always)]
    fn top_neg_11(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-44.0))) }
    /// Sets the top inset of a positioned element. `12`.
    #[inline(always)]
    fn top_12(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(48.0))) }
    /// Sets the top inset of a positioned element. `12`.
    #[inline(always)]
    fn top_neg_12(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-48.0))) }
    /// Sets the top inset of a positioned element. `16`.
    #[inline(always)]
    fn top_16(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(64.0))) }
    /// Sets the top inset of a positioned element. `16`.
    #[inline(always)]
    fn top_neg_16(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-64.0))) }
    /// Sets the top inset of a positioned element. `20`.
    #[inline(always)]
    fn top_20(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(80.0))) }
    /// Sets the top inset of a positioned element. `20`.
    #[inline(always)]
    fn top_neg_20(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-80.0))) }
    /// Sets the top inset of a positioned element. `24`.
    #[inline(always)]
    fn top_24(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(96.0))) }
    /// Sets the top inset of a positioned element. `24`.
    #[inline(always)]
    fn top_neg_24(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-96.0))) }
    /// Sets the top inset of a positioned element. `32`.
    #[inline(always)]
    fn top_32(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(128.0))) }
    /// Sets the top inset of a positioned element. `32`.
    #[inline(always)]
    fn top_neg_32(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-128.0))) }
    /// Sets the top inset of a positioned element. `40`.
    #[inline(always)]
    fn top_40(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(160.0))) }
    /// Sets the top inset of a positioned element. `40`.
    #[inline(always)]
    fn top_neg_40(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-160.0))) }
    /// Sets the top inset of a positioned element. `48`.
    #[inline(always)]
    fn top_48(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(192.0))) }
    /// Sets the top inset of a positioned element. `48`.
    #[inline(always)]
    fn top_neg_48(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-192.0))) }
    /// Sets the top inset of a positioned element. `56`.
    #[inline(always)]
    fn top_56(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(224.0))) }
    /// Sets the top inset of a positioned element. `56`.
    #[inline(always)]
    fn top_neg_56(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-224.0))) }
    /// Sets the top inset of a positioned element. `64`.
    #[inline(always)]
    fn top_64(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(256.0))) }
    /// Sets the top inset of a positioned element. `64`.
    #[inline(always)]
    fn top_neg_64(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-256.0))) }
    /// Sets the top inset of a positioned element. `72`.
    #[inline(always)]
    fn top_72(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(288.0))) }
    /// Sets the top inset of a positioned element. `72`.
    #[inline(always)]
    fn top_neg_72(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-288.0))) }
    /// Sets the top inset of a positioned element. `80`.
    #[inline(always)]
    fn top_80(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(320.0))) }
    /// Sets the top inset of a positioned element. `80`.
    #[inline(always)]
    fn top_neg_80(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-320.0))) }
    /// Sets the top inset of a positioned element. `96`.
    #[inline(always)]
    fn top_96(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(384.0))) }
    /// Sets the top inset of a positioned element. `96`.
    #[inline(always)]
    fn top_neg_96(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-384.0))) }
    /// Sets the top inset of a positioned element. `112`.
    #[inline(always)]
    fn top_112(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(448.0))) }
    /// Sets the top inset of a positioned element. `112`.
    #[inline(always)]
    fn top_neg_112(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-448.0))) }
    /// Sets the top inset of a positioned element. `128`.
    #[inline(always)]
    fn top_128(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(512.0))) }
    /// Sets the top inset of a positioned element. `128`.
    #[inline(always)]
    fn top_neg_128(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-512.0))) }
    /// Sets the top inset of a positioned element. `auto`.
    #[inline(always)]
    fn top_auto(self) -> Self { self.op(Op::Inset(T, InsetValue::Auto)) }
    /// Sets the top inset of a positioned element. `px`.
    #[inline(always)]
    fn top_px(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(1.0))) }
    /// Sets the top inset of a positioned element. `px`.
    #[inline(always)]
    fn top_neg_px(self) -> Self { self.op(Op::Inset(T, InsetValue::Px(-1.0))) }
    /// Sets the top inset of a positioned element. `full`.
    #[inline(always)]
    fn top_full(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(1.0))) }
    /// Sets the top inset of a positioned element. `full`.
    #[inline(always)]
    fn top_neg_full(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(-1.0))) }
    /// Sets the top inset of a positioned element. `1_2`.
    #[inline(always)]
    fn top_1_2(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(0.5))) }
    /// Sets the top inset of a positioned element. `1_2`.
    #[inline(always)]
    fn top_neg_1_2(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(-0.5))) }
    /// Sets the top inset of a positioned element. `1_3`.
    #[inline(always)]
    fn top_1_3(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(0.3333333333333333))) }
    /// Sets the top inset of a positioned element. `1_3`.
    #[inline(always)]
    fn top_neg_1_3(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(-0.3333333333333333))) }
    /// Sets the top inset of a positioned element. `2_3`.
    #[inline(always)]
    fn top_2_3(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(0.6666666666666666))) }
    /// Sets the top inset of a positioned element. `2_3`.
    #[inline(always)]
    fn top_neg_2_3(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(-0.6666666666666666))) }
    /// Sets the top inset of a positioned element. `1_4`.
    #[inline(always)]
    fn top_1_4(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(0.25))) }
    /// Sets the top inset of a positioned element. `1_4`.
    #[inline(always)]
    fn top_neg_1_4(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(-0.25))) }
    /// Sets the top inset of a positioned element. `2_4`.
    #[inline(always)]
    fn top_2_4(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(0.5))) }
    /// Sets the top inset of a positioned element. `2_4`.
    #[inline(always)]
    fn top_neg_2_4(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(-0.5))) }
    /// Sets the top inset of a positioned element. `3_4`.
    #[inline(always)]
    fn top_3_4(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(0.75))) }
    /// Sets the top inset of a positioned element. `3_4`.
    #[inline(always)]
    fn top_neg_3_4(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(-0.75))) }
    /// Sets the top inset of a positioned element. `1_5`.
    #[inline(always)]
    fn top_1_5(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(0.2))) }
    /// Sets the top inset of a positioned element. `1_5`.
    #[inline(always)]
    fn top_neg_1_5(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(-0.2))) }
    /// Sets the top inset of a positioned element. `2_5`.
    #[inline(always)]
    fn top_2_5(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(0.4))) }
    /// Sets the top inset of a positioned element. `2_5`.
    #[inline(always)]
    fn top_neg_2_5(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(-0.4))) }
    /// Sets the top inset of a positioned element. `3_5`.
    #[inline(always)]
    fn top_3_5(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(0.6))) }
    /// Sets the top inset of a positioned element. `3_5`.
    #[inline(always)]
    fn top_neg_3_5(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(-0.6))) }
    /// Sets the top inset of a positioned element. `4_5`.
    #[inline(always)]
    fn top_4_5(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(0.8))) }
    /// Sets the top inset of a positioned element. `4_5`.
    #[inline(always)]
    fn top_neg_4_5(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(-0.8))) }
    /// Sets the top inset of a positioned element. `1_6`.
    #[inline(always)]
    fn top_1_6(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(0.16666666666666666))) }
    /// Sets the top inset of a positioned element. `1_6`.
    #[inline(always)]
    fn top_neg_1_6(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(-0.16666666666666666))) }
    /// Sets the top inset of a positioned element. `5_6`.
    #[inline(always)]
    fn top_5_6(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(0.8333333333333334))) }
    /// Sets the top inset of a positioned element. `5_6`.
    #[inline(always)]
    fn top_neg_5_6(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(-0.8333333333333334))) }
    /// Sets the top inset of a positioned element. `1_12`.
    #[inline(always)]
    fn top_1_12(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(0.08333333333333333))) }
    /// Sets the top inset of a positioned element. `1_12`.
    #[inline(always)]
    fn top_neg_1_12(self) -> Self { self.op(Op::Inset(T, InsetValue::Frac(-0.08333333333333333))) }
    /// Sets the top inset of a positioned element.
    #[inline(always)]
    fn top(self, length: Length) -> Self { self.op(Op::Inset(T, length.into())) }
    /// Sets the bottom inset of a positioned element. `0`.
    #[inline(always)]
    fn bottom_0(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(0.0))) }
    /// Sets the bottom inset of a positioned element. `0`.
    #[inline(always)]
    fn bottom_neg_0(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-0.0))) }
    /// Sets the bottom inset of a positioned element. `0p5`.
    #[inline(always)]
    fn bottom_0p5(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(2.0))) }
    /// Sets the bottom inset of a positioned element. `0p5`.
    #[inline(always)]
    fn bottom_neg_0p5(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-2.0))) }
    /// Sets the bottom inset of a positioned element. `1`.
    #[inline(always)]
    fn bottom_1(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(4.0))) }
    /// Sets the bottom inset of a positioned element. `1`.
    #[inline(always)]
    fn bottom_neg_1(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-4.0))) }
    /// Sets the bottom inset of a positioned element. `1p5`.
    #[inline(always)]
    fn bottom_1p5(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(6.0))) }
    /// Sets the bottom inset of a positioned element. `1p5`.
    #[inline(always)]
    fn bottom_neg_1p5(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-6.0))) }
    /// Sets the bottom inset of a positioned element. `2`.
    #[inline(always)]
    fn bottom_2(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(8.0))) }
    /// Sets the bottom inset of a positioned element. `2`.
    #[inline(always)]
    fn bottom_neg_2(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-8.0))) }
    /// Sets the bottom inset of a positioned element. `2p5`.
    #[inline(always)]
    fn bottom_2p5(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(10.0))) }
    /// Sets the bottom inset of a positioned element. `2p5`.
    #[inline(always)]
    fn bottom_neg_2p5(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-10.0))) }
    /// Sets the bottom inset of a positioned element. `3`.
    #[inline(always)]
    fn bottom_3(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(12.0))) }
    /// Sets the bottom inset of a positioned element. `3`.
    #[inline(always)]
    fn bottom_neg_3(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-12.0))) }
    /// Sets the bottom inset of a positioned element. `3p5`.
    #[inline(always)]
    fn bottom_3p5(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(14.0))) }
    /// Sets the bottom inset of a positioned element. `3p5`.
    #[inline(always)]
    fn bottom_neg_3p5(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-14.0))) }
    /// Sets the bottom inset of a positioned element. `4`.
    #[inline(always)]
    fn bottom_4(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(16.0))) }
    /// Sets the bottom inset of a positioned element. `4`.
    #[inline(always)]
    fn bottom_neg_4(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-16.0))) }
    /// Sets the bottom inset of a positioned element. `5`.
    #[inline(always)]
    fn bottom_5(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(20.0))) }
    /// Sets the bottom inset of a positioned element. `5`.
    #[inline(always)]
    fn bottom_neg_5(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-20.0))) }
    /// Sets the bottom inset of a positioned element. `6`.
    #[inline(always)]
    fn bottom_6(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(24.0))) }
    /// Sets the bottom inset of a positioned element. `6`.
    #[inline(always)]
    fn bottom_neg_6(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-24.0))) }
    /// Sets the bottom inset of a positioned element. `7`.
    #[inline(always)]
    fn bottom_7(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(28.0))) }
    /// Sets the bottom inset of a positioned element. `7`.
    #[inline(always)]
    fn bottom_neg_7(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-28.0))) }
    /// Sets the bottom inset of a positioned element. `8`.
    #[inline(always)]
    fn bottom_8(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(32.0))) }
    /// Sets the bottom inset of a positioned element. `8`.
    #[inline(always)]
    fn bottom_neg_8(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-32.0))) }
    /// Sets the bottom inset of a positioned element. `9`.
    #[inline(always)]
    fn bottom_9(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(36.0))) }
    /// Sets the bottom inset of a positioned element. `9`.
    #[inline(always)]
    fn bottom_neg_9(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-36.0))) }
    /// Sets the bottom inset of a positioned element. `10`.
    #[inline(always)]
    fn bottom_10(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(40.0))) }
    /// Sets the bottom inset of a positioned element. `10`.
    #[inline(always)]
    fn bottom_neg_10(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-40.0))) }
    /// Sets the bottom inset of a positioned element. `11`.
    #[inline(always)]
    fn bottom_11(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(44.0))) }
    /// Sets the bottom inset of a positioned element. `11`.
    #[inline(always)]
    fn bottom_neg_11(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-44.0))) }
    /// Sets the bottom inset of a positioned element. `12`.
    #[inline(always)]
    fn bottom_12(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(48.0))) }
    /// Sets the bottom inset of a positioned element. `12`.
    #[inline(always)]
    fn bottom_neg_12(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-48.0))) }
    /// Sets the bottom inset of a positioned element. `16`.
    #[inline(always)]
    fn bottom_16(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(64.0))) }
    /// Sets the bottom inset of a positioned element. `16`.
    #[inline(always)]
    fn bottom_neg_16(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-64.0))) }
    /// Sets the bottom inset of a positioned element. `20`.
    #[inline(always)]
    fn bottom_20(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(80.0))) }
    /// Sets the bottom inset of a positioned element. `20`.
    #[inline(always)]
    fn bottom_neg_20(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-80.0))) }
    /// Sets the bottom inset of a positioned element. `24`.
    #[inline(always)]
    fn bottom_24(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(96.0))) }
    /// Sets the bottom inset of a positioned element. `24`.
    #[inline(always)]
    fn bottom_neg_24(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-96.0))) }
    /// Sets the bottom inset of a positioned element. `32`.
    #[inline(always)]
    fn bottom_32(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(128.0))) }
    /// Sets the bottom inset of a positioned element. `32`.
    #[inline(always)]
    fn bottom_neg_32(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-128.0))) }
    /// Sets the bottom inset of a positioned element. `40`.
    #[inline(always)]
    fn bottom_40(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(160.0))) }
    /// Sets the bottom inset of a positioned element. `40`.
    #[inline(always)]
    fn bottom_neg_40(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-160.0))) }
    /// Sets the bottom inset of a positioned element. `48`.
    #[inline(always)]
    fn bottom_48(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(192.0))) }
    /// Sets the bottom inset of a positioned element. `48`.
    #[inline(always)]
    fn bottom_neg_48(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-192.0))) }
    /// Sets the bottom inset of a positioned element. `56`.
    #[inline(always)]
    fn bottom_56(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(224.0))) }
    /// Sets the bottom inset of a positioned element. `56`.
    #[inline(always)]
    fn bottom_neg_56(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-224.0))) }
    /// Sets the bottom inset of a positioned element. `64`.
    #[inline(always)]
    fn bottom_64(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(256.0))) }
    /// Sets the bottom inset of a positioned element. `64`.
    #[inline(always)]
    fn bottom_neg_64(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-256.0))) }
    /// Sets the bottom inset of a positioned element. `72`.
    #[inline(always)]
    fn bottom_72(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(288.0))) }
    /// Sets the bottom inset of a positioned element. `72`.
    #[inline(always)]
    fn bottom_neg_72(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-288.0))) }
    /// Sets the bottom inset of a positioned element. `80`.
    #[inline(always)]
    fn bottom_80(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(320.0))) }
    /// Sets the bottom inset of a positioned element. `80`.
    #[inline(always)]
    fn bottom_neg_80(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-320.0))) }
    /// Sets the bottom inset of a positioned element. `96`.
    #[inline(always)]
    fn bottom_96(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(384.0))) }
    /// Sets the bottom inset of a positioned element. `96`.
    #[inline(always)]
    fn bottom_neg_96(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-384.0))) }
    /// Sets the bottom inset of a positioned element. `112`.
    #[inline(always)]
    fn bottom_112(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(448.0))) }
    /// Sets the bottom inset of a positioned element. `112`.
    #[inline(always)]
    fn bottom_neg_112(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-448.0))) }
    /// Sets the bottom inset of a positioned element. `128`.
    #[inline(always)]
    fn bottom_128(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(512.0))) }
    /// Sets the bottom inset of a positioned element. `128`.
    #[inline(always)]
    fn bottom_neg_128(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-512.0))) }
    /// Sets the bottom inset of a positioned element. `auto`.
    #[inline(always)]
    fn bottom_auto(self) -> Self { self.op(Op::Inset(B, InsetValue::Auto)) }
    /// Sets the bottom inset of a positioned element. `px`.
    #[inline(always)]
    fn bottom_px(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(1.0))) }
    /// Sets the bottom inset of a positioned element. `px`.
    #[inline(always)]
    fn bottom_neg_px(self) -> Self { self.op(Op::Inset(B, InsetValue::Px(-1.0))) }
    /// Sets the bottom inset of a positioned element. `full`.
    #[inline(always)]
    fn bottom_full(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(1.0))) }
    /// Sets the bottom inset of a positioned element. `full`.
    #[inline(always)]
    fn bottom_neg_full(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(-1.0))) }
    /// Sets the bottom inset of a positioned element. `1_2`.
    #[inline(always)]
    fn bottom_1_2(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(0.5))) }
    /// Sets the bottom inset of a positioned element. `1_2`.
    #[inline(always)]
    fn bottom_neg_1_2(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(-0.5))) }
    /// Sets the bottom inset of a positioned element. `1_3`.
    #[inline(always)]
    fn bottom_1_3(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(0.3333333333333333))) }
    /// Sets the bottom inset of a positioned element. `1_3`.
    #[inline(always)]
    fn bottom_neg_1_3(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(-0.3333333333333333))) }
    /// Sets the bottom inset of a positioned element. `2_3`.
    #[inline(always)]
    fn bottom_2_3(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(0.6666666666666666))) }
    /// Sets the bottom inset of a positioned element. `2_3`.
    #[inline(always)]
    fn bottom_neg_2_3(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(-0.6666666666666666))) }
    /// Sets the bottom inset of a positioned element. `1_4`.
    #[inline(always)]
    fn bottom_1_4(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(0.25))) }
    /// Sets the bottom inset of a positioned element. `1_4`.
    #[inline(always)]
    fn bottom_neg_1_4(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(-0.25))) }
    /// Sets the bottom inset of a positioned element. `2_4`.
    #[inline(always)]
    fn bottom_2_4(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(0.5))) }
    /// Sets the bottom inset of a positioned element. `2_4`.
    #[inline(always)]
    fn bottom_neg_2_4(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(-0.5))) }
    /// Sets the bottom inset of a positioned element. `3_4`.
    #[inline(always)]
    fn bottom_3_4(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(0.75))) }
    /// Sets the bottom inset of a positioned element. `3_4`.
    #[inline(always)]
    fn bottom_neg_3_4(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(-0.75))) }
    /// Sets the bottom inset of a positioned element. `1_5`.
    #[inline(always)]
    fn bottom_1_5(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(0.2))) }
    /// Sets the bottom inset of a positioned element. `1_5`.
    #[inline(always)]
    fn bottom_neg_1_5(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(-0.2))) }
    /// Sets the bottom inset of a positioned element. `2_5`.
    #[inline(always)]
    fn bottom_2_5(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(0.4))) }
    /// Sets the bottom inset of a positioned element. `2_5`.
    #[inline(always)]
    fn bottom_neg_2_5(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(-0.4))) }
    /// Sets the bottom inset of a positioned element. `3_5`.
    #[inline(always)]
    fn bottom_3_5(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(0.6))) }
    /// Sets the bottom inset of a positioned element. `3_5`.
    #[inline(always)]
    fn bottom_neg_3_5(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(-0.6))) }
    /// Sets the bottom inset of a positioned element. `4_5`.
    #[inline(always)]
    fn bottom_4_5(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(0.8))) }
    /// Sets the bottom inset of a positioned element. `4_5`.
    #[inline(always)]
    fn bottom_neg_4_5(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(-0.8))) }
    /// Sets the bottom inset of a positioned element. `1_6`.
    #[inline(always)]
    fn bottom_1_6(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(0.16666666666666666))) }
    /// Sets the bottom inset of a positioned element. `1_6`.
    #[inline(always)]
    fn bottom_neg_1_6(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(-0.16666666666666666))) }
    /// Sets the bottom inset of a positioned element. `5_6`.
    #[inline(always)]
    fn bottom_5_6(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(0.8333333333333334))) }
    /// Sets the bottom inset of a positioned element. `5_6`.
    #[inline(always)]
    fn bottom_neg_5_6(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(-0.8333333333333334))) }
    /// Sets the bottom inset of a positioned element. `1_12`.
    #[inline(always)]
    fn bottom_1_12(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(0.08333333333333333))) }
    /// Sets the bottom inset of a positioned element. `1_12`.
    #[inline(always)]
    fn bottom_neg_1_12(self) -> Self { self.op(Op::Inset(B, InsetValue::Frac(-0.08333333333333333))) }
    /// Sets the bottom inset of a positioned element.
    #[inline(always)]
    fn bottom(self, length: Length) -> Self { self.op(Op::Inset(B, length.into())) }
    /// Sets the left inset of a positioned element. `0`.
    #[inline(always)]
    fn left_0(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(0.0))) }
    /// Sets the left inset of a positioned element. `0`.
    #[inline(always)]
    fn left_neg_0(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-0.0))) }
    /// Sets the left inset of a positioned element. `0p5`.
    #[inline(always)]
    fn left_0p5(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(2.0))) }
    /// Sets the left inset of a positioned element. `0p5`.
    #[inline(always)]
    fn left_neg_0p5(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-2.0))) }
    /// Sets the left inset of a positioned element. `1`.
    #[inline(always)]
    fn left_1(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(4.0))) }
    /// Sets the left inset of a positioned element. `1`.
    #[inline(always)]
    fn left_neg_1(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-4.0))) }
    /// Sets the left inset of a positioned element. `1p5`.
    #[inline(always)]
    fn left_1p5(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(6.0))) }
    /// Sets the left inset of a positioned element. `1p5`.
    #[inline(always)]
    fn left_neg_1p5(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-6.0))) }
    /// Sets the left inset of a positioned element. `2`.
    #[inline(always)]
    fn left_2(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(8.0))) }
    /// Sets the left inset of a positioned element. `2`.
    #[inline(always)]
    fn left_neg_2(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-8.0))) }
    /// Sets the left inset of a positioned element. `2p5`.
    #[inline(always)]
    fn left_2p5(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(10.0))) }
    /// Sets the left inset of a positioned element. `2p5`.
    #[inline(always)]
    fn left_neg_2p5(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-10.0))) }
    /// Sets the left inset of a positioned element. `3`.
    #[inline(always)]
    fn left_3(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(12.0))) }
    /// Sets the left inset of a positioned element. `3`.
    #[inline(always)]
    fn left_neg_3(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-12.0))) }
    /// Sets the left inset of a positioned element. `3p5`.
    #[inline(always)]
    fn left_3p5(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(14.0))) }
    /// Sets the left inset of a positioned element. `3p5`.
    #[inline(always)]
    fn left_neg_3p5(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-14.0))) }
    /// Sets the left inset of a positioned element. `4`.
    #[inline(always)]
    fn left_4(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(16.0))) }
    /// Sets the left inset of a positioned element. `4`.
    #[inline(always)]
    fn left_neg_4(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-16.0))) }
    /// Sets the left inset of a positioned element. `5`.
    #[inline(always)]
    fn left_5(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(20.0))) }
    /// Sets the left inset of a positioned element. `5`.
    #[inline(always)]
    fn left_neg_5(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-20.0))) }
    /// Sets the left inset of a positioned element. `6`.
    #[inline(always)]
    fn left_6(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(24.0))) }
    /// Sets the left inset of a positioned element. `6`.
    #[inline(always)]
    fn left_neg_6(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-24.0))) }
    /// Sets the left inset of a positioned element. `7`.
    #[inline(always)]
    fn left_7(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(28.0))) }
    /// Sets the left inset of a positioned element. `7`.
    #[inline(always)]
    fn left_neg_7(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-28.0))) }
    /// Sets the left inset of a positioned element. `8`.
    #[inline(always)]
    fn left_8(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(32.0))) }
    /// Sets the left inset of a positioned element. `8`.
    #[inline(always)]
    fn left_neg_8(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-32.0))) }
    /// Sets the left inset of a positioned element. `9`.
    #[inline(always)]
    fn left_9(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(36.0))) }
    /// Sets the left inset of a positioned element. `9`.
    #[inline(always)]
    fn left_neg_9(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-36.0))) }
    /// Sets the left inset of a positioned element. `10`.
    #[inline(always)]
    fn left_10(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(40.0))) }
    /// Sets the left inset of a positioned element. `10`.
    #[inline(always)]
    fn left_neg_10(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-40.0))) }
    /// Sets the left inset of a positioned element. `11`.
    #[inline(always)]
    fn left_11(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(44.0))) }
    /// Sets the left inset of a positioned element. `11`.
    #[inline(always)]
    fn left_neg_11(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-44.0))) }
    /// Sets the left inset of a positioned element. `12`.
    #[inline(always)]
    fn left_12(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(48.0))) }
    /// Sets the left inset of a positioned element. `12`.
    #[inline(always)]
    fn left_neg_12(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-48.0))) }
    /// Sets the left inset of a positioned element. `16`.
    #[inline(always)]
    fn left_16(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(64.0))) }
    /// Sets the left inset of a positioned element. `16`.
    #[inline(always)]
    fn left_neg_16(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-64.0))) }
    /// Sets the left inset of a positioned element. `20`.
    #[inline(always)]
    fn left_20(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(80.0))) }
    /// Sets the left inset of a positioned element. `20`.
    #[inline(always)]
    fn left_neg_20(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-80.0))) }
    /// Sets the left inset of a positioned element. `24`.
    #[inline(always)]
    fn left_24(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(96.0))) }
    /// Sets the left inset of a positioned element. `24`.
    #[inline(always)]
    fn left_neg_24(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-96.0))) }
    /// Sets the left inset of a positioned element. `32`.
    #[inline(always)]
    fn left_32(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(128.0))) }
    /// Sets the left inset of a positioned element. `32`.
    #[inline(always)]
    fn left_neg_32(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-128.0))) }
    /// Sets the left inset of a positioned element. `40`.
    #[inline(always)]
    fn left_40(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(160.0))) }
    /// Sets the left inset of a positioned element. `40`.
    #[inline(always)]
    fn left_neg_40(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-160.0))) }
    /// Sets the left inset of a positioned element. `48`.
    #[inline(always)]
    fn left_48(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(192.0))) }
    /// Sets the left inset of a positioned element. `48`.
    #[inline(always)]
    fn left_neg_48(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-192.0))) }
    /// Sets the left inset of a positioned element. `56`.
    #[inline(always)]
    fn left_56(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(224.0))) }
    /// Sets the left inset of a positioned element. `56`.
    #[inline(always)]
    fn left_neg_56(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-224.0))) }
    /// Sets the left inset of a positioned element. `64`.
    #[inline(always)]
    fn left_64(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(256.0))) }
    /// Sets the left inset of a positioned element. `64`.
    #[inline(always)]
    fn left_neg_64(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-256.0))) }
    /// Sets the left inset of a positioned element. `72`.
    #[inline(always)]
    fn left_72(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(288.0))) }
    /// Sets the left inset of a positioned element. `72`.
    #[inline(always)]
    fn left_neg_72(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-288.0))) }
    /// Sets the left inset of a positioned element. `80`.
    #[inline(always)]
    fn left_80(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(320.0))) }
    /// Sets the left inset of a positioned element. `80`.
    #[inline(always)]
    fn left_neg_80(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-320.0))) }
    /// Sets the left inset of a positioned element. `96`.
    #[inline(always)]
    fn left_96(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(384.0))) }
    /// Sets the left inset of a positioned element. `96`.
    #[inline(always)]
    fn left_neg_96(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-384.0))) }
    /// Sets the left inset of a positioned element. `112`.
    #[inline(always)]
    fn left_112(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(448.0))) }
    /// Sets the left inset of a positioned element. `112`.
    #[inline(always)]
    fn left_neg_112(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-448.0))) }
    /// Sets the left inset of a positioned element. `128`.
    #[inline(always)]
    fn left_128(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(512.0))) }
    /// Sets the left inset of a positioned element. `128`.
    #[inline(always)]
    fn left_neg_128(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-512.0))) }
    /// Sets the left inset of a positioned element. `auto`.
    #[inline(always)]
    fn left_auto(self) -> Self { self.op(Op::Inset(L, InsetValue::Auto)) }
    /// Sets the left inset of a positioned element. `px`.
    #[inline(always)]
    fn left_px(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(1.0))) }
    /// Sets the left inset of a positioned element. `px`.
    #[inline(always)]
    fn left_neg_px(self) -> Self { self.op(Op::Inset(L, InsetValue::Px(-1.0))) }
    /// Sets the left inset of a positioned element. `full`.
    #[inline(always)]
    fn left_full(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(1.0))) }
    /// Sets the left inset of a positioned element. `full`.
    #[inline(always)]
    fn left_neg_full(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(-1.0))) }
    /// Sets the left inset of a positioned element. `1_2`.
    #[inline(always)]
    fn left_1_2(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(0.5))) }
    /// Sets the left inset of a positioned element. `1_2`.
    #[inline(always)]
    fn left_neg_1_2(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(-0.5))) }
    /// Sets the left inset of a positioned element. `1_3`.
    #[inline(always)]
    fn left_1_3(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(0.3333333333333333))) }
    /// Sets the left inset of a positioned element. `1_3`.
    #[inline(always)]
    fn left_neg_1_3(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(-0.3333333333333333))) }
    /// Sets the left inset of a positioned element. `2_3`.
    #[inline(always)]
    fn left_2_3(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(0.6666666666666666))) }
    /// Sets the left inset of a positioned element. `2_3`.
    #[inline(always)]
    fn left_neg_2_3(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(-0.6666666666666666))) }
    /// Sets the left inset of a positioned element. `1_4`.
    #[inline(always)]
    fn left_1_4(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(0.25))) }
    /// Sets the left inset of a positioned element. `1_4`.
    #[inline(always)]
    fn left_neg_1_4(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(-0.25))) }
    /// Sets the left inset of a positioned element. `2_4`.
    #[inline(always)]
    fn left_2_4(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(0.5))) }
    /// Sets the left inset of a positioned element. `2_4`.
    #[inline(always)]
    fn left_neg_2_4(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(-0.5))) }
    /// Sets the left inset of a positioned element. `3_4`.
    #[inline(always)]
    fn left_3_4(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(0.75))) }
    /// Sets the left inset of a positioned element. `3_4`.
    #[inline(always)]
    fn left_neg_3_4(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(-0.75))) }
    /// Sets the left inset of a positioned element. `1_5`.
    #[inline(always)]
    fn left_1_5(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(0.2))) }
    /// Sets the left inset of a positioned element. `1_5`.
    #[inline(always)]
    fn left_neg_1_5(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(-0.2))) }
    /// Sets the left inset of a positioned element. `2_5`.
    #[inline(always)]
    fn left_2_5(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(0.4))) }
    /// Sets the left inset of a positioned element. `2_5`.
    #[inline(always)]
    fn left_neg_2_5(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(-0.4))) }
    /// Sets the left inset of a positioned element. `3_5`.
    #[inline(always)]
    fn left_3_5(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(0.6))) }
    /// Sets the left inset of a positioned element. `3_5`.
    #[inline(always)]
    fn left_neg_3_5(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(-0.6))) }
    /// Sets the left inset of a positioned element. `4_5`.
    #[inline(always)]
    fn left_4_5(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(0.8))) }
    /// Sets the left inset of a positioned element. `4_5`.
    #[inline(always)]
    fn left_neg_4_5(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(-0.8))) }
    /// Sets the left inset of a positioned element. `1_6`.
    #[inline(always)]
    fn left_1_6(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(0.16666666666666666))) }
    /// Sets the left inset of a positioned element. `1_6`.
    #[inline(always)]
    fn left_neg_1_6(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(-0.16666666666666666))) }
    /// Sets the left inset of a positioned element. `5_6`.
    #[inline(always)]
    fn left_5_6(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(0.8333333333333334))) }
    /// Sets the left inset of a positioned element. `5_6`.
    #[inline(always)]
    fn left_neg_5_6(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(-0.8333333333333334))) }
    /// Sets the left inset of a positioned element. `1_12`.
    #[inline(always)]
    fn left_1_12(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(0.08333333333333333))) }
    /// Sets the left inset of a positioned element. `1_12`.
    #[inline(always)]
    fn left_neg_1_12(self) -> Self { self.op(Op::Inset(L, InsetValue::Frac(-0.08333333333333333))) }
    /// Sets the left inset of a positioned element.
    #[inline(always)]
    fn left(self, length: Length) -> Self { self.op(Op::Inset(L, length.into())) }
    /// Sets the right inset of a positioned element. `0`.
    #[inline(always)]
    fn right_0(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(0.0))) }
    /// Sets the right inset of a positioned element. `0`.
    #[inline(always)]
    fn right_neg_0(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-0.0))) }
    /// Sets the right inset of a positioned element. `0p5`.
    #[inline(always)]
    fn right_0p5(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(2.0))) }
    /// Sets the right inset of a positioned element. `0p5`.
    #[inline(always)]
    fn right_neg_0p5(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-2.0))) }
    /// Sets the right inset of a positioned element. `1`.
    #[inline(always)]
    fn right_1(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(4.0))) }
    /// Sets the right inset of a positioned element. `1`.
    #[inline(always)]
    fn right_neg_1(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-4.0))) }
    /// Sets the right inset of a positioned element. `1p5`.
    #[inline(always)]
    fn right_1p5(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(6.0))) }
    /// Sets the right inset of a positioned element. `1p5`.
    #[inline(always)]
    fn right_neg_1p5(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-6.0))) }
    /// Sets the right inset of a positioned element. `2`.
    #[inline(always)]
    fn right_2(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(8.0))) }
    /// Sets the right inset of a positioned element. `2`.
    #[inline(always)]
    fn right_neg_2(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-8.0))) }
    /// Sets the right inset of a positioned element. `2p5`.
    #[inline(always)]
    fn right_2p5(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(10.0))) }
    /// Sets the right inset of a positioned element. `2p5`.
    #[inline(always)]
    fn right_neg_2p5(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-10.0))) }
    /// Sets the right inset of a positioned element. `3`.
    #[inline(always)]
    fn right_3(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(12.0))) }
    /// Sets the right inset of a positioned element. `3`.
    #[inline(always)]
    fn right_neg_3(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-12.0))) }
    /// Sets the right inset of a positioned element. `3p5`.
    #[inline(always)]
    fn right_3p5(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(14.0))) }
    /// Sets the right inset of a positioned element. `3p5`.
    #[inline(always)]
    fn right_neg_3p5(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-14.0))) }
    /// Sets the right inset of a positioned element. `4`.
    #[inline(always)]
    fn right_4(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(16.0))) }
    /// Sets the right inset of a positioned element. `4`.
    #[inline(always)]
    fn right_neg_4(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-16.0))) }
    /// Sets the right inset of a positioned element. `5`.
    #[inline(always)]
    fn right_5(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(20.0))) }
    /// Sets the right inset of a positioned element. `5`.
    #[inline(always)]
    fn right_neg_5(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-20.0))) }
    /// Sets the right inset of a positioned element. `6`.
    #[inline(always)]
    fn right_6(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(24.0))) }
    /// Sets the right inset of a positioned element. `6`.
    #[inline(always)]
    fn right_neg_6(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-24.0))) }
    /// Sets the right inset of a positioned element. `7`.
    #[inline(always)]
    fn right_7(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(28.0))) }
    /// Sets the right inset of a positioned element. `7`.
    #[inline(always)]
    fn right_neg_7(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-28.0))) }
    /// Sets the right inset of a positioned element. `8`.
    #[inline(always)]
    fn right_8(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(32.0))) }
    /// Sets the right inset of a positioned element. `8`.
    #[inline(always)]
    fn right_neg_8(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-32.0))) }
    /// Sets the right inset of a positioned element. `9`.
    #[inline(always)]
    fn right_9(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(36.0))) }
    /// Sets the right inset of a positioned element. `9`.
    #[inline(always)]
    fn right_neg_9(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-36.0))) }
    /// Sets the right inset of a positioned element. `10`.
    #[inline(always)]
    fn right_10(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(40.0))) }
    /// Sets the right inset of a positioned element. `10`.
    #[inline(always)]
    fn right_neg_10(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-40.0))) }
    /// Sets the right inset of a positioned element. `11`.
    #[inline(always)]
    fn right_11(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(44.0))) }
    /// Sets the right inset of a positioned element. `11`.
    #[inline(always)]
    fn right_neg_11(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-44.0))) }
    /// Sets the right inset of a positioned element. `12`.
    #[inline(always)]
    fn right_12(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(48.0))) }
    /// Sets the right inset of a positioned element. `12`.
    #[inline(always)]
    fn right_neg_12(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-48.0))) }
    /// Sets the right inset of a positioned element. `16`.
    #[inline(always)]
    fn right_16(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(64.0))) }
    /// Sets the right inset of a positioned element. `16`.
    #[inline(always)]
    fn right_neg_16(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-64.0))) }
    /// Sets the right inset of a positioned element. `20`.
    #[inline(always)]
    fn right_20(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(80.0))) }
    /// Sets the right inset of a positioned element. `20`.
    #[inline(always)]
    fn right_neg_20(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-80.0))) }
    /// Sets the right inset of a positioned element. `24`.
    #[inline(always)]
    fn right_24(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(96.0))) }
    /// Sets the right inset of a positioned element. `24`.
    #[inline(always)]
    fn right_neg_24(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-96.0))) }
    /// Sets the right inset of a positioned element. `32`.
    #[inline(always)]
    fn right_32(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(128.0))) }
    /// Sets the right inset of a positioned element. `32`.
    #[inline(always)]
    fn right_neg_32(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-128.0))) }
    /// Sets the right inset of a positioned element. `40`.
    #[inline(always)]
    fn right_40(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(160.0))) }
    /// Sets the right inset of a positioned element. `40`.
    #[inline(always)]
    fn right_neg_40(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-160.0))) }
    /// Sets the right inset of a positioned element. `48`.
    #[inline(always)]
    fn right_48(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(192.0))) }
    /// Sets the right inset of a positioned element. `48`.
    #[inline(always)]
    fn right_neg_48(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-192.0))) }
    /// Sets the right inset of a positioned element. `56`.
    #[inline(always)]
    fn right_56(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(224.0))) }
    /// Sets the right inset of a positioned element. `56`.
    #[inline(always)]
    fn right_neg_56(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-224.0))) }
    /// Sets the right inset of a positioned element. `64`.
    #[inline(always)]
    fn right_64(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(256.0))) }
    /// Sets the right inset of a positioned element. `64`.
    #[inline(always)]
    fn right_neg_64(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-256.0))) }
    /// Sets the right inset of a positioned element. `72`.
    #[inline(always)]
    fn right_72(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(288.0))) }
    /// Sets the right inset of a positioned element. `72`.
    #[inline(always)]
    fn right_neg_72(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-288.0))) }
    /// Sets the right inset of a positioned element. `80`.
    #[inline(always)]
    fn right_80(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(320.0))) }
    /// Sets the right inset of a positioned element. `80`.
    #[inline(always)]
    fn right_neg_80(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-320.0))) }
    /// Sets the right inset of a positioned element. `96`.
    #[inline(always)]
    fn right_96(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(384.0))) }
    /// Sets the right inset of a positioned element. `96`.
    #[inline(always)]
    fn right_neg_96(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-384.0))) }
    /// Sets the right inset of a positioned element. `112`.
    #[inline(always)]
    fn right_112(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(448.0))) }
    /// Sets the right inset of a positioned element. `112`.
    #[inline(always)]
    fn right_neg_112(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-448.0))) }
    /// Sets the right inset of a positioned element. `128`.
    #[inline(always)]
    fn right_128(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(512.0))) }
    /// Sets the right inset of a positioned element. `128`.
    #[inline(always)]
    fn right_neg_128(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-512.0))) }
    /// Sets the right inset of a positioned element. `auto`.
    #[inline(always)]
    fn right_auto(self) -> Self { self.op(Op::Inset(R, InsetValue::Auto)) }
    /// Sets the right inset of a positioned element. `px`.
    #[inline(always)]
    fn right_px(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(1.0))) }
    /// Sets the right inset of a positioned element. `px`.
    #[inline(always)]
    fn right_neg_px(self) -> Self { self.op(Op::Inset(R, InsetValue::Px(-1.0))) }
    /// Sets the right inset of a positioned element. `full`.
    #[inline(always)]
    fn right_full(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(1.0))) }
    /// Sets the right inset of a positioned element. `full`.
    #[inline(always)]
    fn right_neg_full(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(-1.0))) }
    /// Sets the right inset of a positioned element. `1_2`.
    #[inline(always)]
    fn right_1_2(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(0.5))) }
    /// Sets the right inset of a positioned element. `1_2`.
    #[inline(always)]
    fn right_neg_1_2(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(-0.5))) }
    /// Sets the right inset of a positioned element. `1_3`.
    #[inline(always)]
    fn right_1_3(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(0.3333333333333333))) }
    /// Sets the right inset of a positioned element. `1_3`.
    #[inline(always)]
    fn right_neg_1_3(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(-0.3333333333333333))) }
    /// Sets the right inset of a positioned element. `2_3`.
    #[inline(always)]
    fn right_2_3(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(0.6666666666666666))) }
    /// Sets the right inset of a positioned element. `2_3`.
    #[inline(always)]
    fn right_neg_2_3(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(-0.6666666666666666))) }
    /// Sets the right inset of a positioned element. `1_4`.
    #[inline(always)]
    fn right_1_4(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(0.25))) }
    /// Sets the right inset of a positioned element. `1_4`.
    #[inline(always)]
    fn right_neg_1_4(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(-0.25))) }
    /// Sets the right inset of a positioned element. `2_4`.
    #[inline(always)]
    fn right_2_4(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(0.5))) }
    /// Sets the right inset of a positioned element. `2_4`.
    #[inline(always)]
    fn right_neg_2_4(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(-0.5))) }
    /// Sets the right inset of a positioned element. `3_4`.
    #[inline(always)]
    fn right_3_4(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(0.75))) }
    /// Sets the right inset of a positioned element. `3_4`.
    #[inline(always)]
    fn right_neg_3_4(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(-0.75))) }
    /// Sets the right inset of a positioned element. `1_5`.
    #[inline(always)]
    fn right_1_5(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(0.2))) }
    /// Sets the right inset of a positioned element. `1_5`.
    #[inline(always)]
    fn right_neg_1_5(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(-0.2))) }
    /// Sets the right inset of a positioned element. `2_5`.
    #[inline(always)]
    fn right_2_5(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(0.4))) }
    /// Sets the right inset of a positioned element. `2_5`.
    #[inline(always)]
    fn right_neg_2_5(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(-0.4))) }
    /// Sets the right inset of a positioned element. `3_5`.
    #[inline(always)]
    fn right_3_5(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(0.6))) }
    /// Sets the right inset of a positioned element. `3_5`.
    #[inline(always)]
    fn right_neg_3_5(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(-0.6))) }
    /// Sets the right inset of a positioned element. `4_5`.
    #[inline(always)]
    fn right_4_5(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(0.8))) }
    /// Sets the right inset of a positioned element. `4_5`.
    #[inline(always)]
    fn right_neg_4_5(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(-0.8))) }
    /// Sets the right inset of a positioned element. `1_6`.
    #[inline(always)]
    fn right_1_6(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(0.16666666666666666))) }
    /// Sets the right inset of a positioned element. `1_6`.
    #[inline(always)]
    fn right_neg_1_6(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(-0.16666666666666666))) }
    /// Sets the right inset of a positioned element. `5_6`.
    #[inline(always)]
    fn right_5_6(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(0.8333333333333334))) }
    /// Sets the right inset of a positioned element. `5_6`.
    #[inline(always)]
    fn right_neg_5_6(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(-0.8333333333333334))) }
    /// Sets the right inset of a positioned element. `1_12`.
    #[inline(always)]
    fn right_1_12(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(0.08333333333333333))) }
    /// Sets the right inset of a positioned element. `1_12`.
    #[inline(always)]
    fn right_neg_1_12(self) -> Self { self.op(Op::Inset(R, InsetValue::Frac(-0.08333333333333333))) }
    /// Sets the right inset of a positioned element.
    #[inline(always)]
    fn right(self, length: Length) -> Self { self.op(Op::Inset(R, length.into())) }
    /// Center a positioned element on its insets, as `-translate-x-1/2`
    /// and `-translate-y-1/2`.
    #[inline(always)]
    fn translate_center_x(self) -> Self { self.op(Op::CenterAnchor(0)) }
    #[inline(always)]
    fn translate_center_y(self) -> Self { self.op(Op::CenterAnchor(1)) }
}

/// How a sequence's item grows into the free space along it or shrinks
/// when the line overflows.
pub trait Grows: ItemOps {
    /// Grow with `weight` into the free space along the sequence, against
    /// the other growing items (`grow(1.0)` is `flex_1`).
    #[inline(always)]
    fn grow(self, weight: f32) -> Self { self.op(Op::Grow(weight)) }
    /// Keep its size when the line overflows (`flex_shrink_0`).
    #[inline(always)]
    fn no_shrink(self) -> Self { self.op(Op::Shrink(false)) }
    /// Grow to fill the free space, as `flex: 1 1 0%`.
    #[inline(always)]
    fn flex_1(self) -> Self { self.op(Op::Grow(1.0)) }
    #[inline(always)]
    fn flex_auto(self) -> Self { self.op(Op::Grow(1.0)) }
    #[inline(always)]
    fn flex_initial(self) -> Self { self.op(Op::Grow(0.0)).op(Op::Shrink(true)) }
    /// Neither grow nor shrink, as `flex: none`.
    #[inline(always)]
    fn flex_none(self) -> Self { self.op(Op::Grow(0.0)).op(Op::Shrink(false)) }
    #[inline(always)]
    fn flex_grow(self) -> Self { self.op(Op::Grow(1.0)) }
    #[inline(always)]
    fn flex_grow_0(self) -> Self { self.op(Op::Grow(0.0)) }
    #[inline(always)]
    fn flex_grow_1(self) -> Self { self.op(Op::Grow(1.0)) }
    /// Grow with `weight` against the other growing siblings.
    #[inline(always)]
    fn flex_grow_by(self, weight: f32) -> Self { self.op(Op::Grow(weight)) }
    /// Shrink when the row overflows, in proportion to the item's size,
    /// also with an explicit width (items sized by their content shrink
    /// already).
    #[inline(always)]
    fn flex_shrink(self) -> Self { self.op(Op::Shrink(true)) }
    /// Never shrink below the item's size.
    #[inline(always)]
    fn flex_shrink_0(self) -> Self { self.op(Op::Shrink(false)) }
    #[inline(always)]
    fn flex_shrink_1(self) -> Self { self.op(Op::Shrink(true)) }
    /// The item's size along its parent's main axis before it grows or
    /// shrinks, over its width or height there. A growing item takes at
    /// least its basis.
    #[inline(always)]
    fn flex_basis(self, basis: Length) -> Self { self.op(Op::Basis(basis)) }
}

/// Where an item sits across its line (a sequence) or its cell (a grid,
/// vertically), over the container's `items_*`.
pub trait Aligns: ItemOps {
    /// Where it sits across its line or cell (`Align::Center` is `self_center`).
    #[inline(always)]
    fn align(self, align: Align) -> Self { self.op(Op::SelfAlign(Some(align))) }
    #[inline(always)]
    fn self_start(self) -> Self { self.op(Op::SelfAlign(Some(Align::Start))) }
    #[inline(always)]
    fn self_end(self) -> Self { self.op(Op::SelfAlign(Some(Align::End))) }
    #[inline(always)]
    fn self_flex_start(self) -> Self { self.op(Op::SelfAlign(Some(Align::Start))) }
    #[inline(always)]
    fn self_flex_end(self) -> Self { self.op(Op::SelfAlign(Some(Align::End))) }
    #[inline(always)]
    fn self_center(self) -> Self { self.op(Op::SelfAlign(Some(Align::Center))) }
    #[inline(always)]
    fn self_baseline(self) -> Self { self.op(Op::SelfAlign(Some(Align::Start))) }
    #[inline(always)]
    fn self_stretch(self) -> Self { self.op(Op::SelfAlign(Some(Align::Stretch))) }
}

/// The cells a grid item covers.
pub trait Spans: ItemOps {
    /// The columns and rows it covers.
    #[inline(always)]
    fn span(self, columns: u16, rows: u16) -> Self { self.op(Op::ColSpan(columns)).op(Op::GridLine(2, rows)) }
    #[inline(always)]
    fn col_span(self, span: u16) -> Self { self.op(Op::ColSpan(span)) }
    #[inline(always)]
    fn col_span_full(self) -> Self { self.op(Op::ColSpan(u16::MAX / 2)) }

    /// Rows a grid item spans (Tailwind's `row-span-n`).
    #[inline(always)]
    fn row_span(self, span: u16) -> Self { self.op(Op::GridLine(2, span)) }

    /// The column line a grid item starts at, from 1 (`col-start-n`). With
    /// `row_start` too it takes that cell before the auto-placed items,
    /// which fill around it; alone it is auto-placed down that column, as
    /// CSS places it.
    #[inline(always)]
    fn col_start(self, line: u16) -> Self { self.op(Op::GridLine(0, line)) }

    /// The row line a grid item starts at, from 1 (`row-start-n`); alone,
    /// the item is auto-placed along that row.
    #[inline(always)]
    fn row_start(self, line: u16) -> Self { self.op(Op::GridLine(1, line)) }

    /// The cell a grid item starts at, both lines from 1.
    #[inline(always)]
    fn grid_cell(self, col: u16, row: u16) -> Self { self.op(Op::GridLine(0, col)).op(Op::GridLine(1, row)) }

    /// The named area this item fills, from its grid's `grid_areas`.
    #[inline(always)]
    fn area<A: crate::name::Names<crate::name::kind::Area>>(self, area: A) -> Self { self.op(Op::Area(crate::name::intern(&area))) }
}

/// Where an item goes among its siblings for layout and paint.
pub trait Orders: ItemOps {
    /// Lay the element out (and paint it) at `order` among its siblings,
    /// ties in source order (CSS `order`). It is still read and tabbed to in
    /// source order unless the parent sets `reading_order(Visual)`.
    #[inline(always)]
    fn order(self, order: i32) -> Self { self.op(Op::Order(order)) }
}
