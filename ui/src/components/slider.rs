//! A slider, after GPUI-Kit's `Slider`: a value between a minimum and a
//! maximum, set by pressing or dragging on the track, or with the arrow,
//! Home and End keys.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::{Disableable, styled_component};
use crate::a11y::Role;
use crate::events::{Key, MouseButton};
use crate::reactive::Signal;
use crate::style::{StyleRefinement, Styled, px, relative};
use crate::theme::colors;
use crate::view::{InteractiveElement, IntoProp, IntoView, ParentElement, Prop, Text, View, constant, div, scoped};

/// A slider editing `value`.
pub struct Slider<'a> {
    id: Text<'a>,
    value: &'a Signal<f32>,
    min: f32,
    max: f32,
    step: f32,
    disabled: Prop<'a, bool>,
    style: StyleRefinement,
}

styled_component!(Slider<'_>);

impl<'a> Slider<'a> {
    pub fn new(id: impl Into<Text<'a>>, value: &'a Signal<f32>) -> Self {
        Self { id: id.into(), value, min: 0.0, max: 100.0, step: 1.0, disabled: constant(false), style: StyleRefinement::default() }
    }

    pub fn min(mut self, min: f32) -> Self {
        self.min = min;
        self
    }

    pub fn max(mut self, max: f32) -> Self {
        self.max = max;
        self
    }

    /// Values are multiples of `step` from the minimum.
    pub fn step(mut self, step: f32) -> Self {
        self.step = step;
        self
    }
}

impl<'a> Disableable<'a> for Slider<'a> {
    fn disabled(mut self, disabled: impl IntoProp<'a, bool>) -> Self {
        self.disabled = disabled.into_prop();
        self
    }
}

/// `value` within `[min, max]`, on the step grid from `min`.
pub(crate) fn snap(value: f32, min: f32, max: f32, step: f32) -> f32 {
    let (low, high) = if min <= max { (min, max) } else { (max, min) };
    if value.is_nan() {
        return low;
    }
    let value = value.clamp(low, high);
    if step > 0.0 {
        let steps = crate::math::round((value - low) / step);
        (low + steps * step).clamp(low, high)
    } else {
        value
    }
}

/// The value at a fraction `t` (0 at the left end) of the track.
pub(crate) fn value_at(t: f32, min: f32, max: f32, step: f32) -> f32 {
    let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
    snap(min + (max - min) * t, min, max, step)
}

struct SliderState<'a> {
    value: &'a Signal<f32>,
    min: f32,
    max: f32,
    step: f32,
    disabled: Prop<'a, bool>,
}

impl SliderState<'_> {
    fn set(&self, value: f32) {
        if !self.disabled.get() {
            self.value.set(snap(value, self.min, self.max, self.step));
        }
    }

    fn share(&self) -> f32 {
        let span = self.max - self.min;
        if span == 0.0 { 0.0 } else { ((self.value.get() - self.min) / span).clamp(0.0, 1.0) }
    }
}

impl<'a> IntoView<'a> for Slider<'a> {
    fn into_view(self) -> View<'a> {
        let Slider { id, value, min, max, step, disabled, style } = self;
        scoped(move |cx| {
            let state = cx.alloc(SliderState { value, min, max, step, disabled });
            let inert = crate::reactive::untrack(|| state.disabled.get());
            let at = move |event: &crate::events::PointerEvent| {
                let t = if event.bounds.width > 0.0 { event.local.0 / event.bounds.width } else { 0.0 };
                state.set(value_at(t, state.min, state.max, state.step));
            };
            let mut root = div()
                .id(id)
                .role(Role::Slider)
                .aria_value(move || Some([state.value.get(), state.min, state.max]))
                .aria_disabled(move || state.disabled.get())
                .relative()
                .w_full()
                .h_5()
                .flex()
                .items_center()
                .reactive(move |s| if state.disabled.get() { s.opacity(0.5).cursor_not_allowed() } else { s.cursor_pointer() })
                .on_mouse_down(MouseButton::Left, move |event| at(event))
                .on_mouse_move(move |event| {
                    if event.pressed {
                        at(event)
                    }
                })
                .on_key_down(move |event| {
                    let value = state.value.get_untracked();
                    let step = if state.step > 0.0 { state.step } else { (state.max - state.min) / 100.0 };
                    let next = match event.key {
                        Key::Left | Key::Down => value - step,
                        Key::Right | Key::Up => value + step,
                        Key::Home => state.min,
                        Key::End => state.max,
                        _ => return,
                    };
                    state.set(next);
                    event.stop_propagation();
                })
                .child(div().w_full().h_1p5().rounded_full().bg(colors().muted).child(div().h_full().rounded_full().bg(colors().primary).reactive(move |s| s.w(relative(state.share())))))
                .child(
                    div()
                        .absolute()
                        .size_4()
                        .rounded_full()
                        .border_2()
                        .border_color(colors().primary)
                        .bg(colors().background)
                        .shadow_xs()
                        .reactive(move |s| s.left(relative(state.share())).ml(px(-8.0))),
                );
            if !inert {
                root = root.focusable();
            }
            root.refine_style(&style).into_view()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_snap_to_the_step_grid_within_range() {
        assert_eq!(snap(47.0, 0.0, 100.0, 5.0), 45.0);
        assert_eq!(snap(48.0, 0.0, 100.0, 5.0), 50.0);
        assert_eq!(snap(-3.0, 0.0, 100.0, 5.0), 0.0);
        assert_eq!(snap(130.0, 0.0, 100.0, 5.0), 100.0);
        assert_eq!(snap(f32::NAN, 10.0, 20.0, 1.0), 10.0);
        assert_eq!(value_at(0.5, 0.0, 10.0, 1.0), 5.0);
        assert_eq!(value_at(2.0, 0.0, 10.0, 1.0), 10.0);
        assert_eq!(value_at(f32::NAN, 0.0, 10.0, 1.0), 0.0);
    }
}
