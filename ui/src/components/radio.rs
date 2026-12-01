//! Radios, after GPUI-Kit's `Radio` and `RadioGroup`: one choice of
//! several, chosen by a click, Enter or Space, and moved with the arrows.
//! A group chooses among the app's own values (`RadioGroup<V>`), held in a
//! [`Model`](crate::model::Model); the look is the
//! [`Choice`](crate::looks::Choice) recipe's.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::identified_component;
use crate::name::{IdSpec, Part};
use super::common::{Disableable, styled_component};
use crate::a11y::Role;
use crate::looks::ChoicePart;
use crate::model::{Bound, IntoModel, Model};
use crate::recipe::Look;
use crate::style::{StyleRefinement, Styled};
use crate::view::{FluentBuilder, InteractiveElement, IntoProp, IntoText, IntoView, NodeRef, ParentElement, Prop, Text, TextSource, View, constant, dynamic, scoped, text};
use alloc::vec::Vec;

identified_component!(Radio<'_> => id);

/// One radio: a circle and a label. Choosing it sets its value to `true`.
pub struct Radio<'a> {
    id: Option<IdSpec>,
    label: Option<TextSource<'a>>,
    accessibility_label: Option<Text<'a>>,
    checked: Model<'a, bool>,
    disabled: Prop<'a, bool>,
    /// Set by a group: whether Tab stops here, and the element, to focus.
    tab_stop: Option<Prop<'a, bool>>,
    node_ref: Option<&'a NodeRef>,
    style: StyleRefinement,
}

styled_component!(Radio<'_>);

impl<'a> Radio<'a> {
    pub fn new() -> Self {
        Self { id: None, label: None, accessibility_label: None, checked: Model::local(false), disabled: constant(false), tab_stop: None, node_ref: None, style: StyleRefinement::default() }
    }

    pub fn label(mut self, label: impl IntoText<'a>) -> Self {
        self.label = Some(label.into_text());
        self
    }

    pub fn accessibility_label(mut self, label: impl Into<Text<'a>>) -> Self {
        self.accessibility_label = Some(label.into());
        self
    }

    /// Whether it is the one chosen: choosing it sets this to `true`.
    pub fn checked(mut self, checked: impl IntoModel<'a, bool>) -> Self {
        self.checked = checked.into_model();
        self
    }

    fn group_member(mut self, tab_stop: impl Fn() -> bool + 'a, node_ref: &'a NodeRef) -> Self {
        self.tab_stop = Some(tab_stop.into_prop());
        self.node_ref = Some(node_ref);
        self
    }
}

impl Default for Radio<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> Disableable<'a> for Radio<'a> {
    fn disabled(mut self, disabled: impl IntoProp<'a, bool>) -> Self {
        self.disabled = disabled.into_prop();
        self
    }
}

struct RadioState<'c> {
    checked: Bound<'c, bool>,
    disabled: Prop<'c, bool>,
}

impl<'a> IntoView<'a> for Radio<'a> {
    fn into_view(self) -> View<'a> {
        let Radio { id, label, accessibility_label, checked, disabled, tab_stop, node_ref, style } = self;
        scoped(move |cx| {
            let state = cx.alloc(RadioState { checked: checked.mount(cx), disabled });
            let look = |part| cx.look::<crate::looks::Choice>(&part);
            let row: &Look = cx.alloc(look(ChoicePart::Row));
            let circle = look(ChoicePart::Circle);
            let circle_on = circle.selected.clone();
            let dot: &Look = cx.alloc(look(ChoicePart::Dot));
            let inert = crate::reactive::untrack(|| state.disabled.get());
            column()
                .id_spec(id)
                .role(Role::Radio)
                .checked(move || state.checked.get())
                .when_some(tab_stop, |root, stop| root.tab_stop(stop))
                .when_some(node_ref, |root, node_ref| root.node_ref(node_ref))
                .when_some(accessibility_label, |root, name| root.aria_label(name))
                .when(!inert, |root| root.focusable().cursor_pointer())
                .look(row)
                .reactive(move |s| if state.disabled.get() { s.refine_style(&row.disabled) } else { s })
                .on_click(move |_| {
                    if !state.disabled.get() && !state.checked.get() {
                        state.checked.set(true);
                    }
                })
                .child(
                    column()
                        .look(&circle)
                        .reactive(move |s| if state.checked.get() { s.refine_style(&circle_on) } else { s })
                        .child(dynamic(move || state.checked.get().then(|| column().look(dot)))),
                )
                .when_some(label, |root, label| root.child(text(label).text_sm()))
                .refine_style(&style)
                .into_view()
        })
    }
}

/// Radios of which one is chosen, as GPUI-Kit's `RadioGroup`: one per
/// value of the app's type `V`, and the chosen one in a model. Up and Left
/// choose the previous one, Down and Right the next.
pub struct RadioGroup<'a, V> {
    id: Option<IdSpec>,
    vertical: bool,
    options: Vec<(V, TextSource<'a>)>,
    value: Model<'a, Option<V>>,
    disabled: Prop<'a, bool>,
    style: StyleRefinement,
}

impl<V> crate::style::Styled for RadioGroup<'_, V> {
    #[inline(always)]
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl<'a, V: Clone + PartialEq + 'a> RadioGroup<'a, V> {
    pub fn vertical() -> Self {
        Self { id: None, vertical: true, options: Vec::new(), value: Model::local(None), disabled: constant(false), style: StyleRefinement::default() }
    }

    pub fn horizontal() -> Self {
        Self { vertical: false, ..Self::vertical() }
    }

    /// A choice: `value`, labeled.
    pub fn option(mut self, value: V, label: impl IntoText<'a>) -> Self {
        self.options.push((value, label.into_text()));
        self
    }

    /// The chosen value (`None`: none yet): a signal it changes, a store
    /// field, `controlled(…)`, or read-only.
    pub fn value(mut self, value: impl IntoModel<'a, Option<V>>) -> Self {
        self.value = value.into_model();
        self
    }

    /// An id: say that something refers to this group. Its radios are its
    /// parts, `Part::Item(n)`.
    pub fn id(mut self, key: impl crate::name::IdKey) -> Self {
        self.id = Some(IdSpec::Key(crate::name::intern(&key)));
        self
    }
}

impl<'a, V> Disableable<'a> for RadioGroup<'a, V> {
    fn disabled(mut self, disabled: impl IntoProp<'a, bool>) -> Self {
        self.disabled = disabled.into_prop();
        self
    }
}

struct GroupState<'c, V> {
    values: Vec<V>,
    value: Bound<'c, Option<V>>,
    disabled: Prop<'c, bool>,
    refs: Vec<&'c NodeRef>,
}

impl<V: Clone + PartialEq> GroupState<'_, V> {
    /// The chosen value's index.
    fn index(&self) -> Option<usize> {
        let value = self.value.get()?;
        self.values.iter().position(|candidate| *candidate == value)
    }

    /// Choose `index` and move focus to it.
    fn move_to(&self, index: usize) {
        if let Some(el) = crate::reactive::untrack(|| self.refs[index].get()) {
            el.focus();
        }
        self.choose(index);
    }

    fn choose(&self, index: usize) {
        if !self.disabled.get() {
            self.value.set(Some(self.values[index].clone()));
        }
    }
}

impl<'a, V: Clone + PartialEq + 'a> IntoView<'a> for RadioGroup<'a, V> {
    fn into_view(self) -> View<'a> {
        let RadioGroup { id, vertical, options, value, disabled, style } = self;
        scoped(move |cx| {
            let refs = options.iter().map(|_| cx.node_ref()).collect();
            let (values, labels): (Vec<V>, Vec<TextSource<'a>>) = options.into_iter().unzip();
            let state = cx.alloc(GroupState { values, value: value.mount(cx), disabled, refs });
            let radios = labels.into_iter().enumerate().map(move |(index, label)| {
                Radio::new()
                    .part(Part::Item(index as u32))
                    .label(label)
                    .checked(crate::model::controlled(move || state.index() == Some(index), move |_| state.choose(index)))
                    .disabled(move || state.disabled.get())
                    // One Tab stop: the chosen radio, or the first if none is.
                    .group_member(move || state.index().unwrap_or(0) == index, state.refs[index])
            });
            row()
                .id_spec(id)
                .role(Role::RadioGroup)
                .gap_3()
                .when(vertical, |root| root.flex_col())
                .when(!vertical, |root| root.flex_row())
                .on_key_down(move |event| {
                    let step: isize = match event.kit_action() {
                        Some(crate::keymap::KitAction::Up | crate::keymap::KitAction::Left) => -1,
                        Some(crate::keymap::KitAction::Down | crate::keymap::KitAction::Right) => 1,
                        _ => return,
                    };
                    let count = state.values.len() as isize;
                    if count == 0 {
                        return;
                    }
                    let current = state.index().map_or(-1, |at| at as isize);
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
