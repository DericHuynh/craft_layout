use super::{Binding, Changes, ColorChannel, Control, Disable, IntoBinding, Labeled, Prop, Ui, View, div};
use crate::a11y::{Orientation, Role, State};
use crate::events::{Key, MouseButton, PointerEvent};
use crate::rx::{At, Ctx, Text};
use crate::style::{Fill, Hsla, Rgba, Sides, StyleRefinement, Styled, px, relative};
use crate::style::tailwind::*;

const THUMB_SIZE: f32 = 20.0;
const BANDS: usize = 32;

/// A color slider with two axes. Left and Right adjust the horizontal
/// channel, while Up, Down, Page Up and Page Down adjust the vertical one.
pub struct ColorArea<'b> {
    value: Binding<'b, Hsla>,
    x: ColorChannel,
    y: ColorChannel,
    label: Option<Text>,
    disabled: Option<Prop<'b, bool>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<'b> ColorArea<'b> {
    /// Bind two distinct color channels to one thumb.
    pub fn new(value: impl IntoBinding<'b, Hsla>, x: ColorChannel, y: ColorChannel) -> Self {
        assert!(x != y, "a color area requires distinct channels");
        Self {
            value: value.into_binding(), x, y, label: None, disabled: None,
            id: None, style: StyleRefinement::default(),
        }
    }
}

impl Styled for ColorArea<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Changes<'b> for ColorArea<'b> {
    type Value = Hsla;
    fn value_slot(&mut self) -> &mut Binding<'b, Self::Value> { &mut self.value }
}

impl Labeled for ColorArea<'_> {
    fn label_slot(&mut self) -> &mut Option<Text> { &mut self.label }
}

impl<'b> Disable<'b> for ColorArea<'b> {
    fn disabled_slot(&mut self) -> &mut Option<Prop<'b, bool>> { &mut self.disabled }
}

impl Control for ColorArea<'_> {
    fn id_slot(&mut self) -> &mut Option<crate::name::NameId> { &mut self.id }
}

fn pointer(event: &PointerEvent) -> Option<(f32, f32)> {
    if event.bounds.width <= 0.0 || event.bounds.height <= 0.0 { return None; }
    Some((event.local.0 / event.bounds.width, 1.0 - event.local.1 / event.bounds.height))
}

impl<'b> From<ColorArea<'b>> for View<'b> {
    fn from(area: ColorArea<'b>) -> View<'b> {
        let ColorArea { value, x, y, label, disabled, id, style } = area;
        crate::rx::view(move |cx| {
            let value = cx.place(value);
            let disabled = cx.disabled_flag(disabled);
            let thumb = cx.node_ref();
            let offset = cx.input(None::<(f32, f32)>);
            let colors = crate::theme::colors();
            let name = label.unwrap_or_else(|| crate::strings::KitMessage::PickColor.into());
            let point = move |cx: &Ctx<'b>| (x.get(cx[value]) / x.max(), y.get(cx[value]) / y.max());
            let put = move |cx: &mut Ui<'b>, next: Hsla| {
                if !disabled.holds(cx) && cx[value] != next { cx[value] = next; }
            };
            let put_point = move |cx: &mut Ui<'b>, x_pos: f32, y_pos: f32| {
                let horizontal = x.set(cx[value], libm::roundf(x_pos * x.max()));
                put(cx, y.set(horizontal, libm::roundf(y_pos * y.max())));
            };
            let slider = |channel: ColorChannel, orientation| div().role(Role::Slider).focusable()
                .disabled(move |cx| disabled.holds(cx)).aria_label(channel.name())
                .aria_orientation(orientation).aria_value_step(1.0)
                .aria_value(move |cx| Some([channel.get(cx[value]), 0.0, channel.max()]))
                .aria_value_text(move |cx| Text::data(channel.display(channel.get(cx[value]))));
            let mut horizontal = slider(x, Orientation::Horizontal).node_ref(thumb)
                .tab_stop(move |cx| !disabled.holds(cx))
                .size(crate::style::Axes::BOTH, px(THUMB_SIZE)).rounded_full()
                .border_2().border_color(Sides::ALL, colors.background)
                .when(State::FocusVisible, move |s| s.outline(2.0, colors.ring))
                .style_with(move |cx, s| s.bg(Rgba::from(cx[value])))
                .place(At::overlay_with(move |cx, at| {
                    let (x_pos, y_pos) = point(cx);
                    at.left(relative(x_pos)).top(relative(1.0 - y_pos))
                }))
                .place(At::overlay(|at| at.translate_center_x().translate_center_y()));
            horizontal.id = id;
            // The second range lets assistive technology adjust this axis
            // directly. The visible thumb handles both axes on the keyboard.
            let vertical = slider(y, Orientation::Vertical).tab_stop(|_| false)
                .size(crate::style::Axes::BOTH, px(THUMB_SIZE)).rounded_full().pointer_events_none()
                .when(State::FocusVisible, move |s| s.outline(2.0, colors.ring))
                .place(At::overlay_with(move |cx, at| {
                    let (x_pos, y_pos) = point(cx);
                    at.left(relative(x_pos)).top(relative(1.0 - y_pos))
                }))
                .place(At::overlay(|at| at.translate_center_x().translate_center_y()));
            let fixed = cx.derive(move |cx| y.set(x.set(cx[value], 0.0), 0.0));
            let mut plane = crate::rx::column().size_32().role(Role::Group).aria_label(name)
                .allows_touch_pan()
                .disabled(move |cx| disabled.holds(cx))
                .style_with(move |cx, s| if disabled.holds(cx) { s.opacity(0.5) } else { s.cursor_pointer() })
                .on(crate::rx::MouseDown(MouseButton::Left), move |cx, event| {
                    cx[offset] = None;
                    if disabled.holds(cx) || event.modifiers.alt || event.modifiers.control || event.modifiers.platform { return; }
                    let Some((x_pos, y_pos)) = pointer(event) else { return; };
                    let (thumb_x, thumb_y) = point(cx);
                    let hit = libm::hypotf((x_pos - thumb_x) * event.bounds.width, (y_pos - thumb_y) * event.bounds.height)
                        <= THUMB_SIZE / 2.0;
                    if hit { cx[offset] = Some((thumb_x - x_pos, thumb_y - y_pos)); }
                    else {
                        cx[offset] = Some((0.0, 0.0));
                        put_point(cx, x_pos, y_pos);
                    }
                    if event.touch { crate::events::keep_touch(); }
                    if let Some(slider) = cx[thumb] { crate::events::focus_with(Some(slider.0), false); }
                    event.stop_propagation();
                })
                .on(crate::rx::MouseMove, move |cx, event| {
                    if !event.pressed { cx[offset] = None; return; }
                    if let (Some((dx, dy)), Some((x_pos, y_pos))) = (cx[offset], pointer(event)) {
                        put_point(cx, x_pos + dx, y_pos + dy);
                    }
                })
                .on(crate::rx::MouseUp(MouseButton::Left), move |cx, _| cx[offset] = None)
                .on(crate::rx::KeyDown, move |cx, event| {
                    if disabled.holds(cx) || event.modifiers.alt || event.modifiers.control || event.modifiers.platform { return; }
                    let page = ColorChannel::page_step;
                    let (channel, by) = match event.key {
                        Key::Right => (x, 1.0),
                        Key::Left => (x, -1.0),
                        Key::Up => (y, 1.0),
                        Key::Down => (y, -1.0),
                        Key::PageUp => (y, page(y)),
                        Key::PageDown => (y, -page(y)),
                        _ => return,
                    };
                    let by = if event.modifiers.shift && by.abs() == 1.0 { page(channel) * by } else { by };
                    let next = channel.set(cx[value], channel.get(cx[value]) + by);
                    put(cx, next);
                    event.stop_propagation();
                });
            // Each narrow band samples the vertical channel and draws the
            // horizontal gradient with enough stops to include every hue.
            for band in 0..BANDS {
                let y_pos = (BANDS - 1 - band) as f32 / (BANDS - 1) as f32;
                plane = plane.child(div().w_full().flex_1().pointer_events_none().style_with(move |cx, s| {
                    let start = y.set(cx[fixed], y_pos * y.max());
                    s.bg(Fill::Linear(90.0, x.gradient(start)))
                }));
            }
            plane = plane.child(horizontal).child(vertical);
            plane.take_app_style(&style);
            plane
        })
    }
}
