//! A select, after GPUI-Kit's `Select`: a trigger showing the chosen item
//! and, while open, a list of the items under it.
//!
//! On the trigger, Down, Up, Enter and Space open the list. The open list
//! has focus on the chosen item (or the search field, when searchable):
//! Up and Down move past disabled items, Home and End go to the ends,
//! Enter or Space chooses, Escape and Tab close. Focus goes back to the
//! trigger when it closes.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::Disableable;
use super::icon::{Icon, IconName};
use super::popover::OverlayState;
use super::text_input::TextInput;
use crate::a11y::Role;
use crate::events::Key;
use crate::graph::Placement;
use crate::reactive::{Signal, untrack};
use crate::style::{StyleRefinement, Styled, StyledExt, px};
use crate::theme::colors;
use crate::view::{FluentBuilder, InteractiveElement, IntoProp, IntoView, NodeRef, ParentElement, Prop, Text, View, constant, div, dynamic, h_flex, portal, scoped, show, text, v_flex};
use alloc::boxed::Box;
use alloc::string::ToString;
use alloc::vec::Vec;
use core::fmt::Display;

/// A select editing `value`, one of `items`.
pub struct Select<'a, T: 'a> {
    id: Text<'a>,
    value: &'a Signal<Option<T>>,
    items: Prop<'a, Vec<T>>,
    disabled_items: Option<Box<dyn Fn(&T) -> bool + 'a>>,
    placeholder: Text<'a>,
    accessibility_label: Option<Text<'a>>,
    searchable: bool,
    disabled: Prop<'a, bool>,
    style: StyleRefinement,
}

impl<T> crate::style::Styled for Select<'_, T> {
    #[inline(always)]
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl<'a, T: Clone + PartialEq + Display + 'a> Select<'a, T> {
    pub fn new(id: impl Into<Text<'a>>, value: &'a Signal<Option<T>>) -> Self {
        Self {
            id: id.into(),
            value,
            items: constant(Vec::new()),
            disabled_items: None,
            placeholder: Text::Borrowed("Select…"),
            accessibility_label: None,
            searchable: false,
            disabled: constant(false),
            style: StyleRefinement::default(),
        }
    }

    /// The choices: a list or a signal of one. When the chosen item leaves
    /// the list, the select is cleared.
    pub fn items(mut self, items: impl IntoProp<'a, Vec<T>>) -> Self {
        self.items = items.into_prop();
        self
    }

    /// Items that are shown but can't be chosen.
    pub fn disabled_items(mut self, disabled: impl Fn(&T) -> bool + 'a) -> Self {
        self.disabled_items = Some(Box::new(disabled));
        self
    }

    /// Shown while nothing is chosen.
    pub fn placeholder(mut self, placeholder: impl Into<Text<'a>>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// The name assistive technology reads; the placeholder still shows.
    pub fn accessibility_label(mut self, label: impl Into<Text<'a>>) -> Self {
        self.accessibility_label = Some(label.into());
        self
    }

    /// A search field over the list, filtering it.
    pub fn searchable(mut self, searchable: bool) -> Self {
        self.searchable = searchable;
        self
    }
}

impl<'a, T> Disableable<'a> for Select<'a, T> {
    fn disabled(mut self, disabled: impl IntoProp<'a, bool>) -> Self {
        self.disabled = disabled.into_prop();
        self
    }
}

/// An open select's state.
struct State<'a, T: 'a> {
    value: &'a Signal<Option<T>>,
    items: Prop<'a, Vec<T>>,
    disabled_items: Option<Box<dyn Fn(&T) -> bool + 'a>>,
    query: &'a Signal<String>,
    overlay: &'a OverlayState<'a>,
    /// The listed items' elements, by position in the full list, made as
    /// the list grows.
    refs: core::cell::RefCell<Vec<&'a NodeRef>>,
    cx: crate::reactive::Cx<'a>,
}

impl<'a, T: Clone + PartialEq + Display> State<'a, T> {
    fn is_disabled(&self, item: &T) -> bool {
        self.disabled_items.as_ref().is_some_and(|disabled| disabled(item))
    }

    /// The items the search leaves, with their positions.
    fn visible(&self) -> Vec<(usize, T)> {
        let query = self.query.with(|query| query.to_lowercase());
        self.items.get().into_iter().enumerate().filter(|(_, item)| query.is_empty() || item.to_string().to_lowercase().contains(&query)).collect()
    }

    /// The enabled visible items' positions.
    fn choosable(&self) -> Vec<usize> {
        untrack(|| self.visible()).into_iter().filter(|(_, item)| !self.is_disabled(item)).map(|(at, _)| at).collect()
    }

    fn choose(&self, item: T) {
        if self.is_disabled(&item) {
            return;
        }
        self.value.set(Some(item));
        self.query.set(String::new());
        self.overlay.dismiss();
    }

    /// The element of the item at `at`.
    fn node_ref(&self, at: usize) -> &'a NodeRef {
        let mut refs = self.refs.borrow_mut();
        while refs.len() <= at {
            refs.push(self.cx.node_ref());
        }
        refs[at]
    }

    fn focus(&self, at: usize) {
        if let Some(el) = untrack(|| self.node_ref(at).get()) {
            el.focus();
        }
    }

    fn focused(&self) -> Option<usize> {
        let refs = self.refs.borrow();
        untrack(|| refs.iter().position(|node_ref| node_ref.get().is_some_and(|el| el.is_focused())))
    }

    /// Move focus `step` through the choosable items, or to an end.
    fn step(&self, key: &Key) -> bool {
        let choosable = self.choosable();
        if choosable.is_empty() {
            return true;
        }
        let at = self.focused().and_then(|focused| choosable.iter().position(|&at| at == focused));
        let last = choosable.len() - 1;
        let next = match key {
            Key::Down => at.map_or(0, |at| (at + 1).min(last)),
            Key::Up => at.map_or(last, |at| at.saturating_sub(1)),
            Key::Home => 0,
            Key::End => last,
            _ => return false,
        };
        self.focus(choosable[next]);
        true
    }
}

impl<'a, T: Clone + PartialEq + Display + 'a> IntoView<'a> for Select<'a, T> {
    fn into_view(self) -> View<'a> {
        let Select { id, value, items, disabled_items, placeholder, accessibility_label, searchable, disabled, style } = self;
        scoped(move |cx| {
            let overlay: &OverlayState<'_> = cx.overlay_state();
            let anchor = cx.node_ref();
            let query = cx.signal(String::new());
            let state = cx.alloc(State { value, items, disabled_items, query, overlay, refs: core::cell::RefCell::new(Vec::new()), cx });
            let disabled = cx.alloc(disabled);
            let placeholder: &str = cx.alloc(placeholder);
            let ids: &str = cx.alloc(String::from(&*id));
            // A chosen item that left the list is no longer chosen.
            cx.effect(
                move || state.value.with(|value| value.as_ref().is_some_and(|value| !state.items.get().contains(value))),
                move |&gone, _| {
                    if gone {
                        state.value.set(None);
                    }
                },
            );
            let label = move || state.value.with(|value| value.as_ref().map(ToString::to_string));
            let open = move || {
                if !untrack(|| disabled.get()) {
                    state.overlay.open.set(true);
                }
            };
            let trigger = h_flex()
                .id(id)
                .node_ref(anchor)
                .role(Role::Combobox)
                .aria_label(accessibility_label.unwrap_or(Text::Borrowed(placeholder)))
                .aria_value_text(move || label().unwrap_or_default())
                .expanded(move || state.overlay.is_open())
                .aria_disabled(move || disabled.get())
                .when(!untrack(|| disabled.get()), |trigger| trigger.focusable().cursor_pointer())
                .items_center()
                .justify_between()
                .gap_2()
                .h_9()
                .px_3()
                .min_w(px(180.0))
                .rounded_md()
                .border_1()
                .border_color(colors().input)
                .bg(colors().background)
                .text_sm()
                .shadow_xs()
                .reactive(move |s| if disabled.get() { s.opacity(0.5).cursor_not_allowed() } else { s })
                .on_click(move |_| {
                    if !disabled.get() {
                        state.overlay.toggle();
                    }
                })
                .on_key_down(move |event| {
                    if matches!(event.key, Key::Down | Key::Up | Key::Enter | Key::Space) || event.key == Key::Char(' ') {
                        if !state.overlay.is_open() {
                            open();
                        }
                        event.stop_propagation();
                    }
                })
                .child(div().flex_1().min_w_0().whitespace_nowrap().overflow_hidden().text_ellipsis().reactive(move |s| if label().is_none() { s.text_color(colors().muted_foreground) } else { s }).child(text(move || label().unwrap_or_else(|| placeholder.to_string()))))
                .child(div().text_color(colors().muted_foreground).child(Icon::new(IconName::ChevronsUpDown)));
            let list = move || {
                let options = dynamic(move || {
                    let rows = state.visible().into_iter().map(move |(at, item)| {
                        let off = state.is_disabled(&item);
                        let chosen = untrack(|| state.value.with(|value| value.as_ref() == Some(&item)));
                        let node_ref = state.node_ref(at);
                        let name = item.to_string();
                        h_flex()
                            .role(Role::Option)
                            .node_ref(node_ref)
                            .selected_state(chosen)
                            .when(off, |row| row.aria_disabled(true).opacity(0.5))
                            .when(!off, |row| {
                                let item = item.clone();
                                row.focusable()
                                    .tab_stop(false)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(colors().accent))
                                    .focus(|s| s.bg(colors().accent))
                                    .on_click(move |_| state.choose(item.clone()))
                            })
                            .items_center()
                            .gap_2()
                            .h_8()
                            .px_2()
                            .rounded_md()
                            .text_sm()
                            .child(div().flex_1().whitespace_nowrap().child(name))
                            .child(div().size_4().child(chosen.then(|| Icon::new(IconName::Check))))
                    });
                    let mut rows: Vec<View<'_>> = rows.map(IntoView::into_view).collect();
                    if rows.is_empty() {
                        rows.push(div().px_2().py_3().text_sm().text_color(colors().muted_foreground).child("No matches").into_view());
                    }
                    v_flex().children(rows)
                });
                portal(
                    v_flex()
                        .id(alloc::format!("{ids}-list"))
                        .role(Role::Listbox)
                        .focus_scope()
                        .popover_style()
                        .p_1()
                        .gap_1()
                        .reactive(move |s| s.min_w(px(untrack(|| anchor.get()).map_or(180.0, |el| el.bounds().width))))
                        .anchored(anchor, Placement::BottomStart, 4.0)
                        .on_dismiss(move || {
                            state.query.set(String::new());
                            state.overlay.dismiss();
                        })
                        .on_key_down(move |event| {
                            let handled = match event.key {
                                Key::Tab => {
                                    state.overlay.dismiss();
                                    true
                                }
                                Key::Enter if searchable && state.focused().is_none() => {
                                    if let Some(&first) = state.choosable().first() {
                                        state.choose(untrack(|| state.items.get())[first].clone());
                                    }
                                    true
                                }
                                ref key => state.step(key),
                            };
                            if handled {
                                event.stop_propagation();
                            }
                        })
                        .when(searchable, |list| list.child(TextInput::new(alloc::format!("{ids}-search"), query).placeholder("Search…")))
                        .child(options),
                )
                .into_view()
            };
            div().child(trigger).child(show(move || state.overlay.is_open(), move |_| list())).refine_style(&style).into_view()
        })
    }
}
