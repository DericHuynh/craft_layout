use super::{Binding, Control, Disable, IntoBinding, Labeled, NumberInput, Prop, Ui, View, div, kit};
use super::forms::SliderFieldFocus;
use crate::a11y::{Orientation, Role, State};
use crate::components::slider::{decimals, key_value, page_step, snap};
use crate::events::{Key, MouseButton, PointerEvent};
use crate::looks::SliderPart;
use crate::paint::Bounds;
use crate::rx::Text;
use crate::style::tailwind::*;
use crate::style::{StyleRefinement, Styled, relative};

/// A shared track with individually named, focusable slider thumbs. Each
/// thumb can move up to its neighbors, including sharing their position.
pub struct RangeSlider<'b, const N: usize> {
    values: Binding<'b, [f32; N]>,
    names: [Text; N],
    range: (f32, f32),
    step: f32,
    orientation: Orientation,
    show_value: bool,
    label: Option<Text>,
    label_thumbs_by_group: bool,
    visible_thumb_labels: bool,
    value_inputs: bool,
    id: Option<crate::name::NameId>,
    disabled: Option<Prop<'b, bool>>,
    style: StyleRefinement,
}

impl<'b, const N: usize> RangeSlider<'b, N> {
    /// A 0–100 track in steps of one, bound to `values` in increasing order.
    pub fn new<T: Into<Text>>(values: impl IntoBinding<'b, [f32; N]>, names: [T; N]) -> Self {
        assert!(N != 0, "a range slider needs at least one thumb");
        Self { values: values.into_binding(), names: names.map(Into::into), range: (0.0, 100.0), step: 1.0,
            orientation: Orientation::Horizontal, show_value: false, label: None, label_thumbs_by_group: false,
            visible_thumb_labels: false, value_inputs: false, id: None, disabled: None, style: StyleRefinement::default() }
    }

    /// The inclusive range of the track.
    pub fn range(mut self, min: f32, max: f32) -> Self {
        assert!(min.is_finite() && max.is_finite() && min <= max && (max - min).is_finite(), "invalid range slider bounds");
        self.range = (min, max);
        self
    }

    /// The positive distance between successive steps.
    pub fn step(mut self, step: f32) -> Self {
        assert!(step.is_finite() && step > 0.0, "a range slider step must be positive and finite");
        self.step = step;
        self
    }

    /// The track's orientation. A vertical track increases from bottom to top.
    pub fn orientation(mut self, orientation: Orientation) -> Self { self.orientation = orientation; self }

    /// The name of the group of sliders.
    pub fn label(mut self, label: impl Into<Text>) -> Self { self.label = Some(label.into()); self }

    /// Appends the group's name to each thumb's accessible name.
    pub fn label_thumbs_by_group(mut self) -> Self { self.label_thumbs_by_group = true; self }

    /// Shows a label for every thumb. Pressing a label focuses its thumb.
    pub fn visible_thumb_labels(mut self) -> Self { self.visible_thumb_labels = true; self }

    /// Offers an editable number field for each thumb, with the same label and bounds.
    pub fn value_inputs(mut self) -> Self { self.value_inputs = true; self }

    /// Shows and announces the values of all thumbs as they change.
    pub fn show_value(mut self) -> Self { self.show_value = true; self }
}

impl<'b, const N: usize> Disable<'b> for RangeSlider<'b, N> {
    fn disabled_slot(&mut self) -> &mut Option<Prop<'b, bool>> { &mut self.disabled }
}

impl<const N: usize> Control for RangeSlider<'_, N> {
    fn id_slot(&mut self) -> &mut Option<crate::name::NameId> { &mut self.id }
}

impl<const N: usize> Styled for RangeSlider<'_, N> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, const N: usize> From<RangeSlider<'b, N>> for View<'b> {
    fn from(slider: RangeSlider<'b, N>) -> View<'b> {
        let RangeSlider { values, names, range: (min, max), step, orientation, show_value, label, label_thumbs_by_group,
            visible_thumb_labels, value_inputs, id, disabled, style } = slider;
        crate::rx::view(move |cx| {
            let model = cx.place(values);
            let get = move |cx: &crate::rx::Ctx<'b>| {
                let mut values = cx[model].map(|value| snap(value, min, max, step));
                values.sort_unstable_by(f32::total_cmp);
                values
            };
            let values = cx.derive(get);
            let disabled = cx.disabled_flag(disabled);
            let vertical = orientation == Orientation::Vertical;
            let direction = super::rtl_reader();
            let rtl = move || !vertical && direction();
            let span = max - min;
            let share = move |value| if span == 0.0 { 0.0 } else { (value - min) / span };
            let track_value = move |(x, y): (f32, f32), b: Bounds| {
                let fraction = if vertical { 1.0 - (y - b.y) / b.height.max(1.0) }
                    else if rtl() { 1.0 - (x - b.x) / b.width.max(1.0) } else { (x - b.x) / b.width.max(1.0) };
                min + span * fraction
            };
            let limits = move |values: &[f32; N], index: usize| {
                let low = index.checked_sub(1).map_or(min, |previous| values[previous]);
                let high = values.get(index + 1).copied().unwrap_or(max);
                (low, high)
            };
            let put: &'b dyn Fn(&mut Ui<'b>, usize, f32) = cx.alloc(move |cx: &mut Ui<'b>, index: usize, value: f32| {
                if disabled.holds(cx) { return; }
                let mut next = get(cx);
                let (low, high) = limits(&next, index);
                next[index] = snap(value, min, max, step).clamp(low, high);
                if next != cx[model] { cx[model] = next; }
            });
            let track = cx.node_ref();
            let thumbs: [_; N] = core::array::from_fn(|_| cx.node_ref());
            let group_name = if (label_thumbs_by_group || value_inputs) && label.is_some() { Some(track) } else { None };
            let thumb_labels: Option<[_; N]> = visible_thumb_labels.then(|| core::array::from_fn(|_| cx.node_ref()));
            let mut captions = crate::rx::row().gap_3().flex_wrap();
            let field_refs: Option<[_; N]> = value_inputs.then(|| core::array::from_fn(|_| SliderFieldFocus::new(cx)));
            let mut fields = crate::rx::row().gap_2().role(Role::Group).state(State::Disabled, move |cx| disabled.holds(cx));
            if let Some(group) = group_name { fields = fields.aria_labelled_by_ref(group); }
            let drag = cx.input(None::<(usize, f32)>);
            let colors = crate::theme::colors();
            let look = |part| kit::<crate::looks::Slider>(&part);
            let mut root = div().role(Role::Group).look(&look(SliderPart::Root)).node_ref(track)
                .allows_touch_pan()
                .style_with(move |cx, s| if disabled.holds(cx) { s.opacity(0.5) } else { s })
                .on(crate::rx::MouseDown(MouseButton::Left), move |cx, event| {
                    if disabled.holds(cx) { return; }
                    if event.touch { crate::events::keep_touch(); }
                    let at = track_value(event.position, event.bounds);
                    let index = nearest(&cx[values], at);
                    cx[drag] = Some((index, 0.0));
                    put(cx, index, at);
                    if let Some(thumb) = cx[thumbs[index]] { crate::events::focus_with(Some(thumb.0), false); }
                })
                .on(crate::rx::MouseMove, move |cx, event| {
                    if !event.pressed { cx[drag] = None; }
                    else if let Some((index, offset)) = cx[drag] { put(cx, index, track_value(event.position, event.bounds) - offset); }
                })
                .on(crate::rx::MouseUp(MouseButton::Left), move |cx, _| cx[drag] = None);
            if let Some(label) = label { root = root.aria_label(label); }
            if vertical { root = root.w_5().h_32().flex_col().items_center(); }
            root.id = id;
            let bar = div().look(&look(SliderPart::Track)).pointer_events_none();
            root = root.child(if vertical { bar.w_1p5().h_full() } else { bar });
            let fill = div().look(&look(SliderPart::Fill)).pointer_events_none()
                .place(crate::rx::At::overlay_with(move |cx, at| {
                    let (low, high) = (share(cx[values][0]), share(cx[values][N - 1]));
                    if vertical { at.left(relative(0.5)).top(relative(1.0 - high)).translate_center_x() }
                    else { at.left(relative(if rtl() { 1.0 - high } else { low })).top(relative(0.5)).translate_center_y() }
                }))
                .style_with(move |cx, s| {
                    let width = relative(share(cx[values][N - 1]) - share(cx[values][0]));
                    if vertical { s.w(crate::style::px(6.0)).h(width) } else { s.w(width).h(crate::style::px(6.0)) }
                });
            root = root.child(fill);
            let page = page_step(span, step);
            let digits = decimals(step) as u8;
            let format = move |value| crate::intl::Quantity::decimal(value as f64, digits).map(crate::intl::number).unwrap_or_default();
            for (index, name) in names.into_iter().enumerate() {
                let mut thumb = div().role(Role::Slider).aria_label(name.clone()).focusable().node_ref(thumbs[index])
                    .look(&look(SliderPart::Thumb)).aria_orientation(orientation).aria_value_step(step)
                    .state(State::Disabled, move |cx| disabled.holds(cx))
                    .state(State::Dragging, move |cx| cx[drag].is_some_and(|(dragged, _)| index == dragged))
                    .when(State::FocusVisible, move |s| s.outline(2.0, colors.ring))
                    .aria_value(move |cx| { let (low, high) = limits(&cx[values], index); Some([cx[values][index], low, high]) })
                    .aria_value_text(move |cx| crate::strings::KitMessage::Formatted(format(cx[values][index])))
                    .on(crate::rx::MouseDown(MouseButton::Left), move |cx, event: &PointerEvent| {
                        if disabled.holds(cx) { return; }
                        if let Some(track) = cx[track] {
                            if event.touch { crate::events::keep_touch(); }
                            cx[drag] = Some((index, track_value(event.position, track.bounds()) - cx[values][index]));
                            event.stop_propagation();
                        }
                    })
                    .on(crate::rx::KeyDown, move |cx, event| {
                        let current = cx[values][index];
                        use crate::keymap::KitAction;
                        let action = match event.key {
                            Key::Left if rtl() => Some(KitAction::Right),
                            Key::Right if rtl() => Some(KitAction::Left),
                            Key::Left => Some(KitAction::Left),
                            Key::Right => Some(KitAction::Right),
                            Key::Up => Some(KitAction::Up),
                            Key::Down => Some(KitAction::Down),
                            Key::Home => Some(KitAction::First),
                            Key::End => Some(KitAction::Last),
                            _ => None,
                        };
                        let bounds = limits(&cx[values], index);
                        let Some(value) = key_value(event.key, action, current, bounds, step, page) else { return; };
                        put(cx, index, value);
                        event.stop_propagation();
                    })
                    .place(crate::rx::At::overlay_with(move |cx, at| {
                        let position = share(cx[values][index]);
                        if vertical { at.left(relative(0.5)).top(relative(1.0 - position)) }
                        else { at.left(relative(if rtl() { 1.0 - position } else { position })).top(relative(0.5)) }
                    }))
                    .place(crate::rx::At::overlay(|at| at.translate_center_x().translate_center_y()));
                if let Some(refs) = field_refs {
                    let mut field = NumberInput::linked(move |cx| get(cx)[index], move |cx, value| put(cx, index, value))
                        .label(name.clone()).fraction_digits(digits).slider_input(f64::from(step), false)
                        .disabled(move |cx| disabled.holds(cx)).flex_1()
                        .slider_fields(refs[index], index.checked_sub(1).map(|i| refs[i]), refs.get(index + 1).copied());
                    if let Some(group) = group_name { field = field.labelled_by_ref_with_own(group); }
                    fields = fields.child(field);
                }
                if let Some(caption) = thumb_labels.map(|labels| labels[index]) {
                    captions = captions.child(div().role(Role::Text).node_ref(caption)
                        .child(super::Label::new(name).for_control(thumbs[index])));
                    thumb = if let Some(group) = group_name { thumb.aria_labelled_by_refs(caption, group) }
                        else { thumb.aria_labelled_by_ref(caption) };
                } else if let Some(group) = group_name {
                    thumb = thumb.aria_labelled_by_ref_with_own(group);
                }
                root = root.child(thumb);
            }
            if visible_thumb_labels { root = crate::rx::column().gap_2().child(captions).child(root); }
            if value_inputs { root = crate::rx::column().gap_2().child(root).child(fields); }
            if show_value {
                let output = div().role(Role::Status).live().text_sm().font_medium().tabular_nums()
                    .child(crate::rx::text(move |cx| {
                        let rendered = cx[values].map(format);
                        crate::strings::KitMessage::Formatted(rendered.join(if N == 2 { "–" } else { ", " }))
                    }));
                root = crate::rx::column().gap_2().child(root).child(output);
            }
            root.take_app_style(&style);
            root
        })
    }
}

/// Pick the nearby thumb on the side toward the click. For equal thumbs,
/// a click below their value moves the first and a click above moves the last.
fn nearest(values: &[f32], at: f32) -> usize {
    let mut best = 0;
    for (index, &value) in values.iter().enumerate().skip(1) {
        let distance = (value - at).abs();
        let best_distance = (values[best] - at).abs();
        if distance < best_distance || (distance == best_distance && at > value) { best = index; }
    }
    best
}
