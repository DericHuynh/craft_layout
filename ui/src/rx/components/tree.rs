//! A tree on the collection core (`docs/design/COLLECTIONS.md` §8 Phase
//! 5): what shows is a [`TreeOutline`] that opening and closing a folder
//! splices; focus moves by React Aria's keys ([`collection::on_key`]
//! over a [`TreeDelegate`]); the selection follows its rules
//! ([`SelectionLogic`]); and each row asks whether it is focused,
//! selected and open through `which` and `members`, so a move, a new
//! selection or a folder opening runs the rules of the rows whose answer
//! changed.

use super::{Binding, Bound, Ctx, IntoBinding, IntoView, Ui, View, div, kit};
use crate::a11y::{Role, State, Structure};
use crate::events::{Key, Modifiers};
use crate::looks::ListPart;
use crate::rx::collection::{self, Behavior, DisabledBehavior, Escape, ItemPress, KeyOptions, KeyState, Keyed as KeyedItems, Mode, Paging, Picked, Pointer, Press, SelectionLogic, TreeDelegate, TreeMove, TreeOutline, Typeahead};
use crate::rx::{Splice, Sub, Text};
use super::SelectionValue;
#[allow(unused_imports)]
use crate::alloc_prelude::*;
#[allow(unused_imports)]
use craft_planes::Order as _;
use alloc::boxed::Box;
use alloc::collections::BTreeSet;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};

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
    /// A folder whose items come when it opens ([`Tree::on_expand`]):
    /// a folder before it has any.
    pub lazy: bool,
}

impl<K> TreeItem<K> {
    /// An item with no children.
    pub fn new(key: K, label: impl Into<Text>) -> Self {
        TreeItem { key, label: label.into(), children: Vec::new(), expanded: false, disabled: false, icon: None, detail: None, lazy: false }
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
    /// A folder whose items load when it opens ([`Tree::on_expand`]).
    pub fn lazy(mut self) -> Self { self.lazy = true; self }
    /// Whether it has items under it, or will have once they load.
    pub fn is_folder(&self) -> bool { !self.children.is_empty() || self.lazy }
}

/// What a row shows of its item.
#[derive(Clone, Debug, PartialEq)]
struct Info {
    label: Text,
    folder: bool,
    disabled: bool,
    icon: Option<(crate::components::IconName, Option<crate::style::Color>)>,
    detail: Option<Text>,
}

/// Every item, depth first, with the key of its folder and what its row
/// shows.
fn flat<K: Clone>(items: &[TreeItem<K>]) -> Vec<(K, Option<K>, Info)> {
    fn go<K: Clone>(items: &[TreeItem<K>], parent: Option<&K>, out: &mut Vec<(K, Option<K>, Info)>) {
        for item in items {
            out.push((item.key.clone(), parent.cloned(), Info { label: item.label.clone(), folder: item.is_folder(), disabled: item.disabled, icon: item.icon, detail: item.detail.clone() }));
            go(&item.children, Some(&item.key), out);
        }
    }
    let mut out = Vec::new();
    go(items, None, &mut out);
    out
}

/// The folders open from the start: the items marked `expanded`.
fn initially_open<K: Ord + Clone>(items: &[TreeItem<K>], out: &mut BTreeSet<K>) {
    for item in items {
        if item.expanded && item.is_folder() { out.insert(item.key.clone()); }
        initially_open(&item.children, out);
    }
}

type Reads<'b, K> = &'b dyn Fn(&Ctx<'b>) -> Picked<K>;
type Writes<'b, K> = &'b dyn Fn(&mut Ui<'b>, &Picked<K>);
type Placing<'b, K> = Box<dyn FnOnce(&mut Ui<'b>, &'b dyn Fn(&Ctx<'b>) -> Vec<K>) -> (Reads<'b, K>, Writes<'b, K>) + 'b>;

/// A tree to choose from.
///
/// A tree of items to choose from, after the kit's `Tree` and React
/// Aria's `Tree`: folders open and close, items are selected. A click
/// selects an item and opens or closes a folder; Up and Down move through
/// what shows, Home and End to the ends, Page Up and Down a page, and
/// typing finds an item by its text; Right opens a folder (or goes into
/// it), Left closes it (or goes to its parent), the other way round right
/// to left ([`rtl`](Self::rtl)); `*` opens every folder beside the one
/// focused; Enter opens or closes a folder or confirms an item. Selecting
/// an item inside closed folders opens them. Disabled items are passed
/// over.
///
/// By default one item is selected, and it is the one focused
/// ([`Tree::new`]'s binding). With [`selection`](Self::selection) any
/// number are, by React Aria's rules: a click or Space toggles (or, with
/// [`Behavior::Replace`], replaces and Ctrl adds), Shift extends over
/// what shows, Ctrl or Cmd+A selects all, Escape clears; the binding
/// given to `new` is then the focused item. Which folders are open is a
/// set of keys, the tree's own or kept where the app says
/// ([`Tree::expanded`]). A long tree mounts only the rows in view
/// ([`virtualized`](Self::virtualized)).
///
/// Each row says its level and its place among its siblings to
/// assistive technology (`aria-level`, `aria-posinset`, `aria-setsize`),
/// and a folder whether it is open.
pub struct Tree<'b, K: 'static> {
    items: Box<dyn Fn(&Ctx<'b>) -> Vec<TreeItem<K>> + 'b>,
    selected: Binding<'b, Option<K>>,
    expanded: Option<Binding<'b, BTreeSet<K>>>,
    confirm: Option<Box<dyn Fn(&mut Ui<'b>, &K) + 'b>>,
    selection: Option<Placing<'b, K>>,
    logic: SelectionLogic<K>,
    select_on_focus: Option<bool>,
    escape: Option<Escape>,
    rtl: bool,
    wrap: bool,
    typeahead: bool,
    estimate: Option<f32>,
    page: Option<usize>,
    mac: Option<bool>,
    name: Option<Text>,
    id: Option<crate::name::NameId>,
    dnd: Option<crate::rx::drag::DragAndDrop<'b, K>>,
    on_expand: Option<Box<dyn Fn(&mut Ui<'b>, &K) + 'b>>,
    loading: Option<Box<dyn Fn(&Ctx<'b>, &K) -> bool + 'b>>,
}

impl<'b, K: Ord + Clone + 'static> Tree<'b, K> {
    /// A tree of `items` (following cells), selecting into `selected`.
    pub fn new(selected: impl IntoBinding<'b, Option<K>>, items: impl Fn(&Ctx<'b>) -> Vec<TreeItem<K>> + 'b) -> Self {
        Tree {
            items: Box::new(items), selected: selected.into_binding(), expanded: None, confirm: None,
            selection: None, logic: SelectionLogic::new(Mode::Single), select_on_focus: None, escape: None,
            rtl: false, wrap: false, typeahead: true, estimate: None, page: None, mac: None, name: None, id: None,
            dnd: None, on_expand: None, loading: None,
        }
    }
    crate::rx::drag::dnd_builders!(dnd);
    /// Runs `f` with a folder as it opens: the place to load the items of
    /// a [`lazy`](TreeItem::lazy) one.
    pub fn on_expand(mut self, f: impl Fn(&mut Ui<'b>, &K) + 'b) -> Self { self.on_expand = Some(Box::new(f)); self }
    /// The folders whose items are loading, while `f` holds for them: each
    /// is busy (`aria-busy`) and shows a spinner.
    pub fn loading(mut self, f: impl Fn(&Ctx<'b>, &K) -> bool + 'b) -> Self { self.loading = Some(Box::new(f)); self }
    /// The open folders, kept where the app says (otherwise the tree's own,
    /// starting with the items marked `expanded`).
    pub fn expanded(mut self, open: impl IntoBinding<'b, BTreeSet<K>>) -> Self { self.expanded = Some(open.into_binding()); self }
    /// Runs `f` with an item that is not a folder when Enter is pressed on
    /// it (React Aria's `onAction`).
    pub fn on_confirm(mut self, f: impl Fn(&mut Ui<'b>, &K) + 'b) -> Self { self.confirm = Some(Box::new(f)); self }
    /// Any number of items selected, kept where the app says (a `Vec<K>`,
    /// `BTreeSet<K>` or [`Picked<K>`]); `new`'s binding is then the
    /// focused item. Presses toggle by default ([`behavior`](Self::behavior)).
    pub fn selection<S: SelectionValue<K>>(mut self, value: impl IntoBinding<'b, S>) -> Self {
        let value = value.into_binding();
        self.logic.mode = S::MODE;
        self.selection = Some(Box::new(move |cx: &mut Ui<'b>, all: &'b dyn Fn(&Ctx<'b>) -> Vec<K>| {
            let place: Bound<'b, S> = cx.place(value);
            let read: Reads<'b, K> = cx.alloc(move |cx: &Ctx<'b>| cx[place].picked());
            let write: Writes<'b, K> = cx.alloc(move |cx: &mut Ui<'b>, picked: &Picked<K>| {
                let value = { let c: &Ctx<'b> = cx; S::from_picked(picked, &|| all(c)) };
                if cx[place] != value { cx[place] = value; }
            });
            (read, write)
        }));
        self
    }
    /// What a press does with [`selection`](Self::selection): toggle (the
    /// default) or replace.
    pub fn behavior(mut self, behavior: Behavior) -> Self { self.logic.behavior = behavior; self }
    /// What a disabled item may still do: by default nothing (passed
    /// over); [`DisabledBehavior::Selection`] focuses it, never selects it.
    pub fn disabled_behavior(mut self, behavior: DisabledBehavior) -> Self { self.logic.disabled_behavior = behavior; self }
    /// With [`selection`](Self::selection), the last item can not be
    /// taken out of it.
    pub fn disallow_empty(mut self) -> Self { self.logic.disallow_empty = true; self }
    /// Whether focus moving selects (by default with one selected, or
    /// when presses replace).
    pub fn select_on_focus(mut self, on: bool) -> Self { self.select_on_focus = Some(on); self }
    /// What Escape does: by default it clears a [`selection`](Self::selection),
    /// and keeps the one selected item.
    pub fn escape(mut self, escape: Escape) -> Self { self.escape = Some(escape); self }
    /// Laid out right to left: Left opens and Right closes.
    pub fn rtl(mut self, rtl: bool) -> Self { self.rtl = rtl; self }
    /// Up and Down go round past either end.
    pub fn wrap(mut self) -> Self { self.wrap = true; self }
    /// Typing letters does not search.
    pub fn no_typeahead(mut self) -> Self { self.typeahead = false; self }
    /// Only the rows in view mount, each `estimate` tall until measured.
    /// Give the tree a height.
    pub fn virtualized(mut self, estimate: f32) -> Self { self.estimate = Some(estimate); self }
    /// Page Up and Down move `rows` items; by default a windowed tree
    /// pages by its viewport and any other goes to the ends.
    pub fn page_size(mut self, rows: usize) -> Self { self.page = Some(rows); self }
    /// Takes modifiers as a Mac does (`true`) or as Windows and Linux do,
    /// whatever the platform says.
    pub fn mac_keys(mut self, on: bool) -> Self { self.mac = Some(on); self }
}

impl<'b, K: Ord + Clone + 'static> From<Tree<'b, K>> for View<'b> {
    fn from(tree: Tree<'b, K>) -> View<'b> { crate::rx::view(move |cx| build(cx, tree)) }
}

impl<'b, K: Ord + Clone + 'static> IntoView<'b> for Tree<'b, K> { fn into_view(self) -> View<'b> { self.into() } }

controls! {
    { ['b, K: Ord + Clone + 'static] Tree<'b, K> => id: id; label: name }
}

/// What every row reads: the tree's cells and closures.
struct Rows<'b, K: 'static> {
    tree: &'b RefCell<TreeOutline<K>>,
    built: crate::rx::Derived<'b, u64>,
    infos: crate::rx::Keyed<'b, K, Info>,
    which: crate::rx::Which<'b, Option<K>>,
    members: craft_planes::Members<K, Picked<K>, crate::rx::Brand<'b>>,
    open: craft_planes::Members<K, BTreeSet<K>, crate::rx::Brand<'b>>,
    press: &'b dyn Fn(&mut Ui<'b>, K, Modifiers),
    toggle: &'b dyn Fn(&mut Ui<'b>, K),
    this: Option<crate::rx::Scope<'b>>,
    look: &'b crate::recipe::Look,
    zone: Option<&'b crate::rx::drag::Zone<'b, K>>,
    loading: Option<&'b dyn Fn(&Ctx<'b>, &K) -> bool>,
}

/// The tree, in its scope.
fn build<'b, K: Ord + Clone + 'static>(cx: &mut Ui<'b>, tree: Tree<'b, K>) -> crate::rx::Element<'b> {
    let Tree { items, selected, expanded, confirm, selection, mut logic, select_on_focus, escape, rtl, wrap, typeahead, estimate, page, mac, name, id, dnd, on_expand, loading } = tree;
    let loading: Option<&'b dyn Fn(&Ctx<'b>, &K) -> bool> = match loading { Some(f) => Some(&**cx.alloc(f)), None => None };
    let items = cx.derive(items);
    let open: Bound<'b, BTreeSet<K>> = match expanded {
        Some(open) => cx.place(open),
        None => {
            let mut start = BTreeSet::new();
            initially_open(&cx[items], &mut start);
            cx.place(Binding::own(start))
        }
    };
    let focused: Bound<'b, Option<K>> = cx.place(selected);
    let confirm: Option<&'b dyn Fn(&mut Ui<'b>, &K)> = match confirm { Some(f) => Some(&**cx.alloc(f)), None => None };
    let mac = mac.unwrap_or_else(crate::platform::primary_is_command);
    // One selected item is the one focused: focus moving selects it, a
    // press replaces it, and it is never emptied by a press or Escape.
    let coupled = selection.is_none();
    if coupled { logic.behavior = Behavior::Replace; logic.disallow_empty = true; }
    let select_on_focus = select_on_focus.unwrap_or(logic.behavior == Behavior::Replace);
    let escape = escape.unwrap_or(if coupled { Escape::Keep } else { Escape::Clear });
    let mode = logic.mode;
    let disabled_behavior = logic.disabled_behavior;
    let logic: &'b RefCell<SelectionLogic<K>> = cx.alloc(RefCell::new(logic));
    let search: &'b RefCell<Typeahead<K>> = cx.alloc(RefCell::new(Typeahead::new()));

    // Every item, and what shows: built whole when the items change,
    // spliced when a folder opens or closes.
    let all_items = cx.derive(move |cx| flat(&cx[items]));
    let outline: &'b RefCell<TreeOutline<K>> = cx.alloc(RefCell::new(TreeOutline::new()));
    let built = cx.derive(move |cx| {
        let mut t = outline.borrow_mut();
        t.rebuild(cx[all_items].iter().map(|(k, p, _)| (k.clone(), p.clone())));
        t.stamp()
    });
    let shown = cx.derive(move |cx| {
        let _ = cx[built];
        let mut t = outline.borrow_mut();
        t.set_expanded(&cx[open]);
        t.stamp()
    });
    // What each row shows, per key: an item's change reruns its row alone.
    let infos = cx.keyed::<K, Info>();
    cx.effect(move |cx| cx[all_items].iter().map(|(k, _, i)| (k.clone(), i.clone())).collect::<Vec<_>>(), move |cx, now| {
        let keep: BTreeSet<&K> = now.iter().map(|(k, _)| k).collect();
        let gone: Vec<K> = cx.keys(infos).filter(|k| !keep.contains(k)).cloned().collect();
        for k in gone { cx.remove(infos, &k); }
        for (k, info) in now {
            if cx.get(infos, &k) != Some(&info) { cx.insert(infos, k, info); }
        }
    });
    let off: &'b dyn Fn(&Ctx<'b>, &K) -> bool = cx.alloc(move |cx: &Ctx<'b>, k: &K| cx.get(infos, k).is_some_and(|i| i.disabled));
    let folder = move |cx: &Ctx<'b>, k: &K| cx.get(infos, k).is_some_and(|i| i.folder);
    let selectable = move |cx: &Ctx<'b>, k: &K| outline.borrow().contains(k) && !off(cx, k);
    let all: &'b dyn Fn(&Ctx<'b>) -> Vec<K> = cx.alloc(move |cx: &Ctx<'b>| {
        let _ = cx[shown];
        outline.borrow().keys().into_iter().filter(|k| !off(cx, k)).collect()
    });
    let (read, write): (Reads<'b, K>, Writes<'b, K>) = match selection {
        Some(place) => place(cx, all),
        None => (
            cx.alloc(move |cx: &Ctx<'b>| cx[focused].iter().cloned().collect::<Picked<K>>()),
            cx.alloc(move |cx: &mut Ui<'b>, p: &Picked<K>| {
                let k = match p { Picked::Keys(keys) => keys.iter().next().cloned(), Picked::All => None };
                if cx[focused] != k { cx[focused] = k; }
            }),
        ),
    };
    // Each row asks of these alone.
    let which = cx.which(move |cx| cx[focused].clone());
    let members = cx.members(move |cx| read(cx));
    let open_rows = cx.members(move |cx| cx[open].clone());

    // A focus inside closed folders opens them.
    cx.effect(move |cx| cx[focused].clone().map(|k| { let _ = cx[built]; outline.borrow().ancestors(&k) }), move |cx, path| {
        let Some(path) = path else { return };
        if path.iter().any(|k| !cx[open].contains(k)) { cx[open].extend(path); }
    });
    let toggle = move |cx: &mut Ui<'b>, key: K| {
        if !cx[open].remove(&key) { cx[open].insert(key); }
    };
    let toggle: &'b dyn Fn(&mut Ui<'b>, K) = cx.alloc(toggle);
    // An item's action: a folder opens or closes, an item is confirmed.
    let act = move |cx: &mut Ui<'b>, k: &K| {
        if folder(cx, k) { toggle(cx, k.clone()); } else if let Some(f) = confirm { f(cx, k); }
    };
    let this = cx.this();
    let handle: &'b Cell<Option<crate::rx::ListHandle<'b, K>>> = cx.alloc(Cell::new(None));

    // A row pressed with the pointer: focus to it; then the selection's
    // press, or the item's action when that is what a press does. With
    // one selected item, a folder opens or closes too.
    let last_press: &'b RefCell<Option<(K, f64)>> = cx.alloc(RefCell::new(None));
    let press = move |cx: &mut Ui<'b>, k: K, modifiers: Modifiers| {
        if logic.borrow().is_disabled(off(cx, &k)) { return; }
        if off(cx, &k) && coupled { return; }
        if cx[focused].as_ref() != Some(&k) && !coupled { cx[focused] = Some(k.clone()); }
        let now = crate::tasks::now();
        let again = last_press.replace(Some((k.clone(), now))).is_some_and(|(was, at)| was == k && now - at < 500.0);
        let mut picked = read(cx);
        // A selectable folder is selected by a press, not opened (React
        // Aria's tree); one that cannot be opens or closes.
        let acts = |k: &K| if folder(cx, k) { mode == Mode::None } else { confirm.is_some() };
        let p = { let l = logic.borrow(); ItemPress::of(&k, &l, &picked, &|k| selectable(cx, k), &acts) };
        if p.selects && !(p.primary && !coupled) {
            let toggle = if mac { modifiers.platform } else { modifiers.control };
            let press = Press { by: Pointer::Mouse, shift: modifiers.shift, toggle };
            { let o = outline.borrow(); logic.borrow_mut().press(&mut picked, &k, press, &*o, |k| selectable(cx, k)); }
            write(cx, &picked);
        }
        if coupled {
            if folder(cx, &k) { toggle(cx, k.clone()); }
        } else if p.primary || (p.secondary && again) {
            act(cx, &k);
        }
    };
    let press: &'b dyn Fn(&mut Ui<'b>, K, Modifiers) = cx.alloc(press);

    let look = |part| kit::<crate::looks::List>(&part);
    let option_look: &'b crate::recipe::Look = cx.alloc(look(ListPart::Option));
    // A folder opening: the app's to load its items.
    if let Some(f) = on_expand {
        let f: &'b dyn Fn(&mut Ui<'b>, &K) = &**cx.alloc(f);
        let was: &'b RefCell<BTreeSet<K>> = cx.alloc(RefCell::new(BTreeSet::new()));
        cx.effect(move |cx| cx[open].clone(), move |cx, now| {
            let opened: Vec<K> = now.difference(&was.borrow()).cloned().collect();
            *was.borrow_mut() = now;
            for k in opened { f(cx, &k); }
        });
    }
    // Drag and drop: the tree is a zone, its rows its items; a drag
    // resting on a closed folder opens it.
    let zone: Option<&'b crate::rx::drag::Zone<'b, K>> = dnd.map(|cfg| {
        let w = crate::rx::drag::Wiring {
            flow: cx.alloc(move |cx: &Ctx<'b>, f: &mut dyn FnMut(&dyn collection::Flow<K>)| { let _ = cx[shown]; f(&*outline.borrow()) }),
            text: cx.alloc(move |cx: &Ctx<'b>, k: &K| cx.get(infos, k).map(|i| i.label.words()).unwrap_or_default()),
            focused: cx.alloc(move |cx: &Ctx<'b>| cx[focused].clone()),
            selected: cx.alloc(move |cx: &Ctx<'b>| {
                let _ = cx[shown];
                let picked = read(cx);
                outline.borrow().keys().into_iter().filter(|k| picked.has(k, |_| true)).collect()
            }),
            focus: cx.alloc(move |cx: &mut Ui<'b>, k: &K, _: Option<crate::view::ElementRef>| {
                if cx[focused].as_ref() != Some(k) { cx[focused] = Some(k.clone()); }
                if let Some(h) = handle.get() { h.scroll_to(cx, k, crate::rx::Align::Nearest); }
            }),
            select: cx.alloc(move |cx: &mut Ui<'b>, keys: &[K]| if !coupled && mode != Mode::None {
                write(cx, &Picked::Keys(keys.iter().take(if mode == Mode::Single { 1 } else { keys.len() }).cloned().collect()));
            }),
            reveal: cx.alloc(move |cx: &mut Ui<'b>, k: &K| if let Some(h) = handle.get() { h.scroll_to(cx, k, crate::rx::Align::Nearest); }),
            acts: cx.alloc(move |cx: &Ctx<'b>, k: &K| folder(cx, k) || confirm.is_some()),
            folder: Some(cx.alloc(move |cx: &Ctx<'b>, k: &K| folder(cx, k).then(|| cx[open].contains(k)))),
            expand: Some(cx.alloc(move |cx: &mut Ui<'b>, k: &K| if !cx[open].contains(k) { cx[open].insert(k.clone()); })),
            scroll_by: Some(cx.alloc(move |cx: &mut Ui<'b>, dy: f32| handle.get().is_some_and(|h| h.scroll_by(cx, dy)))),
            orientation: crate::a11y::Orientation::Vertical,
            rtl,
            mac,
            focus_root: true,
            role: Role::TreeItem,
        };
        crate::rx::drag::zone(cx, cfg, w)
    });
    let rows: &'b Rows<'b, K> = cx.alloc(Rows { tree: outline, built, infos, which, members, open: open_rows, press, toggle, this, look: option_look, zone, loading });

    let mut root = crate::rx::column().role(Role::Tree).focusable()
        .on(crate::rx::KeyDown, move |cx, event| {
            // A drag's keys first, and Enter (Alt+Enter) starting one.
            if let Some(z) = zone && z.keys(cx, event) { event.stop_propagation(); return; }
            let now = crate::tasks::now();
            let bare = !event.modifiers.shift && !event.modifiers.control && !event.modifiers.alt && !event.modifiers.platform;
            let at = cx[focused].clone().filter(|k| { let _ = cx[shown]; outline.borrow().is_shown(k) });
            let move_to = |cx: &mut Ui<'b>, k: K| {
                if cx[focused].as_ref() != Some(&k) { cx[focused] = Some(k.clone()); }
                if select_on_focus && mode != Mode::None {
                    let mut picked = read(cx);
                    logic.borrow_mut().replace(&mut picked, &k, |k| selectable(cx, k));
                    write(cx, &picked);
                }
                if let Some(h) = handle.get() { h.scroll_to(cx, &k, crate::rx::Align::Nearest); }
            };
            // A folder whose items come when it opens has none yet: the
            // arrow toward it opens it, the other way closes it.
            if let Some(k) = at.clone() && bare && matches!(event.key, Key::Left | Key::Right) && folder(cx, &k) && !outline.borrow().is_folder(&k) {
                let opens = (event.key == Key::Right) != rtl;
                if opens != cx[open].contains(&k) { if opens { cx[open].insert(k); } else { cx[open].remove(&k); } event.stop_propagation(); return; }
            }
            // Left and Right open, close and go in or out; `*` opens the
            // folders beside the one focused.
            if let Some(k) = at.clone() {
                let off_now = |key: &K| off(cx, key);
                let step = {
                    let o = outline.borrow();
                    let d = TreeDelegate::new(&o).disabled(&off_now, disabled_behavior);
                    match event.key {
                        Key::Left | Key::Right if bare => Some(d.arrow(&k, event.key == Key::Right, rtl).map(|m| alloc::vec![m])),
                        Key::Char('*') if !event.modifiers.control && !event.modifiers.alt && !event.modifiers.platform => Some(Some(d.expand_all(&k).into_iter().map(TreeMove::Expand).collect())),
                        _ => None,
                    }
                };
                if let Some(moves) = step {
                    for m in moves.unwrap_or_default() {
                        match m {
                            TreeMove::Expand(f) => { cx[open].insert(f); }
                            TreeMove::Collapse(f) => { cx[open].remove(&f); }
                            TreeMove::Focus(f) => move_to(cx, f),
                        }
                    }
                    event.stop_propagation();
                    return;
                }
            }
            let options = KeyOptions { wrap, escape, select_on_focus, no_select_all: false, typeahead, from_field: false, rtl, mac };
            let mut picked = read(cx);
            let before = picked.clone();
            let outcome = {
                let c: &Ctx<'b> = cx;
                let _ = c[shown];
                let o = outline.borrow();
                let off_now = |k: &K| off(c, k);
                let words = |k: &K| c.get(infos, k).map(|i| i.label.words()).unwrap_or_default();
                let extents;
                let paging = match (handle.get(), page) {
                    (_, Some(n)) => Paging::Rows(n),
                    (Some(h), None) => { extents = Extents { handle: h, cx: c }; Paging::Extents(&extents) }
                    (None, None) => Paging::Ends,
                };
                let delegate = TreeDelegate::new(&o).disabled(&off_now, disabled_behavior).text(&words).paging(paging);
                let select = |k: &K| o.contains(k) && !off(c, k);
                // A folder's Enter opens or closes it only when it cannot be
                // selected (React Aria's tree: a selectable row selects).
                let acts = |k: &K| !(disabled_behavior == DisabledBehavior::All && off(c, k)) && if folder(c, k) { coupled || mode == Mode::None } else { confirm.is_some() };
                let keyed = KeyedItems { delegate: &delegate, order: &*o, selectable: &select, actionable: &acts };
                let mut l = logic.borrow_mut();
                let mut t = search.borrow_mut();
                let mut state = KeyState { focused: at.clone(), logic: &mut l, selected: &mut picked, typeahead: &mut t, now };
                collection::on_key(event.key, event.modifiers, &keyed, &mut state, &options)
            };
            if picked != before { write(cx, &picked); }
            if let Some(k) = outcome.focus {
                if cx[focused].as_ref() != Some(&k) { cx[focused] = Some(k.clone()); }
                if let Some(h) = handle.get() { h.scroll_to(cx, &k, crate::rx::Align::Nearest); }
            }
            if let Some(k) = outcome.action { act(cx, &k); }
            if outcome.handled { event.stop_propagation(); }
        });
    if let Some(name) = name { root = root.aria_label(name); }
    if let Some(z) = zone { root = z.wrap(root); }
    match estimate {
        Some(estimate) => {
            let source = crate::rx::virtual_list::Source::Order(Box::new(Shown { tree: outline, shown }));
            let row: crate::rx::RowFn<'b, K> = Box::new(move |row| { let k = row.cx.untracked(row.item).clone(); tree_row(row.cx, k, rows) });
            let window = crate::rx::virtual_list::windowed(cx, source, estimate, row);
            handle.set(Some(window.handle()));
            root = root.size_full().child(window.size_full());
        }
        None => {
            let list = crate::rx::for_each(move |cx| { let _ = cx[shown]; outline.borrow().keys() }).key(|k: &K| k.clone()).row(move |row| {
                let k = row.cx.untracked(row.item).clone();
                tree_row(row.cx, k, rows)
            });
            root = root.child(list);
        }
    }
    root.id = id;
    root
}

/// A row of the tree, for its key.
fn tree_row<'c, 'b: 'c, K: Ord + Clone + 'static>(cx: &mut Sub<'c, 'b>, key: K, r: &'b Rows<'b, K>) -> View<'c> {
    let Rows { tree, built, infos, which, members, open, press, toggle, this, look, zone, loading } = *r;
    let info = move |cx: &Ctx<'b>, k: &K| cx.get(infos, k).cloned();
    let k = key.clone();
    let is_focused = move |cx: &Ctx<'c>| which.is(cx, &Some(k.clone()));
    let k = key.clone();
    let is_off = move |cx: &Ctx<'c>| info(crate::rx::outer(cx), &k).is_some_and(|i| i.disabled);
    let k = key.clone();
    let o = is_off.clone();
    let is_selected = move |cx: &Ctx<'c>| members.is(cx, &k) && !o(cx);
    let k = key.clone();
    let is_folder = move |cx: &Ctx<'c>| info(crate::rx::outer(cx), &k).is_some_and(|i| i.folder);
    let k = key.clone();
    let f = is_folder.clone();
    let is_open = move |cx: &Ctx<'c>| f(cx) && open.is(cx, &k);
    // Its level and place among its siblings change only as the items do.
    let k = key.clone();
    let level = move |cx: &Ctx<'c>| { let _ = crate::rx::outer(cx)[built]; tree.borrow().level(&k).unwrap_or(1) };
    let mut item = crate::rx::row().items_center().role(Role::TreeItem)
        .state(State::Selected, is_selected.clone())
        // Focus stays on the tree; the focused item is announced.
        .aria_active_descendant(is_focused.clone())
        .state(State::Disabled, is_off.clone())
        .look(&look.interactions());
    let l = level.clone();
    item = item.aria_structure_with(move |cx| Structure { level: Some(l(cx)), ..Structure::default() });
    let k = key.clone();
    item = item.aria_set_position_with(move |cx| { let _ = crate::rx::outer(cx)[built]; tree.borrow().position(&k) });
    // Only a folder says whether it is open.
    if info(crate::rx::outer(cx), &key).is_some_and(|i| i.folder) { item = item.state(State::Expanded, is_open.clone()); }
    // A folder whose items are loading is busy.
    if let Some(f) = loading { let k = key.clone(); item = item.aria_busy(move |cx| f(crate::rx::outer(cx), &k)); }
    let me = cx.node_ref();
    item = item.node_ref(me);
    if let Some(z) = zone {
        item = z.row(cx, item, key.clone(), me);
        if let Some(hint) = z.hint(crate::rx::outer(cx), &key) { item = item.aria_description(hint); }
    }
    let (s, o, l, f) = (is_selected.clone(), is_off.clone(), level.clone(), is_focused.clone());
    item = item.style_with(move |cx, mut s2| {
        // Each level is indented one icon and gap further.
        s2 = s2.pl(crate::style::px(8.0 + 20.0 * (l(cx) - 1) as f32));
        if s(cx) || f(cx) { s2.refine(&look.selected); }
        if o(cx) { s2.refine(&look.disabled); }
        s2
    });
    let k = key.clone();
    item = item.on(crate::rx::Click, move |cx, event| { let (k, m) = (k.clone(), event.modifiers); crate::rx::enter(cx, this, move |cx| press(cx, k, m)); });
    item.style.refine(&look.base);
    // A folder's chevron points down while it is open; a press on it
    // opens or closes the folder alone.
    let (o1, o2, f1, f2) = (is_open.clone(), is_open.clone(), is_folder.clone(), is_folder.clone());
    let k = key.clone();
    let mut chevron = div().size_4();
    if info(crate::rx::outer(cx), &key).is_some_and(|i| i.folder) {
        // A folder's chevron is a button named for what it does and whose
        // row it is ("Expand src"); the tree holds focus, and its keys open
        // and close the folder.
        let (k, open) = (key.clone(), is_open.clone());
        chevron = chevron.role(Role::Button).not_focusable("the tree holds focus; Right and Left open and close the folder")
            .aria_label_with(move |cx| {
                let name = info(crate::rx::outer(cx), &k).map(|i| i.label.words()).unwrap_or_default();
                crate::rx::Text::from(if open(cx) { crate::strings::KitMessage::CollapseRow(name) } else { crate::strings::KitMessage::ExpandRow(name) })
            });
    }
    let chevron = chevron
        .on(crate::rx::Click, move |cx, event| {
            if !f1(cx) { return; }
            event.stop_propagation();
            let k = k.clone();
            crate::rx::enter(cx, this, move |cx| toggle(cx, k));
        })
        .child(crate::rx::show(move |cx| o1(cx)).then(|_| crate::rx::icon(crate::components::IconName::ChevronDown).into()))
        .child(crate::rx::show(move |cx| f2(cx) && !o2(cx)).then(|_| crate::rx::icon(crate::components::IconName::ChevronRight).into()));
    // An icon, in its own color if it has one.
    let (k1, k2, k3) = (key.clone(), key.clone(), key.clone());
    let icon = crate::rx::show(move |cx| info(crate::rx::outer(cx), &k1).is_some_and(|i| i.icon.is_some())).then(move |_| div().size_4().mr_1p5().flex_shrink_0()
        .style_with({ let k = k2.clone(); move |cx, s| match info(crate::rx::outer(cx), &k).and_then(|i| i.icon).and_then(|(_, c)| c) { Some(c) => s.text_color(c), None => s } })
        .child(crate::rx::for_each({ let k3 = k3.clone(); move |cx| info(crate::rx::outer(cx), &k3).and_then(|i| i.icon).map(|(i, _)| i).into_iter().collect::<Vec<_>>() }).key(|i| alloc::format!("{i:?}"))
            .row(|row| { let i = *row.cx.untracked(row.item); crate::rx::icon(i).into() }))
        .into());
    let (k1, k2) = (key.clone(), key.clone());
    let detail = crate::rx::show(move |cx| info(crate::rx::outer(cx), &k1).is_some_and(|i| i.detail.is_some())).then(move |_| div().pl_2().flex_shrink_0().text_xs()
        .text_color(crate::theme::colors().muted_foreground)
        .child(crate::rx::text({ let k2 = k2.clone(); move |cx| info(crate::rx::outer(cx), &k2).and_then(|i| i.detail).unwrap_or_default() })).into());
    let k = key.clone();
    item.child(chevron)
        .child(icon)
        .child(div().truncate().min_w_0().child(crate::rx::text(move |cx| info(crate::rx::outer(cx), &k).map(|i| i.label).unwrap_or_default())).flex_1())
        .child(detail)
        .child(crate::rx::show(move |cx| { let k = key.clone(); loading.is_some_and(|f| f(crate::rx::outer(cx), &k)) }).then(|_| div().pl_2().flex_shrink_0().child(super::spinner()).into()))
        .into()
}

/// What a windowed tree shows, as its window reads it: the outline's
/// rows, and their splices as folders open and close.
struct Shown<'b, K: 'static> {
    tree: &'b RefCell<TreeOutline<K>>,
    shown: crate::rx::Derived<'b, u64>,
}

impl<'b, K: Ord + Clone + 'static> craft_planes::Order<K, crate::rx::Brand<'b>> for Shown<'b, K> {
    fn stamp(&self, cx: &Ctx<'b>) -> u64 { cx[self.shown] }
    fn changed(&self, cx: &Ctx<'b>, _: u64) -> (Option<Vec<K>>, u64) { (None, cx[self.shown]) }
    fn next(&self, cx: &Ctx<'b>, key: &K) -> Option<Option<K>> {
        let _ = cx[self.shown];
        let t = self.tree.borrow();
        let i = t.place(key)?;
        Some(t.key_at(i + 1).cloned())
    }
    fn keys(&self, cx: &Ctx<'b>) -> Vec<K> { let _ = cx[self.shown]; self.tree.borrow().keys() }
    fn is_empty(&self, cx: &Ctx<'b>) -> bool { let _ = cx[self.shown]; self.tree.borrow().is_empty() }
    fn sort(&self, cx: &Ctx<'b>, keys: &mut Vec<K>) {
        let _ = cx[self.shown];
        let t = self.tree.borrow();
        keys.sort_by_cached_key(|k| t.place(k));
    }
    fn source_stamp(&self, cx: &Ctx<'b>) -> u64 { cx[self.shown] }
    fn source_changed(&self, cx: &Ctx<'b>, _: u64) -> (Option<Vec<K>>, u64) { (Some(Vec::new()), cx[self.shown]) }
    fn in_source(&self, _: &Ctx<'b>, key: &K) -> bool { self.tree.borrow().contains(key) }
    fn len(&self, cx: &Ctx<'b>) -> usize { let _ = cx[self.shown]; self.tree.borrow().len() }
    fn keys_at(&self, _: &Ctx<'b>, a: usize, b: usize) -> Vec<K> { self.tree.borrow().keys_at(a, b) }
    fn place(&self, _: &Ctx<'b>, key: &K) -> Option<usize> { self.tree.borrow().place(key) }
    fn splices(&self, cx: &Ctx<'b>, since: u64) -> (Option<Vec<Splice<K>>>, u64) {
        let now = cx[self.shown];
        (self.tree.borrow().splices(since), now)
    }
}

/// A windowed tree's rows' extents, as paging reads them.
struct Extents<'x, 'b, K: 'static> {
    handle: crate::rx::ListHandle<'b, K>,
    cx: &'x Ctx<'b>,
}

impl<K: Ord + Clone + 'static> collection::Extents<K> for Extents<'_, '_, K> {
    fn extent(&self, key: &K) -> Option<(f32, f32)> { self.handle.extent(self.cx, key) }
    fn viewport(&self) -> f32 { self.handle.viewport_height(self.cx) }
    fn content(&self) -> f32 { self.handle.content_height(self.cx) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(key: &'static str) -> TreeItem<&'static str> { TreeItem::new(key, Text::untranslated(key)) }

    /// GPUI's `toggling_folder_rebuilds_visible_entries`: items marked
    /// open start open.
    #[test]
    fn items_marked_expanded_start_open() {
        let items = [item("src").expanded(true).child(item("src/lib.rs").expanded(true)), item("b").expanded(true)];
        let mut open = BTreeSet::new();
        initially_open(&items, &mut open);
        assert_eq!(open, BTreeSet::from(["src"]), "only folders open");
    }

    #[test]
    fn every_item_is_listed_depth_first_with_its_folder() {
        let items = [item("a").child(item("a/1").child(item("a/1/x"))), item("b")];
        let keys: Vec<_> = flat(&items).into_iter().map(|(k, p, _)| (k, p)).collect();
        assert_eq!(keys, [("a", None), ("a/1", Some("a")), ("a/1/x", Some("a/1")), ("b", None)]);
    }
}
