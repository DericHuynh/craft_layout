//! A message in the flow of the page, after GPUI-Kit's `Alert`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use super::icon::{Icon, IconName};
use crate::a11y::Role;
use crate::style::{Color, StyleRefinement, Styled, StyledExt};
use crate::theme::colors;
use crate::view::{FluentBuilder, InteractiveElement, IntoText, IntoView, ParentElement, TextSource, View, text};

crate::open_enum! {
/// What kind of message an alert is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlertVariant in alert_variant_views {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}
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

    pub(crate) fn color(self) -> Color {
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
        let Alert { variant, title, message, style } = self;
        crate::view::scoped(move |cx| {
        let looks = |icon| cx.look::<crate::looks::Alert>(&crate::looks::AlertOptions { variant, icon });
        row().items_center()
            .role(Role::Alert)
            .look(&looks(false))
            .child(column().look(&looks(true)).child(Icon::new(variant.icon())))
            .item(
                column()
                    .gap_1()
                    .when_some(title, |column, title| column.child(text(title).text_sm().font_semibold()))
                    .child(text(message).text_sm()), |it| it.flex_1())
            .refine_style(&style)
            .into_view()
        })
    }
}
