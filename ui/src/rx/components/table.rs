//! A table on the collection core (`docs/design/COLLECTIONS.md` §8 Phase
//! 5), with React Aria's grid and table semantics: focus on rows, cells
//! and column headers, moved by a [`GridDelegate`] through
//! [`collection::on_key`]; a selection by [`SelectionLogic`]'s rules,
//! with a column of checkboxes; sortable headers that say how they sort
//! (`aria-sort`); every row and cell saying where it stands among all
//! (`aria-rowindex`, `aria-colindex`, the table's `aria-rowcount`), a
//! windowed table showing a few. Each row asks whether it is selected or
//! focused through `which` and `members`, so a change runs the rules of
//! the rows whose answer flips, and the rows follow their source's order
//! per changed entry while no column sorts them.

use super::{Binding, Bound, Ctx, Disable, IntoBinding, SelectionBinding, SelectionControl, ReadSelection, SelectionValue, Ui, View, WriteSelection, div};
use crate::style::{StyleRefinement, Styled};
use crate::rx::{Entry, Order, Shown, Splice};
use crate::a11y::{Role, State, Structure};
use crate::events::{Key, PointerEvent};
use crate::rx::collection::{self, Behavior, DisabledBehavior, Escape, FocusMode, GridDelegate, GridKey, GridOrder, ItemPress, KeyOptions, KeyState, Mode, OrderOf, Paging, Picked, Pointer, Press, SelectionLogic, Typeahead};
use crate::rx::Text;
use crate::style::Align;
#[allow(unused_imports)]
use crate::alloc_prelude::*;
#[allow(unused_imports)]
use craft_planes::host::Order as _;
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;
use core::cell::RefCell;
use core::ops::Range;
use crate::rx::Keyed;
use super::grid::{ColumnLayout, ColumnPin, GridEdit, Horizontal};
use alloc::string::String;

/// A row's height (`h_10`): the windowed body's estimate, exact unless a
/// wrapping column's cell takes more lines.
const ROW: f32 = 40.0;
/// The checkbox column's width.
const CHECK: f32 = 40.0;

/// Which way a column sorts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SortOrder {
    /// Smallest first.
    Ascending,
    /// Largest first.
    Descending,
}

/// The next sort of a column pressed while it sorts `now`: up, down, none.
pub(crate) fn next_sort(now: Option<SortOrder>) -> Option<SortOrder> {
    match now { None => Some(SortOrder::Ascending), Some(SortOrder::Ascending) => Some(SortOrder::Descending), Some(SortOrder::Descending) => None }
}

/// What a row's cells may ask of it as they show: whether it is selected,
/// focused or disabled (React Aria's render props for a row), each read
/// per row, so a change runs the cells of the rows whose answer flips.
pub struct RowState<'b, K: 'static> {
    row: crate::rx::drag::RowStates<'b, K>,
    this: crate::rx::Owner<'b>,
    advance: &'b dyn Fn(&mut Ui<'b>, bool),
    selection: craft_planes::Members<K, Picked<K>, crate::rx::Brand<'b>>,
    cursor: crate::rx::Which<'b, Option<K>>,
    off: &'b dyn Fn(&Ctx<'b>, &K) -> bool,
}

impl<K: Clone> Clone for RowState<'_, K> {
    fn clone(&self) -> Self { RowState { row: self.row.clone(), ..*self } }
}

impl<'b, K: Ord + Clone + 'static> RowState<'b, K> {
    /// The row's key.
    pub fn key(&self) -> &K { self.row.key() }
    /// Whether the row is selected.
    pub fn is_selected<'c>(&self, cx: &Ctx<'c>) -> bool where 'b: 'c { self.selection.is(cx, self.key()) && !self.is_disabled(cx) }
    /// Whether focus is on the row (or one of its cells).
    pub fn is_focused<'c>(&self, cx: &Ctx<'c>) -> bool where 'b: 'c { self.cursor.is(cx, &Some(self.key().clone())) }
    /// Whether the row is disabled.
    pub fn is_disabled<'c>(&self, cx: &Ctx<'c>) -> bool where 'b: 'c { (self.off)(crate::rx::outer(cx), self.key()) }
    /// A named grip for this row. Add it to a cell built with
    /// [`Columns::view_with_row`]. The grip receives clicks and can be
    /// the only place on the row that starts a pointer drag.
    pub fn drag_handle<'c>(&self, label: impl Into<Text>) -> Option<crate::rx::Element<'c>> where 'b: 'c {
        self.row.drag_handle(label)
    }
}

/// What [`Columns::cell`] hands a cell as it is built, in one argument.
///
/// (One, as [`Row`](crate::rx::Row): a closure taking the context and the
/// entry separately loses the implied bound that the table's scope outlives
/// the row's once the cell captures a cell of that scope, and rustc then
/// asks for `'b: 'static`.)
pub struct TableCell<'a, 'c, 'b, K: Ord + Clone + 'static, V: 'static> {
    /// The row's scope, for building the cell's view.
    pub cx: &'a mut crate::rx::Sub<'c, 'b>,
    /// The row's entry: `cx[entry]` reads its value, following it, and
    /// `entry.key()` is its key.
    pub entry: &'c Entry<'b, K, V>,
    /// Whether the row is selected, focused or disabled.
    pub row: &'c RowState<'b, K>,
}

/// A text cell: given the collection and a row's key, its words (read in
/// a rule, following what the column reads of that entry).
type CellText<'b, K, V> = Box<dyn Fn(&Ctx<'b>, Keyed<'b, K, V>, &K) -> Text + 'b>;
type CellView<'b, K, V> = Box<dyn for<'c> Fn(&mut crate::rx::Sub<'c, 'b>, &'c Entry<'b, K, V>, &'c RowState<'b, K>) -> View<'c> + 'b>;
/// How two rows compare (by key: a field column compares its field).
type Sorter<'b, K, V> = Box<dyn Fn(&Ctx<'b>, Keyed<'b, K, V>, &K, &K) -> core::cmp::Ordering + 'b>;
type SpanByKey<'b, K> = Box<dyn Fn(&K) -> usize + 'b>;
type RowHref<'b, K> = dyn Fn(&K) -> Option<crate::url::Url<'static>> + 'b;
type Hierarchy<'b, K> = Box<dyn Fn(&Ctx<'b>) -> Vec<(K, Option<K>)> + 'b>;

/// The hierarchy and expansion of a tree table, ordered parent before child.
pub struct TableTree<'b, K: 'static> {
    column: usize,
    hierarchy: Hierarchy<'b, K>,
    expanded: Binding<'b, BTreeSet<K>>,
}

impl<'b, K: Ord + 'static> TableTree<'b, K> {
    /// `column` is the zero-based tree column. `rows` supplies each row key
    /// and its parent, with `None` for the top level, in preorder.
    pub fn new(column: usize, rows: impl Fn(&Ctx<'b>) -> Vec<(K, Option<K>)> + 'b) -> Self {
        Self { column, hierarchy: Box::new(rows), expanded: Binding::own(BTreeSet::new()) }
    }

    /// Starts with these branches open.
    pub fn default_expanded(mut self, keys: impl IntoIterator<Item = K>) -> Self {
        self.expanded = Binding::own(keys.into_iter().collect());
        self
    }

    /// Keeps the open branches in the app's binding.
    pub fn expanded(mut self, keys: impl IntoBinding<'b, BTreeSet<K>>) -> Self {
        self.expanded = keys.into_binding();
        self
    }

    /// Observes expansion changes requested by the tree table.
    pub fn on_expanded_change(mut self, f: impl Fn(&mut Ui<'b>, &BTreeSet<K>) + 'b) -> Self {
        self.expanded = self.expanded.on_change(f);
        self
    }
}

/// A column of a [`Table`] of `V`s keyed by `K`, made in
/// [`Table::column`] from [`Columns`].
pub struct Column<'b, K: 'static, V: 'static> {
    name: Text,
    id: Option<String>,
    editable: bool,
    text: Option<CellText<'b, K, V>>,
    view: Option<CellView<'b, K, V>>,
    sort: Option<Sorter<'b, K, V>>,
    /// The order a field column sorts by, once it is `sortable`.
    natural: Option<Sorter<'b, K, V>>,
    width: f32,
    min: f32,
    max: f32,
    /// Its share of the table's width left over (none: just its width).
    grow: f32,
    align: Align,
    /// Its text wraps onto more lines rather than being cut off.
    wrap: bool,
    span: Option<SpanByKey<'b, K>>,
    row_header: bool,
    /// Whether focus coming to one of its cells goes on to the cell's
    /// first control (by default, unless Tab reaches the controls).
    children: Option<bool>,
    /// Up and Down from a control in its cells move between rows even when
    /// Tab reaches the controls.
    arrows: bool,
}

struct CellEditor<'b, V> {
    read: Box<dyn Fn(&V) -> String + 'b>,
    write: Box<dyn Fn(&mut V, String) + 'b>,
    edit: GridEdit<'b>,
    name: Text,
}

impl<'b, V: 'static> CellEditor<'b, V> {
    fn cell<'c, K: Ord + Clone + 'static>(self: &alloc::rc::Rc<Self>, entry: &'c Entry<'b, K, V>, row: &'c RowState<'b, K>) -> View<'c> where 'b: 'c {
        let (get, set, check) = (self.clone(), self.clone(), self.clone());
        let value = Binding::split(move |cx| (get.read)(&cx[entry]), move |cx, value| {
            if !row.is_disabled(cx) { (set.write)(&mut cx[entry], value); }
        });
        let mut editor = super::Editable::new(value, self.name.clone(), self.edit.save.clone(), self.edit.cancel.clone());
        if let Some(display) = self.edit.display.clone() {
            editor = editor.display_with(move |value| display(value));
        }
        editor.validate(move |draft| (check.edit.validate)(draft))
            .disabled(move |cx| row.is_disabled(cx))
            .on_tab(move |cx, back| { crate::rx::enter(cx, row.this, move |cx| (row.advance)(cx, back)); })
            .isolate_presses().w_full().into()
    }
}

/// What [`Table::column`] makes a column from: it knows the table's row
/// types, so a cell's closure needs no annotation.
pub struct Columns<'b, K, V>(core::marker::PhantomData<(&'b (), fn() -> (K, V))>);

impl<'b, K: Ord + Clone + 'static, V: 'static> Columns<'b, K, V> {
    fn column(name: Text, text: Option<CellText<'b, K, V>>, view: Option<CellView<'b, K, V>>, natural: Option<Sorter<'b, K, V>>) -> Column<'b, K, V> {
        Column { name, id: None, editable: false, text, view, sort: None, natural, width: 160.0, min: 40.0, max: f32::INFINITY, grow: 0.0, align: Align::Start, wrap: false, span: None, row_header: false, children: None, arrows: false }
    }
    /// A column named `name` whose cells are `text` of each row's value
    /// (`|_, issue| Text::data(issue.title.clone())`): a cell follows its
    /// whole entry, and runs again for an edit of any of its fields.
    pub fn text<L: Into<Text>>(self, name: impl Into<Text>, text: impl Fn(&Ctx<'b>, &V) -> L + 'b) -> Column<'b, K, V> {
        Self::column(name.into(), Some(Box::new(move |cx, rows, key| match cx.get(rows, key) { Some(v) => text(cx, v).into(), None => Text::default() })), None, None)
    }
    /// Text edited with the shared [`super::Editable`] control. Enter starts
    /// or commits an edit. Escape cancels, and Tab commits and moves to the
    /// next editor, across row boundaries. Disabled rows cannot be edited.
    pub fn editable(
        self, name: impl Into<Text>, edit: GridEdit<'b>,
        read: impl Fn(&V) -> String + 'b, write: impl Fn(&mut V, String) + 'b,
    ) -> Column<'b, K, V> {
        let name = name.into();
        let editor = alloc::rc::Rc::new(CellEditor {
            read: Box::new(read), write: Box::new(write), edit, name: name.clone(),
        });
        let mut column = self.view_with_row(name, move |_, entry, row| editor.cell(entry, row));
        column.editable = true;
        column.children = Some(true);
        column
    }

    /// A column named `name` whose cells are views that can use the page's
    /// state as well as the row's: a button that removes the row, a switch
    /// bound to a cell beside the table. Each is built once.
    ///
    /// ```
    /// use craft_ui::{prelude::*, rx::components::*};
    /// #[messages] enum Msg { #[text("Name")] Name, #[text("Remove")] Remove, #[text("People")] People }
    ///
    /// #[view]
    /// fn people(cx: &mut Ui) {
    ///     let people = cx.keyed::<u32, &str>();
    ///     cx.insert(people, 1, "Ana");
    ///     cx.insert(people, 2, "Ben");
    ///     let removed = cx.input(None::<u32>);
    ///     Table::new(people).label(Msg::People)
    ///         .column(|c| c.text(Msg::Name, |_, name| Text::data(*name)))
    ///         .column(move |c| c.cell(Msg::Remove, move |TableCell { entry, .. }| {
    ///             let id = *entry.key();
    ///             Button::new(Msg::Remove).on_press(move |cx| {
    ///                 cx.remove(people, &id);
    ///                 cx[removed] = Some(id);
    ///             }).into()
    ///         }).width(px(100.0)))
    /// }
    ///
    /// let mut app = Harness::rx(400.0, 200.0, people);
    /// app.click(Role::Button.named(Msg::Remove));
    /// assert!(!app.exists("Ana") && app.exists("Ben"));
    /// ```
    pub fn cell(self, name: impl Into<Text>, view: impl for<'a, 'c> Fn(TableCell<'a, 'c, 'b, K, V>) -> View<'c> + 'b) -> Column<'b, K, V> {
        Self::column(name.into(), None, Some(Box::new(move |cx, entry, row| view(TableCell { cx, entry, row }))), None)
    }
    /// A column named `name` whose cells are views of each row (a badge,
    /// a button), built once from its entry: `cx[entry]` reads the row's
    /// value, following it. A view that captures the page's own cells needs
    /// [`cell`](Self::cell).
    pub fn view(self, name: impl Into<Text>, view: impl for<'c> Fn(&mut crate::rx::Sub<'c, 'b>, &'c Entry<'b, K, V>) -> View<'c> + 'b) -> Column<'b, K, V> {
        Self::column(name.into(), None, Some(Box::new(move |cx, entry, _| view(cx, entry))), None)
    }
    /// A column of views that read their row's state too
    /// ([`RowState`]: selected, focused, disabled), as React Aria's
    /// render props: a mark on the selected rows.
    pub fn view_with_row(self, name: impl Into<Text>, view: impl for<'c> Fn(&mut crate::rx::Sub<'c, 'b>, &'c Entry<'b, K, V>, &'c RowState<'b, K>) -> View<'c> + 'b) -> Column<'b, K, V> {
        Self::column(name.into(), None, Some(Box::new(view)), None)
    }
}

impl<'b, K: Ord + Clone + 'static, V: craft_planes::Model + 'static> Columns<'b, K, V> {
    /// A column named `name` showing one field of a model row
    /// (`|issue| issue.title`, any [`ItemText`](crate::rx::ItemText)): a
    /// cell follows that field alone, and `sortable()` sorts by it.
    pub fn field<T: crate::rx::ItemText + Ord + 'static>(self, name: impl Into<Text>, field: impl Fn(V::Cells<V, crate::rx::Brand<'b>>) -> craft_planes::Field<V, T, crate::rx::Brand<'b>> + 'b) -> Column<'b, K, V> {
        // Shared by the cell and the sort.
        let field = alloc::rc::Rc::new(field);
        let sort_field = field.clone();
        Self::column(name.into(),
            Some(Box::new(move |cx, rows, key| cx[field(cx.cells_of(rows, key))].item_text())),
            None,
            Some(Box::new(move |cx, rows, a, b| cx[sort_field(cx.cells_of(rows, a))].cmp(&cx[sort_field(cx.cells_of(rows, b))]))))
    }
}

impl<'b, K: Ord + Clone + 'static, V: 'static> Column<'b, K, V> {
    /// A stable, unique, non-localized ID for [`Table::column_layout`].
    pub fn key(mut self, id: impl Into<String>) -> Self { self.id = Some(id.into()); self }
    /// Sortable, rows ordered by `by`.
    pub fn sort_by(mut self, by: impl Fn(&V, &V) -> core::cmp::Ordering + 'b) -> Self {
        self.sort = Some(Box::new(move |cx, rows, a, b| match (cx.get(rows, a), cx.get(rows, b)) { (Some(a), Some(b)) => by(a, b), _ => core::cmp::Ordering::Equal }));
        self
    }
    /// Sortable by the key `by` gives a row.
    pub fn sort_by_key<S: Ord>(self, by: impl Fn(&V) -> S + 'b) -> Self { self.sort_by(move |a, b| by(a).cmp(&by(b))) }
    /// Sortable by what it shows: a field column by its field.
    pub fn sortable(mut self) -> Self { self.sort = self.natural.take(); self }
    /// Its starting width.
    pub fn width(mut self, width: crate::style::Px) -> Self { self.width = width.0; self }
    /// The widths a drag may give it (its starting width stays as given).
    /// A column heading's F2 key enters the bounded resize control.
    pub fn width_range(mut self, min: crate::style::Px, max: crate::style::Px) -> Self { self.min = min.0; self.max = max.0.max(min.0); self }
    /// Takes a `share` of the width the table has over its columns' (its
    /// width the least it takes): `flex(1.0)` on a title column fills the
    /// row.
    pub fn flex(mut self, share: f32) -> Self { self.grow = share.max(0.0); self }
    /// Where its cells' content sits across it (`Align::End` for
    /// numbers); at its start by default.
    pub fn align(mut self, align: Align) -> Self { self.align = align; self }
    /// Its text cells wrap onto as many lines as they need, within the
    /// column's width, rather than keeping to one line cut off with an
    /// ellipsis; a row grows to its tallest cell.
    pub fn wrap(mut self) -> Self { self.wrap = true; self }
    /// The logical columns covered by this cell, by row key. Covered
    /// columns do not render a separate cell. The span stays within the row.
    pub fn span_columns(mut self, span: impl Fn(&K) -> usize + 'b) -> Self { self.span = Some(Box::new(span)); self }
    /// Its cells are row headers.
    pub fn row_header(mut self) -> Self { self.row_header = true; self }
    /// Whether focus coming to one of its cells goes on into the cell's
    /// first control (`true`, React Aria's `focusMode="child"`) or stays
    /// on the cell until Right or Tab enters it (`false`, `"cell"`). By
    /// default it goes on, unless Tab reaches the controls
    /// ([`Table::tab_keys`]).
    pub fn focus_children(mut self, on: bool) -> Self { self.children = Some(on); self }
    /// With [`Table::tab_keys`], Up and Down from a control in its cells
    /// still move between rows (React Aria's `allowsArrowNavigation`).
    pub fn arrows_from_controls(mut self) -> Self { self.arrows = true; self }
}

/// A table.
///
/// Rows of data in columns, after the kit's `Table` and `DataTable` and
/// React Aria's `Table`: a header that stays while the rows scroll under
/// it, columns that sort (a press on a sortable heading, or Enter on it,
/// sorts up, then down, then back), widths a drag on a heading's edge
/// changes within the column's bounds. A cell keeps to one line unless
/// its column wraps ([`Column::wrap`]). Columns that are together wider
/// than the table scroll sideways, the heading and footer with the rows.
///
/// Focus is the table's, and moves as React Aria's grid moves it: Up and
/// Down between rows, Right and Left into a row's cells and along them
/// (the other way round right to left, [`rtl`](Self::rtl)), Home and End
/// to the row's first and last cell or with Ctrl to the first and last
/// row, Page Up and Down a page, typing to the row whose first text
/// column starts with what was typed, and Up from the first row to the
/// sortable headings. With [`FocusMode::Cell`] focus stays on cells.
///
/// Its rows are a collection's entries, all or a selection of them
/// (`Table::new(issues)`, `Table::new(cx.filter(issues, ..))`), keyed as
/// the collection is: a sort moves them, a cell is built once per row and
/// follows its own entry alone (an edit redraws that row's cells, not the
/// table). While no column sorts, a selection's rows follow it per
/// changed entry.
///
/// By default one row is selected, and it is the one focused
/// ([`selected`](Self::selected)): a click selects it, the arrows move it,
/// Enter runs the table's action on it. With [`checked`](Self::checked) a
/// column of checkboxes leads and any number of rows are selected, by
/// React Aria's rules: a click or Space toggles a row, Shift extends from
/// the row last toggled, Ctrl or Cmd+A selects every row, Escape clears,
/// and the heading's checkbox selects all or none (some is shown as
/// mixed). [`selection`](Self::selection) selects so without the
/// checkboxes. With no rows, it says so ([`Table::empty`]).
pub struct Table<'b, K: 'static, V: 'static> {
    caps: crate::rx::Capabilities<'b>,
    collection: Keyed<'b, K, V>,
    /// The keys shown, in the source's order.
    keys: Box<dyn Fn(&Ctx<'b>) -> Vec<K> + 'b>,
    /// The source's order kept per changed entry, when it keeps one.
    order: Option<Box<dyn Order<'b, K> + 'b>>,
    bodies: Vec<TableRows<'b, K>>,
    footer: Option<TableRows<'b, K>>,
    columns: Vec<Column<'b, K, V>>,
    layout: Option<ColumnLayout>,
    width_change: Option<Box<dyn Fn(&mut Ui<'b>, &str, f32) + 'b>>,
    selected: Option<Binding<'b, Option<K>>>,
    sort: Option<Binding<'b, Option<(usize, SortOrder)>>>,
    on_activate: Option<Box<dyn Fn(&mut Ui<'b>, &K) + 'b>>,
    row_href: Option<Box<RowHref<'b, K>>>,
    on_row_click: Option<Box<dyn Fn(&mut Ui<'b>, &K) + 'b>>,
    checks: bool,
    selection: SelectionBinding<'b, K>,
    disabled: Option<Box<dyn Fn(&Ctx<'b>, &K) -> bool + 'b>>,
    focus_mode: FocusMode,
    escape: Option<Escape>,
    rtl: Option<bool>,
    typeahead: bool,
    query: Option<Binding<'b, String>>,
    search_text: Option<CellText<'b, K, V>>,
    row_label: Option<CellText<'b, K, V>>,
    tree: Option<TableTree<'b, K>>,
    page: Option<usize>,
    mac: Option<bool>,
    empty: Option<Text>,
    name: Option<Text>,
    id: Option<crate::name::NameId>,
    dnd: Option<crate::rx::drag::DragAndDrop<'b, K>>,
    loading: Option<Box<dyn Fn(&Ctx<'b>) -> bool + 'b>>,
    load_more: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    tab_keys: bool,
    press_up: bool,
    touch_selection: bool,
    style: StyleRefinement,
}

impl<'b, K: 'static, V: 'static> crate::rx::DragPreview<'b> for Table<'b, K, V> {
    type Item = K;
    fn preview_slot(&mut self) -> &mut Option<crate::rx::drag::PreviewContent<'b, K>> {
        self.dnd.get_or_insert_with(Default::default).preview_slot()
    }
}

impl<K: 'static, V: 'static> Styled for Table<'_, K, V> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, K: Ord + Clone + 'static, V: 'static> SelectionControl<'b> for Table<'b, K, V> {
    type Key = K;
    fn selection_slot(&mut self) -> &mut SelectionBinding<'b, K> { &mut self.selection }
}

impl<'b, K: Ord + Clone + 'static, V: 'static> Table<'b, K, V> {
    /// A table of `rows`: a collection (`cx.keyed()`), or a selection of
    /// one (`cx.filter`, `cx.sort_by`, `cx.first`), in its order until a
    /// column sorts it.
    pub fn new(rows: impl Shown<'b, K, V> + 'b) -> Self {
        let order = rows.order();
        Table {
            caps: Default::default(),
            collection: rows.source(), keys: Box::new(move |cx| rows.keys(cx)), order, bodies: Vec::new(), footer: None, columns: Vec::new(), layout: None, width_change: None, selected: None, sort: None,
            on_activate: None, row_href: None, on_row_click: None, checks: false, selection: SelectionBinding::new(Mode::Single), disabled: None,
            focus_mode: FocusMode::Row, escape: None, rtl: None, typeahead: true, query: None, search_text: None, row_label: None, tree: None, page: None, mac: None,
            empty: None, name: None, id: None, dnd: None, loading: None, load_more: None, tab_keys: false, press_up: false, touch_selection: false, style: StyleRefinement::default(),
        }
    }
    /// Apply persisted column preferences. Those it pins stay at their edge
    /// as the other columns scroll.
    /// Sort indices refer to the original declaration order. IDs not in
    /// this table are ignored. Use [`crate::rx::dynamic`] to change the
    /// layout while mounted. Narrow viewports unpin if no room remains.
    pub fn column_layout(mut self, layout: ColumnLayout) -> Self { self.layout = Some(layout); self }

    /// Called when a drag ends or a keyboard resize changes a keyed
    /// column. Use [`ColumnLayout::resize`] to save the new width.
    pub fn on_width_change(mut self, f: impl Fn(&mut Ui<'b>, &str, f32) + 'b) -> Self {
        self.width_change = Some(Box::new(f));
        self
    }

    /// Appends a body using keys from this table's collection. When bodies
    /// are given explicitly, only their rows are shown. Sorting is within
    /// each body. Explicit groups share one scroll viewport and stay mounted.
    pub fn body(mut self, rows: TableRows<'b, K>) -> Self {
        self.bodies.push(rows);
        self
    }
    /// A final group from the collection. Its rows can be explored with
    /// the table's keys and may contain controls. They are kept out of row
    /// selection, sorting and drag and drop.
    pub fn footer(mut self, rows: TableRows<'b, K>) -> Self {
        self.footer = Some(rows);
        self
    }
    crate::rx::drag::dnd_builders!(dnd);
    /// Loading while `f` holds: a row says so under the rows, the table
    /// is busy (`aria-busy`), and its empty state waits.
    pub fn loading(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.loading = Some(Box::new(f)); self }
    /// Runs `f` as the rows scroll near their end (React Aria's
    /// `onLoadMore`), again after each page that lands while they are.
    pub fn on_load_more(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.load_more = Some(Box::new(f)); self }
    /// A column, made from [`Columns`]:
    /// `.column(|c| c.field(Msg::Title, |issue| issue.title).sortable().width(px(240.0)))`.
    pub fn column(mut self, make: impl FnOnce(Columns<'b, K, V>) -> Column<'b, K, V>) -> Self { self.columns.push(make(Columns(core::marker::PhantomData))); self }
    /// Presents these rows as a treegrid with an expandable tree column.
    pub fn tree(mut self, tree: TableTree<'b, K>) -> Self { self.tree = Some(tree); self }
    /// Bind the keyboard cursor. By default it also selects a single row.
    /// If filtering hides the focused row, the cursor moves to a nearby
    /// row or clears when there are no results. To keep a selected key
    /// across filter changes, use [`selection`](Self::selection).
    pub fn selected(mut self, key: impl IntoBinding<'b, Option<K>>) -> Self { self.selected = Some(key.into_binding()); self }
    /// The sort (a column's index and its order), kept where the app says.
    pub fn sort(mut self, sort: impl IntoBinding<'b, Option<(usize, SortOrder)>>) -> Self { self.sort = Some(sort.into_binding()); self }
    /// Runs `f` with the key of the row acted on (React Aria's
    /// `onAction`): Enter on it, or a press that does not select it.
    pub fn on_activate(mut self, f: impl Fn(&mut Ui<'b>, &K) + 'b) -> Self { self.on_activate = Some(Box::new(f)); self }
    /// The address a row opens when acted on. The row retains its cells
    /// and exposes the address with its row semantics.
    pub fn row_href(mut self, f: impl Fn(&K) -> Option<crate::url::Url<'static>> + 'b) -> Self { self.row_href = Some(Box::new(f)); self }
    /// Rows can be focused and act without being selected.
    pub fn actions_only(mut self) -> Self {
        self.checks = false;
        self.selection.value = None;
        self.selection.logic.mode = Mode::None;
        self
    }
    /// Runs `f` with the key of a row clicked (after the click selects or
    /// toggles it).
    pub fn on_row_click(mut self, f: impl Fn(&mut Ui<'b>, &K) + 'b) -> Self { self.on_row_click = Some(Box::new(f)); self }
    /// A leading column of checkboxes over the keys of the rows selected,
    /// kept where the app says (in the rows' order): any number selected,
    /// presses toggling.
    pub fn checked(mut self, keys: impl IntoBinding<'b, Vec<K>>) -> Self {
        self.checks = true;
        self.selection::<Vec<K>>(keys)
    }
    /// A leading checkbox selecting at most one row.
    pub fn checked_one(mut self, key: impl IntoBinding<'b, Option<K>>) -> Self {
        self.checks = true;
        self.selection::<Option<K>>(key)
    }
    /// The rows selected, kept where the app says (`Vec<K>`,
    /// `BTreeSet<K>`, [`Picked<K>`], or `Option<K>` for one), with no
    /// checkboxes. The keyboard cursor is independent of this value.
    /// To keep a single choice while filtering, pass an `Option<K>` binding
    /// and use `.behavior(Behavior::Replace).disallow_empty()`. Use
    /// [`selected`](Self::selected) to observe the cursor separately.
    pub fn selection<S: SelectionValue<K>>(self, value: impl IntoBinding<'b, S>) -> Self {
        SelectionControl::selection(self, value)
    }
    /// What a press does when several rows can be selected: toggle (the
    /// default) or replace (Ctrl adds, Shift extends, a double click or
    /// Enter acts).
    pub fn behavior(self, behavior: Behavior) -> Self { SelectionControl::behavior(self, behavior) }

    /// With multiple replace selection, holding an actionable row with a
    /// finger selects it and shows checkboxes until the selection is empty.
    pub fn select_on_long_press(mut self) -> Self { self.touch_selection = true; self }
    /// Rows `f` holds disabled: never selected, and passed over by the
    /// keys (or focused still, with [`DisabledBehavior::Selection`]).
    pub fn disabled(mut self, f: impl Fn(&Ctx<'b>, &K) -> bool + 'b) -> Self { self.disabled = Some(Box::new(f)); self }
    /// What a disabled row may still do.
    pub fn disabled_behavior(self, behavior: DisabledBehavior) -> Self { SelectionControl::disabled_behavior(self, behavior) }
    /// The last row can not be taken out of the selection.
    pub fn disallow_empty(self) -> Self { SelectionControl::disallow_empty(self) }
    /// What takes focus: rows, and cells along them ([`FocusMode::Row`],
    /// the default), or cells alone.
    pub fn focus_mode(mut self, mode: FocusMode) -> Self { self.focus_mode = mode; self }
    /// What Escape does: by default it clears a selection of several, and
    /// keeps the one selected row.
    pub fn escape(mut self, escape: Escape) -> Self { self.escape = Some(escape); self }
    /// Laid out right to left: Left goes on along a row.
    pub fn rtl(mut self, rtl: bool) -> Self { self.rtl = Some(rtl); self }
    /// Tab goes from the focused cell into its controls, from one to the
    /// next, and from the last out of the table; Shift+Tab comes back to
    /// the cell (React Aria's `keyboardNavigationBehavior="tab"`). Else
    /// the arrows reach a cell's controls, and Tab leaves the table.
    pub fn tab_keys(mut self) -> Self { self.tab_keys = true; self }
    /// A mouse press selects as the button comes up, not as it goes down
    /// (React Aria's `shouldSelectOnPressUp`).
    pub fn select_on_press_up(mut self) -> Self { self.press_up = true; self }
    /// Filter body rows by an external query, retaining the footer and the
    /// order of each group. A matching descendant keeps its ancestors.
    /// Without [search_text](Self::search_text), the first text column is used.
    pub fn search(mut self, query: impl IntoBinding<'b, String>) -> Self {
        self.query = Some(query.into_binding());
        self
    }
    /// Use the same label for typeahead and filtering.
    pub fn search_by<L: Into<Text>>(self, label: impl Fn(&V) -> L + 'b) -> Self {
        self.search_text(move |_, row| label(row))
    }
    /// Supplies typeahead text for each row independently of its visible cells.
    pub fn search_text<L: Into<Text>>(mut self, text: impl Fn(&Ctx<'b>, &V) -> L + 'b) -> Self {
        self.search_text = Some(Box::new(move |cx, rows, key| cx.get(rows, key).map_or_else(Text::default, |v| text(cx, v).into())));
        self
    }
    /// Gives each row an accessible name, independent of the names of its cells.
    pub fn row_label<L: Into<Text>>(mut self, label: impl Fn(&Ctx<'b>, &V) -> L + 'b) -> Self {
        self.row_label = Some(Box::new(move |cx, rows, key| cx.get(rows, key).map_or_else(Text::default, |v| label(cx, v).into())));
        self
    }
    /// Typing letters does not search.
    pub fn no_typeahead(mut self) -> Self { self.typeahead = false; self }
    /// Page Up and Down move `rows` rows; by default a page of the view.
    pub fn page_size(mut self, rows: usize) -> Self { self.page = Some(rows); self }
    /// Takes modifiers as a Mac does (`true`) or as Windows and Linux do,
    /// whatever the platform says.
    pub fn mac_keys(mut self, on: bool) -> Self { self.mac = Some(on); self }
    /// What it says while it has no rows (else "No rows").
    pub fn empty(mut self, text: impl Into<Text>) -> Self { self.empty = Some(text.into()); self }
}

capabilities!([K: Ord + Clone + 'static, V: 'static] Table<K, V>, caps => Focusable, Scrollable);

impl<'b, K: Ord + Clone + 'static, V: 'static> crate::rx::Component<'b> for Table<'b, K, V> {
    fn view(self, cx: &mut Ui<'b>) -> impl crate::rx::IntoView<'b> {
        build(cx, self)
    }
}


controls! {
    { [K: Ord + Clone + 'static, V: 'static] Table<K, V> => id: id; label: name }
}

/// A table body or footer with its own accessible name and style.
pub struct TableRows<'b, K: 'static> {
    keys: Box<dyn Fn(&Ctx<'b>) -> Vec<K> + 'b>,
    label: Option<Text>,
    style: StyleRefinement,
}

impl<'b, K: 'static> TableRows<'b, K> {
    /// The keys in the group, in the order supplied before sorting.
    pub fn new(keys: impl Fn(&Ctx<'b>) -> Vec<K> + 'b) -> Self {
        Self { keys: Box::new(keys), label: None, style: StyleRefinement::default() }
    }

    /// How assistive technology names the group.
    pub fn label(mut self, name: impl Into<Text>) -> Self {
        self.label = Some(name.into());
        self
    }
}

impl<K: 'static> Styled for TableRows<'_, K> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

/// The rows in order, as the keys and the rows' places read them: the
/// source's order (per changed entry) or a column's sort of it, or plain
/// keys with an index of their places.
enum RowsOf<'b, K: 'static> {
    Ordered(&'b TableOrder<'b, K>),
    Nested(&'b super::tree::Shown<'b, K>),
    Plain(crate::rx::Derived<'b, Vec<K>>, crate::rx::Derived<'b, BTreeMap<K, usize>>),
}

impl<K> Clone for RowsOf<'_, K> {
    fn clone(&self) -> Self { *self }
}
impl<K> Copy for RowsOf<'_, K> {}

impl<'b, K: Ord + Clone + 'static> RowsOf<'b, K> {
    /// Follows any change of the rows (in a rule).
    fn follow(self, cx: &Ctx<'b>) {
        match self {
            RowsOf::Ordered(o) => { o.stamp(cx); }
            RowsOf::Nested(o) => { o.stamp(cx); }
            RowsOf::Plain(keys, _) => { let _ = &cx[keys]; }
        }
    }
    fn place(self, cx: &Ctx<'b>, key: &K) -> Option<usize> {
        match self { RowsOf::Ordered(o) => o.place(cx, key), RowsOf::Nested(o) => o.place(cx, key), RowsOf::Plain(_, at) => cx[at].get(key).copied() }
    }
    fn len(self, cx: &Ctx<'b>) -> usize {
        match self { RowsOf::Ordered(o) => o.len(cx), RowsOf::Nested(o) => o.len(cx), RowsOf::Plain(keys, _) => cx[keys].len() }
    }
    fn keys_at(self, cx: &Ctx<'b>, a: usize, b: usize) -> Vec<K> {
        match self {
            RowsOf::Ordered(o) => o.keys_at(cx, a, b),
            RowsOf::Nested(o) => o.keys_at(cx, a, b),
            RowsOf::Plain(keys, _) => { let k = &cx[keys]; k[a.min(k.len())..b.min(k.len())].to_vec() }
        }
    }
}

struct TableHierarchy<'b, K: 'static> {
    column: usize,
    expanded: Bound<'b, BTreeSet<K>>,
    shown: &'b super::tree::Shown<'b, K>,
}

impl<'b, K: Ord + Clone + 'static> TableHierarchy<'b, K> {
    fn read<R>(&self, cx: &Ctx<'b>, f: impl FnOnce(&collection::TreeOutline<K>) -> R) -> R {
        let _ = cx[self.shown.shown];
        f(&self.shown.tree.borrow())
    }

    fn branch(&self, cx: &Ctx<'b>, key: &K) -> Option<bool> {
        self.read(cx, |tree| tree.is_folder(key).then(|| tree.is_expanded(key)))
    }

    fn set_expanded(&self, cx: &mut Ui<'b>, key: K, expanded: bool) {
        if self.branch(cx, &key).is_none_or(|was| was == expanded) { return; }
        if expanded { cx[self.expanded].insert(key); }
        else { cx[self.expanded].remove(&key); }
    }
}

/// A column sort orders the siblings, retaining each child's own parent.
fn sort_tree_rows<K: Ord + Clone>(rows: Vec<(K, Option<K>)>, sort: impl Fn(&mut Vec<K>)) -> Vec<(K, Option<K>)> {
    let mut children = BTreeMap::<Option<K>, Vec<K>>::new();
    for (key, parent) in rows { children.entry(parent).or_default().push(key); }
    for siblings in children.values_mut() { sort(siblings); }
    let mut stack: Vec<_> = children.remove(&None).unwrap_or_default().into_iter().rev().map(|key| (key, None)).collect();
    let mut ordered = Vec::new();
    while let Some((key, parent)) = stack.pop() {
        if let Some(next) = children.remove(&Some(key.clone())) {
            stack.extend(next.into_iter().rev().map(|child| (child, Some(key.clone()))));
        }
        ordered.push((key, parent));
    }
    ordered
}

/// The rows as a selection and a delegate read them, now.
struct RowsNow<'x, 'b, K: 'static> {
    rows: RowsOf<'b, K>,
    cx: &'x Ctx<'b>,
}

impl<K: Ord + Clone + 'static> OrderOf<K> for RowsNow<'_, '_, K> {
    fn place(&self, key: &K) -> Option<usize> { self.rows.place(self.cx, key) }
    fn keys_at(&self, a: usize, b: usize) -> Vec<K> { self.rows.keys_at(self.cx, a, b) }
    fn len(&self) -> usize { self.rows.len(self.cx) }
}

/// One scroller for the measured body and footer groups.
struct MountedRows<'b, K: 'static> {
    offset: crate::rx::Input<'b, (f32, f32)>,
    viewport: crate::rx::Derived<'b, crate::paint::Bounds>,
    content: crate::rx::Derived<'b, crate::paint::Bounds>,
    elements: RefCell<BTreeMap<K, crate::view::ElementRef>>,
}

impl<'b, K: Ord + Clone + 'static> MountedRows<'b, K> {
    fn remember<'c>(&'b self, cx: &mut crate::rx::Sub<'c, 'b>, key: &K, element: crate::rx::Input<'c, Option<crate::view::ElementRef>>) {
        let previous = &*cx.alloc(core::cell::Cell::new(None));
        let clear = |elements: &mut BTreeMap<K, _>, key: &K, old: Option<crate::view::ElementRef>| {
            if old.is_some() && elements.get(key).copied() == old { elements.remove(key); }
        };
        let changed = key.clone();
        cx.effect(move |cx| cx[element], move |_, now| {
            let mut elements = self.elements.borrow_mut();
            clear(&mut elements, &changed, previous.replace(now));
            if let Some(now) = now { elements.insert(changed.clone(), now); }
        });
        let key = key.clone();
        cx.on_cleanup(move |_| clear(&mut self.elements.borrow_mut(), &key, previous.get()));
    }

    fn scroll_by(&self, cx: &mut Ctx<'b>, pixels: f32) -> bool {
        let at = cx[self.offset].1;
        let max = (cx[self.content].height - cx[self.viewport].height).max(0.0);
        let next = (at + pixels).clamp(0.0, max);
        if next == at { return false; }
        cx[self.offset].1 = next;
        true
    }
}

enum TableViewport<'b, K: 'static> {
    Window(crate::rx::ListHandle<'b, K>),
    Groups(&'b MountedRows<'b, K>),
}
impl<K> Copy for TableViewport<'_, K> {}
impl<K> Clone for TableViewport<'_, K> { fn clone(&self) -> Self { *self } }

impl<'b, K: Ord + Clone + 'static> TableViewport<'b, K> {
    fn reveal(self, cx: &mut Ctx<'b>, key: &K) {
        match self {
            Self::Window(window) => { window.scroll_to(cx, key, crate::rx::Align::Nearest); }
            Self::Groups(rows) => {
                let Some(row) = rows.elements.borrow().get(key).copied() else { return };
                let row = row.bounds();
                let view = cx[rows.viewport];
                let dy = if row.y < view.y { row.y - view.y }
                    else if row.bottom() > view.bottom() { row.bottom() - view.bottom() }
                    else { 0.0 };
                if dy != 0.0 { rows.scroll_by(cx, dy); }
            }
        }
    }

    fn scroll_by(self, cx: &mut Ctx<'b>, dy: f32) -> bool {
        match self { Self::Window(window) => window.scroll_by(cx, dy), Self::Groups(rows) => rows.scroll_by(cx, dy) }
    }

    fn near_end(self, cx: &Ctx<'b>) -> bool {
        match self {
            Self::Window(window) => window.visible(cx).end + 10 >= window.len(cx),
            Self::Groups(rows) => {
                let height = cx[rows.viewport].height;
                height > 0.0 && cx[rows.content].height - height - cx[rows.offset].1 <= 10.0 * ROW
            }
        }
    }
}

/// What every row reads: the table's cells and closures.
struct Shared<'b, K: 'static, V: 'static> {
    collection: Keyed<'b, K, V>,
    rows: RowsOf<'b, K>,
    tree: Option<&'b TableHierarchy<'b, K>>,
    rtl: bool,
    footer: &'b dyn Fn(&Ctx<'b>, &K) -> bool,
    mounted: Option<&'b MountedRows<'b, K>>,
    texts: &'b [Option<CellText<'b, K, V>>],
    row_label: Option<&'b CellText<'b, K, V>>,
    row_href: Option<&'b RowHref<'b, K>>,
    views: &'b [Option<CellView<'b, K, V>>],
    widths: crate::rx::Input<'b, Vec<f32>>,
    horizontal: Horizontal<'b>,
    pins: &'b [ColumnPin],
    is_grid: bool,
    aligns: &'b [Align],
    grows: &'b [f32],
    wraps: &'b [bool],
    spans: &'b [Option<SpanByKey<'b, K>>],
    row_headers: &'b [bool],
    checks: bool,
    touch_checks: Option<crate::rx::Input<'b, bool>>,
    touch_select: Option<TouchSelect<'b, K>>,
    selectable_rows: bool,
    focus: crate::rx::Which<'b, Option<GridKey<K>>>,
    cursor: crate::rx::Which<'b, Option<K>>,
    members: craft_planes::Members<K, Picked<K>, crate::rx::Brand<'b>>,
    off: &'b dyn Fn(&Ctx<'b>, &K) -> bool,
    press: &'b dyn Fn(&mut Ui<'b>, GridKey<K>, &PointerEvent, bool),
    on_down: bool,
    toggle: &'b dyn Fn(&mut Ui<'b>, K, bool),
    this: crate::rx::Owner<'b>,
    zone: Option<&'b crate::rx::drag::Zone<'b, K>>,
    child_modes: &'b [bool],
    steer: &'b core::cell::Cell<Option<bool>>,
    advance: &'b dyn Fn(&mut Ui<'b>, bool),
    root_ref: crate::rx::Input<'b, Option<crate::view::ElementRef>>,
    set_focus: &'b dyn Fn(&mut Ui<'b>, GridKey<K>),
}

struct TouchSelect<'b, K> {
    accepts: &'b dyn Fn(&Ctx<'b>, &K) -> bool,
    begin: &'b dyn Fn(&mut Ui<'b>, K),
}

/// A cell of column `i`: its width (the least, for one that grows) and
/// its alignment.
fn cell_box<'a: 'c, 'c>(columns: Range<usize>, widths: crate::rx::Input<'a, Vec<f32>>, aligns: &'c [Align], grows: &'c [f32]) -> crate::rx::Element<'c> {
    let widths: crate::rx::Input<'c, Vec<f32>> = widths.within();
    let cell = div().flex_row().items_center().px_3().overflow_hidden().flex_shrink_0();
    let grow = grows[columns.clone()].iter().sum::<f32>();
    let cell = if grow > 0.0 { cell.flex_grow_by(grow) } else { cell.min_w_0() };
    cell.style_with(move |cx, s| {
        let w = crate::style::px(cx[widths][columns.clone()].iter().sum());
        let s = if grow > 0.0 { s.min_w(w) } else { s.w(w) };
        match aligns[columns.start] { Align::Center => s.justify_center(), Align::End => s.justify_end(), _ => s }
    })
}

/// The disjoint logical column ranges for one row.
fn cell_ranges<'a, K>(spans: &'a [Option<SpanByKey<'a, K>>], key: &'a K) -> impl Iterator<Item = Range<usize>> + 'a {
    let mut start = 0;
    core::iter::from_fn(move || {
        let span = spans.get(start)?;
        let remaining = spans.len() - start;
        let end = start + span.as_ref().map_or(1, |span| span(key)).clamp(1, remaining);
        let columns = start..end;
        start = end;
        Some(columns)
    })
}

/// The checkbox column's cell.
fn check_box<'c>() -> crate::rx::Element<'c> {
    div().w(crate::style::px(CHECK)).flex_shrink_0().flex_row().items_center().justify_center()
        // Its click checks; it does not select the row.
        .on(crate::rx::Click, |_, event| event.stop_propagation())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum FocusGroup { Table }
impl crate::name::Names<crate::name::kind::Group> for FocusGroup {}

fn active_outline(el: crate::rx::Element<'_>) -> crate::rx::Element<'_> {
    let ring = crate::theme::colors().ring;
    el.when(State::group(FocusGroup::Table, State::FocusVisible) & State::ActiveDescendant, move |s| {
        s.outline(2.0, ring).outline_offset(-2.0)
    })
}

/// The table, in its scope.
fn build<'b, K: Ord + Clone + 'static, V: 'static>(cx: &mut Ui<'b>, table: Table<'b, K, V>) -> crate::rx::Element<'b> {
    let Table { mut caps, collection, keys, order: source_order, bodies, footer, columns, layout, width_change, selected, sort, on_activate, row_href, on_row_click, checks, mut selection, disabled, focus_mode, escape, rtl, typeahead, query, search_text, row_label, tree, page, mac, empty, name, id, dnd, loading, load_more, tab_keys, press_up, touch_selection, style } = table;
    let rtl = rtl.unwrap_or_else(super::rtl_here);
    let width_change = width_change.map(|f| &**cx.alloc(f));
    let (columns, original, pins, tree) = if let Some(layout) = layout.as_ref() {
        let mut items: Vec<_> = columns.into_iter().enumerate().filter(|(i, c)| {
            tree.as_ref().is_some_and(|t| t.column == *i) || c.id.as_ref().is_none_or(|id| layout.visible(id))
        }).collect();
        let rank = |c: &Column<'b, K, V>| c.id.as_ref().map_or((ColumnPin::Free, usize::MAX), |id| layout.position(id));
        items.sort_by_cached_key(|(_, c)| rank(c));
        let mut original = Vec::with_capacity(items.len());
        let mut pins = Vec::with_capacity(items.len());
        let columns = items.into_iter().map(|(i, mut c)| {
            original.push(i);
            pins.push(rank(&c).0);
            if let Some(width) = c.id.as_ref().and_then(|id| layout.width(id)) { c.width = width.clamp(c.min, c.max); }
            c
        }).collect();
        let tree = tree.map(|mut tree| {
            tree.column = original.iter().position(|&i| i == tree.column).unwrap_or(tree.column);
            tree
        });
        (columns, original, pins, tree)
    } else {
        let len = columns.len();
        (columns, (0..len).collect(), alloc::vec![ColumnPin::Free; len], tree)
    };
    let original: &'b [usize] = cx.alloc(original);
    let pins: &'b [ColumnPin] = cx.alloc(pins);
    let ids: &'b [Option<String>] = cx.alloc(columns.iter().map(|c| c.id.clone()).collect::<Vec<_>>());
    let editors: &'b [bool] = cx.alloc(columns.iter().map(|c| c.editable).collect::<Vec<_>>());
    let is_grid = editors.contains(&true);
    let focus_mode = if is_grid { FocusMode::Cell } else { focus_mode };
    let loading: Option<&'b dyn Fn(&Ctx<'b>) -> bool> = match loading { Some(f) => Some(&**cx.alloc(f)), None => None };
    let load_more: Option<&'b dyn Fn(&mut Ui<'b>)> = match load_more { Some(f) => Some(&**cx.alloc(f)), None => None };
    let on_row_click: Option<&'b dyn Fn(&mut Ui<'b>, &K)> = match on_row_click { Some(f) => Some(&**cx.alloc(f)), None => None };
    let on_activate: Option<&'b dyn Fn(&mut Ui<'b>, &K)> = match on_activate { Some(f) => Some(&**cx.alloc(f)), None => None };
    let row_href = row_href.map(|f| &**cx.alloc(f));
    let has_action = move |k: &K| on_activate.is_some() || row_href.and_then(|href| href(k)).is_some();
    let activate = move |cx: &mut Ui<'b>, k: &K| {
        if let Some(url) = row_href.and_then(|href| href(k)) { crate::platform::platform().open_url(&url); }
        if let Some(action) = on_activate { action(cx, k); }
    };
    let has_disabled = disabled.is_some();
    let off: &'b dyn Fn(&Ctx<'b>, &K) -> bool = match disabled { Some(f) => &**cx.alloc(f), None => &|_: &Ctx<'b>, _: &K| false };
    let sort: Bound<'b, Option<(usize, SortOrder)>> = cx.place(sort.unwrap_or_else(|| Binding::own(None)));
    let mac = mac.unwrap_or_else(crate::platform::primary_is_command);
    // One selected row is the one focused: focus moving selects it, a
    // press replaces it, and it is never emptied by a press or Escape.
    let coupled = selection.coupled();
    let cursor_key = cx.place(selection.cursor(selected.unwrap_or_else(|| Binding::own(None))));
    let SelectionBinding { value: selection, change, mut logic } = selection;
    if coupled { logic.behavior = Behavior::Replace; logic.disallow_empty = true; }
    let replaces = logic.behavior == Behavior::Replace;
    let escape = escape.unwrap_or(if coupled { Escape::Keep } else { Escape::Clear });
    let mode = logic.mode;
    let touch_checks = (touch_selection && !checks && replaces && mode == Mode::Multiple).then(|| cx.input(false));
    let touch_mode = move |cx: &Ctx<'b>| touch_checks.is_some_and(|visible| cx[visible]);
    let select_on_focus = move |cx: &Ctx<'b>| replaces && !touch_mode(cx);
    let disabled_behavior = logic.disabled_behavior;
    let logic: &'b RefCell<SelectionLogic<K>> = cx.alloc(RefCell::new(logic));
    let search: &'b RefCell<Typeahead<GridKey<K>>> = cx.alloc(RefCell::new(Typeahead::new()));
    let this = cx.this();
    // The columns' widths: as given (even outside their bounds) until a
    // drag, which keeps each within them.
    let widths = cx.input(columns.iter().map(|c| c.width).collect::<Vec<_>>());
    let bounds: &'b [(f32, f32)] = cx.alloc(columns.iter().map(|c| (c.min, c.max)).collect::<Vec<_>>());
    let wraps: &'b [bool] = cx.alloc(columns.iter().map(|c| c.wrap).collect::<Vec<_>>());
    let row_headers: &'b [bool] = cx.alloc(columns.iter().map(|c| c.row_header).collect::<Vec<_>>());
    // Per column: whether focus coming to a cell goes on into its controls,
    // and whether Up and Down from a control move rows in Tab's mode.
    let child_modes: &'b [bool] = cx.alloc(columns.iter().map(|c| c.children.unwrap_or(!tab_keys)).collect::<Vec<_>>());
    let arrow_cols: &'b [bool] = cx.alloc(columns.iter().map(|c| c.arrows).collect::<Vec<_>>());
    let root_ref = cx.node_ref();
    // A key moved focus to a cell: it goes on into the cell's first
    // control (`Some(true)`) or last (`Some(false)`) where the cell's
    // column says so, else back to the table (an effect of the cell's).
    let steer: &'b core::cell::Cell<Option<bool>> = cx.alloc(core::cell::Cell::new(None));
    let (names, aligns, sorters, texts, views, grows, spans): (Vec<Text>, Vec<Align>, Vec<_>, Vec<_>, Vec<_>, Vec<f32>, Vec<_>) = {
        let mut out = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for c in columns {
            out.0.push(c.name);
            out.1.push(c.align);
            out.2.push(c.sort);
            out.3.push(c.text);
            out.4.push(c.view);
            out.5.push(c.grow);
            out.6.push(c.span);
        }
        out
    };
    let sorters: &'b [Option<Sorter<'b, K, V>>] = cx.alloc(sorters);
    let texts: &'b [Option<CellText<'b, K, V>>] = cx.alloc(texts);
    let row_label = row_label.map(|f| &*cx.alloc(f));
    let views: &'b [Option<CellView<'b, K, V>>] = cx.alloc(views);
    let aligns: &'b [Align] = cx.alloc(aligns);
    let grows: &'b [f32] = cx.alloc(grows);
    let spans: &'b [Option<SpanByKey<'b, K>>] = cx.alloc(spans);
    let cell_range = spans.iter().any(Option::is_some).then(|| {
        let range: &'b dyn Fn(&K, usize) -> Range<usize> = cx.alloc(move |k: &K, column| {
            cell_ranges(spans, k).find(|cell| cell.contains(&column)).unwrap_or(column..column + 1)
        });
        range
    });
    let columns_n = texts.len();
    let lead = move |cx: &Ctx<'b>| usize::from(checks || touch_mode(cx));
    let horizontal = Horizontal::new(cx, rtl, widths, pins, layout.is_some(), move |cx| lead(cx) as f32 * CHECK);
    let headings = sorters.iter().any(Option::is_some) || bounds.iter().any(|(_, max)| max.is_finite());
    let keys: &'b dyn Fn(&Ctx<'b>) -> Vec<K> = &**cx.alloc(keys);
    let search_text = search_text.map(|f| &*cx.alloc(f)).or_else(|| texts.iter().find_map(Option::as_ref));
    let query = query.map(|q| {
        let value = cx.place(q);
        cx.derive(move |cx| super::navigation::Search::new(cx, &cx[value]))
    });
    let filtering = move |cx: &Ctx<'b>| query.is_some_and(|q| !cx[q].is_empty());
    let matches = move |cx: &Ctx<'b>, k: &K| {
        query.is_none_or(|q| cx[q].is_empty() || search_text.is_some_and(|words| {
            cx[q].matches_label(&words(cx, collection, k))
        }))
    };
    let visible_sort = move |cx: &Ctx<'b>| {
        let (index, order) = cx[sort]?;
        original.iter().position(|&id| id == index).map(|column| (column, order))
    };
    // Whether a column sorts the rows now.
    let sorting: &'b dyn Fn(&Ctx<'b>) -> bool = cx.alloc(move |cx: &Ctx<'b>| visible_sort(cx).is_some_and(|(c, _)| matches!(sorters.get(c), Some(Some(_)))));
    // The keys in a column's order (stable: equal rows keep the source's
    // order); with none sorting, the source's.
    let sort_keys = move |cx: &Ctx<'b>, list: &mut Vec<K>| {
        if let Some((column, way)) = visible_sort(cx) && let Some(Some(by)) = sorters.get(column) {
            list.sort_by(|a, b| { let o = by(cx, collection, a, b); if way == SortOrder::Descending { o.reverse() } else { o } });
        }
    };
    let filter_and_sort = move |cx: &Ctx<'b>, keys: &mut Vec<K>| {
        if filtering(cx) { keys.retain(|key| matches(cx, key)); }
        sort_keys(cx, keys);
    };
    let bodies: &'b [TableRows<'b, K>] = cx.alloc(bodies);
    let footer = footer.map(|footer| &*cx.alloc(footer));
    let footer_keys = footer.map(|footer| cx.derive(move |cx| (footer.keys)(cx).into_iter()
        .filter(|key| cx.get(collection, key).is_some()).collect::<Vec<_>>()));
    let tree: Option<&'b TableHierarchy<'b, K>> = tree.map(|TableTree { column, hierarchy, expanded }| {
        let expanded = cx.place(expanded);
        let outline: &'b RefCell<collection::TreeOutline<K>> = cx.alloc(RefCell::new(collection::TreeOutline::new()));
        // (Its stamp counts the rows opened since, too.)
        let builds = cx.alloc(core::cell::Cell::new(0u64));
        let built = cx.derive(move |cx| {
            let available: BTreeSet<_> = keys(cx).into_iter().filter(|key| {
                !footer_keys.is_some_and(|footer_keys| cx[footer_keys].contains(key))
            }).collect();
            let mut nodes = hierarchy(cx).into_iter().filter(|(key, _)| available.contains(key)).collect::<Vec<_>>();
            if filtering(cx) {
                // The input is in preorder. Visit children first so every
                // matching row brings the path to its root into the result.
                let mut keep = BTreeSet::new();
                for (key, parent) in nodes.iter().rev() {
                    if keep.contains(key) || matches(cx, key) {
                        keep.insert(key.clone());
                        if let Some(parent) = parent { keep.insert(parent.clone()); }
                    }
                }
                nodes.retain(|(key, _)| keep.contains(key));
            }
            let nodes = if sorting(cx) { sort_tree_rows(nodes, |siblings| sort_keys(cx, siblings)) } else { nodes };
            let mut tree = outline.borrow_mut();
            if filtering(cx) {
                let parents = nodes.iter().filter_map(|(_, parent)| parent.clone()).collect();
                tree.set_expanded(&parents);
            }
            if tree.rebuild(nodes) { builds.set(builds.get() + 1); }
            builds.get()
        });
        let shown = cx.derive(move |cx| {
            let _ = cx[built];
            let mut tree = outline.borrow_mut();
            if !filtering(cx) { tree.set_expanded(&cx[expanded]); }
            tree.stamp()
        });
        let shown = cx.alloc(super::tree::Shown { tree: outline, shown });
        &*cx.alloc(TableHierarchy { column, expanded, shown })
    });
    let groups = (!bodies.is_empty() || footer.is_some()).then(|| cx.derive(move |cx| {
        let mut used = BTreeSet::new();
        let footer_rows: Vec<K> = footer_keys.map_or_else(Vec::new, |keys| cx[keys].iter()
            .filter(|key| used.insert((*key).clone())).cloned().collect());
        let tree_order = tree.map(|tree| tree.read(cx, |outline| outline.keys()));
        let mut body = |keys: Vec<K>| {
            let mut keys: Vec<K> = keys.into_iter().filter(|key| cx.get(collection, key).is_some() && used.insert(key.clone())).collect();
            if let Some(order) = &tree_order {
                let members: BTreeSet<K> = keys.into_iter().collect();
                keys = order.iter().filter(|key| members.contains(key)).cloned().collect();
            } else { filter_and_sort(cx, &mut keys); }
            keys
        };
        let mut groups: Vec<Vec<K>> = if bodies.is_empty() { alloc::vec![body(keys(cx))] }
            else { bodies.iter().map(|group| body((group.keys)(cx))).collect() };
        if footer.is_some() { groups.push(footer_rows); }
        groups
    }));
    let is_footer: &'b dyn Fn(&Ctx<'b>, &K) -> bool = cx.alloc(move |cx: &Ctx<'b>, key: &K| {
        footer.is_some() && groups.is_some_and(|groups| cx[groups].last().is_some_and(|keys| keys.contains(key)))
    });
    let rows: RowsOf<'b, K> = match (groups, tree, source_order) {
        (Some(groups), _, _) => {
            let list = cx.derive(move |cx| cx[groups].iter().flatten().cloned().collect::<Vec<_>>());
            let at = cx.derive(move |cx| cx[list].iter().enumerate().map(|(i, k)| (k.clone(), i)).collect::<BTreeMap<_, _>>());
            RowsOf::Plain(list, at)
        }
        (None, Some(tree), _) => RowsOf::Nested(tree.shown),
        (None, None, Some(inner)) => {
            // Keep the indexed order fast path for an empty query.
            let sorting: &'b dyn Fn(&Ctx<'b>) -> bool = if query.is_none() { sorting } else {
                cx.alloc(move |cx: &Ctx<'b>| sorting(cx) || filtering(cx))
            };
            let sorted = cx.derive(move |cx| if sorting(cx) { let mut list = keys(cx); filter_and_sort(cx, &mut list); list } else { Vec::new() });
            RowsOf::Ordered(cx.alloc(TableOrder { inner, sorting, sorted, st: RefCell::new(Synced::default()) }))
        }
        (None, None, None) => {
            let list = cx.derive(move |cx| { let mut list = keys(cx); filter_and_sort(cx, &mut list); list });
            let at = cx.derive(move |cx| cx[list].iter().enumerate().map(|(i, k)| (k.clone(), i)).collect::<BTreeMap<_, _>>());
            RowsOf::Plain(list, at)
        }
    };
    let all: &'b dyn Fn(&Ctx<'b>) -> Vec<K> = cx.alloc(move |cx: &Ctx<'b>| {
        rows.follow(cx);
        rows.keys_at(cx, 0, rows.len(cx)).into_iter().filter(|k| !off(cx, k) && !is_footer(cx, k)).collect()
    });
    let (read, write): (ReadSelection<'b, K>, WriteSelection<'b, K>) = match selection {
        Some(place) => place(cx, change, all),
        None if mode == Mode::None => (cx.alloc(|_: &Ctx<'b>| Picked::none()), cx.alloc(|_: &mut Ui<'b>, _: &Picked<K>| {})),
        None => (
            cx.alloc(move |cx: &Ctx<'b>| cx[cursor_key].iter().filter(|key| !is_footer(cx, key)).cloned().collect::<Picked<K>>()),
            cx.alloc(move |cx: &mut Ui<'b>, p: &Picked<K>| {
                let k = match p { Picked::Keys(keys) => keys.iter().next().cloned(), Picked::All => None };
                if cx[cursor_key] != k { cx[cursor_key] = k; }
            }),
        ),
    };
    let selectable = move |cx: &Ctx<'b>, k: &K| rows.place(cx, k).is_some() && !off(cx, k) && !is_footer(cx, k);
    // Where focus is: the focused row (the app's `selected`), in a cell
    // of it when `column` says, or on a heading when `header` says.
    let column: crate::rx::Input<'b, Option<usize>> = cx.input(None);
    let header: crate::rx::Input<'b, Option<usize>> = cx.input(None);
    let focus_of = move |cx: &Ctx<'b>| -> Option<GridKey<K>> {
        if let Some(c) = cx[header] { return Some(GridKey::Column(c)); }
        let k = cx[cursor_key].clone()?;
        Some(match cx[column] { Some(c) => GridKey::Cell(k, c), None => GridKey::Row(k) })
    };
    let set_focus = move |cx: &mut Ui<'b>, to: GridKey<K>| {
        let (k, c, h) = match to { GridKey::Row(k) => (Some(k), None, None), GridKey::Cell(k, c) => (Some(k), Some(c), None), GridKey::Column(c) => (None, None, Some(c)) };
        // What is pressed stays under the pointer.
        if crate::events::current_press().is_none() && let Some(i) = c.or(h) && let Some(&pin) = pins.get(i) {
            let columns = match (&k, cell_range) { (Some(k), Some(range)) => range(k, i), _ => i..i + 1 };
            horizontal.reveal(cx, columns, pin);
        }
        if cx[header] != h { cx[header] = h; }
        if let Some(k) = k {
            if cx[cursor_key].as_ref() != Some(&k) { cx[cursor_key] = Some(k); }
            if cx[column] != c { cx[column] = c; }
        }
    };
    // Each row and cell asks of these alone: a move reruns the two rows
    // (or cells) it leaves and reaches, a new selection the rows whose
    // answer flips.
    let focus = cx.which(focus_of);
    let cursor = cx.which(move |cx| if cx[header].is_some() { None } else { cx[cursor_key].clone() });
    let members = cx.members(move |cx| read(cx));
    let colors = crate::theme::colors();
    let toggle = move |cx: &mut Ui<'b>, k: K, shift: bool| {
        if !selectable(cx, &k) { return; }
        let mut picked = read(cx);
        {
            let c: &Ctx<'b> = cx;
            let order = RowsNow { rows, cx: c };
            let mut logic = logic.borrow_mut();
            if shift { logic.extend(&mut picked, &k, &order, |k| selectable(c, k)); }
            else { logic.toggle(&mut picked, &k, &order, |k| selectable(c, k)); }
        }
        write(cx, &picked);
    };
    let toggle: &'b dyn Fn(&mut Ui<'b>, K, bool) = cx.alloc(toggle);
    let touch_select = touch_checks.map(|visible| {
        cx.effect(move |cx| cx[visible] && read(cx).is_empty(), move |cx, cleared| if cleared {
            logic.borrow_mut().behavior = Behavior::Replace;
            cx[visible] = false;
        });
        let accepts: &'b dyn Fn(&Ctx<'b>, &K) -> bool = cx.alloc(move |cx: &Ctx<'b>, key: &K| {
            !cx[visible] && has_action(key) && selectable(cx, key)
        });
        let begin: &'b dyn Fn(&mut Ui<'b>, K) = cx.alloc(move |cx: &mut Ui<'b>, key: K| {
            let target = if focus_mode == FocusMode::Cell && columns_n > 0 { GridKey::Cell(key.clone(), 0) } else { GridKey::Row(key.clone()) };
            set_focus(cx, target);
            toggle(cx, key, false);
            if !read(cx).is_empty() {
                logic.borrow_mut().behavior = Behavior::Toggle;
                cx[visible] = true;
            }
        });
        TouchSelect { accepts, begin }
    });
    // A row or cell pressed with the pointer (React Aria's
    // `useSelectableItem`): focus to it; then the row is selected when the
    // press is not its action, and the action runs when it is. A second
    // press soon after on a row that both selects and acts runs the action
    // (a double click).
    let last_press: &'b RefCell<Option<(K, f64)>> = cx.alloc(RefCell::new(None));
    // A mouse press selects as it goes down, unless the table selects on
    // the way up; the click that ends it does the rest.
    let downed: &'b super::DownPress<K> = cx.alloc(super::DownPress::new());
    let press = move |cx: &mut Ui<'b>, at: GridKey<K>, event: &PointerEvent, down: bool| {
        let modifiers = event.modifiers;
        let Some(k) = at.row().cloned() else { return };
        if logic.borrow().is_disabled(off(cx, &k)) { return; }
        let to = if focus_mode == FocusMode::Cell && matches!(at, GridKey::Row(_)) { GridKey::Cell(k.clone(), 0) } else { at };
        set_focus(cx, to);
        if is_footer(cx, &k) { return; }
        let selected_down = !down && downed.took(&k);
        let now = crate::tasks::now();
        let again = !down && last_press.replace(Some((k.clone(), now))).is_some_and(|(was, t)| was == k && now - t < 500.0);
        let mut picked = read(cx);
        let acts = |k: &K| has_action(k) && !logic.borrow().is_disabled(off(cx, k));
        let p = { let l = logic.borrow(); ItemPress::of(&k, &l, &picked, &|k| selectable(cx, k), &acts) };
        let acts_on_press = p.primary || (touch_checks.is_some() && event.touch && p.secondary);
        if p.selects && !acts_on_press && !selected_down {
            if down { downed.mark(&k); }
            let toggle = if mac { modifiers.platform } else { modifiers.control };
            let by = if event.touch { Pointer::Touch } else { Pointer::Mouse };
            let press = Press { by, shift: modifiers.shift, toggle };
            { let c: &Ctx<'b> = cx; logic.borrow_mut().press(&mut picked, &k, press, &RowsNow { rows, cx: c }, |k| selectable(c, k)); }
            write(cx, &picked);
        }
        if down { return; }
        if acts_on_press || (p.secondary && again) { activate(cx, &k); }
        if !modifiers.shift && let Some(f) = on_row_click { crate::rx::enter(cx, this, move |cx| f(cx, &k)); }
    };
    let press: &'b dyn Fn(&mut Ui<'b>, GridKey<K>, &PointerEvent, bool) = cx.alloc(press);
    // Drag and drop: the table is a zone, its body rows its items.
    let mounted = groups.map(|_| {
        let (offset, viewport, content) = (cx.input((0.0, 0.0)), cx.bounds_cell(), cx.bounds_cell());
        &*cx.alloc(MountedRows { offset, viewport, content, elements: RefCell::default() })
    });
    let handle_cell: &'b core::cell::Cell<Option<TableViewport<'b, K>>> = cx.alloc(core::cell::Cell::new(None));
    let zone: Option<&'b crate::rx::drag::Zone<'b, K>> = dnd.map(|mut cfg| {
        cfg.indicator_cell = Some(if tree.is_some() { Role::GridCell } else { Role::Cell });
        if tree.is_some() { cfg.move_onto_item = true; }
        let w = crate::rx::drag::Wiring {
            flow: cx.alloc(move |cx: &Ctx<'b>, f: &mut dyn FnMut(&dyn collection::Flow<K>)| {
                if let Some(tree) = tree { tree.read(cx, |outline| f(outline)); }
                else {
                    rows.follow(cx);
                    let keys: Vec<K> = rows.keys_at(cx, 0, rows.len(cx)).into_iter().filter(|key| !is_footer(cx, key)).collect();
                    f(&collection::dnd::Flat(&keys));
                }
            }),
            text: cx.alloc(move |cx: &Ctx<'b>, k: &K| match texts.iter().flatten().next() { Some(f) => f(cx, collection, k).words(), None => alloc::string::String::new() }),
            focused: cx.alloc(move |cx: &Ctx<'b>| cx[cursor_key].clone()),
            selected: cx.alloc(move |cx: &Ctx<'b>| {
                rows.follow(cx);
                let picked = read(cx);
                rows.keys_at(cx, 0, rows.len(cx)).into_iter().filter(|k| !is_footer(cx, k) && picked.has(k, |_| true)).collect()
            }),
            focus: cx.alloc(move |cx: &mut Ui<'b>, k: &K, _: Option<crate::view::ElementRef>| {
                set_focus(cx, GridKey::Row(k.clone()));
                if let Some(h) = handle_cell.get() { h.reveal(cx, k); }
            }),
            select: cx.alloc(move |cx: &mut Ui<'b>, keys: &[K]| if !coupled {
                write(cx, &Picked::Keys(keys.iter().take(if mode == Mode::Single { 1 } else { keys.len() }).cloned().collect()));
            }),
            reveal: cx.alloc(move |cx: &mut Ui<'b>, k: &K| if let Some(h) = handle_cell.get() { h.reveal(cx, k); }),
            acts: cx.alloc(move |cx: &Ctx<'b>, k: &K| !is_footer(cx, k) && has_action(k) && !off(cx, k)),
            disabled: off,
            folder: tree.map(|tree| &*cx.alloc(move |cx: &Ctx<'b>, key: &K| tree.branch(cx, key)) as &'b dyn Fn(&Ctx<'b>, &K) -> Option<bool>),
            expand: tree.map(|tree| &*cx.alloc(move |cx: &mut Ui<'b>, key: &K| tree.set_expanded(cx, key.clone(), true)) as &'b dyn Fn(&mut Ui<'b>, &K)),
            scroll_by: Some(cx.alloc(move |cx: &mut Ui<'b>, dy: f32| handle_cell.get().is_some_and(|h| h.scroll_by(cx, dy)))),
            orientation: crate::a11y::Orientation::Vertical,
            line_len: None,
            rtl: super::Flag::constant(rtl),
            mac,
            focus_root: true,
            role: Role::Row,
            moved: Some(cx.alloc(move |cx: &Ctx<'b>| horizontal.moved(cx))),
        };
        crate::rx::drag::zone_at_node(cx, cfg, w, root_ref)
    });
    let set_focus_now: &'b dyn Fn(&mut Ui<'b>, GridKey<K>) = cx.alloc(set_focus);
    // The same traversal runs from an editor's trigger or after a valid
    // Tab commit. A commit can unmount the field during event delivery.
    let advance: &'b dyn Fn(&mut Ui<'b>, bool) = cx.alloc(move |cx: &mut Ui<'b>, back: bool| {
        if let Some(GridKey::Cell(k, c)) = focus_of(cx)
            && let Some(mut at) = rows.place(cx, &k) {
            let mut range = if back { 0..c } else { c + 1..columns_n };
            loop {
                if let Some(key) = rows.keys_at(cx, at, at + 1).pop()
                    && !off(cx, &key) && !is_footer(cx, &key) {
                    let editable = |&i: &usize| editors[i] && cell_range.is_none_or(|range| range(&key, i).start == i);
                    let target = if back { range.rev().find(editable) } else { range.find(editable) };
                    if let Some(i) = target {
                        if let Some(handle) = handle_cell.get() { handle.reveal(cx, &key); }
                        steer.set(Some(true));
                        set_focus(cx, GridKey::Cell(key, i));
                        return;
                    }
                }
                if back && at == 0 || !back && at + 1 >= rows.len(cx) { break; }
                at = if back { at - 1 } else { at + 1 };
                range = 0..columns_n;
            }
        }
        if let Some(root) = cx[root_ref] { root.tab_past(!back); }
    });
    let shared: &'b Shared<'b, K, V> = cx.alloc(Shared { collection, rows, tree, rtl, footer: is_footer, mounted, texts, row_label, row_href, views, widths, horizontal, pins, is_grid, aligns, grows, wraps, spans, row_headers, checks, touch_checks, touch_select, selectable_rows: mode != Mode::None, focus, cursor, members, off, press, on_down: !press_up && zone.is_none(), toggle, this, zone, child_modes, steer, advance, root_ref, set_focus: set_focus_now });

    // The header: a heading per column, sortable ones pressable, each with
    // a grip at its end to change its width.
    let mut header_row = crate::rx::row().role(Role::Row).h_10().border_b_1().border_color(crate::style::Sides::ALL, colors.border).bg(colors.muted.opacity(0.4))
        .aria_structure(Structure { row_index: Some(1), ..Structure::default() });
    let mut resize_handles = Vec::with_capacity(columns_n);
    if checks || touch_checks.is_some() {
        let mut header = check_box().role(Role::ColumnHeader).aria_structure(Structure { col_index: Some(1), ..Structure::default() });
        if mode == Mode::Multiple {
            // Hidden selections survive a search, but the header describes
            // only the rows that can be checked in the current view.
            let has_data = cx.derive(move |cx| {
                rows.follow(cx);
                let n = rows.len(cx);
                if footer.is_none() && !has_disabled { return n > 0; }
                (0..n).step_by(32).any(|start| rows.keys_at(cx, start, (start + 32).min(n))
                    .iter().any(|k| !off(cx, k) && !is_footer(cx, k)))
            });
            let every = move |cx: &Ctx<'b>| { rows.follow(cx); cx[has_data] && logic.borrow().is_select_all(&read(cx), &RowsNow { rows, cx }, |k| selectable(cx, k)) };
            let some = move |cx: &Ctx<'b>| { rows.follow(cx); match read(cx) { Picked::All => cx[has_data], Picked::Keys(keys) => keys.iter().any(|k| selectable(cx, k)) } };
            let all_box = super::Checkbox::new(Binding::split(every, move |cx, _| {
                let mut picked = read(cx);
                { let c: &Ctx<'b> = cx; logic.borrow_mut().toggle_all(&mut picked, &RowsNow { rows, cx: c }, |k| selectable(c, k)); }
                write(cx, &picked);
            })).indeterminate(move |cx| some(cx) && !every(cx)).accessibility_label(crate::strings::KitMessage::SelectAllRows)
                .disabled(move |cx| !cx[has_data]);
            header = header.child(all_box);
        }
        if let Some(visible) = touch_checks { header = header.style_with(move |cx, s| if cx[visible] { s } else { s.hidden() }); }
        header_row = header_row.child(horizontal.freeze(header, ColumnPin::Start));
    }
    for (i, heading) in names.into_iter().enumerate() {
        let can_sort = sorters[i].is_some();
        let way = move |cx: &Ctx<'b>| cx[sort].and_then(|(c, w)| (c == original[i]).then_some(w));
        let me = GridKey::Column(i);
        let mut cell = active_outline(cell_box(i..i + 1, widths, aligns, grows).role(Role::ColumnHeader)).aria_label(heading.clone()).text_sm().font_medium().text_color(colors.muted_foreground)
            .aria_active_descendant(move |cx| focus.is(cx, &Some(me.clone())) && zone.is_none_or(|zone| !zone.has_keyboard_target(cx)))
            .child(div().min_w_0().text_no_wrap().overflow_hidden().text_ellipsis().child(heading.element()));
        if can_sort {
            cell = cell.cursor_pointer().gap_1()
                .aria_structure_with(move |cx| Structure {
                    col_index: Some(lead(cx) + i + 1),
                    sort: way(cx).map(|w| if w == SortOrder::Ascending { crate::a11y::Sort::Ascending } else { crate::a11y::Sort::Descending }),
                    ..Structure::default()
                })
                .aria_value_text(move |cx| match way(cx) {
                    Some(SortOrder::Ascending) => Text::from(crate::strings::KitMessage::SortedAscending),
                    Some(SortOrder::Descending) => Text::from(crate::strings::KitMessage::SortedDescending),
                    None => Text::default(),
                })
                .when(State::Hover, move |s| s.text_color(colors.foreground))
                .on(crate::rx::Click, move |cx, _| { let now = way(cx); cx[sort] = next_sort(now).map(|w| (original[i], w)); })
                .child(div().size_4().child(crate::rx::show(move |cx| way(cx).is_some()).then(move |_| {
                    div().child(crate::rx::show(move |cx| way(crate::rx::outer(cx)) == Some(SortOrder::Ascending))
                        .then(|_| crate::rx::icon(crate::components::IconName::ChevronUp).into())
                        .otherwise(|_| crate::rx::icon(crate::components::IconName::ChevronDown).into())).into()
                })));
        } else if touch_checks.is_some() {
            cell = cell.aria_structure_with(move |cx| Structure { col_index: Some(lead(cx) + i + 1), ..Structure::default() });
        } else {
            cell = cell.aria_structure(Structure { col_index: Some(usize::from(checks) + i + 1), ..Structure::default() });
        }
        cell = horizontal.freeze(cell, pins[i]);
        // The width grip, over the heading's end.
        let from = cx.input(None::<f32>);
        let mut grip = div().w(crate::style::px(6.0)).h_full().cursor(crate::style::Cursor::ColResize)
            .role(Role::Separator).aria_label(crate::strings::KitMessage::ResizeHandle)
            .on(crate::rx::Click, |_, event| event.stop_propagation())
            .state(State::Dragging, move |cx| cx[from].is_some())
            .when(State::Dragging, move |s| s.bg(colors.primary).shadow_md())
            .on(crate::rx::DragCancel, move |cx, _| {
                if let Some(start) = cx[from].take() { cx[widths][i] = start; }
            })
            .on(crate::rx::Drag, move |cx, event| {
                use crate::events::DragPhase;
                match event.phase {
                    DragPhase::Start => cx[from] = Some(cx[widths][i]),
                    DragPhase::Move => if let Some(start) = cx[from] {
                        let (lo, hi) = bounds[i];
                        let w = (start + if rtl { -event.delta.0 } else { event.delta.0 }).clamp(lo, hi);
                        if cx[widths][i] != w { cx[widths][i] = w; }
                    }
                    DragPhase::End => {
                        let Some(start) = cx[from].take() else { return };
                        if let (Some(save), Some(id)) = (width_change, &ids[i]) && start != cx[widths][i] {
                            save(cx, id, cx[widths][i]);
                        }
                    }
                }
            })
            // (Right to left, the layout mirrors it to the left edge.)
            .place(crate::rx::At::overlay(|at| at.right(crate::style::px(-3.0)).top(crate::style::px(0.0))));
        let (min, max) = bounds[i];
        if max.is_finite() {
            let handle = cx.node_ref();
            resize_handles.push(Some(handle));
            grip = grip.role(Role::Slider).focusable().tab_stop(|_| false).node_ref(handle).aria_label(heading.clone())
                .aria_value_step(1.0)
                .aria_value(move |cx| {
                    let width = cx[widths][i];
                    Some([width, width.min(min), width.max(max)])
                })
                .when(State::FocusVisible, move |s| s.outline(2.0, colors.ring).outline_offset(-2.0))
                .on(crate::rx::KeyDown, move |cx, event| {
                    if event.modifiers.control || event.modifiers.alt || event.modifiers.platform { return; }
                    let width = cx[widths][i];
                    let next = match event.key {
                        Key::Left | Key::Right => if (event.key == Key::Left) != rtl { width - 1.0 } else { width + 1.0 },
                        Key::Down => width - 1.0,
                        Key::Up => width + 1.0,
                        Key::Home => min,
                        Key::End => max,
                        Key::Enter | Key::Escape | Key::Tab => {
                            if let Some(root) = cx[root_ref] {
                                if event.key == Key::Tab { root.tab_past(!event.modifiers.shift); }
                                else { root.focus(); }
                            }
                            event.stop_propagation();
                            return;
                        }
                        _ => return,
                    }.clamp(min, max);
                    if width != next {
                        cx[widths][i] = next;
                        if let (Some(save), Some(id)) = (width_change, &ids[i]) { save(cx, id, next); }
                    }
                    event.stop_propagation();
                });
        } else {
            resize_handles.push(None);
        }
        header_row = header_row.child(cell.child(grip));
    }
    let resize_handles = &*cx.alloc(resize_handles);
    let (body, handle): (View<'b>, TableViewport<'b, K>) = if let (Some(groups), Some(mounted)) = (groups, mounted) {
        let mut content = crate::rx::column().w_full().flex_shrink_0().bounds(mounted.content);
        for (index, group) in bodies.iter().map(Some).chain((bodies.is_empty()).then_some(None)).chain(footer.map(Some)).enumerate() {
            let mut section = crate::rx::column().role(Role::RowGroup).w_full();
            if let Some(group) = group {
                section.style.refine(&group.style);
                if let Some(label) = &group.label { section = section.aria_label(label.clone()); }
            }
            let entries = crate::rx::for_each(move |cx| cx[groups][index].clone()).key(|key: &K| key.clone())
                .row(move |row| {
                    let key = row.cx.untracked(row.item).clone();
                    table_row(row.cx, key, shared)
                });
            content = content.child(section.child(entries));
        }
        (caps.viewport(div().size_full().role(Role::Presentation).bounds(mounted.viewport).scroll_offset(mounted.offset).child(content)).into(), TableViewport::Groups(mounted))
    } else {
        // Only rows near the viewport mount, each keyed and moved by a sort.
        let row_fn: crate::rx::RowFn<'b, K> = Box::new(move |row| {
            let k = row.cx.untracked(row.item).clone();
            table_row(row.cx, k, shared)
        });
        let source = match rows {
            RowsOf::Ordered(o) => crate::rx::virtual_list::Source::Order(Box::new(o)),
            RowsOf::Nested(o) => crate::rx::virtual_list::Source::Order(Box::new(super::tree::Shown { tree: o.tree, shown: o.shown })),
            RowsOf::Plain(list, _) => crate::rx::virtual_list::Source::Keys(Box::new(move |cx| cx[list].clone())),
        };
        let window = crate::rx::virtual_list::windowed(cx, source, ROW, row_fn);
        let window = if tree.is_some() { window.role(Role::RowGroup) } else { window };
        let handle = window.handle();
        (caps.viewport(window).size_full().into(), TableViewport::Window(handle))
    };
    handle_cell.set(Some(handle));
    // Near the end, the next page: again after each page that lands while
    // the rows are still there.
    if let Some(more) = load_more {
        cx.effect(move |cx| {
            rows.follow(cx);
            let len = rows.len(cx);
            (handle.near_end(cx) && !loading.is_some_and(|f| f(cx)), len)
        }, move |cx, (go, _)| if go { more(cx); });
    }
    // Track the focused row's old place without retaining the whole order.
    let old_place = cx.alloc(RefCell::new(None::<(K, usize)>));
    cx.effect(move |cx| {
        rows.follow(cx);
        cx[cursor_key].clone().map(|key| {
            let place = rows.place(cx, &key);
            (key, place)
        })
    }, move |cx, cursor| {
        let Some((key, place)) = cursor else { old_place.replace(None); return };
        if let Some(place) = place { old_place.replace(Some((key, place))); return; }
        let Some((was, place)) = old_place.take() else { return };
        if was != key { return; }
        let parent = tree.and_then(|tree| tree.read(cx, |outline| {
            outline.ancestors(&key).into_iter().rev().find(|k| outline.is_shown(k) && !off(cx, k))
        }));
        let near = parent.or_else(|| {
            let current = RowsNow { rows, cx };
            GridDelegate::new(&current, columns_n).disabled(&|k| off(cx, k), disabled_behavior).row_near(place)
        });
        if let Some(k) = near {
            if cx[header].is_none() { handle.reveal(cx, &k); }
            cx[cursor_key] = Some(k);
        } else {
            cx[cursor_key] = None;
            cx[column] = None;
        }
    });
    let empty_now = move |cx: &Ctx<'b>| { rows.follow(cx); rows.len(cx) == 0 && !loading.is_some_and(|f| f(cx)) };

    let mut root = crate::rx::column().size_full().role(if tree.is_some() { Role::TreeGrid } else if is_grid { Role::Grid } else { Role::Table })
        .focusable().overflow_hidden().node_ref(root_ref).group(FocusGroup::Table)
        // The cells' controls are reached by the keys below, not by Tab's
        // own order: Tab leaves the table.
        .state(State::ArrowsOnly, |_| true)
        .aria_structure_with(move |cx| { rows.follow(cx); Structure { row_count: Some(rows.len(cx) + 1), col_count: Some(columns_n + lead(cx)), ..Structure::default() } })
        .on(crate::rx::Focus, move |cx, &on| {
            if !on || !crate::events::focus_is_visible() || focus_of(cx).is_some() { return; }
            let target = {
                let current = RowsNow { rows, cx };
                let off_now = |k: &K| off(cx, k);
                let delegate = GridDelegate::new(&current, columns_n).mode(focus_mode).disabled(&off_now, disabled_behavior);
                let chosen = match read(cx) {
                    Picked::Keys(keys) => keys.into_iter().filter(|key| !off(cx, key))
                        .filter_map(|key| current.place(&key).map(|place| (key, place)))
                        .min_by_key(|(_, place)| *place).map(|(key, _)| key),
                    Picked::All => None,
                };
                chosen.map(|k| if focus_mode == FocusMode::Cell && columns_n > 0 { GridKey::Cell(k, 0) } else { GridKey::Row(k) })
                    .or_else(|| collection::Delegate::first(&delegate))
            };
            if let Some(target) = target {
                if let Some(k) = target.row() {
                    handle.reveal(cx, k);
                    if select_on_focus(cx) && mode != Mode::None {
                        let picked = read(cx);
                        if picked.is_empty() && selectable(cx, k) {
                            let mut next = picked;
                            logic.borrow_mut().replace(&mut next, k, |key| selectable(cx, key));
                            write(cx, &next);
                        }
                    }
                }
                if matches!(target, GridKey::Cell(..)) { steer.set(Some(true)); }
                set_focus(cx, target);
            }
        })
        .on(crate::rx::KeyDown, move |cx, event| {
            // A drag's keys first, and Enter starting one.
            if let Some(z) = zone && z.keys(cx, event) { event.stop_propagation(); return; }
            let bare = !event.modifiers.shift && !event.modifiers.control && !event.modifiers.alt && !event.modifiers.platform;
            steer.set(None);
            // A cell's controls (React Aria's grid with focusable children).
            let root_el = cx[root_ref];
            let inside = root_el.and_then(|r| r.focused_inside());
            if let Some(tree) = tree && bare && inside.is_none() && let Some(GridKey::Row(key)) = focus_of(cx)
                && let Some(expanded) = tree.branch(cx, &key) {
                let open = match event.key { Key::Right => Some(!rtl), Key::Left => Some(rtl), _ => None };
                if let Some(open) = open.filter(|open| *open != expanded) {
                    tree.set_expanded(cx, key, open);
                    event.stop_propagation();
                    return;
                }
            }
            let cell_at = match focus_of(cx) {
                Some(GridKey::Cell(k, c)) if c < columns_n => Some(cell_range.map_or(c, |range| range(&k, c).start)),
                _ => None,
            };
            let cell_el = cell_at.and_then(|_| root_el.and_then(|r| r.active_item()));
            // Tab from the cell into its controls, along them, and out.
            if event.key == Key::Tab && !event.modifiers.control && !event.modifiers.alt && !event.modifiers.platform {
                let back = event.modifiers.shift;
                let (Some(cell), Some(c), Some(root)) = (cell_el, cell_at, root_el) else { return };
                if editors[c] && inside.is_some() {
                    advance(cx, back);
                    event.stop_propagation();
                    return;
                }
                match inside {
                    None if tab_keys && !back => if let Some(first) = super::end_control(cell, true) { first.focus(); event.stop_propagation(); },
                    None => {}
                    Some(_) => {
                        if tab_keys && let Some(next) = super::next_control(cell, !back) { next.focus(); }
                        else if back && tab_keys && !child_modes[c] { root.focus(); }
                        else { root.tab_past(!back); }
                        event.stop_propagation();
                    }
                }
                return;
            }
            if let Some(now) = inside {
                // A text field keeps its keys; another control, all but the
                // arrows that leave it.
                if now.edits_text() || !bare { return; }
                let (Some(cell), Some(c), Some(root)) = (cell_el, cell_at, root_el) else { return };
                let vertical = matches!(event.key, Key::Up | Key::Down);
                if tab_keys && !(vertical && arrow_cols[c]) { return; }
                let side = match event.key { Key::Right => Some(!rtl), Key::Left => Some(rtl), _ => None };
                if let Some(on) = side {
                    if let Some(next) = super::next_control(cell, on) { next.focus(); event.stop_propagation(); return; }
                    // Back from its first control to a cell that keeps focus.
                    if !on && !child_modes[c] { root.focus(); event.stop_propagation(); return; }
                } else if !vertical { return; }
                // On from the cell, as from the cell itself.
            } else if bare && !tab_keys && let (Some(cell), Some(c)) = (cell_el, cell_at) && !child_modes[c]
                && event.key == (if rtl { Key::Left } else { Key::Right })
                && let Some(first) = super::end_control(cell, true) {
                // Right on a cell that keeps focus goes into its controls.
                first.focus();
                event.stop_propagation();
                return;
            }
            let at = focus_of(cx).filter(|g| match g { GridKey::Column(c) => *c < columns_n, _ => g.row().is_some_and(|k| rows.place(cx, k).is_some()) });
            if let Some(GridKey::Column(c)) = at && bare && event.key == Key::F(2)
                && let Some(grip) = resize_handles[c].and_then(|handle| cx[handle]) {
                grip.focus();
                event.stop_propagation();
                return;
            }
            // Enter or Space on a sortable heading sorts by it.
            if let Some(GridKey::Column(c)) = at && bare && matches!(event.key, Key::Enter | Key::Space) {
                if sorters[c].is_some() { let now = cx[sort].and_then(|(s, w)| (s == original[c]).then_some(w)); cx[sort] = next_sort(now).map(|w| (original[c], w)); }
                event.stop_propagation();
                return;
            }
            let options = KeyOptions { wrap: false, escape, select_on_focus: select_on_focus(cx), no_select_all: false, typeahead, from_field: false, rtl, mac };
            let mut picked = read(cx).map_keys();
            let before = picked.clone();
            let outcome = {
                let c: &Ctx<'b> = cx;
                rows.follow(c);
                let now_rows = RowsNow { rows, cx: c };
                let off_now = |k: &K| off(c, k);
                let words = |k: &K| search_text.map(|f| f(c, collection, k).words()).unwrap_or_default();
                let extents;
                let paging = match page {
                    Some(n) => Paging::Rows(n),
                    None => { extents = Extents { handle, cx: c }; Paging::Extents(&extents) }
                };
                let delegate = GridDelegate::new(&now_rows, columns_n).headers(headings).disabled(&off_now, disabled_behavior)
                    .mode(focus_mode).rtl(rtl).text(&words).cell_range(cell_range).paging(paging);
                let order = GridOrder(&now_rows);
                let select = |g: &GridKey<K>| matches!(g, GridKey::Row(k) if selectable(c, k));
                let acts = |g: &GridKey<K>| g.row().is_some_and(|k| !is_footer(c, k) && has_action(k) && !(disabled_behavior == DisabledBehavior::All && off(c, k)));
                let keyed = collection::Keyed { delegate: &delegate, order: &order, selectable: &select, actionable: &acts };
                let mut l = logic.borrow_mut().map_keys();
                let mut t = search.borrow_mut();
                let mut state = KeyState { focused: at.clone(), logic: &mut l, selected: &mut picked, typeahead: &mut t, now: crate::tasks::now() };
                let out = collection::on_key(event.key, event.modifiers, &keyed, &mut state, &options);
                *logic.borrow_mut() = l.unmap_keys();
                out
            };
            if picked != before { write(cx, &picked.unmap_keys()); }
            if let Some(g) = outcome.focus {
                if let Some(k) = g.row() { handle.reveal(cx, k); }
                // Into a cell: on into its first control (its last, going
                // back) where its column says so.
                let back = matches!(event.key, Key::Left) != rtl && matches!(event.key, Key::Left | Key::Right);
                if matches!(g, GridKey::Cell(..)) { steer.set(Some(!back)); }
                else if inside.is_some() && let Some(root) = root_el { root.focus(); }
                set_focus(cx, g);
            }
            if let Some(g) = outcome.action && let Some(k) = g.row() {
                activate(cx, k);
            }
            if outcome.handled { event.stop_propagation(); }
        })
        .child(horizontal.heading(if groups.is_some() { crate::rx::column().role(Role::RowGroup).child(header_row) } else { header_row }))
        .child(horizontal.span(div().w_full().min_h_0().child(body).flex_1())
            .style_with(move |cx, s| if empty_now(cx) { s.hidden() } else { s }))
        .child(horizontal.stay(div().w_full().p_6().flex_row().justify_center().text_sm().text_color(colors.muted_foreground)
            .role(Role::Text)
            .style_with(move |cx, s| if empty_now(cx) { s } else { s.hidden() })
            .child(empty.unwrap_or_else(|| Text::from(crate::strings::KitMessage::NoRows)).element())));
    if let Some(loading) = loading {
        root = root.aria_busy(loading).child(crate::rx::show(move |cx| loading(cx)).then(move |_| {
            let message = crate::strings::KitMessage::LoadingMore;
            let cell = crate::rx::row().role(Role::RowHeader).items_center().gap_2().px_3().min_h_10()
                .aria_structure_with(move |cx| Structure { col_span: Some((columns_n + lead(crate::rx::outer(cx))).max(1)), ..Structure::default() })
                .text_sm().text_color(crate::theme::colors().muted_foreground)
                .child(super::spinner().role(Role::ProgressBar).aria_label(crate::strings::KitMessage::Loading))
                .child(crate::rx::label(message.clone()));
            horizontal.stay(crate::rx::row().role(Role::Row).aria_label(message).child(cell)).into()
        }));
    }
    if let Some(name) = name { root = root.aria_label(name); }
    root = caps.apply(root);
    if let Some(z) = zone { root = z.wrap(root); }
    if (tree.is_some() || is_grid) && mode == Mode::Multiple { root = root.aria_multiselectable(); }
    root.id = id;
    root = horizontal.port(root);
    root.take_app_style(&style);
    root
}

/// A body row, for its key.
#[crate::view]
fn table_row<'c, 'b: 'c, K: Ord + Clone + 'static, V: 'static>(cx: &mut crate::rx::Sub<'c, 'b>, k: K, s: &'b Shared<'b, K, V>) {
    let Shared { collection, rows, tree, rtl, footer, mounted, texts, row_label, row_href, views, widths, horizontal, pins, is_grid, aligns, grows, wraps, spans, row_headers, checks, touch_checks, ref touch_select, selectable_rows, focus, cursor, members, off, press, on_down, toggle, this, zone, child_modes, steer, advance, root_ref, set_focus } = *s;
    let is_footer = footer(crate::rx::outer(cx), &k);
    let zone = zone.filter(|_| !is_footer);
    let is_treegrid = tree.is_some() || is_grid;
    let tree = tree.filter(|_| !is_footer);
    let colors = crate::theme::colors();
    let entry = &*cx.alloc(collection.entry(k.clone()));
    let state = RowState { row: crate::rx::drag::RowStates::new(zone, k.clone()), this, advance, selection: members, cursor, off };
    let lead = move |cx: &Ctx<'c>| usize::from(checks || touch_checks.is_some_and(|visible| cx[visible]));
    let st = state.clone();
    let is_selected = move |cx: &Ctx<'c>| !is_footer && st.is_selected(cx);
    let st = state.clone();
    let is_off = move |cx: &Ctx<'c>| st.is_disabled(cx);
    let me = GridKey::Row(k.clone());
    // The focused drop button speaks for itself during a keyboard drag.
    let announces_cursor = move |cx: &Ctx<'c>| zone.is_none_or(|zone| !zone.has_keyboard_target(crate::rx::outer(cx)));
    let row_focused = move |cx: &Ctx<'c>| focus.is(cx, &Some(me.clone())) && announces_cursor(cx);
    let kk = k.clone();
    // A filter may move the keyboard cursor while the selected key stays
    // hidden. The active outline shows focus. Only selected rows get a fill.
    let (sel, o) = (is_selected.clone(), is_off.clone());
    let mut line = active_outline(crate::rx::row().role(Role::Row)).min_h_10().border_b_1().border_color(crate::style::Sides::ALL, colors.border)
        .state(State::Disabled, is_off.clone())
        // Focus stays on the table; the focused row (or cell) is announced.
        .aria_active_descendant(row_focused)
        .aria_structure_with(move |cx| {
            let cx = crate::rx::outer(cx);
            rows.follow(cx);
            Structure {
                row_index: rows.place(cx, &kk).map(|i| i + 2),
                level: tree.and_then(|tree| tree.read(cx, |outline| outline.level(&kk))),
                ..Structure::default()
            }
        })
        .when(State::Hover, move |s| s.bg(colors.list_hover))
        .style_with(move |cx, s| {
            if o(cx) { return s.opacity(0.5); }
            let s = if is_footer { s } else { s.cursor_pointer() };
            if sel(cx) { s.bg(colors.accent) } else { s }
        })
        .on(crate::rx::Click, { let k = k.clone(); move |cx, event| {
            let g = GridKey::Row(k.clone());
            crate::rx::enter(cx, this, move |cx| press(cx, g, event, false));
        } });
    if let Some(label) = row_label {
        let key = k.clone();
        line = line.aria_label_with(move |cx| label(crate::rx::outer(cx), collection, &key));
    }
    if selectable_rows && !is_footer { line = line.state(State::Selected, is_selected.clone()); }
    if !is_footer && let Some(href) = row_href.and_then(|href| href(&k)) { line = line.href(href.as_str()); }
    let me = cx.node_ref();
    line = line.node_ref(me);
    if let Some(mounted) = mounted { mounted.remember(cx, &k, me); }
    if let Some(tree) = tree {
        let key = k.clone();
        line = line.aria_set_position_with(move |cx| tree.read(crate::rx::outer(cx), |outline| outline.position(&key)));
        let key = k.clone();
        cx.effect(move |cx| cx[me].map(|el| (el, tree.branch(crate::rx::outer(cx), &key))), move |_, update| {
            if let Some((el, expanded)) = update { crate::graph::set(el.0, crate::graph::Attr::Expanded(expanded)); }
        });
    }
    if on_down {
        line = line.on(crate::rx::MouseDown(crate::events::MouseButton::Left), { let k = k.clone(); move |cx, event| {
            // A press on the row's checkbox is the checkbox's.
            if !super::DownPress::<K>::selects_down() || cx[me].and_then(|r| r.focused_inside()).is_some() { return; }
            let g = GridKey::Row(k.clone());
            crate::rx::enter(cx, this, move |cx| press(cx, g, event, true));
        } });
    }
    if !is_footer && let Some(touch_select) = touch_select {
        let (accepts, begin) = (touch_select.accepts, touch_select.begin);
        let eligibility = k.clone();
        let target = k.clone();
        line = line.on_long_press_when(crate::events::LONG_PRESS_MS, move |cx, touch| {
            touch && zone.is_none_or(|zone| !zone.owns_pointer_press())
                && cx[me].and_then(|row| row.focused_inside()).is_none() && accepts(crate::rx::outer(cx), &eligibility)
        }, move |cx| {
            let key = target.clone();
            crate::rx::enter(cx, this, move |cx| begin(cx, key));
        });
    }
    if let Some(z) = zone {
        line = z.row_with_touch_selection(cx, line, k.clone(), me, touch_select.as_ref().map(|select| select.accepts));
        let key = k.clone();
        line = line.aria_description_with(move |cx| z.hint(crate::rx::outer(cx), &key).unwrap_or_default());
    }
    if checks || touch_checks.is_some() {
        let mut column = check_box().role(if is_treegrid { Role::GridCell } else { Role::Cell }).aria_structure(Structure { col_index: Some(1), ..Structure::default() });
        if !is_footer {
            let (get, set, extend) = (state.clone(), k.clone(), k.clone());
            let mut mine = super::Checkbox::new(Binding::split(move |cx| get.is_selected(cx), move |cx, _| {
                let key = set.clone();
                crate::rx::enter(cx, this, move |cx| toggle(cx, key, false));
            })).on_shift_toggle(move |cx| {
                let key = extend.clone();
                crate::rx::enter(cx, this, move |cx| toggle(cx, key, true));
            }).disabled(is_off.clone()).accessibility_label(crate::strings::KitMessage::SelectRow);
            if let Some(label) = row_label {
                let key = k.clone();
                mine = mine.accessibility_label_with(move |cx| label(crate::rx::outer(cx), collection, &key));
            }
            column = column.on(crate::rx::MouseDown(crate::events::MouseButton::Left), |_, event| event.stop_propagation()).child(mine);
        }
        if let Some(visible) = touch_checks { column = column.style_with(move |cx, s| if cx[visible] { s } else { s.hidden() }); }
        line = line.child(horizontal.freeze(column, ColumnPin::Start));
    }
    for columns in cell_ranges(spans, &k) {
        let i = columns.start;
        let span = columns.len();
        let tree_column = tree.filter(|tree| columns.contains(&tree.column));
        let has_focus = {
            let k = k.clone();
            let columns = columns.clone();
            move |cx: &Ctx<'c>| columns.clone().any(|index| focus.is(cx, &Some(GridKey::Cell(k.clone(), index))))
        };
        let me = GridKey::Cell(k.clone(), i);
        // Text cells cannot contain focus stops. Only custom views and
        // disclosure buttons need a mounted node and child focus history.
        let cell_ref = (views[i].is_some() || tree_column.is_some()).then(|| cx.node_ref());
        let last_child = cell_ref.filter(|_| child_modes[i]).map(|_| &*cx.alloc(core::cell::Cell::new(None)));
        let role = if row_headers[i] || tree_column.is_some() { Role::RowHeader }
            else if is_treegrid { Role::GridCell } else { Role::Cell };
        let active = has_focus.clone();
        let structure = move |leading| Structure { col_index: Some(leading + i + 1), col_span: (span > 1).then_some(span), ..Structure::default() };
        let cell = active_outline(cell_box(columns, widths, aligns, grows).role(role)).text_sm();
        let cell = if let Some(slot) = cell_ref { cell.node_ref(slot) } else { cell };
        let cell = if touch_checks.is_some() { cell.aria_structure_with(move |cx| structure(lead(cx))) }
            else { cell.aria_structure(structure(usize::from(checks))) };
        let mut cell = cell
            .aria_active_descendant(move |cx| active(cx) && announces_cursor(cx))
            .on(crate::rx::Click, { let me = me.clone(); move |cx, event| {
                event.stop_propagation();
                // A click on a control in the cell is the control's.
                if cell_ref.and_then(|slot| cx[slot]).and_then(|c| c.focused_inside()).is_some() { return; }
                let g = me.clone();
                crate::rx::enter(cx, this, move |cx| press(cx, g, event, false));
            } })
            .on(crate::rx::MouseDown(crate::events::MouseButton::Left), { let me = me.clone(); move |cx, event| {
                if !on_down || (touch_select.is_some() && event.touch) { return; }
                event.stop_propagation();
                if !super::DownPress::<K>::selects_down() || cell_ref.and_then(|slot| cx[slot]).and_then(|c| c.focused_inside()).is_some() { return; }
                let g = me.clone();
                crate::rx::enter(cx, this, move |cx| press(cx, g, event, true));
            } })
            // Focus going into a control of the cell: the cell is where focus is.
            .on(crate::rx::FocusWithin, { let me = me.clone(); let has_focus = has_focus.clone(); move |cx, &on| {
                if on && !has_focus(cx) {
                    let g = me.clone();
                    crate::rx::enter(cx, this, move |cx| set_focus(cx, g));
                } else if !on && let (Some(slot), Some(last_child)) = (cell_ref, last_child) && let Some(cell) = cx[slot] && let Some(previous) = previous_control(cell) {
                    last_child.set(Some(previous));
                }
            } });
        if let (Some(slot), Some(last_child)) = (cell_ref, last_child) {
            cell = cell.on(crate::rx::Focus, move |cx, &on| {
                if on && let Some(cell) = cx[slot] {
                    // A programmatic request can focus the cell itself while a
                    // child still holds focus. In that case FocusWithin did not change.
                    let remembered = previous_control(cell).or_else(|| last_child.get());
                    if let Some(control) = cell_destination(cell, remembered, true) { control.focus(); }
                }
            });
        }
        // A key brought focus here: on into the cell's controls, where its
        // column says so; else back to the table from a control it left.
        cx.effect(move |cx| has_focus(cx) && cell_ref.is_none_or(|slot| cx[slot].is_some()), move |cx, now| {
            if !now { return; }
            let Some(first) = steer.take() else { return };
            if let (Some(slot), Some(last_child)) = (cell_ref, last_child)
                && let Some(el) = cx[slot] && let Some(c) = cell_destination(el, last_child.get(), first)
            {
                c.focus();
                return;
            }
            if let Some(root) = crate::rx::outer(cx)[root_ref] && root.focused_inside().is_some() { root.focus(); }
        });
        if let (Some(tree), Some(cell_ref)) = (tree_column, cell_ref) {
            let key = k.clone();
            cell = cell.style_with(move |cx, style| {
                let level = tree.read(crate::rx::outer(cx), |outline| outline.level(&key).unwrap_or(1));
                let inset = crate::style::px(12.0 + 16.0 * level.saturating_sub(1) as f32);
                // (Right to left, the layout mirrors it.)
                style.pl(inset)
            });
            let open_key = k.clone();
            let branch = move |cx: &Ctx<'c>| tree.branch(crate::rx::outer(cx), &open_key);
            let button_key = k.clone();
            let outline = branch.clone();
            let open = branch.clone();
            let button = div().size_6().items_center().justify_center().role(Role::Button)
                .style_with(move |cx, s| {
                    if outline(cx).is_some() && zone.is_none_or(|zone| !zone.has_keyboard_target(crate::rx::outer(cx))) { s } else { s.hidden() }
                })
                .disabled(is_off.clone())
                .aria_label_with(move |cx| {
                    use crate::strings::KitMessage;
                    if branch(cx) == Some(true) { KitMessage::Collapse } else { KitMessage::Expand }
                })
                .aria_labelled_by_ref_with_own(cell_ref)
                .on(crate::rx::MouseDown(crate::events::MouseButton::Left), |_, event| event.stop_propagation())
                .on(crate::rx::Click, move |cx, event| {
                    event.stop_propagation();
                    let key = button_key.clone();
                    crate::rx::enter(cx, this, move |cx| {
                        if let Some(open) = tree.branch(cx, &key) {
                            set_focus(cx, GridKey::Row(key.clone()));
                            tree.set_expanded(cx, key, !open);
                        }
                    });
                })
                .child(crate::rx::show(move |cx| open(cx) == Some(true)).then(|_| crate::rx::icon(crate::components::IconName::ChevronDown).size_4().into())
                    .otherwise(move |_| crate::rx::icon(if rtl { crate::components::IconName::ChevronLeft } else { crate::components::IconName::ChevronRight }).size_4().into()));
            cell = cell.child(div().size_6().flex_shrink_0().child(button));
        }
        if let Some(f) = &texts[i] {
            // Following this row's entry alone.
            let k = k.clone();
            let words = div().min_w_0().child(crate::rx::text(move |cx| f(crate::rx::outer(cx), collection, &k)));
            cell = cell.child(if wraps[i] { words.text_wrap().py_2() } else { words.text_no_wrap().overflow_hidden().text_ellipsis() });
        } else if let Some(f) = &views[i] {
            // SAFETY: its key is `'static`, the rest handles and references.
            let state = unsafe { cx.alloc_state(state.clone()) };
            cell = cell.child(f(cx, entry, state));
        }
        if pins[i] != ColumnPin::Free {
            let sel = is_selected.clone();
            cell = horizontal.freeze(cell, pins[i]).style_with(move |cx, style| {
                if sel(cx) { style.bg(colors.accent) } else { style }
            });
        }
        line = line.child(cell);
    }
    match zone {
        Some(zone) => zone.wrap_row_indicators(line, k),
        None => line,
    }
}

fn previous_control(cell: crate::view::ElementRef) -> Option<crate::view::ElementRef> {
    let previous = crate::graph::with(|graph| graph.focus.previous).flatten().map(crate::view::ElementRef)?;
    (previous != cell && cell.contains(previous)).then_some(previous)
}

fn cell_destination(cell: crate::view::ElementRef, remembered: Option<crate::view::ElementRef>, first: bool) -> Option<crate::view::ElementRef> {
    remembered.filter(|child| {
        cell.focus_stops().0.into_iter().any(|(candidate, enabled)| enabled && candidate == *child)
    }).or_else(|| super::end_control(cell, first))
}

/// The source's order while no column sorts the rows, and a sort of its
/// keys while one does, as the windowed body reads an order: its
/// splices are the source's, per changed entry, until a sort, which reads
/// whole.
struct TableOrder<'b, K: 'static> {
    inner: Box<dyn Order<'b, K> + 'b>,
    sorting: &'b dyn Fn(&Ctx<'b>) -> bool,
    sorted: crate::rx::Derived<'b, Vec<K>>,
    st: RefCell<Synced<K>>,
}

/// Where a [`TableOrder`] last caught up: its own count, the source's,
/// whether a column sorted, the sorted keys and their places, and the
/// count before (to replay the source's splices from).
struct Synced<K> {
    me: u64,
    inner: u64,
    sorting: bool,
    keys: Vec<K>,
    at: Option<BTreeMap<K, usize>>,
    prev: Option<(u64, u64, bool)>,
}

impl<K> Default for Synced<K> {
    fn default() -> Self { Synced { me: 0, inner: 0, sorting: false, keys: Vec::new(), at: None, prev: None } }
}

impl<'b, K: Ord + Clone + 'static> TableOrder<'b, K> {
    /// Catches up (following the source and the sort, in a rule); its
    /// count now.
    fn sync(&self, cx: &Ctx<'b>) -> u64 {
        let sorting = (self.sorting)(cx);
        let inner = self.inner.stamp(cx);
        let mut st = self.st.borrow_mut();
        let moved = if sorting { !st.sorting || st.keys != cx[self.sorted] } else { st.sorting || st.inner != inner };
        if moved || st.me == 0 {
            st.prev = (st.me > 0).then_some((st.me, st.inner, st.sorting));
            st.me += 1;
            st.keys = if sorting { cx[self.sorted].clone() } else { Vec::new() };
            st.at = None;
        }
        st.inner = inner;
        st.sorting = sorting;
        st.me
    }
    fn sorted_now<R>(&self, cx: &Ctx<'b>, f: impl FnOnce(&mut Synced<K>) -> R) -> Option<R> {
        cx.untrack(|cx| self.sync(cx));
        let mut st = self.st.borrow_mut();
        if !st.sorting { return None; }
        Some(f(&mut st))
    }
}

impl<'b, K: Ord + Clone + 'static> craft_planes::host::Order<K, crate::rx::Brand<'b>> for &'b TableOrder<'b, K> {
    fn stamp(&self, cx: &Ctx<'b>) -> u64 { self.sync(cx) }
    fn changed(&self, cx: &Ctx<'b>, _: u64) -> (Option<Vec<K>>, u64) { (None, self.sync(cx)) }
    fn next(&self, cx: &Ctx<'b>, key: &K) -> Option<Option<K>> {
        let i = craft_planes::host::Order::place(self, cx, key)?;
        Some(craft_planes::host::Order::keys_at(self, cx, i + 1, i + 2).pop())
    }
    fn keys(&self, cx: &Ctx<'b>) -> Vec<K> {
        let n = craft_planes::host::Order::len(self, cx);
        craft_planes::host::Order::keys_at(self, cx, 0, n)
    }
    fn is_empty(&self, cx: &Ctx<'b>) -> bool { craft_planes::host::Order::len(self, cx) == 0 }
    fn sort(&self, cx: &Ctx<'b>, keys: &mut Vec<K>) { keys.sort_by_cached_key(|k| craft_planes::host::Order::place(self, cx, k)); }
    fn source_stamp(&self, cx: &Ctx<'b>) -> u64 { self.inner.source_stamp(cx) }
    fn source_changed(&self, cx: &Ctx<'b>, since: u64) -> (Option<Vec<K>>, u64) { self.inner.source_changed(cx, since) }
    fn in_source(&self, cx: &Ctx<'b>, key: &K) -> bool { self.inner.in_source(cx, key) }
    fn len(&self, cx: &Ctx<'b>) -> usize {
        self.sorted_now(cx, |st| st.keys.len()).unwrap_or_else(|| self.inner.len(cx))
    }
    fn keys_at(&self, cx: &Ctx<'b>, a: usize, b: usize) -> Vec<K> {
        self.sorted_now(cx, |st| { let n = st.keys.len(); st.keys[a.min(n)..b.min(n)].to_vec() }).unwrap_or_else(|| self.inner.keys_at(cx, a, b))
    }
    fn place(&self, cx: &Ctx<'b>, key: &K) -> Option<usize> {
        match self.sorted_now(cx, |st| {
            let keys = &st.keys;
            st.at.get_or_insert_with(|| keys.iter().enumerate().map(|(i, k)| (k.clone(), i)).collect()).get(key).copied()
        }) {
            Some(at) => at,
            None => self.inner.place(cx, key),
        }
    }
    fn splices(&self, cx: &Ctx<'b>, since: u64) -> (Option<Vec<Splice<K>>>, u64) {
        let now = cx.untrack(|cx| self.sync(cx));
        let st = self.st.borrow();
        if since == now { return (Some(Vec::new()), now); }
        match st.prev {
            Some((was, inner, false)) if was == since && !st.sorting => (self.inner.splices(cx, inner).0, now),
            _ => (None, now),
        }
    }
}

/// The table's row extents, as paging reads them.
struct Extents<'x, 'b, K: 'static> {
    handle: TableViewport<'b, K>,
    cx: &'x Ctx<'b>,
}

impl<K: Ord + Clone + 'static> collection::Extents<K> for Extents<'_, '_, K> {
    fn extent(&self, key: &K) -> Option<(f32, f32)> {
        match self.handle {
            TableViewport::Window(window) => window.extent(self.cx, key),
            TableViewport::Groups(rows) => {
                let row = rows.elements.borrow().get(key).copied()?.bounds();
                Some((row.y - self.cx[rows.content].y, row.height))
            }
        }
    }
    fn viewport(&self) -> f32 {
        match self.handle { TableViewport::Window(window) => window.viewport_height(self.cx), TableViewport::Groups(rows) => self.cx[rows.viewport].height }
    }
    fn content(&self) -> f32 {
        match self.handle { TableViewport::Window(window) => window.content_height(self.cx), TableViewport::Groups(rows) => self.cx[rows.content].height }
    }
}

/// A selection over a grid's keys: its rows, as the keys handle them.
trait GridKeys<K> {
    type Out;
    fn map_keys(&self) -> Self::Out;
}

impl<K: Ord + Clone> GridKeys<K> for Picked<K> {
    type Out = Picked<GridKey<K>>;
    fn map_keys(&self) -> Picked<GridKey<K>> {
        match self { Picked::All => Picked::All, Picked::Keys(keys) => keys.iter().cloned().map(GridKey::Row).collect() }
    }
}

impl<K: Ord + Clone> GridKeys<K> for SelectionLogic<K> {
    type Out = SelectionLogic<GridKey<K>>;
    fn map_keys(&self) -> SelectionLogic<GridKey<K>> {
        SelectionLogic { mode: self.mode, behavior: self.behavior, disabled_behavior: self.disabled_behavior, disallow_empty: self.disallow_empty, anchor: self.anchor.clone().map(GridKey::Row), current: self.current.clone().map(GridKey::Row) }
    }
}

/// Back from a grid's keys to its rows'.
trait RowKeys<K> {
    type Out;
    fn unmap_keys(&self) -> Self::Out;
}

impl<K: Ord + Clone> RowKeys<K> for Picked<GridKey<K>> {
    type Out = Picked<K>;
    fn unmap_keys(&self) -> Picked<K> {
        match self { Picked::All => Picked::All, Picked::Keys(keys) => keys.iter().filter_map(|g| g.row().cloned()).collect() }
    }
}

impl<K: Ord + Clone> RowKeys<K> for SelectionLogic<GridKey<K>> {
    type Out = SelectionLogic<K>;
    fn unmap_keys(&self) -> SelectionLogic<K> {
        SelectionLogic { mode: self.mode, behavior: self.behavior, disabled_behavior: self.disabled_behavior, disallow_empty: self.disallow_empty, anchor: self.anchor.as_ref().and_then(|g| g.row().cloned()), current: self.current.as_ref().and_then(|g| g.row().cloned()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_heading_sorts_up_then_down_then_not() {
        assert_eq!(next_sort(None), Some(SortOrder::Ascending));
        assert_eq!(next_sort(Some(SortOrder::Ascending)), Some(SortOrder::Descending));
        assert_eq!(next_sort(Some(SortOrder::Descending)), None);
    }
}
