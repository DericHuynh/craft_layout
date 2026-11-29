//! A message in the flow of the page, after GPUI-Kit's `Alert`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use super::icon::{Icon, IconName};
use crate::a11y::Role;
use crate::style::{Color, StyleRefinement, Styled, StyledExt};
use crate::theme::colors;
use crate::view::{FluentBuilder, InteractiveElement, IntoText, IntoView, ParentElement, TextSource, View, div, h_flex, text, v_flex};

/// What kind of message an alert is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlertVariant {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}

impl AlertVariant {
    fn icon(self) -> IconName {
        match self {
            AlertVariant::Info => IconName::Info,
            AlertVariant::Success => IconName::CircleCheck,
            AlertVariant::Warning => IconName::TriangleAlert,
            AlertVariant::Error => IconName::CircleX,
        }
    }

    fn color(self) -> Color {
        let c = colors();
        match self {
            AlertVariant::Info => c.info,
            AlertVariant::Success => c.success,
            AlertVariant::Warning => c.warning,
            AlertVariant::Error => c.danger,
        }
    }
}

/// An alert: an icon, an optional title and a message.
pub struct Alert<'a> {
    variant: AlertVariant,
    title: Option<TextSource<'a>>,
    message: TextSource<'a>,
    style: StyleRefinement,
}

styled_component!(Alert<'_>);

impl<'a> Alert<'a> {
    pub fn new(message: impl IntoText<'a>) -> Self {
        Self { variant: AlertVariant::Info, title: None, message: message.into_text(), style: StyleRefinement::default() }
    }

    pub fn info(message: impl IntoText<'a>) -> Self {
        Self::new(message)
    }

    pub fn success(message: impl IntoText<'a>) -> Self {
        Self { variant: AlertVariant::Success, ..Self::new(message) }
    }

    pub fn warning(message: impl IntoText<'a>) -> Self {
        Self { variant: AlertVariant::Warning, ..Self::new(message) }
    }

    pub fn error(message: impl IntoText<'a>) -> Self {
        Self { variant: AlertVariant::Error, ..Self::new(message) }
    }

    pub fn title(mut self, title: impl IntoText<'a>) -> Self {
        self.title = Some(title.into_text());
        self
    }

    pub fn variant(&self) -> AlertVariant {
        self.variant
    }
}

impl<'a> IntoView<'a> for Alert<'a> {
    fn into_view(self) -> View<'a> {
        let color = self.variant.color();
        h_flex()
            .role(Role::Alert)
            .items_start()
            .gap_3()
            .px_4()
            .py_3()
            .rounded_lg()
            .border_1()
            .border_color(color.opacity(0.4))
            .bg(color.opacity(0.08))
            .child(div().pt_0p5().text_color(color).child(Icon::new(self.variant.icon())))
            .child(
                v_flex()
                    .flex_1()
                    .gap_1()
                    .when_some(self.title, |column, title| column.child(text(title).text_sm().font_semibold()))
                    .child(text(self.message).text_sm()),
            )
            .refine_style(&self.style)
            .into_view()
    }
}
