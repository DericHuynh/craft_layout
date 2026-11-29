//! An empty state, after GPUI-Kit's `Empty`: an icon or picture, a title,
//! a description, and actions, centered. A later setter replaces an
//! earlier one.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use super::icon::{Icon, IconName};
use crate::style::{StyleRefinement, Styled, StyledExt, px};
use crate::theme::colors;
use crate::view::{FluentBuilder, IntoText, IntoView, ParentElement, TextSource, View, div, h_flex, text, v_flex};
use alloc::vec::Vec;

/// An empty state.
pub struct Empty<'a> {
    media: Option<View<'a>>,
    title: Option<TextSource<'a>>,
    description: Option<TextSource<'a>>,
    content: Vec<View<'a>>,
    style: StyleRefinement,
}

styled_component!(Empty<'_>);

impl<'a> Empty<'a> {
    pub fn new() -> Self {
        Self { media: None, title: None, description: None, content: Vec::new(), style: StyleRefinement::default() }
    }

    /// An icon in a tinted circle.
    pub fn icon(self, icon: IconName) -> Self {
        self.media(div().size_12().rounded_full().bg(colors().muted).flex().items_center().justify_center().text_color(colors().muted_foreground).child(Icon::new(icon).size(px(22.0))))
    }

    /// Any picture above the title.
    pub fn media(mut self, media: impl IntoView<'a>) -> Self {
        self.media = Some(media.into_view());
        self
    }

    pub fn title(mut self, title: impl IntoText<'a>) -> Self {
        self.title = Some(title.into_text());
        self
    }

    pub fn description(mut self, description: impl IntoText<'a>) -> Self {
        self.description = Some(description.into_text());
        self
    }
}

impl Default for Empty<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> ParentElement<'a> for Empty<'a> {
    fn children_mut(&mut self) -> &mut Vec<View<'a>> {
        &mut self.content
    }
}

impl<'a> IntoView<'a> for Empty<'a> {
    fn into_view(self) -> View<'a> {
        let has_content = !self.content.is_empty();
        v_flex()
            .items_center()
            .justify_center()
            .text_center()
            .gap_4()
            .p_8()
            .when_some(self.media, |root, media| root.child(media))
            .child(
                v_flex()
                    .items_center()
                    .gap_1()
                    .max_w(px(360.0))
                    .when_some(self.title, |header, title| header.child(text(title).text_base().font_semibold()))
                    .when_some(self.description, |header, description| header.child(text(description).text_sm().text_color(colors().muted_foreground))),
            )
            .when(has_content, |root| root.child(h_flex().gap_2().flex_wrap().justify_center().children(self.content)))
            .refine_style(&self.style)
            .into_view()
    }
}
