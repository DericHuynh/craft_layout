//! Tags, after GPUI-Kit's `tag`: small colored labels.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::button::ButtonVariant;
use super::common::{Sizable, Size, styled_component};
use crate::style::{StyleRefinement, Styled, StyledExt};
use crate::theme::colors;
use crate::view::{IntoView, ParentElement, View, h_flex};

/// A small label in a variant's colors, as GPUI-Kit's `Tag`.
pub struct Tag<'a> {
    variant: ButtonVariant,
    outline: bool,
    rounded_full: bool,
    size: Size,
    children: Vec<View<'a>>,
    style: StyleRefinement,
}

styled_component!(Tag<'_>);

impl<'a> Tag<'a> {
    fn with(variant: ButtonVariant) -> Self {
        Self { variant, outline: false, rounded_full: false, size: Size::Medium, children: Vec::new(), style: StyleRefinement::default() }
    }

    pub fn primary() -> Self {
        Self::with(ButtonVariant::Primary)
    }

    pub fn secondary() -> Self {
        Self::with(ButtonVariant::Secondary)
    }

    pub fn danger() -> Self {
        Self::with(ButtonVariant::Danger)
    }

    pub fn success() -> Self {
        Self::with(ButtonVariant::Success)
    }

    pub fn warning() -> Self {
        Self::with(ButtonVariant::Warning)
    }

    pub fn info() -> Self {
        Self::with(ButtonVariant::Info)
    }

    pub fn outline(mut self) -> Self {
        self.outline = true;
        self
    }

    pub fn rounded_full(mut self) -> Self {
        self.rounded_full = true;
        self
    }
}

impl Sizable for Tag<'_> {
    fn with_size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }
}

impl<'a> ParentElement<'a> for Tag<'a> {
    fn children_mut(&mut self) -> &mut Vec<View<'a>> {
        &mut self.children
    }
}

impl<'a> IntoView<'a> for Tag<'a> {
    fn into_view(self) -> View<'a> {
        let (bg, fg, _, _) = self.variant.colors();
        let bg = bg.unwrap_or(colors().secondary);
        let mut tag = h_flex().self_start().gap_1().px_2().border_1().font_medium();
        tag = match self.size {
            Size::XSmall | Size::Small => tag.py_0().text_xs(),
            _ => tag.py_0p5().text_xs(),
        };
        tag = if self.outline { tag.border_color(bg).text_color(bg) } else { tag.bg(bg).border_color(bg).text_color(fg) };
        tag = if self.rounded_full { tag.rounded_full() } else { tag.rounded_md() };
        tag.children(self.children).refine_style(&self.style).into_view()
    }
}
