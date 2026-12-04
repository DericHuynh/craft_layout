//! Entry: a star rating, steps through a process, a one-time code.

#[allow(unused_imports)]
use super::*;

/// Stars, 0 to [`max`](Self::max), bound to a cell, after the kit's
/// `Rating`: pointing previews a value, a click sets it (clicking the
/// current value's star takes one star off, so a rating can go back to 0),
/// and with focus Left and Right (or Down and Up) step it, Home and End go
/// to 0 and the maximum. Assistive technology hears a slider, "3 of 5".
pub struct Rating<'b> {
    value: super::Binding<'b, usize>,
    hovered: Option<super::Binding<'b, usize>>,
    max: usize,
    disabled: Option<super::Prop<'b, bool>>,
    color: Option<crate::style::Color>,
    label: Option<String>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Rating<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Rating<'b> {
    pub fn new(value: impl super::IntoBinding<'b, usize>) -> Self {
        Rating { value: value.into_binding(), hovered: None, max: 5, disabled: None, color: None, label: None, id: None, style: StyleRefinement::default() }
    }
    /// The star the pointer is over (1-based; 0 when none), the preview it
    /// shows, kept where the app says: to show what a click would give
    /// ("4 of 5: Very good") beside it.
    pub fn hovered(mut self, star: impl super::IntoBinding<'b, usize>) -> Self { self.hovered = Some(star.into_binding()); self }
    /// How many stars (5 unless set).
    pub fn max(mut self, max: usize) -> Self { self.max = max; self }
    /// Takes no pointer, keys or focus while `f` holds.
    pub fn disabled(mut self, f: impl Fn(&Ctx) -> bool + 'b) -> Self { self.disabled = Some(super::Prop::Rule(Box::new(f))); self }
    /// The color of chosen stars (the theme's yellow unless set).
    pub fn color(mut self, color: impl Into<crate::style::Color>) -> Self { self.color = Some(color.into()); self }
    /// Its accessible name ("Your rating").
    pub fn label(mut self, text: &str) -> Self { self.label = Some(String::from(text)); self }
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.id = Some(crate::name::intern(&key)); self }
}

impl<'b> From<Rating<'b>> for View<'b> {
    fn from(r: Rating<'b>) -> View<'b> {
        let Rating { value, hovered, max, disabled, color, label, id, style } = r;
        crate::rx::view(move |cx| {
            let value = cx.place(value);
            let get = move |cx: &Ctx| cx[value].clone();
            let set = move |cx: &mut Ui<'b>, v: usize| cx[value] = v;
            use crate::keymap::KitAction;
            use crate::looks::RatingPart;
            let max_now = max;
            let value = cx.derive(move |cx| get(cx).min(max_now));
            let disabled = cx.flag(disabled);
            // The star the pointer is over (1-based; 0: none): a preview.
            let hovered = cx.bound_or(hovered, 0);
            let put: &'b dyn Fn(&mut Ui<'b>, usize) = cx.alloc(move |cx: &mut Ui<'b>, v: usize| if !disabled.holds(cx.cx()) { set(cx, v.min(max)) });
            let look = |part| kit::<crate::looks::Rating>(&part);
            let lit = color.unwrap_or_else(|| crate::theme::colors().yellow.into());
            let root_look = look(RatingPart::Root);
            let when_disabled: &'b StyleRefinement = cx.alloc(root_look.disabled.clone());
            let mut root = crate::rx::row().role(Role::Slider).focusable().look(&root_look)
                .state(State::Disabled, move |cx| disabled.holds(cx))
                .tab_stop(move |cx| !disabled.holds(cx))
                .style_with(move |cx, s| if disabled.holds(cx) { let mut s = s.opacity(0.5); s.refine(when_disabled); s } else { s })
                .aria_value(move |cx| Some([cx[value] as f32, 0.0, max as f32]))
                .aria_value_text(move |cx| crate::strings::text(&crate::strings::KitMessage::RatingOf(cx[value], max)))
                .on_hover(move |cx, on| if !on && cx[hovered] != 0 { cx[hovered] = 0 })
                .on_key_down(move |cx, event| {
                    let now = cx[value];
                    let next = match event.kit_action() {
                        Some(KitAction::Left | KitAction::Down) => now.saturating_sub(1),
                        Some(KitAction::Right | KitAction::Up) => (now + 1).min(max),
                        Some(KitAction::First) => 0,
                        Some(KitAction::Last) => max,
                        _ => return,
                    };
                    put(cx, next);
                    event.stop_propagation();
                });
            if let Some(label) = label { root = root.aria_label(&label); }
            for star in 1..=max {
                let on = move |cx: &Ctx| cx[value] >= star || cx[hovered] >= star;
                let chosen = move |cx: &Ctx| cx[value] >= star;
                let icon = |filled: bool| {
                    let icon = crate::rx::icon(crate::components::IconName::Star).look(&look(RatingPart::Star));
                    let icon = if filled { icon.filled() } else { icon };
                    icon.style_with(move |cx, s| { let s = if on(cx) { s.text_color(lit) } else { s }; if chosen(cx) == filled { s } else { s.hidden() } })
                };
                root = root.child(div().look(&look(RatingPart::Cell))
                    .on_mouse_move(move |cx, _| if !disabled.holds(cx.cx()) && cx[hovered] != star { cx[hovered] = star })
                    .on_click(move |cx| { let now = cx[value]; put(cx, if now == star { star - 1 } else { star }) })
                    .child(icon(true))
                    .child(icon(false)));
            }
            root.style.refine(&style);
            root.id = id;
            root.into()
        })
    }
}

/// One step of a [`Stepper`]: a title, an optional description and icon.
pub struct Step { title: String, description: Option<String>, icon: Option<crate::components::IconName>, disabled: bool }

impl Step {
    pub fn new(title: &str) -> Self { Step { title: String::from(title), description: None, icon: None, disabled: false } }
    pub fn description(mut self, text: &str) -> Self { self.description = Some(String::from(text)); self }
    /// Shown in its marker instead of its number.
    pub fn icon(mut self, icon: crate::components::IconName) -> Self { self.icon = Some(icon); self }
    /// It cannot be chosen.
    pub fn disabled(mut self) -> Self { self.disabled = true; self }
}

/// The steps of a process with the current one held in a cell, after the
/// kit's `Stepper`: steps before it are done (a check), it is marked, the
/// rest are to come. Each step is a button that moves to it; the arrow
/// keys move between them, as in a [`Toolbar`]. Runs across, or down with
/// [`vertical`](Self::vertical).
pub struct Stepper<'b> {
    steps: Vec<Step>,
    value: super::Binding<'b, usize>,
    vertical: bool,
    disabled: Option<super::Prop<'b, bool>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Stepper<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Stepper<'b> {
    pub fn new(current: impl super::IntoBinding<'b, usize>) -> Self {
        Stepper { steps: Vec::new(), value: current.into_binding(), vertical: false, disabled: None, id: None, style: StyleRefinement::default() }
    }
    pub fn step(mut self, step: Step) -> Self { self.steps.push(step); self }
    pub fn steps(mut self, steps: impl IntoIterator<Item = Step>) -> Self { self.steps.extend(steps); self }
    pub fn vertical(mut self) -> Self { self.vertical = true; self }
    /// No step can be chosen while `f` holds.
    pub fn disabled(mut self, f: impl Fn(&Ctx) -> bool + 'b) -> Self { self.disabled = Some(super::Prop::Rule(Box::new(f))); self }
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.id = Some(crate::name::intern(&key)); self }
}

impl<'b> From<Stepper<'b>> for View<'b> {
    fn from(s: Stepper<'b>) -> View<'b> {
        let Stepper { steps, value, vertical, disabled, id, style } = s;
        crate::rx::view(move |cx| {
            use crate::looks::{StepPhase, StepperOptions, StepperPart};
            let value = cx.place(value);
            let get = move |cx: &Ctx| cx[value].clone();
            let set = move |cx: &mut Ui<'b>, v: usize| cx[value] = v;
            
            let current = cx.derive(get);
            let disabled = cx.flag(disabled);
            let set: &'b dyn Fn(&mut Ui<'b>, usize) = cx.alloc(set);
            let look = move |part, phase| kit::<crate::looks::Stepper>(&StepperOptions { part, phase, vertical });
            let count = steps.len();
            // The toolbar's look down; across, one line that never wraps (a
            // line between steps would dangle at a line's end), the lines
            // level with the markers' middles.
            let row = if vertical { div().look(&kit::<crate::looks::Toolbar>(&true)) } else { crate::rx::row().items_start().gap_1() };
            let mut bar = roving(cx, row.role(Role::Toolbar), vertical, disabled);
            for (at, step) in steps.into_iter().enumerate() {
                let phase = move |cx: &Ctx| { let now = cx[current]; if at < now { StepPhase::Done } else if at == now { StepPhase::Current } else { StepPhase::Next } };
                let off = step.disabled;
                // Its look by phase: the phase's look over the one for steps to come.
                let marker = div().look(&look(StepperPart::Marker, StepPhase::Next))
                    .style_with(move |cx, s| match phase(cx) { StepPhase::Next => s, now => { let mut s = s; s.refine(&look(StepperPart::Marker, now).base); s } })
                    .child(match step.icon {
                        Some(icon) => crate::rx::icon(icon).size(crate::style::px(14.0)).into_view(),
                        None => crate::rx::show(move |cx| phase(cx) == StepPhase::Done,
                            |_| crate::rx::icon(crate::components::IconName::Check).size(crate::style::px(14.0)).into()).into_view(),
                    })
                    .child(if step.icon.is_none() {
                        crate::rx::show(move |cx| phase(cx) != StepPhase::Done, move |_| crate::rx::label(&alloc::format!("{}", at + 1)).into()).into_view()
                    } else { View::empty() });
                let mut text = div().look(&look(StepperPart::Text, StepPhase::Next)).child(div().look(&look(StepperPart::Title, StepPhase::Next)).child(label(&step.title)));
                if let Some(d) = &step.description { text = text.child(div().look(&look(StepperPart::Description, StepPhase::Next)).child(label(d))); }
                let mut button = crate::rx::row().role(Role::Button).focusable().look(&look(StepperPart::Step, StepPhase::Next))
                    .aria_label(&step.title)
                    .state(State::Selected, move |cx| phase(cx) == StepPhase::Current)
                    .child(marker).child(text);
                let when_disabled: &'b StyleRefinement = cx.alloc(look(StepperPart::Step, StepPhase::Next).disabled);
                if off {
                    button = button.state(State::Disabled, |_| true).style_with(move |_, s| { let mut s = s.opacity(0.5); s.refine(when_disabled); s });
                } else {
                    button = button.cursor_pointer()
                        .state(State::Disabled, move |cx| disabled.holds(cx))
                        .style_with(move |cx, s| if disabled.holds(cx) { let mut s = s.opacity(0.5); s.refine(when_disabled); s } else { s })
                        .on_click(move |cx| if !disabled.holds(cx.cx()) { set(cx, at) });
                }
                // A line to the next step, done once this one is: below the
                // step when down; across, between the steps, the lines
                // sharing the room the steps leave equally.
                let line = (at + 1 < count).then(|| div().look(&look(StepperPart::Line, StepPhase::Next)).style_with(move |cx, s| { let mut s = s; if cx[current] > at { s.refine(&look(StepperPart::Line, StepPhase::Done).base); } s }));
                if vertical {
                    let mut item = div().look(&look(StepperPart::Item, StepPhase::Next)).child(button);
                    if let Some(line) = line { item = item.child(line); }
                    bar = bar.child(item);
                } else {
                    bar = bar.child(button);
                    if let Some(line) = line { bar = bar.item(line, |it| it.flex_1()); }
                }
            }
            // Where even whole words do not fit, it scrolls sideways
            // rather than spill over its neighbors.
            let mut root = div();
            root = if vertical { root.child(bar) } else { root.scroll_x().child(bar) };
            root.style.refine(&style);
            root.id = id;
            root.into()
        })
    }
}

/// A fixed-length numeric one-time code bound to a cell, after the kit's
/// `OtpInput`: one box per digit, the next to fill marked while it has
/// focus. It is a text field underneath, so typing, Backspace, pasting a
/// whole code, a phone's keyboard and its code suggestions all work; what
/// is not a digit is dropped (full-width digits read as digits). Filling
/// the last box runs [`on_complete`](Self::on_complete).
pub struct OtpInput<'b> {
    value: super::Binding<'b, String>,
    length: usize,
    masked: bool,
    complete: Option<Box<dyn Fn(&mut Ui<'b>, &str) + 'b>>,
    label: Option<String>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for OtpInput<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> OtpInput<'b> {
    pub fn new(value: impl super::IntoBinding<'b, String>) -> Self { OtpInput { value: value.into_binding(), length: 6, masked: false, complete: None, label: None, id: None, style: StyleRefinement::default() } }
    /// How many digits (6 unless set).
    pub fn length(mut self, length: usize) -> Self { self.length = length.max(1); self }
    /// Shows a dot for each digit.
    pub fn masked(mut self) -> Self { self.masked = true; self }
    /// Runs with the code when its last digit is typed or pasted.
    pub fn on_complete(mut self, f: impl Fn(&mut Ui<'b>, &str) + 'b) -> Self { self.complete = Some(Box::new(f)); self }
    /// Its accessible name ("Verification code").
    pub fn label(mut self, text: &str) -> Self { self.label = Some(String::from(text)); self }
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.id = Some(crate::name::intern(&key)); self }
}

/// The digits of `text`, at most `length`: ASCII and full-width digits.
pub(crate) fn otp_digits(text: &str, length: usize) -> String {
    text.chars().filter_map(|c| if c.is_ascii_digit() { Some(c) } else { (c as u32).checked_sub('０' as u32).and_then(|d| char::from_digit(d, 10)) }).take(length).collect()
}

impl<'b> From<OtpInput<'b>> for View<'b> {
    fn from(o: OtpInput<'b>) -> View<'b> {
        let OtpInput { value, length, masked, complete, label: name, id, style } = o;
        crate::rx::view(move |cx| {
            use crate::looks::OtpPart;
            let look = |part| kit::<crate::looks::Otp>(&part);
            let value = cx.place(value);
            // What the field holds: cleaned into `value` as it changes, and
            // following `value` when the app sets it.
            let start = cx.cx()[value].clone();
            let draft = cx.input(otp_digits(&start, length));
            let field = cx.input(None::<crate::view::ElementRef>);
            let focused = cx.input(false);
            cx.effect(move |cx| cx[draft].clone(), move |cx, typed| {
                let clean = otp_digits(&typed, length);
                if clean != typed { cx[draft] = clean.clone(); }
                if cx[value] != clean {
                    let done = clean.chars().count() == length;
                    cx[value] = clean.clone();
                    if done && let Some(f) = &complete { f(cx, &clean); }
                }
            });
            cx.effect(move |cx| cx[value].clone(), move |cx, v| {
                let clean = otp_digits(&v, length);
                if cx[draft] != clean { cx[draft] = clean; }
            });
            let mut input = crate::rx::text_input::TextInput::new(draft).node_ref(field);
            input = input.label(&name.clone().unwrap_or_else(|| crate::strings::text(&crate::strings::KitMessage::OneTimeCode)));
            let mut cells = crate::rx::row().look(&look(OtpPart::Root))
                .on_focus_within(move |cx, on| cx[focused] = on)
                .on_mouse_down(crate::events::MouseButton::Left, move |cx, _| if let Some(el) = cx[field] { el.focus() });
            // A look's selected style, on the box the next digit goes in.
            let when_active: &'b StyleRefinement = cx.alloc(look(OtpPart::Cell).selected);
            for at in 0..length {
                // The box the next digit goes in (the last, once full).
                let active = move |cx: &Ctx| cx[focused] && cx[draft].chars().count().min(length - 1) == at;
                cells = cells.child(crate::rx::row().look(&look(OtpPart::Cell))
                    .style_with(move |cx, s| if active(cx) { let mut s = s; s.refine(&when_active); s } else { s })
                    .child(crate::rx::text(move |cx| match cx[draft].chars().nth(at) { Some(_) if masked => String::from("•"), Some(c) => c.to_string(), None => String::new() })));
            }
            // The field itself, invisible over the boxes: it takes the keys,
            // the input method and the clipboard, and is what assistive
            // technology reads.
            let mut root = cells.overlay(div().opacity(0.0).overflow_hidden().child(input), |at| at.inset_0());
            root.style.refine(&style);
            root.id = id;
            root.into()
        })
    }
}
