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
    metadata: crate::rx::Metadata,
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
    Target(Box<dyn FnOnce(crate::rx::capabilities::FieldLinks<'b>) -> View<'b> + 'b>),
    Text(crate::rx::text_input::TextInput<'b>),
    Any(View<'b>),
}

impl Styled for Field<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

/// The first step of `Field::labelled`. A label alone cannot be mounted.
#[must_use = "attach a control with .control(...)"]
pub struct FieldLabel(crate::rx::Text);

impl FieldLabel {
    /// Apply the field to the target that the control exposes for accessibility
    /// and focus. Unlike a group, the actual input owns the relationships.
    pub fn control<'b>(self, mut control: impl crate::rx::CapabilityTarget<'b> + IntoView<'b> + 'b) -> Field<'b> {
        Field::holding(self.0, FieldControl::Target(Box::new(move |links| {
            control.capabilities_mut().field(links);
            control.into_view()
        })))
    }
}

impl<'b> Field<'b> {
    /// Label a control with shared capabilities, including a custom control.
    /// `Field::labelled(Messages::Email).control(TextInput::new(form.email))`.
    pub fn labelled(label: impl Into<crate::rx::Text>) -> FieldLabel { FieldLabel(label.into()) }
    /// Read a model field or derived value containing the validation message.
    pub fn error_from<T, P>(self, source: P) -> Self
    where
        T: Clone + Into<crate::rx::Text> + 'static,
        P: crate::rx::Place<'b, Value = Option<T>> + 'b,
    {
        self.error(move |cx| source.get_in(cx).clone())
    }

    /// A field labelled `label` over `input`.
    pub fn new(label: impl Into<crate::rx::Text>, input: crate::rx::text_input::TextInput<'b>) -> Self { Self::holding(label, FieldControl::Text(input)) }
    /// A field labelled `label` over any control: a select, a slider, a
    /// group of radios. A click on the label focuses its first control.
    pub fn control(label: impl Into<crate::rx::Text>, control: impl IntoView<'b>) -> Self { Self::holding(label, FieldControl::Any(control.into_view())) }
    fn holding(label: impl Into<crate::rx::Text>, control: FieldControl<'b>) -> Self {
        Field { metadata: Default::default(), label: label.into(), control, description: None, error: None, required: false, beside: false, id: None, style: StyleRefinement::default() }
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

accessible!(Field, metadata);

/// The error a [`Field`] or [`Fieldset`] shows under what it holds: a
/// control in it with that error too leaves it to be said there. With the
/// one above it, for a field in a fieldset.
struct ErrorAbove(Derived<'static, Option<crate::rx::Text>>, Option<alloc::rc::Rc<ErrorAbove>>);

impl ErrorAbove {
    fn new<'b>(error: Derived<'b, Option<crate::rx::Text>>) -> Self {
        // SAFETY: read only by what is built below the field, which its
        // scope outlives.
        ErrorAbove(unsafe { crate::rx::erase(error) }, crate::rx::context())
    }
    fn says<'b>(&self, cx: &Ctx<'b>, message: &crate::rx::Text) -> bool {
        let error: Derived<'b, Option<crate::rx::Text>> = crate::rx::In::within(self.0);
        cx[error].as_ref() == Some(message) || self.1.as_ref().is_some_and(|above| above.says(cx, message))
    }
}

impl<'b> crate::rx::Component<'b> for Field<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let Field { metadata, label: text, control, description, error, required, beside, id, style } = self;
        let root = {
            let slot = cx.node_ref();
            // In a form: what is wrong shows as its validation says, and
            // what the server said about this field shows at once.
            let form = form_here();
            let native = form.is_some() && crate::env::validation_here() == crate::env::ValidationBehavior::Native;
            let shows = shows_now(form, native);
            let server = form.and_then(|f| f.server).zip(id);
            let error = if error.is_some() || server.is_some() {
                Some(cx.derive(move |cx| {
                    let said = server.and_then(|(errors, id)| cx[errors.within()].iter().find(|(key, _)| *key == id).map(|(_, text)| text.clone()));
                    said.or_else(|| if shows(cx) { error.as_ref().and_then(|rule| rule(cx)) } else { None })
                }))
            } else { None };
            let wrong = move |cx: &Ctx<'b>| error.is_some_and(|e| cx[e].is_some());
            let links = matches!(control, FieldControl::Target(_));
            let hint_ref = (links && description.is_some()).then(|| cx.node_ref());
            let error_ref = (links && error.is_some()).then(|| cx.node_ref());
            let above = error.map(ErrorAbove::new);
            let control: View<'b> = match control {
                FieldControl::Target(build) => build(crate::rx::capabilities::FieldLinks {
                    control: slot, label: text.clone(), description: hint_ref, error_text: error_ref,
                    error, required, native,
                }),
                FieldControl::Text(input) => {
                    let input = if input.has_label() { input } else { input.label(text.clone()) };
                    // The description is read on the control, after its name.
                    let input = match &description { Some(d) => input.description(d.clone()), None => input };
                    let input = if error.is_some() && !input.has_invalid() { input.invalid(wrong) } else { input };
                    // Its error is read after its description.
                    let input = match error { Some(e) => input.error_text(move |cx| cx[e].clone()), None => input };
                    let input = if required { input.required() } else { input };
                    let input = if native { input.blocking_submit() } else { input };
                    input.node_ref(slot).into()
                }
                FieldControl::Any(view) => {
                    // Named by its own label; grouped under the field's.
                    let group = div().role(Role::Group).aria_label(text.clone()).node_ref(slot).child(view);
                    let group = if required { group.state(State::Required, |_| true) } else { group };
                    let group = group.state(State::Invalid, wrong);
                    let group = if native { group.blocks_submit() } else { group };
                    // Its description, then its error while there is one.
                    let described = description.clone();
                    let group = if error.is_some() || described.is_some() {
                        group.aria_description_with(move |cx| crate::rx::text_input::joined(described.as_ref(), error.and_then(|e| cx[e].clone()).as_ref()))
                    } else { group };
                    group.into()
                }
            };
            let control = match above { Some(above) => crate::rx::provide(above, control), None => control };
            // The label is read once, through the control: decoration here.
            let mut caption = Label::new(text.clone()).for_control(slot);
            if required { caption = caption.required(); }
            let caption = div().role(Role::Presentation).child(caption);
            let mut body = crate::rx::column().gap_1p5().child(control);
            if let Some(d) = description {
                let mut hint = div().text_sm().text_color(crate::theme::colors().muted_foreground).child(d.element());
                if let Some(slot) = hint_ref { hint = hint.role(Role::Text).node_ref(slot); }
                body = body.child(hint);
            }
            if let Some(error) = error {
                body = body.child(super::error_row(cx, move |cx| cx[error].clone(), error_ref));
            }
            let mut root = if beside {
                crate::rx::row().items_start().gap_3().child(caption.w(crate::style::px(128.0)).flex_none().pt_2()).child(body.flex_1().min_w(crate::style::px(0.0)))
            } else {
                crate::rx::column().gap_1p5().child(caption).child(body)
            };
            root.id = id;
            metadata.apply(root)
        };
        super::restyle(root.into(), style)
    }
}

/// Related fields under a legend, after the kit's `Fieldset`: a group
/// named by its legend, a description under it, and an error for the
/// group as a whole (a choice that needs at least one of its boxes).
pub struct Fieldset<'b> {
    caps: crate::rx::Capabilities<'b>,
    legend: crate::rx::Text,
    description: Option<crate::rx::Text>,
    error: Option<Rule<'b, Option<crate::rx::Text>>>,
    children: Vec<View<'b>>,
    disabled: Option<super::Prop<'b, bool>>,
    /// Every choice control in it shown but not changed while it holds.
    read_only: Option<Rule<'b, bool>>,
    /// Read as needing a value (`aria-required`).
    required: bool,
    /// Its validation behavior, over the form's.
    validation: Option<crate::env::ValidationBehavior>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Fieldset<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Fieldset<'b> {
    /// A fieldset under `legend`, holding nothing yet.
    pub fn new(legend: impl Into<crate::rx::Text>) -> Self { Fieldset { caps: Default::default(), legend: legend.into(), description: None, error: None, children: Vec::new(), disabled: None, read_only: None, required: false, validation: None, id: None, style: StyleRefinement::default() } }
    /// Every checkbox, switch and radio in it shown but not changed while
    /// `f` holds (each read as read-only; `env::ReadOnly` below).
    pub fn read_only(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.read_only = Some(Box::new(f)); self }
    /// Read as needing a value (`aria-required` on the group).
    pub fn required(mut self) -> Self { self.required = true; self }
    /// How it and the controls in it show what is wrong, over the form's
    /// (React Aria's group `validationBehavior`).
    pub fn validation(mut self, behavior: crate::env::ValidationBehavior) -> Self { self.validation = Some(behavior); self }
    /// What its fields are for, under the legend.
    pub fn description(mut self, text: impl Into<crate::rx::Text>) -> Self { self.description = Some(text.into()); self }
    /// What is wrong with its fields together while `error` says something:
    /// shown under them in the danger color, and announced.
    pub fn error<T: Into<crate::rx::Text>>(mut self, error: impl Fn(&Ctx<'b>) -> Option<T> + 'b) -> Self { self.error = Some(Box::new(move |cx| error(cx).map(Into::into))); self }
    /// A field (or anything) in it.
    pub fn child(mut self, view: impl IntoView<'b>) -> Self { self.children.push(view.into_view()); self }
}

capabilities!(Fieldset, caps => );

impl<'b> crate::rx::Component<'b> for Fieldset<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let Fieldset { caps, legend, description, error, children, disabled, read_only, required, validation, id, style } = self;
        let build = move |cx: &mut crate::rx::Ui<'b>| {
            // What disables it disables everything in it: the scope below.
            let (off, fixed) = (cx.disabled_flag(None), cx.read_only_flag(None));
            // Its error shows as its validation says (in a native form,
            // once the form was submitted).
            let form = form_here();
            let behavior = validation.unwrap_or_else(crate::env::validation_here);
            let native = form.is_some() && behavior == crate::env::ValidationBehavior::Native;
            let shows = shows_now(form, native);
            let server = form.and_then(|f| f.server).zip(id);
            let error = (error.is_some() || server.is_some()).then(|| cx.derive(move |cx| {
                let said = server.and_then(|(errors, id)| cx[errors.within()].iter().find(|(key, _)| *key == id).map(|(_, text)| text.clone()));
                said.or_else(|| if shows(cx) { error.as_ref().and_then(|rule| rule(cx)) } else { None })
            }));
            let c = crate::theme::colors();
            // The legend names the group: read once, through it.
            let mut head = div().gap_1().role(Role::Presentation)
                .child(div().text_sm().font_semibold().child(legend.element()));
            if let Some(d) = &description { head = head.child(div().text_sm().text_color(c.muted_foreground).child(d.element())); }
            let mut root = crate::rx::column().gap_4().role(Role::Group).aria_label(legend.clone())
                .state(State::Disabled, move |cx| off.holds(cx))
                .state(State::ReadOnly, move |cx| fixed.holds(cx))
                .state(State::Invalid, move |cx| error.is_some_and(|e| cx[e].is_some()))
                .child(head);
            if required { root = root.state(State::Required, |_| true); }
            if let Some(d) = description { root = root.aria_description(d); }
            for child in children {
                // Its controls are wrong while its error shows, and validate
                // as it does: a native one holds the form's submit back
                // (React Aria's group passes its required state down to its
                // boxes' native validation).
                let child = match error { Some(e) => crate::env::provide_rule(crate::env::Invalid, move |cx| cx[e].is_some(), move |_| child), None => child };
                let child = match validation { Some(v) => crate::env::provide(crate::env::Validation, v, move |_| child), None => child };
                let child = match error { Some(e) => crate::rx::provide(ErrorAbove::new(e), child), None => child };
                root = root.child(child);
            }
            if let Some(error) = error {
                root = root.child(super::error_row(cx, move |cx| cx[error].clone(), None));
            }
            root.take_app_style(&style);
            root = caps.apply(root);
            root.id = id;
            root
        };
        let build = move |cx: &mut crate::rx::Ui<'b>| match read_only {
            Some(rule) => crate::env::provide_rule(crate::env::ReadOnly, rule, build),
            None => build(cx).into(),
        };
        super::with_disabled(cx, disabled, build)
    }
}

/// A checkbox bound to a writable cell (an input or a model field), after
/// the kit's `Checkbox`: it shows and toggles the cell.
pub struct Checkbox<'b> {
    caps: crate::rx::Capabilities<'b>,
    value: super::Binding<'b, bool>,
    shift_toggle: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    /// Neither on nor off while it holds (some of a group).
    indeterminate: Option<super::Prop<'b, bool>>,
    label: Option<crate::rx::Text>,
    /// A label that follows cells, in place of `label`.
    label_with: Option<Box<dyn Fn(&Ctx<'b>) -> crate::rx::Text + 'b>>,
    /// What assistive technology reads instead of the visible label.
    accessibility_label: Option<super::Prop<'b, crate::rx::Text>>,
    disabled: Option<super::Prop<'b, bool>>,
    /// Shown but not changed while it holds (`aria-readonly`).
    read_only: Option<super::Prop<'b, bool>>,
    /// Read as needing a value (`aria-required`).
    required: bool,
    /// Read as wrong while it holds (`aria-invalid`).
    invalid: Option<super::Prop<'b, bool>>,
    /// Read after its name (`aria-describedby`).
    description: Option<crate::rx::Text>,
    /// Its validation behavior, over its group's and form's.
    validation: Option<crate::env::ValidationBehavior>,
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
            caps: Default::default(),
            value: checked.into_binding(), shift_toggle: None, indeterminate: None, label: None, label_with: None, accessibility_label: None,
            disabled: None, read_only: None, required: false, invalid: None, description: None, validation: None, size: None, id: None, style: StyleRefinement::default(),
        }
    }
    /// Let a collection use Shift activation to extend its selection.
    pub(super) fn on_shift_toggle(mut self, toggle: impl Fn(&mut Ui<'b>) + 'b) -> Self {
        self.shift_toggle = Some(Box::new(toggle));
        self
    }
    /// How it shows what is wrong, over its group's and form's (React
    /// Aria's `validationBehavior`): natively, in a form, a required box
    /// left unchecked holds the submit back.
    pub fn validation(mut self, behavior: crate::env::ValidationBehavior) -> Self { self.validation = Some(behavior); self }
    /// Shown but not changed while `f` holds: read as read-only, and a
    /// press leaves it as it is (it still takes focus).
    pub fn read_only(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.read_only = Some(super::Prop::Rule(Box::new(f))); self }
    /// Read as needing a value (`aria-required`).
    pub fn required(mut self) -> Self { self.required = true; self }
    /// Read as wrong while `f` holds (`aria-invalid`), and drawn in the
    /// danger color.
    pub fn invalid(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.invalid = Some(super::Prop::Rule(Box::new(f))); self }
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum CheckKind { Checkbox, Switch }

impl<'b> Checkbox<'b> {
    fn choice(self, cx: &mut Ui<'b>, kind: CheckKind) -> Element<'b> {
        let Checkbox { caps, value, shift_toggle, label: text, label_with, accessibility_label, indeterminate, disabled, read_only, required, invalid, description, validation, size, id, style } = self;
        let size = crate::env::control_size(cx, size);
        let value = cx.place(value);
        use crate::looks::ChoicePart;
        let (on, mixed, disabled) = (cx.derive(move |cx| cx[value]), cx.flag(indeterminate), cx.disabled_flag(disabled));
        let fixed = cx.read_only_flag(read_only);
        let (wrong, native) = choice_validity(cx, invalid, validation, move |cx| required && !cx[on]);
        let row_look = kit::<crate::looks::Choice>(&ChoicePart::Row);
        let row_disabled = row_look.disabled.clone();
        let (role, indicator) = match kind {
            CheckKind::Checkbox => {
                let look = kit::<crate::looks::Choice>(&ChoicePart::Box);
                let checked = look.selected.clone();
                (Role::Checkbox, sized::maybe(div().look(&look), size, sized::indicator)
                    .style_with(move |cx, mut s| { if cx[on] || mixed.holds(cx) { s.refine(&checked); } s })
                    .child(crate::rx::show(move |cx| cx[on] && !mixed.holds(cx)).then(|_| crate::rx::icon(crate::components::IconName::Check).size(crate::style::Axes::BOTH, crate::style::px(12.0)).into()))
                    .child(crate::rx::show(move |cx| mixed.holds(cx)).then(|_| crate::rx::icon(crate::components::IconName::Minus).size(crate::style::Axes::BOTH, crate::style::px(12.0)).into())))
            }
            CheckKind::Switch => {
                let (track, thumb) = (kit::<crate::looks::Choice>(&ChoicePart::Track), kit::<crate::looks::Choice>(&ChoicePart::Thumb));
                let (track_on, thumb_on) = (track.selected.clone(), thumb.selected.clone());
                (Role::Switch, sized::maybe(div().look(&track), size, |t, size| {
                    let i = size.indicator();
                    t.w(crate::style::px(i * 2.0 + 4.0)).h(crate::style::px(i + 4.0))
                })
                    .style_with(move |cx, mut s| { if cx[on] { s.refine(&track_on); } s })
                    .child(sized::maybe(div().look(&thumb), size, sized::indicator)
                        .style_with(move |cx, mut s| { if cx[on] { s.refine(&thumb_on); } s })))
            }
        };
        let mut root = div()
            .role(role)
            .focusable()
            .cursor_pointer()
            .look(&row_look)
            .style_with(move |cx, mut s| { if disabled.holds(cx) { s.refine(&row_disabled); } s })
            .state(State::Checked, move |cx| cx[on] && !mixed.holds(cx));
        if kind == CheckKind::Checkbox {
            root = root.state(State::Indeterminate, move |cx| mixed.holds(cx));
        }
        root = root
            .state(State::Disabled, move |cx| disabled.holds(cx))
            .on(crate::rx::Click, move |cx, event| {
                if disabled.holds(cx) {
                    // Disabled switches block their clickable parent.
                    if kind == CheckKind::Switch { event.stop_propagation(); }
                    return;
                }
                if fixed.holds(cx) { return; }
                if event.modifiers.shift && let Some(extend) = &shift_toggle {
                    extend(cx);
                } else {
                    let next = !cx[on];
                    cx[value] = next;
                }
            })
            .child(indicator);
        let caption = if let Some(f) = label_with { Some(sized::maybe(div().text_sm(), size, sized::text).child(crate::rx::text(f))) }
            else { text.as_ref().map(|text| sized::maybe(div().text_sm(), size, sized::text).child(text.element())) };
        if let Some(name) = accessibility_label { root = root.aria_name(name); }
        let (root, under) = choice_states(root, caption, fixed, required, wrong, native, description);
        let mut root = sized::maybe(root, size, sized::row);
        root.take_app_style(&style);
        root.id = id;
        let root = caps.apply_when(root, move |cx| !disabled.holds(cx) && !fixed.holds(cx));
        with_description(root, under)
    }
}

capabilities!(Checkbox, caps => Focusable, Pressable);

impl<'b> crate::rx::Component<'b> for Checkbox<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        self.choice(cx, CheckKind::Checkbox)
    }
}

/// A choice control's invalid rule: its own or its group's, or, natively
/// in a form once it was submitted, a value it needs and lacks (`missing`);
/// and whether it holds the form's submit back while invalid.
fn choice_validity<'b>(cx: &mut Ui<'b>, invalid: Option<super::Prop<'b, bool>>, validation: Option<crate::env::ValidationBehavior>, missing: impl Fn(&Ctx<'b>) -> bool + 'b) -> (&'b dyn Fn(&Ctx<'b>) -> bool, bool) {
    let flagged = cx.invalid_flag(invalid);
    let form = form_here();
    let native = form.is_some() && validation.unwrap_or_else(crate::env::validation_here) == crate::env::ValidationBehavior::Native;
    let submitted = submitted_in(form);
    (cx.alloc(move |cx: &Ctx<'b>| flagged.holds(cx) || (native && submitted(cx) && missing(cx))), native)
}

/// A choice control's read-only, required and invalid states and its
/// label; and its description, read after its name, and drawn under it
/// (outside the control, so its words are not part of the name).
fn choice_states<'b>(root: Element<'b>, caption: Option<Element<'b>>, fixed: super::Flag<'b>, required: bool, wrong: &'b dyn Fn(&Ctx<'b>) -> bool, blocks: bool, description: Option<crate::rx::Text>) -> (Element<'b>, Option<Element<'b>>) {
    let mut root = match caption { Some(c) => root.child(c), None => root }
        .state(State::ReadOnly, move |cx| fixed.holds(cx))
        .state(State::Invalid, wrong)
        .style_with(move |cx, s| if wrong(cx) { s.text_color(crate::theme::colors().danger) } else { s });
    if required { root = root.state(State::Required, |_| true); }
    if blocks { root = root.blocks_submit(); }
    let under = description.as_ref().map(|d| div().pl_6().text_xs().text_color(crate::theme::colors().muted_foreground).child(d.element()));
    if let Some(d) = description { root = root.aria_description(d); }
    (root, under)
}

/// A choice control, with its description under it when it has one.
fn with_description<'b>(root: Element<'b>, under: Option<Element<'b>>) -> Element<'b> {
    match under { Some(d) => crate::rx::column().gap_0p5().child(root).child(d), None => root }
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
    /// Shown but not changed while `f` holds (`aria-readonly`).
    pub fn read_only(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.inner = self.inner.read_only(f); self }
    /// Read as needing a value (`aria-required`).
    pub fn required(mut self) -> Self { self.inner = self.inner.required(); self }
    /// Read as wrong while `f` holds (`aria-invalid`).
    pub fn invalid(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.inner = self.inner.invalid(f); self }
}

capabilities!(Switch, inner.caps => Focusable, Pressable);

impl<'b> crate::rx::Component<'b> for Switch<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        self.inner.choice(cx, CheckKind::Switch)
    }
}

/// Radios of which one is chosen, after the kit's `RadioGroup` and React
/// Aria's: one per value of the app's type `V`, the chosen one in a
/// writable cell of `Option<V>`. Up and Left choose the previous, Down and
/// Right the next (Left and Right swapped right to left), passing over
/// options that can't be chosen and going round past the ends. Focus
/// moves with the choice. Tab stops at the chosen radio, or enters
/// unchecked options from the direction of travel.
pub struct RadioGroup<'b, V: 'static> {
    caps: crate::rx::Capabilities<'b>,
    entries: Vec<RadioEntry<'b, V>>,
    value: super::Binding<'b, Option<V>>,
    vertical: bool,
    /// Options shown but not choosable.
    disabled_options: Option<Box<dyn Fn(&V) -> bool + 'b>>,
    disabled: Option<super::Prop<'b, bool>>,
    /// Shown but not changed while it holds: the arrows move focus only.
    read_only: Option<super::Prop<'b, bool>>,
    /// Read as needing a choice (`aria-required`).
    required: bool,
    /// Read as wrong while it holds (`aria-invalid`).
    invalid: Option<super::Prop<'b, bool>>,
    /// Read after its name, and drawn under the radios.
    description: Option<crate::rx::Text>,
    size: Option<Size>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

enum RadioEntry<'b, V> {
    Option { value: V, label: crate::rx::Text, description: Option<crate::rx::Text> },
    Child(View<'b>),
}

impl<V: 'static> Styled for RadioGroup<'_, V> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, V: Clone + PartialEq + 'static> RadioGroup<'b, V> {
    /// A group choosing into `value`, stacked vertically, with no options yet.
    pub fn new(value: impl super::IntoBinding<'b, Option<V>>) -> Self {
        RadioGroup {
            caps: Default::default(),
            entries: Vec::new(),
            value: value.into_binding(),
            vertical: true, disabled_options: None, disabled: None, read_only: None, required: false, invalid: None, description: None, size: None, id: None, style: StyleRefinement::default(),
        }
    }
    /// A radio choosing `value`, labelled `label`.
    pub fn option(mut self, value: V, label: impl Into<crate::rx::Text>) -> Self {
        self.entries.push(RadioEntry::Option { value, label: label.into(), description: None });
        self
    }
    /// A radio with an accessible description of this option.
    pub fn option_with_description(mut self, value: V, label: impl Into<crate::rx::Text>, description: impl Into<crate::rx::Text>) -> Self {
        self.entries.push(RadioEntry::Option { value, label: label.into(), description: Some(description.into()) });
        self
    }
    /// Inserts another view among the options. Its controls have their
    /// own Tab stops and radio arrow navigation passes over them.
    pub fn child(mut self, view: impl IntoView<'b>) -> Self {
        self.entries.push(RadioEntry::Child(view.into_view()));
        self
    }
    /// Options side by side.
    pub fn horizontal(mut self) -> Self { self.vertical = false; self }
    /// Options stacked (the default).
    pub fn vertical(mut self) -> Self { self.vertical = true; self }
    /// Options shown, dimmed, but not choosable while `f` holds for their
    /// value: a press does nothing, and the arrows pass over them.
    pub fn disabled_options(mut self, f: impl Fn(&V) -> bool + 'b) -> Self { self.disabled_options = Some(Box::new(f)); self }
    /// Shown but not changed while `f` holds: read as read-only; a press
    /// does nothing, and the arrows move focus without choosing.
    pub fn read_only(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.read_only = Some(super::Prop::Rule(Box::new(f))); self }
    /// Read as needing a choice (`aria-required`).
    pub fn required(mut self) -> Self { self.required = true; self }
    /// Read as wrong while `f` holds (`aria-invalid`).
    pub fn invalid(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.invalid = Some(super::Prop::Rule(Box::new(f))); self }
}

capabilities!([V: Clone + PartialEq + 'static] RadioGroup<V>, caps => );

impl<'b, V: Clone + PartialEq + 'static> crate::rx::Component<'b> for RadioGroup<'b, V> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        // Built in a scope: each radio's ref is a cell there.
        radio_group(cx, self)
    }
}

#[crate::view]
fn radio_group<'b, V: Clone + PartialEq + 'static>(cx: &mut Ui<'b>, g: RadioGroup<'b, V>) {
    use crate::looks::ChoicePart;
    let RadioGroup { caps, entries, value, vertical, disabled_options, disabled, read_only, required, invalid, description, size, id, style } = g;
    let size = crate::env::control_size(cx, size);
    let value = cx.place(value);
    let get = move |cx: &Ctx<'b>| cx[value].clone();
    let set = move |cx: &mut Ui<'b>, v: V| cx[value] = Some(v);
    
    let (disabled, fixed) = (cx.disabled_flag(disabled), cx.read_only_flag(read_only));
    // Natively in a form, none chosen of a required group is wrong once
    // the form was submitted: said under it, and it holds the submit back.
    let (wrong, native) = choice_validity(cx, invalid, None, move |cx| required && get(cx).is_none());
    let missing = move |cx: &Ctx<'b>| native && wrong(cx) && required && get(cx).is_none();
    let set: &'b dyn Fn(&mut Ui<'b>, V) = cx.alloc(move |cx: &mut Ui<'b>, v: V| if !disabled.holds(cx) && !fixed.holds(cx) { set(cx, v) });
    let (row_look, circle, dot) = (kit::<crate::looks::Choice>(&ChoicePart::Row), kit::<crate::looks::Choice>(&ChoicePart::Circle), kit::<crate::looks::Choice>(&ChoicePart::Dot));
    let values: &'b [V] = cx.alloc(entries.iter().filter_map(|entry| match entry {
        RadioEntry::Option { value, .. } => Some(value.clone()),
        RadioEntry::Child(_) => None,
    }).collect::<Vec<V>>());
    let refs: Vec<_> = values.iter().map(|_| cx.node_ref()).collect();
    let refs: &'b [_] = cx.alloc(refs);
    // Which options can't be chosen.
    let blocked: &'b [bool] = cx.alloc(values.iter().map(|v| disabled_options.as_ref().is_some_and(|f| f(v))).collect::<Vec<bool>>());
    // The chosen index, or none: what every radio reads.
    let chosen = cx.derive(move |cx| get(cx).and_then(|v| values.iter().position(|x| *x == v)));
    let usable: &'b [bool] = cx.alloc(blocked.iter().map(|b| !b).collect::<Vec<bool>>());
    let typeahead: &'b core::cell::RefCell<crate::rx::collection::Typeahead<usize>> = cx.alloc(core::cell::RefCell::new(crate::rx::collection::Typeahead::new()));
    let orientation = if vertical { crate::a11y::Orientation::Vertical } else { crate::a11y::Orientation::Horizontal };
    let mut group = div().role(Role::RadioGroup).aria_orientation(orientation).gap_3()
        .state(State::ReadOnly, move |cx| fixed.holds(cx))
        .state(State::Invalid, wrong)
        .on(crate::rx::KeyDown, move |cx, event| {
            if disabled.holds(cx) { return; }
            // Every arrow moves, round past the ends (a native radio
            // group's keys), from the radio focus is on.
            let Some(here) = refs.iter().position(|r| cx[*r].is_some_and(|el| el.is_focused())) else { return; };
            let rtl = super::rtl_here();
            let delegate = crate::rx::collection::LinearDelegate::new(usable).orientation(orientation).rtl(rtl);
            let options = crate::rx::collection::KeyOptions::stops(true, false, rtl);
            let Some((key, modifiers)) = super::stop_key(event) else { return };
            // Home and End are not a radio group's.
            if matches!(key, crate::events::Key::Home | crate::events::Key::End) { return; }
            let outcome = crate::rx::collection::on_stop_key(key, modifiers, &delegate, Some(here), &mut typeahead.borrow_mut(), crate::tasks::now(), &options);
            let Some(next) = outcome.focus else { return };
            set(cx, values[next].clone());
            // Focus moves with the choice, as a native radio group's does.
            if let Some(el) = cx[refs[next]] { el.focus(); }
            event.stop_propagation();
        });
    group.semantics_part().declared.roving_radios = true;
    group = if vertical { group.flex_col() } else { group.flex_row() };
    let mut next_index = 0;
    let mut first = true;
    for entry in entries {
        let (text, description) = match entry {
            RadioEntry::Option { label, description, .. } => (label, description),
            RadioEntry::Child(view) => {
                group = group.child(view);
                first = true;
                continue;
            }
        };
        let index = next_index;
        next_index += 1;
        let (circle_on, dot, off_look) = (circle.selected.clone(), dot.clone(), row_look.disabled.clone());
        let off = blocked[index];
        let first_open = first && !off;
        if first_open { first = false; }
        let radio = div().part(crate::name::Part::Item(index as u32)).role(Role::Radio).focusable().cursor_pointer().look(&row_look)
            .node_ref(refs[index])
            .tab_stop(move |cx| !off && !disabled.holds(cx) && cx[chosen].map_or(first_open, |chosen| chosen == index))
            .state(State::Disabled, move |cx| off || disabled.holds(cx))
            .state(State::Checked, move |cx| cx[chosen] == Some(index))
            .on(crate::rx::Click, move |cx, _| if !off { set(cx, values[index].clone()) })
            .child(sized::maybe(div().look(&circle), size, sized::indicator)
                .style_with(move |cx, s| { let mut s = s; if cx[chosen] == Some(index) { s.refine(&circle_on) } s })
                .child(crate::rx::show(move |cx| cx[chosen] == Some(index)).then(move |_| div().look(&dot).into())))
            .child(sized::maybe(div().text_sm(), size, sized::text).child(text.element()));
        let mut radio = sized::maybe(radio, size, sized::row);
        if let Some(description) = description { radio = radio.aria_description(description); }
        if off { radio = radio.style_with(move |_, s| { let mut s = s; s.refine(&off_look); s }); }
        group = group.child(radio);
    }
    if required { group = group.state(State::Required, |_| true); }
    if native { group = group.blocks_submit(); }
    let under = description.as_ref().map(|d| div().text_xs().text_color(crate::theme::colors().muted_foreground).child(d.element()));
    // Read after its name: its description, then what is wrong.
    let described = description.clone();
    group = group.aria_description_with(move |cx| crate::rx::text_input::joined(described.as_ref(), missing(cx).then(|| crate::rx::Text::from(crate::strings::KitMessage::ChooseAnOption)).as_ref()));
    group.take_app_style(&style);
    group = caps.apply(group);
    group.id = id;
    let group = with_description(group, under);
    if !native { return group; }
    let error = crate::rx::show(missing).then(|_| div().role(Role::Text).live().text_xs().text_color(crate::theme::colors().danger).child(crate::rx::label(crate::strings::KitMessage::ChooseAnOption)).into());
    crate::rx::column().gap_1().child(group).child(error)
}

/// One radio, after the kit's `Radio`: checked while `checked` holds,
/// calling `on_click` when chosen. Several of one choice go in a
/// [`RadioGroup`], which also moves between them with the arrows.
pub struct Radio<'b> {
    caps: crate::rx::Capabilities<'b>,
    checked: RadioState<'b>,
    change: Option<super::Change<'b, bool>>,
    on_click: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    label: Option<crate::rx::Text>,
    accessibility_label: Option<super::Prop<'b, crate::rx::Text>>,
    disabled: Option<super::Prop<'b, bool>>,
    size: Option<Size>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

enum RadioState<'b> {
    Rule(Rule<'b, bool>),
    Value(super::Binding<'b, bool>),
}

impl Styled for Radio<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Radio<'b> {
    /// A radio that shows checked while `checked` holds.
    pub fn new(checked: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self {
        Self::from_state(RadioState::Rule(Box::new(checked)))
    }
    /// A standalone radio with its own initial state or a writable place.
    /// Use `new` for a read-only checked rule and `RadioGroup` for a choice.
    pub fn bound(checked: impl super::IntoBinding<'b, bool>) -> Self {
        Self::from_state(RadioState::Value(checked.into_binding()))
    }
    fn from_state(checked: RadioState<'b>) -> Self {
        Radio { caps: Default::default(), checked, change: None, on_click: None, label: None, accessibility_label: None, disabled: None, size: None, id: None, style: StyleRefinement::default() } }
    /// What assistive technology reads, instead of the visible label.
    pub fn accessibility_label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.accessibility_label = Some(super::Prop::Const(text.into())); self }
    /// What assistive technology reads, following cells: a row's control
    /// named after its record (`move |cx| Msg::MarkDone { title: cx[t.title].clone() }`).
    pub fn accessibility_label_with<W: Into<crate::rx::Text>>(mut self, name: impl Fn(&Ctx<'b>) -> W + 'b) -> Self { self.accessibility_label = Some(super::Prop::Rule(Box::new(move |cx| name(cx).into()))); self }
    /// Runs `f` when chosen (a click on a radio already checked does nothing).
    pub fn on_click(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.on_click = Some(Box::new(f)); self }
}

capabilities!(Radio, caps => Focusable, Pressable);

impl<'b> crate::rx::Component<'b> for Radio<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let Radio { mut caps, checked, change, on_click, label: text, accessibility_label, disabled, size, id, style } = self;
        let size = crate::env::control_size(cx, size);
        use crate::looks::ChoicePart;
        let (on, value) = match checked {
            RadioState::Rule(rule) => (cx.derive(rule), None),
            RadioState::Value(model) => {
                let value = cx.place(model);
                (cx.derive(move |cx| cx[value]), Some(value))
            }
        };
        let disabled = cx.disabled_flag(disabled);
        let (row_look, circle, dot) = (kit::<crate::looks::Choice>(&ChoicePart::Row), kit::<crate::looks::Choice>(&ChoicePart::Circle), kit::<crate::looks::Choice>(&ChoicePart::Dot));
        let circle_on = circle.selected.clone();
        let mut root = div().role(Role::Radio).focusable().cursor_pointer().look(&row_look)
            .state(State::Checked, move |cx| cx[on])
            .state(State::Disabled, move |cx| disabled.holds(cx))
            .child(sized::maybe(div().look(&circle), size, sized::indicator)
                .style_with(move |cx, s| { let mut s = s; if cx[on] { s.refine(&circle_on) } s })
                .child(crate::rx::show(move |cx| cx[on]).then(move |_| div().look(&dot).into())));
        // Choosing the chosen one, or a disabled one, does nothing.
        let press = caps.take_press();
        if value.is_some() || change.is_some() || on_click.is_some() || press.is_some() {
            root = root.on(crate::rx::Click, move |cx, _| if !disabled.holds(cx) && !cx[on] {
                if let Some(value) = value { cx[value] = true; }
                if let Some(f) = &change { f(cx, &true); }
                if let Some(f) = &on_click { f(cx); }
                if let Some(f) = &press { f(cx); }
            });
        }
        if let Some(text) = &text { root = root.child(sized::maybe(div().text_sm(), size, sized::text).child(text.element())); }
        if let Some(name) = accessibility_label { root = root.aria_name(name); }
        let mut root = sized::maybe(root, size, sized::row);
        root.take_app_style(&style);
        root.id = id;
        caps.apply_when(root, move |cx| !disabled.holds(cx) && !cx[on])
    }
}

/// A value between `min` and `max`, in steps, bound to a cell, after the
/// kit's `Slider`: dragged, clicked, or moved with the arrows, Home and End.
pub struct Slider<'b> {
    caps: crate::rx::Capabilities<'b>,
    value: super::Binding<'b, f32>,
    min: f32,
    max: f32,
    step: f32,
    orientation: crate::a11y::Orientation,
    /// Its value shown beside it.
    show_value: bool,
    format_value: Option<Box<dyn Fn(f32) -> crate::rx::Text + 'b>>,
    value_input: Option<SliderInputFormat>,
    on_change_end: Option<Box<dyn Fn(&mut Ui<'b>, f32) + 'b>>,
    color_track: Option<(Bound<'b, crate::style::Hsla>, super::ColorChannel)>,
    disabled: Option<super::Prop<'b, bool>>,
    thumb_disabled: Option<super::Prop<'b, bool>>,
    /// What assistive technology calls it.
    name: Option<crate::rx::Text>,
    label_source: Option<crate::rx::Input<'b, Option<crate::view::ElementRef>>>,
    caption: Option<crate::rx::Text>,
    node_ref: Option<crate::rx::Input<'b, Option<crate::view::ElementRef>>>,
    size: Option<Size>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SliderInputFormat { Number, Percentage }

impl Styled for Slider<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Slider<'b> {
    /// A slider over `value`, from 0 to 100 in steps of 1.
    pub fn new(value: impl super::IntoBinding<'b, f32>) -> Self {
        Slider { caps: Default::default(), value: value.into_binding(), min: 0.0, max: 100.0, step: 1.0, orientation: crate::a11y::Orientation::Horizontal, show_value: false,
            format_value: None, value_input: None, on_change_end: None, color_track: None, disabled: None, thumb_disabled: None, name: None, label_source: None, caption: None,
            node_ref: None, size: None, id: None, style: StyleRefinement::default() }
    }
    /// From `min` to `max`.
    pub fn range(mut self, min: f32, max: f32) -> Self { self.min = min; self.max = max; self }
    /// Its lowest value (0 by default).
    pub fn min(mut self, min: f32) -> Self { self.min = min; self }
    /// Its highest value (100 by default).
    pub fn max(mut self, max: f32) -> Self { self.max = max; self }
    /// How far one step moves it (1 by default).
    pub fn step(mut self, step: f32) -> Self { self.step = step; self }
    /// Which way its track runs. Vertical sliders increase from bottom to top.
    pub fn orientation(mut self, orientation: crate::a11y::Orientation) -> Self { self.orientation = orientation; self }
    /// Its value shown beside it, with as many decimals as its step has.
    pub fn show_value(mut self) -> Self { self.show_value = true; self }
    /// Formats the announced value and the optional visible readout.
    pub fn format_value<T: Into<crate::rx::Text>>(mut self, format: impl Fn(f32) -> T + 'b) -> Self {
        self.format_value = Some(Box::new(move |value| format(value).into()));
        self
    }
    /// Adds a number field that edits the same value and inherits the
    /// slider's label and disabled state.
    pub fn value_input(mut self) -> Self { self.value_input = Some(SliderInputFormat::Number); self }
    /// Adds a linked number field using percentages: a value of 0.3 shows as 30%.
    pub fn percentage_value_input(mut self) -> Self { self.value_input = Some(SliderInputFormat::Percentage); self }
    /// Called after a pointer drag, keyboard step, or linked field edit changes the value.
    pub fn on_change_end(mut self, f: impl Fn(&mut Ui<'b>, f32) + 'b) -> Self {
        self.on_change_end = Some(Box::new(f));
        self
    }
    /// Disables the thumb and its linked value field while the rule holds.
    pub fn thumb_disabled(mut self, disabled: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self {
        self.thumb_disabled = Some(super::Prop::Rule(Box::new(disabled)));
        self
    }
    pub(super) fn color_track(mut self, color: Bound<'b, crate::style::Hsla>, channel: super::ColorChannel) -> Self {
        self.color_track = Some((color, channel));
        self
    }
    /// What assistive technology calls it: a slider shows no words of its
    /// own, so one without a name is read as just "slider".
    pub fn accessibility_label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.name = Some(text.into()); self }
    /// Names the slider from a visible element, for example a shared caption.
    pub fn labelled_by_ref(mut self, slot: crate::rx::Input<'b, Option<crate::view::ElementRef>>) -> Self { self.label_source = Some(slot); self }
    /// Shows a label above the track. It names the slider unless an
    /// explicit accessible name is supplied, and pressing it focuses the slider.
    pub fn visible_label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.caption = Some(text.into()); self }
    /// References the focusable slider, for example from a visible [`Label`].
    pub fn node_ref<'a: 'b>(mut self, slot: crate::rx::Input<'a, Option<crate::view::ElementRef>>) -> Self {
        self.node_ref = Some(slot.within());
        self
    }
}

capabilities!(Slider, caps => Focusable);

impl<'b> crate::rx::Component<'b> for Slider<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let Slider { caps, value, min, max, step, orientation, show_value, format_value, value_input, on_change_end, color_track, disabled, thumb_disabled,
            name, label_source, caption, node_ref, size, id, style } = self;
        let size = crate::env::control_size(cx, size);
        let caption_ref = caption.as_ref().map(|_| cx.node_ref());
        let node_ref = node_ref.or_else(|| caption_ref.map(|_| cx.node_ref()));
        let label_source = label_source.or(if name.is_none() { caption_ref } else { None });
        let format_value = format_value.map(|format| &**cx.alloc(format));
        let on_change_end = on_change_end.map(|f| &**cx.alloc(f));
        let bound = cx.place(value);
        let get = move |cx: &Ctx<'b>| snap(cx[bound], min, max, step);

        use crate::components::slider::{decimals, key_value, page_step, snap, value_at};
        use crate::looks::SliderPart;
        let (value, disabled) = (cx.derive(get), cx.disabled_flag(disabled));
        let thumb_disabled = cx.flag(thumb_disabled);
        let is_disabled = move |cx: &Ctx<'b>| disabled.holds(cx) || thumb_disabled.holds(cx);
        // The value as a share of the track, 0 to 1.
        let share = cx.derive(move |cx| { let span = max - min; if span == 0.0 { 0.0 } else { ((cx[value] - min) / span).clamp(0.0, 1.0) } });
        // Every way in goes through `put`, which snaps, and does nothing while disabled.
        let put = move |cx: &mut Ui<'b>, v: f32| {
            if is_disabled(cx) { return None; }
            let next = snap(v, min, max, step);
            let previous = cx[bound];
            // A user edit writes the snapped value even when the thumb was already there.
            if previous != next { cx[bound] = next; }
            (snap(previous, min, max, step) != next).then_some(next)
        };
        let commit = move |cx: &mut Ui<'b>, v: f32| {
            if let Some(next) = put(cx, v) && let Some(f) = on_change_end { f(cx, next); }
        };
        let look = |part| kit::<crate::looks::Slider>(&part);
        let vertical = orientation == crate::a11y::Orientation::Vertical;
        let at = move |event: &crate::events::PointerEvent| {
            if vertical {
                if event.bounds.height > 0.0 { 1.0 - event.local.1 / event.bounds.height } else { 0.0 }
            } else if event.bounds.width > 0.0 { event.local.0 / event.bounds.width } else { 0.0 }
        };
        // Whether the thumb is held: from a press to its release (or a
        // move with no button held, the release having gone elsewhere).
        // The thumb shows it, so a press that leaves the value alone
        // still changes what is on screen.
        let dragging = cx.input(None::<f32>);
        let end_drag = move |cx: &mut Ui<'b>| {
            let current = get(cx);
            if let Some(start) = cx[dragging].take()
                && let Some(f) = on_change_end
                && current != start
            {
                f(cx, current);
            }
        };
        let increment = if step > 0.0 { step } else { (max - min) / 100.0 };
        let page = page_step(max - min, increment);
        let root = div().role(Role::Slider).focusable().look(&look(SliderPart::Root))
            .allows_touch_pan()
            .aria_orientation(orientation).aria_value_step(step)
            .when(State::FocusVisible, |s| s.outline(2.0, crate::theme::colors().ring))
            .state(State::Disabled, is_disabled)
            .tab_stop(move |cx| !is_disabled(cx))
            .style_with(move |cx, s| if is_disabled(cx) { s.opacity(0.5) } else { s })
            .aria_value(move |cx| Some([cx[value], min, max]))
            .on(crate::rx::MouseDown(crate::events::MouseButton::Left), move |cx, e| {
                if is_disabled(cx) { return; }
                if e.touch { crate::events::keep_touch(); }
                cx[dragging] = Some(get(cx));
                put(cx, value_at(at(e), min, max, step));
            })
            .on(crate::rx::DragCancel, move |cx, _| cx[dragging] = None)
            .on(crate::rx::MouseUp(crate::events::MouseButton::Left), move |cx, _| end_drag(cx))
            .on(crate::rx::MouseMove, move |cx, e| {
                if e.pressed && cx[dragging].is_some() { put(cx, value_at(at(e), min, max, step)); }
                else { end_drag(cx); }
            })
            .on(crate::rx::KeyDown, move |cx, event| {
                let Some(next) = key_value(event.key, event.kit_action(), get(cx), (min, max), increment, page) else { return; };
                commit(cx, next);
                event.stop_propagation();
            })
            .child({
                let track = div().look(&look(SliderPart::Track));
                let fill = div().look(&look(SliderPart::Fill));
                if let Some((color, channel)) = color_track {
                    let track = if vertical { track.w_1p5().h_full() } else { track };
                    track.style_with(move |cx, s| {
                        let angle = if vertical { 0.0 } else { 90.0 };
                        let color = cx[color];
                        let spectrum = if channel == super::ColorChannel::Hue {
                            crate::style::Hsla { s: 1.0, l: 0.5, a: 1.0, ..color }
                        } else { color };
                        s.bg(crate::style::Fill::Linear(angle, channel.gradient(spectrum)))
                    })
                } else if vertical {
                    track.w_1p5().h_full().flex_col().justify_end().child(fill.w_full().style_with(move |cx, s| s.h(crate::style::relative(cx[share]))))
                } else {
                    track.child(fill.style_with(move |cx, s| s.w(crate::style::relative(cx[share]))))
                }
            });
        // The thumb, centered on the value along the track's middle.
        // Centered by layout (not a transform: an element with one
        // makes the window's first one repaint the whole canvas).
        let mut root = if vertical {
            sized::maybe(root.w_5().h_32().flex_col().items_center(), size, |r, size| r.w(crate::style::px(size.height())))
        } else { sized::maybe(root, size, |r, size| r.h(crate::style::px(size.height()))) };
        // Its pressed look while dragged, held or not over it.
        let thumb_look = look(SliderPart::Thumb);
        let held = thumb_look.active.clone();
        let thumb = div().look(&crate::recipe::Look { active: StyleRefinement::default(), ..thumb_look })
            .state(State::Dragging, move |cx| cx[dragging].is_some())
            .when(State::Dragging, move |mut s| {
                s.refine(&held);
                s.outline(2.0, crate::theme::colors().ring).shadow_md()
            });
        let thumb = if let Some((color, channel)) = color_track {
            if format_value.is_none() {
                root = root.aria_value_text(move |cx| crate::rx::Text::data(channel.display(cx[value])));
            }
            thumb.style_with(move |cx, s| s.bg(crate::style::Rgba::from(cx[color])))
        } else { thumb };
        let percentage = value_input == Some(SliderInputFormat::Percentage);
        let decimals = decimals(if percentage { step * 100.0 } else { step });
        let default_format = move |v: f32| crate::rx::Text::data(if percentage {
            number_display(Some(f64::from(v)), decimals as u8, true, true)
        } else { alloc::format!("{:.*}", decimals, v) });
        if let Some(format) = format_value { root = root.aria_value_text(move |cx| format(cx[value])); }
        else if percentage { root = root.aria_value_text(move |cx| default_format(cx[value])); }
        let thumb = sized::maybe(thumb, size, sized::indicator)
            .place(crate::rx::At::overlay_with(move |cx, at| {
                if vertical { at.left(crate::style::relative(0.5)).top(crate::style::relative(1.0 - cx[share])) }
                else { at.left(crate::style::relative(cx[share])).top(crate::style::relative(0.5)) }
            }));
        root = root.child(thumb.place(crate::rx::At::overlay(|at| at.translate_center_x().translate_center_y())));
        if let Some(name) = &name { root = root.aria_label(name.clone()); }
        if let Some(source) = label_source { root = root.aria_labelled_by_ref(source); }
        if let Some(slot) = node_ref { root = root.node_ref(slot); }
        root.id = id;
        root = caps.apply(root);
        if show_value {
            // The value beside it: shown, not read (the slider reads it).
            root = crate::rx::row().items_center().gap_3()
                .child(if vertical { root.flex_none() } else { root.flex_1().min_w(crate::style::px(0.0)) })
                .child(div().role(Role::Presentation).flex_none().text_sm().font_medium().tabular_nums()
                    .child(crate::rx::text(move |cx| format_value.map_or_else(
                        || default_format(cx[value]),
                        |format| format(cx[value]),
                    ))));
        }
        if value_input.is_some() {
            let mut input = NumberInput::linked(get, commit).fraction_digits(decimals as u8).disabled(is_disabled);
            if percentage || on_change_end.is_some() { input = input.slider_input(f64::from(increment), percentage); }
            if let Some(name) = name { input = input.label(name); }
            if let Some(source) = label_source { input = input.labelled_by_ref(source); }
            root = crate::rx::column().gap_2().child(root).child(input);
        }
        if let (Some(caption), Some(caption_ref), Some(slot)) = (caption, caption_ref, node_ref) {
            let label = super::Label::new(caption).for_control(slot);
            root = crate::rx::column().gap_1p5().role(Role::Group).aria_labelled_by_ref(caption_ref)
                .child(div().role(Role::Text).node_ref(caption_ref).child(label)).child(root);
        }
        root.take_app_style(&style);
        root
    }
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

/// A dropdown for choosing items from a [`Listbox`](super::Listbox).
/// Use [`Combobox`](super::Combobox) for an editable query in the trigger.
///
/// * Bind `Option<T>` for a single choice. Picking a row closes the list.
/// * Bind `Vec<T>` for multiple choices. Picking a row toggles a tag and
///   leaves the list open. [`close_on_select`](Self::close_on_select)
///   overrides the default in either mode.
///
/// The trigger exposes [`Role::Combobox`](crate::a11y::Role::Combobox).
/// Use [`accessibility_label`](Self::accessibility_label) to name the
/// trigger and [`label_by`](Self::label_by) to format each choice. Tests
/// open it with `app.combobox(name).click()` and pick a row with
/// `app.control(Role::Option, item).click()`.
///
/// The default trigger prefers 180 logical pixels. Use `.width(120.)`
/// for a compact field, `.w_full()` to follow the parent, or set an
/// explicit minimum when the trigger must stay wide.
///
/// Down and Up open the list at the chosen option, or at the first and
/// last options respectively if there is no choice. Arrows, Home, End
/// and the pointer move among enabled options. Type a prefix to find an
/// option or repeat a letter to cycle matches. With a closed single-choice
/// trigger, typing selects the match. Escape, Tab or a press outside closes
/// the list.
#[doc(alias = "Dropdown")]
pub struct Select<'b, T: 'static, V: Choice<Item = T> = Option<T>> {
    caps: crate::rx::Capabilities<'b>,
    value: super::Binding<'b, V>,
    items: Rule<'b, Vec<T>>,
    fallback: Option<Rule<'b, T>>,
    /// An item's text: its `Display`, or `label_with`'s.
    label: Box<dyn Fn(&Ctx<'b>, &T) -> crate::rx::Text + 'b>,
    disabled_items: Option<Box<dyn Fn(&T) -> bool + 'b>>,
    placeholder: crate::rx::Text,
    /// The name assistive technology reads; else the placeholder.
    accessibility_label: Option<super::Prop<'b, crate::rx::Text>>,
    /// A field above the options that filters them.
    searchable: bool,
    isolate_accessibility: bool,
    /// Whether its list is open, and its search text: the app's when bound.
    open: Option<super::Binding<'b, bool>>,
    query: Option<super::Binding<'b, String>>,
    disabled: Option<super::Prop<'b, bool>>,
    /// A button in the trigger that clears the choice.
    clearable: bool,
    /// Whether choosing closes the list: by default one item does, several
    /// do not.
    close_on_select: Option<bool>,
    press_up: Option<bool>,
    /// With no items, it opens on its empty state; else it does not open.
    allows_empty: bool,
    /// Its trigger takes focus as it shows.
    auto_focus: bool,
    /// A choice is needed before a native form will submit.
    required: bool,
    /// The app's slot for its trigger (a label's control).
    node_ref: Option<crate::rx::Input<'b, Option<crate::view::ElementRef>>>,
    size: Option<Size>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
    /// This instance's part styles, over the recipe's, in order.
    parts: Vec<(crate::looks::SelectPart, Box<dyn Fn(crate::recipe::Look) -> crate::recipe::Look + 'b>)>,
}

impl<'b, T: Clone + PartialEq + 'static> Select<'b, T> {
    /// Present the default while the source is empty, without writing
    /// it back. A missing default in the item set shows the placeholder.
    pub fn fallback(self, default: impl Fn() -> T + 'b) -> Self {
        self.fallback_with(move |_| default())
    }
    /// A reactive fallback, such as the host language. Explicit selection
    /// stops tracking this rule. Clearing the choice follows it again.
    pub fn fallback_with(mut self, default: impl Fn(&Ctx<'b>) -> T + 'b) -> Self {
        self.fallback = Some(Box::new(default));
        self
    }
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
        Select { caps: Default::default(), value: value.into_binding(), fallback: None, items: Box::new(|_: &Ctx<'b>| Vec::new()), label: Box::new(move |cx, item| label(cx, item).into()), disabled_items: None, placeholder: crate::rx::Text::from(crate::strings::KitMessage::Select), accessibility_label: None, searchable: false, isolate_accessibility: false, open: None, query: None, disabled: None, clearable: false, close_on_select: None, press_up: None, allows_empty: false, auto_focus: false, required: false, node_ref: None, size: None, id: None, style: StyleRefinement::default(), parts: Vec::new() }
    }
    /// A button in the trigger, while something is chosen, that clears it;
    /// Backspace or Delete on the focused trigger clear it too.
    pub fn clearable(mut self) -> Self { self.clearable = true; self }
    /// Whether choosing an item closes the list (React Aria's
    /// `shouldCloseOnSelect`): by default when one item is chosen, not
    /// several.
    pub fn close_on_select(mut self, close: bool) -> Self { self.close_on_select = Some(close); self }
    /// By default a choice that closes the popup commits on release, so a
    /// layout change cannot move the option away from the pointer.
    pub fn select_on_press_up(mut self, on: bool) -> Self { self.press_up = Some(on); self }
    /// With no items it still opens, on its empty state (`No options`);
    /// else it does not open (React Aria's `allowsEmptyCollection`).
    pub fn allows_empty(mut self) -> Self { self.allows_empty = true; self }
    /// Its trigger takes focus as it shows.
    pub fn auto_focus(mut self) -> Self { self.auto_focus = true; self }
    /// Require at least one choice and show a validation error when missing.
    pub fn required(mut self) -> Self { self.required = true; self }
    /// The app's slot for its trigger: what a [`Label`](super::Label)'s
    /// `for_control` names.
    pub fn node_ref(mut self, slot: crate::rx::Input<'b, Option<crate::view::ElementRef>>) -> Self { self.node_ref = Some(slot); self }
    /// Use a label function independent of the UI context.
    pub fn label_by<L: Into<crate::rx::Text>>(self, label: impl Fn(&T) -> L + 'b) -> Self {
        self.label_with(move |_, value| label(value))
    }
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
    /// Expose the trigger and choices to assistive technology while the list is open.
    /// Page controls outside the popup remain available to pointer input.
    pub fn isolate_accessibility(mut self) -> Self { self.isolate_accessibility = true; self }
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

capabilities!([T: Clone + PartialEq + 'static, V: Choice<Item = T>] Select<T, V>, caps => Focusable);

impl<'b, T: Clone + PartialEq + 'static, V: Choice<Item = T>> crate::rx::Component<'b> for Select<'b, T, V> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        select(cx, self)
    }
}

#[crate::view]
fn select<'b, T: Clone + PartialEq + 'static, V: Choice<Item = T>>(cx: &mut Ui<'b>, s: Select<'b, T, V>) {
    use crate::looks::{ListPart, SelectPart};
    let Select { caps, value, fallback, items, label: name, disabled_items, placeholder, accessibility_label, searchable, isolate_accessibility, open, query: bound_query, disabled, clearable, close_on_select, press_up, allows_empty, auto_focus, required, node_ref, size, id, style, parts } = s;
    let size = crate::env::control_size(cx, size);
    let value = cx.place(value);
    let items = cx.derive(items);
    let disabled = cx.disabled_flag(disabled);
    let has_fallback = fallback.is_some();
    let chosen = if let Some(default) = fallback {
        cx.derive(move |cx| {
            let mut choice = cx[value].clone();
            if choice.chosen().is_empty() {
                let item = default(cx);
                if cx[items].contains(&item) { choice.pick(item); }
            }
            choice
        })
    } else {
        cx.derive(move |cx| cx[value].clone())
    };
    let name: &'b dyn Fn(&Ctx<'b>, &T) -> crate::rx::Text = cx.alloc(name);
    let usable: &'b dyn Fn(&T) -> bool = match disabled_items { Some(f) => cx.alloc(move |item: &T| !f(item)), None => &|_: &T| true };
    let open = cx.bound_or(open, false);
    // The app's search text, if it bound one; else each opening starts empty.
    let bound_query: Option<super::Bound<'b, String>> = bound_query.map(|q| cx.place(q));
    let dismissed_by = cx.input(None::<u64>);
    let anchor = match node_ref { Some(slot) => slot, None => cx.node_ref() };
    let list_ref = cx.node_ref();
    let error_ref = required.then(|| cx.node_ref());
    let form = form_here();
    let native = form.is_some() && crate::env::validation_here() == crate::env::ValidationBehavior::Native;
    let shows_error = shows_now(form, native);
    let closes = close_on_select.unwrap_or(!V::MANY);
    let press_up = press_up.unwrap_or(closes);
    // A valid option under press gives immediate feedback. The application
    // sees a change only on commit. A cancelled press restores the error.
    let preview = (required && press_up).then(|| super::PressFlag::new(cx));
    let invalid = move |cx: &Ctx<'b>| !disabled.holds(cx) && shows_error(cx)
        && cx[chosen].chosen().is_empty() && !preview.is_some_and(|p| cx[p.active]);
    let this = cx.this();
    if auto_focus {
        cx.effect(move |cx| cx[anchor].is_some(), move |cx, shown| if shown && let Some(el) = cx[anchor] { el.focus(); });
    }
    // Which option takes focus as the list opens: Down's first, Up's last,
    // else the chosen one.
    let opened_at = cx.input(super::AutoFocus::Selected);
    // Closes the list once a choice has settled: the listbox's write
    // reaches the value before its scope goes.
    let close_later = cx.handler(move |cx, _: &()| if cx[open] { cx[open] = false });
    let typeahead: &'b core::cell::RefCell<crate::rx::collection::Typeahead<usize>> = cx.alloc(core::cell::RefCell::new(crate::rx::collection::Typeahead::new()));
    // A select disabled with its list open closes it: the open list would
    // still edit the value.
    cx.effect(move |cx| disabled.holds(cx), move |cx, off| if off && cx[open] { cx[open] = false; });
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
        // Nothing to choose: it does not open, unless it shows so.
        if cx[items].is_empty() && !allows_empty && !cx[open] { return; }
        let press = crate::events::current_press();
        if press.is_some() && cx[dismissed_by] == press { return; }
        let now = !cx[open];
        if now { cx[opened_at] = super::AutoFocus::Selected; }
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
        .aria_haspopup(crate::a11y::Popup::Listbox).aria_controls(list_ref)
        .state(State::Expanded, move |cx| cx[open])
        .state(State::Disabled, move |cx| disabled.holds(cx))
        .focusable().cursor_pointer().look(&trigger_look)
        .style_with(move |cx, s| if disabled.holds(cx) { s.opacity(0.5) } else { s })
        .on(crate::rx::Click, move |cx, _| (opener)(cx))
        .on(crate::rx::KeyDown, move |cx, event| {
            if disabled.holds(cx) { return; }
            use crate::events::Key;
            let bare = !event.modifiers.control && !event.modifiers.alt && !event.modifiers.platform;
            let now = crate::tasks::now();
            // A Space while a search is going is part of it.
            let searching = typeahead.borrow().is_active(now);
            let action = event.kit_action();
            let opens = matches!(action, Some(crate::keymap::KitAction::Down | crate::keymap::KitAction::Up)) || event.key == Key::Enter || (matches!(event.key, Key::Space | Key::Char(' ')) && !searching);
            if opens {
                if cx[items].is_empty() && !allows_empty { event.stop_propagation(); return; }
                if !cx[open] {
                    cx[opened_at] = match action {
                        Some(crate::keymap::KitAction::Down) => super::AutoFocus::First,
                        Some(crate::keymap::KitAction::Up) => super::AutoFocus::Last,
                        _ => super::AutoFocus::Selected,
                    };
                    cx[open] = true;
                }
                event.stop_propagation();
                return;
            }
            // A clearable select clears from its trigger: Backspace or
            // Delete do what its clear button does.
            if clearable && matches!(event.key, Key::Backspace | Key::Delete) && !cx[value].chosen().is_empty() {
                cx[value].clear();
                event.stop_propagation();
                return;
            }
            // Closed, Left and Right choose the item before or after the
            // chosen one (React Aria's `useSelect`): one item only.
            if !V::MANY && !cx[open] && bare && !event.modifiers.shift && matches!(event.key, Key::Left | Key::Right) {
                let all = cx[items].clone();
                let from = cx[chosen].chosen().first().and_then(|v| all.iter().position(|i| i == v));
                let next = match (from, event.key == Key::Right) {
                    (None, _) => all.iter().position(|i| usable(i)),
                    (Some(at), true) => (at + 1..all.len()).find(|&j| usable(&all[j])),
                    (Some(at), false) => (0..at).rev().find(|&j| usable(&all[j])),
                };
                if let Some(at) = next { cx[value].pick(all[at].clone()); }
                event.stop_propagation();
                return;
            }
            // Closed, typing chooses the option it finds (one item only:
            // several are chosen in the open list), React Aria's `useSelect`
            // typeahead.
            let typed = match event.key { Key::Char(c) if bare => Some(c), Key::Space if searching && bare => Some(' '), _ => None };
            if let Some(c) = typed && !V::MANY && !cx[open] {
                let all = cx[items].clone();
                let from = cx[chosen].chosen().first().and_then(|v| all.iter().position(|i| i == v));
                let usable_now: Vec<bool> = all.iter().map(|i| usable(i)).collect();
                let text = |i: usize| name(cx, &all[i]).words();
                let delegate = crate::rx::collection::LinearDelegate::new(&usable_now).text(&text);
                let (found, handled) = typeahead.borrow_mut().type_char(c, now, from.as_ref(), &delegate);
                if let Some(at) = found && !cx[value].has(&all[at]) {
                    let item = all[at].clone();
                    cx[value].pick(item);
                }
                if handled { event.stop_propagation(); }
            }
        })
        .child(if V::MANY {
            // Several: a tag for each, or the placeholder. A tag's words are
            // its own: other words are another tag.
            let tags = crate::rx::for_each(move |cx| cx[chosen].chosen().iter().map(|v| name(cx, v)).enumerate().collect::<Vec<_>>()).key(|(at, name)| (*at, name.words()))
                .row(move |row| super::Tag::new(row.cx.untracked(row.item).1.clone()).with_size(super::Size::XSmall).into());
            crate::rx::row().gap_1().flex_wrap().min_w_0()
                .child(tags)
                .child(crate::rx::show(move |cx| cx[chosen].chosen().is_empty()).then(move |_| div().look(&placeholder_look).child(shown_placeholder.clone().element()).into()))
        } else {
            div().min_w_0().text_no_wrap().overflow_hidden().text_ellipsis()
                .style_with(move |cx, s| { let mut s = s; if cx[chosen].chosen().is_empty() { s.refine(&placeholder_look.base) } s })
                .child(crate::rx::text(move |cx| cx[chosen].chosen().first().map_or_else(|| shown_placeholder.clone(), |v| name(cx, v))))
        }.flex_1())
        .child(crate::rx::show(move |cx| clearable && !cx[value].chosen().is_empty()).then(move |_| {
            div().look(&look(SelectPart::Chevron)).role(Role::Button).cursor_pointer().aria_label(crate::strings::KitMessage::Clear)
                .state(State::Disabled, move |cx| disabled.holds(crate::rx::outer(cx)))
                .not_focusable("Backspace or Delete on the select clears it")
                .on(crate::rx::Click, move |cx, event| {
                    if !disabled.holds(crate::rx::outer(cx)) { cx[value].clear(); }
                    event.stop_propagation();
                })
                .child(crate::rx::icon(crate::components::IconName::Close)).into()
        }))
        .child(div().look(&look(SelectPart::Chevron)).child(crate::rx::icon(crate::components::IconName::ChevronsUpDown)));
    // Several chosen wrap their tags: at least the size's height.
    let mut trigger = if V::MANY { sized::maybe(trigger, size, |t, size| sized::text(t.min_h(crate::style::px(size.height())).h_auto(), size)) } else { sized::maybe(trigger, size, sized::boxed) };
    if let Some(error_ref) = error_ref {
        trigger = trigger.state(State::Required, |_| true).state(State::Invalid, invalid).aria_described_by_ref(error_ref);
        if native { trigger = trigger.blocks_submit(); }
    }
    trigger = caps.apply(trigger);
    trigger.id = id;
    trigger.take_app_style(&style);
    let select = crate::rx::row().child(trigger).child(crate::rx::show(move |cx| cx[open] && !disabled.holds(cx)).then(move |crate::rx::Row { cx, .. }| {
        use crate::rx::collection::{Escape, Mode, Picked};
        let option_look = restyle(SelectPart::Option, kit::<crate::looks::List>(&ListPart::Option));
        // The items as the list opened, by their place; the query narrows
        // which show.
        let all = cx[items].clone();
        let all: &[T] = cx.alloc(all);
        let query: super::Bound<'_, String> = match bound_query { Some(q) => &*cx.alloc(crate::rx::Outer(q)), None => { let c = cx.input(String::new()); &*cx.alloc(c) } };
        let width = cx[anchor].map_or(180.0, |el| el.bounds().width);
        let at = cx[opened_at];
        // The listbox's selection is the places of the chosen items; a
        // change to it changes the app's value (one item replaced, or
        // several added and removed in the order chosen).
        let mut listbox = super::Listbox::popup(list_ref.within(), move |cx, &i: &usize| name(crate::rx::outer(cx), &all[i]))
            .items(0..all.len())
            .select_on_press_up(press_up)
            .selection::<Picked<usize>>(super::Binding::split(
                move |cx| -> Picked<usize> { (0..all.len()).filter(|&i| cx[chosen].has(&all[i])).collect() },
                move |cx, picked: Picked<usize>| {
                    // Select All denotes every enabled option. Materialize
                    // the same set that the listbox marks as selected.
                    let has = move |i: usize| picked.has(&i, |&i| usable(&all[i]));
                    crate::rx::enter(cx, this, move |cx| {
                        let mut v = cx[value].clone();
                        v.retain(|x| all.iter().position(|a| a == x).is_some_and(&has));
                        for (i, item) in all.iter().enumerate() { if has(i) && !v.has(item) { v.pick(item.clone()); } }
                        if cx[value] != v { cx[value] = v; }
                    });
                }))
            .mode(if V::MANY { Mode::Multiple } else { Mode::Single })
            .disabled(move |_, &i| !usable(&all[i]))
            .escape(Escape::Keep)
            .auto_focus(at)
            .wrap();
        if !V::MANY { listbox = listbox.disallow_empty(); }
        if searchable {
            // The query as typed, spaces too ("elder " is not "elder").
            listbox = listbox.search(query).follow_search()
                .matching(move |cx, &i, _| crate::intl::fold(&name(crate::rx::outer(cx), &all[i]).words()).contains(&crate::intl::fold(&cx[query])));
        }
        listbox.preview = preview.map(super::PressFlag::within);
        listbox.option_look = Some(option_look);
        listbox.inset = true;
        // One item chosen closes the list (the one chosen already too). The
        // fallback already shows as chosen, so pressing it changes nothing in
        // the listbox: it is made the app's explicit choice here.
        if closes || has_fallback {
            listbox.pressed = Some(Box::new(move |cx, &i| {
                if has_fallback && usable(&all[i]) {
                    crate::rx::enter(cx, this, move |cx| if cx[value].chosen().is_empty() && cx[chosen].has(&all[i]) { cx[value].pick(all[i].clone()); });
                }
                if closes { crate::rx::after_settle(close_later); }
            }));
        }
        if allows_empty { listbox = listbox.empty(crate::strings::KitMessage::NoOptions); }
        listbox.name = Some(match accessible {
            super::Prop::Const(text) => text.clone(),
            super::Prop::Rule(rule) => rule(crate::rx::outer(cx)),
        });
        let list = super::listbox::popup_surface(anchor.within(), width, dismissed_by.within(), move |cx| cx[open] = false).focus_scope()
            // Tab leaves the list, closing it.
            .on(crate::rx::KeyDown, move |cx, event| if matches!(event.kit_action(), Some(crate::keymap::KitAction::FocusNext | crate::keymap::KitAction::FocusPrevious)) {
                cx[open] = false;
                event.stop_propagation();
            })
            .child(listbox);
        let list = if isolate_accessibility { list.isolate_overlay_accessibility(crate::a11y::OverlayAccessibility::PanelAndTrigger) } else { list };
        crate::rx::portal(list)
    }));
    if let Some(error_ref) = error_ref {
        crate::rx::column().child(select).child(crate::rx::show(invalid).then_element(move |_| {
            div().role(Role::Text).live().text_sm().node_ref(error_ref.within())
                .text_color(crate::theme::colors().danger)
                .child(crate::rx::Text::from(crate::strings::KitMessage::ChooseAnOption).element())
        }))
    } else {
        select
    }
}

/// `el` named `name` for assistive technology, in `name`'s scope or one
/// inside it (a select's trigger, and the list it opens).
fn named<'c, 'b: 'c>(el: crate::rx::Element<'c>, name: &'b super::Prop<'b, crate::rx::Text>) -> crate::rx::Element<'c> {
    match name {
        super::Prop::Const(text) => el.aria_label(text.clone()),
        super::Prop::Rule(rule) => el.aria_label_with(move |cx| rule(crate::rx::outer(cx))),
    }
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
/// `on_change` reports the converted number as `Option<f64>`, empty as `None`.
/// Use `value.observed(f)` to receive the original numeric type.
pub struct NumberInput<'b> {
    caps: crate::rx::Capabilities<'b>,
    /// Resolves the value when it mounts: the value as the field shows it,
    /// and the write of what it reads.
    resolve: Box<dyn FnOnce(&mut Ui<'b>) -> NumberSource<'b> + 'b>,
    change: Option<super::Change<'b, Option<f64>>>,
    digits: u8,
    grouping: bool,
    stepper: Option<(f64, f64, f64)>,
    slider_step: Option<f64>,
    slider_focus: Option<SliderFieldNavigation<'b>>,
    label_includes_own: bool,
    percentage: bool,
    presentation: Option<NumberPresentation<'b>>,
    validate_step: bool,
    required: bool,
    format_value_text: Option<Box<dyn Fn(f64) -> String + 'b>>,
    disabled: Option<super::Prop<'b, bool>>,
    read_only: Option<super::Prop<'b, bool>>,
    placeholder: crate::rx::Text,
    error: Option<Rule<'b, Option<crate::rx::Text>>>,
    label: Option<crate::rx::Text>,
    label_source: Option<crate::rx::Input<'b, Option<crate::view::ElementRef>>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

type NumberSource<'b> = (Rule<'b, Option<f64>>, Box<dyn Fn(&mut Ui<'b>, Option<f64>) + 'b>);

enum NumberPresentation<'b> {
    Percent,
    Affixes { before: String, after: String },
    Custom(Box<dyn Fn(f64, &str) -> String + 'b>),
}

impl NumberPresentation<'_> {
    fn digits<'a>(presentation: Option<&Self>, text: &'a str, percentage: bool) -> &'a str {
        let text = text.trim();
        match presentation {
            Some(Self::Affixes { before, after }) => {
                let text = text.strip_prefix(before.as_str()).unwrap_or(text).trim_start();
                text.strip_suffix(after.as_str()).unwrap_or(text).trim_end()
            }
            _ if percentage => text.strip_suffix('%').unwrap_or(text).trim_end(),
            _ => text,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct SliderFieldFocus<'b> {
    field: crate::rx::Input<'b, Option<crate::view::ElementRef>>,
    entry_at_end: crate::rx::Input<'b, Option<bool>>,
    caret: crate::rx::Input<'b, usize>,
    anchor: crate::rx::Input<'b, usize>,
}

impl<'b> SliderFieldFocus<'b> {
    pub(super) fn new(cx: &mut Ui<'b>) -> Self {
        Self { field: cx.node_ref(), entry_at_end: cx.input(None), caret: cx.input(0), anchor: cx.input(0) }
    }
}

#[derive(Clone, Copy)]
struct SliderFieldNavigation<'b> {
    here: SliderFieldFocus<'b>,
    previous: Option<SliderFieldFocus<'b>>,
    next: Option<SliderFieldFocus<'b>>,
}

impl Styled for NumberInput<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> NumberInput<'b> {
    /// A number field over `value`: a number, or an `Option` of one, emptied as
    /// `None`.
    pub fn new<T: Numeric>(value: impl super::IntoBinding<'b, T>) -> Self {
        let model = value.into_binding();
        Self::resolving(move |cx| {
            let value = cx.place(model);
            let set = move |cx: &mut Ui<'b>, v: Option<f64>| if let Some(t) = T::from_f64(v) && cx[value] != t { cx[value] = t };
            (Box::new(move |cx: &Ctx<'b>| cx[value].to_f64()), Box::new(set))
        })
    }
    fn resolving(resolve: impl FnOnce(&mut Ui<'b>) -> NumberSource<'b> + 'b) -> Self {
        NumberInput { caps: Default::default(), resolve: Box::new(resolve), change: None, digits: 2, grouping: true, stepper: None, slider_step: None, slider_focus: None, label_includes_own: false, percentage: false, presentation: None, validate_step: false, required: false, format_value_text: None, disabled: None, read_only: None,
            placeholder: crate::rx::Text::default(), error: None, label: None, label_source: None, id: None, style: StyleRefinement::default() }
    }
    /// A bounded stepping field, read as an editable spinbutton.
    pub fn stepper(mut self, min: f64, max: f64, step: f64) -> Self {
        assert!(min.is_finite() && max.is_finite() && min <= max && step.is_finite() && step > 0.0 && min >= -(f32::MAX as f64) && max <= f32::MAX as f64, "invalid number field range");
        self.stepper = Some((min, max, step));
        self
    }
    pub(super) fn linked(get: impl Fn(&Ctx<'b>) -> f32 + 'b, set: impl Fn(&mut Ui<'b>, f32) + 'b) -> Self {
        Self::resolving(move |_| (
            Box::new(move |cx| Some(f64::from(get(cx)))),
            Box::new(move |cx, value| if let Some(value) = value { set(cx, value as f32); }),
        ))
    }
    pub(super) fn slider_input(mut self, step: f64, percentage: bool) -> Self {
        self.slider_step = Some(step.max(0.0));
        self.percentage = percentage;
        self
    }
    pub(super) fn slider_fields(mut self, here: SliderFieldFocus<'b>, previous: Option<SliderFieldFocus<'b>>, next: Option<SliderFieldFocus<'b>>) -> Self {
        self.slider_focus = Some(SliderFieldNavigation { here, previous, next });
        self
    }
    pub(super) fn labelled_by_ref_with_own(mut self, source: crate::rx::Input<'b, Option<crate::view::ElementRef>>) -> Self {
        self.label_includes_own = true;
        self.labelled_by_ref(source)
    }
    /// Keep a typed value outside the stepper's range or steps and report
    /// a validation error when the value is committed.
    pub fn validate_step(mut self) -> Self { self.validate_step = true; self }
    /// Edit a fraction as a percentage. A value of 0.05 displays as 5%.
    pub fn percentage(mut self) -> Self {
        self.presentation = Some(NumberPresentation::Percent);
        self
    }
    /// Text before and after the localized number, for example a currency
    /// symbol or a percent unit that does not scale the number.
    pub fn number_affixes(mut self, before: impl Into<String>, after: impl Into<String>) -> Self {
        self.presentation = Some(NumberPresentation::Affixes { before: before.into(), after: after.into() });
        self
    }
    /// Format the committed value using its localized digits. The editor
    /// continues to accept numbers, including those pasted in the region's notation.
    pub fn format_value(mut self, format: impl Fn(f64, &str) -> String + 'b) -> Self {
        self.presentation = Some(NumberPresentation::Custom(Box::new(format)));
        self
    }
    /// A value is needed for the field to be valid.
    pub fn required(mut self) -> Self { self.required = true; self }
    /// Formats the spin button value for assistive technology, such as "2 items".
    pub fn format_value_text(mut self, format: impl Fn(f64) -> String + 'b) -> Self {
        self.format_value_text = Some(Box::new(format));
        self
    }
    /// Show digit-grouping marks. When off, typing a grouping mark is ignored
    /// and pasted numbers have their grouping marks removed.
    pub fn grouping(mut self, grouping: bool) -> Self { self.grouping = grouping; self }
    /// Placeholder visible for an empty numeric value.
    pub fn placeholder(mut self, text: impl Into<crate::rx::Text>) -> Self { self.placeholder = text.into(); self }
    /// Keep the field focusable but prevent text edits and stepping.
    pub fn read_only_with(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.read_only = Some(super::Prop::Rule(Box::new(f))); self }
    /// What is wrong with its value while `f` says something: shown under
    /// the field in the danger color, announced, and the field read as
    /// invalid, in place of the field's own error. In a native form it shows
    /// once the field was left or the form submitted, as the field's own
    /// does, and holds the submit back. A message that the [`Field`] or
    /// [`Fieldset`] around shows is not shown again.
    pub fn error(mut self, f: impl Fn(&Ctx<'b>) -> Option<crate::rx::Text> + 'b) -> Self { self.error = Some(Box::new(f)); self }
    /// Digits after the decimal mark in the display form.
    pub fn fraction_digits(mut self, digits: u8) -> Self { self.digits = digits; self }
    /// Names the field from a visible element, for example a shared caption.
    pub fn labelled_by_ref(mut self, slot: crate::rx::Input<'b, Option<crate::view::ElementRef>>) -> Self { self.label_source = Some(slot); self }
}

/// The region's decimal mark and grouping mark, read from how it writes a
/// sample.
pub(super) fn digit(c: char) -> Option<char> {
    let cp = c as u32;
    // Decimal digits from common numbering systems, including pasted
    // digits that differ from the display locale.
    [0x30, 0x660, 0x6f0, 0x966, 0x9e6, 0xa66, 0xae6, 0xb66, 0xbe6, 0xc66, 0xce6, 0xd66, 0xe50, 0xed0, 0x1040, 0xff10]
        .into_iter().find_map(|zero| cp.checked_sub(zero).filter(|&d| d < 10).and_then(|d| char::from_digit(d, 10)))
}
pub(super) fn number_marks() -> (char, Option<char>) {
    let decimal = crate::intl::Quantity::decimal(1.5, 1).map(crate::intl::number).and_then(|s| s.chars().find(|c| digit(*c).is_none())).unwrap_or('.');
    let group = crate::intl::number(1_234_567u32).chars().find(|c| digit(*c).is_none());
    (decimal, group)
}

/// `text` as a number written the region's way (grouping marks and spaces
/// ignored, either minus), or `None` while it does not read as one.
pub(super) fn parse_number(text: &str, decimal: char, group: Option<char>) -> Option<f64> {
    let mut plain = String::new();
    for c in text.trim().chars() {
        match c {
            '-' | '\u{2212}' => plain.push('-'),
            c if c == decimal => plain.push('.'),
            c if Some(c) == group || c.is_whitespace() || directional_mark(c) => {}
            c if digit(c).is_some() => plain.push(digit(c).unwrap_or(c)),
            _ => return None,
        }
    }
    if plain.ends_with('.') || plain == "-" { return None; }
    plain.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn directional_mark(c: char) -> bool {
    matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}')
}

/// An explicitly selected Arabic numbering system uses the Arabic decimal
/// and grouping marks even when the region's formatter falls back to other symbols.
fn selected_arabic_numbering() -> bool {
    let tag = crate::intl::region().tag();
    let Some((_, unicode)) = tag.split_once("-u-") else { return false; };
    let mut extension = unicode.split('-').take_while(|part| part.len() > 1);
    while let Some(part) = extension.next() {
        if part == "nu" { return matches!(extension.next(), Some("arab" | "arabext")); }
    }
    false
}

fn field_number_marks() -> (char, Option<char>) {
    let marks = number_marks();
    if selected_arabic_numbering() { ('٫', marks.1.map(|_| '٬')) } else { marks }
}

fn field_number_text(value: crate::intl::Quantity) -> String {
    let shown = crate::intl::number(value);
    if !selected_arabic_numbering() { return shown; }
    let (decimal, group) = number_marks();
    shown.chars().map(|c| {
        if c == decimal { '٫' } else if group == Some(c) { '٬' } else { c }
    }).collect()
}

/// The region's digits and decimal mark, with grouping and direction marks removed.
fn edit_form(value: f64) -> String {
    let group = field_number_marks().1;
    crate::intl::Quantity::shortest(value).map(field_number_text).unwrap_or_default().chars()
        .filter(|&c| Some(c) != group && !directional_mark(c))
        .map(|c| if c == '\u{2212}' { '-' } else { c }).collect()
}

fn number_display(value: Option<f64>, digits: u8, grouping: bool, percentage: bool) -> String {
    let Some(value) = value.and_then(|v| crate::intl::Quantity::decimal(if percentage { v * 100.0 } else { v }, digits)) else {
        return String::new();
    };
    let mut shown = field_number_text(value);
    if !grouping {
        let mark = field_number_marks().1;
        shown.retain(|c| Some(c) != mark);
    }
    if percentage { shown.push('%'); }
    shown
}

capabilities!(NumberInput, caps => Focusable);

impl<'b> crate::rx::Component<'b> for NumberInput<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let NumberInput { caps, resolve, change, digits, grouping, stepper, slider_step, slider_focus, label_includes_own, percentage, presentation, validate_step, required, format_value_text, disabled, read_only, placeholder, error, label, label_source, id, style } = self;
        let root = {
            let (get, set) = resolve(cx);
            let get = cx.alloc(get);
            let set = match change {
                None => set,
                Some(f) => Box::new(move |cx: &mut Ui<'b>, value| {
                    let before = get(cx);
                    set(cx, value);
                    let after = get(cx);
                    if before != after { f(cx, &after); }
                }),
            };
            let set = cx.alloc(set);
            let off = cx.disabled_flag(disabled);
            let read_only = cx.read_only_flag(read_only);
            let error = cx.alloc(error);
            let format_value_text = format_value_text.map(|format| &**cx.alloc(format));
            let spoken_text = move |number: Option<f64>| number.and_then(|v| format_value_text.map(|format| format(v)));
            let presentation = presentation.map(|format| &*cx.alloc(format));
            let percent_field = matches!(presentation, Some(NumberPresentation::Percent));
            let percentage = percentage || percent_field;
            let staged = presentation.is_some() || slider_step.is_some();
            let display = move |v: Option<f64>| {
                let shown = number_display(v, digits, grouping, percentage);
                match (presentation, v) {
                    (Some(NumberPresentation::Affixes { before, after }), Some(_)) => alloc::format!("{before}{shown}{after}"),
                    (Some(NumberPresentation::Custom(format)), Some(v)) => format(v, &shown),
                    _ => shown,
                }
            };
            let editing_form = move |v: Option<f64>| {
                if staged { display(v) } else { v.map(edit_form).unwrap_or_default() }
            };
            let parse = move |text: &str| {
                let (decimal, group) = field_number_marks();
                let text = NumberPresentation::digits(presentation, text, percentage);
                let number = parse_number(text, decimal, group)
                    .or_else(|| (percent_field && text.strip_prefix(decimal) == Some("")).then_some(0.0));
                number.map(|value| if percentage { value / 100.0 } else { value })
            };
            let start = display(get(cx));
            let staged_baseline = staged.then(|| cx.input(start.clone()));
            let draft = cx.input(start);
            let show_draft = move |cx: &mut Ui<'b>, shown: String| {
                if let Some(baseline) = staged_baseline && cx[baseline] != shown { cx[baseline] = shown.clone(); }
                if cx[draft] != shown { cx[draft] = shown; }
            };
            let focused = cx.input(false);
            let editing = cx.input(false);
            let touched = cx.input(false);
            let form = form_here();
            let native = form.is_some() && crate::env::validation_here() == crate::env::ValidationBehavior::Native;
            let shows_validation = shows_now(form, native);
            // A saved form starts over: leaving the field before that submit
            // is no reason to call its next value wrong.
            cx.effect(saves_in(form), move |cx, _| if cx[touched] { cx[touched] = false; });
            let validate = validate_step && stepper.is_some();
            let checks_value = required || validate;
            let has_errors = checks_value || error.is_some();
            let range_error = move |cx: &Ctx<'b>| checks_value && !off.holds(cx) && !read_only.holds(cx)
                && (cx[touched] || (form.is_some() && shows_validation(cx)))
                && match get(cx) {
                    None => required,
                    Some(value) => validate && stepper.is_some_and(|(min, max, step)| {
                        let count = (value - min) / step;
                        value < min || value > max || (count - libm::round(count)).abs() > 1e-8
                    }),
                };
            let own_error = move |cx: &Ctx<'b>| error.as_ref().filter(|_| cx[touched] || shows_validation(cx)).and_then(|f| f(cx));
            let wrong = move |cx: &Ctx<'b>| range_error(cx) || own_error(cx).is_some();
            let above = &*cx.alloc(crate::rx::context::<ErrorAbove>());
            let error_text = move |cx: &Ctx<'b>| own_error(cx).or_else(|| range_error(cx).then(|| crate::strings::KitMessage::NumberRangeError.into()))
                .filter(|message| !above.as_ref().is_some_and(|above| above.says(cx, message)));
            let error_ref = checks_value.then(|| cx.node_ref());
            let commit_draft = move |cx: &mut Ui<'b>, by: f64| {
                if off.holds(cx) || read_only.holds(cx) { return; }
                let edited = staged_baseline.is_some_and(|baseline| cx[draft] != cx[baseline]);
                let parsed = if edited { parse(&cx[draft]) } else { None };
                if let Some(value) = parsed.or(if by != 0.0 { get(cx) } else { None }) {
                    let next = value + by;
                    let next = if !validate && let Some((min, max, step)) = stepper {
                        (min + libm::round((next - min) / step) * step).clamp(min, max)
                    } else { next };
                    set(cx, Some(next));
                } else if edited && presentation.is_some() && cx[draft].trim().is_empty() {
                    set(cx, None);
                }
                let shown = display(get(cx));
                show_draft(cx, shown);
            };
            // Not editing: the field shows the display form of the value,
            // in the region now.
            cx.effect(move |cx| (crate::rx::env::track(cx, crate::rx::env::Env::Region), get(cx), cx[editing]), move |cx, (_, v, on)| {
                if !on { show_draft(cx, display(v)); }
                else if staged_baseline.is_some_and(|baseline| cx[draft] == cx[baseline]) {
                    show_draft(cx, editing_form(v));
                }
                // Emptied from outside while editing (its form was saved by
                // Enter): the number typed is no longer its value.
                else if staged_baseline.is_none() && v.is_none() && parse(&cx[draft]).is_some() {
                    show_draft(cx, String::new());
                }
            });
            // Editing: what is typed sets the value when it reads as one.
            cx.effect(move |cx| (cx[draft].clone(), cx[editing]), move |cx, (text, on)| {
                if !on || staged { return; }
                if text.trim().is_empty() { set(cx, None); return; }
                if let Some(mut v) = parse(&text) {
                    if !validate && let Some((min, max, _)) = stepper { v = v.clamp(min, max); }
                    if get(cx) != Some(v) { set(cx, Some(v)); }
                }
            });
            // Editing when the region changes: the edit form is written
            // again in the new region's marks, so what follows is read the
            // new way and means the same number.
            cx.effect(move |cx| crate::rx::env::track(cx, crate::rx::env::Env::Region), move |cx, _| {
                if cx[editing] {
                    let shown = editing_form(get(cx));
                    show_draft(cx, shown);
                }
            });
            let mut input = crate::rx::text_input::TextInput::new(draft).input_kind(crate::editing::InputKind::Number)
                .focus_state(focused).placeholder(placeholder).disabled(move |cx| off.holds(cx)).read_only_with(move |cx| read_only.holds(cx))
                .invalid(wrong)
                .error_text(error_text)
                .accept(move |text| {
                    let (decimal, group) = field_number_marks();
                    let text = NumberPresentation::digits(presentation, text, percentage);
                    let mut sign = false;
                    let mut point = false;
                    let mut seen = false;
                    for c in text.chars() {
                        if digit(c).is_some() { seen = true; }
                        else if c == decimal && !point { point = true; seen = true; }
                        else if matches!(c, '-' | '\u{2212}') && !sign && !seen { sign = true; }
                        else if directional_mark(c) || grouping && (Some(c) == group || c.is_whitespace()) { }
                        else { return false; }
                    }
                    true
                });
            if !grouping {
                input = input.normalize_paste(|text| {
                    let group = field_number_marks().1;
                    text.chars().filter(|&c| Some(c) != group && !c.is_whitespace()).collect()
                });
            }
            if required { input = input.required(); }
            if slider_step.is_some() { input = input.leave_up_down(); }
            if presentation.is_some() { input = input.on_paste(move |cx| commit_draft(cx, 0.0)); }
            if staged || checks_value || stepper.is_some() {
                input = input.on_submit(move |cx| {
                    if staged { commit_draft(cx, 0.0); }
                    else if stepper.is_some() {
                        let shown = display(get(cx));
                        show_draft(cx, shown);
                    }
                    if checks_value { cx[touched] = true; }
                    if let Some(form) = form { form.submit(cx); }
                });
            }
            if let Some(error_ref) = error_ref { input = input.described_by_ref(error_ref); }
            if native && has_errors { input = input.blocking_submit(); }
            if let Some((min, max, step)) = stepper {
                input = input.leave_up_down().leave_home_end().spin_button(step as f32,
                    move |cx| get(cx).map(|v| [v.clamp(min, max) as f32, min as f32, max as f32]),
                    move |cx| spoken_text(get(cx)));
            }
            if let Some(l) = &label { input = input.label(l.clone()); }
            if let Some(source) = label_source {
                input = if label_includes_own { input.labelled_by_ref_with_own(source) } else { input.labelled_by_ref(source) };
            }
            if let Some(SliderFieldNavigation { here, previous, next }) = slider_focus {
                input = input.node_ref(here.field).caret(here.caret).anchor(here.anchor).on_caret_boundary(move |cx, forward| {
                    let next = if forward { next } else { previous };
                    let Some((next, field)) = next.and_then(|next| cx[next.field].map(|field| (next, field))) else { return false; };
                    if !field.exposed_to_focus() { return false; }
                    commit_draft(cx, 0.0);
                    cx[next.entry_at_end] = Some(!forward);
                    field.focus();
                    true
                });
            }
            cx.effect(move |cx| cx[focused], move |cx, on| {
                if on == cx[editing] { return; }
                cx[editing] = on;
                // Focus switches the field to the edit form of the value.
                if on {
                    let shown = editing_form(get(cx));
                    show_draft(cx, shown);
                    if let Some(focus) = slider_focus && let Some(at_end) = cx[focus.here.entry_at_end].take() {
                        let at = if at_end { cx[draft].len() } else { 0 };
                        cx[focus.here.caret] = at;
                        cx[focus.here.anchor] = at;
                    }
                }
                else {
                    if staged { commit_draft(cx, 0.0); }
                    if has_errors { cx[touched] = true; }
                }
            });
            let mut root = div().state(State::Invalid, wrong);
            if let Some(step) = slider_step {
                root = root.on(crate::rx::KeyDown, move |cx, event| {
                    use crate::events::Key;
                    if event.modifiers.shift || event.modifiers.alt || event.modifiers.control || event.modifiers.platform { return; }
                    let by = match event.key { Key::Up => step, Key::Down => -step, _ => return };
                    commit_draft(cx, by);
                    event.stop_propagation();
                });
            }
            input = caps.forward(input);
            if let Some((min, max, step)) = stepper {
                let field = cx.node_ref();
                input = input.node_ref(field);
                let spoken = cx.input(String::new());
                let previous = cx.alloc(core::cell::RefCell::new(None::<String>));
                cx.effect(move |cx| {
                    let region = crate::rx::env::track(cx, crate::rx::env::Env::Region);
                    (region, cx[focused], get(cx))
                }, move |cx, (_, focused, number)| {
                    let next = focused.then(|| spoken_text(number).unwrap_or_else(|| display(number)).replace('-', "−"));
                    let previous = previous.replace(next.clone());
                    let words = match (previous, next) {
                        (Some(previous), Some(next)) if previous != next => next,
                        _ => String::new(),
                    };
                    if cx[spoken] != words { cx[spoken] = words; }
                });
                let put = move |cx: &mut Ui<'b>, by: f64, bound: Option<f64>| {
                    if off.holds(cx) || read_only.holds(cx) { return; }
                    let v = bound.unwrap_or_else(|| get(cx).unwrap_or(min) + by).clamp(min, max);
                    set(cx, Some(v));
                    let shown = if cx[editing] { editing_form(get(cx)) } else { display(get(cx)) };
                    show_draft(cx, shown);
                };
                let button_disabled = move |cx: &Ctx<'b>, up| {
                    off.holds(cx) || read_only.holds(cx) || get(cx).is_some_and(|v| if up { v >= max } else { v <= min })
                };
                let fire = move |cx: &mut Ui<'b>, up| {
                    if button_disabled(cx, up) { return; }
                    put(cx, if up { step } else { -step }, None);
                    if let Some(el) = cx[field] { el.focus(); }
                };
                let (increase, decrease) = (cx.node_ref(), cx.node_ref());
                let repeat = cx.input(None::<(u64, bool, usize)>);
                cx.effect(move |cx| cx[repeat], move |cx, request| {
                    let Some((press, up, tick)) = request else { return; };
                    cx.task(crate::tasks::sleep(60.0), move |cx, ()| {
                        let button = if up { increase } else { decrease };
                        if crate::events::current_press() != Some(press) || button_disabled(cx, up)
                            || !cx[button].is_some_and(|el| el.is_hovered()) {
                            cx[repeat] = None;
                            return;
                        }
                        fire(cx, up);
                        cx[repeat] = Some((press, up, tick + 1));
                    });
                });
                let button = |up| Button::icon_only(if up { crate::components::IconName::ChevronUp } else { crate::components::IconName::ChevronDown }, if up { crate::strings::KitMessage::Increase } else { crate::strings::KitMessage::Decrease })
                    // What is typed stays as typed while a button is pressed: written
                    // out, it would push the button from under the pointer.
                    .compact().ghost().keeps_focus().node_ref(if up { increase } else { decrease })
                    .disabled(move |cx| button_disabled(cx, up))
                    .on_click(move |cx| fire(cx, up))
                    .on_long_press(move |cx| {
                        if let Some(press) = crate::events::current_press() {
                            fire(cx, up);
                            cx[repeat] = Some((press, up, 0));
                        }
                    }).long_press_threshold(400.0);
                root = root.on(crate::rx::KeyDown, move |cx, event| {
                    use crate::events::Key;
                    if !cx[field].is_some_and(|r| r.is_focused()) { return; }
                    match event.key {
                        Key::Up => put(cx, step, None), Key::Down => put(cx, -step, None),
                        Key::PageUp => put(cx, 10.0 * step, None), Key::PageDown => put(cx, -10.0 * step, None),
                        Key::Home => put(cx, 0.0, Some(min)), Key::End => put(cx, 0.0, Some(max)), _ => return,
                    }
                    event.stop_propagation();
                }).child(crate::rx::row().items_center().gap_1().child(input).child(div().child(button(true)).child(button(false))))
                    .child(div().live_assertive().overflow_hidden().w(crate::style::px(0.0)).h(crate::style::px(0.0))
                        .child(crate::rx::text(move |cx| crate::rx::Text::data(cx[spoken].clone()))));
            } else { root = root.child(input); }
            if has_errors { root = root.child(super::error_row(cx, error_text, error_ref)); }
            root.id = id;
            root
        };
        super::restyle(root.into(), style)
    }
}

controls! {
    { Field => id: id; description: description }
    { Fieldset => id: id; disabled: disabled }
    { Checkbox => value(bool): value; id: id; disabled: disabled; label: label; size: size; description: description }
    { Switch => value(bool): inner.value; id: inner.id; disabled: inner.disabled; label: inner.label; size: inner.size; description: inner.description }
    { [V: Clone + PartialEq + 'static] RadioGroup<V> => value(Option<V>): value; id: id; disabled: disabled; size: size; description: description }
    { Radio => reports(bool): change; id: id; disabled: disabled; label: label; size: size }
    { Slider => value(f32): value; id: id; disabled: disabled; label: name; size: size }
    { [T: Clone + PartialEq + 'static, V: Choice<Item = T>] Select<T, V> => value(V): value; id: id; disabled: disabled; size: size }
    { NumberInput => reports(Option<f64>): change; id: id; label: label; disabled: disabled }
}

/// A form, after React Aria's `Form`: its fields, a submit (Enter in a
/// field, or a [`Button::submit`](super::Button::submit)), and how its
/// fields show what is wrong ([`ValidationBehavior`](crate::env::ValidationBehavior),
/// native by default). Natively, what is wrong shows once it was submitted,
/// and a submit with a field wrong focuses the first such field instead of
/// running. What the server said about a field (`errors`, by the field's
/// id) shows on it at once.
///
/// ```ignore
/// Form::new().child(Field::new("Name", TextInput::new(name)).required().id(Ids::Name))
///     .child(Button::new("Save").submit())
///     .on_submit(save)
/// ```
pub struct Form<'b> {
    metadata: crate::rx::Metadata,
    children: Vec<View<'b>>,
    on_submit: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    validation: crate::env::ValidationBehavior,
    errors: Option<Rule<'b, Vec<(crate::name::NameId, crate::rx::Text)>>>,
    style: StyleRefinement,
}

impl Styled for Form<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl Default for Form<'_> {
    fn default() -> Self { Form::new() }
}

impl<'b> Form<'b> {
    /// A native form holding nothing yet.
    pub fn new() -> Self { Form { metadata: Default::default(), children: Vec::new(), on_submit: None, validation: crate::env::ValidationBehavior::Native, errors: None, style: StyleRefinement::default() } }
    /// A field (or anything) in it.
    pub fn child(mut self, view: impl IntoView<'b>) -> Self { self.children.push(view.into_view()); self }
    /// What a submit runs, while no field holds it back.
    ///
    /// Once it has run the form starts over: nothing shows as wrong until
    /// the next submit, so it may clear the fields. If instead it finds
    /// something wrong with what a field still holds, and that field's
    /// `error` says so, the submit was refused and the error shows. What is
    /// found wrong later, as by a server's answer, goes through
    /// [`errors`](Self::errors).
    pub fn on_submit(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.on_submit = Some(Box::new(f)); self }
    /// How its fields show what is wrong (React Aria's `validationBehavior`).
    pub fn validation(mut self, behavior: crate::env::ValidationBehavior) -> Self { self.validation = behavior; self }
    /// What the server says is wrong, by field id (React Aria's
    /// `validationErrors`): shown on the field at once, whatever its
    /// validation.
    pub fn errors<K: crate::name::Names<crate::name::kind::Id>>(mut self, errors: impl Fn(&Ctx<'b>) -> Vec<(K, crate::rx::Text)> + 'b) -> Self {
        self.errors = Some(Box::new(move |cx| errors(cx).into_iter().map(|(key, text)| (crate::name::intern(&key), text)).collect()));
        self
    }
}

/// The form a field is built in: its root, whether it was submitted, what
/// the server said. Its handles are the form's scope's, read only below it.
#[derive(Clone, Copy)]
pub(crate) struct FormHere {
    root: crate::rx::Input<'static, Option<crate::view::ElementRef>>,
    submitted: crate::rx::Input<'static, bool>,
    /// How many submits went through.
    saves: crate::rx::Input<'static, u32>,
    pub(crate) server: Option<Derived<'static, Vec<(crate::name::NameId, crate::rx::Text)>>>,
}

#[cfg(feature = "std")]
crate::local::window_local! {
    // The submits every form of the window let through: what a test of a
    // form checks (`testing::Contract::Submittable`).
    static SAVES: core::cell::Cell<u32> = const { core::cell::Cell::new(0) };
}

/// How many submits the window's forms have let through.
#[cfg(feature = "std")]
pub(crate) fn saves() -> u32 { SAVES.with(core::cell::Cell::get) }

impl FormHere {
    /// Submit the form, after the event that asked (a submit button's
    /// click), as Enter in its field does.
    pub(crate) fn submit<'b>(self, cx: &mut Ui<'b>) {
        let root: crate::rx::Input<'b, Option<crate::view::ElementRef>> = crate::rx::In::within(self.root);
        if let Some(root) = cx[root] { cx.on_settled(move |_| root.submit()); }
    }
}

/// The form being built in, if any.
pub(crate) fn form_here() -> Option<FormHere> { crate::rx::context::<FormHere>().map(|f| *f) }

/// Whether `form` was submitted (never, outside one).
fn submitted_in<'b>(form: Option<FormHere>) -> impl Fn(&Ctx<'b>) -> bool + Copy + 'b {
    move |cx| form.is_some_and(|f| { let s: crate::rx::Input<'b, bool> = crate::rx::In::within(f.submitted); cx[s] })
}

/// How many submits `form` let through (none, outside one). A field that
/// keeps an error for a while, until it is left say, drops it as this
/// changes: what was saved is done with.
pub(crate) fn saves_in<'b>(form: Option<FormHere>) -> impl Fn(&Ctx<'b>) -> u32 + Copy + 'b {
    move |cx| form.map_or(0, |f| { let saves: crate::rx::Input<'b, u32> = crate::rx::In::within(f.saves); cx[saves] })
}

/// Whether what is wrong shows: at once, unless `native` (in `form`),
/// then from a submit it held back until one goes through.
pub(crate) fn shows_now<'b>(form: Option<FormHere>, native: bool) -> impl Fn(&Ctx<'b>) -> bool + Copy + 'b {
    let submitted = submitted_in(form);
    move |cx| !native || submitted(cx)
}

accessible!(Form, metadata);

impl<'b> crate::rx::Component<'b> for Form<'b> {
    fn view(self, _: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> { self.into_component_view() }

    fn into_component_view(self) -> View<'b> {
        let Form { metadata, children, on_submit, validation, errors, style } = self;
        crate::env::provide(crate::env::Validation, validation, move |cx| {
            let (root, submitted, saves) = (cx.node_ref(), cx.input(false), cx.input(0u32));
            let server = errors.map(|rule| cx.derive(rule));
            // SAFETY: read only by what is built below the form, which its
            // scope outlives.
            let here = unsafe { FormHere { root: crate::rx::erase(root), submitted: crate::rx::erase(submitted), saves: crate::rx::erase(saves), server: server.map(|s| crate::rx::erase(s)) } };
            let on_submit: Option<&'b dyn Fn(&mut Ui<'b>)> = match on_submit { Some(f) => Some(&**cx.alloc(f)), None => None };
            let this = cx.this();
            // The first field that holds the submit back, as focus goes to it.
            let blocking = move |cx: &Ctx<'b>| cx[root].and_then(|r| crate::graph::with(|graph| graph.first_blocking_invalid(r.0)).flatten());
            let mut el = crate::rx::column().gap_4().node_ref(root)
                .on(crate::rx::Submit, move |cx, _| { crate::rx::enter(cx, this, move |cx| {
                    // Its errors show now; once settled, the first
                    // wrong field takes focus, or the submit runs.
                    cx[submitted] = true;
                    cx.on_settled(move |cx| match blocking(cx) {
                        Some(field) => crate::events::focus_with(Some(field), true),
                        None => {
                            let held = move |cx: &Ctx<'b>| cx[root].and_then(|r| crate::graph::with(|graph| graph.submitted_values(r.0))).unwrap_or_default();
                            let sent = held(cx);
                            if let Some(f) = on_submit { f(cx); }
                            cx.on_settled(move |cx| {
                                // Wrong while it holds what was sent: the
                                // handler refused it. A field it emptied is
                                // not wrong yet, but ready for the next entry.
                                let refused = held(cx).iter().any(|now| now.invalid && sent.iter().any(|was| was.field == now.field && was.value == now.value));
                                if !refused {
                                    cx[submitted] = false;
                                    cx[saves] += 1;
                                    #[cfg(feature = "std")]
                                    SAVES.with(|n| n.set(n.get() + 1));
                                }
                                // What the server said holds it back next time.
                                cx.on_settled(move |cx| if let Some(field) = blocking(cx) { crate::events::focus_with(Some(field), true) });
                            });
                        }
                    });
                }); });
            for child in children { el = el.child(child); }
            el.take_app_style(&style);
            crate::rx::provide(here, metadata.apply(el))
        })
    }
}
