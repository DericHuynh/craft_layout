use crate::rx::Nested;
use super::{Binding, Bound, Ctx, IntoBinding, IntoView, Ui, View, div, kit};
use crate::a11y::{Role, State};
use crate::looks::ListPart;
use crate::rx::Text;
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::boxed::Box;
use alloc::collections::BTreeSet;
use alloc::vec::Vec;

/// An item in a tree, and the items under it (which make it a folder).
#[derive(Clone, Debug, PartialEq)]
pub struct TreeItem<K> {
    /// The key the tree's selection and open folders name it by.
    pub key: K,
    /// The text shown for it.
    pub label: Text,
    /// The items under it; with any, it is a folder.
    pub children: Vec<TreeItem<K>>,
    /// Open when the tree starts with its own set of open folders.
    pub expanded: bool,
    /// Neither selected nor opened by the pointer or the keyboard.
    pub disabled: bool,
    /// An icon before its label, in a color of its own if given (a test's
    /// outcome, a file's kind).
    pub icon: Option<(crate::components::IconName, Option<crate::style::Color>)>,
    /// A note after its label, muted (a count, a duration).
    pub detail: Option<Text>,
}

impl<K> TreeItem<K> {
    /// An item with no children.
    pub fn new(key: K, label: impl Into<Text>) -> Self {
        TreeItem { key, label: label.into(), children: Vec::new(), expanded: false, disabled: false, icon: None, detail: None }
    }
    /// With `icon` before its label.
    pub fn icon(mut self, icon: crate::components::IconName) -> Self { self.icon = Some((icon, None)); self }
    /// With `icon` before its label, in `color`.
    pub fn icon_colored(mut self, icon: crate::components::IconName, color: impl Into<crate::style::Color>) -> Self { self.icon = Some((icon, Some(color.into()))); self }
    /// With `detail` after its label, muted.
    pub fn detail(mut self, detail: impl Into<Text>) -> Self { self.detail = Some(detail.into()); self }
    /// With `child` under it.
    pub fn child(mut self, child: TreeItem<K>) -> Self { self.children.push(child); self }
    /// With `children` under it.
    pub fn children(mut self, children: impl IntoIterator<Item = TreeItem<K>>) -> Self { self.children.extend(children); self }
    /// Open from the start.
    pub fn expanded(mut self, expanded: bool) -> Self { self.expanded = expanded; self }
    /// Disabled.
    pub fn disabled(mut self, disabled: bool) -> Self { self.disabled = disabled; self }
    /// Whether it has items under it.
    pub fn is_folder(&self) -> bool { !self.children.is_empty() }
}

/// A row of a tree as it shows: an item at its depth.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry<K> {
    pub key: K,
    pub label: Text,
    pub depth: usize,
    pub folder: bool,
    pub expanded: bool,
    pub disabled: bool,
    pub icon: Option<(crate::components::IconName, Option<crate::style::Color>)>,
    pub detail: Option<Text>,
    /// The key of the folder it is in.
    pub parent: Option<K>,
}

/// What a tree shows: each item, depth first, and under an open folder
/// its children.
pub(crate) fn flatten<K: Ord + Clone>(items: &[TreeItem<K>], open: &BTreeSet<K>) -> Vec<Entry<K>> {
    fn go<K: Ord + Clone>(items: &[TreeItem<K>], open: &BTreeSet<K>, depth: usize, parent: Option<&K>, out: &mut Vec<Entry<K>>) {
        for item in items {
            let expanded = item.is_folder() && open.contains(&item.key);
            out.push(Entry { key: item.key.clone(), label: item.label.clone(), depth, folder: item.is_folder(), expanded, disabled: item.disabled, icon: item.icon, detail: item.detail.clone(), parent: parent.cloned() });
            if expanded { go(&item.children, open, depth + 1, Some(&item.key), out); }
        }
    }
    let mut out = Vec::new();
    go(items, open, 0, None, &mut out);
    out
}

/// The keys of the folders `key` is in, outermost first; `None` when no
/// item has that key.
pub(crate) fn ancestors<K: PartialEq + Clone>(items: &[TreeItem<K>], key: &K) -> Option<Vec<K>> {
    for item in items {
        if item.key == *key { return Some(Vec::new()); }
        if let Some(mut path) = ancestors(&item.children, key) {
            path.insert(0, item.key.clone());
            return Some(path);
        }
    }
    None
}

/// The folders open from the start: the items marked `expanded`.
fn initially_open<K: Ord + Clone>(items: &[TreeItem<K>], out: &mut BTreeSet<K>) {
    for item in items {
        if item.expanded && item.is_folder() { out.insert(item.key.clone()); }
        initially_open(&item.children, out);
    }
}

/// A tree to choose from.
///
/// A tree of items to choose from, after the kit's `Tree`: folders open
/// and close, one item is selected. A click selects an item and opens or
/// closes a folder; Up and Down move through what shows (around the
/// ends), Right opens a folder (or goes to its first child), Left closes
/// it (or goes to its parent), Enter opens or closes a folder or confirms
/// an item. Selecting an item inside closed folders opens them.
///
/// Which folders are open is a set of keys, the tree's own or kept where
/// the app says ([`Tree::expanded`]).
pub struct Tree<'b, K: 'static> {
    items: Box<dyn Fn(&Ctx<'b>) -> Vec<TreeItem<K>> + 'b>,
    selected: Binding<'b, Option<K>>,
    expanded: Option<Binding<'b, BTreeSet<K>>>,
    confirm: Option<Box<dyn Fn(&mut Ui<'b>, &K) + 'b>>,
    name: Option<Text>,
    id: Option<crate::name::NameId>,
}

impl<'b, K: Ord + Clone + 'static> Tree<'b, K> {
    /// A tree of `items` (following cells), selecting into `selected`.
    pub fn new(selected: impl IntoBinding<'b, Option<K>>, items: impl Fn(&Ctx<'b>) -> Vec<TreeItem<K>> + 'b) -> Self {
        Tree { items: Box::new(items), selected: selected.into_binding(), expanded: None, confirm: None, name: None, id: None }
    }
    /// The open folders, kept where the app says (otherwise the tree's own,
    /// starting with the items marked `expanded`).
    pub fn expanded(mut self, open: impl IntoBinding<'b, BTreeSet<K>>) -> Self { self.expanded = Some(open.into_binding()); self }
    /// Runs `f` with an item that is not a folder when Enter is pressed on
    /// it.
    pub fn on_confirm(mut self, f: impl Fn(&mut Ui<'b>, &K) + 'b) -> Self { self.confirm = Some(Box::new(f)); self }
}

impl<'b, K: Ord + Clone + 'static> From<Tree<'b, K>> for View<'b> {
    fn from(tree: Tree<'b, K>) -> View<'b> {
        crate::rx::view(move |cx| {
            let Tree { items, selected, expanded, confirm, name, id } = tree;
            let items = cx.derive(items);
            let open: Bound<'b, BTreeSet<K>> = match expanded {
                Some(open) => cx.place(open),
                None => {
                    let mut start = BTreeSet::new();
                    initially_open(&cx[items], &mut start);
                    cx.place(Binding::own(start))
                }
            };
            let selected: Bound<'b, Option<K>> = cx.place(selected);
            let confirm: Option<&'b dyn Fn(&mut Ui<'b>, &K)> = match confirm { Some(f) => Some(&**cx.alloc(f)), None => None };
            let shown = cx.derive(move |cx| flatten(&cx[items], &cx[open]));
            // A selection inside closed folders opens them.
            cx.effect(move |cx| cx[selected].as_ref().and_then(|key| ancestors(&cx[items], key)), move |cx, path| {
                let Some(path) = path else { return };
                if path.iter().any(|k| !cx[open].contains(k)) { cx[open].extend(path); }
            });
            let toggle = crate::rx::callback_with(move |cx, key: K| {
                if !cx[open].remove(&key) { cx[open].insert(key); }
            });
            let look = |part| kit::<crate::looks::List>(&part);
            let option_look: &'b crate::recipe::Look = cx.alloc(look(ListPart::Option));
            let mut root = crate::rx::column().role(Role::Tree).focusable()
                .on(crate::rx::KeyDown, move |cx, event| {
                    use crate::events::Key;
                    let rows = cx[shown].clone();
                    let usable: Vec<usize> = (0..rows.len()).filter(|&i| !rows[i].disabled).collect();
                    let at = cx[selected].as_ref().and_then(|k| rows.iter().position(|e| e.key == *k));
                    let Some(&first) = usable.first() else { return };
                    let pick = |i: usize| rows[i].key.clone();
                    let to = match event.key {
                        Key::Down => Some(match at.and_then(|a| usable.iter().position(|&u| u == a)) { Some(p) => usable[(p + 1) % usable.len()], None => first }),
                        Key::Up => Some(match at.and_then(|a| usable.iter().position(|&u| u == a)) { Some(p) => usable[(p + usable.len() - 1) % usable.len()], None => *usable.last().unwrap() }),
                        Key::Home => Some(first),
                        Key::End => Some(*usable.last().unwrap()),
                        Key::Right => {
                            let Some(a) = at else { return };
                            let row = &rows[a];
                            if row.folder && !row.expanded { toggle(cx.nested(), row.key.clone()); None }
                            else if row.folder { rows.get(a + 1).filter(|e| e.depth > row.depth && !e.disabled).map(|_| a + 1) }
                            else { None }
                        }
                        Key::Left => {
                            let Some(a) = at else { return };
                            let row = &rows[a];
                            if row.folder && row.expanded { toggle(cx.nested(), row.key.clone()); None }
                            else { row.parent.as_ref().and_then(|p| rows.iter().position(|e| e.key == *p)) }
                        }
                        Key::Enter => {
                            let Some(a) = at else { return };
                            let row = &rows[a];
                            if row.folder { toggle(cx.nested(), row.key.clone()); }
                            else if let Some(f) = confirm { f(cx, &row.key); }
                            None
                        }
                        _ => return,
                    };
                    if let Some(i) = to { cx[selected] = Some(pick(i)); }
                    event.stop_propagation();
                });
            if let Some(name) = name { root = root.aria_label(name); }
            let rows = crate::rx::for_each(move |cx| cx[shown].clone()).key(|e: &Entry<K>| e.key.clone()).row(move |row| {
                let entry = row.item;
                let is_selected = row.cx.reader(move |cx| cx[selected].as_ref() == Some(&cx[entry].key));
                let mut item = crate::rx::row().items_center().role(Role::TreeItem)
                    .state(State::Selected, is_selected)
                    // Focus stays on the tree; the highlighted item is announced.
                    .aria_active_descendant(is_selected)
                    .state(State::Expanded, move |cx| cx[entry].expanded)
                    .state(State::Disabled, move |cx| cx[entry].disabled)
                    .look(&option_look.interactions())
                    .style_with(move |cx, mut s| {
                        let e = &cx[entry];
                        // Each level is indented one icon and gap further.
                        s = s.pl(crate::style::px(8.0 + 20.0 * e.depth as f32));
                        if is_selected(cx) { s.refine(&option_look.selected); }
                        if e.disabled { s.refine(&option_look.disabled); }
                        s
                    })
                    .on(crate::rx::Click, move |cx, _| {
                        let e = cx[entry].clone();
                        if e.disabled { return; }
                        cx[selected] = Some(e.key.clone());
                        if e.folder { toggle(cx.nested(), e.key.clone()); }
                    });
                item.style.refine(&option_look.base);
                // A folder's chevron points down while it is open.
                let chevron = div().size_4()
                    .child(crate::rx::show(move |cx| cx[entry].folder && cx[entry].expanded).then(|_| crate::rx::icon(crate::components::IconName::ChevronDown).into()))
                    .child(crate::rx::show(move |cx| cx[entry].folder && !cx[entry].expanded).then(|_| crate::rx::icon(crate::components::IconName::ChevronRight).into()));
                // An icon, in its own color if it has one.
                let icon = crate::rx::show(move |cx| cx[entry].icon.is_some()).then(move |_| div().size_4().mr_1p5().flex_shrink_0()
                    .style_with(move |cx, s| match cx[entry].icon.and_then(|(_, c)| c) { Some(c) => s.text_color(c), None => s })
                    .child(crate::rx::for_each(move |cx| cx[entry].icon.map(|(i, _)| i).into_iter().collect::<Vec<_>>()).key(|i| alloc::format!("{i:?}"))
                        .row(|row| { let i = *row.cx.untracked(row.item); crate::rx::icon(i).into() }))
                    .into());
                let detail = crate::rx::show(move |cx| cx[entry].detail.is_some()).then(move |_| div().pl_2().flex_shrink_0().text_xs()
                    .text_color(crate::theme::colors().muted_foreground)
                    .child(crate::rx::text(move |cx| cx[entry].detail.clone().unwrap_or_default())).into());
                item.child(chevron)
                    .child(icon)
                    .child(div().truncate().min_w_0().child(crate::rx::text(move |cx| cx[entry].label.clone())).flex_1())
                    .child(detail)
                    .into()
            });
            root = root.child(rows);
            root.id = id;
            root
        })
    }
}

impl<'b, K: Ord + Clone + 'static> IntoView<'b> for Tree<'b, K> { fn into_view(self) -> View<'b> { self.into() } }

controls! {
    { ['b, K: Ord + Clone + 'static] Tree<'b, K> => id: id; label: name }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(key: &'static str) -> TreeItem<&'static str> { TreeItem::new(key, Text::untranslated(key)) }

    /// GPUI's `state_flattens_expanded_items_and_resets_selection`.
    #[test]
    fn open_folders_show_their_children_one_level_deeper() {
        let items = [item("src").child(item("src/lib.rs")).child(item("src/main.rs"))];
        let open = BTreeSet::from(["src"]);
        let rows = flatten(&items, &open);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1].depth, 1);
        assert_eq!(rows[1].parent, Some("src"));
        assert_eq!(flatten(&items, &BTreeSet::new()).len(), 1);
    }

    /// GPUI's `selecting_hidden_item_expands_its_ancestors` and
    /// `revealing_item_under_later_root_keeps_other_subtrees`.
    #[test]
    fn an_item_s_ancestors_are_its_folders_outermost_first() {
        let items = [
            item("a").child(item("a/1")),
            item("docs").child(item("docs/guide").child(item("docs/guide/a"))),
        ];
        assert_eq!(ancestors(&items, &"docs/guide/a"), Some(vec!["docs", "docs/guide"]));
        assert_eq!(ancestors(&items, &"a"), Some(vec![]));
        assert_eq!(ancestors(&items, &"missing"), None);
        let mut open = BTreeSet::new();
        open.extend(ancestors(&items, &"docs/guide/a").unwrap());
        let rows = flatten(&items, &open);
        assert_eq!(rows.iter().map(|r| r.key).collect::<Vec<_>>(), ["a", "docs", "docs/guide", "docs/guide/a"]);
    }

    /// GPUI's `toggling_folder_rebuilds_visible_entries`: items marked
    /// open start open.
    #[test]
    fn items_marked_expanded_start_open() {
        let items = [item("src").expanded(true).child(item("src/lib.rs").expanded(true)), item("b").expanded(true)];
        let mut open = BTreeSet::new();
        initially_open(&items, &mut open);
        assert_eq!(open, BTreeSet::from(["src"]), "only folders open");
    }
}
