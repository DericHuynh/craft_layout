//! Content that opens and closes, after GPUI-Kit's `Collapsible` and
//! `Accordion`. Closed content is unmounted: its state goes with it.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use super::icon::{Icon, IconName};
use crate::a11y::Role;
use crate::reactive::{Scope, Signal};
use crate::style::{StyleRefinement, Styled, StyledExt};
use crate::theme::colors;
use crate::view::{FluentBuilder, InteractiveElement, IntoProp, IntoText, IntoView, ParentElement, Prop, Text, TextSource, View, constant, div, dynamic, h_flex, scoped, show, text, v_flex};
use alloc::boxed::Box;
use alloc::vec::Vec;

type Content<'a> = Box<dyn for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a>;

/// A trigger and the content it shows while `open`.
pub struct Collapsible<'a> {
    open: Prop<'a, bool>,
    trigger: Option<View<'a>>,
    content: Option<Content<'a>>,
    style: StyleRefinement,
}

styled_component!(Collapsible<'_>);

impl<'a> Collapsible<'a> {
    pub fn new() -> Self {
        Self { open: constant(false), trigger: None, content: None, style: StyleRefinement::default() }
    }

    /// Whether the content is shown: a value or a signal.
    pub fn open(mut self, open: impl IntoProp<'a, bool>) -> Self {
        self.open = open.into_prop();
        self
    }

    /// Always shown, above the content.
    pub fn trigger(mut self, trigger: impl IntoView<'a>) -> Self {
        self.trigger = Some(trigger.into_view());
        self
    }

    /// Made when it opens and dropped when it closes.
    pub fn content(mut self, content: impl for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a) -> Self {
        self.content = Some(Box::new(content));
        self
    }
}

impl Default for Collapsible<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> IntoView<'a> for Collapsible<'a> {
    fn into_view(self) -> View<'a> {
        let Collapsible { open, trigger, content, style } = self;
        scoped(move |cx| {
            let open = cx.alloc(open);
            let content = cx.alloc(content);
            v_flex()
                // The trigger keeps its own width; the content takes the row.
                .when_some(trigger, |column, trigger| column.child(h_flex().child(trigger)))
                .child(show(move || open.get(), move |inner| content.as_ref().map_or_else(View::empty, |content| content(inner.nest(cx)))))
                .refine_style(&style)
                .into_view()
        })
    }
}

/// One section of an accordion.
pub struct AccordionItem<'a> {
    title: Option<TextSource<'a>>,
    icon: Option<IconName>,
    open: Prop<'a, bool>,
    disabled: bool,
    content: Option<Content<'a>>,
}

impl<'a> AccordionItem<'a> {
    pub fn new() -> Self {
        Self { title: None, icon: None, open: constant(false), disabled: false, content: None }
    }

    pub fn title(mut self, title: impl IntoText<'a>) -> Self {
        self.title = Some(title.into_text());
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Whether it is open: the first value, and every change of a signal.
    /// The user opens and closes it in between.
    pub fn open(mut self, open: impl IntoProp<'a, bool>) -> Self {
        self.open = open.into_prop();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn content(mut self, content: impl for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a) -> Self {
        self.content = Some(Box::new(content));
        self
    }
}

impl Default for AccordionItem<'_> {
    fn default() -> Self {
        Self::new()
    }
}

/// Sections whose headers open and close them. Unless `multiple`, opening
/// one closes the others.
pub struct Accordion<'a> {
    id: Text<'a>,
    items: Vec<AccordionItem<'a>>,
    multiple: bool,
    bordered: bool,
    on_toggle: Option<Box<dyn Fn(usize, bool) + 'a>>,
    style: StyleRefinement,
}

styled_component!(Accordion<'_>);

impl<'a> Accordion<'a> {
    pub fn new(id: impl Into<Text<'a>>) -> Self {
        Self { id: id.into(), items: Vec::new(), multiple: false, bordered: true, on_toggle: None, style: StyleRefinement::default() }
    }

    /// Add a section, built from a fresh item.
    pub fn item(mut self, build: impl FnOnce(AccordionItem<'a>) -> AccordionItem<'a>) -> Self {
        self.items.push(build(AccordionItem::new()));
        self
    }

    /// Whether several sections can be open at once.
    pub fn multiple(mut self, multiple: bool) -> Self {
        self.multiple = multiple;
        self
    }

    pub fn bordered(mut self, bordered: bool) -> Self {
        self.bordered = bordered;
        self
    }

    /// Called with a section's index and whether it opened.
    pub fn on_toggle_click(mut self, on_toggle: impl Fn(usize, bool) + 'a) -> Self {
        self.on_toggle = Some(Box::new(on_toggle));
        self
    }
}

struct AccordionState<'a> {
    open: &'a Signal<Vec<bool>>,
    multiple: bool,
    on_toggle: Option<Box<dyn Fn(usize, bool) + 'a>>,
}

impl AccordionState<'_> {
    fn is_open(&self, index: usize) -> bool {
        self.open.with(|open| open.get(index).copied().unwrap_or(false))
    }

    fn set(&self, index: usize, on: bool) {
        let multiple = self.multiple;
        self.open.update(|open| {
            if on && !multiple {
                open.iter_mut().for_each(|open| *open = false);
            }
            if let Some(open) = open.get_mut(index) {
                *open = on;
            }
        });
    }

    fn toggle(&self, index: usize) {
        let on = !crate::reactive::untrack(|| self.is_open(index));
        self.set(index, on);
        if let Some(on_toggle) = &self.on_toggle {
            on_toggle(index, on);
        }
    }
}

impl<'a> IntoView<'a> for Accordion<'a> {
    fn into_view(self) -> View<'a> {
        let Accordion { id, items, multiple, bordered, on_toggle, style } = self;
        scoped(move |cx| {
            let initial = items.iter().map(|item| crate::reactive::untrack(|| item.open.get())).collect();
            let state = cx.alloc(AccordionState { open: cx.signal(initial), multiple, on_toggle });
            let count = items.len();
            let sections = items.into_iter().enumerate().map(move |(index, item)| {
                let AccordionItem { title, icon, open, disabled, content } = item;
                // A signal given as `open` keeps driving the section.
                if !matches!(open, Prop::Value(_)) {
                    let open = cx.alloc(open);
                    cx.effect(move || open.get(), move |on, previous| {
                        if previous.is_some() {
                            state.set(index, *on);
                        }
                    });
                }
                let content = cx.alloc(content);
                v_flex()
                    .when(bordered && index + 1 < count, |section| section.border_b_1().border_color(colors().border))
                    .child(
                        h_flex()
                            .role(Role::Button)
                            .expanded(move || state.is_open(index))
                            .when(disabled, |header| header.aria_disabled(true).opacity(0.5).cursor_not_allowed())
                            .when(!disabled, |header| header.focusable().cursor_pointer().on_click(move |_| state.toggle(index)))
                            .items_center()
                            .gap_2()
                            .py_3()
                            .text_sm()
                            .font_medium()
                            .when_some(icon, |header, icon| header.child(Icon::new(icon)))
                            .when_some(title, |header, title| header.child(div().flex_1().child(text(title))))
                            .child(div().text_color(colors().muted_foreground).child(dynamic(move || Icon::new(if state.is_open(index) { IconName::ChevronUp } else { IconName::ChevronDown })))),
                    )
                    .child(show(move || state.is_open(index), move |inner| div().pb_3().text_sm().child(content.as_ref().map_or_else(View::empty, |content| content(inner.nest(cx)))).into_view()))
            });
            v_flex()
                .id(id)
                .when(bordered, |root| root.px_4().rounded_lg().border_1().border_color(colors().border))
                .children(sections)
                .refine_style(&style)
                .into_view()
        })
    }
}
