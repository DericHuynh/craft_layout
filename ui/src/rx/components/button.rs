//! Buttons: `Button`, `Toggle`, `ButtonGroup`.

#[allow(unused_imports)]
#[allow(unused_imports)]
use super::{Control, Disable};
use super::*;
#[allow(unused_imports)]
use crate::rx::{Sub};
use crate::rx::{Input};

/// An action with a visible label. Use a message for translated text, or
/// [`Text::untranslated`](crate::rx::Text::untranslated) for a fixed label.
/// See [`ButtonGroup`] for a set of actions or selectable options.
///
/// ```
/// use craft_ui::{prelude::*, rx::components::Button};
/// let _ = Button::new(KitMessage::Ok).primary().on_click(|_| {});
/// ```
///
/// The compiler flags a misspelled method or a value of the wrong type
/// at the call site.
///
/// ```compile_fail
/// use craft_ui::rx::{Text, components::Button};
/// let _ = Button::new(Text::untranslated("Save")).primry();
/// ```
///
/// ```compile_fail
/// use craft_ui::rx::{Text, components::Button};
/// let _ = Button::new(Text::untranslated("Save")).with_size("large");
/// ```
///
/// ```
/// use craft_ui::rx::{Text, components::Button};
/// use craft_ui::components::Size;
/// let _ = Button::new(Text::untranslated("Save")).with_size(Size::Large);
/// ```
pub struct Button<'b> {
    label: Option<crate::rx::Text>,
    /// An icon before the label (alone: an icon button), as drawn and named.
    icon: Option<crate::components::Glyph>,
    /// A chevron after the label: it opens a menu.
    caret: bool,
    /// A tooltip; an icon button's name.
    tooltip: Option<crate::rx::Text>,
    /// While it holds: a spinner in place of the icon, and not clickable.
    loading: Option<super::Prop<'b, bool>>,
    /// A label that follows cells.
    label_with: Option<Box<dyn Fn(&Ctx<'b>) -> crate::rx::Text + 'b>>,
    variant: ButtonVariant,
    outline: bool,
    size: Option<Size>,
    compact: bool,
    disabled: Option<super::Prop<'b, bool>>,
    selected: Option<super::Prop<'b, bool>>,
    on_click: Option<Box<dyn Fn(&mut Ui<'b>, &crate::events::ClickEvent) + 'b>>,
    /// The action it runs, whose availability disables it.
    action: Option<crate::name::NameId>,
    /// A part of its component (`<id> / Part::..`).
    part: Option<crate::name::Part>,
    node_ref: Option<Input<'b, Option<crate::view::ElementRef>>>,
    id: Option<crate::name::NameId>,
    /// Where it was built (`Button::new`'s caller), for the inspector.
    made_at: &'static core::panic::Location<'static>,
    style: StyleRefinement,
    more: More<'b>,
}

/// A button's rarer properties.
#[derive(Default)]
struct More<'b> {
    /// Arbitrary views beside the caption. Ordinary icon buttons still use
    /// the dedicated glyph path and never allocate these slots.
    slots: Option<Box<ButtonSlots<'b>>>,
    /// A toggle button's state (`aria-pressed`).
    pressed: Option<super::Prop<'b, bool>>,
    /// The current item of its set (`aria-current`).
    current: Option<super::Prop<'b, bool>>,
    /// What a long press does, after how long, and how it is described.
    caps: crate::rx::Capabilities<'b>,
    long_press_description: Option<crate::rx::Text>,
    /// A press does not move focus to it.
    keeps_focus: bool,
    /// A press ends when the pointer leaves it.
    cancel_on_exit: bool,
    /// It takes focus as it mounts.
    auto_focus: bool,
    /// A click submits the form it is in.
    submit: bool,
    /// Its tooltip with its own timing.
    tooltip: Option<super::Tooltip>,
    /// Another role than a button's: a radio of a toggle group that
    /// chooses one (its pressed state then `aria-checked`).
    role: Option<Role>,
}

#[derive(Default)]
struct ButtonSlots<'b> {
    leading: Option<View<'b>>,
    trailing: Option<View<'b>>,
}

impl<'b> HasLeading<'b> for Button<'b> {
    fn leading(mut self, content: impl IntoView<'b>) -> Self {
        self.more.slots.get_or_insert_with(Default::default).leading = Some(content.into_view());
        self.icon = None;
        self
    }
}

impl<'b> HasTrailing<'b> for Button<'b> {
    fn trailing(mut self, content: impl IntoView<'b>) -> Self {
        self.more.slots.get_or_insert_with(Default::default).trailing = Some(content.into_view());
        self
    }
}

impl Styled for Button<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Button<'b> {
    #[track_caller]
    /// A button labelled `label`: a message (found by its key in any
    /// language, its tooltip the message's when it has one), or the
    /// user's words (`Text::data`).
    pub fn new(label: impl Into<crate::rx::Text>) -> Self {
        let label = label.into();
        let tooltip = label.tooltip_part();
        Button { made_at: core::panic::Location::caller(), label: Some(label), icon: None, caret: false, tooltip, loading: None, label_with: None, variant: ButtonVariant::Secondary, outline: false, size: None, compact: false, disabled: None, selected: None, on_click: None, action: None, part: None, node_ref: None, id: None, style: StyleRefinement::default(), more: More::default() }
    }
    /// A button with no words yet: one whose label follows cells
    /// ([`label_with`](Self::label_with)), or an icon named by its
    /// tooltip. An icon button with a fixed name is
    /// [`icon_only`](Self::icon_only).
    #[track_caller]
    pub fn blank() -> Self { Button { label: None, ..Button::new(crate::rx::Text::default()) } }
    /// An icon button, named by `message`: its accessible name and its
    /// tooltip (`Button::icon_only(IconName::Undo, EditMsg::Undo)`).
    #[track_caller]
    pub fn icon_only(icon: impl crate::components::IconKey, message: impl crate::name::Message) -> Self {
        let mut b = Button::blank().icon(icon);
        b.tooltip = Some(crate::rx::Text::from(message));
        b
    }
    /// In `variant`'s colors.
    pub fn with_variant(mut self, variant: ButtonVariant) -> Self { self.variant = variant; self }
    /// In the primary color: the main action.
    pub fn primary(self) -> Self { self.with_variant(ButtonVariant::Primary) }
    /// An icon before the label; with no label, an icon button, named by
    /// its icon's message. The kit's (`IconName`) or the app's own.
    pub fn icon(mut self, icon: impl crate::components::IconKey) -> Self {
        if let Some(slots) = &mut self.more.slots { slots.leading = None; }
        self.icon = Some(crate::components::Glyph::of(&icon));
        self
    }
    /// While `f` holds, a spinner in place of its icon, and it does not
    /// click (an action in flight).
    pub fn loading(self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.loading_by(super::Prop::Rule(boxed_rule(f))) }
    /// Follow the pending state of a field, input or derived value.
    pub fn loading_by(mut self, state: impl super::IntoFlag<'b>) -> Self { self.loading = Some(state.into_flag()); self }
    /// A label that follows cells: `label_with(|cx| if cx[more] { M::Less } else { M::More })`.
    pub fn label_with<T: Into<crate::rx::Text>>(mut self, f: impl Fn(&Ctx<'b>) -> T + 'b) -> Self { self.label_with = Some(boxed_rule(move |cx| f(cx).into())); self }
    /// A chevron after the label: the button opens a menu.
    pub fn dropdown_caret(mut self) -> Self { self.caret = true; self }
    /// A tooltip, shown after the hover delay; an icon button's name.
    pub fn tooltip(mut self, text: impl Into<crate::rx::Text>) -> Self { self.tooltip = Some(text.into()); self }
    /// A tooltip with its own timing ([`Tooltip`](super::Tooltip)); its
    /// words name an icon button as [`tooltip`](Self::tooltip)'s do.
    pub fn tooltip_with(mut self, tooltip: super::Tooltip) -> Self { self.tooltip = Some(tooltip.tip.clone()); self.more.tooltip = Some(tooltip); self }
    /// Named as a part of the component around it (`<id> / part`).
    pub fn part(mut self, part: crate::name::Part) -> Self { self.part = Some(part); self }
    /// Fills `slot` with a handle to the mounted button (to focus it).
    pub fn node_ref(mut self, slot: Input<'b, Option<crate::view::ElementRef>>) -> Self { self.node_ref = Some(slot); self }
    /// In the danger color: a destructive action.
    pub fn danger(self) -> Self { self.with_variant(ButtonVariant::Danger) }
    /// With no background until hovered.
    pub fn ghost(self) -> Self { self.with_variant(ButtonVariant::Ghost) }
    /// A bordered button with no fill.
    pub fn outline(mut self) -> Self { self.outline = true; self }
    /// With less padding, for tight rows and toolbars.
    pub fn compact(mut self) -> Self { self.compact = true; self }
    /// At `size` (its subtree's [`ControlSize`](crate::env::ControlSize),
    /// else medium): its height, padding and text size.
    pub fn with_size(mut self, size: Size) -> Self { self.size = Some(size); self }
    /// Pressed while `f` holds: a toggle button, on or off
    /// (`aria-pressed`), drawn as selected while on.
    pub fn pressed(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.more.pressed = Some(super::Prop::Rule(boxed_rule(f))); self }
    /// The current item of its set while `f` holds (`aria-current="page"`):
    /// the page shown, of a row of buttons that go to pages.
    pub fn current(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.more.current = Some(super::Prop::Rule(boxed_rule(f))); self }
    /// Runs `f` when it is pressed and held (the mouse's main button or a
    /// finger) for [`LONG_PRESS_MS`](crate::events::LONG_PRESS_MS): a long
    /// press, which then does not also click. Never from the keyboard.
    pub fn on_long_press(self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { crate::rx::Pressable::on_long_press(self, f) }
    /// How long a press is held before it is a long press, in milliseconds.
    pub fn long_press_threshold(mut self, ms: f64) -> Self { self.more.caps.set_threshold(ms); self }
    /// What assistive technology is told a long press does ("Long press
    /// to open the menu"), while it has one and is enabled.
    pub fn long_press_description(mut self, text: impl Into<crate::rx::Text>) -> Self { self.more.long_press_description = Some(text.into()); self }
    /// A press on it leaves focus where it is (React Aria's
    /// `preventFocusOnPress`); Tab still stops at it.
    pub fn keeps_focus(mut self) -> Self { self.more.keeps_focus = true; self }
    /// A press on it ends, without a click, when the pointer leaves it
    /// (React Aria's `shouldCancelOnPointerExit`).
    pub fn cancel_press_on_exit(mut self) -> Self { self.more.cancel_on_exit = true; self }
    /// It takes focus as it mounts (React Aria's `autoFocus`).
    pub fn auto_focus(mut self) -> Self { self.more.auto_focus = true; self }
    /// A click submits the [`Form`](super::Form) it is in (a `type="submit"`
    /// button): it runs the form's submit, which a native form's invalid
    /// field holds back.
    pub fn submit(mut self) -> Self { self.more.submit = true; self }
    /// Selected while `f` holds (a toggle group's chosen button).
    pub fn selected(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.selected = Some(super::Prop::Rule(boxed_rule(f))); self }
    /// Runs `f` when it is clicked.
    pub fn on_click(self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.on_click_event(move |cx, _| f(cx)) }
    /// On click, runs `action` (`keymap::Action`) as its shortcut would:
    /// the nearest handler for it from this button up (`.on(action, ..)`).
    /// One action, many ways in: a key, a menu item, a palette command,
    /// this button.
    /// Disabled while the action is not available (`cx.enable`).
    pub fn action(mut self, action: impl crate::keymap::Action) -> Self {
        let name = crate::keymap::action_name(&action);
        self.on_click = Some(Box::new(move |_, _| crate::rx::queue_action(name)));
        self.action = Some(name);
        self
    }
    /// A button named by its action's own words ([`NamedAction`](crate::rx::NamedAction))
    /// that runs it ([`action`](Self::action)).
    #[track_caller]
    pub fn of(action: impl crate::rx::NamedAction) -> Self {
        let button = Button::new(action.label());
        let button = if let Some(icon) = action.icon() { button.icon(icon) } else { button };
        button.action(action)
    }
    /// Custom visual content with a required accessible name. Keeps the
    /// normal button's keyboard activation, focus ring and disabled state.
    /// Supply noninteractive content to avoid nesting controls.
    #[track_caller]
    pub fn custom(name: impl Into<crate::rx::Text>, content: impl IntoView<'b>) -> Self {
        crate::rx::Accessible::accessibility_label(Button::blank().leading(content), name)
    }
    /// `on_click`, with the event: where, which modifiers, `stop_propagation`.
    pub fn on_click_event(mut self, f: impl Fn(&mut Ui<'b>, &crate::events::ClickEvent) + 'b) -> Self {
        self.on_click = Some(Box::new(move |cx, event| craft_planes::hot::call(|| f(cx, event))));
        self
    }
}

/// An action button named by the same localized label as its menu and
/// palette entries. Actions without an icon keep their visible label.
pub struct IconButton;

impl IconButton {
    /// Build a regular `Button` so variants, IDs and capabilities compose.
    #[track_caller]
    pub fn new<'b>(action: impl crate::rx::NamedAction) -> Button<'b> {
        match action.icon() {
            Some(icon) => Button::blank().icon(icon).tooltip(action.label()).action(action),
            None => Button::new(action.label()).action(action),
        }
    }
}

capabilities!(Button, more.caps => Focusable, Pressable);

impl<'b> crate::rx::Component<'b> for Button<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let Button { label: text, icon, caret, tooltip, loading, label_with, variant, outline, size, compact, disabled, selected, on_click, action, part, node_ref, id, made_at, style, more } = self;
        let More { slots, pressed, current, mut caps, long_press_description, keeps_focus, cancel_on_exit, auto_focus, role, submit, tooltip: timed } = more;
        let icon_only = slots.as_ref().is_none_or(|s| s.trailing.is_none()) && icon.is_some() && text.as_ref().is_none_or(|t| t.is_empty()) && label_with.is_none();
        let size = crate::env::control_size(cx, size).unwrap_or(Size::Medium);
        let options = crate::looks::ButtonOptions { variant, outline, size, compact, icon_only };
        // Made again where its style is computed if the theme's
        // control metrics change after it is built.
        let (look, make_look) = crate::recipe::ambient_look_maker::<crate::looks::Button>(&options);
        let (when_disabled, when_selected) = (look.disabled.clone(), look.selected.clone());
        // The states, shared by the style, assistive technology and the
        // click. Loading counts as disabled.
        let (loading, disabled, selected, pressed, current) = (cx.flag(loading), cx.disabled_flag(disabled), cx.flag(selected), cx.flag(pressed), cx.flag(current));
        let toggle = pressed.0.is_some();
        let off = move |cx: &Ctx<'b>| disabled.holds(cx) || loading.holds(cx) || action.is_some_and(|name| !crate::rx::enabled(cx, name));
        let mut root: Element<'b> = div()
            .made_at(made_at)
            .role(role.unwrap_or(Role::Button))
            .focusable()
            .look(&look)
            .live_look(make_look, &style)
            .style_with(move |cx, s| {
                let mut s = s;
                if off(cx) { s.refine(&when_disabled) }
                if selected.holds(cx) || pressed.holds(cx) { s.refine(&when_selected) }
                s
            })
            .state(State::Disabled, off)
            .state(State::Selected, move |cx| selected.holds(cx));
        if toggle { root = root.state(State::Checked, move |cx| pressed.holds(cx)); }
        if current.0.is_some() { root = root.state(State::Current, move |cx| current.holds(cx)); }
        if keeps_focus { root = root.keeps_focus_on_press(); }
        if cancel_on_exit { root = root.cancel_press_on_exit(); }
        if auto_focus { root = root.auto_focus(); }
        // A pending button is busy: disabled to presses, but it keeps
        // focus (React Aria's `isPending`).
        if loading.0.is_some() { root = root.state(State::Busy, move |cx| loading.holds(cx)); }
        if caps.has_long_press() {
            if let Some(text) = long_press_description {
                root = root.aria_description_with(move |cx| if off(cx) { crate::rx::Text::default() } else { text.clone() });
            }
        }
        let icon_name = icon.as_ref().map(|g| g.label.clone());
        let drawn = icon.as_ref().map(|g| (g.path, g.mirrored));
        let spinning = loading.0.is_some();
        if spinning { root = root.child(crate::rx::show(move |cx| loading.holds(cx)).then(|_| spinner().into())); }
        if let Some((path, mirrored)) = drawn {
            root = root.child(if spinning { View::from(crate::rx::show(move |cx| !loading.holds(cx)).then(move |_| crate::rx::glyph(path, mirrored).into())) } else { View::from(crate::rx::glyph(path, mirrored)) });
        }
        let mut trailing = None;
        if let Some(slots) = slots {
            if let Some(leading) = slots.leading {
                root = root.child(if spinning {
                    div().style_with(move |cx, s| if loading.holds(cx) { s.hidden() } else { s }).child(leading).into()
                } else { leading });
            }
            trailing = slots.trailing;
        }
        // The label keeps to one line, as the old button's.
        if let Some(f) = label_with { root = root.child(div().text_no_wrap().child(crate::rx::text(f))); }
        else if let Some(text) = text.filter(|t| !t.is_empty()) { root = root.child(div().text_no_wrap().child(text.element())); }
        if let Some(trailing) = trailing { root = root.child(trailing); }
        if caret { root = root.child(crate::rx::icon(crate::components::IconName::ChevronDown).opacity(0.6)); }
        // An icon button always has a name: its tooltip's, else its icon's.
        match (icon_only, &tooltip, icon_name) {
            (true, Some(tip), _) => root = root.aria_label(tip.clone()),
            (true, None, Some(name)) => root = root.aria_label(name),
            _ => {}
        }
        root.take_app_style(&style);
        if let Some(part) = part { root = root.part(part); }
        if let Some(slot) = node_ref { root = root.node_ref(slot); }
        if let Some(id) = id { root.id = Some(id); }
        // A submit button submits its form after its click, as Enter
        // in a field does.
        let form = submit.then(super::form_here).flatten();
        if form.is_some() { root = root.submits(); }
        let press = caps.take_press();
        if on_click.is_some() || press.is_some() || form.is_some() {
            root = root.on(crate::rx::Click, move |cx, event| if !off(cx) {
                if let Some(click) = &on_click { click(cx, event) }
                if let Some(f) = &press { f(cx); }
                if let Some(form) = form { form.submit(cx) }
            });
        }
        let root = caps.apply_when(root, move |cx| !off(cx));
        match (timed, tooltip) {
            (Some(t), _) => t.on(root),
            (None, Some(tip)) => with_tooltip(root, tip.clone()),
            (None, None) => root.into(),
        }
    }
}


/// A button that stays pressed while a cell is true, after the kit's
/// `Toggle`: a ghost button, selected while on.
pub struct Toggle<'b> { button: Button<'b>, checked: super::Binding<'b, bool> }

/// Styles its button.
impl<'b> HasLeading<'b> for Toggle<'b> {
    fn leading(mut self, content: impl IntoView<'b>) -> Self {
        self.button = self.button.leading(content);
        self
    }
}

impl<'b> HasTrailing<'b> for Toggle<'b> {
    fn trailing(mut self, content: impl IntoView<'b>) -> Self {
        self.button = self.button.trailing(content);
        self
    }
}

impl Styled for Toggle<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { self.button.style_mut() }
}

impl<'b> Toggle<'b> {
    /// A toggle that is on while `checked` holds, and flips it when pressed.
    pub fn new(checked: impl super::IntoBinding<'b, bool>) -> Self { Toggle { button: Button::blank().ghost(), checked: checked.into_binding() } }
    /// An icon before its label, or alone.
    pub fn icon(mut self, icon: impl crate::components::IconKey) -> Self { self.button = self.button.icon(icon); self }
    /// Bordered, with no fill.
    pub fn outline(mut self) -> Self { self.button.outline = true; self }
}

capabilities!(Toggle, button.more.caps => Focusable, Pressable);

impl<'b> crate::rx::Component<'b> for Toggle<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let t = self;
        let checked = cx.place(t.checked);
        t.button.pressed(move |cx| cx[checked]).on_click(move |cx| { let next = !cx[checked]; cx[checked] = next; })
    }
}

/// Buttons joined edge to edge. Use [`child`](Self::child) for independent
/// actions and [`option`](Self::option) for values users can select.
///
/// * [`selected`](Self::selected) binds one `V`. Each option becomes a
///   [radio](crate::a11y::Role::Radio) in a radio group. Test it with
///   `app.radio(name).click().expect_state(State::Checked, true)`.
/// * [`selected_all`](Self::selected_all) binds a `Vec<V>`. Options stay
///   [buttons](crate::a11y::Role::Button) in a toolbar. Each press toggles
///   one value. Use `app.button(name)` to target it.
///
/// In both selection modes, arrow keys move focus among enabled controls.
/// `on_change` receives the chosen values as a slice in option order.
#[doc(alias = "ToggleButtonGroup")]
pub struct ButtonGroup<'b, V: 'static> {
    metadata: crate::rx::Metadata,
    buttons: Vec<(Option<V>, Button<'b>)>,
    choosing: Option<Choosing<'b, V>>,
    change: Option<super::Change<'b, [V]>>,
    /// What assistive technology calls the group.
    label: Option<crate::rx::Text>,
    disabled: Option<super::Prop<'b, bool>>,
    variant: Option<ButtonVariant>,
    outline: bool,
    compact: bool,
    vertical: bool,
    /// Every button's size, unless it has its own.
    size: Option<Size>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

/// How a group's options are chosen.
enum Choosing<'b, V: 'static> {
    /// One at a time.
    One(super::Binding<'b, V>),
    /// Any number, each pressed on and off.
    Many(super::Binding<'b, Vec<V>>),
}

impl<V: 'static> Styled for ButtonGroup<'_, V> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, V: Clone + PartialEq + 'static> ButtonGroup<'b, V> {
    /// An empty group.
    pub fn new() -> Self { ButtonGroup { metadata: Default::default(), buttons: Vec::new(), choosing: None, change: None, label: None, disabled: None, variant: None, outline: false, compact: false, vertical: false, size: None, id: None, style: StyleRefinement::default() } }
    /// A plain button, not one of the options.
    pub fn child(mut self, button: Button<'b>) -> Self { self.buttons.push((None, button)); self }
    /// A button that chooses `value`.
    pub fn option(mut self, value: V, button: Button<'b>) -> Self { self.buttons.push((Some(value), button)); self }
    /// Choose one value. Each [`option`](Self::option) exposes `Role::Radio`
    /// and the matching option reports `State::Checked`.
    pub fn selected(mut self, value: impl super::IntoBinding<'b, V>) -> Self { self.choosing = Some(Choosing::One(value.into_binding())); self }
    /// Toggle multiple values. Each [`option`](Self::option) exposes
    /// `Role::Button`. Pressing one updates the list in option order.
    pub fn selected_all(mut self, values: impl super::IntoBinding<'b, Vec<V>>) -> Self { self.choosing = Some(Choosing::Many(values.into_binding())); self }
    /// Every button in the primary color.
    pub fn primary(mut self) -> Self { self.variant = Some(ButtonVariant::Primary); self }
    /// Every button with no background until hovered.
    pub fn ghost(mut self) -> Self { self.variant = Some(ButtonVariant::Ghost); self }
    /// Every button bordered, with no fill.
    pub fn outline(mut self) -> Self { self.outline = true; self }
    /// Every button with less padding.
    pub fn compact(mut self) -> Self { self.compact = true; self }
    /// The buttons stacked top to bottom, as wide as the widest.
    pub fn vertical(mut self) -> Self { self.vertical = true; self }
}

impl<V: Clone + PartialEq + 'static> Default for ButtonGroup<'_, V> {
    fn default() -> Self { Self::new() }
}

accessible!([V: Clone + PartialEq + 'static] ButtonGroup<V>, metadata);

impl<'b, V: Clone + PartialEq + 'static> crate::rx::Component<'b> for ButtonGroup<'b, V> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let ButtonGroup { metadata, buttons, choosing, change, label, disabled, variant, outline, compact, vertical, size, id, style } = self;
        let one = matches!(choosing, Some(Choosing::One(_)));
        let toggles = choosing.is_some();
        let build = move |cx: &mut crate::rx::Ui<'b>| {
            // Whether an option is chosen, read by its button; and what
            // pressing it does.
            type Chosen<'b, V> = &'b dyn Fn(&Ctx<'b>, &V) -> bool;
            type Press<'b, V> = &'b dyn Fn(&mut Ui<'b>, &V);
            let choosing: Option<(Chosen<'b, V>, Press<'b, V>)> = match choosing {
                None => None,
                Some(Choosing::One(model)) => {
                    let model = model.reporting(change, |f, cx, v| f(cx, core::slice::from_ref(v)));
                    let value = cx.place(model);
                    let chosen = cx.derive(move |cx| cx[value].clone());
                    Some((cx.alloc(move |cx: &Ctx<'b>, v: &V| cx[chosen] == *v), cx.alloc(move |cx: &mut Ui<'b>, v: &V| cx[value] = v.clone())))
                }
                Some(Choosing::Many(model)) => {
                    let model = model.reporting(change, |f, cx, v| f(cx, v));
                    let values = cx.place(model);
                    let order: &'b [V] = cx.alloc(buttons.iter().filter_map(|(v, _)| v.clone()).collect::<Vec<V>>());
                    Some((cx.alloc(move |cx: &Ctx<'b>, v: &V| cx[values].contains(v)), cx.alloc(move |cx: &mut Ui<'b>, v: &V| {
                        // The options chosen now, but for the one pressed.
                        let next: Vec<V> = order.iter().filter(|o| cx[values].contains(o) != (*o == v)).cloned().collect();
                        cx[values] = next;
                    })))
                }
            };
            let count = buttons.len();
            let mut group = if vertical { crate::rx::div().items_stretch() } else { crate::rx::row().items_center() };
            for (index, (value, mut button)) in buttons.into_iter().enumerate() {
                if let Some(variant) = variant { button.variant = variant; }
                if button.size.is_none() { button.size = size; }
                button.outline |= outline;
                button.compact |= compact;
                if let (Some(value), Some((chosen, press))) = (value, choosing) {
                    let inner = button.on_click.take();
                    let value: &'b V = cx.alloc(value);
                    // A radio checked, or a toggle pressed, while chosen.
                    if one { button.more.role = Some(Role::Radio); }
                    button = button.pressed(move |cx| chosen(cx, value)).on_click_event(move |cx, event| {
                        press(cx, value);
                        if let Some(inner) = &inner { inner(cx, event); }
                    });
                }
                // Joined: no rounding where buttons meet, and their borders
                // overlapping.
                let (first, last) = (index == 0, index + 1 == count);
                group = if vertical {
                    if !first { button = button.rounded_t_none(); }
                    if !last { button = button.rounded_b_none(); }
                    if first { group.child(button) } else { group.child(div().child(button).mt_neg_px()) }
                } else {
                    if !first { button = button.rounded_l_none(); }
                    if !last { button = button.rounded_r_none(); }
                    if first { group.child(button) } else { group.child(div().child(button).ml_neg_px()) }
                };
            }
            // Choosing, a radio group or a toolbar whose arrows move focus.
            if toggles {
                let off = cx.disabled_flag(None);
                group = super::bars::roving(cx, group.role(if one { Role::RadioGroup } else { Role::Toolbar }), vertical, off)
                    .state(State::Disabled, move |cx| off.holds(cx));
            }
            if let Some(label) = &label { group = group.aria_label(label.clone()); }
            group.take_app_style(&style);
            group.id = id;
            metadata.apply(group)
        };
        super::with_disabled(cx, disabled, build)
    }
}

controls! {
    { Button => id: id; disabled: disabled; label: label; size: size }
    { Toggle => value(bool): checked; id: button.id; disabled: button.disabled; label: button.label; size: button.size }
    { [V: Clone + PartialEq + 'static] ButtonGroup<V> => reports([V]): change; id: id; size: size; label: label; disabled: disabled }
}
