//! A combobox, after the kit's `Combobox`: a text field that filters a
//! list of choices.
//!
//! It holds two things, the **value** (`Option<T>`, what is chosen) and the
//! **text** (what the field shows), because they part the moment the user
//! types. Typing makes the text a query: it clears the value, opens the
//! list and narrows it to what matches, with the first match highlighted.
//! Up and Down move the highlight (opening the list first), Enter takes the
//! highlighted option, Escape closes the list, and focus stays in the field
//! throughout, so Left, Right, Home and End stay text navigation;
//! assistive technology hears the highlighted option as the field's active
//! descendant (`aria-activedescendant`).
//!
//! Text that names no option when focus leaves is settled by
//! [`Unmatched`]: put back (the default; a combobox is a chooser and its
//! value is what persists), kept as typed, or handed to
//! [`on_create`](Combobox::on_create). Text that names an option exactly
//! (ignoring case) takes it, whichever the rule.

use super::*;
#[allow(unused_imports)]
use crate::rx::{IntoView, Sub};

/// What a combobox does with text that names no option when focus leaves
/// it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unmatched {
    /// Put back the chosen option's name, or empty the field when nothing
    /// is chosen (typing clears the choice).
    #[default]
    Revert,
    /// Leave the text, with nothing chosen: the list suggests, it does not
    /// constrain.
    Keep,
    /// Hand the text to [`Combobox::on_create`]'s handler, which decides
    /// whether to add an option (and choose it).
    Create,
}

/// The match a combobox runs: the query, an item, and its name.
type Filter<'b, T> = Box<dyn Fn(&str, &T, &str) -> bool + 'b>;

/// A text field that filters a list of choices into an `Option<T>`.
///
/// ```ignore
/// Combobox::new(fruit).items(["Apple", "Banana", "Cherry"]).placeholder("Pick a fruit")
/// ```
pub struct Combobox<'b, T: 'static> {
    value: Binding<'b, Option<T>>,
    items: Rule<'b, Vec<T>>,
    label: Box<dyn Fn(&Ctx<'b>, &T) -> crate::rx::Text + 'b>,
    filter: Option<Filter<'b, T>>,
    disabled_items: Option<Box<dyn Fn(&T) -> bool + 'b>>,
    placeholder: crate::rx::Text,
    accessibility_label: Option<crate::rx::Text>,
    unmatched: Unmatched,
    on_create: Option<Box<dyn Fn(&mut Ui<'b>, String) + 'b>>,
    text: Option<Binding<'b, String>>,
    open: Option<Binding<'b, bool>>,
    disabled: Option<Prop<'b, bool>>,
    /// Its field's size.
    size: Option<crate::components::Size>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<T: 'static> Styled for Combobox<'_, T> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, T: Clone + PartialEq + crate::rx::ItemText + 'static> Combobox<'b, T> {
    /// A combobox over `value` (a place of `Option<T>`, or a
    /// [`Binding`]), its items named by their
    /// [`ItemText`](crate::rx::ItemText).
    pub fn new(value: impl IntoBinding<'b, Option<T>>) -> Self { Combobox::labeled(value, |_, item: &T| item.item_text()) }
}

impl<'b, T: Clone + PartialEq + 'static> Combobox<'b, T> {
    /// A combobox over `value` whose items `label` names.
    pub fn labeled<L: Into<crate::rx::Text>>(value: impl IntoBinding<'b, Option<T>>, label: impl Fn(&Ctx<'b>, &T) -> L + 'b) -> Self {
        Combobox {
            value: value.into_binding(),
            items: Box::new(|_: &Ctx<'b>| Vec::new()),
            label: Box::new(move |cx, item| label(cx, item).into()),
            filter: None,
            disabled_items: None,
            placeholder: crate::rx::Text::from(crate::strings::KitMessage::Search),
            accessibility_label: None,
            size: None,
            unmatched: Unmatched::Revert,
            on_create: None,
            text: None,
            open: None,
            disabled: None,
            id: None,
            style: StyleRefinement::default(),
        }
    }
    /// The items to choose from, fixed.
    pub fn items(mut self, items: impl IntoIterator<Item = T>) -> Self { let items: Vec<T> = items.into_iter().collect(); self.items = Box::new(move |_: &Ctx<'b>| items.clone()); self }
    /// Items that follow cells; a chosen value no longer among them is
    /// cleared.
    pub fn items_with(mut self, f: impl Fn(&Ctx<'b>) -> Vec<T> + 'b) -> Self { self.items = Box::new(f); self }
    /// Names items with `label` instead of their [`ItemText`](crate::rx::ItemText).
    pub fn label_with<L: Into<crate::rx::Text>>(mut self, label: impl Fn(&Ctx<'b>, &T) -> L + 'b) -> Self { self.label = Box::new(move |cx, item| label(cx, item).into()); self }
    /// Replaces the match (by default the name contains the query, ignoring
    /// case): `f(query, item, name)`, so an item can match on something its
    /// row does not show.
    pub fn filter(mut self, f: impl Fn(&str, &T, &str) -> bool + 'b) -> Self { self.filter = Some(Box::new(f)); self }
    /// Items shown but not choosable while `f` holds for them.
    pub fn disabled_items(mut self, f: impl Fn(&T) -> bool + 'b) -> Self { self.disabled_items = Some(Box::new(f)); self }
    /// Shown while the field is empty (the kit's "Search" by default).
    pub fn placeholder(mut self, text: impl Into<crate::rx::Text>) -> Self { self.placeholder = text.into(); self }
    /// What assistive technology reads as its name (else the placeholder):
    /// what the control is for, not what is chosen in it.
    pub fn accessibility_label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.accessibility_label = Some(text.into()); self }
    /// What to do with text that names no option when focus leaves.
    pub fn unmatched(mut self, rule: Unmatched) -> Self { self.unmatched = rule; self }
    /// Leaves unmatched text in the field ([`Unmatched::Keep`]).
    pub fn keep_unmatched_text(self) -> Self { self.unmatched(Unmatched::Keep) }
    /// Hands unmatched text to `f` when focus leaves ([`Unmatched::Create`]):
    /// setting the handler chooses the rule, so it cannot be asked for and
    /// left unanswered. `f` decides whether to add an option and choose it.
    pub fn on_create(mut self, f: impl Fn(&mut Ui<'b>, String) + 'b) -> Self { self.on_create = Some(Box::new(f)); self.unmatched = Unmatched::Create; self }
    /// The field's text, kept where the app says: the app reads the query,
    /// or writes it.
    pub fn text(mut self, text: impl IntoBinding<'b, String>) -> Self { self.text = Some(text.into_binding()); self }
    /// Whether its list is open, kept where the app says.
    pub fn open(mut self, open: impl IntoBinding<'b, bool>) -> Self { self.open = Some(open.into_binding()); self }
}

impl<'b, T: Clone + PartialEq + 'static> From<Combobox<'b, T>> for View<'b> {
    fn from(c: Combobox<'b, T>) -> View<'b> { crate::rx::view(move |cx| combobox(cx, c)) }
}

impl<'b, T: Clone + PartialEq + 'b> IntoView<'b> for Combobox<'b, T> { fn into_view(self) -> View<'b> { self.into() } }

/// Whether `name` contains `query`, ignoring case.
fn contains_folded(name: &str, query: &str) -> bool { name.to_lowercase().contains(&query.to_lowercase()) }

fn combobox<'b, T: Clone + PartialEq + 'static>(cx: &mut Ui<'b>, c: Combobox<'b, T>) -> View<'b> {
    use crate::events::Key;
    use crate::keymap::KitAction;
    use crate::looks::{ListPart, SelectPart};
    let Combobox { value, items, label: name, filter, disabled_items, placeholder, accessibility_label, unmatched, on_create, text, open, disabled, size, id, style } = c;
    let value = cx.place(value);
    let items = cx.derive(items);
    let disabled = cx.disabled_flag(disabled);
    let name: &'b dyn Fn(&Ctx<'b>, &T) -> crate::rx::Text = cx.alloc(name);
    let words = move |cx: &Ctx<'b>, item: &T| name(cx, item).words();
    let filter: &'b dyn Fn(&str, &T, &str) -> bool = match filter { Some(f) => cx.alloc(f), None => &|query: &str, _: &T, name: &str| contains_folded(name, query) };
    let usable: &'b dyn Fn(&T) -> bool = match disabled_items { Some(f) => cx.alloc(move |item: &T| !f(item)), None => &|_: &T| true };
    let on_create: Option<&'b dyn Fn(&mut Ui<'b>, String)> = match on_create { Some(f) => { let f: &'b Box<dyn Fn(&mut Ui<'b>, String) + 'b> = cx.alloc(f); Some(&**f) } None => None };
    let open = cx.bound_or(open, false);
    let start = cx[value].as_ref().map(|v| words(cx, v)).unwrap_or_default();
    let text = cx.bound_or(text, start);
    // The caret and the selection's other end: a choice puts the caret
    // after its name, so typing goes on from there.
    let caret = cx.input(0usize);
    let anchor_at = cx.input(0usize);
    // Whether the text is a query the user typed, not the value's name.
    let typed = cx.input(false);
    // The highlighted option: an index into the items.
    let active = cx.input(None::<usize>);
    let dismissed_by = cx.input(None::<u64>);
    let anchor = cx.node_ref();
    let field = cx.node_ref();
    let this = cx.this();

    // The field shows the value: a new choice writes its name; a choice
    // cleared from outside (not by typing) empties the field.
    cx.effect(move |cx| cx[value].clone(), move |cx, chosen| match chosen {
        Some(v) => { let shown = words(cx, &v); if cx[text] != shown { cx[text] = shown; } cx[typed] = false; }
        None if !cx[typed] => { if !cx[text].is_empty() { cx[text].clear(); } }
        None => {}
    });
    // A choice no longer among the items is cleared.
    cx.effect(move |cx| cx[value].as_ref().is_some_and(|v| !cx[items].contains(v)), move |cx, gone| if gone { cx[value] = None; });
    // The items shown: all of them until the user types, then the matches.
    let shown = cx.derive(move |cx| -> Vec<usize> {
        let all = &cx[items];
        if !cx[typed] || cx[text].is_empty() { return (0..all.len()).collect(); }
        let query = cx[text].clone();
        (0..all.len()).filter(|&i| filter(&query, &all[i], &words(cx, &all[i]))).collect()
    });
    // Typing highlights the first match.
    cx.effect(move |cx| cx[typed].then(|| cx[shown].clone()), move |cx, matches| if let Some(matches) = matches {
        let first = matches.into_iter().find(|&i| usable(&cx[items][i]));
        if cx[active] != first { cx[active] = first; }
    });
    // The next option shown and choosable from `from` in `step`'s
    // direction, wrapping; the first or last with nothing highlighted.
    let next = move |cx: &Ctx<'b>, from: Option<usize>, step: isize| -> Option<usize> {
        let all = &cx[items];
        let open: Vec<usize> = cx[shown].iter().copied().filter(|&i| usable(&all[i])).collect();
        if open.is_empty() { return None; }
        let count = open.len() as isize;
        let at = match from.and_then(|f| open.iter().position(|&i| i == f)) { Some(p) => (p as isize + step).rem_euclid(count), None if step > 0 => 0, None => count - 1 };
        Some(open[at as usize])
    };
    let close = move |cx: &mut Ui<'b>| { if cx[open] { cx[open] = false; } cx[active] = None; };
    let commit = move |cx: &mut Ui<'b>, at: usize| {
        let item = cx[items][at].clone();
        close(cx);
        let shown_name = words(cx, &item);
        cx[typed] = false;
        let end = shown_name.len();
        cx[text] = shown_name;
        cx[caret] = end;
        cx[anchor_at] = end;
        if cx[value].as_ref() != Some(&item) { cx[value] = Some(item); }
    };
    // Focus leaving with a query: an exact name takes its option, else
    // the rule says.
    let settle = move |cx: &mut Ui<'b>| {
        if !cx[typed] { return; }
        let query = cx[text].clone();
        let exact = (0..cx[items].len()).find(|&i| usable(&cx[items][i]) && words(cx, &cx[items][i]).eq_ignore_ascii_case(query.trim()));
        if let Some(at) = exact { return commit(cx, at); }
        if query.is_empty() { cx[typed] = false; return; }
        match unmatched {
            Unmatched::Revert => { cx[typed] = false; let back = cx[value].as_ref().map(|v| words(cx, v)).unwrap_or_default(); cx[text] = back; }
            Unmatched::Keep => {}
            Unmatched::Create => { cx[typed] = false; if let Some(f) = on_create { f(cx, query) } }
        }
    };

    let input = crate::rx::text_input::TextInput::new(text).placeholder(placeholder.clone()).node_ref(field).caret(caret).anchor(anchor_at).leave_up_down();
    let input = match size { Some(size) => super::Sizes::with_size(input, size), None => input };
    let input = input
        .on_change(move |cx, now| {
            cx[typed] = true;
            if cx[value].is_some() { cx[value] = None; }
            if !cx[open] && !now.is_empty() { cx[open] = true; }
        })
        .disabled(move |cx| disabled.holds(cx))
        .flex_1().pr(crate::style::px(32.0));
    let toggle = move |cx: &mut Ui<'b>| {
        if disabled.holds(cx) { return; }
        let press = crate::events::current_press();
        if press.is_some() && cx[dismissed_by] == press { return; }
        let now = !cx[open];
        cx[open] = now;
        if let Some(el) = cx[field] { el.focus(); }
    };
    // Its name, which its list shares: what it is for.
    let name_text = accessibility_label.unwrap_or_else(|| placeholder.clone());
    let value_text = move |cx: &Ctx<'b>| crate::rx::Text::data(cx[text].clone());
    let mut root = crate::rx::row().items_center().node_ref(anchor).role(Role::Combobox)
        .not_focusable("its text field takes focus, and points at the highlighted option")
        .aria_name(Prop::Const(name_text.clone()))
        .aria_value_text(value_text)
        .state(State::Expanded, move |cx| cx[open])
        .state(State::Disabled, move |cx| disabled.holds(cx))
        .style_with(move |cx, s| if disabled.holds(cx) { s.opacity(0.5) } else { s })
        .on(crate::rx::KeyDown, move |cx, event| {
            if disabled.holds(cx) { return; }
            let step = match event.kit_action() { Some(KitAction::Down) => 1, Some(KitAction::Up) => -1, _ => 0 };
            let is_open = cx[open];
            let highlighted = cx[active];
            if step != 0 {
                if !is_open { cx[open] = true; }
                let to = next(cx, highlighted, step);
                cx[active] = to;
            } else if is_open && event.key == Key::Enter {
                match highlighted { Some(at) => commit(cx, at), None => close(cx) }
            } else if is_open && event.key == Key::Escape {
                close(cx);
            } else {
                return;
            }
            event.stop_propagation();
        })
        .on(crate::rx::FocusWithin, move |cx, &on| if !on { close(cx); settle(cx); })
        .child(input)
        .child(div().place(crate::rx::At::overlay(|at| at.right(crate::style::px(4.0)).top(crate::style::relative(0.5)).translate_center_y())).look(&kit::<crate::looks::Select>(&SelectPart::Chevron)).role(Role::Button).cursor_pointer()
            .aria_label(crate::strings::KitMessage::ShowOptions)
            .not_focusable("the pointer's way to open the list; the field's arrow keys open it from the keyboard")
            .on(crate::rx::Click, move |cx, _| toggle(cx))
            .child(crate::rx::icon(crate::components::IconName::ChevronsUpDown)));
    root.id = id;
    root.take_app_style(&style);
    crate::rx::row().child(root).child(crate::rx::show(move |cx| cx[open]).then(move |crate::rx::Row { cx, .. }| {
        let option_look = cx.alloc(kit::<crate::looks::List>(&ListPart::Option));
        let width = cx[anchor].map_or(200.0, |el| el.bounds().width);
        let pick = crate::rx::callback_with(move |cx, at: usize| { crate::rx::enter(cx, this, move |cx| commit(cx, at)); });
        let options = crate::rx::keyed(move |cx| cx[shown].clone().into_iter().map(|i| (i, i)), move |row| {
            let at = row.cx[row.item];
            let item_usable = usable(&row.cx[items][at]);
            // Focus stays in the field: the highlighted option is the
            // combobox's active descendant, which the field points at.
            let mut option = crate::rx::row().items_center().role(Role::Option).state(State::Selected, move |cx| cx[active] == Some(at))
                .aria_active_descendant(move |cx| cx[active] == Some(at));
            option.style.refine(&option_look.base);
            if item_usable {
                option = option.cursor_pointer().look(&option_look.interactions())
                    .on(crate::rx::MouseMove, move |cx, _| if cx[active] != Some(at) { cx[active] = Some(at); })
                    .on(crate::rx::Click, move |cx, _| pick(cx.nested(), at));
            } else {
                option = option.state(State::Disabled, |_| true);
                option.style.refine(&option_look.disabled);
            }
            option.child(div().text_no_wrap().child(crate::rx::text(move |cx| name(crate::rx::outer(cx), &cx[items][at]))).flex_1())
                .child(div().size_4().child(crate::rx::show(move |cx| cx[value].as_ref() == Some(&cx[items][at])).then(|_| crate::rx::icon(crate::components::IconName::Check).into())))
                .into()
        });
        let list = div().part(crate::name::Part::List).role(Role::Listbox).aria_name(Prop::Const(name_text.clone())).keeps_focus_outside().look(&kit::<crate::looks::Surface>(&crate::looks::SurfaceKind::Listbox)).p_1().gap_1()
            .min_w(crate::style::px(width))
            .place(crate::rx::At::anchored(anchor, crate::graph::Placement::BottomStart).gap(crate::style::px(4.0)))
            .on(crate::rx::Dismiss, move |cx, _| { cx[dismissed_by] = crate::events::current_press(); cx[open] = false; })
            .child(options)
            .child(crate::rx::show(move |cx| cx[shown].is_empty()).then(|_| div().look(&kit::<crate::looks::List>(&ListPart::Empty)).child(crate::rx::label(crate::strings::KitMessage::NoMatches)).into()));
        crate::rx::portal(list)
    })).into()
}

controls! {
    { ['b, T: Clone + PartialEq + 'static] Combobox<'b, T> => value(Option<T>): value; id: id; disabled: disabled; size: size }
}
