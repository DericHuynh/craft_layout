use super::{Binding, Changes, Control, Disable, IntoBinding, Labeled, Prop, Ui, View, div};
use crate::a11y::{Role, State};
use crate::events::{Key, MouseButton, PointerEvent};
use crate::rx::{At, Text};
use crate::style::{Fill, Hsla, Rgba, Sides, StyleRefinement, Styled, px, relative};
use crate::style::tailwind::*;

const INNER_RADIUS: f32 = 0.30;
const THUMB_RADIUS: f32 = 0.40;
const OUTER_RADIUS: f32 = 0.50;
const THUMB_SIZE: f32 = 20.0;

/// A circular hue slider. It keeps saturation, lightness and alpha while
/// the pointer or keyboard adjusts the hue. Arrows move by one degree,
/// Page Up and Page Down move by fifteen, and the hue wraps at zero.
pub struct ColorWheel<'b> {
    value: Binding<'b, Hsla>,
    name: Option<Text>,
    disabled: Option<Prop<'b, bool>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<'b> ColorWheel<'b> {
    /// A wheel bound to a color. In HSL, even a gray can retain its hue.
    pub fn new(value: impl IntoBinding<'b, Hsla>) -> Self {
        Self { value: value.into_binding(), name: None, disabled: None, id: None, style: StyleRefinement::default() }
    }
}

impl Styled for ColorWheel<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Changes<'b> for ColorWheel<'b> {
    type Value = Hsla;
    fn value_slot(&mut self) -> &mut Binding<'b, Hsla> { &mut self.value }
}

impl Labeled for ColorWheel<'_> {
    fn label_slot(&mut self) -> &mut Option<Text> { &mut self.name }
}

impl<'b> Disable<'b> for ColorWheel<'b> {
    fn disabled_slot(&mut self) -> &mut Option<Prop<'b, bool>> { &mut self.disabled }
}

impl Control for ColorWheel<'_> {
    fn id_slot(&mut self) -> &mut Option<crate::name::NameId> { &mut self.id }
}

fn wrap_hue(h: f32) -> f32 {
    if h.is_finite() { crate::math::rem_euclid(h, 360.0) } else { 0.0 }
}

fn thumb_point(h: f32) -> (f32, f32) {
    let angle = wrap_hue(h) * core::f32::consts::PI / 180.0;
    (THUMB_RADIUS * libm::cosf(angle), THUMB_RADIUS * libm::sinf(angle))
}

fn wheel_point(event: &PointerEvent) -> Option<(f32, f32)> {
    let size = event.bounds.width.min(event.bounds.height);
    if size <= 0.0 { return None; }
    Some(((event.local.0 - event.bounds.width / 2.0) / size, (event.local.1 - event.bounds.height / 2.0) / size))
}

fn point_hue(x: f32, y: f32) -> Option<f32> {
    if libm::hypotf(x, y) < f32::EPSILON { return None; }
    let degrees = libm::atan2f(y, x) * 180.0 / core::f32::consts::PI;
    Some(wrap_hue(libm::roundf(degrees)))
}

fn step_hue(hue: f32, step: f32) -> f32 {
    let magnitude = step.abs();
    if step > 0.0 && hue + step >= 360.0 { return 0.0; }
    wrap_hue(libm::roundf(wrap_hue(hue + step) / magnitude) * magnitude)
}

impl<'b> From<ColorWheel<'b>> for View<'b> {
    fn from(wheel: ColorWheel<'b>) -> View<'b> {
        let ColorWheel { value, name, disabled, id, style } = wheel;
        crate::rx::view(move |cx| {
            let value = cx.place(value);
            let disabled = cx.disabled_flag(disabled);
            let thumb = cx.node_ref();
            let offset = cx.input(None::<(f32, f32)>);
            let colors = crate::theme::colors();
            let name = name.unwrap_or_else(|| crate::strings::KitMessage::Hue.into());
            let put = move |cx: &mut Ui<'b>, hue| {
                let color = cx[value];
                if !disabled.holds(cx) && color.h != hue { cx[value] = Hsla { h: hue, ..color }; }
            };
            let gradient = Fill::Conic(90.0, [0.5, 0.5], (0..=12).map(|i| {
                let color = Rgba::from(Hsla { h: i as f32 * 30.0, s: 1.0, l: 0.5, a: 1.0 });
                (i as f32 / 12.0, color.into())
            }).collect());
            let mut slider = div().size(crate::style::Axes::BOTH, px(THUMB_SIZE)).rounded_full()
                .border_2().border_color(Sides::ALL, colors.background).role(Role::Slider)
                .focusable().node_ref(thumb).aria_label(name).aria_value_step(1.0)
                .aria_value(move |cx| Some([wrap_hue(cx[value].h), 0.0, 360.0]))
                .aria_value_text(move |cx| {
                    let h = wrap_hue(cx[value].h);
                    let hue = super::color_name::hue_name(Rgba::from(Hsla { h, s: 1.0, l: 0.5, a: 1.0 }));
                    let degrees = super::ColorChannel::Hue.display(h);
                    Text::data(alloc::format!("{degrees}, {hue}"))
                })
                .disabled(move |cx| disabled.holds(cx)).tab_stop(move |cx| !disabled.holds(cx))
                .when(State::FocusVisible, move |s| s.outline(2.0, colors.ring))
                .style_with(move |cx, s| s.bg(Rgba::from(cx[value])))
                .on(crate::rx::KeyDown, move |cx, event| {
                    if disabled.holds(cx) || event.modifiers.alt || event.modifiers.control || event.modifiers.platform { return; }
                    let by = if event.modifiers.shift { 15.0 } else { 1.0 };
                    let by = match event.key {
                        Key::Right | Key::Up => by,
                        Key::Left | Key::Down => -by,
                        Key::PageUp => 15.0,
                        Key::PageDown => -15.0,
                        _ => return,
                    };
                    put(cx, step_hue(wrap_hue(cx[value].h), by));
                    event.stop_propagation();
                })
                .place(At::overlay_with(move |cx, at| {
                    let (x, y) = thumb_point(cx[value].h);
                    at.left(relative(0.5 + x)).top(relative(0.5 + y))
                }))
                .place(At::overlay(|at| at.translate_center_x().translate_center_y()));
            slider.id = id;
            let mut root = div().size_32().rounded_full().bg(gradient).flex_col().items_center().justify_center()
                .allows_touch_pan()
                .style_with(move |cx, s| if disabled.holds(cx) { s.opacity(0.5) } else { s.cursor_pointer() })
                .on(crate::rx::MouseDown(MouseButton::Left), move |cx, event| {
                    cx[offset] = None;
                    if disabled.holds(cx) || event.modifiers.alt || event.modifiers.control || event.modifiers.platform { return; }
                    let Some((x, y)) = wheel_point(event) else { return; };
                    let (thumb_x, thumb_y) = thumb_point(cx[value].h);
                    let scale = event.bounds.width.min(event.bounds.height);
                    let thumb_hit = libm::hypotf(thumb_x - x, thumb_y - y) * scale <= THUMB_SIZE / 2.0;
                    if thumb_hit {
                        cx[offset] = Some((thumb_x - x, thumb_y - y));
                    } else if (INNER_RADIUS..=OUTER_RADIUS).contains(&libm::hypotf(x, y)) {
                        if let Some(hue) = point_hue(x, y) { put(cx, hue); }
                        cx[offset] = Some((0.0, 0.0));
                    } else { return; }
                    if event.touch { crate::events::keep_touch(); }
                    if let Some(slider) = cx[thumb] { crate::events::focus_with(Some(slider.0), false); }
                    event.stop_propagation();
                })
                .on(crate::rx::MouseMove, move |cx, event| {
                    if !event.pressed { cx[offset] = None; return; }
                    if let (Some((dx, dy)), Some((x, y))) = (cx[offset], wheel_point(event))
                        && let Some(hue) = point_hue(x + dx, y + dy) { put(cx, hue); }
                })
                .on(crate::rx::MouseUp(MouseButton::Left), move |cx, _| cx[offset] = None)
                .child(div().size_3_5().rounded_full().bg(colors.background).pointer_events_none())
                .child(slider);
            root.take_app_style(&style);
            root
        })
    }
}
