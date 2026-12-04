//! Forms: fields, choices (checkbox, switch, radio), sliders, numbers, selects.

#[allow(unused_imports)]
use super::*;
#[allow(unused_imports)]
use crate::rx::{IntoView, Sub};

/// A form field: a visible label over its control, tied to it. The label
/// names the control for assistive technology, and a click on it focuses
/// the control, as an HTML `<label for>` does; a description below says
/// what the field wants.
///
/// ```ignore
/// Field::new("Display name", TextInput::new(name).on_submit(save))
/// ```
pub struct Field<'b> { label: String, input: crate::rx::text_input::TextInput<'b>, description: Option<String>, id: Option<crate::name::NameId> }

impl<'b> Field<'b> {
    pub fn new(label: &str, input: crate::rx::text_input::TextInput<'b>) -> Self { Field { label: String::from(label), input, description: None, id: None } }
    /// Help under the control, muted.
    pub fn description(mut self, text: &str) -> Self { self.description = Some(String::from(text)); self }
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.id = Some(crate::name::intern(&key)); self }
}

impl<'b> From<Field<'b>> for View<'b> {
    fn from(f: Field<'b>) -> View<'b> {
        let Field { label: text, input, description, id } = f;
        crate::rx::view(move |cx| {
            let slot = cx.node_ref();
            let input = if input.has_label() { input } else { input.label(&text) };
            let input = input.node_ref(slot);
            // The description is read on the control, after its name.
            let input = match &description { Some(d) => input.description(d), None => input };
            use crate::looks::LabelPart;
            // The label is the control's name: read once, through it.
            let caption = div().look(&kit::<crate::looks::Label>(&LabelPart::Root)).role(Role::Presentation)
                .on_click(move |cx| if let Some(el) = cx.ctx()[slot] { el.focus() })
                .child(label(&text));
            let mut col = crate::rx::column().gap_1p5().child(caption).child(input);
            if let Some(d) = description {
                col = col.child(div().text_sm().text_color(crate::theme::colors().muted_foreground).child(label(&d)));
            }
            col.id = id;
            col.into()
        })
    }
}

/// A checkbox bound to a writable cell (an input or a model field), after
/// the kit's `Checkbox`: it shows and toggles the cell.
pub struct Checkbox<'b> {
    value: super::Binding<'b, bool>,
    /// Neither on nor off while it holds (some of a group).
    indeterminate: Option<super::Prop<'b, bool>>,
    label: Option<Caption>,
    /// What assistive technology reads instead of the visible label.
    accessibility_label: Option<String>,
    disabled: Option<super::Prop<'b, bool>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Checkbox<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Checkbox<'b> {
    /// A checkbox over `checked`: a place, or a [`Binding`](super::Binding)
    /// (`Binding::split(get, set)` for a value computed from others, a
    /// "select all" over its group).
    pub fn new(checked: impl super::IntoBinding<'b, bool>) -> Self {
        Checkbox {
            value: checked.into_binding(), indeterminate: None, label: None, accessibility_label: None,
            disabled: None, id: None, style: StyleRefinement::default(),
        }
    }
    /// Neither on nor off while `mixed` holds (some of its group): a dash,
    /// and announced as mixed.
    pub fn indeterminate(mut self, mixed: impl Fn(&Ctx) -> bool + 'b) -> Self { self.indeterminate = Some(super::Prop::Rule(Box::new(mixed))); self }
    pub fn label(mut self, text: impl Into<Caption>) -> Self { self.label = Some(text.into()); self }
    /// Labelled by a message (found by its key).
    pub fn message(mut self, message: impl crate::name::Message) -> Self { self.label = Some(Caption::message(message)); self }
    /// What assistive technology reads, instead of the visible label.
    pub fn accessibility_label(mut self, text: &str) -> Self { self.accessibility_label = Some(String::from(text)); self }
    pub fn disabled(mut self, disabled: impl Fn(&Ctx) -> bool + 'b) -> Self { self.disabled = Some(super::Prop::Rule(Box::new(disabled))); self }
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.id = Some(crate::name::intern(&key)); self }
}

impl<'b> From<Checkbox<'b>> for View<'b> {
    fn from(c: Checkbox<'b>) -> View<'b> {
        let Checkbox { value, label: text, accessibility_label, indeterminate, disabled, id, style } = c;
        crate::rx::view(move |cx| {
            let value = cx.place(value);
            let checked = move |cx: &Ctx| cx[value].clone();
            let toggle = move |cx: &mut Ui<'b>, v: bool| cx[value] = v;
            
            use crate::looks::ChoicePart;
            // One cell each, read from every place that shows it.
            let (on, mixed, disabled) = (cx.derive(checked), cx.flag(indeterminate), cx.flag(disabled));
            let (row_look, box_look) = (kit::<crate::looks::Choice>(&ChoicePart::Row), kit::<crate::looks::Choice>(&ChoicePart::Box));
            let (row_disabled, box_checked) = (row_look.disabled.clone(), box_look.selected.clone());
            let mut root = div()
                .role(Role::Checkbox)
                .focusable()
                .cursor_pointer()
                .look(&row_look)
                .style_with(move |cx, s| { let mut s = s; if disabled.holds(cx) { s.refine(&row_disabled) } s })
                .state(State::Checked, move |cx| cx[on] && !mixed.holds(cx))
                .state(State::Indeterminate, move |cx| mixed.holds(cx))
                .state(State::Disabled, move |cx| disabled.holds(cx))
                .on_click(move |cx| if !disabled.holds(cx.cx()) { let next = !cx[on]; toggle(cx, next) })
                .child(div().look(&box_look)
                    .style_with(move |cx, s| { let mut s = s; if cx[on] || mixed.holds(cx) { s.refine(&box_checked) } s })
                    .child(crate::rx::show(move |cx| cx[on] && !mixed.holds(cx), |_| crate::rx::icon(crate::components::IconName::Check).size(crate::style::px(12.0)).into()))
                    .child(crate::rx::show(move |cx| mixed.holds(cx), |_| crate::rx::icon(crate::components::IconName::Minus).size(crate::style::px(12.0)).into())));
            if let Some(text) = &text { root = root.child(div().text_sm().child(text.view())); }
            if let Some(name) = &accessibility_label { root = root.aria_label(name); }
            root.style.refine(&style);
            root.id = id;
            root.into()
        })
    }
}

/// A switch bound to a writable cell, after the kit's `Switch`: a track
/// whose thumb slides between off and on.
pub struct Switch<'b> { inner: Checkbox<'b> }

impl Styled for Switch<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.inner.style }
}

impl<'b> Switch<'b> {
    /// A switch over `on`: a place, or a [`Binding`](super::Binding) (a setting
    /// kept outside cells: `Switch::new(Binding::split(|cx| dark(cx), |_, on| set_dark(on)))`).
    pub fn new(on: impl super::IntoBinding<'b, bool>) -> Self { Switch { inner: Checkbox::new(on) } }
    pub fn label(mut self, text: impl Into<Caption>) -> Self { self.inner = self.inner.label(text); self }
    /// Labelled by a message (found by its key).
    pub fn message(mut self, message: impl crate::name::Message) -> Self { self.inner = self.inner.message(message); self }
    /// What assistive technology reads, instead of the visible label.
    pub fn accessibility_label(mut self, text: &str) -> Self { self.inner = self.inner.accessibility_label(text); self }
    pub fn disabled(mut self, disabled: impl Fn(&Ctx) -> bool + 'b) -> Self { self.inner = self.inner.disabled(disabled); self }
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.inner = self.inner.id(key); self }
}

impl<'b> From<Switch<'b>> for View<'b> {
    fn from(s: Switch<'b>) -> View<'b> {
        let Checkbox { value, label: text, accessibility_label, disabled, id, style, indeterminate: _ } = s.inner;
        crate::rx::view(move |cx| {
            let value = cx.place(value);
            let checked = move |cx: &Ctx| cx[value].clone();
            let toggle = move |cx: &mut Ui<'b>, v: bool| cx[value] = v;
            
            use crate::looks::ChoicePart;
            let (on, disabled) = (cx.derive(checked), cx.flag(disabled));
            let (row_look, track, thumb) = (kit::<crate::looks::Choice>(&ChoicePart::Row), kit::<crate::looks::Choice>(&ChoicePart::Track), kit::<crate::looks::Choice>(&ChoicePart::Thumb));
            let (row_disabled, track_on, thumb_on) = (row_look.disabled.clone(), track.selected.clone(), thumb.selected.clone());
            let mut root = div()
                .role(Role::Switch)
                .focusable()
                .cursor_pointer()
                .look(&row_look)
                .style_with(move |cx, s| { let mut s = s; if disabled.holds(cx) { s.refine(&row_disabled) } s })
                .state(State::Checked, move |cx| cx[on])
                .state(State::Disabled, move |cx| disabled.holds(cx))
                // Disabled, it swallows the press (GPUI-Kit's switch blocks its
                // parent; its checkbox lets the press through).
                .on_click_event(move |cx, event| if disabled.holds(cx.cx()) { event.stop_propagation() } else { let next = !cx[on]; toggle(cx, next) })
                .child(div().look(&track)
                    .style_with(move |cx, s| { let mut s = s; if cx[on] { s.refine(&track_on) } s })
                    .child(div().look(&thumb).style_with(move |cx, s| { let mut s = s; if cx[on] { s.refine(&thumb_on) } s })));
            if let Some(text) = &text { root = root.child(div().text_sm().child(text.view())); }
            if let Some(name) = &accessibility_label { root = root.aria_label(name); }
            root.style.refine(&style);
            root.id = id;
            root.into()
        })
    }
}

/// Radios of which one is chosen, after the kit's `RadioGroup`: one per
/// value of the app's type `V`, the chosen one in a writable cell of
/// `Option<V>`. Up and Left choose the previous, Down and Right the next.
/// Focus moves with the choice, and the group is one Tab stop (the chosen
/// radio, or the first).
pub struct RadioGroup<'b, V: 'static> {
    options: Vec<(V, String)>,
    value: super::Binding<'b, Option<V>>,
    vertical: bool,
    disabled: Option<super::Prop<'b, bool>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<V: 'static> Styled for RadioGroup<'_, V> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, V: Clone + PartialEq + 'static> RadioGroup<'b, V> {
    pub fn new(value: impl super::IntoBinding<'b, Option<V>>) -> Self {
        RadioGroup {
            options: Vec::new(),
            value: value.into_binding(),
            vertical: true, disabled: None, id: None, style: StyleRefinement::default(),
        }
    }
    pub fn option(mut self, value: V, label: &str) -> Self { self.options.push((value, String::from(label))); self }
    pub fn horizontal(mut self) -> Self { self.vertical = false; self }
    pub fn vertical(mut self) -> Self { self.vertical = true; self }
    /// No choosing, and no focus, while `f` holds.
    pub fn disabled(mut self, f: impl Fn(&Ctx) -> bool + 'b) -> Self { self.disabled = Some(super::Prop::Rule(Box::new(f))); self }
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.id = Some(crate::name::intern(&key)); self }
}

impl<'b, V: Clone + PartialEq + 'static> From<RadioGroup<'b, V>> for View<'b> {
    fn from(g: RadioGroup<'b, V>) -> View<'b> {
        // Built in a scope: each radio's ref is a cell there.
        crate::rx::view(move |cx| radio_group(cx, g))
    }
}

fn radio_group<'b, V: Clone + PartialEq + 'static>(cx: &mut Ui<'b>, g: RadioGroup<'b, V>) -> View<'b> {
    use crate::looks::ChoicePart;
    use crate::style::SequenceStyle;
    let RadioGroup { options, value, vertical, disabled, id, style } = g;
    let value = cx.place(value);
    let get = move |cx: &Ctx| cx[value].clone();
    let set = move |cx: &mut Ui<'b>, v: V| cx[value] = Some(v);
    
    let disabled = cx.flag(disabled);
    let set: &'b dyn Fn(&mut Ui<'b>, V) = cx.alloc(move |cx: &mut Ui<'b>, v: V| if !disabled.holds(cx.cx()) { set(cx, v) });
    let (row_look, circle, dot) = (kit::<crate::looks::Choice>(&ChoicePart::Row), kit::<crate::looks::Choice>(&ChoicePart::Circle), kit::<crate::looks::Choice>(&ChoicePart::Dot));
    let values: &'b [V] = cx.alloc(options.iter().map(|(v, _)| v.clone()).collect::<Vec<V>>());
    let refs: Vec<_> = options.iter().map(|_| cx.node_ref()).collect();
    let refs: &'b [_] = cx.alloc(refs);
    // The chosen index, or none: what every radio reads.
    let chosen = cx.derive(move |cx| get(cx).and_then(|v| values.iter().position(|x| *x == v)));
    let mut group = div().role(Role::RadioGroup).gap_3()
        .on_key_down(move |cx, event| {
            let step: isize = match event.kit_action() {
                Some(crate::keymap::KitAction::Up | crate::keymap::KitAction::Left) => -1,
                Some(crate::keymap::KitAction::Down | crate::keymap::KitAction::Right) => 1,
                _ => return,
            };
            let count = values.len() as isize;
            if count == 0 { return; }
            let current = cx[chosen].map_or(-1, |i| i as isize);
            let next = (current + step).rem_euclid(count) as usize;
            set(cx, values[next].clone());
            // Focus moves with the choice, as a native radio group's does.
            if let Some(el) = cx[refs[next]] { el.focus(); }
            event.stop_propagation();
        });
    group = if vertical { group.flex_col() } else { group.flex_row() };
    for (index, (_, text)) in options.into_iter().enumerate() {
        let (circle_on, dot) = (circle.selected.clone(), dot.clone());
        let radio = div().part(crate::name::Part::Item(index as u32)).role(Role::Radio).focusable().cursor_pointer().look(&row_look)
            .node_ref(refs[index])
            // One Tab stop: the chosen radio, or the first if none is.
            .tab_stop(move |cx| !disabled.holds(cx) && cx[chosen].unwrap_or(0) == index)
            .state(State::Disabled, move |cx| disabled.holds(cx))
            .state(State::Checked, move |cx| cx[chosen] == Some(index))
            .on_click(move |cx| set(cx, values[index].clone()))
            .child(div().look(&circle)
                .style_with(move |cx, s| { let mut s = s; if cx[chosen] == Some(index) { s.refine(&circle_on) } s })
                .child(crate::rx::show(move |cx| cx[chosen] == Some(index), move |_| div().look(&dot).into())))
            .child(div().text_sm().child(label(&text)));
        group = group.child(radio);
    }
    group.style.refine(&style);
    group.id = id;
    group.into()
}

/// One radio, after the kit's `Radio`: checked while `checked` holds,
/// calling `on_click` when chosen. Several of one choice go in a
/// [`RadioGroup`], which also moves between them with the arrows.
pub struct Radio<'b> {
    checked: Rule<'b, bool>,
    on_click: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    label: Option<String>,
    accessibility_label: Option<String>,
    disabled: Option<super::Prop<'b, bool>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Radio<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Radio<'b> {
    pub fn new(checked: impl Fn(&Ctx) -> bool + 'b) -> Self { Radio { checked: Box::new(checked), on_click: None, label: None, accessibility_label: None, disabled: None, id: None, style: StyleRefinement::default() } }
    /// Takes no click or focus while `f` holds.
    pub fn disabled(mut self, f: impl Fn(&Ctx) -> bool + 'b) -> Self { self.disabled = Some(super::Prop::Rule(Box::new(f))); self }
    pub fn label(mut self, text: &str) -> Self { self.label = Some(String::from(text)); self }
    /// What assistive technology reads, instead of the visible label.
    pub fn accessibility_label(mut self, text: &str) -> Self { self.accessibility_label = Some(String::from(text)); self }
    pub fn on_click(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.on_click = Some(Box::new(f)); self }
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.id = Some(crate::name::intern(&key)); self }
}

impl<'b> From<Radio<'b>> for View<'b> {
    fn from(r: Radio<'b>) -> View<'b> {
        let Radio { checked, on_click, label: text, accessibility_label, disabled, id, style } = r;
        crate::rx::view(move |cx| {
            use crate::looks::ChoicePart;
            let (on, disabled) = (cx.derive(checked), cx.flag(disabled));
            let (row_look, circle, dot) = (kit::<crate::looks::Choice>(&ChoicePart::Row), kit::<crate::looks::Choice>(&ChoicePart::Circle), kit::<crate::looks::Choice>(&ChoicePart::Dot));
            let circle_on = circle.selected.clone();
            let mut root = div().role(Role::Radio).focusable().cursor_pointer().look(&row_look)
                .state(State::Checked, move |cx| cx[on])
                .state(State::Disabled, move |cx| disabled.holds(cx))
                .child(div().look(&circle)
                    .style_with(move |cx, s| { let mut s = s; if cx[on] { s.refine(&circle_on) } s })
                    .child(crate::rx::show(move |cx| cx[on], move |_| div().look(&dot).into())));
            // Choosing the chosen one, or a disabled one, does nothing.
            if let Some(f) = on_click { root = root.on_click(move |cx| if !disabled.holds(cx.cx()) && !cx[on] { f(cx) }); }
            if let Some(text) = &text { root = root.child(div().text_sm().child(label(text))); }
            if let Some(name) = &accessibility_label { root = root.aria_label(name); }
            root.style.refine(&style);
            root.id = id;
            root.into()
        })
    }
}

/// A value between `min` and `max`, in steps, bound to a cell, after the
/// kit's `Slider`: dragged, clicked, or moved with the arrows, Home and End.
pub struct Slider<'b> {
    value: super::Binding<'b, f32>,
    min: f32,
    max: f32,
    step: f32,
    disabled: Option<super::Prop<'b, bool>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Slider<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Slider<'b> {
    pub fn new(value: impl super::IntoBinding<'b, f32>) -> Self {
        Slider { value: value.into_binding(), min: 0.0, max: 100.0, step: 1.0, disabled: None, id: None, style: StyleRefinement::default() }
    }
    pub fn range(mut self, min: f32, max: f32) -> Self { self.min = min; self.max = max; self }
    pub fn min(mut self, min: f32) -> Self { self.min = min; self }
    pub fn max(mut self, max: f32) -> Self { self.max = max; self }
    pub fn step(mut self, step: f32) -> Self { self.step = step; self }
    /// Takes no pointer, keys or focus while `f` holds.
    pub fn disabled(mut self, f: impl Fn(&Ctx) -> bool + 'b) -> Self { self.disabled = Some(super::Prop::Rule(Box::new(f))); self }
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.id = Some(crate::name::intern(&key)); self }
}

impl<'b> From<Slider<'b>> for View<'b> {
    fn from(s: Slider<'b>) -> View<'b> {
        let Slider { value, min, max, step, disabled, id, style } = s;
        crate::rx::view(move |cx| {
            let value = cx.place(value);
            let get = move |cx: &Ctx| cx[value].clone();
            let set = move |cx: &mut Ui<'b>, v: f32| cx[value] = v;
            
            use crate::components::slider::{snap, value_at};
            use crate::looks::SliderPart;
            let (value, disabled) = (cx.derive(get), cx.flag(disabled));
            // The value as a share of the track, 0 to 1.
            let share = cx.derive(move |cx| { let span = max - min; if span == 0.0 { 0.0 } else { ((cx[value] - min) / span).clamp(0.0, 1.0) } });
            // Every way in goes through `put`, which snaps, and does nothing while disabled.
            let put: &'b dyn Fn(&mut Ui<'b>, f32) = cx.alloc(move |cx: &mut Ui<'b>, v: f32| if !disabled.holds(cx.cx()) { set(cx, snap(v, min, max, step)) });
            let look = |part| kit::<crate::looks::Slider>(&part);
            let at = move |event: &crate::events::PointerEvent| if event.bounds.width > 0.0 { event.local.0 / event.bounds.width } else { 0.0 };
            let mut root = div().role(Role::Slider).focusable().look(&look(SliderPart::Root))
                .state(State::Disabled, move |cx| disabled.holds(cx))
                .tab_stop(move |cx| !disabled.holds(cx))
                .style_with(move |cx, s| if disabled.holds(cx) { s.opacity(0.5) } else { s })
                .aria_value(move |cx| Some([cx[value], min, max]))
                .on_mouse_down(crate::events::MouseButton::Left, move |cx, e| put(cx, value_at(at(e), min, max, step)))
                .on_mouse_move(move |cx, e| if e.pressed { put(cx, value_at(at(e), min, max, step)) })
                .on_key_down(move |cx, event| {
                    let now = cx[value];
                    let by = if step > 0.0 { step } else { (max - min) / 100.0 };
                    let next = match event.kit_action() {
                        Some(crate::keymap::KitAction::Left | crate::keymap::KitAction::Down) => now - by,
                        Some(crate::keymap::KitAction::Right | crate::keymap::KitAction::Up) => now + by,
                        Some(crate::keymap::KitAction::First) => min,
                        Some(crate::keymap::KitAction::Last) => max,
                        _ => return,
                    };
                    put(cx, next);
                    event.stop_propagation();
                })
                .child(div().look(&look(SliderPart::Track)).child(div().look(&look(SliderPart::Fill)).style_with(move |cx, s| s.w(crate::style::relative(cx[share])))));
            // The thumb, centered on the value along the track's middle.
            let thumb = div().look(&look(SliderPart::Thumb)).translate_x(-8.0)
                .placed_with(move |cx, at| { use crate::style::Insets; at.left(crate::style::relative(cx[share])) });
            root = root.overlay(thumb, |at| at.top(crate::style::relative(0.5)).translate_center_y());
            root.style.refine(&style);
            root.id = id;
            root.into()
        })
    }
}

/// One of `items`, bound to a cell of `Option<T>`, after the kit's
/// `Select`: a trigger showing the choice (or a placeholder) that opens a
/// listbox below it. Up, Down, Home and End move over enabled options;
/// choosing closes it; Escape, Tab and a press outside dismiss it.
pub struct Select<'b, T: 'static> {
    value: super::Binding<'b, Option<T>>,
    items: Rule<'b, Vec<T>>,
    /// An item's text: its `Display`, or `label_with`'s.
    label: Box<dyn Fn(&Ctx, &T) -> String + 'b>,
    disabled_items: Option<Box<dyn Fn(&T) -> bool + 'b>>,
    placeholder: String,
    /// The name assistive technology reads; else the placeholder.
    accessibility_label: Option<String>,
    /// A field above the options that filters them.
    searchable: bool,
    /// Whether its list is open, and its search text: the app's when bound.
    open: Option<super::Binding<'b, bool>>,
    query: Option<super::Binding<'b, String>>,
    disabled: Option<super::Prop<'b, bool>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<T: 'static> Styled for Select<'_, T> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, T: Clone + PartialEq + core::fmt::Display + 'static> Select<'b, T> {
    /// A select over `value`, its items shown by their `Display`.
    /// A select over `value` (a place, or a [`Binding`](super::Binding):
    /// `Binding::split(get, set)` for a value that is not an `Option` cell,
    /// a field of a record), its items shown by their `Display`.
    pub fn new(value: impl super::IntoBinding<'b, Option<T>>) -> Self {
        Select::labeled(value, |_, item: &T| item.to_string())
    }
}

impl<'b, T: Clone + PartialEq + 'static> Select<'b, T> {
    /// A select over `value` whose items `label` names (ids shown as
    /// names: `|cx, id| cx.get(people, id).map(|p| p.name.clone()).unwrap_or_default()`).
    /// No `Display` and no newtype needed.
    pub fn labeled(value: impl super::IntoBinding<'b, Option<T>>, label: impl Fn(&Ctx, &T) -> String + 'b) -> Self {
        Select { value: value.into_binding(), items: Box::new(|_: &Ctx| Vec::new()), label: Box::new(label), disabled_items: None, placeholder: crate::strings::text(&crate::strings::KitMessage::Select), accessibility_label: None, searchable: false, open: None, query: None, disabled: None, id: None, style: StyleRefinement::default() }
    }
    /// Names items with `label` instead of their `Display`.
    pub fn label_with(mut self, label: impl Fn(&Ctx, &T) -> String + 'b) -> Self { self.label = Box::new(label); self }
    pub fn items(mut self, items: impl IntoIterator<Item = T>) -> Self { let items: Vec<T> = items.into_iter().collect(); self.items = Box::new(move |_: &Ctx| items.clone()); self }
    /// Items that follow cells; a chosen value no longer among them is
    /// cleared.
    pub fn items_with(mut self, f: impl Fn(&Ctx) -> Vec<T> + 'b) -> Self { self.items = Box::new(f); self }
    pub fn disabled_items(mut self, f: impl Fn(&T) -> bool + 'b) -> Self { self.disabled_items = Some(Box::new(f)); self }
    /// What assistive technology reads instead of the placeholder (which
    /// still shows).
    pub fn accessibility_label(mut self, text: &str) -> Self { self.accessibility_label = Some(String::from(text)); self }
    /// A field above the options filters them as you type; Enter in it
    /// takes the first match.
    pub fn searchable(mut self, on: bool) -> Self { self.searchable = on; self }
    /// Whether its list is open, kept where the app says: the app reads it,
    /// and writes it to open or close the list.
    pub fn open(mut self, open: impl super::IntoBinding<'b, bool>) -> Self { self.open = Some(open.into_binding()); self }
    /// The search text of a [`searchable`](Self::searchable) list, kept
    /// where the app says (else it starts empty each time the list opens):
    /// the app reads what is typed, or fills it in.
    pub fn query(mut self, query: impl super::IntoBinding<'b, String>) -> Self { self.query = Some(query.into_binding()); self }
    /// Does not open, or take focus, while `f` holds.
    pub fn disabled(mut self, f: impl Fn(&Ctx) -> bool + 'b) -> Self { self.disabled = Some(super::Prop::Rule(Box::new(f))); self }
    pub fn placeholder(mut self, text: &str) -> Self { self.placeholder = String::from(text); self }
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.id = Some(crate::name::intern(&key)); self }
}

impl<'b, T: Clone + PartialEq + 'static> From<Select<'b, T>> for View<'b> {
    fn from(s: Select<'b, T>) -> View<'b> { crate::rx::view(move |cx| select(cx, s)) }
}

fn select<'b, T: Clone + PartialEq + 'static>(cx: &mut Ui<'b>, s: Select<'b, T>) -> View<'b> {
    use crate::looks::{ListPart, SelectPart};
    let Select { value, items, label: name, disabled_items, placeholder, accessibility_label, searchable, open, query: bound_query, disabled, id, style } = s;
    let value = cx.place(value);
    let get = move |cx: &Ctx| cx[value].clone();
    let set = move |cx: &mut Ui<'b>, v: Option<T>| cx[value] = v;
    // What the view reads, once each: the choice, the items, whether it is
    // disabled; and what it calls, kept in the scope.
    let (chosen, items, disabled) = (cx.derive(get), cx.derive(items), cx.flag(disabled));
    let name: &'b dyn Fn(&Ctx, &T) -> String = cx.alloc(name);
    let set: &'b dyn Fn(&mut Ui<'b>, Option<T>) = cx.alloc(set);
    let usable: &'b dyn Fn(&T) -> bool = match disabled_items { Some(f) => cx.alloc(move |item: &T| !f(item)), None => &|_: &T| true };
    let open = cx.bound_or(open, false);
    // The app's search text, if it bound one; else each opening starts empty.
    let bound_query: Option<super::Bound<'b, String>> = bound_query.map(|q| cx.place(q));
    let dismissed_by = cx.input(None::<u64>);
    let anchor = cx.node_ref();
    let this = cx.this();
    // A choice no longer among the items is cleared.
    cx.effect(move |cx| cx[chosen].as_ref().is_some_and(|v| !cx[items].contains(v)), move |cx, gone| if gone { set(cx, None) });
    let look = |part| kit::<crate::looks::Select>(&part);
    let trigger_look = look(SelectPart::Trigger);
    let placeholder_look = look(SelectPart::Placeholder);
    let opener = move |cx: &mut Ui<'b>| {
        if disabled.holds(cx.cx()) { return; }
        let press = crate::events::current_press();
        if press.is_some() && cx[dismissed_by] == press { return; }
        let now = !cx[open];
        cx[open] = now;
    };
    let shown_placeholder = placeholder.clone();
    let mut trigger = crate::rx::row().items_center().node_ref(anchor).role(Role::Combobox).aria_label(accessibility_label.as_deref().unwrap_or(&placeholder))
        .aria_value_text(move |cx| cx[chosen].as_ref().map_or_else(String::new, |v| name(cx, v)))
        .state(State::Expanded, move |cx| cx[open])
        .state(State::Disabled, move |cx| disabled.holds(cx))
        .focusable().cursor_pointer().look(&trigger_look)
        .style_with(move |cx, s| if disabled.holds(cx) { s.opacity(0.5) } else { s })
        .on_click(opener)
        .on_key_down(move |cx, event| {
            if disabled.holds(cx.cx()) { return; }
            let opens = matches!(event.kit_action(), Some(crate::keymap::KitAction::Down | crate::keymap::KitAction::Up)) || matches!(event.key, crate::events::Key::Enter | crate::events::Key::Space) || event.key == crate::events::Key::Char(' ');
            if opens {
                if !cx[open] { cx[open] = true; }
                event.stop_propagation();
            }
        })
        .item(div().min_w_0().text_no_wrap().overflow_hidden().text_ellipsis()
            .style_with(move |cx, s| { let mut s = s; if cx[chosen].is_none() { s.refine(&placeholder_look.base) } s })
            .child(crate::rx::text(move |cx| cx[chosen].as_ref().map_or_else(|| shown_placeholder.clone(), |v| name(cx, v)))), |it| it.flex_1())
        .child(div().look(&look(SelectPart::Chevron)).child(crate::rx::icon(crate::components::IconName::ChevronsUpDown)));
    trigger.id = id;
    trigger.style.refine(&style);
    crate::rx::row().child(trigger).child(crate::rx::show(move |cx| cx[open], move |cx| {
        let option_look = cx.alloc(kit::<crate::looks::List>(&ListPart::Option));
        // The items as the list opened; the query narrows which show.
        let all = cx.ctx()[items].clone();
        let all: &[T] = cx.alloc(all);
        let query: super::Bound<'_, String> = match bound_query { Some(q) => q, None => cx.input(String::new()) };
        let refs: Vec<_> = all.iter().map(|_| cx.node_ref()).collect();
        let refs: &[_] = cx.alloc(refs);
        let matches = move |cx: &Ctx| -> Vec<usize> {
            let q = cx[query].to_lowercase();
            (0..all.len()).filter(|&i| q.is_empty() || name(cx, &all[i]).to_lowercase().contains(&q)).collect()
        };
        let choose = move |cx: &mut Ui<'_>, item: T| {
            cx[open] = false;
            crate::rx::enter(cx.ctx(), this, move |cx| set(cx, Some(item)));
        };
        // The next option shown and enabled from `from` in `step`'s
        // direction, wrapping.
        let next = move |cx: &Ctx, from: Option<usize>, step: isize| -> Option<usize> {
            let count = all.len() as isize;
            if count == 0 { return None; }
            let start = from.map_or(if step > 0 { -1 } else { count }, |at| at as isize);
            (1..=count).map(|i| (start + step * i).rem_euclid(count) as usize).find(|&i| usable(&all[i]) && cx[refs[i]].is_some())
        };
        let width = cx.ctx()[anchor].map_or(180.0, |el| el.bounds().width);
        let mut list = div().part(crate::name::Part::List).role(Role::Listbox).focus_scope().look(&kit::<crate::looks::Surface>(&crate::looks::SurfaceKind::Listbox)).p_1().gap_1()
            .min_w(crate::style::px(width))
            .anchored(anchor, crate::graph::Placement::BottomStart, 4.0)
            .on_dismiss(move |cx| { cx[dismissed_by] = crate::events::current_press(); cx[open] = false; })
            .on_key_down(move |cx, event| {
                let current = refs.iter().position(|r| cx[*r].is_some_and(|el| el.is_focused()));
                // Enter in the search field takes the first match.
                if searchable && current.is_none() && event.key == crate::events::Key::Enter {
                    if let Some(&first) = matches(cx.cx()).iter().find(|&&i| usable(&all[i])) { choose(cx, all[first].clone()); }
                    event.stop_propagation();
                    return;
                }
                let target = match event.kit_action() {
                    Some(crate::keymap::KitAction::Down) => next(cx.cx(), current, 1),
                    Some(crate::keymap::KitAction::Up) => next(cx.cx(), current, -1),
                    Some(crate::keymap::KitAction::First) if !searchable => next(cx.cx(), None, 1),
                    Some(crate::keymap::KitAction::Last) if !searchable => next(cx.cx(), None, -1),
                    Some(crate::keymap::KitAction::FocusNext | crate::keymap::KitAction::FocusPrevious) => { cx[open] = false; event.stop_propagation(); return; }
                    _ => return,
                };
                if let Some(t) = target { if let Some(el) = cx[refs[t]] { el.focus(); } }
                event.stop_propagation();
            });
        if searchable {
            list = list.child(crate::rx::text_input::TextInput::new(query).placeholder(&crate::strings::text(&crate::strings::KitMessage::Search)));
        }
        let options = crate::rx::keyed(move |cx| matches(cx).into_iter().map(|i| (i, i)), move |row| {
            let at = row.cx.ctx()[row.item];
            let item = &all[at];
            let chosen_now = row.cx.ctx()[chosen].as_ref() == Some(item);
            let mut option = crate::rx::row().items_center().role(Role::Option).node_ref(refs[at]).state(State::Selected, move |_| chosen_now);
            option.style.refine(&option_look.base);
            if usable(item) {
                option = option.focusable().tab_stop(|_| false).cursor_pointer().look(&option_look.interactions())
                    .on_click(move |cx| choose(cx, all[at].clone()));
            } else {
                option = option.state(State::Disabled, |_| true);
                option.style.refine(&option_look.disabled);
            }
            option.item(div().text_no_wrap().child(crate::rx::text(move |cx| name(cx, &all[at]))), |it| it.flex_1())
                .child(div().size_4().child(if chosen_now { crate::rx::icon(crate::components::IconName::Check).into() } else { View::empty() }))
                .into()
        });
        list = list.child(options);
        crate::rx::portal(list)
    })).into()
}

/// A value a number field edits: a number (`f32`, `f64`, an integer), or
/// an `Option` of one, which emptying the field makes `None`. A plain
/// number keeps its value while the field is empty; an integer takes the
/// typed number rounded.
pub trait Numeric: Copy + PartialEq + 'static {
    /// This value as the field shows it.
    fn to_f64(self) -> Option<f64>;
    /// What the field reads (`None`: emptied) as this type, or `None` to
    /// leave the value as it is.
    fn from_f64(v: Option<f64>) -> Option<Self>;
}

macro_rules! numeric {
    ($($t:ty: $from:expr),*) => {$(
        impl Numeric for $t {
            fn to_f64(self) -> Option<f64> { Some(self as f64) }
            fn from_f64(v: Option<f64>) -> Option<Self> { let f: fn(f64) -> $t = $from; v.map(f) }
        }
        impl Numeric for Option<$t> {
            fn to_f64(self) -> Option<f64> { self.map(|v| v as f64) }
            fn from_f64(v: Option<f64>) -> Option<Self> { let f: fn(f64) -> $t = $from; Some(v.map(f)) }
        }
    )*};
}

numeric!(f64: |v| v, f32: |v| v as f32, i32: |v| libm::round(v) as i32, i64: |v| libm::round(v) as i64, u32: |v| libm::round(v) as u32, u64: |v| libm::round(v) as u64, usize: |v| libm::round(v) as usize);

/// A number field for a cell of a number or an `Option` of one
/// ([`Numeric`]), written the region's way
/// (`intl::region`). While it has focus it shows the edit form: no
/// grouping, the region's decimal mark, a plain minus; what is typed stays
/// as typed, and a partial entry (`-`, `12,`) leaves the value as it was
/// until it reads as a number. Without focus it shows the display form:
/// grouped, with `fraction_digits` digits, as `intl::number` writes it
/// (`-1.234,50` in German, `-1,234.50` in English). Emptied, the value is
/// `None`.
pub struct NumberInput<'b> {
    /// Resolves the value when it mounts: the value as the field shows it,
    /// and the write of what it reads.
    resolve: Box<dyn FnOnce(&mut Ui<'b>) -> (Rule<'b, Option<f64>>, Box<dyn Fn(&mut Ctx, Option<f64>) + 'b>) + 'b>,
    digits: u8,
    label: Option<String>,
    id: Option<crate::name::NameId>,
}

impl<'b> NumberInput<'b> {
    pub fn new<T: Numeric>(value: impl super::IntoBinding<'b, T>) -> Self {
        let model = value.into_binding();
        let resolve = move |cx: &mut Ui<'b>| -> (Rule<'b, Option<f64>>, Box<dyn Fn(&mut Ctx, Option<f64>) + 'b>) {
            let value = cx.place(model);
            let set = move |cx: &mut Ctx, v: Option<f64>| if let Some(t) = T::from_f64(v) && cx[value] != t { cx[value] = t };
            (Box::new(move |cx: &Ctx| cx[value].to_f64()), Box::new(set))
        };
        NumberInput { resolve: Box::new(resolve), digits: 2, label: None, id: None }
    }
    /// Digits after the decimal mark in the display form.
    pub fn fraction_digits(mut self, digits: u8) -> Self { self.digits = digits; self }
    /// Its accessible name.
    pub fn label(mut self, text: &str) -> Self { self.label = Some(String::from(text)); self }
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.id = Some(crate::name::intern(&key)); self }
}

/// The region's decimal mark and grouping mark, read from how it writes a
/// sample.
fn number_marks() -> (char, Option<char>) {
    let decimal = crate::intl::Quantity::decimal(1.5, 1).map(crate::intl::number).and_then(|s| s.chars().find(|c| !c.is_ascii_digit())).unwrap_or('.');
    let group = crate::intl::number(1_234_567u32).chars().find(|c| !c.is_ascii_digit());
    (decimal, group)
}

/// `text` as a number written the region's way (grouping marks and spaces
/// ignored, either minus), or `None` while it does not read as one.
fn parse_number(text: &str, decimal: char, group: Option<char>) -> Option<f64> {
    let mut plain = String::new();
    for c in text.trim().chars() {
        match c {
            '-' | '\u{2212}' => plain.push('-'),
            c if c == decimal => plain.push('.'),
            c if Some(c) == group || c.is_whitespace() || c == '\u{a0}' || c == '\u{202f}' => {}
            c if c.is_ascii_digit() => plain.push(c),
            _ => return None,
        }
    }
    if plain.ends_with('.') || plain == "-" { return None; }
    plain.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// `value`'s edit form: the region's decimal mark, no grouping, `-`.
fn edit_form(value: f64, decimal: char) -> String {
    let mut s = alloc::format!("{value}");
    if s.contains('e') { s = alloc::format!("{value:.6}"); }
    s.replace('.', &decimal.to_string())
}

impl<'b> From<NumberInput<'b>> for View<'b> {
    fn from(n: NumberInput<'b>) -> View<'b> {
        let NumberInput { resolve, digits, label, id } = n;
        crate::rx::view(move |cx| {
            let (get, set) = resolve(cx);
            let (get, set) = (cx.alloc(get), cx.alloc(set));
            let display = move |v: Option<f64>| v.and_then(|v| crate::intl::Quantity::decimal(v, digits)).map(crate::intl::number).unwrap_or_default();
            let start = display(get(cx.cx()));
            let draft = cx.input(start);
            let editing = cx.input(false);
            // Not editing: the field shows the display form of the value,
            // in the region now.
            cx.effect(move |cx| (crate::rx::env::track(cx, crate::rx::env::Env::Region), get(cx), cx[editing]), move |cx, (_, v, on)| {
                let cx = cx.ctx();
                if !on { let shown = display(v); if cx[draft] != shown { cx[draft] = shown; } }
            });
            // Editing: what is typed sets the value when it reads as one.
            cx.effect(move |cx| (cx[draft].clone(), cx[editing]), move |cx, (text, on)| {
                if !on { return; }
                let cx = cx.ctx();
                let (decimal, group) = number_marks();
                if text.trim().is_empty() { set(cx, None); return; }
                if let Some(v) = parse_number(&text, decimal, group) && get(cx) != Some(v) { set(cx, Some(v)); }
            });
            // Editing when the region changes: the edit form is written
            // again in the new region's marks, so what follows is read the
            // new way and means the same number.
            let seen = cx.alloc(core::cell::Cell::new(number_marks()));
            cx.effect(move |cx| crate::rx::env::track(cx, crate::rx::env::Env::Region), move |cx, _| {
                let marks = number_marks();
                if seen.replace(marks) == marks { return; }
                let cx = cx.ctx();
                if cx[editing] { cx[draft] = get(cx).map(|v| edit_form(v, marks.0)).unwrap_or_default(); }
            });
            let mut input = crate::rx::text_input::TextInput::new(draft);
            if let Some(l) = &label { input = input.label(l); }
            let mut root = div().on_focus_within(move |cx, on| {
                let cx = cx.ctx();
                cx[editing] = on;
                // Focus switches the field to the edit form of the value.
                if on { let (decimal, _) = number_marks(); cx[draft] = get(cx).map(|v| edit_form(v, decimal)).unwrap_or_default(); }
            }).child(input);
            root.id = id;
            root.into()
        })
    }
}
