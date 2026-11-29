//! A breadcrumb trail, after GPUI-Kit's `Breadcrumb`: the path to the
//! current page, each step a link but the last.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use super::icon::{Icon, IconName};
use crate::a11y::Role;
use crate::style::{StyleRefinement, Styled, StyledExt, px};
use crate::theme::colors;
use crate::view::{FluentBuilder, InteractiveElement, IntoText, IntoView, ParentElement, Text, TextSource, View, div, h_flex, text};
use alloc::boxed::Box;
use alloc::vec::Vec;

/// One step of a breadcrumb.
pub struct BreadcrumbItem<'a> {
    label: TextSource<'a>,
    icon: Option<IconName>,
    on_click: Option<Box<dyn Fn() + 'a>>,
}

impl<'a> BreadcrumbItem<'a> {
    pub fn new(label: impl IntoText<'a>) -> Self {
        Self { label: label.into_text(), icon: None, on_click: None }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn on_click(mut self, on_click: impl Fn() + 'a) -> Self {
        self.on_click = Some(Box::new(on_click));
        self
    }
}

/// A breadcrumb trail.
pub struct Breadcrumb<'a> {
    items: Vec<BreadcrumbItem<'a>>,
    accessibility_label: Text<'a>,
    style: StyleRefinement,
}

styled_component!(Breadcrumb<'_>);

impl<'a> Breadcrumb<'a> {
    pub fn new() -> Self {
        Self { items: Vec::new(), accessibility_label: Text::from("Breadcrumb"), style: StyleRefinement::default() }
    }

    pub fn child(mut self, item: BreadcrumbItem<'a>) -> Self {
        self.items.push(item);
        self
    }

    pub fn accessibility_label(mut self, label: impl Into<Text<'a>>) -> Self {
        self.accessibility_label = label.into();
        self
    }
}

impl Default for Breadcrumb<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> IntoView<'a> for Breadcrumb<'a> {
    fn into_view(self) -> View<'a> {
        let count = self.items.len();
        let steps = self.items.into_iter().enumerate().flat_map(move |(index, item)| {
            let last = index + 1 == count;
            let step = h_flex()
                .items_center()
                .gap_1()
                .px_1()
                .rounded_sm()
                .when(last, |step| step.text_color(colors().foreground).font_medium())
                .when(!last, |step| step.text_color(colors().muted_foreground))
                .when_some(item.icon, |step, icon| step.child(Icon::new(icon)))
                .child(text(item.label))
                .when_some(item.on_click.filter(|_| !last), |step, on_click| {
                    step.role(Role::Link).focusable().cursor_pointer().hover(|s| s.text_color(colors().foreground)).on_click(move |_| on_click())
                });
            let separator = (!last).then(|| div().text_color(colors().muted_foreground).child(Icon::new(IconName::ChevronRight).size(px(14.0))));
            core::iter::once(step.into_view()).chain(separator.map(IntoView::into_view))
        });
        h_flex()
            .role(Role::Navigation)
            .aria_label(self.accessibility_label)
            .items_center()
            .gap_1p5()
            .text_sm()
            .children(steps)
            .refine_style(&self.style)
            .into_view()
    }
}
