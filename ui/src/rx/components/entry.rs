//! Entry: a star rating, steps through a process, a one-time code.

#[allow(unused_imports)]
#[allow(unused_imports)]
use super::{Control, Disable};
use super::*;
use crate::rx::Input;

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
    label: Option<crate::rx::Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Rating<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Rating<'b> {
    /// A rating of 5 stars showing `value`, the number of stars chosen.
    pub fn new(value: impl super::IntoBinding<'b, usize>) -> Self {
        Rating { value: value.into_binding(), hovered: None, max: 5, disabled: None, color: None, label: None, id: None, style: StyleRefinement::default() }
    }
    /// The star the pointer is over (1-based; 0 when none), the preview it
    /// shows, kept where the app says: to show what a click would give
    /// ("4 of 5: Very good") beside it.
    pub fn hovered(mut self, star: impl super::IntoBinding<'b, usize>) -> Self { self.hovered = Some(star.into_binding()); self }
    /// How many stars (5 unless set).
    pub fn max(mut self, max: usize) -> Self { self.max = max; self }
    /// The color of chosen stars (the theme's yellow unless set).
    pub fn color(mut self, color: impl Into<crate::style::Color>) -> Self { self.color = Some(color.into()); self }
}

impl<'b> From<Rating<'b>> for View<'b> {
    fn from(r: Rating<'b>) -> View<'b> {
        let Rating { value, hovered, max, disabled, color, label, id, style } = r;
        crate::rx::view(move |cx| {
            let value = cx.place(value);
            let get = move |cx: &Ctx<'b>| cx[value].clone();
            let set = move |cx: &mut Ui<'b>, v: usize| cx[value] = v;
            use crate::keymap::KitAction;
            use crate::looks::RatingPart;
            let max_now = max;
            let value = cx.derive(move |cx| get(cx).min(max_now));
            let disabled = cx.disabled_flag(disabled);
            // The star the pointer is over (1-based; 0: none): a preview.
            let hovered = cx.bound_or(hovered, 0);
            let put: &'b dyn Fn(&mut Ui<'b>, usize) = cx.alloc(move |cx: &mut Ui<'b>, v: usize| if !disabled.holds(cx) { set(cx, v.min(max)) });
            let look = |part| kit::<crate::looks::Rating>(&part);
            let lit = color.unwrap_or_else(|| crate::theme::colors().yellow.into());
            let root_look = look(RatingPart::Root);
            let when_disabled: &'b StyleRefinement = cx.alloc(root_look.disabled.clone());
            let mut root = crate::rx::row().role(Role::Slider).focusable().look(&root_look)
                .state(State::Disabled, move |cx| disabled.holds(cx))
                .tab_stop(move |cx| !disabled.holds(cx))
                .style_with(move |cx, s| if disabled.holds(cx) { let mut s = s.opacity(0.5); s.refine(when_disabled); s } else { s })
                .aria_value(move |cx| Some([cx[value] as f32, 0.0, max as f32]))
                .aria_value_text(move |cx| crate::strings::KitMessage::RatingOf(cx[value], max))
                .on(crate::rx::Hover, move |cx, &on| if !on && cx[hovered] != 0 { cx[hovered] = 0 })
                .on(crate::rx::KeyDown, move |cx, event| {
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
            if let Some(label) = label { root = root.aria_label(label.clone()); }
            for star in 1..=max {
                let on = move |cx: &Ctx<'b>| cx[value] >= star || cx[hovered] >= star;
                let chosen = move |cx: &Ctx<'b>| cx[value] >= star;
                let icon = |filled: bool| {
                    let icon = crate::rx::icon(crate::components::IconName::Star).look(&look(RatingPart::Star));
                    let icon = if filled { icon.filled() } else { icon };
                    icon.style_with(move |cx, s| { let s = if on(cx) { s.text_color(lit) } else { s }; if chosen(cx) == filled { s } else { s.hidden() } })
                };
                root = root.child(div().look(&look(RatingPart::Cell))
                    .allows_touch_pan()
                    .on(crate::rx::MouseMove, move |cx, _| if !disabled.holds(cx) && cx[hovered] != star { cx[hovered] = star })
                    .on(crate::rx::Click, move |cx, _| { let now = cx[value]; put(cx, if now == star { star - 1 } else { star }) })
                    .child(icon(true))
                    .child(icon(false)));
            }
            root.take_app_style(&style);
            root.id = id;
            root
        })
    }
}

/// One step of a [`Stepper`]: a title, an optional description and icon.
pub struct Step { title: crate::rx::Text, description: Option<crate::rx::Text>, icon: Option<crate::components::IconName>, disabled: bool }

impl Step {
    /// A step titled `title`.
    pub fn new(title: impl Into<crate::rx::Text>) -> Self { Step { title: title.into(), description: None, icon: None, disabled: false } }
    /// Shown in its marker instead of its number.
    pub fn icon(mut self, icon: crate::components::IconName) -> Self { self.icon = Some(icon); self }
    /// It cannot be chosen.
    pub fn disabled(mut self) -> Self { self.disabled = true; self }
}

/// The steps of a process with the current one held in a cell, after the
/// kit's `Stepper`: steps before it are done (a check), it is marked, the
/// rest are to come. Each step is a button that moves to it; the arrow
/// keys move between them, as in a [`Toolbar`]. Runs across, or down with
/// [`vertical`](Self::vertical). With [`panels`](Self::panels), it is a
/// wizard with tabs and a panel for the current step.
pub struct Stepper<'b> {
    steps: Vec<Step>,
    value: super::Binding<'b, usize>,
    vertical: bool,
    completed: Option<Rule<'b, Vec<usize>>>,
    limit_navigation: Option<bool>,
    navigation_buttons: bool,
    panels: Option<StepperPanel<'b>>,
    step_labels: Vec<(usize, Input<'b, Option<crate::view::ElementRef>>)>,
    label: Option<crate::rx::Text>,
    disabled: Option<super::Prop<'b, bool>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

type StepperPanel<'b> = Box<dyn for<'c> Fn(&mut crate::rx::Sub<'c, 'b>, usize) -> View<'c> + 'b>;

impl Styled for Stepper<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Stepper<'b> {
    /// A stepper on the step at `current` (from 0).
    pub fn new(current: impl super::IntoBinding<'b, usize>) -> Self {
        Stepper { steps: Vec::new(), value: current.into_binding(), vertical: false, completed: None, limit_navigation: None, navigation_buttons: false, panels: None, step_labels: Vec::new(), label: None, disabled: None, id: None, style: StyleRefinement::default() }
    }
    /// Adds a step at the end.
    pub fn step(mut self, step: Step) -> Self { self.steps.push(step); self }
    /// Adds steps at the end.
    pub fn steps(mut self, steps: impl IntoIterator<Item = Step>) -> Self { self.steps.extend(steps); self }
    /// Completed steps explicitly, for workflows where progress is not
    /// simply inferred from the current step.
    pub fn completed(mut self, f: impl Fn(&Ctx<'b>) -> Vec<usize> + 'b) -> Self { self.completed = Some(Box::new(f)); self }
    /// Only allow navigation through the first enabled step after the
    /// last completed step, as well as the current step.
    pub fn limit_navigation(mut self) -> Self { self.limit_navigation = Some(true); self }
    /// Allow visiting unfinished wizard steps in any order. Completion
    /// follows [`completed`](Self::completed) if supplied.
    pub fn allows_selecting_incomplete_steps(mut self) -> Self { self.limit_navigation = Some(false); self }
    /// Build the content for the current step, from zero. Only that step's
    /// panel is mounted. The steps become a tab list, and partial progress
    /// limits navigation unless [`allows_selecting_incomplete_steps`](Self::allows_selecting_incomplete_steps) is used.
    pub fn panels(mut self, build: impl for<'c> Fn(&mut crate::rx::Sub<'c, 'b>, usize) -> View<'c> + 'b) -> Self {
        self.panels = Some(Box::new(build));
        self
    }
    /// Name a step from an exposed element, after the wizard's completion announcement.
    pub fn step_labelled_by_ref(mut self, step: usize, target: Input<'b, Option<crate::view::ElementRef>>) -> Self {
        self.step_labels.retain(|(index, _)| *index != step);
        self.step_labels.push((step, target));
        self
    }
    /// Show Previous and Next controls, skipping disabled steps.
    pub fn navigation_buttons(mut self) -> Self { self.navigation_buttons = true; self }
    /// Name the step navigation for assistive technology.
    pub fn label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.label = Some(text.into()); self }
    /// Steps run down instead of across.
    pub fn vertical(mut self) -> Self { self.vertical = true; self }
}

impl<'b> From<Stepper<'b>> for View<'b> {
    fn from(s: Stepper<'b>) -> View<'b> {
        let Stepper { steps, value, vertical, completed, limit_navigation, navigation_buttons, panels, step_labels, label, disabled, id, style } = s;
        crate::rx::view(move |cx| {
            use crate::looks::{StepPhase, StepperOptions, StepperPart};
            use crate::strings::KitMessage;
            let value = cx.place(value);
            let get = move |cx: &Ctx<'b>| cx[value];
            let set = move |cx: &mut Ui<'b>, v: usize| cx[value] = v;

            let wizard = panels.is_some();
            let limit_navigation = limit_navigation.unwrap_or(wizard);
            let current = cx.derive(get);
            let disabled = cx.disabled_flag(disabled);
            let set: &'b dyn Fn(&mut Ui<'b>, usize) = cx.alloc(set);
            let look = move |part, phase| kit::<crate::looks::Stepper>(&StepperOptions { part, phase, vertical });
            let count = steps.len();
            let usable: &'b [bool] = cx.alloc(steps.iter().map(|s| !s.disabled).collect::<Vec<_>>());
            let completed = cx.derive(move |cx| match &completed {
                Some(f) => f(cx),
                None if limit_navigation || !wizard => (0..cx[current].min(count)).collect(),
                None => Vec::new(),
            });
            let frontier = cx.derive(move |cx| {
                let after = cx[completed].iter().copied().filter(|&i| i < count).max().map_or(0, |i| i + 1);
                (after..count).find(|&i| usable[i]).unwrap_or(count.saturating_sub(1))
            });
            let available = move |cx: &Ctx<'b>, at: usize| usable.get(at).copied().unwrap_or(false) && (!limit_navigation || at <= cx[frontier] || at == cx[current]);
            let next_from = move |cx: &Ctx<'b>, at: usize, forward: bool| {
                if forward { (at.saturating_add(1)..count).find(|&i| available(cx, i)) } else { (0..at.min(count)).rev().find(|&i| available(cx, i)) }
            };
            let next = move |cx: &Ctx<'b>, forward: bool| next_from(cx, cx[current], forward);
            let refs: Vec<_> = (0..count).map(|_| cx.node_ref()).collect();
            let refs: &'b [_] = cx.alloc(refs);
            let tab_stop = cx.derive(move |cx| {
                let current = cx[current];
                if available(cx, current) { Some(current) } else { (0..count).find(|&at| available(cx, at)) }
            });
            let mut panel_views = Vec::new();
            let mut panel_refs = alloc::vec![None; count];
            if let Some(panels) = panels {
                let panels = cx.alloc(panels);
                for (at, panel_ref) in panel_refs.iter_mut().enumerate() {
                    let target = cx.node_ref();
                    *panel_ref = Some(target);
                    panel_views.push(crate::rx::show(move |cx| cx[current] == at).then_element(move |crate::rx::Row { cx, .. }| {
                        let content = panels(cx, at);
                        div().role(Role::TabPanel).node_ref(target.within()).named_by_controller().child(content)
                    }));
                }
            }
            // The toolbar's look down; across, one line that never wraps (a
            // line between steps would dangle at a line's end), the lines
            // level with the markers' middles.
            let row = if vertical { div().look(&kit::<crate::looks::Toolbar>(&true)) } else { crate::rx::row().items_start().gap_1() };
            let row = row.role(if wizard { Role::TabList } else { Role::Toolbar }).aria_label(label.unwrap_or_else(|| KitMessage::Steps.into()));
            let mut bar = super::bars::roving_with_wrap(cx, row, vertical, disabled, !wizard && !limit_navigation);
            for (at, step) in steps.into_iter().enumerate() {
                let phase = move |cx: &Ctx<'b>| { let now = cx[current]; if at == now { StepPhase::Current } else if cx[completed].contains(&at) { StepPhase::Done } else { StepPhase::Next } };
                let off = step.disabled;
                // Its look by phase: the phase's look over the one for steps to come.
                let marker = div().look(&look(StepperPart::Marker, StepPhase::Next))
                    .style_with(move |cx, s| match phase(cx) { StepPhase::Next => s, now => { let mut s = s; s.refine(&look(StepperPart::Marker, now).base); s } })
                    .child(match step.icon {
                        Some(icon) => crate::rx::icon(icon).size(crate::style::Axes::BOTH, crate::style::px(14.0)).into_view(),
                        None => crate::rx::show(move |cx| phase(cx) == StepPhase::Done).then(|_| crate::rx::icon(crate::components::IconName::Check).size(crate::style::Axes::BOTH, crate::style::px(14.0)).into()).into_view(),
                    })
                    .child(if step.icon.is_none() {
                        crate::rx::show(move |cx| phase(cx) != StepPhase::Done).then(move |_| crate::rx::label(crate::rx::Text::data(alloc::format!("{}", at + 1))).into()).into_view()
                    } else { View::empty() });
                let mut text = div().look(&look(StepperPart::Text, StepPhase::Next)).child(div().look(&look(StepperPart::Title, StepPhase::Next)).child(step.title.element()));
                if let Some(d) = &step.description { text = text.child(div().look(&look(StepperPart::Description, StepPhase::Next)).child(d.element())); }
                let mut button = crate::rx::row().role(if wizard { Role::Tab } else { Role::Button }).focusable().look(&look(StepperPart::Step, StepPhase::Next))
                    .node_ref(refs[at]).aria_label(step.title.clone())
                    .aria_current(crate::a11y::CurrentKind::Step, move |cx| cx[current] == at)
                    .state(State::Selected, move |cx| phase(cx) == StepPhase::Current)
                    .child(marker).child(text);
                let labelled_by = step_labels.iter().find(|(index, _)| *index == at).map(|(_, source)| *source);
                if wizard {
                    button = button.tab_stop(move |cx| !disabled.holds(cx) && cx[tab_stop] == Some(at));
                    let title = step.title.clone();
                    button = button.aria_label_with(move |cx| {
                        let prefix = match phase(cx) {
                            StepPhase::Current => None,
                            StepPhase::Done => Some(KitMessage::StepCompleted.into()),
                            StepPhase::Next => Some(KitMessage::StepIncomplete.into()),
                        };
                        let has_source = labelled_by.and_then(|source| cx[source]).is_some();
                        crate::rx::text_input::joined(prefix.as_ref(), (!has_source).then_some(&title))
                    });
                    if let Some(target) = panel_refs[at] { button = button.aria_controls(target); }
                }
                if let Some(source) = labelled_by {
                    button = if wizard { button.aria_labelled_by_ref_with_own(source) } else { button.aria_labelled_by_ref(source) };
                }
                let when_disabled: &'b StyleRefinement = cx.alloc(look(StepperPart::Step, StepPhase::Next).disabled);
                if off {
                    button = button.state(State::Disabled, |_| true).style_with(move |_, s| { let mut s = s.opacity(0.5); s.refine(when_disabled); s });
                } else {
                    button = button.cursor_pointer()
                        .state(State::Disabled, move |cx| disabled.holds(cx) || !available(cx, at))
                        .style_with(move |cx, s| if disabled.holds(cx) || !available(cx, at) { let mut s = s.opacity(0.5); s.refine(when_disabled); s } else { s })
                        .on(crate::rx::Click, move |cx, _| if !disabled.holds(cx) && available(cx, at) { set(cx, at) });
                }
                // A line to the next step, done once this one is: below the
                // step when down; across, between the steps, the lines
                // sharing the room the steps leave equally.
                let line = (at + 1 < count).then(|| div().look(&look(StepperPart::Line, StepPhase::Next)).style_with(move |cx, s| { let mut s = s; if cx[completed].contains(&at) { s.refine(&look(StepperPart::Line, StepPhase::Done).base); } s }));
                if vertical {
                    let mut item = div().look(&look(StepperPart::Item, StepPhase::Next)).child(button);
                    if let Some(line) = line { item = item.child(line); }
                    bar = bar.child(item);
                } else {
                    bar = bar.child(button);
                    if let Some(line) = line { bar = bar.child(line.flex_1()); }
                }
            }
            // Where even whole words do not fit, it scrolls sideways
            // rather than spill over its neighbors.
            let mut root = div();
            root = if vertical { root.child(bar) } else { root.scroll_x().child(bar) };
            for panel in panel_views { root = root.child(panel); }
            if navigation_buttons {
                let mut nav = |forward| {
                    let control = cx.node_ref();
                    Button::new(if forward { KitMessage::Next } else { KitMessage::Previous }).node_ref(control)
                        .disabled(move |cx| disabled.holds(cx) || next(cx, forward).is_none())
                        .on_click(move |cx| {
                            if disabled.holds(cx) { return; }
                            let Some(at) = next(cx, forward) else { return };
                            let focused = cx[control].filter(|el| el.is_focused());
                            set(cx, at);
                            if let Some(focused) = focused {
                                cx.on_settled(move |cx| {
                                    if cx[current] == at && next(cx, forward).is_none()
                                        && crate::graph::with(|graph| graph.focus.focused.is_none_or(|el| el == focused.0)).unwrap_or(false)
                                        && let Some(el) = cx[refs[at]]
                                    {
                                        el.focus();
                                    }
                                });
                            }
                        })
                };
                root = root.child(crate::rx::row().justify_between().child(nav(false)).child(nav(true)));
            }
            root.take_app_style(&style);
            root.id = id;
            root
        })
    }
}

/// A read-only list of steps in a process. A selected step is current;
/// preceding steps are complete. An absent/out-of-range selection leaves
/// every step incomplete. No step takes keyboard focus.
pub struct ProgressList<'b> {
    current: Rule<'b, Option<usize>>,
    steps: Vec<Step>,
    contents: alloc::collections::BTreeMap<usize, ProgressListItemContent<'b>>,
    label: Option<crate::rx::Text>,
    style: StyleRefinement,
}
impl<'b> ProgressList<'b> {
    /// Track the current step; `None` or an out-of-range index marks no progress.
    pub fn new(current: impl Fn(&Ctx<'b>) -> Option<usize> + 'b) -> Self { Self { current: Box::new(current), steps: Vec::new(), contents: Default::default(), label: None, style: StyleRefinement::default() } }
    /// Append the displayed steps in workflow order.
    pub fn steps(mut self, steps: impl IntoIterator<Item = Step>) -> Self { self.steps.extend(steps); self }
    /// Replace a step's marker with app content, numbered from zero.
    pub fn step_content(mut self, index: usize, content: ProgressListItemContent<'b>) -> Self {
        self.contents.insert(index, content);
        self
    }
    /// Set the accessible name of the progress list.
    pub fn label(mut self, label: impl Into<crate::rx::Text>) -> Self { self.label = Some(label.into()); self }
}
impl Styled for ProgressList<'_> { fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style } }
impl<'b> From<ProgressList<'b>> for View<'b> {
    fn from(list: ProgressList<'b>) -> Self {
        crate::rx::view(move |cx| {
            let ProgressList { current, steps, mut contents, label, style } = list;
            use crate::looks::{StepPhase, StepperOptions, StepperPart};
            use crate::strings::KitMessage;
            let current = cx.derive(current);
            let count = steps.len();
            let look = move |part, phase| kit::<crate::looks::Stepper>(&StepperOptions { part, phase, vertical: true });
            let mut root = div().gap_3().role(Role::List).aria_label(label.unwrap_or_else(|| KitMessage::Steps.into()));
            for (at, step) in steps.into_iter().enumerate() {
                let phase = move |cx: &Ctx<'b>| match cx[current].filter(|&i| i < count) {
                    Some(i) if i == at => StepPhase::Current,
                    Some(i) if i > at => StepPhase::Done,
                    _ => StepPhase::Next,
                };
                let phase_name = move |cx: &Ctx<'b>| match phase(cx) {
                    StepPhase::Done => KitMessage::StepCompleted,
                    StepPhase::Current => KitMessage::StepCurrent,
                    StepPhase::Next => KitMessage::StepIncomplete,
                };
                let marker = if let Some(content) = contents.remove(&at) {
                    content.marker(Some(Box::new(phase_name)))
                } else {
                    div().look(&look(StepperPart::Marker, StepPhase::Next)).role(Role::Image)
                        .aria_label_with(phase_name)
                        .style_with(move |cx, mut s| { s.refine(&look(StepperPart::Marker, phase(cx)).base); s })
                        .child(crate::rx::show(move |cx| phase(cx) == StepPhase::Done).then(|_| crate::rx::icon(crate::components::IconName::Check).into()))
                        .child(crate::rx::show(move |cx| phase(cx) != StepPhase::Done).then(move |_| crate::rx::label(crate::rx::Text::data(alloc::format!("{}", at + 1))).into()))
                };
                let mut words = div().gap_1().child(step.title.element());
                if let Some(d) = step.description { words = words.child(d.element()); }
                root = root.child(crate::rx::row().items_center().gap_2().role(Role::ListItem).aria_label(step.title)
                    .aria_current(crate::a11y::CurrentKind::Step, move |cx| phase(cx) == StepPhase::Current)
                    .aria_set_position(at + 1, count)
                    .child(marker).child(words));
            }
            root.take_app_style(&style);
            root
        })
    }
}

/// A non-focusable marker read as one image. A [`ProgressList`] reads
/// its step's status before this marker's name.
pub struct ProgressListItemContent<'b> {
    text: crate::rx::Text,
    label: Option<crate::rx::Text>,
    sources: [Option<Input<'b, Option<crate::view::ElementRef>>>; 2],
    style: StyleRefinement,
}

impl<'b> ProgressListItemContent<'b> {
    /// The marker text. It supplies the name unless another name is given.
    pub fn new(text: impl Into<crate::rx::Text>) -> Self {
        Self { text: text.into(), label: None, sources: [None, None], style: StyleRefinement::default() }
    }
    /// Use a separate accessible label before any referenced names.
    pub fn label(mut self, label: impl Into<crate::rx::Text>) -> Self { self.label = Some(label.into()); self }
    /// Read the exposed label element after the marker's own label.
    pub fn labelled_by_ref(mut self, label: Input<'b, Option<crate::view::ElementRef>>) -> Self {
        self.sources = [Some(label), None];
        self
    }
    /// Read two exposed label elements in the order supplied.
    pub fn labelled_by_refs(mut self, first: Input<'b, Option<crate::view::ElementRef>>, second: Input<'b, Option<crate::view::ElementRef>>) -> Self {
        self.sources = [Some(first), Some(second)];
        self
    }

    fn marker(self, state: Option<Rule<'b, crate::strings::KitMessage>>) -> Element<'b> {
        let Self { text, label, sources, style } = self;
        let in_list = state.is_some();
        let include_own = in_list || label.is_some();
        let mut marker = div().role(Role::Image).child(div().role(Role::Presentation).child(text.element()))
            .aria_label_with(move |cx| {
                let state = state.as_ref().map(|state| state(cx).into());
                let referenced = sources.iter().flatten().any(|&source| cx[source].is_some());
                let own = label.as_ref().or_else(|| (!in_list || !referenced).then_some(&text));
                crate::rx::text_input::joined(state.as_ref(), own)
            });
        marker = match sources {
            [Some(first), Some(second)] => marker.aria_labelled_by_refs(first, second),
            [Some(first), None] => marker.aria_labelled_by_ref(first),
            _ => marker,
        };
        marker.semantics_part().declared.label_source_keeps_own = include_own;
        marker.take_app_style(&style);
        marker
    }
}

impl Styled for ProgressListItemContent<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> From<ProgressListItemContent<'b>> for View<'b> {
    fn from(content: ProgressListItemContent<'b>) -> Self {
        crate::rx::view(move |_| content.marker(None))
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
    label: Option<crate::rx::Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for OtpInput<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> OtpInput<'b> {
    /// A 6-digit code input bound to `value`.
    pub fn new(value: impl super::IntoBinding<'b, String>) -> Self { OtpInput { value: value.into_binding(), length: 6, masked: false, complete: None, label: None, id: None, style: StyleRefinement::default() } }
    /// How many digits (6 unless set).
    pub fn length(mut self, length: usize) -> Self { self.length = length.max(1); self }
    /// Shows a dot for each digit.
    pub fn masked(mut self) -> Self { self.masked = true; self }
    /// Runs with the code when its last digit is typed or pasted.
    pub fn on_complete(mut self, f: impl Fn(&mut Ui<'b>, &str) + 'b) -> Self { self.complete = Some(Box::new(f)); self }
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
            let start = cx[value].clone();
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
            let mut input = crate::rx::text_input::TextInput::new(draft).node_ref(field).input_kind(crate::editing::InputKind::Numeric);
            input = input.label(name.clone().unwrap_or_else(|| crate::rx::Text::from(crate::strings::KitMessage::OneTimeCode)));
            let mut cells = crate::rx::row().look(&look(OtpPart::Root))
                .on(crate::rx::FocusWithin, move |cx, &on| cx[focused] = on)
                .on(crate::rx::MouseDown(crate::events::MouseButton::Left), move |cx, _| if let Some(el) = cx[field] { el.focus() });
            // A look's selected style, on the box the next digit goes in.
            let when_active: &'b StyleRefinement = cx.alloc(look(OtpPart::Cell).selected);
            for at in 0..length {
                // The box the next digit goes in (the last, once full).
                let active = move |cx: &Ctx<'b>| cx[focused] && cx[draft].chars().count().min(length - 1) == at;
                cells = cells.child(crate::rx::row().look(&look(OtpPart::Cell))
                    .style_with(move |cx, s| if active(cx) { let mut s = s; s.refine(&when_active); s } else { s })
                    .child(crate::rx::text(move |cx| crate::rx::Text::data(match cx[draft].chars().nth(at) { Some(_) if masked => String::from("•"), Some(c) => c.to_string(), None => String::new() }))));
            }
            // The field itself, invisible over the boxes: it takes the keys,
            // the input method and the clipboard, and is what assistive
            // technology reads.
            let mut root = cells.child(div().opacity(0.0).overflow_hidden().child(input).place(crate::rx::At::overlay(|at| at.inset_0())));
            root.take_app_style(&style);
            root.id = id;
            root
        })
    }
}

controls! {
    { [] Step => description: description }
    { ['b] Rating<'b> => value(usize): value; id: id; disabled: disabled; label: label }
    { ['b] Stepper<'b> => value(usize): value; id: id; disabled: disabled }
    { ['b] OtpInput<'b> => value(String): value; id: id; label: label }
}
