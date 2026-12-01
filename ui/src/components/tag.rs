//! Tags, after GPUI-Kit's `tag`: small colored labels.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::button::ButtonVariant;
use super::common::{Sizable, Size, styled_component};
use crate::style::{StyleRefinement, Styled};
use crate::view::{IntoView, ParentElement, View};

/// A small label in a variant's colors, as GPUI-Kit's `Tag`.
pub struct Tag<'a> {
    variant: ButtonVariant,
    outline: bool,
    rounded_full: bool,
    size: Size,
    children: Vec<crate::view::Child<'a>>,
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
    type Layout = crate::view::Sequence;

    fn children_mut(&mut self) -> &mut Vec<crate::view::Child<'a>> {
        &mut self.children
    }
}

impl<'a> IntoView<'a> for Tag<'a> {
    fn into_view(self) -> View<'a> {
        let options = crate::looks::TagOptions { variant: self.variant, size: self.size, outline: self.outline, rounded_full: self.rounded_full };
        let (children, style) = (self.children, self.style);
        crate::view::scoped(move |cx| row().items_center().look(&cx.look::<crate::looks::Tag>(&options)).child_items(children).refine_style(&style).into_view())
    }
}
