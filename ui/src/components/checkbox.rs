//! Checkable controls, after GPUI-Kit's `Checkbox` and `Switch`: a box (or
//! track) and an optional label, toggled by a click, Enter or Space. The
//! value is a [`Model`](crate::model::Model): a signal, a store field,
//! `controlled(…)`, read-only, or the control's own. The look is the
//! [`Choice`](crate::looks::Choice) recipe's.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::identified_component;
use crate::name::IdSpec;
use super::common::{Disableable, styled_component};
use super::icon::{Icon, IconName};
use crate::a11y::Role;
use crate::looks::ChoicePart;
use crate::model::{Bound, IntoModel, Model};
use crate::recipe::Look;
use crate::style::{StyleRefinement, Styled, px};
use crate::view::{FluentBuilder, InteractiveElement, IntoProp, IntoText, IntoView, ParentElement, Prop, Text, TextSource, View, constant, dynamic, scoped, text};

/// What a checkable control holds once mounted, shared by its closures.
struct Checkable<'c> {
    checked: Bound<'c, bool>,
    /// Neither on nor off (some of a group); a click turns it on.
    indeterminate: Prop<'c, bool>,
    disabled: Prop<'c, bool>,
}

impl Checkable<'_> {
    fn toggle(&self) {
        if self.disabled.get() {
            return;
        }
        self.checked.set(self.indeterminate.get() || !self.checked.get());
    }

    /// Shown as on: checked, or indeterminate (drawn as a dash).
    fn marked(&self) -> bool {
        self.checked.get() || self.indeterminate.get()
    }
}

/// The parts every checkable control has.
struct Parts<'a> {
    id: Option<IdSpec>,
    label: Option<TextSource<'a>>,
    accessibility_label: Option<Text<'a>>,
    checked: Model<'a, bool>,
    indeterminate: Prop<'a, bool>,
    disabled: Prop<'a, bool>,
}

impl<'a> Parts<'a> {
    fn new() -> Self {
        Self { id: None, label: None, accessibility_label: None, checked: Model::local(false), indeterminate: constant(false), disabled: constant(false) }
    }

    /// The control: `indicator` drawn from the checked state, then the
    /// label. A disabled control takes no focus; `blocks_parent` also stops
    /// a click on it from reaching its ancestors.
    fn into_view(self, role: Role, blocks_parent: bool, style: StyleRefinement, indicator: impl for<'b> Fn(&'b Checkable<'b>, &'b dyn Fn(ChoicePart) -> Look) -> View<'b> + 'a) -> View<'a> {
        let Parts { id, label, accessibility_label, checked, indeterminate, disabled } = self;
        scoped(move |cx| {
            let state = cx.alloc(Checkable { checked: checked.mount(cx), indeterminate, disabled });
            let look: &dyn Fn(ChoicePart) -> Look = cx.alloc(move |part| cx.look::<crate::looks::Choice>(&part));
            let row: &Look = cx.alloc(look(ChoicePart::Row));
            let inert = crate::reactive::untrack(|| state.disabled.get());
            column()
                .id_spec(id)
                .role(role)
                .checked(move || state.checked.get() && !state.indeterminate.get())
                .aria_disabled(move || state.disabled.get())
                .when_some(accessibility_label, |root, name| root.aria_label(name))
                .when(!inert, |root| root.focusable().cursor_pointer())
                .look(row)
                .reactive(move |s| if state.disabled.get() { s.refine_style(&row.disabled) } else { s })
                .on_click(move |event| {
                    if state.disabled.get() {
                        if blocks_parent {
                            event.stop_propagation();
                        }
                        return;
                    }
                    state.toggle();
                })
                .child(indicator(state, look))
                .when_some(label, |root, label| root.child(text(label).text_sm()))
                .refine_style(&style)
                .into_view()
        })
    }
}

/// The builder methods of a checkable control.
macro_rules! checkable_builders {
    ($ty:ident) => {
        impl<'a> $ty<'a> {
            pub fn new() -> Self {
                Self { parts: Parts::new(), style: StyleRefinement::default() }
            }

            pub fn label(mut self, label: impl IntoText<'a>) -> Self {
                self.parts.label = Some(label.into_text());
                self
            }

            /// The name assistive technology reads when there is no label.
            pub fn accessibility_label(mut self, label: impl Into<Text<'a>>) -> Self {
                self.parts.accessibility_label = Some(label.into());
                self
            }

            /// Whether it is on: a signal it changes, a store field,
            /// `controlled(…)`, or a read-only value.
            pub fn checked(mut self, checked: impl IntoModel<'a, bool>) -> Self {
                self.parts.checked = checked.into_model();
                self
            }
        }

        impl<'a> Disableable<'a> for $ty<'a> {
            fn disabled(mut self, disabled: impl IntoProp<'a, bool>) -> Self {
                self.parts.disabled = disabled.into_prop();
                self
            }
        }

        impl Default for $ty<'_> {
            fn default() -> Self {
                Self::new()
            }
        }
    };
}

identified_component!(Checkbox<'_> => parts.id, Switch<'_> => parts.id);

/// A checkbox, as GPUI-Kit's `Checkbox`.
pub struct Checkbox<'a> {
    parts: Parts<'a>,
    style: StyleRefinement,
}

styled_component!(Checkbox<'_>);
checkable_builders!(Checkbox);

impl<'a> Checkbox<'a> {
    /// Some, not all, of what it stands for: drawn as a dash; a click turns
    /// it on.
    pub fn indeterminate(mut self, indeterminate: impl IntoProp<'a, bool>) -> Self {
        self.parts.indeterminate = indeterminate.into_prop();
        self
    }
}

impl<'a> IntoView<'a> for Checkbox<'a> {
    fn into_view(self) -> View<'a> {
        // A disabled checkbox lets the click reach its ancestors.
        self.parts.into_view(Role::Checkbox, false, self.style, |state, look| {
            let indicator: Look = look(ChoicePart::Box);
            let selected = indicator.selected.clone();
            column()
                .look(&indicator)
                .reactive(move |s| if state.marked() { s.refine_style(&selected) } else { s })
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
checkable_builders!(Switch);

impl<'a> IntoView<'a> for Switch<'a> {
    fn into_view(self) -> View<'a> {
        // A disabled switch keeps the click from its ancestors.
        self.parts.into_view(Role::Switch, true, self.style, |state, look| {
            // The track keeps its size however long the label.
            let (track, thumb) = (look(ChoicePart::Track), look(ChoicePart::Thumb));
            let (track_on, thumb_on) = (track.selected.clone(), thumb.selected.clone());
            column()
                .look(&track)
                .reactive(move |s| if state.checked.get() { s.refine_style(&track_on) } else { s })
                .child(column().look(&thumb).reactive(move |s| if state.checked.get() { s.refine_style(&thumb_on) } else { s }))
                .into_view()
        })
    }
}
