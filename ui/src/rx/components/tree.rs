//! A tree on the collection core (`docs/design/COLLECTIONS.md` §8 Phase
//! 5): what shows is a [`TreeOutline`] that opening and closing a folder
//! splices; focus moves by React Aria's keys ([`collection::on_key`]
//! over a [`TreeDelegate`]); the selection follows its rules
//! ([`SelectionLogic`]); and each row asks whether it is focused,
//! selected and open through `which` and `members`, so a move, a new
//! selection or a folder opening runs the rules of the rows whose answer
//! changed.

use super::{Binding, Bound, Ctx, IntoBinding, SelectionBinding, SelectionControl, ReadSelection, Ui, View, WriteSelection, div, kit};
use crate::a11y::{Role, State, Structure};
use crate::events::{Key, Modifiers};
use crate::looks::ListPart;
use crate::rx::collection::{self, Behavior, DisabledBehavior, Escape, ItemPress, KeyOptions, KeyState, Keyed as KeyedItems, Mode, Paging, Picked, Pointer, Press, SelectionLogic, TreeDelegate, TreeMove, TreeOutline, Typeahead};
use crate::rx::{Nested, Splice, Sub, Text};
use super::SelectionValue;
#[allow(unused_imports)]
use crate::alloc_prelude::*;
#[allow(unused_imports)]
use craft_planes::host::Order as _;
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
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
    /// What assistive technology calls it, in place of its label.
    pub name: Option<Text>,
    /// In a [navigation](Tree::navigation) tree, its label is a link that
    /// runs [`Tree::on_confirm`].
    pub link: bool,
}

impl<K> TreeItem<K> {
    /// An item with no children.
    pub fn new(key: K, label: impl Into<Text>) -> Self {
        TreeItem { key, label: label.into(), children: Vec::new(), expanded: false, disabled: false, icon: None, detail: None, lazy: false, name: None, link: false }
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
    /// Called `name` by assistive technology, in place of its label (its
    /// detail still follows).
    pub fn name(mut self, name: impl Into<Text>) -> Self { self.name = Some(name.into()); self }
    /// In a [navigation](Tree::navigation) tree, a link (React Aria's
    /// `href`): pressing it, or Enter on it, runs [`Tree::on_confirm`].
    pub fn link(mut self) -> Self { self.link = true; self }
    /// Whether it has items under it, or will have once they load.
    pub fn is_folder(&self) -> bool { !self.children.is_empty() || self.lazy }
}

/// A named section of a tree, containing root items and their branches.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeSection<K> {
    label: Text,
    heading: bool,
    items: Vec<TreeItem<K>>,
}

impl<K> TreeSection<K> {
    /// A section named for assistive technology.
    pub fn named(label: impl Into<Text>, items: impl IntoIterator<Item = TreeItem<K>>) -> Self {
        Self { label: label.into(), heading: false, items: items.into_iter().collect() }
    }

    /// A section named by its visible heading row.
    pub fn titled(title: impl Into<Text>, items: impl IntoIterator<Item = TreeItem<K>>) -> Self {
        Self { label: title.into(), heading: true, items: items.into_iter().collect() }
    }
}

/// What a row shows of its item.
#[derive(Clone, Debug, PartialEq)]
struct Info {
    label: Text,
    folder: bool,
    disabled: bool,
    icon: Option<(crate::components::IconName, Option<crate::style::Color>)>,
    detail: Option<Text>,
    name: Option<Text>,
    link: bool,
}

/// Every item, depth first, with the key of its folder and what its row
/// shows.
fn flat<K: Clone>(items: &[TreeItem<K>]) -> Vec<(K, Option<K>, Info)> {
    fn go<K: Clone>(items: &[TreeItem<K>], parent: Option<&K>, out: &mut Vec<(K, Option<K>, Info)>) {
        for item in items {
            out.push((item.key.clone(), parent.cloned(), Info { label: item.label.clone(), folder: item.is_folder(), disabled: item.disabled, icon: item.icon, detail: item.detail.clone(), name: item.name.clone(), link: item.link }));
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
    caps: crate::rx::Capabilities<'b>,
    items: TreeItems<'b, K>,
    selected: Binding<'b, Option<K>>,
    expanded: Option<Binding<'b, BTreeSet<K>>>,
    confirm: Option<Box<dyn Fn(&mut Ui<'b>, &K) + 'b>>,
    action: Option<Box<dyn Fn(&mut Ui<'b>, &K) + 'b>>,
    row_href: Option<Box<RowHref<'b, K>>>,
    selection: SelectionBinding<'b, K>,
    select_on_focus: Option<bool>,
    escape: Option<Escape>,
    rtl: Option<super::Prop<'b, bool>>,
    wrap: bool,
    typeahead: bool,
    estimate: Option<f32>,
    page: Option<usize>,
    mac: Option<bool>,
    name: Option<Text>,
    id: Option<crate::name::NameId>,
    dnd: Option<crate::rx::drag::DragAndDrop<'b, K>>,
    drag_handles: Option<Box<dyn Fn(&K) -> Text + 'b>>,
    on_expand: Option<Box<dyn Fn(&mut Ui<'b>, &K) + 'b>>,
    loading: Option<Box<dyn Fn(&Ctx<'b>, &K) -> bool + 'b>>,
    loading_rows: Option<Box<LoadingRows<'b, K>>>,
    controls: Option<RowControls<'b, K>>,
    tab_keys: bool,
    child_focus: bool,
    arrows_from_controls: bool,
    current: Option<Box<dyn Fn(&Ctx<'b>) -> Option<K> + 'b>>,
    all_disabled: Option<super::Prop<'b, bool>>,
    mixed: Option<Box<dyn Fn(&Ctx<'b>, &K) -> bool + 'b>>,
    checkboxes: Option<super::Prop<'b, bool>>,
    press_up: bool,
    empty: Option<EmptyState<'b>>,
}

enum TreeItems<'b, K> {
    Flat(Box<dyn Fn(&Ctx<'b>) -> Vec<TreeItem<K>> + 'b>),
    Sections(Box<dyn Fn(&Ctx<'b>) -> Vec<TreeSection<K>> + 'b>),
}

/// The controls at the end of a row, for its key and navigation state.
type RowControls<'b, K> = Box<dyn for<'c> Fn(&mut Sub<'c, 'b>, TreeNavigationState<'b, K>) -> View<'c> + 'b>;
type LoadingRows<'b, K> = dyn Fn(&Ctx<'b>, Option<&K>) -> Option<Text> + 'b;
type RowHref<'b, K> = dyn Fn(&K) -> Option<crate::url::Url<'static>> + 'b;

/// A tree row's reactive state relative to the current navigation route.
#[derive(Clone)]
pub struct TreeNavigationState<'b, K: 'static> {
    key: K,
    current: Option<crate::rx::Which<'b, Option<K>>>,
    ancestors: Option<craft_planes::Members<K, BTreeSet<K>, crate::rx::Brand<'b>>>,
}

impl<'b, K: 'static> crate::rx::DragPreview<'b> for Tree<'b, K> {
    type Item = K;
    fn preview_slot(&mut self) -> &mut Option<crate::rx::drag::PreviewContent<'b, K>> {
        self.dnd.get_or_insert_with(Default::default).preview_slot()
    }
}

impl<'b, K: Ord + Clone + 'static> TreeNavigationState<'b, K> {
    /// The row's item key.
    pub fn key(&self) -> &K { &self.key }
    /// Whether the row is the current route in a navigation tree.
    pub fn is_current<'c>(&self, cx: &Ctx<'c>) -> bool where 'b: 'c {
        self.current.is_some_and(|current| current.is(cx, &Some(self.key.clone())))
    }
    /// Whether the row contains the current route, including when the
    /// route's branch is collapsed.
    pub fn is_current_ancestor<'c>(&self, cx: &Ctx<'c>) -> bool where 'b: 'c {
        self.ancestors.is_some_and(|ancestors| ancestors.is(cx, &self.key))
    }
}

enum EmptyState<'b> {
    Message(Text),
    Controls(Box<dyn for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum FocusGroup { Tree }
impl crate::name::Names<crate::name::kind::Group> for FocusGroup {}

impl<'b, K: Ord + Clone + 'static> SelectionControl<'b> for Tree<'b, K> {
    type Key = K;
    fn selection_slot(&mut self) -> &mut SelectionBinding<'b, K> { &mut self.selection }
}

impl<'b, K: Ord + Clone + 'static> Tree<'b, K> {
    /// A tree of `items` (following cells), selecting into `selected`.
    pub fn new(selected: impl IntoBinding<'b, Option<K>>, items: impl Fn(&Ctx<'b>) -> Vec<TreeItem<K>> + 'b) -> Self {
        Self::with_items(selected, TreeItems::Flat(Box::new(items)))
    }
    /// A tree of root branches grouped into named sections, selecting into `selected`.
    /// Heading rows sit outside the tree's keyboard and selection order.
    pub fn sectioned(selected: impl IntoBinding<'b, Option<K>>, sections: impl Fn(&Ctx<'b>) -> Vec<TreeSection<K>> + 'b) -> Self {
        Self::with_items(selected, TreeItems::Sections(Box::new(sections)))
    }
    fn with_items(selected: impl IntoBinding<'b, Option<K>>, items: TreeItems<'b, K>) -> Self {
        Tree {
            caps: Default::default(),
            items, selected: selected.into_binding(), expanded: None, confirm: None, action: None, row_href: None,
            selection: SelectionBinding::new(Mode::Single), select_on_focus: None, escape: None,
            rtl: None, wrap: false, typeahead: true, estimate: None, page: None, mac: None, name: None, id: None,
            dnd: None, drag_handles: None, on_expand: None, loading: None, loading_rows: None, controls: None, tab_keys: false, child_focus: false, arrows_from_controls: false, current: None, all_disabled: None, checkboxes: None, mixed: None, press_up: false, empty: None,
        }
    }
    crate::rx::drag::dnd_builders!(dnd);
    /// Names the drag control at the start of each row. With dragging
    /// configured, the row's navigation keys reach the control and Enter starts a drag.
    pub fn drag_handles(mut self, label: impl Fn(&K) -> Text + 'b) -> Self {
        self.drag_handles = Some(Box::new(label));
        self
    }
    /// Runs `f` with a folder as it opens: the place to load the items of
    /// a [`lazy`](TreeItem::lazy) one.
    pub fn on_expand(mut self, f: impl Fn(&mut Ui<'b>, &K) + 'b) -> Self { self.on_expand = Some(Box::new(f)); self }
    /// The folders whose items are loading, while `f` holds for them: each
    /// is busy (`aria-busy`) and shows a spinner.
    pub fn loading(mut self, f: impl Fn(&Ctx<'b>, &K) -> bool + 'b) -> Self { self.loading = Some(Box::new(f)); self }
    /// Shows a named progress row while loading another page of items.
    /// The rule receives `None` for the root and the folder key for an
    /// expanded branch. Its progress row follows that branch's visible
    /// rows, without entering the collection's focus or selection order.
    pub fn loading_rows(mut self, f: impl Fn(&Ctx<'b>, Option<&K>) -> Option<Text> + 'b) -> Self {
        self.loading_rows = Some(Box::new(f));
        self
    }
    /// The open folders, kept where the app says (otherwise the tree's own,
    /// starting with the items marked `expanded`).
    pub fn expanded(mut self, open: impl IntoBinding<'b, BTreeSet<K>>) -> Self { self.expanded = Some(open.into_binding()); self }
    /// Runs `f` with an item that is not a folder when Enter is pressed on
    /// it (React Aria's `onAction`).
    pub fn on_confirm(mut self, f: impl Fn(&mut Ui<'b>, &K) + 'b) -> Self { self.confirm = Some(Box::new(f)); self }
    /// Runs the action of a row, including a folder. Its chevron and the
    /// branch navigation keys still expand and collapse it.
    pub fn on_action(mut self, f: impl Fn(&mut Ui<'b>, &K) + 'b) -> Self { self.action = Some(Box::new(f)); self }
    /// Makes rows with a destination open it on activation. Rows keep
    /// their tree grid role and follow the configured selection behavior.
    pub fn row_href(mut self, f: impl Fn(&K) -> Option<crate::url::Url<'static>> + 'b) -> Self { self.row_href = Some(Box::new(f)); self }
    /// Any number of items selected, kept where the app says (a `Vec<K>`,
    /// `BTreeSet<K>` or [`Picked<K>`]); `new`'s binding is then the
    /// focused item. Presses toggle by default ([`behavior`](Self::behavior)).
    pub fn selection<S: SelectionValue<K>>(self, value: impl IntoBinding<'b, S>) -> Self {
        SelectionControl::selection(self, value)
    }
    /// How many rows can be selected. By default the selection's type
    /// determines the mode. In `Mode::None` the binding tracks focus.
    pub fn mode(mut self, mode: Mode) -> Self { self.selection.logic.mode = mode; self }
    /// What a press does with [`selection`](Self::selection): toggle (the
    /// default) or replace.
    pub fn behavior(self, behavior: Behavior) -> Self { SelectionControl::behavior(self, behavior) }
    /// What a disabled item may still do: by default nothing (passed
    /// over); [`DisabledBehavior::Selection`] focuses it, never selects it.
    pub fn disabled_behavior(self, behavior: DisabledBehavior) -> Self { SelectionControl::disabled_behavior(self, behavior) }
    /// With [`selection`](Self::selection), the last item can not be
    /// taken out of it.
    pub fn disallow_empty(self) -> Self { SelectionControl::disallow_empty(self) }
    /// Whether focus moving selects (by default with one selected, or
    /// when presses replace).
    pub fn select_on_focus(mut self, on: bool) -> Self { self.select_on_focus = Some(on); self }
    /// What Escape does: by default it clears a [`selection`](Self::selection),
    /// and keeps the one selected item.
    pub fn escape(mut self, escape: Escape) -> Self { self.escape = Some(escape); self }
    /// Laid out right to left: Left opens and Right closes.
    pub fn rtl(mut self, rtl: bool) -> Self { self.rtl = Some(super::Prop::Const(rtl)); self }
    /// Follow the current writing direction for keyboard and drag navigation.
    pub fn rtl_when(mut self, rule: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self {
        self.rtl = Some(super::Prop::Rule(Box::new(rule))); self
    }
    /// Up and Down go round past either end.
    pub fn wrap(mut self) -> Self { self.wrap = true; self }
    /// Typing letters does not search.
    pub fn no_typeahead(mut self) -> Self { self.typeahead = false; self }
    /// Give the tree a height and mount visible rows, each `estimate` tall
    /// until measured. A [`sectioned`](Self::sectioned) tree scrolls with
    /// its complete row groups mounted.
    pub fn virtualized(mut self, estimate: f32) -> Self { self.estimate = Some(estimate); self }
    /// Page Up and Down move `rows` items; by default a windowed tree
    /// pages by its viewport and any other goes to the ends.
    pub fn page_size(mut self, rows: usize) -> Self { self.page = Some(rows); self }
    /// Takes modifiers as a Mac does (`true`) or as Windows and Linux do,
    /// whatever the platform says.
    pub fn mac_keys(mut self, on: bool) -> Self { self.mac = Some(on); self }
    /// Controls at the end of each row (React Aria's tree is a treegrid):
    /// focus stays on the tree until Right on an open folder or an item
    /// goes into them, on along them and back to the row past the last;
    /// Left on a closed one comes in from the end. Tab leaves the tree.
    pub fn row_controls(self, f: impl for<'c> Fn(&mut Sub<'c, 'b>, &K) -> View<'c> + 'b) -> Self {
        self.row_controls_with_navigation(move |cx, state| f(cx, state.key()))
    }
    /// Build row controls that can follow the current route and its ancestors.
    pub fn row_controls_with_navigation(mut self, f: impl for<'c> Fn(&mut Sub<'c, 'b>, TreeNavigationState<'b, K>) -> View<'c> + 'b) -> Self {
        self.controls = Some(Box::new(f));
        self
    }
    /// Tab, not the arrows, goes into a row's controls, along them and out
    /// of the tree; Shift+Tab comes back to the row (React Aria's
    /// `keyboardNavigationBehavior="tab"`).
    pub fn tab_keys(mut self) -> Self { self.tab_keys = true; self }
    /// A row sends focus straight to its first control, whenever it would
    /// take it (React Aria's `focusMode="child"`).
    pub fn focus_children(mut self) -> Self { self.child_focus = true; self }
    /// With [`tab_keys`](Self::tab_keys), Up and Down from a control still
    /// move rows (React Aria's `allowsArrowNavigation`).
    pub fn arrows_from_controls(mut self) -> Self { self.arrows_from_controls = true; self }
    /// A navigation tree (React Aria's `NavigationTree`): items marked
    /// [`link`](TreeItem::link) show their label as a link, which takes
    /// focus as the row does; `current` is the item shown now, whose link
    /// says so (`aria-current="page"`). Tab into the tree goes to it, or
    /// to the nearest folder around it that shows; one Tab leaves.
    pub fn navigation(mut self, current: impl Fn(&Ctx<'b>) -> Option<K> + 'b) -> Self { self.current = Some(Box::new(current)); self }
    /// Nothing in it can be focused, selected or opened.
    pub fn disabled(mut self) -> Self { self.all_disabled = Some(super::Prop::Const(true)); self }
    /// Disable interaction without replacing the tree or losing its expansion.
    pub fn disabled_when(mut self, rule: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self {
        self.all_disabled = Some(super::Prop::Rule(Box::new(rule))); self
    }
    /// A checkbox at the end of each row selects it. The arrows reach it
    /// as a row's control. Replace selection uses the rows themselves.
    pub fn checkboxes(mut self) -> Self { self.checkboxes = Some(super::Prop::Const(true)); self }
    /// Display partially selected branches with mixed checkboxes. The
    /// selection binding continues to determine the fully selected rows.
    pub fn indeterminate(mut self, mixed: impl Fn(&Ctx<'b>, &K) -> bool + 'b) -> Self {
        self.mixed = Some(Box::new(mixed));
        self
    }
    /// Toggle the selection controls on existing rows. This remains a treegrid
    /// even with the boxes hidden, keeping row identity and keyboard semantics.
    pub fn checkboxes_when(mut self, rule: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self {
        self.checkboxes = Some(super::Prop::Rule(Box::new(rule))); self
    }
    /// A mouse press selects as the button comes up, not as it goes down
    /// (React Aria's `shouldSelectOnPressUp`).
    pub fn select_on_press_up(mut self) -> Self { self.press_up = true; self }
    /// The message shown when there are no rows. The tree remains a Tab stop.
    pub fn empty(mut self, message: impl Into<Text>) -> Self { self.empty = Some(EmptyState::Message(message.into())); self }
    /// The controls shown when there are no rows. Tab goes directly to them.
    pub fn empty_view(mut self, build: impl for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b) -> Self {
        self.empty = Some(EmptyState::Controls(Box::new(build)));
        self
    }
}

capabilities!([K: Ord + Clone + 'static] Tree<K>, caps => Focusable, Scrollable);

impl<'b, K: Ord + Clone + 'static> crate::rx::Component<'b> for Tree<'b, K> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        build(cx, self)
    }
}


controls! {
    { [K: Ord + Clone + 'static] Tree<K> => id: id; label: name }
}

/// What every row reads: the tree's cells and closures.
struct Rows<'b, K: 'static> {
    tree: &'b RefCell<TreeOutline<K>>,
    built: crate::rx::Derived<'b, u64>,
    section_roots: Option<crate::rx::Derived<'b, BTreeMap<K, SectionPosition>>>,
    infos: crate::rx::Keyed<'b, K, Info>,
    which: crate::rx::Which<'b, Option<K>>,
    members: craft_planes::Members<K, Picked<K>, crate::rx::Brand<'b>>,
    open: craft_planes::Members<K, BTreeSet<K>, crate::rx::Brand<'b>>,
    press: &'b dyn Fn(&mut Ui<'b>, K, Modifiers, bool),
    on_down: bool,
    toggle: &'b dyn Fn(&mut Ui<'b>, K),
    this: crate::rx::Owner<'b>,
    look: &'b crate::recipe::Look,
    zone: Option<&'b crate::rx::drag::Zone<'b, K>>,
    drag_handles: Option<&'b dyn Fn(&K) -> Text>,
    loading: Option<&'b dyn Fn(&Ctx<'b>, &K) -> bool>,
    controls: Option<&'b RowControls<'b, K>>,
    steer: &'b Cell<bool>,
    child_focus: bool,
    root_ref: crate::rx::Input<'b, Option<crate::view::ElementRef>>,
    focused: Bound<'b, Option<K>>,
    grid: bool,
    mixed: Option<&'b dyn Fn(&Ctx<'b>, &K) -> bool>,
    boxes_visible: Option<super::Flag<'b>>,
    all_disabled: super::Flag<'b>,
    disabled_behavior: DisabledBehavior,
    current: Option<crate::rx::Which<'b, Option<K>>>,
    current_ancestors: Option<craft_planes::Members<K, BTreeSet<K>, crate::rx::Brand<'b>>>,
    confirm: Option<&'b dyn Fn(&mut Ui<'b>, &K)>,
    row_href: Option<&'b RowHref<'b, K>>,
    selectable_rows: bool,
    check: Option<&'b dyn Fn(&mut Ui<'b>, K)>,
    read: ReadSelection<'b, K>,
}

/// The tree, in its scope.
fn build<'b, K: Ord + Clone + 'static>(cx: &mut Ui<'b>, tree: Tree<'b, K>) -> crate::rx::Element<'b> {
    let Tree { mut caps, items, selected, expanded, confirm, action, row_href, mut selection, select_on_focus, escape, rtl, wrap, typeahead, estimate, page, mac, name, id, dnd, drag_handles, on_expand, loading, loading_rows, controls, tab_keys, child_focus, arrows_from_controls, current, all_disabled, checkboxes, mixed, press_up, empty } = tree;
    let mixed = mixed.map(|rule| &**cx.alloc(rule));
    let controls: Option<&'b RowControls<'b, K>> = match controls { Some(f) => Some(&*cx.alloc(f)), None => None };
    let current = current.map(|f| cx.derive(f));
    let nav = current.is_some();
    let (items, sections) = match items {
        TreeItems::Flat(items) => (cx.derive(items), None),
        TreeItems::Sections(sections) => {
            let sections = cx.derive(sections);
            let items = cx.derive(move |cx| cx[sections].iter().flat_map(|section| section.items.iter().cloned()).collect::<Vec<_>>());
            (items, Some(sections))
        }
    };
    let drag_handles = drag_handles.filter(|_| dnd.as_ref().is_some_and(|cfg| cfg.drags)).map(|label| &**cx.alloc(label));
    let grid = controls.is_some() || nav || checkboxes.is_some() || loading_rows.is_some() || row_href.is_some() || sections.is_some() || drag_handles.is_some();
    let rtl = match rtl { Some(super::Prop::Const(on)) => super::Flag::constant(on), other => cx.flag(other) };
    let permanently_disabled = matches!(all_disabled, Some(super::Prop::Const(true)));
    let disabled = all_disabled.is_some();
    let all_disabled = cx.flag(all_disabled);
    let has_boxes = checkboxes.is_some() && selection.logic.mode != Mode::None && selection.logic.behavior != Behavior::Replace;
    let boxes_visible = matches!(checkboxes, Some(super::Prop::Rule(_))).then(|| cx.flag(checkboxes));
    // A key brought focus to a row: on to its control (its link, in a
    // navigation tree).
    let enters = child_focus || nav;
    let root_ref = cx.node_ref();
    // A key moved focus from a control, or toward one: the row it reaches
    // sends it on (into its controls, or back to the tree).
    let steer: &'b Cell<bool> = cx.alloc(Cell::new(false));
    let loading: Option<&'b dyn Fn(&Ctx<'b>, &K) -> bool> = match loading { Some(f) => Some(&**cx.alloc(f)), None => None };
    let loading_rows = loading_rows.map(|f| &**cx.alloc(f));
    let open: Bound<'b, BTreeSet<K>> = match expanded {
        Some(open) => cx.place(open),
        None => {
            let mut start = BTreeSet::new();
            initially_open(&cx[items], &mut start);
            cx.place(Binding::own(start))
        }
    };
    let coupled = selection.coupled();
    let focused = cx.place(selection.cursor(selected));
    let SelectionBinding { value: selection, change, mut logic } = selection;
    let confirm: Option<&'b dyn Fn(&mut Ui<'b>, &K)> = match confirm { Some(f) => Some(&**cx.alloc(f)), None => None };
    let action: Option<&'b dyn Fn(&mut Ui<'b>, &K)> = action.map(|f| &**cx.alloc(f));
    let row_href = row_href.map(|f| &**cx.alloc(f));
    let destination = move |k: &K| row_href.and_then(|href| href(k));
    let explicit_action = move |k: &K| action.is_some() || destination(k).is_some();
    let mac = mac.unwrap_or_else(crate::platform::primary_is_command);
    // One selected item is the one focused: focus moving selects it, a
    // press replaces it, and it is never emptied by a press or Escape.
    if coupled { logic.behavior = Behavior::Replace; logic.disallow_empty = true; }
    let select_on_focus = select_on_focus.unwrap_or(logic.behavior == Behavior::Replace);
    let escape = escape.unwrap_or(if coupled { Escape::Keep } else { Escape::Clear });
    let mode = logic.mode;
    let disabled_behavior = logic.disabled_behavior;
    let logic: &'b RefCell<SelectionLogic<K>> = cx.alloc(RefCell::new(logic));
    let search: &'b RefCell<Typeahead<K>> = cx.alloc(RefCell::new(Typeahead::new()));

    let all_items = cx.derive(move |cx| flat(&cx[items]));
    let section_roots = sections.map(|sections| cx.derive(move |cx| {
        cx[sections].iter().enumerate().flat_map(|(section, group)| {
            group.items.iter().enumerate().map(move |(index, item)| {
                (item.key.clone(), SectionPosition { section, sibling_position: (index + 1, group.items.len()) })
            })
        }).collect::<BTreeMap<_, _>>()
    }));
    let infos = cx.keyed::<K, Info>();
    let placement = cx.input(Vec::<(K, Option<K>)>::new());
    cx.effect(move |cx| cx[all_items].clone(), move |cx, items| {
        let keep: BTreeSet<_> = items.iter().map(|(key, _, _)| key).collect();
        let gone: Vec<_> = cx.keys(infos).filter(|key| !keep.contains(key)).cloned().collect();
        for key in gone { cx.remove(infos, &key); }
        let mut next = Vec::with_capacity(items.len());
        for (key, parent, info) in items {
            if cx.get(infos, &key) != Some(&info) { cx.insert(infos, key.clone(), info); }
            next.push((key, parent));
        }
        // A new row can read its folder and link metadata as it mounts.
        if cx[placement] != next { cx[placement] = next; }
    });
    // Build the order when items change and splice it when a folder opens.
    let outline: &'b RefCell<TreeOutline<K>> = cx.alloc(RefCell::new(TreeOutline::new()));
    // (Its stamp counts the folders opened since, too.)
    let builds = cx.alloc(Cell::new(0u64));
    let built = cx.derive(move |cx| {
        if outline.borrow_mut().rebuild(cx[placement].iter().cloned()) { builds.set(builds.get() + 1); }
        builds.get()
    });
    let current_rows = current.map(|route| cx.which(move |cx| cx[route].clone()));
    let current_ancestors = if controls.is_some() {
        current.map(|route| cx.members(move |cx| {
            let _ = cx[built];
            let Some(key) = &cx[route] else { return BTreeSet::new(); };
            outline.borrow().ancestors(key).into_iter().collect::<BTreeSet<_>>()
        }))
    } else { None };
    let shown = cx.derive(move |cx| {
        let _ = cx[built];
        let mut t = outline.borrow_mut();
        t.set_expanded(&cx[open]);
        t.stamp()
    });
    let empty_now = move |cx: &Ctx<'b>| { let _ = cx[shown]; outline.borrow().is_empty() };
    let loading_root = move |cx: &Ctx<'b>| loading_rows.is_some_and(|f| f(cx, None).is_some());
    let show_empty = move |cx: &Ctx<'b>| empty_now(cx) && !loading_root(cx);
    let empty_controls = matches!(empty, Some(EmptyState::Controls(_)));
    let off: &'b dyn Fn(&Ctx<'b>, &K) -> bool = cx.alloc(move |cx: &Ctx<'b>, k: &K| all_disabled.holds(cx) || cx.get(infos, k).is_some_and(|i| i.disabled));
    let folder = move |cx: &Ctx<'b>, k: &K| cx.get(infos, k).is_some_and(|i| i.folder);
    let selectable = move |cx: &Ctx<'b>, k: &K| outline.borrow().contains(k) && !off(cx, k);
    let all: &'b dyn Fn(&Ctx<'b>) -> Vec<K> = cx.alloc(move |cx: &Ctx<'b>| {
        let _ = cx[shown];
        outline.borrow().keys().into_iter().filter(|k| !off(cx, k)).collect()
    });
    let (read, write): (ReadSelection<'b, K>, WriteSelection<'b, K>) = match selection {
        Some(place) => place(cx, change, all),
        None => (
            cx.alloc(move |cx: &Ctx<'b>| if coupled { cx[focused].iter().cloned().collect() } else { Picked::none() }),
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
        if all_disabled.holds(cx) { return; }
        if !cx[open].remove(&key) { cx[open].insert(key); }
    };
    let toggle: &'b dyn Fn(&mut Ui<'b>, K) = cx.alloc(toggle);
    // A destination or explicit row action takes precedence over toggling
    // the branch. Legacy confirmation still applies only to leaves.
    let act = move |cx: &mut Ui<'b>, k: &K| {
        if let Some(url) = destination(k) { crate::platform::platform().open_url(&url); }
        else if let Some(f) = action { f(cx, k); }
        else if folder(cx, k) { toggle(cx, k.clone()); }
        else if let Some(f) = confirm { f(cx, k); }
    };
    let this = cx.this();
    let handle: &'b Cell<Option<TreeWindow<'b, K>>> = cx.alloc(Cell::new(None));

    // A row pressed with the pointer: focus to it; then the selection's
    // press, or the item's action when that is what a press does. With
    // one selected item, a folder opens or closes too.
    let last_press: &'b RefCell<Option<(K, f64)>> = cx.alloc(RefCell::new(None));
    // A mouse press selects as it goes down (React Aria's default; a
    // finger's, as it lifts), unless the tree selects on the way up; the
    // click that ends it then does the rest.
    let downed: &'b super::DownPress<K> = cx.alloc(super::DownPress::new());
    let press = move |cx: &mut Ui<'b>, k: K, modifiers: Modifiers, down: bool| {
        if all_disabled.holds(cx) || logic.borrow().is_disabled(off(cx, &k)) { return; }
        if off(cx, &k) && coupled { return; }
        if cx[focused].as_ref() != Some(&k) && !coupled { cx[focused] = Some(k.clone()); }
        let selected_down = !down && downed.took(&k);
        let now = crate::tasks::now();
        let again = !down && last_press.replace(Some((k.clone(), now))).is_some_and(|(was, at)| was == k && now - at < 500.0);
        let mut picked = read(cx);
        // A selectable folder is selected by a press, not opened (React
        // Aria's tree); one that cannot be opens or closes.
        let acts = |k: &K| explicit_action(k) || if folder(cx, k) { mode == Mode::None } else { confirm.is_some() };
        let p = { let l = logic.borrow(); ItemPress::of(&k, &l, &picked, &|k| selectable(cx, k), &acts) };
        if p.selects && !(p.primary && !coupled) && !selected_down {
            if down { downed.mark(&k); }
            let toggle = if mac { modifiers.platform } else { modifiers.control };
            let press = Press { by: Pointer::Mouse, shift: modifiers.shift, toggle };
            { let o = outline.borrow(); logic.borrow_mut().press(&mut picked, &k, press, &*o, |k| selectable(cx, k)); }
            write(cx, &picked);
        }
        if down { return; }
        if coupled && !explicit_action(&k) {
            if folder(cx, &k) { toggle(cx, k.clone()); }
        } else if p.primary || (p.secondary && again) {
            act(cx, &k);
        }
    };
    let press: &'b dyn Fn(&mut Ui<'b>, K, Modifiers, bool) = cx.alloc(press);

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
    let zone: Option<&'b crate::rx::drag::Zone<'b, K>> = dnd.map(|mut cfg| {
        cfg.move_onto_item = section_roots.is_some();
        cfg.indicator_cell = grid.then_some(Role::GridCell);
        let w = crate::rx::drag::Wiring {
            flow: cx.alloc(move |cx: &Ctx<'b>, f: &mut dyn FnMut(&dyn collection::Flow<K>)| {
                let _ = cx[shown];
                let tree = outline.borrow();
                f(&TreeDropFlow { tree: &tree, roots: section_roots.map(|roots| &cx[roots]) });
            }),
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
            disabled: off,
            folder: Some(cx.alloc(move |cx: &Ctx<'b>, k: &K| folder(cx, k).then(|| cx[open].contains(k)))),
            expand: Some(cx.alloc(move |cx: &mut Ui<'b>, k: &K| if !cx[open].contains(k) { cx[open].insert(k.clone()); })),
            scroll_by: Some(cx.alloc(move |cx: &mut Ui<'b>, dy: f32| handle.get().is_some_and(|h| h.scroll_by(cx, dy)))),
            orientation: crate::a11y::Orientation::Vertical,
            line_len: None,
            rtl,
            mac,
            focus_root: true,
            role: if grid { Role::Row } else { Role::TreeItem },
            moved: None,
        };
        crate::rx::drag::zone_at_node(cx, cfg, w, root_ref)
    });
    // A row's checkbox: the row in or out of the selection.
    let check: Option<&'b dyn Fn(&mut Ui<'b>, K)> = has_boxes.then(|| &*cx.alloc(move |cx: &mut Ui<'b>, k: K| {
        if off(cx, &k) { return; }
        let mut picked = read(cx);
        { let c: &Ctx<'b> = cx; let _ = c[shown]; let o = outline.borrow(); logic.borrow_mut().toggle(&mut picked, &k, &*o, |k| selectable(c, k)); }
        write(cx, &picked);
    }) as &'b dyn Fn(&mut Ui<'b>, K));
    let rows: &'b Rows<'b, K> = cx.alloc(Rows { tree: outline, built, section_roots, infos, which, members, open: open_rows, press, toggle, this, look: option_look, zone, drag_handles, loading, on_down: !press_up, controls, steer, child_focus: enters, root_ref, focused, grid, boxes_visible, mixed, all_disabled, disabled_behavior, current: current_rows, current_ancestors, confirm, row_href, selectable_rows: mode != Mode::None, check, read });

    let mut root = crate::rx::column().role(if grid { Role::TreeGrid } else { Role::Tree }).node_ref(root_ref).group(FocusGroup::Tree)
        .on(crate::rx::KeyDown, move |cx, event| {
            if all_disabled.holds(cx) { return; }
            let rtl = rtl.holds(cx);
            // A drag's keys first, and Enter (Alt+Enter) starting one.
            if let Some(z) = zone && z.keys(cx, event) { event.stop_propagation(); return; }
            if empty_now(cx) { return; }
            let now = crate::tasks::now();
            let bare = !event.modifiers.shift && !event.modifiers.control && !event.modifiers.alt && !event.modifiers.platform;
            let at = cx[focused].clone().filter(|k| { let _ = cx[shown]; outline.borrow().is_shown(k) });
            // A row's controls (React Aria's treegrid).
            steer.set(false);
            if grid {
                let root_el = cx[root_ref];
                let inside = root_el.and_then(|r| r.focused_inside());
                let row_el = root_el.and_then(|r| r.active_item());
                if event.key == Key::Tab && !event.modifiers.control && !event.modifiers.alt && !event.modifiers.platform {
                    let back = event.modifiers.shift;
                    let (Some(row), Some(root)) = (row_el, root_el) else { return };
                    match inside {
                        None if tab_keys && !back => if let Some(first) = super::end_control(row, true) { first.focus(); event.stop_propagation(); },
                        None => {}
                        Some(_) => {
                            if tab_keys && let Some(next) = super::next_control(row, !back) { next.focus(); }
                            else if back && tab_keys && !child_focus { root.focus(); }
                            else { root.tab_past(!back); }
                            event.stop_propagation();
                        }
                    }
                    return;
                }
                if nav && let Some(now) = inside && now.role() == Some(Role::Link) {
                    // A navigation tree's link is its row: the tree's keys,
                    // and focus on to the link of the row they reach. Enter
                    // and Space are the link's.
                    if matches!(event.key, Key::Enter | Key::Space | Key::Char(' ')) { return; }
                    steer.set(true);
                } else if let Some(now) = inside {
                    // A text field keeps its keys; another control, all but
                    // the arrows that leave it.
                    if now.edits_text() || !bare { return; }
                    let (Some(row), Some(root)) = (row_el, root_el) else { return };
                    let vertical = matches!(event.key, Key::Up | Key::Down);
                    if tab_keys && !(vertical && arrows_from_controls) { return; }
                    let side = match event.key { Key::Right => Some(!rtl), Key::Left => Some(rtl), _ => None };
                    if let Some(on) = side {
                        // Along the controls; past either end, the row (a
                        // row that sends focus on keeps it at the end).
                        match super::next_control(row, on) { Some(next) => next.focus(), None => if !child_focus { root.focus(); } }
                        event.stop_propagation();
                        return;
                    }
                    if !vertical { return; }
                    // Up and Down from a control: the next row, and its
                    // controls or the tree.
                    steer.set(true);
                } else if bare && !tab_keys && !nav && let (Some(row), Some(k)) = (row_el, at.clone()) && matches!(event.key, Key::Left | Key::Right) {
                    // Right on an open folder or an item goes into its
                    // controls, Left on a closed one or an item to the last.
                    let opens = (event.key == Key::Right) != rtl;
                    let is_folder = folder(cx, &k);
                    let is_open = is_folder && cx[open].contains(&k);
                    if (opens && (is_open || !is_folder)) || (!opens && !is_open) {
                        if let Some(c) = super::end_control(row, opens) { c.focus(); event.stop_propagation(); return; }
                    }
                } else if enters && matches!(event.key, Key::Up | Key::Down | Key::Home | Key::End | Key::PageUp | Key::PageDown | Key::Left | Key::Right) {
                    steer.set(true);
                }
            }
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
                        Key::Char('*') if !event.modifiers.control && !event.modifiers.alt && !event.modifiers.platform => {
                            let root_groups = section_roots.map(|positions| &cx[positions]);
                            let at = root_groups.and_then(|roots| roots.get(&k));
                            let siblings = d.expand_all(&k).into_iter().filter(|sibling| {
                                at.is_none_or(|position| root_groups.and_then(|roots| roots.get(sibling)).is_some_and(|p| p.section == position.section))
                            });
                            Some(Some(siblings.map(TreeMove::Expand).collect()))
                        }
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
                let acts = |k: &K| !(disabled_behavior == DisabledBehavior::All && off(c, k)) && (explicit_action(k) || if folder(c, k) { coupled || mode == Mode::None } else { confirm.is_some() });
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
    if action.is_some() || row_href.is_some() || sections.is_some() || drag_handles.is_some() {
        root = root.on(crate::rx::Focus, move |cx, &on| {
            if !on || cx[focused].is_some() || !crate::events::focus_is_visible() { return; }
            let _ = cx[shown];
            let first = outline.borrow().keys().into_iter().find(|key| !off(cx, key));
            if let Some(key) = first { cx[focused] = Some(key); }
        });
    }
    if let Some(name) = name { root = root.aria_label(name); }
    if mode == Mode::Multiple { root = root.aria_multiselectable(); }
    if loading_rows.is_some() { root = root.aria_busy(loading_root); }
    if permanently_disabled {
        root = root.state(State::Disabled, |_| true);
    } else {
        root = root.focusable().tab_stop(move |cx| !all_disabled.holds(cx) && !(empty_controls && show_empty(cx)));
        if disabled { root = root.disabled(move |cx| all_disabled.holds(cx)); }
    }
    if grid {
        // The rows' controls are reached by the keys, not by Tab's own
        // order: Tab leaves the tree.
        root = root.state(State::ArrowsOnly, move |cx| !empty_controls || !show_empty(cx));
        // Rows that send focus on: Tab into the tree goes to the focused
        // row's first control (the first row's, with none focused).
        if enters {
            root = root.on(crate::rx::FocusWithin, move |cx, on| if *on {
                // A press on a row sends focus on itself.
                if crate::events::current_press().is_some() { return; }
                let Some(root) = cx[root_ref] else { return };
                if root.focused_inside().is_some() { return; }
                // The current item, or the nearest folder around it that
                // shows; else the focused row, else the first.
                let target = {
                    let _ = cx[shown];
                    let o = outline.borrow();
                    let now = current.and_then(|route| cx[route].clone()).filter(|k| o.contains(k));
                    let shown_now = now.and_then(|k| if o.is_shown(&k) { Some(k) } else { o.ancestors(&k).into_iter().rev().find(|a| o.is_shown(a)) });
                    shown_now.or_else(|| cx[focused].clone().filter(|k| o.is_shown(k))).or_else(|| o.keys().into_iter().find(|k| !off(cx, k)))
                };
                let Some(k) = target else { return };
                if cx[focused].as_ref() == Some(&k) {
                    if let Some(row) = root.active_item() && let Some(c) = super::end_control(row, true) && (!nav || c.role() == Some(Role::Link)) { c.focus(); }
                } else { steer.set(true); cx[focused] = Some(k); }
            });
        }
    }
    if let Some(z) = zone { root = z.wrap(root); }
    match (sections, section_roots, estimate, loading_rows) {
        (Some(sections), Some(positions), estimate, loader) => {
            if estimate.is_some() { root = root.size_full().scroll_y(); }
            root = root.child(section_rows(cx, rows, sections, positions, shown, loader));
        }
        (_, _, Some(estimate), Some(loader)) => {
            let source = crate::rx::virtual_list::Source::Keys(Box::new(move |cx| {
                let _ = cx[shown];
                loading_lines(&*outline.borrow(), |parent| loader(cx, parent).is_some())
            }));
            let row: crate::rx::RowFn<'b, TreeLine<K>> = Box::new(move |row| {
                let line = row.cx.untracked(row.item).clone();
                tree_line(row.cx, line, rows, Some(loader))
            });
            let window = crate::rx::virtual_list::windowed(cx, source, estimate, row);
            handle.set(Some(TreeWindow::WithLoaders(window.handle())));
            root = root.size_full().child(caps.viewport(window).size_full());
        }
        (_, _, Some(estimate), None) => {
            let source = crate::rx::virtual_list::Source::Order(Box::new(Shown { tree: outline, shown }));
            let row: crate::rx::RowFn<'b, K> = Box::new(move |row| { let k = row.cx.untracked(row.item).clone(); tree_row(row.cx, k, rows) });
            let window = crate::rx::virtual_list::windowed(cx, source, estimate, row);
            handle.set(Some(TreeWindow::Items(window.handle())));
            root = root.size_full().child(caps.viewport(window).size_full());
        }
        (_, _, None, Some(loader)) => {
            let list = crate::rx::for_each(move |cx| {
                let _ = cx[shown];
                loading_lines(&*outline.borrow(), |parent| loader(cx, parent).is_some())
            }).key(|line: &TreeLine<K>| line.clone()).row(move |row| {
                let line = row.cx.untracked(row.item).clone();
                tree_line(row.cx, line, rows, Some(loader))
            });
            root = root.child(list);
        }
        (_, _, None, None) => {
            let list = crate::rx::for_each(move |cx| { let _ = cx[shown]; outline.borrow().keys() }).key(|k: &K| k.clone()).row(move |row| {
                let k = row.cx.untracked(row.item).clone();
                tree_row(row.cx, k, rows)
            });
            root = root.child(list);
        }
    }
    if let Some(empty) = empty {
        let empty = &*cx.alloc(empty);
        root = root.child(crate::rx::show(show_empty).then(move |row| {
            let content = match empty {
                EmptyState::Message(text) => crate::rx::div().role(Role::Text).live().child(text.element()).into(),
                EmptyState::Controls(build) => crate::rx::div()
                    .inert(move |cx| all_disabled.holds(crate::rx::outer(cx)))
                    .child(build(row.cx)).into(),
            };
            if grid {
                crate::rx::div().role(Role::Row).aria_structure(Structure { level: Some(1), ..Structure::default() })
                    .inert(move |cx| zone.is_some_and(|z| z.keyboard_targets_root(crate::rx::outer(cx))))
                    .child(crate::rx::div().role(Role::GridCell).child(content)).into()
            } else { content }
        }));
    }
    root.id = id;
    caps.apply(root)
}

/// A row of the tree, for its key.
#[crate::view]
fn tree_row<'c, 'b: 'c, K: Ord + Clone + 'static>(cx: &mut Sub<'c, 'b>, key: K, r: &'b Rows<'b, K>) {
    let Rows { tree, built, section_roots, infos, which, members, open, press, on_down, toggle, this, look, zone, drag_handles, loading, controls, steer, child_focus, root_ref, focused, grid, boxes_visible, mixed, all_disabled, disabled_behavior, current, current_ancestors, confirm, row_href, selectable_rows, check, read } = *r;
    let info = move |cx: &Ctx<'b>, k: &K| cx.get(infos, k).cloned();
    let k = key.clone();
    let is_focused = move |cx: &Ctx<'c>| which.is(cx, &Some(k.clone()));
    let k = key.clone();
    let is_off = move |cx: &Ctx<'c>| all_disabled.holds(crate::rx::outer(cx)) || info(crate::rx::outer(cx), &k).is_some_and(|i| i.disabled);
    let k = key.clone();
    let o = is_off.clone();
    let is_selected = move |cx: &Ctx<'c>| selectable_rows && members.is(cx, &k) && !o(cx);
    let k = key.clone();
    let is_folder = move |cx: &Ctx<'c>| info(crate::rx::outer(cx), &k).is_some_and(|i| i.folder);
    let k = key.clone();
    let f = is_folder.clone();
    let is_open = move |cx: &Ctx<'c>| f(cx) && open.is(cx, &k);
    // Its level and place among its siblings change only as the items do.
    let k = key.clone();
    let level = move |cx: &Ctx<'c>| { let _ = crate::rx::outer(cx)[built]; tree.borrow().level(&k).unwrap_or(1) };
    let off = is_off.clone();
    let ring = crate::theme::colors().ring;
    let mut item = crate::rx::row().items_center().role(if grid { Role::Row } else { Role::TreeItem })
        // Focus stays on the tree; the focused item is announced.
        .aria_active_descendant(is_focused.clone())
        .state(State::Disabled, move |cx| all_disabled.holds(crate::rx::outer(cx)) || (disabled_behavior == DisabledBehavior::All && off(cx)))
        .look(&look.interactions())
        .when(State::group(FocusGroup::Tree, State::FocusVisible) & State::ActiveDescendant, move |s| s.outline(2.0, ring).outline_offset(-2.0));
    if selectable_rows { item = item.state(State::Selected, is_selected.clone()); }
    if let Some(url) = row_href.and_then(|href| href(&key)) { item = item.href(url.as_str()); }
    let l = level.clone();
    item = item.aria_structure_with(move |cx| Structure { level: Some(l(cx)), ..Structure::default() });
    let k = key.clone();
    item = item.aria_set_position_with(move |cx| {
        let cx = crate::rx::outer(cx);
        let _ = cx[built];
        section_roots.and_then(|roots| cx[roots].get(&k).map(|p| p.sibling_position))
            .or_else(|| tree.borrow().position(&k))
    });
    // Only a folder says whether it is open.
    if info(crate::rx::outer(cx), &key).is_some_and(|i| i.folder) { item = item.state(State::Expanded, is_open.clone()); }
    // A folder whose items are loading is busy.
    if let Some(f) = loading { let k = key.clone(); item = item.aria_busy(move |cx| f(crate::rx::outer(cx), &k)); }
    let me = cx.node_ref();
    item = item.node_ref(me);
    if let Some(z) = zone {
        item = z.row(cx, item.inert(move |cx| z.keyboard_targets_root(crate::rx::outer(cx))), key.clone(), me);
        let k = key.clone();
        item = item.aria_description_with(move |cx| z.hint(crate::rx::outer(cx), &k).unwrap_or_default());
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
    item = item.on(crate::rx::Click, move |cx, event| {
        // A click on a control in the row is the control's.
        if cx[me].and_then(|r| r.focused_inside()).is_some() { return; }
        let (k, m) = (k.clone(), event.modifiers);
        crate::rx::enter(cx, this, move |cx| press(cx, k, m, false));
        if child_focus && let Some(el) = cx[me] && let Some(c) = super::end_control(el, true) && (current.is_none() || c.role() == Some(Role::Link)) { c.focus(); }
    });
    if on_down {
        let k = key.clone();
        item = item.on(crate::rx::MouseDown(crate::events::MouseButton::Left), move |cx, event| {
            if zone.is_some_and(|zone| zone.draggable(crate::rx::outer(cx), &k)) { return; }
            // A finger's press selects as it lifts; one on a control is the
            // control's.
            if !super::DownPress::<K>::selects_down() || cx[me].and_then(|r| r.focused_inside()).is_some() { return; }
            let (k, m) = (k.clone(), event.modifiers);
            crate::rx::enter(cx, this, move |cx| press(cx, k, m, true));
        });
    }
    if grid || info(crate::rx::outer(cx), &key).is_some_and(|i| i.name.is_some()) {
        // Named by its name (or label) and its detail, not its controls'
        // names.
        let k = key.clone();
        item = item.aria_label_with(move |cx| match info(crate::rx::outer(cx), &k) {
            Some(i) => {
                let name = i.name.unwrap_or(i.label);
                match i.detail { Some(d) => name.followed_by(&d), None => name }
            }
            None => Text::default(),
        });
    }
    if grid {
        // Focus going into a control of the row: the row is where focus is.
        let k = key.clone();
        item = item.on(crate::rx::FocusWithin, move |cx, on| if *on {
            let k = k.clone();
            crate::rx::enter(cx, this, move |cx| if cx[focused].as_ref() != Some(&k) { cx[focused] = Some(k); });
        });
        // A key brought focus here from a control, or toward one: into
        // this row's controls, or back to the tree.
        let f = is_focused.clone();
        cx.effect(move |cx| f(cx) && cx[me].is_some(), move |cx, now| {
            if !now { return; }
            let Some(el) = cx[me] else { return };
            if section_roots.is_some() && crate::rx::outer(cx)[root_ref]
                .is_some_and(|root| root.is_focused() || root.focused_inside().is_some()) {
                crate::graph::with(|graph| graph.after_layout(crate::graph::AfterLayout::Reveal(el.0)));
            }
            if !steer.replace(false) { return; }
            if child_focus && let Some(c) = super::end_control(el, true) && (current.is_none() || c.role() == Some(Role::Link)) { c.focus(); return; }
            if let Some(root) = crate::rx::outer(cx)[root_ref] && root.focused_inside().is_some() { root.focus(); }
        });
    }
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
    let mut label = div().truncate().min_w_0().child(crate::rx::text(move |cx| info(crate::rx::outer(cx), &k).map(|i| i.label).unwrap_or_default()));
    if let Some(current) = current && info(crate::rx::outer(cx), &key).is_some_and(|i| i.link) {
        // A navigation tree's link: it runs the item's confirm, and says
        // whether it is the current page.
        let (k1, k2, k3) = (key.clone(), key.clone(), key.clone());
        let o = is_off.clone();
        label = label.role(Role::Link).focusable().look(&kit::<crate::looks::Link>(&()))
            .aria_label_with(move |cx| info(crate::rx::outer(cx), &k3).map(|i| i.label).unwrap_or_default())
            .state(State::Current, move |cx| current.is(cx, &Some(k1.clone())))
            .state(State::Disabled, move |cx| o(cx))
            .on(crate::rx::Click, move |cx, event| {
                event.stop_propagation();
                let k = k2.clone();
                if let Some(f) = confirm { crate::rx::enter(cx, this, move |cx| if !all_disabled.holds(cx) && !info(cx, &k).is_some_and(|i| i.disabled) { f(cx, &k) }); }
            });
    }
    if let Some(label) = drag_handles
        && let Some(handle) = crate::rx::drag::RowStates::new(zone, key.clone()).drag_handle(label(&key)) {
        item = item.child(handle.flex_shrink_0());
    }
    item = item.child(chevron)
        .child(icon)
        .child(label.flex_1())
        .child(detail)
        .child(crate::rx::show({ let key = key.clone(); move |cx| { let k = key.clone(); loading.is_some_and(|f| f(crate::rx::outer(cx), &k)) } }).then(|_| div().pl_2().flex_shrink_0().child(super::spinner()).into()));
    if let Some(f) = controls {
        let route = TreeNavigationState { key: key.clone(), current, ancestors: current_ancestors };
        item = item.child(crate::rx::row().items_center().gap_1().pl_2().flex_shrink_0().child(f(cx, route)));
    }
    if let Some(check) = check {
        let (k1, k2) = (key.clone(), key.clone());
        let mine = super::Checkbox::new(Binding::split(move |cx| read(crate::rx::outer(cx)).has(&k1, |_| true), move |cx, _| {
            let k = k2.clone();
            crate::rx::enter(cx, this, move |cx| check(cx, k));
        })).accessibility_label(crate::strings::KitMessage::SelectRow);
        let mine = if let Some(mixed) = mixed {
            let key = key.clone();
            mine.indeterminate(move |cx| mixed(crate::rx::outer(cx), &key))
        } else { mine };
        let mut slot = div().pl_2().flex_shrink_0().on(crate::rx::MouseDown(crate::events::MouseButton::Left), |_, event| event.stop_propagation()).child(mine);
        if let Some(visible) = boxes_visible {
            slot = slot.style_with(move |cx, s| if visible.holds(crate::rx::outer(cx)) { s } else { s.hidden() });
        }
        item = item.child(slot);
    }
    if grid && let Some(zone) = zone { zone.wrap_row_indicators(item, key) } else { item }
}

/// Rows that are rendered without adding progress indicators to the outline.
#[derive(Clone, Ord, PartialOrd, Eq, PartialEq)]
enum TreeLine<K> {
    Item(K),
    Loader(Option<K>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct SectionPosition {
    section: usize,
    sibling_position: (usize, usize),
}

struct TreeDropFlow<'a, K> {
    tree: &'a TreeOutline<K>,
    roots: Option<&'a BTreeMap<K, SectionPosition>>,
}

impl<K: Ord + Clone> collection::Flow<K> for TreeDropFlow<'_, K> {
    fn first(&self) -> Option<K> { self.tree.first().cloned() }
    fn last(&self) -> Option<K> { self.tree.last().cloned() }
    fn next(&self, key: &K) -> Option<K> { self.tree.next(key).cloned() }
    fn all_keys(&self) -> Vec<K> { self.tree.all_keys() }
    fn focus_after_insert(&self, key: &K) -> K {
        core::iter::successors(Some(key), |key| self.tree.parent(key))
            .find(|key| self.tree.is_shown(key)).unwrap_or(key).clone()
    }
    fn prev(&self, key: &K) -> Option<K> { self.tree.prev(key).cloned() }
    fn depth(&self, key: &K) -> usize { self.tree.level(key).unwrap_or(1).saturating_sub(1) }
    fn parent(&self, key: &K) -> Option<K> { self.tree.parent(key).cloned() }
    fn same_section(&self, a: &K, b: &K) -> Option<bool> {
        let roots = self.roots?;
        let a = roots.get(self.tree.branch_root(a)?)?;
        let b = roots.get(self.tree.branch_root(b)?)?;
        Some(a.section == b.section)
    }
}

fn section_rows<'b, K: Ord + Clone + 'static>(
    cx: &mut Ui<'b>, rows: &'b Rows<'b, K>,
    sections: crate::rx::Derived<'b, Vec<TreeSection<K>>>,
    positions: crate::rx::Derived<'b, BTreeMap<K, SectionPosition>>,
    shown: crate::rx::Derived<'b, u64>, loader: Option<&'b LoadingRows<'b, K>>,
) -> crate::rx::Element<'b> {
    let lines = cx.derive(move |cx| {
        let _ = cx[shown];
        let tree = rows.tree.borrow();
        let mut groups = alloc::vec![Vec::new(); cx[sections].len()];
        let mut section = None;
        for line in loading_lines(&tree, |key| key.is_some() && loader.is_some_and(|load| load(cx, key).is_some())) {
            if let TreeLine::Item(key) = &line && let Some(position) = cx[positions].get(key) {
                section = Some(position.section);
            }
            if let Some(section) = section { groups[section].push(line); }
        }
        groups
    });
    let groups = crate::rx::for_each(move |cx| {
        cx[sections].iter().enumerate().map(|(index, group)| (index, group.heading)).collect::<Vec<_>>()
    }).key(|key: &(usize, bool)| *key).row(move |group| {
        let (section, headed) = *group.cx.untracked(group.item);
        let label = move |cx: &Ctx<'b>| cx[sections].get(section).map(|group| group.label.clone()).unwrap_or_default();
        let mut column = crate::rx::column().role(Role::RowGroup);
        if headed {
            let heading = group.cx.node_ref();
            column = column.aria_labelled_by_ref(heading).child(crate::rx::row().role(Role::Row)
                .child(div().role(Role::RowHeader).node_ref(heading)
                    .aria_structure(Structure { col_index: Some(1), ..Structure::default() })
                    .px_2().py_1p5().text_xs().font_medium().text_color(crate::theme::colors().muted_foreground)
                    .child(crate::rx::text(move |cx| label(crate::rx::outer(cx))))));
        } else {
            column = column.aria_label_with(move |cx| label(crate::rx::outer(cx)));
        }
        let rows_in_group = crate::rx::for_each(move |cx| crate::rx::outer(cx)[lines].get(section).cloned().unwrap_or_default())
            .key(|line: &TreeLine<K>| line.clone()).row(move |row| {
                let line = row.cx.untracked(row.item).clone();
                tree_line(row.cx.nested(), line, rows, loader)
            });
        column.child(rows_in_group).into()
    });
    let mut body = crate::rx::column().child(groups);
    if let Some(load) = loader {
        body = body.child(crate::rx::show(move |cx| load(cx, None).is_some()).then(move |row| {
            tree_line(row.cx, TreeLine::Loader(None), rows, loader)
        }));
    }
    body
}

fn loading_lines<K: Ord + Clone>(tree: &TreeOutline<K>, mut loading: impl FnMut(Option<&K>) -> bool) -> Vec<TreeLine<K>> {
    let mut lines = Vec::with_capacity(tree.len());
    let mut pending: Vec<(usize, K)> = Vec::new();
    for key in tree.keys() {
        let depth = tree.level(&key).unwrap_or(1);
        while pending.last().is_some_and(|(parent_depth, _)| *parent_depth >= depth) {
            let (_, parent) = pending.pop().expect("a branch is pending");
            lines.push(TreeLine::Loader(Some(parent)));
        }
        if tree.expanded().contains(&key) && loading(Some(&key)) {
            pending.push((depth, key.clone()));
        }
        lines.push(TreeLine::Item(key));
    }
    lines.extend(pending.into_iter().rev().map(|(_, parent)| TreeLine::Loader(Some(parent))));
    if loading(None) { lines.push(TreeLine::Loader(None)); }
    lines
}

fn tree_line<'c, 'b: 'c, K: Ord + Clone + 'static>(cx: &mut Sub<'c, 'b>, line: TreeLine<K>, rows: &'b Rows<'b, K>, loader: Option<&'b LoadingRows<'b, K>>) -> View<'c> {
    let parent = match line {
        TreeLine::Item(key) => return tree_row(cx, key, rows),
        TreeLine::Loader(parent) => parent,
    };
    let Some(loader) = loader else { return View::empty(); };
    let depth = {
        let parent = parent.clone();
        move |cx: &Ctx<'c>| {
            let _ = crate::rx::outer(cx)[rows.built];
            parent.as_ref().and_then(|k| rows.tree.borrow().level(k)).unwrap_or(0) + 1
        }
    };
    let message = move |cx: &Ctx<'c>| loader(crate::rx::outer(cx), parent.as_ref()).unwrap_or_default();
    let level = depth.clone();
    crate::rx::row().role(Role::Row).aria_label_with(message.clone())
        .aria_structure_with(move |cx| Structure { level: Some(level(cx)), ..Structure::default() })
        .style_with(move |cx, s| s.pl(crate::style::px(8.0 + 20.0 * (depth(cx) - 1) as f32)))
        .child(crate::rx::row().role(Role::GridCell).items_center().gap_2().py_1p5()
            .aria_structure(Structure { col_index: Some(1), ..Structure::default() })
            .child(super::spinner().role(Role::ProgressBar).aria_label_with(message.clone()))
            .child(crate::rx::text(message)))
        .into()
}

enum TreeWindow<'b, K: 'static> {
    Items(crate::rx::ListHandle<'b, K>),
    WithLoaders(crate::rx::ListHandle<'b, TreeLine<K>>),
}

impl<K> Copy for TreeWindow<'_, K> {}
impl<K> Clone for TreeWindow<'_, K> {
    fn clone(&self) -> Self { *self }
}

impl<'b, K: Ord + Clone + 'static> TreeWindow<'b, K> {
    fn scroll_to(self, cx: &mut Ctx<'b>, key: &K, align: crate::rx::Align) -> bool {
        match self {
            Self::Items(list) => list.scroll_to(cx, key, align),
            Self::WithLoaders(list) => list.scroll_to(cx, &TreeLine::Item(key.clone()), align),
        }
    }

    fn scroll_by(self, cx: &mut Ctx<'b>, dy: f32) -> bool {
        match self {
            Self::Items(list) => list.scroll_by(cx, dy),
            Self::WithLoaders(list) => list.scroll_by(cx, dy),
        }
    }
}

/// What a windowed tree shows, as its window reads it: the outline's
/// rows, and their splices as folders open and close.
pub(super) struct Shown<'b, K: 'static> {
    pub(super) tree: &'b RefCell<TreeOutline<K>>,
    pub(super) shown: crate::rx::Derived<'b, u64>,
}

impl<'b, K: Ord + Clone + 'static> craft_planes::host::Order<K, crate::rx::Brand<'b>> for Shown<'b, K> {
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
    handle: TreeWindow<'b, K>,
    cx: &'x Ctx<'b>,
}

impl<K: Ord + Clone + 'static> collection::Extents<K> for Extents<'_, '_, K> {
    fn extent(&self, key: &K) -> Option<(f32, f32)> {
        match self.handle {
            TreeWindow::Items(list) => list.extent(self.cx, key),
            TreeWindow::WithLoaders(list) => list.extent(self.cx, &TreeLine::Item(key.clone())),
        }
    }
    fn viewport(&self) -> f32 {
        match self.handle {
            TreeWindow::Items(list) => list.viewport_height(self.cx),
            TreeWindow::WithLoaders(list) => list.viewport_height(self.cx),
        }
    }
    fn content(&self) -> f32 {
        match self.handle {
            TreeWindow::Items(list) => list.content_height(self.cx),
            TreeWindow::WithLoaders(list) => list.content_height(self.cx),
        }
    }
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
