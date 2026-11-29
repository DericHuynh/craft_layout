//! A progress bar, after GPUI-Kit's `Progress`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use crate::a11y::Role;
use crate::style::{StyleRefinement, Styled, relative};
use crate::theme::colors;
use crate::view::{FluentBuilder, InteractiveElement, IntoProp, IntoView, ParentElement, Prop, View, constant, div, scoped};

/// How far along something is, 0 to 100.
pub struct Progress<'a> {
    value: Prop<'a, Option<f32>>,
    accessibility_label: Option<crate::view::Text<'a>>,
    style: StyleRefinement,
}

styled_component!(Progress<'_>);

impl<'a> Progress<'a> {
    pub fn new() -> Self {
        Self { value: constant(Some(0.0)), accessibility_label: None, style: StyleRefinement::default() }
    }

    /// The percentage done; outside 0–100 it is clamped.
    pub fn value(mut self, value: impl IntoProp<'a, f32>) -> Self {
        let value = value.into_prop();
        self.value = match value {
            Prop::Value(value) => Prop::Value(Some(value)),
            value => crate::view::IntoProp::into_prop(move || Some(value.get())),
        };
        self
    }

    /// Progress not known: a band runs along the track.
    pub fn indeterminate(mut self) -> Self {
        self.value = constant(None);
        self
    }

    /// What is progressing, for assistive technology.
    pub fn accessibility_label(mut self, label: impl Into<crate::view::Text<'a>>) -> Self {
        self.accessibility_label = Some(label.into());
        self
    }
}

impl Default for Progress<'_> {
    fn default() -> Self {
        Self::new()
    }
}

/// `value` as the bar's filled share.
pub(crate) fn share(value: f32) -> f32 {
    if value.is_nan() { 0.0 } else { value.clamp(0.0, 100.0) / 100.0 }
}

impl<'a> IntoView<'a> for Progress<'a> {
    fn into_view(self) -> View<'a> {
        let Progress { value, accessibility_label, style } = self;
        scoped(move |cx| {
            let value = cx.alloc(value);
            div()
                .role(Role::ProgressBar)
                .aria_value(move || value.get().map(|value| [share(value) * 100.0, 0.0, 100.0]))
                .when_some(accessibility_label, |bar, name| bar.aria_label(name))
                .w_full()
                .h_2()
                .rounded_full()
                .overflow_hidden()
                .bg(colors().progress_bar.opacity(0.2))
                .child(div().h_full().rounded_full().bg(colors().progress_bar).reactive(move |s| match value.get() {
                    Some(value) => s.w(relative(share(value))),
                    // Indeterminate: a third of the track.
                    None => s.w(relative(1.0 / 3.0)),
                }))
                .refine_style(&style)
                .into_view()
        })
    }
}
