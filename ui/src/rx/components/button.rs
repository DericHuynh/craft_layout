//! Buttons: `Button`, `Toggle`, `ButtonGroup`.

#[allow(unused_imports)]
#[allow(unused_imports)]
use super::{Control, Disable};
use super::*;
#[allow(unused_imports)]
use crate::rx::{IntoView, Sub};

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
/// # #[allow(deprecated)]
/// let _ = Button::new(Text::fixed("Save")).with_size("large");
/// ```
///
/// ```
/// use craft_ui::rx::{Text, components::Button};
/// use craft_ui::components::Size;
/// # #[allow(deprecated)]
/// let _ = Button::new(Text::fixed("Save")).with_size(Size::Large);
/// ```
pub struct Button<'b> {
    label: String,
    /// A message for the label instead (its key recorded).
    message: Option<View<'b>>,
    /// An icon before the label (alone: an icon button), as drawn and named.
    icon: Option<crate::components::Glyph>,
    /// A chevron after the label: it opens a menu.
    caret: bool,
    /// A tooltip; an icon button's name.
    tooltip: Option<String>,
    /// While it holds: a spinner in place of the icon, and not clickable.
    loading: Option<super::Prop<'b, bool>>,
    /// A label that follows cells.
    label_with: Option<Box<dyn Fn(&Ctx) -> String + 'b>>,
    variant: ButtonVariant,
    outline: bool,
    size: Size,
    compact: bool,
    disabled: Option<super::Prop<'b, bool>>,
    selected: Option<super::Prop<'b, bool>>,
    on_click: Option<Box<dyn Fn(&mut Ui<'b>, &crate::events::ClickEvent) + 'b>>,
    /// A part of its component (`<id> / Part::..`).
    part: Option<crate::name::Part>,
    node_ref: Option<&'b craft_reactive::Input<'static, Option<crate::view::ElementRef>>>,
    id: Option<crate::name::NameId>,
    /// Where it was built (`Button::new`'s caller), for the inspector.
    made_at: &'static core::panic::Location<'static>,
    style: StyleRefinement,
}

impl Styled for Button<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Button<'b> {
    #[track_caller]
    pub fn new(label: impl Into<crate::rx::Text>) -> Self {
        Button { made_at: core::panic::Location::caller(), label: label.into().into_words(), message: None, icon: None, caret: false, tooltip: None, loading: None, label_with: None, variant: ButtonVariant::Secondary, outline: false, size: Size::Medium, compact: false, disabled: None, selected: None, on_click: None, part: None, node_ref: None, id: None, style: StyleRefinement::default() }
    }
    /// A button with no words yet: one whose label follows cells
    /// ([`label_with`](Self::label_with)), or an icon named by its
    /// tooltip. An icon button with a fixed name is
    /// [`icon_only`](Self::icon_only).
    #[track_caller]
    pub fn blank() -> Self { Button::new(crate::rx::Text::resolved("")) }
    /// A button labelled by a message: `Button::message(TasksMsg::Add)`;
    /// found by the message's key in any locale.
    /// Its tooltip is the message's, when it has one.
    #[track_caller]
    pub fn message(message: impl crate::name::Message) -> Self {
        let mut b = Button::blank();
        b.tooltip = crate::strings::part(&message, crate::strings::MessagePart::Tooltip);
        b.message = Some(crate::rx::msg(message).into());
        b
    }
    /// An icon button, named by `message`: its accessible name and its
    /// tooltip (`Button::icon_only(IconName::Undo, EditMsg::Undo)`).
    #[track_caller]
    pub fn icon_only(icon: impl crate::components::IconKey, message: impl crate::name::Message) -> Self {
        let mut b = Button::blank().icon(icon);
        b.tooltip = Some(crate::strings::text(&message));
        b
    }
    pub fn with_variant(mut self, variant: ButtonVariant) -> Self { self.variant = variant; self }
    pub fn primary(self) -> Self { self.with_variant(ButtonVariant::Primary) }
    /// An icon before the label; with no label, an icon button, named by
    /// its icon's message. The kit's (`IconName`) or the app's own.
    pub fn icon(mut self, icon: impl crate::components::IconKey) -> Self { self.icon = Some(crate::components::Glyph::of(&icon)); self }
    /// While `f` holds, a spinner in place of its icon, and it does not
    /// click (an action in flight).
    pub fn loading(mut self, f: impl Fn(&Ctx) -> bool + 'b) -> Self { self.loading = Some(super::Prop::Rule(Box::new(f))); self }
    /// A label that follows cells: `label_with(|cx| t(if cx[more] { Less } else { More }))`.
    pub fn label_with(mut self, f: impl Fn(&Ctx) -> String + 'b) -> Self { self.label_with = Some(Box::new(f)); self }
    /// A chevron after the label: the button opens a menu.
    pub fn dropdown_caret(mut self) -> Self { self.caret = true; self }
    /// A tooltip, shown after the hover delay; an icon button's name.
    pub fn tooltip(mut self, text: impl Into<crate::rx::Text>) -> Self { self.tooltip = Some(text.into().into_words()); self }
    /// Named as a part of the component around it (`<id> / part`).
    pub fn part(mut self, part: crate::name::Part) -> Self { self.part = Some(part); self }
    /// Fills `slot` with a handle to the mounted button (to focus it).
    pub fn node_ref(mut self, slot: &'b craft_reactive::Input<'static, Option<crate::view::ElementRef>>) -> Self { self.node_ref = Some(slot); self }
    pub fn danger(self) -> Self { self.with_variant(ButtonVariant::Danger) }
    pub fn ghost(self) -> Self { self.with_variant(ButtonVariant::Ghost) }
    pub fn outline(mut self) -> Self { self.outline = true; self }
    pub fn compact(mut self) -> Self { self.compact = true; self }
    pub fn with_size(mut self, size: Size) -> Self { self.size = size; self }
    /// Selected while `f` holds (a toggle, the chosen option).
    pub fn selected(mut self, f: impl Fn(&Ctx) -> bool + 'b) -> Self { self.selected = Some(super::Prop::Rule(Box::new(f))); self }
    pub fn on_click(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.on_click = Some(Box::new(move |cx, _| f(cx))); self }
    /// `on_click`, with the event: where, which modifiers, `stop_propagation`.
    pub fn on_click_event(mut self, f: impl Fn(&mut Ui<'b>, &crate::events::ClickEvent) + 'b) -> Self { self.on_click = Some(Box::new(f)); self }
}

impl<'b> From<Button<'b>> for View<'b> {
    fn from(button: Button<'b>) -> View<'b> {
        let Button { label: text, message, icon, caret, tooltip, loading, label_with, variant, outline, size, compact, disabled, selected, on_click, part, node_ref, id, made_at, style } = button;
        crate::rx::view(move |cx| {
            let icon_only = icon.is_some() && text.is_empty() && message.is_none() && label_with.is_none();
            let options = crate::looks::ButtonOptions { variant, outline, size, compact, icon_only };
            let look: Look = kit::<crate::looks::Button>(&options);
            let (when_disabled, when_selected) = (look.disabled.clone(), look.selected.clone());
            // The states, shared by the style, assistive technology and the
            // click. Loading counts as disabled.
            let (loading, disabled, selected) = (cx.flag(loading), cx.flag(disabled), cx.flag(selected));
            let off = move |cx: &Ctx| disabled.holds(cx) || loading.holds(cx);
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
            let icon_name = icon.as_ref().map(|g| g.label.text_and_key());
            let drawn = icon.as_ref().map(|g| (g.path, g.mirrored));
            let spinning = loading.0.is_some();
            if spinning { root = root.child(crate::rx::show(move |cx| loading.holds(cx), |_| spinner().into())); }
            if let Some((path, mirrored)) = drawn {
                root = root.child(if spinning { crate::rx::show(move |cx| !loading.holds(cx), move |_| crate::rx::glyph(path, mirrored).into()) } else { crate::rx::glyph(path, mirrored).into() });
            }
            // The label keeps to one line, as the old button's.
            if let Some(message) = message { root = root.child(div().text_no_wrap().child(message)); }
            else if let Some(f) = label_with { root = root.child(div().text_no_wrap().child(crate::rx::text(f))); }
            else if !text.is_empty() { root = root.child(div().text_no_wrap().child(plain(&text))); }
            if caret { root = root.child(crate::rx::icon(crate::components::IconName::ChevronDown).opacity(0.6)); }
            // An icon button always has a name: its tooltip's, else its icon's.
            match (icon_only, &tooltip, icon_name) {
                (true, Some(tip), _) => root = root.aria_label(crate::rx::Text::resolved(tip)),
                (true, None, Some((name, key))) => { root = root.aria_label(crate::rx::Text::resolved(&crate::strings::strip_isolates(&name).0)); root.semantics_part().label_message = key; }
                _ => {}
            }
            root.style.refine(&style);
            if let Some(part) = part { root = root.part(part); }
            if let Some(slot) = node_ref { root = root.node_ref(slot); }
            if let Some(id) = id { root.id = Some(id); }
            if let Some(click) = on_click {
                root = root.on_click_event(move |cx, event| if !off(cx.cx()) { click(cx, event) });
            }
            match tooltip {
                Some(tip) => with_tooltip(root, crate::rx::Text::resolved(&tip)),
                None => root.into(),
            }
        })
    }
}


/// A button that stays pressed while a cell is true, after the kit's
/// `Toggle`: a ghost button, selected while on.
pub struct Toggle<'b> { button: Button<'b>, checked: super::Binding<'b, bool> }

impl<'b> Toggle<'b> {
    pub fn new(checked: impl super::IntoBinding<'b, bool>) -> Self { Toggle { button: Button::blank().ghost(), checked: checked.into_binding() } }
    pub fn label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.button.label = text.into().into_words(); self }
    pub fn message(mut self, message: impl crate::name::Message) -> Self { self.button.message = Some(crate::rx::msg(message).into()); self }
    pub fn icon(mut self, icon: impl crate::components::IconKey) -> Self { self.button = self.button.icon(icon); self }
    pub fn outline(mut self) -> Self { self.button.outline = true; self }
}

impl<'b> From<Toggle<'b>> for View<'b> {
    fn from(t: Toggle<'b>) -> View<'b> {
        crate::rx::view(move |cx| {
            let checked = cx.place(t.checked);
            t.button.selected(move |cx| cx[checked]).on_click(move |cx| { let next = !cx[checked]; cx[checked] = next; }).into()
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
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, V: Clone + PartialEq + 'static> ButtonGroup<'b, V> {
    pub fn new() -> Self { ButtonGroup { buttons: Vec::new(), selected: None, variant: None, outline: false, compact: false, id: None, style: StyleRefinement::default() } }
    pub fn child(mut self, button: Button<'b>) -> Self { self.buttons.push((None, button)); self }
    pub fn option(mut self, value: V, button: Button<'b>) -> Self { self.buttons.push((Some(value), button)); self }
    pub fn selected(mut self, value: impl super::IntoBinding<'b, V>) -> Self { self.selected = Some(value.into_binding()); self }
    pub fn primary(mut self) -> Self { self.variant = Some(ButtonVariant::Primary); self }
    pub fn ghost(mut self) -> Self { self.variant = Some(ButtonVariant::Ghost); self }
    pub fn outline(mut self) -> Self { self.outline = true; self }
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
                row = if first { row.child(button) } else { row.item(div().child(button), |it| it.ml_neg_px()) };
            }
            row.style.refine(&style);
            row.id = id;
            row.into()
        })
    }
}

controls! {
    { ['b] Button<'b> => id; disabled: disabled }
    { ['b] Toggle<'b> => button.id; disabled: button.disabled }
    { ['b, V: Clone + PartialEq + 'static] ButtonGroup<'b, V> => id }
}
