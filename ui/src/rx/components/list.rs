use super::{Binding, Bound, Ctx, IntoBinding, IntoView, Ui, View, div, kit};
use crate::style::{StyleRefinement, Styled};
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::a11y::{Role, State};
use crate::looks::ListPart;
use crate::rx::{Nested, Text};
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

/// Where an item is: its section, and its row in that section.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IndexPath {
    /// The section, from 0.
    pub section: usize,
    /// The row within its section, from 0.
    pub row: usize,
}

impl IndexPath {
    /// Row `row` of the first section.
    pub const fn new(row: usize) -> Self { IndexPath { section: 0, row } }
    /// The same row, in section `section`.
    pub const fn section(self, section: usize) -> Self { IndexPath { section, ..self } }
}

/// The usable item after `from` (`forward`) or before it, among sections
/// whose items are usable or not (`usable[section][row]`): empty sections
/// and unusable items are skipped, and past the last item comes the first
/// (and before the first, the last). With no `from`, the first item (or
/// the last). `None` when no item is usable.
pub(crate) fn step(usable: &[Vec<bool>], from: Option<IndexPath>, forward: bool) -> Option<IndexPath> {
    let flat: Vec<IndexPath> = usable.iter().enumerate().flat_map(|(section, rows)| rows.iter().enumerate().filter(|(_, ok)| **ok).map(move |(row, _)| IndexPath { section, row })).collect();
    if flat.is_empty() { return None; }
    let at = from.and_then(|f| flat.iter().position(|p| *p == f));
    let index = match (at, forward) {
        (None, true) => 0,
        (None, false) => flat.len() - 1,
        (Some(i), true) => (i + 1) % flat.len(),
        (Some(i), false) => (i + flat.len() - 1) % flat.len(),
    };
    Some(flat[index])
}

/// What a shift-click or a shift-arrow to `to` selects among `order`: the
/// inclusive run from `anchor` to `to` (either way round), in `order`'s
/// order. With no anchor, or one `order` no longer holds, `to` alone,
/// which becomes the anchor. The anchor stays where it is, so each step
/// measures from it again (a run shrinks as well as grows). Returns the
/// run and the anchor.
pub(crate) fn extend_to<T: Clone + PartialEq>(order: &[T], anchor: Option<&T>, to: &T) -> (Vec<T>, T) {
    let at = |k: &T| order.iter().position(|x| x == k);
    match (anchor.and_then(|a| at(a)), at(to)) {
        (Some(a), Some(t)) => (order[a.min(t)..=a.max(t)].to_vec(), order[a].clone()),
        _ => (alloc::vec![to.clone()], to.clone()),
    }
}

/// A titled group of items.
#[derive(Clone, Debug, PartialEq)]
pub struct ListSection<T> {
    /// The heading over the items, if any.
    pub title: Option<Text>,
    /// The items, in order.
    pub items: Vec<T>,
}

impl<T> ListSection<T> {
    /// Items with no title.
    pub fn new(items: impl IntoIterator<Item = T>) -> Self { ListSection { title: None, items: items.into_iter().collect() } }
    /// Items under `title`.
    pub fn titled(title: impl Into<Text>, items: impl IntoIterator<Item = T>) -> Self { ListSection { title: Some(title.into()), items: items.into_iter().collect() } }
}

/// The sections, keeping the items whose label contains `query` (ignoring
/// case): a section with none goes, unless its title matches, which keeps
/// it with only its matching items. An empty query keeps everything.
pub(crate) fn search<T: Clone>(sections: &[ListSection<T>], query: &str, label: impl Fn(&T) -> String) -> Vec<ListSection<T>> {
    let query = query.trim().to_lowercase();
    if query.is_empty() { return sections.to_vec(); }
    sections.iter().filter_map(|section| {
        let items: Vec<T> = section.items.iter().filter(|item| label(item).to_lowercase().contains(&query)).cloned().collect();
        let title_matches = section.title.as_ref().is_some_and(|t| t.words().to_lowercase().contains(&query));
        (!items.is_empty() || title_matches).then(|| ListSection { title: section.title.clone(), items })
    }).collect()
}

/// A list to choose from.
///
/// A list to choose from, after the kit's `List` and `SearchableList`:
/// items, in sections or not, one selected; arrows move the selection
/// (across sections, past empty ones, around the ends), Enter or a click
/// confirms it, and an optional search field keeps the items whose label
/// matches.
///
/// With [`List::checked_items`] it chooses several: a check shows before
/// each item chosen, Space checks or unchecks the selected one, and
/// Shift+click or Shift+Up and Down check the run from the anchor (the
/// item last selected without Shift) to the item reached.
pub struct List<'b, T: 'static> {
    sections: Box<dyn Fn(&Ctx<'b>) -> Vec<ListSection<T>> + 'b>,
    selected: Binding<'b, Option<T>>,
    label: Box<dyn Fn(&Ctx<'b>, &T) -> Text + 'b>,
    query: Option<Binding<'b, String>>,
    confirm: Option<Box<dyn Fn(&mut Ui<'b>, &T) + 'b>>,
    disabled: Option<Box<dyn Fn(&Ctx<'b>, &T) -> bool + 'b>>,
    keywords: Option<Box<dyn Fn(&Ctx<'b>, &T) -> Vec<Text> + 'b>>,
    hint: Option<Box<dyn Fn(&T) -> Option<Text> + 'b>>,
    checked: Option<Box<dyn Fn(&Ctx<'b>, &T) -> bool + 'b>>,
    many: Option<Binding<'b, Vec<T>>>,
    icon: Option<Box<dyn Fn(&T) -> Option<crate::components::IconName> + 'b>>,
    subtitle: Option<Box<dyn Fn(&T) -> Option<Text> + 'b>>,
    follow_search: bool,
    placeholder: Text,
    name: Option<Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<'b, T: 'static> Styled for List<'b, T> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, T: Clone + PartialEq + core::fmt::Display + 'static> List<'b, T> {
    /// A list over `selected`, naming items by their `Display`.
    pub fn new(selected: impl IntoBinding<'b, Option<T>>) -> Self {
        List::labeled(selected, |_, item: &T| Text::data(alloc::format!("{item}")))
    }
}

impl<'b, T: Clone + PartialEq + 'static> List<'b, T> {
    /// A list over `selected` whose items `label` names.
    pub fn labeled<L: Into<Text>>(selected: impl IntoBinding<'b, Option<T>>, label: impl Fn(&Ctx<'b>, &T) -> L + 'b) -> Self {
        List { sections: Box::new(|_| Vec::new()), selected: selected.into_binding(), label: Box::new(move |cx, item| label(cx, item).into()), query: None, confirm: None, disabled: None, keywords: None, hint: None, checked: None, many: None, icon: None, subtitle: None, follow_search: false, placeholder: Text::from(crate::strings::KitMessage::Search), name: None, id: None, style: StyleRefinement::default() }
    }
    /// Its items, in one section.
    pub fn items(mut self, items: impl IntoIterator<Item = T>) -> Self {
        let items: Vec<T> = items.into_iter().collect();
        self.sections = Box::new(move |_| alloc::vec![ListSection::new(items.clone())]);
        self
    }
    /// Its sections, following cells.
    pub fn sections(mut self, f: impl Fn(&Ctx<'b>) -> Vec<ListSection<T>> + 'b) -> Self { self.sections = Box::new(f); self }
    /// A search field over it, its query the list's own.
    pub fn searchable(mut self) -> Self { self.query = Some(Binding::own(String::new())); self }
    /// What the search field shows while empty (`Search…` by default).
    pub fn placeholder(mut self, text: impl Into<Text>) -> Self { self.placeholder = text.into(); self }
    /// A search field over it, its query kept where the app says.
    pub fn query(mut self, query: impl IntoBinding<'b, String>) -> Self { self.query = Some(query.into_binding()); self }
    /// Runs `f` with the item chosen: Enter on the selection, or a click.
    pub fn on_confirm(mut self, f: impl Fn(&mut Ui<'b>, &T) + 'b) -> Self { self.confirm = Some(Box::new(f)); self }
    /// Items `f` holds disabled (following cells: a command whose action
    /// is unavailable): shown, but the arrows pass them and neither a
    /// click nor Enter chooses them.
    pub fn disabled_items(mut self, f: impl Fn(&Ctx<'b>, &T) -> bool + 'b) -> Self { self.disabled = Some(Box::new(f)); self }
    /// More words a search matches an item by, besides its label.
    pub fn keywords(mut self, f: impl Fn(&Ctx<'b>, &T) -> Vec<Text> + 'b) -> Self { self.keywords = Some(Box::new(f)); self }
    /// Text shown at an item's end (a shortcut, a count).
    pub fn hint(mut self, f: impl Fn(&T) -> Option<Text> + 'b) -> Self { self.hint = Some(Box::new(f)); self }
    /// An icon before an item's label, where `f` gives one.
    pub fn icon(mut self, f: impl Fn(&T) -> Option<crate::components::IconName> + 'b) -> Self { self.icon = Some(Box::new(f)); self }
    /// A line under an item's label in a muted color, where `f` gives one:
    /// read as the item's description.
    pub fn subtitle(mut self, f: impl Fn(&T) -> Option<Text> + 'b) -> Self { self.subtitle = Some(Box::new(f)); self }
    /// A check before the items `f` holds checked (a setting that is on).
    pub fn checked(mut self, f: impl Fn(&Ctx<'b>, &T) -> bool + 'b) -> Self { self.checked = Some(Box::new(f)); self }
    /// It chooses several: the items checked, kept where the app says. A
    /// check shows before each; Space checks or unchecks the selected item
    /// (with no search field, whose Space types); Shift+click and
    /// Shift+Up or Down check the inclusive run from the anchor, the item
    /// last selected without Shift, to the one reached, in place of the
    /// items checked before. (It replaces [`checked`](Self::checked).)
    pub fn checked_items(mut self, items: impl IntoBinding<'b, Vec<T>>) -> Self { self.many = Some(items.into_binding()); self }
    /// The selection is a highlight that follows the search: each query
    /// selects its first usable match (a command palette's).
    pub fn follow_search(mut self) -> Self { self.follow_search = true; self }
}

impl<'b, T: Clone + PartialEq + 'static> From<List<'b, T>> for View<'b> {
    fn from(mut list: List<'b, T>) -> View<'b> {
        let style = core::mem::take(&mut list.style);
        super::restyle(crate::rx::view(move |cx| {
            let List { sections, selected, label, query, confirm, disabled, keywords, hint, checked, many, icon, subtitle, follow_search, placeholder, name, id, style: _ } = list;
            let selected: Bound<'b, Option<T>> = cx.place(selected);
            // Choosing several: the items checked, and the anchor a shift
            // extends from (the item last selected without it).
            let many: Option<Bound<'b, Vec<T>>> = many.map(|m| cx.place(m));
            let anchor = cx.input(None::<T>);
            let query: Option<Bound<'b, String>> = query.map(|q| cx.place(q));
            let label: &'b dyn Fn(&Ctx<'b>, &T) -> Text = cx.alloc(label);
            let disabled: &'b dyn Fn(&Ctx<'b>, &T) -> bool = match disabled { Some(f) => &**cx.alloc(f), None => &|_: &Ctx<'b>, _: &T| false };
            let keywords: Option<&'b dyn Fn(&Ctx<'b>, &T) -> Vec<Text>> = match keywords { Some(f) => Some(&**cx.alloc(f)), None => None };
            let hint: Option<&'b dyn Fn(&T) -> Option<Text>> = match hint { Some(f) => Some(&**cx.alloc(f)), None => None };
            let icon: Option<&'b dyn Fn(&T) -> Option<crate::components::IconName>> = match icon { Some(f) => Some(&**cx.alloc(f)), None => None };
            let subtitle: Option<&'b dyn Fn(&T) -> Option<Text>> = match subtitle { Some(f) => Some(&**cx.alloc(f)), None => None };
            let checked: Option<&'b dyn Fn(&Ctx<'b>, &T) -> bool> = match (many, checked) {
                (Some(many), _) => Some(cx.alloc(move |cx: &Ctx<'b>, item: &T| cx[many].contains(item))),
                (None, Some(f)) => Some(&**cx.alloc(f)),
                (None, None) => None,
            };
            let confirm: Option<&'b dyn Fn(&mut Ui<'b>, &T)> = match confirm { Some(f) => Some(&**cx.alloc(f)), None => None };
            // A row's click runs the confirmation in the list's own scope.
            let this = cx.this();
            // What shows: the sections the query keeps, matching an item's
            // label or its keywords.
            // Each item goes with its place among all of them: its row's key,
            // so a row keeps its item while a search narrows the list.
            let shown = cx.derive(move |cx| {
                let mut place = 0;
                let all: Vec<ListSection<(usize, T)>> = sections(cx).into_iter()
                    .map(|s| ListSection { title: s.title, items: s.items.into_iter().map(|t| { place += 1; (place - 1, t) }).collect() })
                    .collect();
                let words = |(_, item): &(usize, T)| {
                    let mut words = label(cx, item).words();
                    for keyword in keywords.map(|k| k(cx, item)).unwrap_or_default() { words.push('\u{1f}'); words.push_str(&keyword.words()); }
                    words
                };
                match query { Some(q) => search(&all, &cx[q], words), None => all }
            });
            let sizes = move |cx: &Ctx<'b>| cx[shown].iter().map(|s| s.items.iter().map(|(_, i)| !disabled(cx, i)).collect()).collect::<Vec<Vec<bool>>>();
            // A highlight that follows the search: each query (and the first
            // showing) selects the first usable match.
            if follow_search {
                cx.effect(move |cx| step(&sizes(cx), None, true).and_then(|p| cx[shown].get(p.section).and_then(|s| s.items.get(p.row)).map(|(_, t)| t.clone())), move |cx, first| cx[selected] = first);
            }
            let at = move |cx: &Ctx<'b>| -> Option<IndexPath> {
                let chosen = cx[selected].as_ref()?;
                cx[shown].iter().enumerate().find_map(|(section, s)| s.items.iter().position(|(_, i)| i == chosen).map(|row| IndexPath { section, row }))
            };
            let item_at = move |cx: &Ctx<'b>, path: IndexPath| cx[shown].get(path.section).and_then(|s| s.items.get(path.row)).map(|(_, t)| t.clone());
            // Selects `item`: with Shift while choosing several, checking
            // the run from the anchor to it; else it becomes the anchor.
            let select = crate::rx::callback_with(move |cx, (item, shift): (T, bool)| {
                match many.filter(|_| shift) {
                    Some(many) => {
                        let order: Vec<T> = cx[shown].iter().flat_map(|s| s.items.iter().map(|(_, t)| t.clone())).filter(|t| !disabled(crate::rx::outer(cx), t)).collect();
                        let from = cx[anchor].clone().or_else(|| cx[selected].clone());
                        let (run, from) = extend_to(&order, from.as_ref(), &item);
                        cx[anchor] = Some(from);
                        if cx[many] != run { cx[many] = run; }
                    }
                    None => cx[anchor] = Some(item.clone()),
                }
                cx[selected] = Some(item);
            });
            let select: crate::rx::CallbackWith<'b, 'b, (T, bool)> = cx.alloc(select);
            let look = |part| kit::<crate::looks::List>(&part);
            let (option_look, title_look, empty_look) = (look(ListPart::Option), look(ListPart::Label), look(ListPart::Empty));
            let (option_look, title_look): (&'b crate::recipe::Look, &'b crate::recipe::Look) = (cx.alloc(option_look), cx.alloc(title_look));
            let mut root = crate::rx::column().gap_1()
                .on(crate::rx::KeyDown, move |cx, event| {
                    use crate::keymap::KitAction;
                    use crate::events::Key;
                    // Shift+Up and Down extend a run while choosing several.
                    let shift = event.modifiers.shift && many.is_some();
                    let action = if shift { match event.key { Key::Up => Some(KitAction::Up), Key::Down => Some(KitAction::Down), _ => None } } else { event.kit_action() };
                    let to = match action {
                        Some(KitAction::Down) => step(&sizes(cx), at(cx), true),
                        Some(KitAction::Up) => step(&sizes(cx), at(cx), false),
                        Some(KitAction::First) if query.is_none() => step(&sizes(cx), None, true),
                        Some(KitAction::Last) if query.is_none() => step(&sizes(cx), None, false),
                        _ if event.key == Key::Enter => {
                            if let (Some(f), Some(chosen)) = (confirm, cx[selected].clone().filter(|c| !disabled(cx, c))) { f(cx, &chosen); event.stop_propagation(); }
                            return;
                        }
                        // Space checks the selected item, or unchecks it.
                        _ if event.key == Key::Space && query.is_none() && many.is_some() => {
                            if let (Some(many), Some(item)) = (many, cx[selected].clone().filter(|c| !disabled(cx, c))) {
                                let mut items = cx[many].clone();
                                if let Some(at) = items.iter().position(|x| *x == item) { items.remove(at); } else { items.push(item); }
                                cx[many] = items;
                                event.stop_propagation();
                            }
                            return;
                        }
                        _ => return,
                    };
                    if let Some(item) = to.and_then(|p| item_at(cx, p)) { select(cx.nested(), (item, shift)); }
                    event.stop_propagation();
                });
            if let Some(q) = query {
                root = root.child(div().part(crate::name::Part::Search).child(crate::rx::text_input::TextInput::new(q).placeholder(placeholder)));
            }
            let mut listbox = crate::rx::column().role(Role::Listbox).focusable();
            if let Some(name) = name { listbox = listbox.aria_label(name); }
            // A section per index, its title and items read from what shows
            // now, so a search changes them in place.
            let rows = crate::rx::for_each(move |cx| 0..cx[shown].len()).row(move |section| {
                let index = section.cx[section.item];
                // A group to assistive technology, named by its title: its
                // options are counted within it ("2 of 3" in Fruit).
                let mut group = crate::rx::column().role(Role::Group)
                    .aria_label_with(move |cx| cx[shown].get(index).and_then(|s| s.title.clone()).unwrap_or_else(|| Text::data(String::new())));
                group = group.child(crate::rx::show(move |cx| cx[shown].get(index).and_then(|s| s.title.clone())).then(move |title| {
                    div().look(title_look).child(crate::rx::text(move |cx| cx[title.item].clone())).into()
                }));
                let items = crate::rx::for_each(move |cx| cx[shown].get(index).map(|s| s.items.clone()).unwrap_or_default()).pairs().row(move |row| {
                    let item = row.item;
                    let off = row.cx.reader(move |cx| disabled(crate::rx::outer(cx), &cx[item]));
                    let mut option = crate::rx::row().items_center().role(Role::Option)
                        .state(State::Selected, move |cx| cx[selected].as_ref() == Some(&cx[item]))
                        // Focus stays on the listbox; the highlight is announced.
                        .aria_active_descendant(move |cx| cx[selected].as_ref() == Some(&cx[item]))
                        .state(State::Disabled, off)
                        .look(&option_look.interactions())
                        .on(crate::rx::Click, move |cx, event| {
                            let chosen = cx[item].clone();
                            if disabled(crate::rx::outer(cx), &chosen) { return; }
                            // A shift-click extends a run; it confirms nothing.
                            let shift = event.modifiers.shift && many.is_some();
                            select(cx.nested(), (chosen.clone(), shift));
                            if shift { return; }
                            if let Some(f) = confirm { crate::rx::enter(cx, this, move |cx| f(cx, &chosen)); }
                        });
                    option.style.refine(&option_look.base);
                    option = option.style_with(move |cx, mut s| {
                        if off(cx) { s.refine(&option_look.disabled); return s; }
                        s = s.cursor_pointer();
                        if cx[selected].as_ref() == Some(&cx[item]) { s.refine(&option_look.selected); }
                        s
                    });
                    if let Some(checked) = checked {
                        let on = row.cx.reader(move |cx| checked(crate::rx::outer(cx), &cx[item]));
                        option = option.state(State::Checked, on)
                            .child(div().size_4().child(crate::rx::show(on).then(|_| crate::rx::icon(crate::components::IconName::Check).into())).flex_shrink_0());
                    }
                    if let Some(icon) = icon {
                        let now = row.cx.untracked(item).clone();
                        if let Some(icon) = icon(&now) { option = option.child(div().role(Role::Presentation).size_4().mr_2().flex_shrink_0().child(crate::rx::icon(icon))); }
                    }
                    let mut words = div().flex_1().min_w(crate::style::px(0.0)).child(div().text_no_wrap().child(crate::rx::text(move |cx| label(crate::rx::outer(cx), &cx[item]))));
                    if let Some(subtitle) = subtitle {
                        let now = row.cx.untracked(item).clone();
                        if let Some(line) = subtitle(&now) {
                            // Named by its label; the line under it is its description.
                            option = option.aria_label(label(crate::rx::outer(row.cx), &now)).aria_description(line.clone());
                            words = words.child(div().role(Role::Presentation).text_xs().text_color(crate::theme::colors().muted_foreground).text_no_wrap().child(line.element()));
                        }
                    }
                    option = option.child(words);
                    if let Some(hint) = hint {
                        // Named by its label alone, not the hint after it.
                        let now = row.cx.untracked(item).clone();
                        option = option.aria_label(label(crate::rx::outer(row.cx), &now));
                        let kbd = kit::<crate::looks::Kbd>(&());
                        option = option.child(crate::rx::show(move |cx| hint(&cx[item]).is_some()).then(move |_| {
                            crate::rx::row().items_center().look(&kbd).text_no_wrap().child(crate::rx::text(move |cx| hint(&cx[item]).unwrap_or_default())).into()
                        }));
                    }
                    option.into()
                });
                group.child(items).into()
            });
            listbox = listbox.child(rows).child(crate::rx::show(move |cx| cx[shown].iter().all(|s| s.items.is_empty()) && cx[shown].iter().all(|s| s.title.is_none()))
                .then(move |_| div().look(&empty_look).child(crate::rx::label(crate::strings::KitMessage::NoMatches)).into()));
            root = root.child(listbox);
            root.id = id;
            root
        }), style)
    }
}

impl<'b, T: Clone + PartialEq + 'static> IntoView<'b> for List<'b, T> { fn into_view(self) -> View<'b> { self.into() } }

controls! {
    { ['b, T: Clone + PartialEq + 'static] List<'b, T> => id: id; label: name }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GPUI's `test_prev_next`: sections of 2, 4 and 3 rows.
    #[test]
    fn prev_next_go_through_sections_and_around() {
        let sizes = [vec![true; 2], vec![true; 4], vec![true; 3]];
        let next = |p: IndexPath| step(&sizes, Some(p), true).unwrap();
        let prev = |p: IndexPath| step(&sizes, Some(p), false).unwrap();
        assert_eq!(next(IndexPath::new(0).section(0)), IndexPath::new(1).section(0));
        assert_eq!(next(IndexPath::new(1).section(0)), IndexPath::new(0).section(1));
        assert_eq!(next(IndexPath::new(0).section(1)), IndexPath::new(1).section(1));
        assert_eq!(next(IndexPath::new(3).section(1)), IndexPath::new(0).section(2));
        assert_eq!(next(IndexPath::new(0).section(2)), IndexPath::new(1).section(2));
        assert_eq!(next(IndexPath::new(1).section(2)), IndexPath::new(2).section(2));
        assert_eq!(next(IndexPath::new(2).section(2)), IndexPath::new(0).section(0));
        assert_eq!(prev(IndexPath::new(0).section(0)), IndexPath::new(2).section(2));
        assert_eq!(prev(IndexPath::new(1).section(0)), IndexPath::new(0).section(0));
        assert_eq!(prev(IndexPath::new(0).section(1)), IndexPath::new(1).section(0));
        assert_eq!(prev(IndexPath::new(1).section(1)), IndexPath::new(0).section(1));
        assert_eq!(prev(IndexPath::new(3).section(1)), IndexPath::new(2).section(1));
        assert_eq!(prev(IndexPath::new(0).section(2)), IndexPath::new(3).section(1));
    }

    /// GPUI's `test_prev_next_with_empty_sections`: 2, 0, 3, 0 and 1 rows.
    #[test]
    fn prev_next_skip_empty_sections() {
        let sizes = [vec![true; 2], vec![], vec![true; 3], vec![], vec![true; 1]];
        let next = |p: IndexPath| step(&sizes, Some(p), true).unwrap();
        let prev = |p: IndexPath| step(&sizes, Some(p), false).unwrap();
        assert_eq!(next(IndexPath::new(0).section(0)), IndexPath::new(1).section(0));
        assert_eq!(next(IndexPath::new(1).section(0)), IndexPath::new(0).section(2));
        assert_eq!(next(IndexPath::new(0).section(2)), IndexPath::new(1).section(2));
        assert_eq!(next(IndexPath::new(2).section(2)), IndexPath::new(0).section(4));
        assert_eq!(next(IndexPath::new(0).section(4)), IndexPath::new(0).section(0));
        assert_eq!(prev(IndexPath::new(0).section(0)), IndexPath::new(0).section(4));
        assert_eq!(prev(IndexPath::new(0).section(2)), IndexPath::new(1).section(0));
        assert_eq!(prev(IndexPath::new(0).section(4)), IndexPath::new(2).section(2));
        assert_eq!(prev(IndexPath::new(1).section(2)), IndexPath::new(0).section(2));
        assert_eq!(prev(IndexPath::new(2).section(2)), IndexPath::new(1).section(2));
        assert_eq!(step(&[vec![], vec![false]], None, true), None, "no usable item");
        assert_eq!(step(&[vec![false, true, false]], Some(IndexPath::new(1)), true), Some(IndexPath::new(1)), "disabled items are passed");
    }

    /// GPUI's `test_searchable_vec_maps_matched_rows_to_items`.
    #[test]
    fn a_search_keeps_matching_items() {
        let label = |s: &&str| String::from(*s);
        let all = [ListSection::new(["Rust", "Go", "Ruby"])];
        let found = search(&all, "ru", label);
        assert_eq!(found[0].items, ["Rust", "Ruby"]);
        assert_eq!(search(&all, "", label)[0].items.len(), 3);
    }

    /// GPUI's `test_searchable_group_keeps_matched_rows`.
    #[test]
    fn a_search_keeps_sections_with_matches_or_a_matching_title() {
        let label = |s: &&str| String::from(*s);
        let groups = [
            ListSection::titled(Text::untranslated("Fruits"), ["Apple", "Banana"]),
            ListSection::titled(Text::untranslated("Berries"), ["Blueberry", "Cranberry"]),
            ListSection::titled(Text::untranslated("Nuts"), ["Almond"]),
        ];
        let found = search(&groups, "cran", label);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].items, ["Cranberry"]);
        // A title match keeps the section, with only its matching rows.
        let found = search(&groups, "nuts", label);
        assert_eq!(found.len(), 1);
        assert!(found[0].items.is_empty());
        let found = search(&groups, "b", label);
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].items, ["Blueberry", "Cranberry"]);
    }
}
