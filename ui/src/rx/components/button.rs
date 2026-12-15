//! Buttons: `Button`, `Toggle`, `ButtonGroup`.

#[allow(unused_imports)]
#[allow(unused_imports)]
use super::{Control, Disable};
use super::*;
#[allow(unused_imports)]
use crate::rx::{IntoView, Sub};
use crate::rx::{Input};

/// A button: a label, a variant and a size, after the kit's `Button`.
///
/// ```ignore
/// Button::new("Save").primary().on_click(|cx| vm.save(cx))
/// ```
///
/// Properties are methods and values are types, so a mistyped property or
/// a value of the wrong kind stops the build at the call:
///
/// ```compile_fail
/// use craft_ui::rx::components::Button;
/// let _ = Button::new("Save").primry();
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
    size: Size,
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
        Button { made_at: core::panic::Location::caller(), label: Some(label), icon: None, caret: false, tooltip, loading: None, label_with: None, variant: ButtonVariant::Secondary, outline: false, size: Size::Medium, compact: false, disabled: None, selected: None, on_click: None, action: None, part: None, node_ref: None, id: None, style: StyleRefinement::default() }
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
    pub fn icon(mut self, icon: impl crate::components::IconKey) -> Self { self.icon = Some(crate::components::Glyph::of(&icon)); self }
    /// While `f` holds, a spinner in place of its icon, and it does not
    /// click (an action in flight).
    pub fn loading(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.loading = Some(super::Prop::Rule(Box::new(f))); self }
    /// A label that follows cells: `label_with(|cx| if cx[more] { M::Less } else { M::More })`.
    pub fn label_with<T: Into<crate::rx::Text>>(mut self, f: impl Fn(&Ctx<'b>) -> T + 'b) -> Self { self.label_with = Some(Box::new(move |cx| f(cx).into())); self }
    /// A chevron after the label: the button opens a menu.
    pub fn dropdown_caret(mut self) -> Self { self.caret = true; self }
    /// A tooltip, shown after the hover delay; an icon button's name.
    pub fn tooltip(mut self, text: impl Into<crate::rx::Text>) -> Self { self.tooltip = Some(text.into()); self }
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
    /// At `size` (medium by default): its height, padding and text size.
    pub fn with_size(mut self, size: Size) -> Self { self.size = size; self }
    /// Selected while `f` holds (a toggle, the chosen option).
    pub fn selected(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.selected = Some(super::Prop::Rule(Box::new(f))); self }
    /// Runs `f` when it is clicked.
    pub fn on_click(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.on_click = Some(Box::new(move |cx, _| f(cx))); self }
    /// On click, runs `action` (`keymap::Action`) as its shortcut would:
    /// the nearest handler for it from this button up (`.on(action, ..)`).
    /// One action, many ways in: a key, a menu item, a palette command,
    /// this button.
    /// Disabled while the action is not available (`cx.enable`).
    pub fn action(mut self, action: impl crate::keymap::Action) -> Self {
        let name = crate::name::intern(&action);
        self.on_click = Some(Box::new(move |_, _| crate::rx::queue_action(name)));
        self.action = Some(name);
        self
    }
    /// A button named by its action's own words ([`NamedAction`](crate::rx::NamedAction))
    /// that runs it ([`action`](Self::action)).
    #[track_caller]
    pub fn of(action: impl crate::rx::NamedAction) -> Self { Button::new(action.label()).action(action) }
    /// `on_click`, with the event: where, which modifiers, `stop_propagation`.
    pub fn on_click_event(mut self, f: impl Fn(&mut Ui<'b>, &crate::events::ClickEvent) + 'b) -> Self { self.on_click = Some(Box::new(f)); self }
}

impl<'b> From<Button<'b>> for View<'b> {
    fn from(button: Button<'b>) -> View<'b> {
        let Button { label: text, icon, caret, tooltip, loading, label_with, variant, outline, size, compact, disabled, selected, on_click, action, part, node_ref, id, made_at, style } = button;
        crate::rx::view(move |cx| {
            let icon_only = icon.is_some() && text.as_ref().is_none_or(|t| t.is_empty()) && label_with.is_none();
            let options = crate::looks::ButtonOptions { variant, outline, size, compact, icon_only };
            let look: Look = kit::<crate::looks::Button>(&options);
            let (when_disabled, when_selected) = (look.disabled.clone(), look.selected.clone());
            // The states, shared by the style, assistive technology and the
            // click. Loading counts as disabled.
            let (loading, disabled, selected) = (cx.flag(loading), cx.flag(disabled), cx.flag(selected));
            let off = move |cx: &Ctx<'b>| disabled.holds(cx) || loading.holds(cx) || action.is_some_and(|name| !crate::rx::enabled(cx, name));
            let mut root: Element<'b> = div()
                .made_at(made_at)
                .role(Role::Button)
                .focusable()
                .look(&look)
                .style_with(move |cx, s| {
                    let mut s = s;
                    if off(cx) { s.refine(&when_disabled) }
                    if selected.holds(cx) { s.refine(&when_selected) }
                    s
                })
                .state(State::Disabled, off)
                .state(State::Selected, move |cx| selected.holds(cx));
            let icon_name = icon.as_ref().map(|g| g.label.clone());
            let drawn = icon.as_ref().map(|g| (g.path, g.mirrored));
            let spinning = loading.0.is_some();
            if spinning { root = root.child(crate::rx::show(move |cx| loading.holds(cx)).then(|_| spinner().into())); }
            if let Some((path, mirrored)) = drawn {
                root = root.child(if spinning { View::from(crate::rx::show(move |cx| !loading.holds(cx)).then(move |_| crate::rx::glyph(path, mirrored).into())) } else { View::from(crate::rx::glyph(path, mirrored)) });
            }
            // The label keeps to one line, as the old button's.
            if let Some(f) = label_with { root = root.child(div().text_no_wrap().child(crate::rx::text(f))); }
            else if let Some(text) = text.filter(|t| !t.is_empty()) { root = root.child(div().text_no_wrap().child(text.element())); }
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
            if let Some(click) = on_click {
                root = root.on(crate::rx::Click, move |cx, event| if !off(cx) { click(cx, event) });
            }
            match tooltip {
                Some(tip) => with_tooltip(root, tip.clone()),
                None => root.into(),
            }
        })
    }
}


/// A button that stays pressed while a cell is true, after the kit's
/// `Toggle`: a ghost button, selected while on.
pub struct Toggle<'b> { button: Button<'b>, checked: super::Binding<'b, bool> }

/// Styles its button.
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

impl<'b> From<Toggle<'b>> for View<'b> {
    fn from(t: Toggle<'b>) -> View<'b> {
        crate::rx::view(move |cx| {
            let checked = cx.place(t.checked);
            t.button.selected(move |cx| cx[checked]).on_click(move |cx| { let next = !cx[checked]; cx[checked] = next; })
        })
    }
}

/// Buttons joined edge to edge, after the kit's `ButtonGroup`; with
/// `options`, a choice of one value of the app's type `V` held in a cell,
/// the chosen button selected.
pub struct ButtonGroup<'b, V: 'static> {
    buttons: Vec<(Option<V>, Button<'b>)>,
    selected: Option<super::Binding<'b, V>>,
    variant: Option<ButtonVariant>,
    outline: bool,
    compact: bool,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<V: 'static> Styled for ButtonGroup<'_, V> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, V: Clone + PartialEq + 'static> ButtonGroup<'b, V> {
    /// An empty group.
    pub fn new() -> Self { ButtonGroup { buttons: Vec::new(), selected: None, variant: None, outline: false, compact: false, id: None, style: StyleRefinement::default() } }
    /// A plain button, not one of the options.
    pub fn child(mut self, button: Button<'b>) -> Self { self.buttons.push((None, button)); self }
    /// A button that chooses `value`.
    pub fn option(mut self, value: V, button: Button<'b>) -> Self { self.buttons.push((Some(value), button)); self }
    /// The cell holding the chosen value: the matching button shows selected.
    pub fn selected(mut self, value: impl super::IntoBinding<'b, V>) -> Self { self.selected = Some(value.into_binding()); self }
    /// Every button in the primary color.
    pub fn primary(mut self) -> Self { self.variant = Some(ButtonVariant::Primary); self }
    /// Every button with no background until hovered.
    pub fn ghost(mut self) -> Self { self.variant = Some(ButtonVariant::Ghost); self }
    /// Every button bordered, with no fill.
    pub fn outline(mut self) -> Self { self.outline = true; self }
    /// Every button with less padding.
    pub fn compact(mut self) -> Self { self.compact = true; self }
}

impl<'b, V: Clone + PartialEq + 'static> Default for ButtonGroup<'b, V> {
    fn default() -> Self { Self::new() }
}

impl<'b, V: Clone + PartialEq + 'static> From<ButtonGroup<'b, V>> for View<'b> {
    fn from(g: ButtonGroup<'b, V>) -> View<'b> {
        let ButtonGroup { buttons, selected, variant, outline, compact, id, style } = g;
        crate::rx::view(move |cx| {
            // The chosen value, read by every option's button; and its setter.
            let selected = selected.map(|model| {
                let value = cx.place(model);
                let set: &'b dyn Fn(&mut Ui<'b>, V) = cx.alloc(move |cx: &mut Ui<'b>, v: V| cx[value] = v);
                (cx.derive(move |cx| cx[value].clone()), set)
            });
            let count = buttons.len();
            let mut row = crate::rx::row().items_center();
            for (index, (value, mut button)) in buttons.into_iter().enumerate() {
                if let Some(variant) = variant { button.variant = variant; }
                button.outline |= outline;
                button.compact |= compact;
                if let (Some(value), Some((chosen, set))) = (value, selected) {
                    let inner = button.on_click.take();
                    let value: &'b V = cx.alloc(value);
                    button = button.selected(move |cx| cx[chosen] == *value).on_click_event(move |cx, event| {
                        set(cx, value.clone());
                        if let Some(inner) = &inner { inner(cx, event); }
                    });
                }
                let (first, last) = (index == 0, index + 1 == count);
                if !first { button = button.rounded_l_none(); }
                if !last { button = button.rounded_r_none(); }
                row = if first { row.child(button) } else { row.child(div().child(button).ml_neg_px()) };
            }
            row.take_app_style(&style);
            row.id = id;
            row
        })
    }
}

controls! {
    { ['b] Button<'b> => id: id; disabled: disabled; label: label }
    { ['b] Toggle<'b> => value(bool): checked; id: button.id; disabled: button.disabled; label: button.label }
    { ['b, V: Clone + PartialEq + 'static] ButtonGroup<'b, V> => id: id }
}
