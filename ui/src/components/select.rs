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
use crate::name::{IdSpec, Part};
use crate::model::{IntoModel, Model};
use super::common::Disableable;
use super::icon::{Icon, IconName};
use super::popover::OverlayState;
use super::text_input::TextInput;
use crate::a11y::Role;
use crate::events::Key;
use crate::graph::Placement;
use crate::reactive::{Signal, untrack};
use crate::style::{StyleRefinement, Styled, px};
use crate::view::{FluentBuilder, InteractiveElement, IntoProp, IntoView, NodeRef, ParentElement, Prop, Text, View, constant, dynamic, portal, scoped, presence, text};
use crate::motion::Motion;
use alloc::boxed::Box;
use alloc::string::ToString;
use alloc::vec::Vec;
use core::fmt::Display;

/// A select editing `value`, one of `items`.
pub struct Select<'a, T: 'a> {
    id: Option<IdSpec>,
    value: Model<'a, Option<T>>,
    items: Prop<'a, Vec<T>>,
    disabled_items: Option<Box<dyn Fn(&T) -> bool + 'a>>,
    /// `None`: "Select…" in the active strings.
    placeholder: Option<Text<'a>>,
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
    /// A select choosing `value`: a signal it changes, a store field,
    /// `controlled(…)`, or read-only.
    pub fn new(value: impl IntoModel<'a, Option<T>>) -> Self {
        Self {
            id: None,
            value: value.into_model(),
            items: constant(Vec::new()),
            disabled_items: None,
            placeholder: None,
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
        self.placeholder = Some(placeholder.into());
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

/// `f`, typed as a view built in the scope and for the presence it is
/// given (closures can't say that their result borrows their arguments).
fn overlay_view<'c, F>(f: F) -> F
where
    F: for<'p> Fn(crate::reactive::Scope<'p, 'c>, &'p crate::view::Presence<'p>) -> View<'p> + 'c,
{
    f
}

impl<'a, T> Select<'a, T> {
    /// An id: say that something refers to this select. Its parts (the
    /// list, the search field) are named under it.
    pub fn id(mut self, key: impl crate::name::IdKey) -> Self {
        self.id = Some(IdSpec::Key(crate::name::intern(&key)));
        self
    }

    /// A whole id path, as it is.
    pub fn id_path(mut self, id: crate::name::Id) -> Self {
        self.id = Some(IdSpec::Path(id));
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
    fn step(&self, action: Option<crate::keymap::KitAction>) -> bool {
        let choosable = self.choosable();
        if choosable.is_empty() {
            return true;
        }
        let at = self.focused().and_then(|focused| choosable.iter().position(|&at| at == focused));
        let last = choosable.len() - 1;
        let next = match action {
            Some(crate::keymap::KitAction::Down) => at.map_or(0, |at| (at + 1).min(last)),
            Some(crate::keymap::KitAction::Up) => at.map_or(last, |at| at.saturating_sub(1)),
            Some(crate::keymap::KitAction::First) => 0,
            Some(crate::keymap::KitAction::Last) => last,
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
            let value = value.signal(cx);
            let state = cx.alloc(State { value, items, disabled_items, query, overlay, refs: core::cell::RefCell::new(Vec::new()), cx });
            let disabled = cx.alloc(disabled);
            let placeholder: &str = cx.alloc(placeholder.unwrap_or_else(|| Text::Owned(crate::strings::text(&crate::strings::KitMessage::Select))));
            let select_look = move |part| cx.look::<crate::looks::Select>(&part);
            let list_look = move |part| cx.look::<crate::looks::List>(&part);
            let trigger_look: &crate::recipe::Look = cx.alloc(select_look(crate::looks::SelectPart::Trigger));
            let placeholder_look: &crate::recipe::Look = cx.alloc(select_look(crate::looks::SelectPart::Placeholder));
            let option_look: &crate::recipe::Look = cx.alloc(list_look(crate::looks::ListPart::Option));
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
            let trigger = row().items_center()
                .id_spec(id)
                .node_ref(anchor)
                .role(Role::Combobox)
                .aria_label(accessibility_label.unwrap_or(Text::Borrowed(placeholder)))
                .aria_value_text(move || label().unwrap_or_default())
                .expanded(move || state.overlay.is_open())
                .aria_disabled(move || disabled.get())
                .when(!untrack(|| disabled.get()), |trigger| trigger.focusable().cursor_pointer())
                .look(trigger_look)
                .reactive(move |s| if disabled.get() { s.refine_style(&trigger_look.disabled) } else { s })
                .on_click(move |_| {
                    if !disabled.get() {
                        state.overlay.toggle();
                    }
                })
                .on_key_down(move |event| {
                    if matches!(event.kit_action(), Some(crate::keymap::KitAction::Down | crate::keymap::KitAction::Up)) || matches!(event.key, Key::Enter | Key::Space) || event.key == Key::Char(' ') {
                        if !state.overlay.is_open() {
                            open();
                        }
                        event.stop_propagation();
                    }
                })
                .item(column().min_w_0().whitespace_no_wrap().overflow_hidden().text_ellipsis().reactive(move |s| if label().is_none() { s.refine_style(&placeholder_look.base) } else { s }).child(text(move || label().unwrap_or_else(|| placeholder.to_string()))), |it| it.flex_1())
                .child(column().look(&select_look(crate::looks::SelectPart::Chevron)).child(Icon::new(IconName::ChevronsUpDown)));
            let list = overlay_view(move |_, shown| {
                let options = dynamic(move || {
                    let rows = state.visible().into_iter().map(move |(at, item)| {
                        let off = state.is_disabled(&item);
                        let chosen = untrack(|| state.value.with(|value| value.as_ref() == Some(&item)));
                        let node_ref = state.node_ref(at);
                        let name = item.to_string();
                        row().items_center()
                            .role(Role::Option)
                            .node_ref(node_ref)
                            .selected_state(chosen)
                            .when(off, |row| row.aria_disabled(true).refine_style(&option_look.disabled))
                            .when(!off, |row| {
                                let item = item.clone();
                                row.focusable()
                                    .tab_stop(false)
                                    .cursor_pointer()
                                    .look(&option_look.interactions())
                                    .on_click(move |_| state.choose(item.clone()))
                            })
                            .refine_style(&option_look.base)
                            .item(column().whitespace_no_wrap().child(name), |it| it.flex_1())
                            .child(column().size_4().child(chosen.then(|| Icon::new(IconName::Check))))
                    });
                    let mut rows: Vec<View<'_>> = rows.map(IntoView::into_view).collect();
                    if rows.is_empty() {
                        rows.push(column().look(&list_look(crate::looks::ListPart::Empty)).child(text(crate::view::msg(crate::strings::KitMessage::NoMatches))).into_view());
                    }
                    column().children(rows)
                });
                portal(
                    column()
                        .part(Part::List)
                        // In and out with a fade; inert while leaving.
                        .inert(move || shown.leaving())
                        .reactive(move |s| s.opacity(shown.progress()))
                        .role(Role::Listbox)
                        .focus_scope()
                        .look(&crate::recipe::ambient_look::<crate::looks::Surface>(&crate::looks::SurfaceKind::Listbox))
                        .p_1()
                        .gap_1()
                        .reactive(move |s| s.min_w(px(untrack(|| anchor.get()).map_or(180.0, |el| el.bounds().width))))
                        .anchored(anchor, Placement::BottomStart, 4.0)
                        .on_dismiss(move || {
                            state.query.set(String::new());
                            state.overlay.dismiss();
                        })
                        .on_key_down(move |event| {
                            let action = event.kit_action();
                            let handled = match event.key {
                                _ if matches!(action, Some(crate::keymap::KitAction::FocusNext | crate::keymap::KitAction::FocusPrevious)) => {
                                    state.overlay.dismiss();
                                    true
                                }
                                Key::Enter if searchable && state.focused().is_none() => {
                                    if let Some(&first) = state.choosable().first() {
                                        state.choose(untrack(|| state.items.get())[first].clone());
                                    }
                                    true
                                }
                                _ => state.step(action),
                            };
                            if handled {
                                event.stop_propagation();
                            }
                        })
                        .when(searchable, |list| list.child(TextInput::new(query).part(Part::Search).placeholder(crate::strings::text(&crate::strings::KitMessage::Search))))
                        .child(options),
                )
                .into_view()
            });
            column().child(trigger).child(presence(move || state.overlay.is_open(), Motion::Fast, move |inner, shown| list(inner, shown))).refine_style(&style).into_view()
        })
    }
}
