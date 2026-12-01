//! A breadcrumb trail, after GPUI-Kit's `Breadcrumb`: the path to the
//! current page, each step a link but the last.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use super::icon::{Icon, IconName};
use crate::a11y::Role;
use crate::style::{StyleRefinement, Styled, px};
use crate::view::{FluentBuilder, InteractiveElement, IntoText, IntoView, ParentElement, Text, TextSource, View, text};
use alloc::boxed::Box;
use alloc::vec::Vec;

/// One step of a breadcrumb.
pub struct BreadcrumbItem<'a> {
    label: TextSource<'a>,
    icon: Option<IconName>,
    on_click: Option<Box<dyn Fn(&crate::events::ClickEvent) + 'a>>,
}

impl<'a> BreadcrumbItem<'a> {
    pub fn new(label: impl IntoText<'a>) -> Self {
        Self { label: label.into_text(), icon: None, on_click: None }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn on_click(mut self, on_click: impl Fn(&crate::events::ClickEvent) + 'a) -> Self {
        self.on_click = Some(Box::new(on_click));
        self
    }
}

/// A breadcrumb trail.
pub struct Breadcrumb<'a> {
    items: Vec<BreadcrumbItem<'a>>,
    /// `None`: "Breadcrumb" in the active strings.
    accessibility_label: Option<Text<'a>>,
    style: StyleRefinement,
}

styled_component!(Breadcrumb<'_>);

impl<'a> Breadcrumb<'a> {
    pub fn new() -> Self {
        Self { items: Vec::new(), accessibility_label: None, style: StyleRefinement::default() }
    }

    pub fn child(mut self, item: BreadcrumbItem<'a>) -> Self {
        self.items.push(item);
        self
    }

    pub fn accessibility_label(mut self, label: impl Into<Text<'a>>) -> Self {
        self.accessibility_label = Some(label.into());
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
        use crate::looks::BreadcrumbPart;
        let look = |part| crate::recipe::ambient_look::<crate::looks::Breadcrumb>(&part);
        let (step_look, current_look, separator_look) = (look(BreadcrumbPart::Step), look(BreadcrumbPart::Current), look(BreadcrumbPart::Separator));
        let count = self.items.len();
        let steps = self.items.into_iter().enumerate().flat_map(move |(index, item)| {
            let last = index + 1 == count;
            let linked = item.on_click.is_some() && !last;
            let step = row().items_center()
                .when(last, |step| step.refine_style(&current_look.base))
                .when(!last, |step| step.refine_style(&step_look.base))
                .when(linked, |step| step.look(&step_look.interactions()))
                .when_some(item.icon, |step, icon| step.child(Icon::new(icon)))
                .child(text(item.label))
                .when_some(item.on_click.filter(|_| !last), |step, on_click| {
                    step.role(Role::Link).focusable().cursor_pointer().on_click(move |event| on_click(event))
                });
            let separator = (!last).then(|| column().look(&separator_look).child(Icon::new(IconName::ChevronRight).size(px(14.0))));
            core::iter::once(step.into_view()).chain(separator.map(IntoView::into_view))
        });
        row().items_center()
            .role(Role::Navigation)
            .aria_label(self.accessibility_label.map_or_else(|| crate::view::msg(crate::strings::KitMessage::Breadcrumb), crate::view::TextSource::fixed))
            .look(&look(BreadcrumbPart::Root))
            .children(steps)
            .refine_style(&self.style)
            .into_view()
    }
}
