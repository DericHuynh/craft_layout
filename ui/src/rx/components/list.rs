//! A list to choose from, after the kit's `List` and `SearchableList`:
//! items, in sections or not, one selected; arrows move the selection
//! (across sections, past empty ones, around the ends), Enter or a click
//! confirms it, and an optional search field keeps the items whose label
//! matches.

use super::{Binding, Bound, Ctx, IntoBinding, IntoView, Ui, View, div, kit};
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::a11y::{Role, State};
use crate::looks::ListPart;
use crate::rx::Text;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

/// Where an item is: its section, and its row in that section.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IndexPath {
    pub section: usize,
    pub row: usize,
}

impl IndexPath {
    /// Row `row` of the first section.
    pub const fn new(row: usize) -> Self { IndexPath { section: 0, row } }
    /// The same row, in section `section`.
    pub const fn section(self, section: usize) -> Self { IndexPath { section, ..self } }
}

/// The item after `from` (`forward`) or before it, among sections of
/// `sizes` items: empty sections are skipped, and past the last item comes
/// the first (and before the first, the last). With no `from`, the first
/// item (or the last). `None` when there are no items.
pub(crate) fn step(sizes: &[usize], from: Option<IndexPath>, forward: bool) -> Option<IndexPath> {
    let flat: Vec<IndexPath> = sizes.iter().enumerate().flat_map(|(section, &n)| (0..n).map(move |row| IndexPath { section, row })).collect();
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

/// A titled group of items.
#[derive(Clone, Debug, PartialEq)]
pub struct ListSection<T> {
    pub title: Option<Text>,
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

/// A list to choose from ([module docs](self)).
pub struct List<'b, T: 'static> {
    sections: Box<dyn Fn(&Ctx) -> Vec<ListSection<T>> + 'b>,
    selected: Binding<'b, Option<T>>,
    label: Box<dyn Fn(&Ctx, &T) -> Text + 'b>,
    query: Option<Binding<'b, String>>,
    confirm: Option<Box<dyn Fn(&mut Ui<'b>, &T) + 'b>>,
    name: Option<Text>,
    id: Option<crate::name::NameId>,
}

impl<'b, T: Clone + PartialEq + core::fmt::Display + 'static> List<'b, T> {
    /// A list over `selected`, naming items by their `Display`.
    pub fn new(selected: impl IntoBinding<'b, Option<T>>) -> Self {
        List::labeled(selected, |_, item: &T| Text::data(alloc::format!("{item}")))
    }
}

impl<'b, T: Clone + PartialEq + 'static> List<'b, T> {
    /// A list over `selected` whose items `label` names.
    pub fn labeled<L: Into<Text>>(selected: impl IntoBinding<'b, Option<T>>, label: impl Fn(&Ctx, &T) -> L + 'b) -> Self {
        List { sections: Box::new(|_| Vec::new()), selected: selected.into_binding(), label: Box::new(move |cx, item| label(cx, item).into()), query: None, confirm: None, name: None, id: None }
    }
    /// Its items, in one section.
    pub fn items(mut self, items: impl IntoIterator<Item = T>) -> Self {
        let items: Vec<T> = items.into_iter().collect();
        self.sections = Box::new(move |_| alloc::vec![ListSection::new(items.clone())]);
        self
    }
    /// Its sections, following cells.
    pub fn sections(mut self, f: impl Fn(&Ctx) -> Vec<ListSection<T>> + 'b) -> Self { self.sections = Box::new(f); self }
    /// A search field over it, its query the list's own.
    pub fn searchable(mut self) -> Self { self.query = Some(Binding::own(String::new())); self }
    /// A search field over it, its query kept where the app says.
    pub fn query(mut self, query: impl IntoBinding<'b, String>) -> Self { self.query = Some(query.into_binding()); self }
    /// Runs `f` with the item chosen: Enter on the selection, or a click.
    pub fn on_confirm(mut self, f: impl Fn(&mut Ui<'b>, &T) + 'b) -> Self { self.confirm = Some(Box::new(f)); self }
}

impl<'b, T: Clone + PartialEq + 'static> From<List<'b, T>> for View<'b> {
    fn from(list: List<'b, T>) -> View<'b> {
        crate::rx::view(move |cx| {
            let List { sections, selected, label, query, confirm, name, id } = list;
            let selected: Bound<'b, Option<T>> = cx.place(selected);
            let query: Option<Bound<'b, String>> = query.map(|q| cx.place(q));
            let label: &'b dyn Fn(&Ctx, &T) -> Text = cx.alloc(label);
            let confirm: Option<&'b dyn Fn(&mut Ui<'b>, &T)> = match confirm { Some(f) => Some(&**cx.alloc(f)), None => None };
            // A row's click runs the confirmation in the list's own scope.
            let this = cx.this();
            // What shows: the sections the query keeps.
            let shown = cx.derive(move |cx| {
                let all = sections(cx);
                match query { Some(q) => search(&all, &cx[q], |item| label(cx, item).words()), None => all }
            });
            let sizes = move |cx: &Ctx| cx[shown].iter().map(|s| s.items.len()).collect::<Vec<_>>();
            let at = move |cx: &Ctx| -> Option<IndexPath> {
                let chosen = cx[selected].as_ref()?;
                cx[shown].iter().enumerate().find_map(|(section, s)| s.items.iter().position(|i| i == chosen).map(|row| IndexPath { section, row }))
            };
            let item_at = move |cx: &Ctx, path: IndexPath| cx[shown].get(path.section).and_then(|s| s.items.get(path.row)).cloned();
            let look = |part| kit::<crate::looks::List>(&part);
            let (option_look, title_look, empty_look) = (look(ListPart::Option), look(ListPart::Label), look(ListPart::Empty));
            let (option_look, title_look): (&'b crate::recipe::Look, &'b crate::recipe::Look) = (cx.alloc(option_look), cx.alloc(title_look));
            let mut root = crate::rx::column().gap_1()
                .on(crate::rx::KeyDown, move |cx, event| {
                    use crate::keymap::KitAction;
                    let to = match event.kit_action() {
                        Some(KitAction::Down) => step(&sizes(cx), at(cx), true),
                        Some(KitAction::Up) => step(&sizes(cx), at(cx), false),
                        Some(KitAction::First) if query.is_none() => step(&sizes(cx), None, true),
                        Some(KitAction::Last) if query.is_none() => step(&sizes(cx), None, false),
                        _ if event.key == crate::events::Key::Enter => {
                            if let (Some(f), Some(chosen)) = (confirm, cx[selected].clone()) { f(cx, &chosen); event.stop_propagation(); }
                            return;
                        }
                        _ => return,
                    };
                    if let Some(item) = to.and_then(|p| item_at(cx, p)) { cx[selected] = Some(item); }
                    event.stop_propagation();
                });
            if let Some(q) = query {
                root = root.child(crate::rx::text_input::TextInput::new(q).placeholder(crate::strings::KitMessage::Search));
            }
            let mut listbox = crate::rx::column().role(Role::Listbox).focusable();
            if let Some(name) = name { listbox = listbox.aria_label(name); }
            // A section per index, its title and items read from what shows
            // now, so a search changes them in place.
            let rows = crate::rx::for_each(move |cx| 0..cx[shown].len()).row(move |section| {
                let index = section.cx[section.item];
                let mut group = crate::rx::column();
                group = group.child(crate::rx::show(move |cx| cx[shown].get(index).and_then(|s| s.title.clone())).then(move |title| {
                    div().look(title_look).child(crate::rx::text(move |cx| cx[title.item].clone())).into()
                }));
                let items = crate::rx::for_each(move |cx| cx[shown].get(index).map(|s| s.items.clone()).unwrap_or_default()).row(move |row| {
                    let item = row.item;
                    let mut option = crate::rx::row().items_center().role(Role::Option).cursor_pointer()
                        .state(State::Selected, move |cx| cx[selected].as_ref() == Some(&cx[item]))
                        .look(&option_look.interactions())
                        .on(crate::rx::Click, move |cx, _| {
                            let chosen = cx[item].clone();
                            cx[selected] = Some(chosen.clone());
                            if let Some(f) = confirm { crate::rx::enter(cx, this, move |cx| f(cx, &chosen)); }
                        });
                    option.style.refine(&option_look.base);
                    let selected_look = option_look.selected.clone();
                    option = option.style_with(move |cx, mut s| { if cx[selected].as_ref() == Some(&cx[item]) { s.refine(&selected_look); } s });
                    option.item(div().text_no_wrap().child(crate::rx::text(move |cx| label(cx, &cx[item]))), |it| it.flex_1()).into()
                });
                group.child(items).into()
            });
            listbox = listbox.child(rows).child(crate::rx::show(move |cx| cx[shown].iter().all(|s| s.items.is_empty()) && cx[shown].iter().all(|s| s.title.is_none()))
                .then(move |_| div().look(&empty_look).child(crate::rx::label(crate::strings::KitMessage::NoMatches)).into()));
            root = root.child(listbox);
            root.id = id;
            root.into()
        })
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
        let sizes = [2, 4, 3];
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
        let sizes = [2, 0, 3, 0, 1];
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
        assert_eq!(step(&[0, 0], None, true), None);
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
    #[allow(deprecated)]
    fn a_search_keeps_sections_with_matches_or_a_matching_title() {
        let label = |s: &&str| String::from(*s);
        let groups = [
            ListSection::titled(Text::fixed("Fruits"), ["Apple", "Banana"]),
            ListSection::titled(Text::fixed("Berries"), ["Blueberry", "Cranberry"]),
            ListSection::titled(Text::fixed("Nuts"), ["Almond"]),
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
