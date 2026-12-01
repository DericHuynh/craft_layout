//! An empty state, after GPUI-Kit's `Empty`: an icon or picture, a title,
//! a description, and actions, centered. A later setter replaces an
//! earlier one.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use super::icon::{Icon, IconName};
use crate::style::{StyleRefinement, Styled, px};
use crate::theme::colors;
use crate::view::{FluentBuilder, IntoText, IntoView, ParentElement, TextSource, View, text};
use alloc::vec::Vec;

/// An empty state.
pub struct Empty<'a> {
    media: Option<View<'a>>,
    title: Option<TextSource<'a>>,
    description: Option<TextSource<'a>>,
    content: Vec<crate::view::Child<'a>>,
    style: StyleRefinement,
}

styled_component!(Empty<'_>);

impl<'a> Empty<'a> {
    pub fn new() -> Self {
        Self { media: None, title: None, description: None, content: Vec::new(), style: StyleRefinement::default() }
    }

    /// An icon in a tinted circle.
    pub fn icon(self, icon: IconName) -> Self {
        self.media(row().size_12().rounded_full().bg(colors().muted).items_center().justify_center().text_color(colors().muted_foreground).child(Icon::new(icon).size(px(22.0))))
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
    type Layout = crate::view::Sequence;

    fn children_mut(&mut self) -> &mut Vec<crate::view::Child<'a>> {
        &mut self.content
    }
}

impl<'a> IntoView<'a> for Empty<'a> {
    fn into_view(self) -> View<'a> {
        let Empty { media, title, description, content, style } = self;
        let has_content = !content.is_empty();
        crate::view::scoped(move |cx| {
            let look = |part| cx.look::<crate::looks::Empty>(&part);
            use crate::looks::EmptyPart;
            column()
                .look(&look(EmptyPart::Root))
                .when_some(media, |root, media| root.child(media))
                .child(
                    column()
                        .look(&look(EmptyPart::Header))
                        .when_some(title, |header, title| header.child(text(title).look(&look(EmptyPart::Title))))
                        .when_some(description, |header, description| header.child(text(description).look(&look(EmptyPart::Description)))),
                )
                .when(has_content, |root| root.child(row().items_center().look(&look(EmptyPart::Actions)).child_items(content)))
                .refine_style(&style)
                .into_view()
        })
    }
}
