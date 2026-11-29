//! Radios, after GPUI-Kit's `Radio` and `RadioGroup`: one choice of
//! several, chosen by a click, Enter or Space, and moved with the arrows.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::{Disableable, styled_component};
use crate::a11y::Role;
use crate::events::Key;
use crate::style::{StyleRefinement, Styled, StyledExt};
use crate::theme::colors;
use crate::view::{FluentBuilder, InteractiveElement, IntoProp, IntoText, IntoView, NodeRef, ParentElement, Prop, Text, TextSource, View, constant, div, dynamic, scoped, text};
use alloc::boxed::Box;
use alloc::vec::Vec;

/// One radio: a circle and a label.
pub struct Radio<'a> {
    id: Text<'a>,
    label: Option<TextSource<'a>>,
    accessibility_label: Option<Text<'a>>,
    checked: Prop<'a, bool>,
    disabled: Prop<'a, bool>,
    on_click: Option<Box<dyn Fn(bool) + 'a>>,
    /// Set by a group: whether Tab stops here, and the element, to focus.
    tab_stop: Option<Prop<'a, bool>>,
    node_ref: Option<&'a NodeRef>,
    style: StyleRefinement,
}

styled_component!(Radio<'_>);

impl<'a> Radio<'a> {
    pub fn new(id: impl Into<Text<'a>>) -> Self {
        Self { id: id.into(), label: None, accessibility_label: None, checked: constant(false), disabled: constant(false), on_click: None, tab_stop: None, node_ref: None, style: StyleRefinement::default() }
    }

    pub fn label(mut self, label: impl IntoText<'a>) -> Self {
        self.label = Some(label.into_text());
        self
    }

    pub fn accessibility_label(mut self, label: impl Into<Text<'a>>) -> Self {
        self.accessibility_label = Some(label.into());
        self
    }

    pub fn checked(mut self, checked: impl IntoProp<'a, bool>) -> Self {
        self.checked = checked.into_prop();
        self
    }

    fn group_member(mut self, tab_stop: impl Fn() -> bool + 'a, node_ref: &'a NodeRef) -> Self {
        self.tab_stop = Some(tab_stop.into_prop());
        self.node_ref = Some(node_ref);
        self
    }

    /// Called with `true` when the user chooses it.
    pub fn on_click(mut self, on_click: impl Fn(bool) + 'a) -> Self {
        self.on_click = Some(Box::new(on_click));
        self
    }
}

impl<'a> Disableable<'a> for Radio<'a> {
    fn disabled(mut self, disabled: impl IntoProp<'a, bool>) -> Self {
        self.disabled = disabled.into_prop();
        self
    }
}

struct RadioState<'a> {
    checked: Prop<'a, bool>,
    disabled: Prop<'a, bool>,
    on_click: Option<Box<dyn Fn(bool) + 'a>>,
}

impl<'a> IntoView<'a> for Radio<'a> {
    fn into_view(self) -> View<'a> {
        let Radio { id, label, accessibility_label, checked, disabled, on_click, tab_stop, node_ref, style } = self;
        scoped(move |cx| {
            let state = cx.alloc(RadioState { checked, disabled, on_click });
            let inert = crate::reactive::untrack(|| state.disabled.get());
            div()
                .id(id)
                .role(Role::Radio)
                .checked(move || state.checked.get())
                .when_some(tab_stop, |root, stop| root.tab_stop(stop))
                .when_some(node_ref, |root, node_ref| root.node_ref(node_ref))
                .when_some(accessibility_label, |root, name| root.aria_label(name))
                .when(!inert, |root| root.focusable().cursor_pointer())
                .h_flex()
                .gap_2()
                .items_center()
                .reactive(move |s| if state.disabled.get() { s.opacity(0.5).cursor_not_allowed() } else { s })
                .on_click(move |_| {
                    if !state.disabled.get()
                        && !state.checked.get()
                        && let Some(on_click) = &state.on_click
                    {
                        on_click(true);
                    }
                })
                .child(
                    div()
                        .size_4()
                        .flex_shrink_0()
                        .rounded_full()
                        .border_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .reactive(move |s| s.border_color(if state.checked.get() { colors().primary } else { colors().input }))
                        .child(dynamic(move || state.checked.get().then(|| div().size_2().rounded_full().bg(colors().primary)))),
                )
                .when_some(label, |root, label| root.child(text(label).text_sm()))
                .refine_style(&style)
                .into_view()
        })
    }
}

/// Radios of which one is chosen, as GPUI-Kit's `RadioGroup`. Up and Left
/// choose the previous one, Down and Right the next.
pub struct RadioGroup<'a> {
    id: Text<'a>,
    vertical: bool,
    labels: Vec<TextSource<'a>>,
    selected: Prop<'a, Option<usize>>,
    disabled: Prop<'a, bool>,
    on_change: Option<Box<dyn Fn(usize) + 'a>>,
    style: StyleRefinement,
}

styled_component!(RadioGroup<'_>);

impl<'a> RadioGroup<'a> {
    pub fn vertical(id: impl Into<Text<'a>>) -> Self {
        Self { id: id.into(), vertical: true, labels: Vec::new(), selected: constant(None), disabled: constant(false), on_change: None, style: StyleRefinement::default() }
    }

    pub fn horizontal(id: impl Into<Text<'a>>) -> Self {
        Self { vertical: false, ..Self::vertical(id) }
    }

    /// A choice, labeled.
    pub fn child(mut self, label: impl IntoText<'a>) -> Self {
        self.labels.push(label.into_text());
        self
    }

    pub fn selected_index(mut self, selected: impl IntoProp<'a, Option<usize>>) -> Self {
        self.selected = selected.into_prop();
        self
    }

    /// Called with the index the user chose.
    pub fn on_change(mut self, on_change: impl Fn(usize) + 'a) -> Self {
        self.on_change = Some(Box::new(on_change));
        self
    }
}

impl<'a> Disableable<'a> for RadioGroup<'a> {
    fn disabled(mut self, disabled: impl IntoProp<'a, bool>) -> Self {
        self.disabled = disabled.into_prop();
        self
    }
}

struct GroupState<'a> {
    count: usize,
    selected: Prop<'a, Option<usize>>,
    disabled: Prop<'a, bool>,
    on_change: Option<Box<dyn Fn(usize) + 'a>>,
    refs: Vec<&'a NodeRef>,
}

impl GroupState<'_> {
    /// Choose `index` and move focus to it.
    fn move_to(&self, index: usize) {
        if let Some(el) = crate::reactive::untrack(|| self.refs[index].get()) {
            el.focus();
        }
        self.choose(index);
    }

    fn choose(&self, index: usize) {
        if !self.disabled.get()
            && let Some(on_change) = &self.on_change
        {
            on_change(index);
        }
    }
}

impl<'a> IntoView<'a> for RadioGroup<'a> {
    fn into_view(self) -> View<'a> {
        let RadioGroup { id, vertical, labels, selected, disabled, on_change, style } = self;
        scoped(move |cx| {
            let refs = labels.iter().map(|_| cx.node_ref()).collect();
            let state = cx.alloc(GroupState { count: labels.len(), selected, disabled, on_change, refs });
            let id_prefix: &str = cx.alloc(String::from(&*id));
            let radios = labels.into_iter().enumerate().map(move |(index, label)| {
                Radio::new(alloc::format!("{id_prefix}-{index}"))
                    .label(label)
                    .checked(move || state.selected.get() == Some(index))
                    .disabled(move || state.disabled.get())
                    .on_click(move |_| state.choose(index))
                    // One Tab stop: the chosen radio, or the first if none is.
                    .group_member(move || state.selected.get().unwrap_or(0) == index, state.refs[index])
            });
            div()
                .id(id)
                .role(Role::RadioGroup)
                .flex()
                .gap_3()
                .when(vertical, |root| root.flex_col())
                .when(!vertical, |root| root.flex_row())
                .on_key_down(move |event| {
                    let step: isize = match event.key {
                        Key::Up | Key::Left => -1,
                        Key::Down | Key::Right => 1,
                        _ => return,
                    };
                    let count = state.count as isize;
                    if count == 0 {
                        return;
                    }
                    let current = state.selected.get().map_or(-1, |at| at as isize);
                    let next = (current + step).rem_euclid(count) as usize;
                    state.move_to(next);
                    event.stop_propagation();
                })
                .children(radios)
                .refine_style(&style)
                .into_view()
        })
    }
}
