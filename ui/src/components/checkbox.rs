//! Checkable controls, after GPUI-Kit's `Checkbox` and `Switch`: a box (or
//! track) and an optional label, toggled by a click, Enter or Space.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::{Disableable, styled_component};
use super::icon::{Icon, IconName};
use crate::a11y::Role;
use crate::style::{StyleRefinement, Styled, StyledExt, px};
use crate::theme::colors;
use crate::view::{FluentBuilder, InteractiveElement, IntoProp, IntoText, IntoView, ParentElement, Prop, Text, TextSource, View, constant, div, dynamic, scoped, text};
use alloc::boxed::Box;

/// What a checkable control holds once mounted, shared by its closures.
struct Checkable<'a> {
    checked: Prop<'a, bool>,
    /// Neither on nor off (some of a group); a click turns it on.
    indeterminate: Prop<'a, bool>,
    disabled: Prop<'a, bool>,
    on_click: Option<Box<dyn Fn(bool) + 'a>>,
}

impl Checkable<'_> {
    fn toggle(&self) {
        if self.disabled.get() {
            return;
        }
        if let Some(on_click) = &self.on_click {
            on_click(self.indeterminate.get() || !self.checked.get());
        }
    }
}

/// The parts every checkable control has.
struct Parts<'a> {
    id: Text<'a>,
    label: Option<TextSource<'a>>,
    accessibility_label: Option<Text<'a>>,
    checked: Prop<'a, bool>,
    indeterminate: Prop<'a, bool>,
    disabled: Prop<'a, bool>,
    on_click: Option<Box<dyn Fn(bool) + 'a>>,
}

impl<'a> Parts<'a> {
    fn new(id: Text<'a>) -> Self {
        Self { id, label: None, accessibility_label: None, checked: constant(false), indeterminate: constant(false), disabled: constant(false), on_click: None }
    }

    /// The control: `indicator` drawn from the checked state, then the
    /// label. A disabled control takes no focus; `blocks_parent` also stops
    /// a click on it from reaching its ancestors.
    fn into_view(self, role: Role, blocks_parent: bool, style: StyleRefinement, indicator: impl for<'b> Fn(&'b Checkable<'a>) -> View<'b> + 'a) -> View<'a> {
        let Parts { id, label, accessibility_label, checked, indeterminate, disabled, on_click } = self;
        scoped(move |cx| {
            let state = cx.alloc(Checkable { checked, indeterminate, disabled, on_click });
            let inert = crate::reactive::untrack(|| state.disabled.get());
            div()
                .id(id)
                .role(role)
                .checked(move || state.checked.get() && !state.indeterminate.get())
                .aria_disabled(move || state.disabled.get())
                .when_some(accessibility_label, |root, name| root.aria_label(name))
                .when(!inert, |root| root.focusable().cursor_pointer())
                .h_flex()
                .gap_2()
                .items_center()
                .reactive(move |s| if state.disabled.get() { s.opacity(0.5).cursor_not_allowed() } else { s })
                .on_click(move |event| {
                    if state.disabled.get() {
                        if blocks_parent {
                            event.stop_propagation();
                        }
                        return;
                    }
                    state.toggle();
                })
                .child(indicator(state))
                .when_some(label, |root, label| root.child(text(label).text_sm()))
                .refine_style(&style)
                .into_view()
        })
    }
}

/// A checkbox, as GPUI-Kit's `Checkbox`. It shows `checked` and calls
/// `on_click` with the value it should change to.
pub struct Checkbox<'a> {
    parts: Parts<'a>,
    style: StyleRefinement,
}

styled_component!(Checkbox<'_>);

impl<'a> Checkbox<'a> {
    pub fn new(id: impl Into<Text<'a>>) -> Self {
        Self { parts: Parts::new(id.into()), style: StyleRefinement::default() }
    }

    pub fn label(mut self, label: impl IntoText<'a>) -> Self {
        self.parts.label = Some(label.into_text());
        self
    }

    /// The name assistive technology reads, when the label does not say it.
    pub fn accessibility_label(mut self, label: impl Into<Text<'a>>) -> Self {
        self.parts.accessibility_label = Some(label.into());
        self
    }

    pub fn checked(mut self, checked: impl IntoProp<'a, bool>) -> Self {
        self.parts.checked = checked.into_prop();
        self
    }

    /// Neither checked nor not, as a "select all" over a partial
    /// selection. A click checks it.
    pub fn indeterminate(mut self, indeterminate: impl IntoProp<'a, bool>) -> Self {
        self.parts.indeterminate = indeterminate.into_prop();
        self
    }

    /// Called with the new value when the user toggles it.
    pub fn on_click(mut self, on_click: impl Fn(bool) + 'a) -> Self {
        self.parts.on_click = Some(Box::new(on_click));
        self
    }
}

impl<'a> Disableable<'a> for Checkbox<'a> {
    fn disabled(mut self, disabled: impl IntoProp<'a, bool>) -> Self {
        self.parts.disabled = disabled.into_prop();
        self
    }
}

impl<'a> IntoView<'a> for Checkbox<'a> {
    fn into_view(self) -> View<'a> {
        // A disabled checkbox lets the click reach its ancestors.
        self.parts.into_view(Role::Checkbox, false, self.style, |state| {
            div()
                .size_4()
                .flex_shrink_0()
                .rounded_sm()
                .border_1()
                .flex()
                .items_center()
                .justify_center()
                .reactive(move |s| {
                    if state.checked.get() || state.indeterminate.get() { s.bg(colors().primary).border_color(colors().primary).text_color(colors().primary_foreground) } else { s.border_color(colors().input) }
                })
                .child(dynamic(move || {
                    let icon = if state.indeterminate.get() { Some(IconName::Minus) } else { state.checked.get().then_some(IconName::Check) };
                    icon.map(|icon| Icon::new(icon).size(px(12.0)))
                }))
                .into_view()
        })
    }
}

/// A switch, as GPUI-Kit's `Switch`: a track whose thumb slides between
/// off and on.
pub struct Switch<'a> {
    parts: Parts<'a>,
    style: StyleRefinement,
}

styled_component!(Switch<'_>);

impl<'a> Switch<'a> {
    pub fn new(id: impl Into<Text<'a>>) -> Self {
        Self { parts: Parts::new(id.into()), style: StyleRefinement::default() }
    }

    pub fn label(mut self, label: impl IntoText<'a>) -> Self {
        self.parts.label = Some(label.into_text());
        self
    }

    pub fn accessibility_label(mut self, label: impl Into<Text<'a>>) -> Self {
        self.parts.accessibility_label = Some(label.into());
        self
    }

    pub fn checked(mut self, checked: impl IntoProp<'a, bool>) -> Self {
        self.parts.checked = checked.into_prop();
        self
    }

    pub fn on_click(mut self, on_click: impl Fn(bool) + 'a) -> Self {
        self.parts.on_click = Some(Box::new(on_click));
        self
    }
}

impl<'a> Disableable<'a> for Switch<'a> {
    fn disabled(mut self, disabled: impl IntoProp<'a, bool>) -> Self {
        self.parts.disabled = disabled.into_prop();
        self
    }
}

impl<'a> IntoView<'a> for Switch<'a> {
    fn into_view(self) -> View<'a> {
        // A disabled switch keeps the click from its ancestors.
        self.parts.into_view(Role::Switch, true, self.style, |state| {
            // The track keeps its size however long the label.
            div()
                .w_9()
                .h_5()
                .p(px(2.0))
                .flex_shrink_0()
                .rounded_full()
                .reactive(move |s| s.bg(if state.checked.get() { colors().primary } else { colors().input }))
                .child(div().size_4().rounded_full().bg(colors().background).shadow_xs().reactive(move |s| s.ml(px(if state.checked.get() { 16.0 } else { 0.0 }))))
                .into_view()
        })
    }
}
