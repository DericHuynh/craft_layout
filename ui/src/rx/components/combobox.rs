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
//! The list is a [`Listbox`](super::Listbox) in virtual focus, its keys
//! the collection core's ([`collection::on_key`](crate::rx::collection::on_key))
//! from the field, as React Aria's `useComboBox` hands them to its list.
//!
//! With nothing to show (no item matches, none loaded), the list closes
//! and opens again when items come, as React Aria's does; with
//! [`allows_empty`](Combobox::allows_empty) it stays, saying so. Read-only,
//! it never opens.
//!
//! Text that names no option when focus leaves is settled by
//! [`Unmatched`]: put back (the default; a combobox is a chooser and its
//! value is what persists), kept as typed, or handed to
//! [`on_create`](Combobox::on_create). Text that names an option exactly
//! (ignoring case) takes it, whichever the rule.

use super::*;
#[allow(unused_imports)]
use crate::rx::{Sub};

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

struct ItemAction<'b, T> {
    matches: Box<dyn Fn(&T) -> bool + 'b>,
    run: Box<dyn Fn(&mut Ui<'b>, &T) + 'b>,
}

/// A text field that filters a list of choices. An `Option<T>` binds a single
/// choice, while a `Vec<T>` lets the user toggle options without closing the list.
///
/// ```ignore
/// Combobox::new(fruit).items(["Apple", "Banana", "Cherry"]).placeholder("Pick a fruit")
/// ```
pub struct Combobox<'b, T: 'static, V: Choice<Item = T> = Option<T>> {
    caps: crate::rx::Capabilities<'b>,
    value: Binding<'b, V>,
    sections: Rule<'b, Vec<ListSection<T>>>,
    label: Box<dyn Fn(&Ctx<'b>, &T) -> crate::rx::Text + 'b>,
    filter: Option<Filter<'b, T>>,
    disabled_items: Option<Box<dyn Fn(&T) -> bool + 'b>>,
    placeholder: crate::rx::Text,
    caption: Option<crate::rx::Text>,
    accessibility_label: Option<crate::rx::Text>,
    unmatched: Unmatched,
    on_create: Option<Box<dyn Fn(&mut Ui<'b>, String) + 'b>>,
    action: Option<ItemAction<'b, T>>,
    text: Option<Binding<'b, String>>,
    open: Option<Binding<'b, bool>>,
    disabled: Option<Prop<'b, bool>>,
    /// Its field's size.
    size: Option<crate::components::Size>,
    loading: Option<Box<dyn Fn(&Ctx<'b>) -> bool + 'b>>,
    allows_empty: bool,
    read_only: bool,
    required: bool,
    estimate: Option<(f32, f32)>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<T: 'static, V: Choice<Item = T>> Styled for Combobox<'_, T, V> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, T: Clone + PartialEq + crate::rx::ItemText + 'static, V: Choice<Item = T>> Combobox<'b, T, V> {
    /// A combobox over `value` (a place of `Option<T>` or `Vec<T>`, or a
    /// [`Binding`] of either), its items named by their
    /// [`ItemText`](crate::rx::ItemText).
    pub fn new(value: impl IntoBinding<'b, V>) -> Self { Combobox::labeled(value, |_, item: &T| item.item_text()) }
}

impl<'b, T: Clone + PartialEq + 'static, V: Choice<Item = T>> Combobox<'b, T, V> {
    /// A combobox over `value` whose items `label` names.
    pub fn labeled<L: Into<crate::rx::Text>>(value: impl IntoBinding<'b, V>, label: impl Fn(&Ctx<'b>, &T) -> L + 'b) -> Self {
        Combobox {
            caps: Default::default(),
            value: value.into_binding(),
            sections: Box::new(|_: &Ctx<'b>| Vec::new()),
            label: Box::new(move |cx, item| label(cx, item).into()),
            filter: None,
            disabled_items: None,
            placeholder: crate::rx::Text::from(crate::strings::KitMessage::Search),
            caption: None,
            accessibility_label: None,
            size: None,
            unmatched: Unmatched::Revert,
            on_create: None,
            action: None,
            text: None,
            open: None,
            disabled: None,
            loading: None,
            allows_empty: false,
            read_only: false,
            required: false,
            estimate: None,
            id: None,
            style: StyleRefinement::default(),
        }
    }
    /// Bind the editable query independently of the chosen value.
    pub fn search(self, query: impl IntoBinding<'b, String>) -> Self { self.text(query) }
    /// Bind the selected value in a generic collection builder.
    pub fn selection(self, value: impl IntoBinding<'b, V>) -> Self { super::Changes::with_value(self, value) }
    /// Use a name that only depends on the item.
    pub fn label_by<L: Into<crate::rx::Text>>(self, label: impl Fn(&T) -> L + 'b) -> Self {
        self.label_with(move |_, key| label(key))
    }
    /// The items to choose from, fixed.
    pub fn items(self, items: impl IntoIterator<Item = T>) -> Self {
        let items: Vec<T> = items.into_iter().collect();
        self.items_with(move |_| items.clone())
    }
    /// Items that follow cells; a chosen value no longer among them is
    /// cleared.
    pub fn items_with(self, f: impl Fn(&Ctx<'b>) -> Vec<T> + 'b) -> Self { self.sections(move |cx| alloc::vec![ListSection::new(f(cx))]) }
    /// The named groups of choices. Filtering hides groups with no matches.
    pub fn sections(mut self, groups: impl Fn(&Ctx<'b>) -> Vec<ListSection<T>> + 'b) -> Self { self.sections = Box::new(groups); self }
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
    /// A visible label that names both the editable field and its options.
    pub fn caption(mut self, text: impl Into<crate::rx::Text>) -> Self {
        let text = text.into();
        self.caption = (!text.is_empty()).then_some(text);
        self
    }
    /// What assistive technology reads when there is no caption (else the placeholder):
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
    /// Matching options run an action on keyboard or pointer activation.
    /// An action option restores the previous choice before running `run`.
    pub fn on_item_action(mut self, matches: impl Fn(&T) -> bool + 'b, run: impl Fn(&mut Ui<'b>, &T) + 'b) -> Self {
        self.action = Some(ItemAction { matches: Box::new(matches), run: Box::new(run) });
        self
    }
    /// The field's text, kept where the app says: the app reads the query,
    /// or writes it.
    pub fn text(mut self, text: impl IntoBinding<'b, String>) -> Self { self.text = Some(text.into_binding()); self }
    /// Whether its list is open, kept where the app says.
    pub fn open(mut self, open: impl IntoBinding<'b, bool>) -> Self { self.open = Some(open.into_binding()); self }
    /// Loading while `f` holds: its list says so in a row of its own, and
    /// is busy (`aria-busy`); it says it has no matches only once loaded.
    pub fn loading(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.loading = Some(Box::new(f)); self }
    /// With nothing to show, its list stays open and says so (`No
    /// matches`), rather than closing (React Aria's
    /// `allowsEmptyCollection`).
    pub fn allows_empty(mut self) -> Self { self.allows_empty = true; self }
    /// Its text can be selected, not changed, and its list never opens
    /// (exposed read-only).
    pub fn read_only(mut self) -> Self { self.read_only = true; self }
    /// A choice is required. A native-validation form blocks submission
    /// and focuses an empty, enabled combobox when the user tries to submit.
    pub fn required(mut self) -> Self { self.required = true; self }
    /// Limits the list to `height` pixels and mounts only the rows near
    /// its viewport, using `row_height` as the initial height estimate.
    pub fn virtualized(mut self, height: crate::style::Px, row_height: crate::style::Px) -> Self {
        self.estimate = Some((height.0, row_height.0));
        self
    }
    /// Its items from `items`, loaded for what is typed (React Aria's
    /// async filtering): the field's text is the query a load is for
    /// (give the same place to [`text`](Self::text) and to the items'
    /// query), every item loaded shows, and a new query cancels the load
    /// in flight.
    pub fn load<C: Clone + PartialEq + 'static>(mut self, items: &'b crate::rx::AsyncItems<'b, T, C>) -> Self {
        self.sections = Box::new(move |cx| alloc::vec![ListSection::new(items.get(cx).clone())]);
        self.filter = Some(Box::new(|_, _, _| true));
        self.loading = Some(Box::new(move |cx| items.is_loading(cx)));
        self
    }
}

capabilities!([T: Clone + PartialEq + 'static, V: Choice<Item = T>] Combobox<T, V>, caps => Focusable);

impl<'b, T: Clone + PartialEq + 'static, V: Choice<Item = T>> crate::rx::Component<'b> for Combobox<'b, T, V> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        combobox(cx, self)
    }
}


#[crate::view]
fn combobox<'b, T: Clone + PartialEq + 'static, V: Choice<Item = T>>(cx: &mut Ui<'b>, c: Combobox<'b, T, V>) {
    use crate::events::Key;
    use crate::looks::SelectPart;
    let Combobox { caps, value, sections, label: name, filter, disabled_items, placeholder, caption, accessibility_label, unmatched, on_create, action, text, open, disabled, size, loading, allows_empty, read_only, required, estimate, id, style } = c;
    let loading: Option<&'b dyn Fn(&Ctx<'b>) -> bool> = match loading { Some(f) => Some(&**cx.alloc(f)), None => None };
    let value = cx.place(value);
    let chosen = cx.derive(move |cx| cx[value].chosen());
    let sections = cx.derive(sections);
    let items = cx.derive(move |cx| cx[sections].iter().flat_map(|section| section.items.iter().cloned()).collect::<Vec<_>>());
    let disabled = cx.disabled_flag(disabled);
    let name: &'b dyn Fn(&Ctx<'b>, &T) -> crate::rx::Text = cx.alloc(name);
    let words = move |cx: &Ctx<'b>, item: &T| name(cx, item).words();
    let usable: &'b dyn Fn(&T) -> bool = match disabled_items { Some(f) => cx.alloc(move |item: &T| !f(item)), None => &|_: &T| true };
    let on_create: Option<&'b dyn Fn(&mut Ui<'b>, String)> = match on_create { Some(f) => { let f: &'b Box<dyn Fn(&mut Ui<'b>, String) + 'b> = cx.alloc(f); Some(&**f) } None => None };
    let action: Option<&'b ItemAction<'b, T>> = action.map(|action| &*cx.alloc(action));
    let is_action = move |item: &T| action.is_some_and(|action| (action.matches)(item));
    let open = cx.bound_or(open, false);
    let start = if V::MANY { String::new() } else { cx[chosen].first().map(|v| words(cx, v)).unwrap_or_default() };
    let text = cx.bound_or(text, start);
    // The caret and the selection's other end: a choice puts the caret
    // after its name, so typing goes on from there.
    let caret = cx.input(0usize);
    let anchor_at = cx.input(0usize);
    // Whether the text is a query the user typed, not the value's name.
    let typed = cx.input(false);
    let previous = if !V::MANY && action.is_some() {
        let initial = cx[value].clone();
        Some(cx.input(initial))
    } else { None };
    // The highlighted option: an index into the items.
    let active = cx.input(None::<usize>);
    let dismissed_by = cx.input(None::<u64>);
    let anchor = cx.node_ref();
    let field = cx.node_ref();
    let list_ref = cx.node_ref();
    let caption_ref = caption.as_ref().map(|_| cx.node_ref());
    let error_ref = required.then(|| cx.node_ref());
    let this = cx.this();

    // The field shows the value: a new choice writes its name; a choice
    // cleared from outside (not by typing) empties the field.
    if !V::MANY {
        cx.effect(move |cx| cx[chosen].clone(), move |cx, chosen| match chosen.first() {
            Some(v) => { let shown = words(cx, v); if cx[text] != shown { cx[text] = shown; } cx[typed] = false; }
            None if !cx[typed] => { if !cx[text].is_empty() { cx[text].clear(); } }
            None => {}
        });
        // A single choice no longer among the items is cleared. Multiple
        // choices remain intact when a remote search omits them.
        cx.effect(move |cx| cx[chosen].first().is_some_and(|v| !cx[items].contains(v)), move |cx, gone| if gone { cx[value].clear(); });
    }
    // The items shown: all of them until the user types, then the matches.
    let shown = cx.derive(move |cx| -> Vec<usize> {
        let all = &cx[items];
        if !cx[typed] || cx[text].is_empty() { return (0..all.len()).collect(); }
        let query = &cx[text];
        let search = super::navigation::Search::new(cx, query);
        (0..all.len()).filter(|&i| {
            match &filter {
                Some(matches) => matches(query, &all[i], &words(cx, &all[i])),
                None => search.matches_label(&name(cx, &all[i])),
            }
        }).collect()
    });
    let visible_sections = cx.derive(move |cx| {
        let mut shown = cx[shown].iter().copied().peekable();
        let mut end = 0;
        cx[sections].iter().filter_map(|section| {
            end += section.items.len();
            let items: Vec<_> = core::iter::from_fn(|| shown.next_if(|index| *index < end)).collect();
            (!items.is_empty()).then(|| ListSection { title: section.title.clone(), items })
        }).collect::<Vec<_>>()
    });
    // A new edit restores the first highlight even after Escape, when
    // the new query may still match exactly the same options.
    cx.effect(move |cx| cx[typed].then(|| (cx[text].clone(), cx[shown].clone())), move |cx, matches| if let Some((_, matches)) = matches {
        let first = matches.into_iter().find(|&i| usable(&cx[items][i]));
        if cx[active] != first { cx[active] = first; }
    });
    // The list shows while open with something to show: options, or a
    // load under way, or (allowed) its empty state.
    let showing = cx.derive(move |cx| cx[open] && !read_only && (allows_empty || !cx[shown].is_empty() || loading.is_some_and(|f| f(cx))));
    let close = move |cx: &mut Ui<'b>| { if cx[open] { cx[open] = false; } cx[active] = None; };
    let form = super::forms::form_here();
    let native = form.is_some() && crate::env::validation_here() == crate::env::ValidationBehavior::Native;
    let shows_error = super::forms::shows_now(form, native);
    let invalid = move |cx: &Ctx<'b>| required && !disabled.holds(cx) && !read_only && shows_error(cx) && cx[chosen].is_empty();
    let retain_error = (required && native).then(|| cx.input(false));
    let press_layout = retain_error.map(|_| super::PressFlag::new(cx));
    let show_text = move |cx: &mut Ui<'b>, name: String| {
        let end = name.len();
        cx[text] = name;
        cx[caret] = end;
        cx[anchor_at] = end;
    };
    let revert = move |cx: &mut Ui<'b>| {
        cx[typed] = false;
        let name = if V::MANY { String::new() } else { cx[chosen].first().map(|v| words(cx, v)).unwrap_or_default() };
        show_text(cx, name);
    };
    let commit = move |cx: &mut Ui<'b>, at: usize| {
        let Some(item) = cx[items].get(at).cloned() else { return; };
        if let Some(action) = action.filter(|_| is_action(&item)) {
            close(cx);
            if !V::MANY {
                let before = previous.filter(|_| cx[typed]).map_or_else(|| cx[value].clone(), |slot| cx[slot].clone());
                let displayed = before.chosen().first().map(|choice| words(cx, choice)).unwrap_or_default();
                cx[typed] = false;
                if cx[value] != before { cx[value] = before; }
                show_text(cx, displayed);
            }
            (action.run)(cx, &item);
            return;
        }
        // The corrected choice is valid immediately. Keep the native form's
        // error message available until focus leaves the field.
        if let Some(retain_error) = retain_error && invalid(cx) { cx[retain_error] = true; }
        if V::MANY { cx[value].pick(item); return; }
        close(cx);
        let name = words(cx, &item);
        cx[typed] = false;
        show_text(cx, name);
        if !cx[value].has(&item) { cx[value].pick(item); }
    };
    // Focus leaving with a query: an exact name takes its option, else
    // the rule says.
    let settle = move |cx: &mut Ui<'b>| {
        if !cx[typed] { return; }
        let query = cx[text].clone();
        let exact = cx[items].iter().position(|item| usable(item) && !is_action(item) && words(cx, item).eq_ignore_ascii_case(query.trim()));
        if !V::MANY && let Some(at) = exact { return commit(cx, at); }
        if query.is_empty() { cx[typed] = false; return; }
        match unmatched {
            Unmatched::Revert => revert(cx),
            Unmatched::Keep => {}
            Unmatched::Create => { cx[typed] = false; if let Some(f) = on_create { f(cx, query) } }
        }
    };

    let name_text = caption.clone().or(accessibility_label).unwrap_or_else(|| placeholder.clone());
    let input = crate::rx::text_input::TextInput::new(text).placeholder(placeholder.clone()).node_ref(field).caret(caret).anchor(anchor_at).leave_up_down()
        .label(name_text.clone()).editable_combobox(showing, list_ref);
    let input = match caption_ref { Some(caption_ref) => input.labelled_by_ref(caption_ref), None => input };
    let input = match size { Some(size) => super::Sizes::with_size(input, size), None => input };
    let input = if let Some(error_ref) = error_ref {
        let input = input.required().invalid(invalid).described_by_ref(error_ref);
        if native { input.blocking_submit() } else { input }
    } else { input };
    let input = input
        .on_change(move |cx, now| {
            if let Some(previous) = previous && !cx[typed] { cx[previous] = cx[value].clone(); }
            cx[typed] = true;
            if !V::MANY && !cx[chosen].is_empty() { cx[value].clear(); }
            if !cx[open] && !now.is_empty() { cx[open] = true; }
        })
        .read_only_with(move |_| read_only)
        .disabled(move |cx| disabled.holds(cx))
        .w_full().pr(crate::style::px(32.0));
    // A press on the field keeps the list open: the press that dismissed
    // it (outside the list) opens it again.
    let input = div().flex_1().min_w_0().child(caps.forward(input)).on(crate::rx::MouseDown(crate::events::MouseButton::Left), move |cx, _| {
        let press = crate::events::current_press();
        if press.is_some() && cx[dismissed_by] == press && !cx[open] { cx[open] = true; }
    });
    let toggle = move |cx: &mut Ui<'b>| {
        if disabled.holds(cx) || read_only { return; }
        let press = crate::events::current_press();
        if press.is_some() && cx[dismissed_by] == press { return; }
        let now = !cx[open];
        cx[open] = now;
        if V::MANY && now {
            let next = cx[shown].iter().copied().find(|&i| usable(&cx[items][i]) && cx[value].has(&cx[items][i]))
                .or_else(|| cx[shown].iter().copied().find(|&i| usable(&cx[items][i])));
            cx[active] = next;
        }
        if let Some(el) = cx[field] { el.focus(); }
    };
    // The editable field itself owns the combobox role and popup.
    let mut root = crate::rx::row().items_center().node_ref(anchor)
        .state(State::Disabled, move |cx| disabled.holds(cx))
        .style_with(move |cx, s| if disabled.holds(cx) { s.opacity(0.5) } else { s })
        .on(crate::rx::KeyDown, move |cx, event| {
            use crate::rx::collection::{self, Escape, KeyOptions, KeyState, Keyed, ListDelegate, Mode, Outline, Picked, SelectionLogic, Typeahead};
            if disabled.holds(cx) || read_only { return; }
            let is_open = cx[showing];
            let highlighted = cx[active];
            if is_open && event.key == Key::Enter {
                match highlighted { Some(at) if cx[items].get(at).is_some_and(usable) => commit(cx, at), _ => close(cx) }
                event.stop_propagation();
                return;
            }
            // Tab with the list shown takes the highlighted option, and
            // goes on (React Aria's commit on Tab).
            if is_open && !V::MANY && event.key == Key::Tab {
                if let Some(at) = highlighted.filter(|&at| cx[items].get(at).is_some_and(|item| usable(item) && !is_action(item))) { commit(cx, at); }
                return;
            }
            // Escape closes a list that is open, shown or not; with it
            // closed, Escape is left to what is around.
            if cx[open] && event.key == Key::Escape {
                close(cx);
                if !is_open && unmatched == Unmatched::Revert { revert(cx); }
                event.stop_propagation();
                return;
            }
            // The arrows (and the page keys) move the highlight through
            // the options shown, round past the ends, as the core moves an
            // active descendant from a field; closed, Down opens the list
            // on its first option and Up on its last.
            if !matches!(event.key, Key::Down | Key::Up | Key::PageDown | Key::PageUp) { return; }
            if !is_open && !matches!(event.key, Key::Down | Key::Up) { return; }
            let outcome = {
                let c: &Ctx<'b> = cx;
                let mut o: Outline<usize, (), usize> = Outline::new();
                for (r, &i) in c[shown].iter().enumerate() { o.insert(i, (), r); }
                let off = |i: &usize| !usable(&c[items][*i]);
                let delegate = ListDelegate::new(&o).disabled(&off, collection::DisabledBehavior::All);
                let none = |_: &usize| false;
                let keyed = Keyed { delegate: &delegate, order: &o, selectable: &none, actionable: &none };
                let mut logic = SelectionLogic::new(Mode::None);
                let mut picked = Picked::none();
                let mut typeahead = Typeahead::new();
                let from = if is_open { highlighted.filter(|i| o.contains(i)) } else { None };
                let mut state = KeyState { focused: from, logic: &mut logic, selected: &mut picked, typeahead: &mut typeahead, now: 0.0 };
                let options = KeyOptions { wrap: true, escape: Escape::Keep, select_on_focus: false, no_select_all: true, typeahead: false, from_field: true, rtl: false, mac: crate::platform::primary_is_command() };
                collection::on_key(event.key.clone(), event.modifiers, &keyed, &mut state, &options)
            };
            if !is_open { cx[open] = true; }
            if let Some(to) = outcome.focus && cx[active] != Some(to) { cx[active] = Some(to); }
            event.stop_propagation();
        })
        .on(crate::rx::FocusWithin, move |cx, &on| if !on {
            close(cx);
            settle(cx);
            if let Some(retain_error) = retain_error {
                if cx[retain_error] && !invalid(cx) && let Some(layout) = press_layout {
                    layout.begin(cx);
                }
                cx[retain_error] = false;
            }
        })
        .child(input)
        .child(div().place(crate::rx::At::overlay(|at| at.right(crate::style::px(4.0)).top(crate::style::relative(0.5)).translate_center_y())).look(&kit::<crate::looks::Select>(&SelectPart::Chevron)).role(Role::Button).cursor_pointer()
            .aria_label(crate::strings::KitMessage::ShowOptions)
            .aria_haspopup(crate::a11y::Popup::Listbox).aria_controls(list_ref)
            .expanded(move |cx| cx[showing]).state(State::Disabled, move |cx| disabled.holds(cx) || read_only)
            .not_focusable("the pointer's way to open the list; the field's arrow keys open it from the keyboard")
            .on(crate::rx::Click, move |cx, _| toggle(cx))
            .child(crate::rx::icon(crate::components::IconName::ChevronsUpDown)));
    root.id = id;
    root.take_app_style(&style);
    let mut shell = crate::rx::column();
    if let Some((caption, caption_ref)) = caption.zip(caption_ref) {
        shell = shell.child(div().role(Role::Text).node_ref(caption_ref)
            .child(super::Label::new(caption).for_control(field)));
    }
    shell = shell.child(root).child(crate::rx::show(move |cx| cx[showing]).then(move |crate::rx::Row { cx, .. }| {
        let width = cx[anchor].map_or(200.0, |el| el.bounds().width);
        // The options shown, in a listbox whose focus is virtual: the field
        // keeps focus and points at the highlighted option; the chosen one
        // has a check.
        let mut listbox = super::Listbox::popup(list_ref.within(), move |cx, &at: &usize| name(crate::rx::outer(cx), &cx[items][at]))
            .sections(move |cx| cx[visible_sections].clone())
            .focused(super::Binding::split(move |cx| cx[active], move |cx, to: Option<usize>| crate::rx::enter(cx, this, move |cx| if cx[active] != to { cx[active] = to }).unwrap_or(())))
            .focus(super::Focus::Virtual)
            .marks(if V::MANY { super::Marks::Selection } else { super::Marks::Checks })
            .checked(move |cx, &at| cx[items].get(at).is_some_and(|item| cx[value].has(item)))
            .disabled(move |cx, &at| !usable(&cx[items][at]))
            .no_typeahead()
            .empty(crate::strings::KitMessage::NoMatches);
        if V::MANY {
            listbox = listbox.selection(Binding::split(move |cx| {
                cx[items].iter().enumerate().filter_map(|(i, item)| cx[value].has(item).then_some(i)).collect::<Vec<_>>()
            }, |_, _| {}));
            listbox.pressed = Some(Box::new(move |cx, &at| { crate::rx::enter(cx, this, move |cx| commit(cx, at)); }));
        } else {
            listbox = listbox.on_action(move |cx, &at| { crate::rx::enter(cx, this, move |cx| commit(cx, at)); });
        }
        if let Some(f) = loading { listbox = listbox.loading(move |cx| f(crate::rx::outer(cx))); }
        if let Some((height, estimate)) = estimate { listbox = listbox.virtualized(estimate).h(crate::style::px(height)); }
        if let Some(caption_ref) = caption_ref { listbox = listbox.labelled_by_ref(caption_ref.within()); }
        listbox.outside_field = true;
        listbox.name = Some(name_text.clone());
        let list = super::listbox::popup_surface(anchor.within(), width, dismissed_by.within(), move |cx| cx[open] = false)
            .keeps_focus_outside().closes_on_scroll().p_1()
            .child(listbox);
        crate::rx::portal(list)
    }));
    if let Some(error_ref) = error_ref {
        // A press leaving the field clears its error immediately, but its
        // target must keep its position until that press finishes.
        let reported = cx.derive(move |cx| invalid(cx) || retain_error.is_some_and(|slot| cx[slot]));
        shell = shell.child(crate::rx::show(move |cx| cx[reported] || press_layout.is_some_and(|layout| cx[layout.active]))
            .then_element(move |_| {
                let reported = reported.within();
                div().role(Role::Text).live().text_sm().node_ref(error_ref.within())
                    .text_color(crate::theme::colors().danger)
                    .inert(move |cx| !cx[reported]).style_with(move |cx, s| if cx[reported] { s } else { s.invisible() })
                    .child(crate::rx::Text::from(crate::strings::KitMessage::ChooseAnOption).element())
            }));
    }
    shell
}

controls! {
    { [T: Clone + PartialEq + 'static, V: Choice<Item = T>] Combobox<T, V> => value(V): value; id: id; disabled: disabled; size: size }
}
