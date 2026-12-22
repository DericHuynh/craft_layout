use super::{Binding, Ctx, IntoBinding, Ui, div, kit};
use super::listbox::{Focus, Listbox, ListSection, Marks};
use crate::rx::collection::Escape;
use crate::style::{StyleRefinement, Styled};
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::a11y::Role;
use crate::rx::Text;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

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
    caps: crate::rx::Capabilities<'b>,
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
    preview: Option<crate::rx::drag::PreviewContent<'b, T>>,
    reorder: Option<Box<dyn Fn(&mut Ui<'b>, &crate::rx::drag::Reorder<T>) + 'b>>,
    placeholder: Text,
    name: Option<Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<'b, T: 'static> crate::rx::DragPreview<'b> for List<'b, T> {
    type Item = T;
    fn preview_slot(&mut self) -> &mut Option<crate::rx::drag::PreviewContent<'b, T>> {
        &mut self.preview
    }
}

impl<T: 'static> Styled for List<'_, T> {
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
        List { caps: Default::default(), sections: Box::new(|_| Vec::new()), selected: selected.into_binding(), label: Box::new(move |cx, item| label(cx, item).into()), query: None, confirm: None, disabled: None, keywords: None, hint: None, checked: None, many: None, icon: None, subtitle: None, follow_search: false, reorder: None, preview: None, placeholder: Text::from(crate::strings::KitMessage::Search), name: None, id: None, style: StyleRefinement::default() }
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
    /// Its items drag to other places in it (by the pointer, a finger's
    /// long press, or Enter from the keyboard); `f` puts them there.
    pub fn on_reorder(mut self, f: impl Fn(&mut Ui<'b>, &crate::rx::drag::Reorder<T>) + 'b) -> Self { self.reorder = Some(Box::new(f)); self }
}

capabilities!([T: Clone + PartialEq + 'static] List<T>, caps => Focusable, Scrollable);

impl<'b, T: Clone + PartialEq + 'static> crate::rx::Component<'b> for List<'b, T> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let List { caps, sections, selected, label, query, confirm, disabled, keywords, hint, checked, many, icon, subtitle, follow_search, reorder, preview, placeholder, name, id, style } = self;
        let root = {
            // A listbox over the items' places among all of them: an item
            // is its place's, so items need not be ordered, and a row keeps
            // its item while a search narrows the list.
            let all = cx.derive(move |cx| sections(cx));
            let item = move |cx: &Ctx<'b>, at: usize| cx[all].iter().flat_map(|s| s.items.iter()).nth(at).cloned();
            let place = move |cx: &Ctx<'b>, t: &T| cx[all].iter().flat_map(|s| s.items.iter()).position(|i| i == t);
            let item: &'b dyn Fn(&Ctx<'b>, usize) -> Option<T> = cx.alloc(item);
            let place: &'b dyn Fn(&Ctx<'b>, &T) -> Option<usize> = cx.alloc(place);
            let label: &'b dyn Fn(&Ctx<'b>, &T) -> Text = cx.alloc(label);
            let disabled: Option<&'b dyn Fn(&Ctx<'b>, &T) -> bool> = match disabled { Some(f) => Some(&**cx.alloc(f)), None => None };
            let keywords: Option<&'b dyn Fn(&Ctx<'b>, &T) -> Vec<Text>> = match keywords { Some(f) => Some(&**cx.alloc(f)), None => None };
            let hint: Option<&'b dyn Fn(&T) -> Option<Text>> = match hint { Some(f) => Some(&**cx.alloc(f)), None => None };
            let icon: Option<&'b dyn Fn(&T) -> Option<crate::components::IconName>> = match icon { Some(f) => Some(&**cx.alloc(f)), None => None };
            let subtitle: Option<&'b dyn Fn(&T) -> Option<Text>> = match subtitle { Some(f) => Some(&**cx.alloc(f)), None => None };
            let checked: Option<&'b dyn Fn(&Ctx<'b>, &T) -> bool> = match checked { Some(f) => Some(&**cx.alloc(f)), None => None };
            let confirm: Option<&'b dyn Fn(&mut Ui<'b>, &T)> = match confirm { Some(f) => Some(&**cx.alloc(f)), None => None };
            let selected = cx.place(selected);
            // The highlight, as a place.
            let focused: Binding<'b, Option<usize>> = Binding::Split(
                Box::new(move |cx| cx[selected].as_ref().and_then(|t| place(cx, t))),
                Box::new(move |cx, at| { let now = at.and_then(|at| item(cx, at)); if cx[selected] != now { cx[selected] = now; } }),
            );
            let text = move |cx: &Ctx<'b>, at: &usize| item(cx, *at).map(|t| label(cx, &t)).unwrap_or_else(|| Text::data(String::new()));
            let mut listbox = Listbox::labeled(text)
                .sections(move |cx| {
                    let mut at = 0;
                    cx[all].iter().map(|s| ListSection { title: s.title.clone(), items: s.items.iter().map(|_| { at += 1; at - 1 }).collect() }).collect()
                })
                .focused(focused)
                .focus(Focus::Virtual)
                .marks(Marks::Checks)
                .escape(Escape::Keep)
                .wrap()
                .empty(crate::strings::KitMessage::NoMatches)
                .placeholder(placeholder)
                .description(move |cx, at| item(cx, *at).and_then(|t| subtitle.and_then(|f| f(&t))))
                .option(move |row| {
                    let (cx, at) = (row.cx, row.key);
                    let now = item(crate::rx::outer(cx), at);
                    let mut content = crate::rx::row().items_center().flex_1().min_w(crate::style::px(0.0));
                    if let (Some(icon), Some(now)) = (icon, &now) && let Some(icon) = icon(now) {
                        content = content.child(div().role(Role::Presentation).size_4().mr_2().flex_shrink_0().child(crate::rx::icon(icon)));
                    }
                    let mut words = div().flex_1().min_w(crate::style::px(0.0)).child(div().text_no_wrap().child(crate::rx::text(move |cx| text(crate::rx::outer(cx), &at))));
                    if let (Some(subtitle), Some(now)) = (subtitle, &now) && let Some(line) = subtitle(now) {
                        words = words.child(div().role(Role::Presentation).text_xs().text_color(crate::theme::colors().muted_foreground).text_no_wrap().child(line.element()));
                    }
                    content = content.child(words);
                    if let (Some(hint), Some(now)) = (hint, now) && let Some(keys) = hint(&now) {
                        let kbd = kit::<crate::looks::Kbd>(&());
                        content = content.child(crate::rx::row().items_center().look(&kbd).text_no_wrap().child(crate::rx::label(keys)));
                    }
                    content.into()
                });
            if let Some(f) = checked { listbox = listbox.checked(move |cx, at| item(cx, *at).is_some_and(|t| f(cx, &t))); }
            if let Some(f) = disabled { listbox = listbox.disabled(move |cx, at| item(cx, *at).is_some_and(|t| f(cx, &t))); }
            if let Some(f) = confirm { listbox = listbox.on_action(move |cx, at| if let Some(t) = item(cx, *at) { f(cx, &t) }); }
            if let Some(q) = query {
                // An item matches by its label or a keyword.
                listbox = listbox.search(q).focus(Focus::Virtual).matching(move |cx, at, q| {
                    let Some(t) = item(cx, *at) else { return false };
                    let q = crate::intl::fold(q);
                    core::iter::once(label(cx, &t)).chain(keywords.map(|k| k(cx, &t)).unwrap_or_default()).any(|w| crate::intl::fold(&w.words()).contains(&q))
                });
            }
            if follow_search { listbox = listbox.follow_search(); }
            if let Some(f) = reorder {
                if let Some(render) = preview {
                    use crate::rx::DragPreview;
                    listbox = listbox.drag_preview(move |cx, indices| {
                        let keys: Vec<T> = indices.iter().filter_map(|&i| item(crate::rx::outer(cx), i)).collect();
                        render(cx, &keys)
                    });
                }
                // Places back to items.
                let f: &'b dyn Fn(&mut Ui<'b>, &crate::rx::drag::Reorder<T>) = &**cx.alloc(f);
                listbox = listbox.on_reorder(move |cx, e| {
                    use crate::rx::collection::DropTarget;
                    let keys: Vec<T> = e.keys.iter().filter_map(|at| item(cx, *at)).collect();
                    let target = match &e.target {
                        DropTarget::Root => Some(DropTarget::Root),
                        DropTarget::Item(at, p) => item(cx, *at).map(|t| DropTarget::Item(t, *p)),
                    };
                    if let Some(target) = target { f(cx, &crate::rx::drag::Reorder { keys, target, operation: e.operation }); }
                });
            }
            if let Some(many) = many {
                // The items checked, as places.
                let many = cx.place(many);
                let places: Binding<'b, Vec<usize>> = Binding::Split(
                    Box::new(move |cx| cx[many].iter().filter_map(|t| place(cx, t)).collect()),
                    Box::new(move |cx, ats| { let now: Vec<T> = ats.into_iter().filter_map(|at| item(cx, at)).collect(); if cx[many] != now { cx[many] = now; } }),
                );
                listbox = listbox.selection(places);
            }
            if let Some(name) = name { listbox.name = Some(name); }
            listbox.id = id;
            caps.forward(listbox)
        };
        super::restyle(root.into(), style)
    }
}


controls! {
    { [T: Clone + PartialEq + 'static] List<T> => value(Option<T>): selected; id: id; label: name }
}
