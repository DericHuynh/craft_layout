//! Forms: fields, choices (checkbox, switch, radio), sliders, numbers, selects.

#[allow(unused_imports)]
#[allow(unused_imports)]
use super::{Control, Disable};
use super::*;
#[allow(unused_imports)]
use crate::rx::{IntoView, Sub};

/// A form field: a visible label over its control (or beside it), tied
/// to it. A click on the label focuses the control, as an HTML
/// `<label for>` does; a description below says what the field wants, and
/// an error, while there is one, says what is wrong with its value.
///
/// A text field's label is its name; any other control
/// ([`Field::control`]) is named by its own label, and the field groups it
/// under the label's words.
///
/// ```ignore
/// Field::new("Display name", TextInput::new(name).on_submit(save))
///     .required()
///     .error(move |cx| cx[name].is_empty().then(|| Text::from("Say what to call you")))
/// ```
pub struct Field<'b> {
    label: crate::rx::Text,
    control: FieldControl<'b>,
    description: Option<crate::rx::Text>,
    error: Option<Rule<'b, Option<crate::rx::Text>>>,
    required: bool,
    beside: bool,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

/// What a field holds: a text field it names, or any control.
enum FieldControl<'b> {
    Text(crate::rx::text_input::TextInput<'b>),
    Any(View<'b>),
}

impl<'b> Styled for Field<'b> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Field<'b> {
    /// A field labelled `label` over `input`.
    pub fn new(label: impl Into<crate::rx::Text>, input: crate::rx::text_input::TextInput<'b>) -> Self { Self::holding(label, FieldControl::Text(input)) }
    /// A field labelled `label` over any control: a select, a slider, a
    /// group of radios. A click on the label focuses its first control.
    pub fn control(label: impl Into<crate::rx::Text>, control: impl IntoView<'b>) -> Self { Self::holding(label, FieldControl::Any(control.into_view())) }
    fn holding(label: impl Into<crate::rx::Text>, control: FieldControl<'b>) -> Self {
        Field { label: label.into(), control, description: None, error: None, required: false, beside: false, id: None, style: StyleRefinement::default() }
    }
    /// Its value is needed: an asterisk by the label, and the control is
    /// read as required.
    pub fn required(mut self) -> Self { self.required = true; self }
    /// What is wrong with its value while `error` says something: shown
    /// under the control in the danger color, announced, and the control
    /// read as invalid.
    pub fn error<T: Into<crate::rx::Text>>(mut self, error: impl Fn(&Ctx<'b>) -> Option<T> + 'b) -> Self { self.error = Some(Box::new(move |cx| error(cx).map(Into::into))); self }
    /// The label beside the control rather than over it, as a settings
    /// form lines them up.
    pub fn beside(mut self) -> Self { self.beside = true; self }
}

impl<'b> From<Field<'b>> for View<'b> {
    fn from(f: Field<'b>) -> View<'b> {
        let Field { label: text, control, description, error, required, beside, id, style } = f;
        super::restyle(crate::rx::view(move |cx| {
            let slot = cx.node_ref();
            let error = error.map(|rule| cx.derive(rule));
            let wrong = move |cx: &Ctx<'b>| error.is_some_and(|e| cx[e].is_some());
            let control: View<'b> = match control {
                FieldControl::Text(input) => {
                    let input = if input.has_label() { input } else { input.label(text.clone()) };
                    // The description is read on the control, after its name.
                    let input = match &description { Some(d) => input.description(d.clone()), None => input };
                    let input = if error.is_some() && !input.has_invalid() { input.invalid(wrong) } else { input };
                    let input = if required { input.required() } else { input };
                    input.node_ref(slot).into()
                }
                FieldControl::Any(view) => {
                    // Named by its own label; grouped under the field's.
                    let group = div().role(Role::Group).aria_label(text.clone()).node_ref(slot).child(view);
                    let group = if required { group.state(State::Required, |_| true) } else { group };
                    let group = group.state(State::Invalid, wrong);
                    group.into()
                }
            };
            // The label is read once, through the control: decoration here.
            let mut caption = Label::new(text.clone()).for_control(slot);
            if required { caption = caption.required(); }
            let caption = div().role(Role::Presentation).child(caption);
            let mut body = crate::rx::column().gap_1p5().child(control);
            if let Some(d) = description {
                body = body.child(div().text_sm().text_color(crate::theme::colors().muted_foreground).child(d.element()));
            }
            if let Some(error) = error {
                body = body.child(crate::rx::show(move |cx| cx[error].is_some()).then(move |_| div()
                    .role(Role::Text).live().text_sm().text_color(crate::theme::colors().danger)
                    .child(crate::rx::text(move |cx| cx[error].clone().unwrap_or_else(|| crate::rx::Text::data(String::new())))).into()));
            }
            let mut root = if beside {
                crate::rx::row().items_start().gap_3().child(caption.w(crate::style::px(128.0)).flex_none().pt_2()).child(body.flex_1().min_w(crate::style::px(0.0)))
            } else {
                crate::rx::column().gap_1p5().child(caption).child(body)
            };
            root.id = id;
            root
        }), style)
    }
}

/// Related fields under a legend, after the kit's `Fieldset`: a group
/// named by its legend, a description under it, and an error for the
/// group as a whole (a choice that needs at least one of its boxes).
pub struct Fieldset<'b> {
    legend: crate::rx::Text,
    description: Option<crate::rx::Text>,
    error: Option<Rule<'b, Option<crate::rx::Text>>>,
    children: Vec<View<'b>>,
    disabled: Option<super::Prop<'b, bool>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Fieldset<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Fieldset<'b> {
    /// A fieldset under `legend`, holding nothing yet.
    pub fn new(legend: impl Into<crate::rx::Text>) -> Self { Fieldset { legend: legend.into(), description: None, error: None, children: Vec::new(), disabled: None, id: None, style: StyleRefinement::default() } }
    /// What its fields are for, under the legend.
    pub fn description(mut self, text: impl Into<crate::rx::Text>) -> Self { self.description = Some(text.into()); self }
    /// What is wrong with its fields together while `error` says something:
    /// shown under them in the danger color, and announced.
    pub fn error<T: Into<crate::rx::Text>>(mut self, error: impl Fn(&Ctx<'b>) -> Option<T> + 'b) -> Self { self.error = Some(Box::new(move |cx| error(cx).map(Into::into))); self }
    /// A field (or anything) in it.
    pub fn child(mut self, view: impl IntoView<'b>) -> Self { self.children.push(view.into_view()); self }
}

impl<'b> From<Fieldset<'b>> for View<'b> {
    fn from(f: Fieldset<'b>) -> View<'b> {
        let Fieldset { legend, description, error, children, disabled, id, style } = f;
        let view = crate::rx::view(move |cx| {
            // What disables it disables everything in it: the scope below.
            let off = cx.disabled_flag(None);
            let error = error.map(|rule| cx.derive(rule));
            let c = crate::theme::colors();
            // The legend names the group: read once, through it.
            let mut head = div().gap_1().role(Role::Presentation)
                .child(div().text_sm().font_semibold().child(legend.element()));
            if let Some(d) = &description { head = head.child(div().text_sm().text_color(c.muted_foreground).child(d.element())); }
            let mut root = crate::rx::column().gap_4().role(Role::Group).aria_label(legend.clone())
                .state(State::Disabled, move |cx| off.holds(cx))
                .state(State::Invalid, move |cx| error.is_some_and(|e| cx[e].is_some()))
                .child(head);
            if let Some(d) = description { root = root.aria_description(d); }
            for child in children { root = root.child(child); }
            if let Some(error) = error {
                root = root.child(crate::rx::show(move |cx| cx[error].is_some()).then(move |_| div()
                    .role(Role::Text).live().text_sm().text_color(crate::theme::colors().danger)
                    .child(crate::rx::text(move |cx| cx[error].clone().unwrap_or_else(|| crate::rx::Text::data(String::new())))).into()));
            }
            root.take_app_style(&style);
            root.id = id;
            root
        });
        // Disabled, every control in it is (`env::Disabled` below).
        match disabled {
            None => view,
            Some(super::Prop::Const(on)) => crate::env::provide(crate::env::Disabled, on, move |_| view),
            Some(super::Prop::Rule(rule)) => crate::env::provide_rule(crate::env::Disabled, rule, move |_| view),
        }
    }
}

/// A checkbox bound to a writable cell (an input or a model field), after
/// the kit's `Checkbox`: it shows and toggles the cell.
pub struct Checkbox<'b> {
    value: super::Binding<'b, bool>,
    /// Neither on nor off while it holds (some of a group).
    indeterminate: Option<super::Prop<'b, bool>>,
    label: Option<crate::rx::Text>,
    /// A label that follows cells, in place of `label`.
    label_with: Option<Box<dyn Fn(&Ctx<'b>) -> crate::rx::Text + 'b>>,
    /// What assistive technology reads instead of the visible label.
    accessibility_label: Option<super::Prop<'b, crate::rx::Text>>,
    disabled: Option<super::Prop<'b, bool>>,
    size: Option<Size>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Checkbox<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Checkbox<'b> {
    /// A checkbox over `checked`: a place, or a [`Binding`](super::Binding)
    /// (`Binding::split(get, set)` for a value computed from others, a
    /// "select all" over its group).
    pub fn new(checked: impl super::IntoBinding<'b, bool>) -> Self {
        Checkbox {
            value: checked.into_binding(), indeterminate: None, label: None, label_with: None, accessibility_label: None,
            disabled: None, size: None, id: None, style: StyleRefinement::default(),
        }
    }
    /// Neither on nor off while `mixed` holds (some of its group): a dash,
    /// and announced as mixed.
    pub fn indeterminate(mut self, mixed: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.indeterminate = Some(super::Prop::Rule(Box::new(mixed))); self }
    /// A label that follows cells: a list row's box named after its item
    /// (`label_with(move |cx| Text::data(cx[item].title.clone()))`).
    pub fn label_with<W: Into<crate::rx::Text>>(mut self, label: impl Fn(&Ctx<'b>) -> W + 'b) -> Self { self.label_with = Some(Box::new(move |cx| label(cx).into())); self }
    /// What assistive technology reads, instead of the visible label.
    pub fn accessibility_label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.accessibility_label = Some(super::Prop::Const(text.into())); self }
    /// What assistive technology reads, following cells: a row's control
    /// named after its record (`move |cx| Msg::MarkDone { title: cx[t.title].clone() }`).
    pub fn accessibility_label_with<W: Into<crate::rx::Text>>(mut self, name: impl Fn(&Ctx<'b>) -> W + 'b) -> Self { self.accessibility_label = Some(super::Prop::Rule(Box::new(move |cx| name(cx).into()))); self }
}

impl<'b> From<Checkbox<'b>> for View<'b> {
    fn from(c: Checkbox<'b>) -> View<'b> {
        let Checkbox { value, label: text, label_with, accessibility_label, indeterminate, disabled, size, id, style } = c;
        crate::rx::view(move |cx| {
            let size = crate::env::control_size(cx, size);
            let value = cx.place(value);
            let checked = move |cx: &Ctx<'b>| cx[value].clone();
            let toggle = move |cx: &mut Ui<'b>, v: bool| cx[value] = v;
            
            use crate::looks::ChoicePart;
            // One cell each, read from every place that shows it.
            let (on, mixed, disabled) = (cx.derive(checked), cx.flag(indeterminate), cx.disabled_flag(disabled));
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
                .on(crate::rx::Click, move |cx, _| if !disabled.holds(cx) { let next = !cx[on]; toggle(cx, next) })
                .child(sized::maybe(div().look(&box_look), size, sized::indicator)
                    .style_with(move |cx, s| { let mut s = s; if cx[on] || mixed.holds(cx) { s.refine(&box_checked) } s })
                    .child(crate::rx::show(move |cx| cx[on] && !mixed.holds(cx)).then(|_| crate::rx::icon(crate::components::IconName::Check).size(crate::style::Axes::BOTH, crate::style::px(12.0)).into()))
                    .child(crate::rx::show(move |cx| mixed.holds(cx)).then(|_| crate::rx::icon(crate::components::IconName::Minus).size(crate::style::Axes::BOTH, crate::style::px(12.0)).into())));
            if let Some(f) = label_with { root = root.child(sized::maybe(div().text_sm(), size, sized::text).child(crate::rx::text(f))); }
            else if let Some(text) = &text { root = root.child(sized::maybe(div().text_sm(), size, sized::text).child(text.element())); }
            if let Some(name) = accessibility_label { root = root.aria_name(name); }
            let mut root = sized::maybe(root, size, sized::row);
            root.take_app_style(&style);
            root.id = id;
            root
        })
    }
}

/// A switch bound to a writable cell, after the kit's `Switch`: a track
/// whose thumb slides between off and on.
pub struct Switch<'b> { inner: Checkbox<'b> }

impl Styled for Switch<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.inner.style }
}

impl<'b> Switch<'b> {
    /// A switch over `on`: a place, or a [`Binding`](super::Binding) (a setting
    /// kept outside cells: `Switch::new(Binding::split(|cx| dark(cx), |_, on| env::set(env::Theme, if on { Theme::dark() } else { Theme::light() }.into())))`).
    pub fn new(on: impl super::IntoBinding<'b, bool>) -> Self { Switch { inner: Checkbox::new(on) } }
    /// What assistive technology reads, instead of the visible label.
    pub fn accessibility_label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.inner = self.inner.accessibility_label(text); self }
    /// What assistive technology reads, following cells.
    pub fn accessibility_label_with<W: Into<crate::rx::Text>>(mut self, name: impl Fn(&Ctx<'b>) -> W + 'b) -> Self { self.inner = self.inner.accessibility_label_with(name); self }
    /// A label that follows cells.
    pub fn label_with<W: Into<crate::rx::Text>>(mut self, label: impl Fn(&Ctx<'b>) -> W + 'b) -> Self { self.inner = self.inner.label_with(label); self }
}

impl<'b> From<Switch<'b>> for View<'b> {
    fn from(s: Switch<'b>) -> View<'b> {
        let Checkbox { value, label: text, label_with, accessibility_label, disabled, size, id, style, indeterminate: _ } = s.inner;
        crate::rx::view(move |cx| {
            let size = crate::env::control_size(cx, size);
            let value = cx.place(value);
            let checked = move |cx: &Ctx<'b>| cx[value].clone();
            let toggle = move |cx: &mut Ui<'b>, v: bool| cx[value] = v;
            
            use crate::looks::ChoicePart;
            let (on, disabled) = (cx.derive(checked), cx.disabled_flag(disabled));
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
                .on(crate::rx::Click, move |cx, event| if disabled.holds(cx) { event.stop_propagation() } else { let next = !cx[on]; toggle(cx, next) })
                .child(sized::maybe(div().look(&track), size, |t, size| { let i = size.indicator(); t.w(crate::style::px(i * 2.0 + 4.0)).h(crate::style::px(i + 4.0)) })
                    .style_with(move |cx, s| { let mut s = s; if cx[on] { s.refine(&track_on) } s })
                    .child(sized::maybe(div().look(&thumb), size, sized::indicator).style_with(move |cx, s| { let mut s = s; if cx[on] { s.refine(&thumb_on) } s })));
            if let Some(f) = label_with { root = root.child(sized::maybe(div().text_sm(), size, sized::text).child(crate::rx::text(f))); }
            else if let Some(text) = &text { root = root.child(sized::maybe(div().text_sm(), size, sized::text).child(text.element())); }
            if let Some(name) = accessibility_label { root = root.aria_name(name); }
            let mut root = sized::maybe(root, size, sized::row);
            root.take_app_style(&style);
            root.id = id;
            root
        })
    }
}

/// Radios of which one is chosen, after the kit's `RadioGroup`: one per
/// value of the app's type `V`, the chosen one in a writable cell of
/// `Option<V>`. Up and Left choose the previous, Down and Right the next.
/// Focus moves with the choice, and the group is one Tab stop (the chosen
/// radio, or the first).
pub struct RadioGroup<'b, V: 'static> {
    options: Vec<(V, crate::rx::Text)>,
    value: super::Binding<'b, Option<V>>,
    vertical: bool,
    /// Options shown but not choosable.
    disabled_options: Option<Box<dyn Fn(&V) -> bool + 'b>>,
    disabled: Option<super::Prop<'b, bool>>,
    size: Option<Size>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<V: 'static> Styled for RadioGroup<'_, V> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, V: Clone + PartialEq + 'static> RadioGroup<'b, V> {
    /// A group choosing into `value`, stacked vertically, with no options yet.
    pub fn new(value: impl super::IntoBinding<'b, Option<V>>) -> Self {
        RadioGroup {
            options: Vec::new(),
            value: value.into_binding(),
            vertical: true, disabled_options: None, disabled: None, size: None, id: None, style: StyleRefinement::default(),
        }
    }
    /// A radio choosing `value`, labelled `label`.
    pub fn option(mut self, value: V, label: impl Into<crate::rx::Text>) -> Self { self.options.push((value, label.into())); self }
    /// Options side by side.
    pub fn horizontal(mut self) -> Self { self.vertical = false; self }
    /// Options stacked (the default).
    pub fn vertical(mut self) -> Self { self.vertical = true; self }
    /// Options shown, dimmed, but not choosable while `f` holds for their
    /// value: a press does nothing, and the arrows pass over them.
    pub fn disabled_options(mut self, f: impl Fn(&V) -> bool + 'b) -> Self { self.disabled_options = Some(Box::new(f)); self }
}

impl<'b, V: Clone + PartialEq + 'static> From<RadioGroup<'b, V>> for View<'b> {
    fn from(g: RadioGroup<'b, V>) -> View<'b> {
        // Built in a scope: each radio's ref is a cell there.
        crate::rx::view(move |cx| radio_group(cx, g))
    }
}

fn radio_group<'b, V: Clone + PartialEq + 'static>(cx: &mut Ui<'b>, g: RadioGroup<'b, V>) -> View<'b> {
    use crate::looks::ChoicePart;
    let RadioGroup { options, value, vertical, disabled_options, disabled, size, id, style } = g;
    let size = crate::env::control_size(cx, size);
    let value = cx.place(value);
    let get = move |cx: &Ctx<'b>| cx[value].clone();
    let set = move |cx: &mut Ui<'b>, v: V| cx[value] = Some(v);
    
    let disabled = cx.disabled_flag(disabled);
    let set: &'b dyn Fn(&mut Ui<'b>, V) = cx.alloc(move |cx: &mut Ui<'b>, v: V| if !disabled.holds(cx) { set(cx, v) });
    let (row_look, circle, dot) = (kit::<crate::looks::Choice>(&ChoicePart::Row), kit::<crate::looks::Choice>(&ChoicePart::Circle), kit::<crate::looks::Choice>(&ChoicePart::Dot));
    let values: &'b [V] = cx.alloc(options.iter().map(|(v, _)| v.clone()).collect::<Vec<V>>());
    let refs: Vec<_> = options.iter().map(|_| cx.node_ref()).collect();
    let refs: &'b [_] = cx.alloc(refs);
    // Which options can't be chosen.
    let blocked: &'b [bool] = cx.alloc(values.iter().map(|v| disabled_options.as_ref().is_some_and(|f| f(v))).collect::<Vec<bool>>());
    let first_open = blocked.iter().position(|b| !b).unwrap_or(0);
    // The chosen index, or none: what every radio reads.
    let chosen = cx.derive(move |cx| get(cx).and_then(|v| values.iter().position(|x| *x == v)));
    let mut group = div().role(Role::RadioGroup).gap_3()
        .on(crate::rx::KeyDown, move |cx, event| {
            let step: isize = match event.kit_action() {
                Some(crate::keymap::KitAction::Up | crate::keymap::KitAction::Left) => -1,
                Some(crate::keymap::KitAction::Down | crate::keymap::KitAction::Right) => 1,
                _ => return,
            };
            let count = values.len() as isize;
            if count == 0 { return; }
            // The next option that can be chosen, past those that can't.
            let current = cx[chosen].map_or(if step > 0 { -1 } else { count }, |i| i as isize);
            let Some(next) = (1..=count).map(|k| (current + step * k).rem_euclid(count) as usize).find(|&i| !blocked[i]) else { return };
            set(cx, values[next].clone());
            // Focus moves with the choice, as a native radio group's does.
            if let Some(el) = cx[refs[next]] { el.focus(); }
            event.stop_propagation();
        });
    group = if vertical { group.flex_col() } else { group.flex_row() };
    for (index, (_, text)) in options.into_iter().enumerate() {
        let (circle_on, dot, off_look) = (circle.selected.clone(), dot.clone(), row_look.disabled.clone());
        let off = blocked[index];
        let radio = div().part(crate::name::Part::Item(index as u32)).role(Role::Radio).focusable().cursor_pointer().look(&row_look)
            .node_ref(refs[index])
            // One Tab stop: the chosen radio, or the first that can be chosen.
            .tab_stop(move |cx| !off && !disabled.holds(cx) && cx[chosen].unwrap_or(first_open) == index)
            .state(State::Disabled, move |cx| off || disabled.holds(cx))
            .state(State::Checked, move |cx| cx[chosen] == Some(index))
            .on(crate::rx::Click, move |cx, _| if !off { set(cx, values[index].clone()) })
            .child(sized::maybe(div().look(&circle), size, sized::indicator)
                .style_with(move |cx, s| { let mut s = s; if cx[chosen] == Some(index) { s.refine(&circle_on) } s })
                .child(crate::rx::show(move |cx| cx[chosen] == Some(index)).then(move |_| div().look(&dot).into())))
            .child(sized::maybe(div().text_sm(), size, sized::text).child(text.element()));
        let mut radio = sized::maybe(radio, size, sized::row);
        if off { radio = radio.style_with(move |_, s| { let mut s = s; s.refine(&off_look); s }); }
        group = group.child(radio);
    }
    group.take_app_style(&style);
    group.id = id;
    group.into()
}

/// One radio, after the kit's `Radio`: checked while `checked` holds,
/// calling `on_click` when chosen. Several of one choice go in a
/// [`RadioGroup`], which also moves between them with the arrows.
pub struct Radio<'b> {
    checked: Rule<'b, bool>,
    on_click: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    label: Option<crate::rx::Text>,
    accessibility_label: Option<super::Prop<'b, crate::rx::Text>>,
    disabled: Option<super::Prop<'b, bool>>,
    size: Option<Size>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Radio<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Radio<'b> {
    /// A radio that shows checked while `checked` holds.
    pub fn new(checked: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { Radio { checked: Box::new(checked), on_click: None, label: None, accessibility_label: None, disabled: None, size: None, id: None, style: StyleRefinement::default() } }
    /// What assistive technology reads, instead of the visible label.
    pub fn accessibility_label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.accessibility_label = Some(super::Prop::Const(text.into())); self }
    /// What assistive technology reads, following cells: a row's control
    /// named after its record (`move |cx| Msg::MarkDone { title: cx[t.title].clone() }`).
    pub fn accessibility_label_with<W: Into<crate::rx::Text>>(mut self, name: impl Fn(&Ctx<'b>) -> W + 'b) -> Self { self.accessibility_label = Some(super::Prop::Rule(Box::new(move |cx| name(cx).into()))); self }
    /// Runs `f` when chosen (a click on a radio already checked does nothing).
    pub fn on_click(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.on_click = Some(Box::new(f)); self }
}

impl<'b> From<Radio<'b>> for View<'b> {
    fn from(r: Radio<'b>) -> View<'b> {
        let Radio { checked, on_click, label: text, accessibility_label, disabled, size, id, style } = r;
        crate::rx::view(move |cx| {
            let size = crate::env::control_size(cx, size);
            use crate::looks::ChoicePart;
            let (on, disabled) = (cx.derive(checked), cx.disabled_flag(disabled));
            let (row_look, circle, dot) = (kit::<crate::looks::Choice>(&ChoicePart::Row), kit::<crate::looks::Choice>(&ChoicePart::Circle), kit::<crate::looks::Choice>(&ChoicePart::Dot));
            let circle_on = circle.selected.clone();
            let mut root = div().role(Role::Radio).focusable().cursor_pointer().look(&row_look)
                .state(State::Checked, move |cx| cx[on])
                .state(State::Disabled, move |cx| disabled.holds(cx))
                .child(sized::maybe(div().look(&circle), size, sized::indicator)
                    .style_with(move |cx, s| { let mut s = s; if cx[on] { s.refine(&circle_on) } s })
                    .child(crate::rx::show(move |cx| cx[on]).then(move |_| div().look(&dot).into())));
            // Choosing the chosen one, or a disabled one, does nothing.
            if let Some(f) = on_click { root = root.on(crate::rx::Click, move |cx, _| if !disabled.holds(cx) && !cx[on] { f(cx) }); }
            if let Some(text) = &text { root = root.child(sized::maybe(div().text_sm(), size, sized::text).child(text.element())); }
            if let Some(name) = accessibility_label { root = root.aria_name(name); }
            let mut root = sized::maybe(root, size, sized::row);
            root.take_app_style(&style);
            root.id = id;
            root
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
    /// Its value shown beside it.
    show_value: bool,
    disabled: Option<super::Prop<'b, bool>>,
    /// What assistive technology calls it.
    name: Option<crate::rx::Text>,
    size: Option<Size>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Slider<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Slider<'b> {
    /// A slider over `value`, from 0 to 100 in steps of 1.
    pub fn new(value: impl super::IntoBinding<'b, f32>) -> Self {
        Slider { value: value.into_binding(), min: 0.0, max: 100.0, step: 1.0, show_value: false, disabled: None, name: None, size: None, id: None, style: StyleRefinement::default() }
    }
    /// From `min` to `max`.
    pub fn range(mut self, min: f32, max: f32) -> Self { self.min = min; self.max = max; self }
    /// Its lowest value (0 by default).
    pub fn min(mut self, min: f32) -> Self { self.min = min; self }
    /// Its highest value (100 by default).
    pub fn max(mut self, max: f32) -> Self { self.max = max; self }
    /// How far one step moves it (1 by default).
    pub fn step(mut self, step: f32) -> Self { self.step = step; self }
    /// Its value shown beside it, with as many decimals as its step has.
    pub fn show_value(mut self) -> Self { self.show_value = true; self }
    /// What assistive technology calls it: a slider shows no words of its
    /// own, so one without a name is read as just "slider".
    pub fn accessibility_label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.name = Some(text.into()); self }
}

impl<'b> From<Slider<'b>> for View<'b> {
    fn from(s: Slider<'b>) -> View<'b> {
        let Slider { value, min, max, step, show_value, disabled, name, size, id, style } = s;
        crate::rx::view(move |cx| {
            let size = crate::env::control_size(cx, size);
            let value = cx.place(value);
            let get = move |cx: &Ctx<'b>| cx[value].clone();
            let set = move |cx: &mut Ui<'b>, v: f32| cx[value] = v;
            
            use crate::components::slider::{snap, value_at};
            use crate::looks::SliderPart;
            let (value, disabled) = (cx.derive(get), cx.disabled_flag(disabled));
            // The value as a share of the track, 0 to 1.
            let share = cx.derive(move |cx| { let span = max - min; if span == 0.0 { 0.0 } else { ((cx[value] - min) / span).clamp(0.0, 1.0) } });
            // Every way in goes through `put`, which snaps, and does nothing while disabled.
            let put: &'b dyn Fn(&mut Ui<'b>, f32) = cx.alloc(move |cx: &mut Ui<'b>, v: f32| if !disabled.holds(cx) { set(cx, snap(v, min, max, step)) });
            let look = |part| kit::<crate::looks::Slider>(&part);
            let at = move |event: &crate::events::PointerEvent| if event.bounds.width > 0.0 { event.local.0 / event.bounds.width } else { 0.0 };
            // Whether the thumb is held: from a press to its release (or a
            // move with no button held, the release having gone elsewhere).
            // The thumb shows it, so a press that leaves the value alone
            // still changes what is on screen.
            let dragging = cx.input(false);
            let root = div().role(Role::Slider).focusable().look(&look(SliderPart::Root))
                .state(State::Disabled, move |cx| disabled.holds(cx))
                .tab_stop(move |cx| !disabled.holds(cx))
                .style_with(move |cx, s| if disabled.holds(cx) { s.opacity(0.5) } else { s })
                .aria_value(move |cx| Some([cx[value], min, max]))
                .on(crate::rx::MouseDown(crate::events::MouseButton::Left), move |cx, e| {
                    if !disabled.holds(cx) { cx[dragging] = true; }
                    put(cx, value_at(at(e), min, max, step));
                })
                .on(crate::rx::MouseUp(crate::events::MouseButton::Left), move |cx, _| if cx[dragging] { cx[dragging] = false; })
                .on(crate::rx::MouseMove, move |cx, e| if e.pressed { put(cx, value_at(at(e), min, max, step)) } else if cx[dragging] { cx[dragging] = false; })
                .on(crate::rx::KeyDown, move |cx, event| {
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
            // Centered by layout (not a transform: an element with one
            // makes the window's first one repaint the whole canvas).
            let mut root = sized::maybe(root, size, |r, size| r.h(crate::style::px(size.height())));
            // Its pressed look while dragged, held or not over it.
            let thumb_look = look(SliderPart::Thumb);
            let held = thumb_look.active.clone();
            let thumb = div().look(&crate::recipe::Look { active: StyleRefinement::default(), ..thumb_look })
                .state(State::Dragging, move |cx| cx[dragging]).when(State::Dragging, move |mut s| { s.refine(&held); s });
            let thumb = sized::maybe(thumb, size, sized::indicator)
                .place(crate::rx::At::overlay_with(move |cx, at| { at.left(crate::style::relative(cx[share])) }));
            root = root.child(thumb.place(crate::rx::At::overlay(|at| at.top(crate::style::relative(0.5)).translate_center_x().translate_center_y())));
            if let Some(name) = name { root = root.aria_label(name); }
            root.id = id;
            if !show_value {
                root.take_app_style(&style);
                return root;
            }
            // The value beside it: shown, not read (the slider reads it).
            let decimals = slider_decimals(step);
            let mut row = crate::rx::row().items_center().gap_3()
                .child(root.flex_1().min_w(crate::style::px(0.0)))
                .child(div().role(Role::Presentation).flex_none().text_sm().font_medium().tabular_nums()
                    .child(crate::rx::text(move |cx| crate::rx::Text::data(alloc::format!("{:.*}", decimals, cx[value])))));
            row.take_app_style(&style);
            row
        })
    }
}

/// As many decimals as `step` has, up to three: a step of 0.25 shows two.
fn slider_decimals(step: f32) -> usize {
    (0..3).find(|&d| { let scaled = step * libm::powf(10.0, d as f32); (scaled - libm::roundf(scaled)).abs() < 1e-4 }).unwrap_or(3)
}

/// What a [`Select`] chooses into: one item (`Option<T>`, which a choice
/// replaces and which closes the list) or several (`Vec<T>`, the kit's
/// `Combobox`: a choice adds or removes an item and the list stays open).
pub trait Choice: Clone + PartialEq + 'static {
    /// What is chosen from: the type of one item.
    type Item: Clone + PartialEq + 'static;
    /// Several items (the list stays open while choosing).
    const MANY: bool;
    /// Whether `item` is chosen.
    fn has(&self, item: &Self::Item) -> bool;
    /// `item` chosen: in place of the choice, or added or removed.
    fn pick(&mut self, item: Self::Item);
    /// Nothing chosen.
    fn clear(&mut self);
    /// The items chosen, in order.
    fn chosen(&self) -> Vec<Self::Item>;
    /// Only the chosen items `keep` keeps.
    fn retain(&mut self, keep: impl Fn(&Self::Item) -> bool);
}

impl<T: Clone + PartialEq + 'static> Choice for Option<T> {
    type Item = T;
    const MANY: bool = false;
    fn has(&self, item: &T) -> bool { self.as_ref() == Some(item) }
    fn pick(&mut self, item: T) { *self = Some(item); }
    fn clear(&mut self) { *self = None; }
    fn chosen(&self) -> Vec<T> { self.iter().cloned().collect() }
    fn retain(&mut self, keep: impl Fn(&T) -> bool) { if self.as_ref().is_some_and(|v| !keep(v)) { *self = None; } }
}

impl<T: Clone + PartialEq + 'static> Choice for Vec<T> {
    type Item = T;
    const MANY: bool = true;
    fn has(&self, item: &T) -> bool { self.contains(item) }
    fn pick(&mut self, item: T) {
        match self.iter().position(|v| *v == item) { Some(at) => { self.remove(at); } None => self.push(item) }
    }
    fn clear(&mut self) { Vec::clear(self) }
    fn chosen(&self) -> Vec<T> { self.clone() }
    fn retain(&mut self, keep: impl Fn(&T) -> bool) { if self.iter().any(|v| !keep(v)) { Vec::retain(self, |v| keep(v)); } }
}

/// One of `items`, or several, after the kit's `Select` and `Combobox`: a
/// trigger showing the choice (or a placeholder) that opens a listbox
/// below it. Up, Down, Home and End move over enabled options, and so
/// does the pointer; a letter moves to the next option starting with it
/// (the same letter again walks those that share it), and on the closed
/// trigger of a single choice chooses it, as a native select does. Bound to an
/// `Option<T>`, choosing closes it; bound to a `Vec<T>`, choosing adds or
/// removes an item, the trigger shows each as a tag, and the list stays
/// open. Escape, Tab and a press outside dismiss it.
pub struct Select<'b, T: 'static, V: Choice<Item = T> = Option<T>> {
    value: super::Binding<'b, V>,
    items: Rule<'b, Vec<T>>,
    /// An item's text: its `Display`, or `label_with`'s.
    label: Box<dyn Fn(&Ctx<'b>, &T) -> crate::rx::Text + 'b>,
    disabled_items: Option<Box<dyn Fn(&T) -> bool + 'b>>,
    placeholder: crate::rx::Text,
    /// The name assistive technology reads; else the placeholder.
    accessibility_label: Option<super::Prop<'b, crate::rx::Text>>,
    /// A field above the options that filters them.
    searchable: bool,
    /// Whether its list is open, and its search text: the app's when bound.
    open: Option<super::Binding<'b, bool>>,
    query: Option<super::Binding<'b, String>>,
    disabled: Option<super::Prop<'b, bool>>,
    /// A button in the trigger that clears the choice.
    clearable: bool,
    size: Option<Size>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
    /// This instance's part styles, over the recipe's, in order.
    parts: Vec<(crate::looks::SelectPart, Box<dyn Fn(crate::recipe::Look) -> crate::recipe::Look + 'b>)>,
}

impl<T: 'static, V: Choice<Item = T>> Styled for Select<'_, T, V> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, T: Clone + PartialEq + crate::rx::ItemText + 'static, V: Choice<Item = T>> Select<'b, T, V> {
    /// A select over `value` (a place, or a [`Binding`](super::Binding):
    /// `Binding::split(get, set)` for a value that is not a cell, a field
    /// of a record), its items shown as [`ItemText`](crate::rx::ItemText)
    /// (a message enum in the window's language): one item for an
    /// `Option<T>`, several for a `Vec<T>`.
    pub fn new(value: impl super::IntoBinding<'b, V>) -> Self {
        Select::labeled(value, |_, item: &T| item.item_text())
    }
}

impl<'b, T: Clone + PartialEq + 'static, V: Choice<Item = T>> Select<'b, T, V> {
    /// A select over `value` whose items `label` names (ids shown as
    /// names: `|cx, id| cx.get(people, id).map(|p| p.name.clone()).unwrap_or_default()`).
    /// No `Display` and no newtype needed.
    pub fn labeled<L: Into<crate::rx::Text>>(value: impl super::IntoBinding<'b, V>, label: impl Fn(&Ctx<'b>, &T) -> L + 'b) -> Self {
        Select { value: value.into_binding(), items: Box::new(|_: &Ctx<'b>| Vec::new()), label: Box::new(move |cx, item| label(cx, item).into()), disabled_items: None, placeholder: crate::rx::Text::from(crate::strings::KitMessage::Select), accessibility_label: None, searchable: false, open: None, query: None, disabled: None, clearable: false, size: None, id: None, style: StyleRefinement::default(), parts: Vec::new() }
    }
    /// A button in the trigger, while something is chosen, that clears it;
    /// Backspace or Delete on the focused trigger clear it too.
    pub fn clearable(mut self) -> Self { self.clearable = true; self }
    /// Names items with `label` instead of their [`ItemText`](crate::rx::ItemText).
    pub fn label_with<L: Into<crate::rx::Text>>(mut self, label: impl Fn(&Ctx<'b>, &T) -> L + 'b) -> Self { self.label = Box::new(move |cx, item| label(cx, item).into()); self }
    /// The items to choose from, fixed.
    pub fn items(mut self, items: impl IntoIterator<Item = T>) -> Self { let items: Vec<T> = items.into_iter().collect(); self.items = Box::new(move |_: &Ctx<'b>| items.clone()); self }
    /// Items that follow cells; a chosen value no longer among them is
    /// cleared.
    pub fn items_with(mut self, f: impl Fn(&Ctx<'b>) -> Vec<T> + 'b) -> Self { self.items = Box::new(f); self }
    /// Items shown but not choosable while `f` holds for them.
    pub fn disabled_items(mut self, f: impl Fn(&T) -> bool + 'b) -> Self { self.disabled_items = Some(Box::new(f)); self }
    /// What assistive technology reads instead of the placeholder (which
    /// still shows).
    pub fn accessibility_label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.accessibility_label = Some(super::Prop::Const(text.into())); self }
    /// What assistive technology reads, following cells: a row's control
    /// named after its record (`move |cx| Msg::MarkDone { title: cx[t.title].clone() }`).
    pub fn accessibility_label_with<W: Into<crate::rx::Text>>(mut self, name: impl Fn(&Ctx<'b>) -> W + 'b) -> Self { self.accessibility_label = Some(super::Prop::Rule(Box::new(move |cx| name(cx).into()))); self }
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
    /// What the trigger shows while nothing is chosen (the kit's "Select" by
    /// default).
    pub fn placeholder(mut self, text: impl Into<crate::rx::Text>) -> Self { self.placeholder = text.into(); self }
    /// This select's `part` restyled over the recipe's look (the
    /// environment's, else the kit's): `.style_part(SelectPart::Option,
    /// |l| l.when(State::Selected, |s| s.font_semibold()))`. Other selects
    /// keep theirs; given twice, both apply in order.
    pub fn style_part(mut self, part: crate::looks::SelectPart, f: impl Fn(crate::recipe::Look) -> crate::recipe::Look + 'b) -> Self { self.parts.push((part, Box::new(f))); self }
}

impl<'b, T: Clone + PartialEq + 'static, V: Choice<Item = T>> From<Select<'b, T, V>> for View<'b> {
    fn from(s: Select<'b, T, V>) -> View<'b> { crate::rx::view(move |cx| select(cx, s)) }
}

fn select<'b, T: Clone + PartialEq + 'static, V: Choice<Item = T>>(cx: &mut Ui<'b>, s: Select<'b, T, V>) -> View<'b> {
    use crate::looks::{ListPart, SelectPart};
    let Select { value, items, label: name, disabled_items, placeholder, accessibility_label, searchable, open, query: bound_query, disabled, clearable, size, id, style, parts } = s;
    let size = crate::env::control_size(cx, size);
    let value = cx.place(value);
    let get = move |cx: &Ctx<'b>| cx[value].clone();
    // What the view reads, once each: the choice, the items, whether it is
    // disabled; and what it calls, kept in the scope.
    let (chosen, items, disabled) = (cx.derive(get), cx.derive(items), cx.disabled_flag(disabled));
    let name: &'b dyn Fn(&Ctx<'b>, &T) -> crate::rx::Text = cx.alloc(name);
    let usable: &'b dyn Fn(&T) -> bool = match disabled_items { Some(f) => cx.alloc(move |item: &T| !f(item)), None => &|_: &T| true };
    let open = cx.bound_or(open, false);
    // The app's search text, if it bound one; else each opening starts empty.
    let bound_query: Option<super::Bound<'b, String>> = bound_query.map(|q| cx.place(q));
    let dismissed_by = cx.input(None::<u64>);
    let anchor = cx.node_ref();
    let this = cx.this();
    // A choice no longer among the items is cleared.
    cx.effect(move |cx| cx[chosen].chosen().iter().any(|v| !cx[items].contains(v)), move |cx, gone| if gone {
        let all = cx[items].clone();
        cx[value].retain(|v| all.contains(v));
    });
    // The recipe's look for a part, then this instance's styles for it.
    let parts: &'b [(SelectPart, Box<dyn Fn(crate::recipe::Look) -> crate::recipe::Look + 'b>)] = cx.alloc(parts);
    let restyle = move |part: SelectPart, look: crate::recipe::Look| parts.iter().filter(|(p, _)| *p == part).fold(look, |look, (_, f)| f(look));
    let look = move |part: SelectPart| restyle(part, kit::<crate::looks::Select>(&part));
    let trigger_look = look(SelectPart::Trigger);
    let placeholder_look = look(SelectPart::Placeholder);
    let opener = move |cx: &mut Ui<'b>| {
        if disabled.holds(cx) { return; }
        let press = crate::events::current_press();
        if press.is_some() && cx[dismissed_by] == press { return; }
        let now = !cx[open];
        cx[open] = now;
    };
    let shown_placeholder = placeholder.clone();
    // The choice as assistive technology reads it: several joined the
    // region's way (`a, b, and c`).
    let value_text = move |cx: &Ctx<'b>| {
        let words: Vec<String> = cx[chosen].chosen().iter().map(|v| name(cx, v).words()).collect();
        crate::rx::Text::data(crate::intl::list(&words, crate::intl::ListKind::And))
    };
    // Its name, which the trigger and the list it opens both take.
    let accessible: &'b super::Prop<'b, crate::rx::Text> = cx.alloc(accessibility_label.unwrap_or_else(|| super::Prop::Const(placeholder.clone())));
    let trigger = named(crate::rx::row().items_center().node_ref(anchor).role(Role::Combobox), accessible)
        .aria_value_text(value_text)
        .state(State::Expanded, move |cx| cx[open])
        .state(State::Disabled, move |cx| disabled.holds(cx))
        .focusable().cursor_pointer().look(&trigger_look)
        .style_with(move |cx, s| if disabled.holds(cx) { s.opacity(0.5) } else { s })
        .on(crate::rx::Click, move |cx, _| (opener)(cx))
        .on(crate::rx::KeyDown, move |cx, event| {
            if disabled.holds(cx) { return; }
            let opens = matches!(event.kit_action(), Some(crate::keymap::KitAction::Down | crate::keymap::KitAction::Up)) || matches!(event.key, crate::events::Key::Enter | crate::events::Key::Space) || event.key == crate::events::Key::Char(' ');
            if opens {
                if !cx[open] { cx[open] = true; }
                event.stop_propagation();
                return;
            }
            // A clearable select clears from its trigger: Backspace or
            // Delete do what its clear button does.
            if clearable && matches!(event.key, crate::events::Key::Backspace | crate::events::Key::Delete) && !cx[chosen].chosen().is_empty() {
                cx[value].clear();
                event.stop_propagation();
                return;
            }
            // Closed, a letter chooses the next item that starts with it
            // (one item only: several are chosen in the open list).
            if let Some(c) = typed_letter(event) && !V::MANY && !cx[open] {
                let all = cx[items].clone();
                let from = cx[chosen].chosen().first().and_then(|v| all.iter().position(|i| i == v));
                if let Some(at) = next_starting_with(all.len(), from, c, |i| usable(&all[i]), |i| name(cx, &all[i])) {
                    let item = all[at].clone();
                    cx[value].pick(item);
                }
                event.stop_propagation();
            }
        })
        .child(if V::MANY {
            // Several: a tag for each, or the placeholder.
            let tags = crate::rx::for_each(move |cx| cx[chosen].chosen()).row(move |row| super::Tag::new(name(crate::rx::outer(row.cx), &row.cx[row.item])).with_size(super::Size::XSmall).into());
            crate::rx::row().gap_1().flex_wrap().min_w_0()
                .child(tags)
                .child(crate::rx::show(move |cx| cx[chosen].chosen().is_empty()).then(move |_| div().look(&placeholder_look).child(shown_placeholder.clone().element()).into()))
        } else {
            div().min_w_0().text_no_wrap().overflow_hidden().text_ellipsis()
                .style_with(move |cx, s| { let mut s = s; if cx[chosen].chosen().is_empty() { s.refine(&placeholder_look.base) } s })
                .child(crate::rx::text(move |cx| cx[chosen].chosen().first().map_or_else(|| shown_placeholder.clone(), |v| name(cx, v))))
        }.flex_1())
        .child(crate::rx::show(move |cx| clearable && !cx[chosen].chosen().is_empty()).then(move |_| {
            div().look(&look(SelectPart::Chevron)).role(Role::Button).cursor_pointer().aria_label(crate::strings::KitMessage::Clear)
                .not_focusable("Backspace or Delete on the select clears it")
                .on(crate::rx::Click, move |cx, event| { cx[value].clear(); event.stop_propagation(); })
                .child(crate::rx::icon(crate::components::IconName::Close)).into()
        }))
        .child(div().look(&look(SelectPart::Chevron)).child(crate::rx::icon(crate::components::IconName::ChevronsUpDown)));
    // Several chosen wrap their tags: at least the size's height.
    let mut trigger = if V::MANY { sized::maybe(trigger, size, |t, size| sized::text(t.min_h(crate::style::px(size.height())).h_auto(), size)) } else { sized::maybe(trigger, size, sized::boxed) };
    trigger.id = id;
    trigger.take_app_style(&style);
    crate::rx::row().child(trigger).child(crate::rx::show(move |cx| cx[open]).then(move |crate::rx::Row { cx, .. }| {
        let option_look = cx.alloc(restyle(SelectPart::Option, kit::<crate::looks::List>(&ListPart::Option)));
        // The items as the list opened; the query narrows which show.
        let all = cx[items].clone();
        let all: &[T] = cx.alloc(all);
        let query: super::Bound<'_, String> = match bound_query { Some(q) => &*cx.alloc(crate::rx::Outer(q)), None => { let c = cx.input(String::new()); &*cx.alloc(c) } };
        let refs: Vec<_> = all.iter().map(|_| cx.node_ref()).collect();
        let refs: &[_] = cx.alloc(refs);
        let matches = cx.reader(move |cx| -> Vec<usize> {
            let q = cx[query].to_lowercase();
            (0..all.len()).filter(|&i| q.is_empty() || name(crate::rx::outer(cx), &all[i]).to_lowercase().contains(&q)).collect()
        });
        // One item replaces the choice and closes the list; several add or
        // remove it and keep the list open.
        let choose = crate::rx::callback_with(move |cx, item: T| {
            if !V::MANY { cx[open] = false; }
            crate::rx::enter(cx, this, move |cx| cx[value].pick(item));
        });
        // The next option shown and enabled from `from` in `step`'s
        // direction, wrapping.
        let next = cx.reader_with(move |cx, (from, step): (Option<usize>, isize)| -> Option<usize> {
            let count = all.len() as isize;
            if count == 0 { return None; }
            let start = from.map_or(if step > 0 { -1 } else { count }, |at| at as isize);
            (1..=count).map(|i| (start + step * i).rem_euclid(count) as usize).find(|&i| usable(&all[i]) && cx[refs[i]].is_some())
        });
        let width = cx[anchor].map_or(180.0, |el| el.bounds().width);
        let mut list = div().part(crate::name::Part::List).role(Role::Listbox).focus_scope().look(&kit::<crate::looks::Surface>(&crate::looks::SurfaceKind::Listbox)).p_1().gap_1()
            .min_w(crate::style::px(width))
            .place(crate::rx::At::anchored(anchor, crate::graph::Placement::BottomStart).gap(crate::style::px(4.0)))
            .on(crate::rx::Dismiss, move |cx, _| { cx[dismissed_by] = crate::events::current_press(); cx[open] = false; })
            .on(crate::rx::KeyDown, move |cx, event| {
                let current = refs.iter().position(|r| cx[*r].is_some_and(|el| el.is_focused()));
                // Enter in the search field takes the first match.
                if searchable && current.is_none() && event.key == crate::events::Key::Enter {
                    if let Some(&first) = matches(crate::rx::outer(cx)).iter().find(|&&i| usable(&all[i])) { choose(cx.nested(), all[first].clone()); }
                    event.stop_propagation();
                    return;
                }
                // A letter moves to the next option shown that starts with
                // it (the search field takes letters in a searchable list).
                if !searchable && let Some(c) = typed_letter(event) {
                    let target = next_starting_with(all.len(), current, c, |i| usable(&all[i]) && cx[refs[i]].is_some(), |i| name(crate::rx::outer(cx), &all[i]));
                    if let Some(t) = target && let Some(el) = cx[refs[t]] { el.focus(); }
                    event.stop_propagation();
                    return;
                }
                let target = match event.kit_action() {
                    Some(crate::keymap::KitAction::Down) => next(cx, (current, 1)),
                    Some(crate::keymap::KitAction::Up) => next(cx, (current, -1)),
                    Some(crate::keymap::KitAction::First) if !searchable => next(cx, (None, 1)),
                    Some(crate::keymap::KitAction::Last) if !searchable => next(cx, (None, -1)),
                    Some(crate::keymap::KitAction::FocusNext | crate::keymap::KitAction::FocusPrevious) => { cx[open] = false; event.stop_propagation(); return; }
                    _ => return,
                };
                if let Some(t) = target { if let Some(el) = cx[refs[t]] { el.focus(); } }
                event.stop_propagation();
            });
        list = named(list, accessible);
        if searchable {
            list = list.child(div().part(crate::name::Part::Search).child(crate::rx::text_input::TextInput::new(query).placeholder(crate::strings::KitMessage::Search)));
        }
        let options = crate::rx::keyed(move |cx| matches(crate::rx::outer(cx)).into_iter().map(|i| (i, i)), move |row| {
            let at = row.cx[row.item];
            let item = &all[at];
            let is_chosen = row.cx.reader(move |cx| cx[chosen].has(&all[at]));
            let mut option = crate::rx::row().items_center().role(Role::Option).node_ref(refs[at].within()).state(State::Selected, is_chosen);
            option.style.refine(&option_look.base);
            // The pointer moves the one highlight (focus), so the keys go on
            // from where it left it; a disabled option takes it too, and
            // Enter there chooses nothing. A searchable list's field keeps
            // focus for typing.
            if !searchable {
                option = option.on(crate::rx::Hover, move |cx, &over| if over && let Some(el) = cx[refs[at]] { el.focus(); });
            }
            if usable(item) {
                option = option.focusable().tab_stop(|_| false).cursor_pointer().look(&option_look.interactions())
                    .on(crate::rx::Click, move |cx, _| choose(cx.nested(), all[at].clone()));
            } else {
                option = option.state(State::Disabled, |_| true);
                option.style.refine(&option_look.disabled);
            }
            option.child(div().text_no_wrap().child(crate::rx::text(move |cx| name(crate::rx::outer(cx), &all[at]))).flex_1())
                .child(div().size_4().child(crate::rx::show(is_chosen).then(|_| crate::rx::icon(crate::components::IconName::Check).into())))
                .into()
        });
        list = list.child(options);
        crate::rx::portal(list)
    })).into()
}

/// `el` named `name` for assistive technology, in `name`'s scope or one
/// inside it (a select's trigger, and the list it opens).
fn named<'c, 'b: 'c>(el: crate::rx::Element<'c>, name: &'b super::Prop<'b, crate::rx::Text>) -> crate::rx::Element<'c> {
    match name {
        super::Prop::Const(text) => el.aria_label(text.clone()),
        super::Prop::Rule(rule) => el.aria_label_with(move |cx| rule(crate::rx::outer(cx))),
    }
}

/// The letter a key types, lowercased, for type-ahead: a printable
/// character with no shortcut modifier, and not Space (which opens or
/// chooses).
fn typed_letter(event: &crate::events::KeyEvent) -> Option<char> {
    match event.key {
        crate::events::Key::Char(c) if event.is(event.key) && !c.is_whitespace() && !c.is_control() => c.to_lowercase().next(),
        _ => None,
    }
}

/// Type-ahead: of `count` options, the next after `from` (wrapping, from
/// the first when `from` is `None`) that `usable` allows and whose `name`
/// starts with `letter`. Searching after the current one lets the same
/// letter again walk the options that share it.
fn next_starting_with(count: usize, from: Option<usize>, letter: char, usable: impl Fn(usize) -> bool, name: impl Fn(usize) -> crate::rx::Text) -> Option<usize> {
    let start = from.map_or(0, |at| at + 1);
    (0..count).map(|i| (start + i) % count).find(|&i| usable(i) && name(i).words().chars().next().and_then(|f| f.to_lowercase().next()) == Some(letter))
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
    resolve: Box<dyn FnOnce(&mut Ui<'b>) -> (Rule<'b, Option<f64>>, Box<dyn Fn(&mut Ctx<'b>, Option<f64>) + 'b>) + 'b>,
    digits: u8,
    label: Option<crate::rx::Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<'b> Styled for NumberInput<'b> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> NumberInput<'b> {
    /// A number field over `value`: a number, or an `Option` of one, emptied as
    /// `None`.
    pub fn new<T: Numeric>(value: impl super::IntoBinding<'b, T>) -> Self {
        let model = value.into_binding();
        let resolve = move |cx: &mut Ui<'b>| -> (Rule<'b, Option<f64>>, Box<dyn Fn(&mut Ctx<'b>, Option<f64>) + 'b>) {
            let value = cx.place(model);
            let set = move |cx: &mut Ctx<'b>, v: Option<f64>| if let Some(t) = T::from_f64(v) && cx[value] != t { cx[value] = t };
            (Box::new(move |cx: &Ctx<'b>| cx[value].to_f64()), Box::new(set))
        };
        NumberInput { resolve: Box::new(resolve), digits: 2, label: None, id: None, style: StyleRefinement::default() }
    }
    /// Digits after the decimal mark in the display form.
    pub fn fraction_digits(mut self, digits: u8) -> Self { self.digits = digits; self }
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
        let NumberInput { resolve, digits, label, id, style } = n;
        super::restyle(crate::rx::view(move |cx| {
            let (get, set) = resolve(cx);
            let (get, set) = (cx.alloc(get), cx.alloc(set));
            let display = move |v: Option<f64>| v.and_then(|v| crate::intl::Quantity::decimal(v, digits)).map(crate::intl::number).unwrap_or_default();
            let start = display(get(cx));
            let draft = cx.input(start);
            let editing = cx.input(false);
            // Not editing: the field shows the display form of the value,
            // in the region now.
            cx.effect(move |cx| (crate::rx::env::track(cx, crate::rx::env::Env::Region), get(cx), cx[editing]), move |cx, (_, v, on)| {
                let cx = cx;
                if !on { let shown = display(v); if cx[draft] != shown { cx[draft] = shown; } }
            });
            // Editing: what is typed sets the value when it reads as one.
            cx.effect(move |cx| (cx[draft].clone(), cx[editing]), move |cx, (text, on)| {
                if !on { return; }
                let cx = cx;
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
                let cx = cx;
                if cx[editing] { cx[draft] = get(cx).map(|v| edit_form(v, marks.0)).unwrap_or_default(); }
            });
            let mut input = crate::rx::text_input::TextInput::new(draft);
            if let Some(l) = &label { input = input.label(l.clone()); }
            let mut root = div().on(crate::rx::FocusWithin, move |cx, &on| {
                let cx = cx;
                cx[editing] = on;
                // Focus switches the field to the edit form of the value.
                if on { let (decimal, _) = number_marks(); cx[draft] = get(cx).map(|v| edit_form(v, decimal)).unwrap_or_default(); }
            }).child(input);
            root.id = id;
            root
        }), style)
    }
}

controls! {
    { ['b] Field<'b> => id: id; description: description }
    { ['b] Fieldset<'b> => id: id; disabled: disabled }
    { ['b] Checkbox<'b> => value(bool): value; id: id; disabled: disabled; label: label; size: size }
    { ['b] Switch<'b> => value(bool): inner.value; id: inner.id; disabled: inner.disabled; label: inner.label; size: inner.size }
    { ['b, V: Clone + PartialEq + 'static] RadioGroup<'b, V> => value(Option<V>): value; id: id; disabled: disabled; size: size }
    { ['b] Radio<'b> => id: id; disabled: disabled; label: label; size: size }
    { ['b] Slider<'b> => value(f32): value; id: id; disabled: disabled; label: name; size: size }
    { ['b, T: Clone + PartialEq + 'static, V: Choice<Item = T>] Select<'b, T, V> => value(V): value; id: id; disabled: disabled; size: size }
    { ['b] NumberInput<'b> => id: id; label: label }
}
