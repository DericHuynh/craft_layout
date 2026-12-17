use super::{Binding, Bound, Ctx, IntoBinding, IntoView, Ui, View, div};
use crate::style::{StyleRefinement, Styled};
use crate::rx::{Entry, Shown};
use crate::a11y::{Role, State};
use crate::rx::Text;
use crate::style::Align;
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::boxed::Box;
use alloc::vec::Vec;
use crate::rx::{Keyed, Nested};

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


/// A text cell: given the collection and a row's key, its words (read in
/// a rule, following what the column reads of that entry).
type CellText<'b, K, V> = Box<dyn Fn(&Ctx<'b>, Keyed<'b, K, V>, &K) -> Text + 'b>;
type CellView<'b, K, V> = Box<dyn for<'c> Fn(&mut crate::rx::Sub<'c, 'b>, &'c Entry<'b, K, V>) -> View<'c> + 'b>;
/// How two rows compare (by key: a field column compares its field).
type Sorter<'b, K, V> = Box<dyn Fn(&Ctx<'b>, Keyed<'b, K, V>, &K, &K) -> core::cmp::Ordering + 'b>;

/// A column of a [`Table`] of `V`s keyed by `K`, made in
/// [`Table::column`] from [`Columns`].
pub struct Column<'b, K: 'static, V: 'static> {
    name: Text,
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
}

/// What [`Table::column`] makes a column from: it knows the table's row
/// types, so a cell's closure needs no annotation.
pub struct Columns<'b, K, V>(core::marker::PhantomData<(&'b (), fn() -> (K, V))>);

impl<'b, K: Ord + Clone + 'static, V: 'static> Columns<'b, K, V> {
    fn column(name: Text, text: Option<CellText<'b, K, V>>, view: Option<CellView<'b, K, V>>, natural: Option<Sorter<'b, K, V>>) -> Column<'b, K, V> {
        Column { name, text, view, sort: None, natural, width: 160.0, min: 40.0, max: f32::INFINITY, grow: 0.0, align: Align::Start, wrap: false }
    }
    /// A column named `name` whose cells are `text` of each row's value
    /// (`|_, issue| Text::data(issue.title.clone())`): a cell follows its
    /// whole entry, and runs again for an edit of any of its fields.
    pub fn text<L: Into<Text>>(self, name: impl Into<Text>, text: impl Fn(&Ctx<'b>, &V) -> L + 'b) -> Column<'b, K, V> {
        Self::column(name.into(), Some(Box::new(move |cx, rows, key| match cx.get(rows, key) { Some(v) => text(cx, v).into(), None => Text::default() })), None, None)
    }
    /// A column named `name` whose cells are views of each row (a badge,
    /// a button), built once from its entry: `cx[entry]` reads the row's
    /// value, following it.
    pub fn view(self, name: impl Into<Text>, view: impl for<'c> Fn(&mut crate::rx::Sub<'c, 'b>, &'c Entry<'b, K, V>) -> View<'c> + 'b) -> Column<'b, K, V> {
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
}

/// A table.
///
/// Rows of data in columns, after the kit's `Table` and `DataTable`: a
/// header that stays while the rows scroll under it, columns that sort
/// (a press on a sortable heading sorts up, then down, then back), widths
/// a drag on a heading's edge changes within the column's bounds, and a
/// selected row: a click selects one, Up and Down move the selection
/// (Home and End to the ends), Enter runs the table's action on it. A
/// cell keeps to one line unless its column wraps ([`Column::wrap`]).
///
/// Its rows are a collection's entries, all or a selection of them
/// (`Table::new(issues)`, `Table::new(cx.filter(issues, ..))`), keyed as
/// the collection is: a sort moves them, a cell is built once per row and
/// follows its own entry alone (an edit redraws that row's cells, not the
/// table), and the selection is the row's key.
///
/// With [`Table::checked`] a column of checkboxes leads: each checks its
/// row, Space checks the selected one, and the heading's checks every row
/// shown (or none; some is shown as mixed). Shift+click and Shift+Up or
/// Down check the inclusive run of rows from the anchor (the row last
/// selected without Shift) to the row reached, in place of the rows
/// checked before; each step measures from the same anchor. With no rows,
/// it says so ([`Table::empty`]).
pub struct Table<'b, K: 'static, V: 'static> {
    collection: Keyed<'b, K, V>,
    /// The keys shown, in the source's order.
    keys: Box<dyn Fn(&Ctx<'b>) -> Vec<K> + 'b>,
    columns: Vec<Column<'b, K, V>>,
    selected: Option<Binding<'b, Option<K>>>,
    sort: Option<Binding<'b, Option<(usize, SortOrder)>>>,
    on_activate: Option<Box<dyn Fn(&mut Ui<'b>, &K) + 'b>>,
    on_row_click: Option<Box<dyn Fn(&mut Ui<'b>, &K) + 'b>>,
    checked: Option<Binding<'b, Vec<K>>>,
    empty: Option<Text>,
    name: Option<Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<'b, K: 'static, V: 'static> Styled for Table<'b, K, V> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, K: Ord + Clone + 'static, V: 'static> Table<'b, K, V> {
    /// A table of `rows`: a collection (`cx.keyed()`), or a selection of
    /// one (`cx.filter`, `cx.sort_by`, `cx.first`), in its order until a
    /// column sorts it.
    pub fn new(rows: impl Shown<'b, K, V> + 'b) -> Self {
        Table { collection: rows.source(), keys: Box::new(move |cx| rows.keys(cx)), columns: Vec::new(), selected: None, sort: None, on_activate: None, on_row_click: None, checked: None, empty: None, name: None, id: None, style: StyleRefinement::default() }
    }
    /// A column, made from [`Columns`]:
    /// `.column(|c| c.field(Msg::Title, |issue| issue.title).sortable().width(px(240.0)))`.
    pub fn column(mut self, make: impl FnOnce(Columns<'b, K, V>) -> Column<'b, K, V>) -> Self { self.columns.push(make(Columns(core::marker::PhantomData))); self }
    /// The selected row's key, kept where the app says.
    pub fn selected(mut self, key: impl IntoBinding<'b, Option<K>>) -> Self { self.selected = Some(key.into_binding()); self }
    /// The sort (a column's index and its order), kept where the app says.
    pub fn sort(mut self, sort: impl IntoBinding<'b, Option<(usize, SortOrder)>>) -> Self { self.sort = Some(sort.into_binding()); self }
    /// Runs `f` with the key of the row Enter activates.
    pub fn on_activate(mut self, f: impl Fn(&mut Ui<'b>, &K) + 'b) -> Self { self.on_activate = Some(Box::new(f)); self }
    /// Runs `f` with the key of a row clicked (after it is selected).
    pub fn on_row_click(mut self, f: impl Fn(&mut Ui<'b>, &K) + 'b) -> Self { self.on_row_click = Some(Box::new(f)); self }
    /// A leading column of checkboxes over the keys of the rows checked,
    /// kept where the app says.
    pub fn checked(mut self, keys: impl IntoBinding<'b, Vec<K>>) -> Self { self.checked = Some(keys.into_binding()); self }
    /// What it says while it has no rows (else "No rows").
    pub fn empty(mut self, text: impl Into<Text>) -> Self { self.empty = Some(text.into()); self }
}

impl<'b, K: Ord + Clone + 'static, V: 'static> From<Table<'b, K, V>> for View<'b> {
    fn from(mut table: Table<'b, K, V>) -> View<'b> {
        let style = core::mem::take(&mut table.style);
        super::restyle(crate::rx::view(move |cx| {
            let Table { collection, keys, columns, selected, sort, on_activate, on_row_click, checked, empty, name, id, style: _ } = table;
            let on_row_click: Option<&'b dyn Fn(&mut Ui<'b>, &K)> = match on_row_click { Some(f) => Some(&**cx.alloc(f)), None => None };
            let checked: Option<Bound<'b, Vec<K>>> = checked.map(|c| cx.place(c));
            let selected: Bound<'b, Option<K>> = cx.place(selected.unwrap_or_else(|| Binding::own(None)));
            let sort: Bound<'b, Option<(usize, SortOrder)>> = cx.place(sort.unwrap_or_else(|| Binding::own(None)));
            let on_activate: Option<&'b dyn Fn(&mut Ui<'b>, &K)> = match on_activate { Some(f) => Some(&**cx.alloc(f)), None => None };
            let this = cx.this();
            // The columns' widths: as given (even outside their bounds) until
            // a drag, which keeps each within them.
            let widths = cx.input(columns.iter().map(|c| c.width).collect::<Vec<_>>());
            let bounds: &'b [(f32, f32)] = cx.alloc(columns.iter().map(|c| (c.min, c.max)).collect::<Vec<_>>());
            let wraps: &'b [bool] = cx.alloc(columns.iter().map(|c| c.wrap).collect::<Vec<_>>());
            let (names, aligns, sorters, texts, views, grows): (Vec<Text>, Vec<Align>, Vec<_>, Vec<_>, Vec<_>, Vec<f32>) = {
                let mut out = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
                for c in columns { out.0.push(c.name); out.1.push(c.align); out.2.push(c.sort); out.3.push(c.text); out.4.push(c.view); out.5.push(c.grow); }
                out
            };
            let sorters: &'b [Option<Sorter<'b, K, V>>] = cx.alloc(sorters);
            let texts: &'b [Option<CellText<'b, K, V>>] = cx.alloc(texts);
            let views: &'b [Option<CellView<'b, K, V>>] = cx.alloc(views);
            let aligns: &'b [Align] = cx.alloc(aligns);
            let grows: &'b [f32] = cx.alloc(grows);
            // The keys in order: the source's, or a column's sort of them
            // (stable: equal rows keep the source's order). Unsorted, an
            // entry's edit does not touch it.
            let order = cx.derive(move |cx| {
                let mut list = keys(cx);
                if let Some((column, way)) = cx[sort] && let Some(Some(by)) = sorters.get(column) {
                    list.sort_by(|a, b| { let o = by(cx, collection, a, b); if way == SortOrder::Descending { o.reverse() } else { o } });
                }
                list
            });
            // The rules a shift extends a run of checked rows by (React
            // Aria's `extendSelection`): its anchor is the row last
            // selected without it.
            let logic: &'b core::cell::RefCell<crate::rx::collection::SelectionLogic<K>> = cx.alloc(core::cell::RefCell::new(crate::rx::collection::SelectionLogic::new(crate::rx::collection::Mode::Multiple)));
            // Selects the row `k`: with Shift, checking the run from the
            // anchor to it (and keeping rows checked outside the run it
            // replaces); else it becomes the anchor.
            let select = crate::rx::callback_with(move |cx, (k, shift): (K, bool)| {
                match checked.filter(|_| shift) {
                    Some(checked) => {
                        let mut l = logic.borrow_mut();
                        if l.anchor.is_none() { l.anchor = cx[selected].clone(); l.current = l.anchor.clone(); }
                        let mut picked: crate::rx::collection::Picked<K> = cx[checked].iter().cloned().collect();
                        l.extend(&mut picked, &k, cx[order].as_slice(), |_| true);
                        let run: Vec<K> = cx[order].iter().filter(|r| picked.has(r, |_| true)).cloned().collect();
                        drop(l);
                        if cx[checked] != run { cx[checked] = run; }
                    }
                    None => { let mut l = logic.borrow_mut(); l.anchor = Some(k.clone()); l.current = Some(k.clone()); }
                }
                cx[selected] = Some(k);
            });
            let select: crate::rx::CallbackWith<'b, 'b, (K, bool)> = cx.alloc(select);
            let colors = crate::theme::colors();
            // A cell of column `i`: its width (the least, for one that
            // grows) and its alignment.
            fn cell_box<'a: 'c, 'c>(i: usize, widths: crate::rx::Input<'a, Vec<f32>>, aligns: &'c [Align], grows: &'c [f32]) -> crate::rx::Element<'c> {
                let widths: crate::rx::Input<'c, Vec<f32>> = widths.within();
                let cell = div().flex_row().items_center().px_3().overflow_hidden().flex_shrink_0();
                let grow = grows[i];
                let cell = if grow > 0.0 { cell.flex_grow_by(grow) } else { cell.min_w_0() };
                cell.style_with(move |cx, s| {
                        let w = crate::style::px(cx[widths][i]);
                        let s = if grow > 0.0 { s.min_w(w) } else { s.w(w) };
                        match aligns[i] { Align::Center => s.justify_center(), Align::End => s.justify_end(), _ => s }
                    })
            }
            // The checkbox column's cell.
            fn check_box<'c>() -> crate::rx::Element<'c> {
                div().w(crate::style::px(CHECK)).flex_shrink_0().flex_row().items_center().justify_center()
                    // Its click checks; it does not select the row.
                    .on(crate::rx::Click, |_, event| event.stop_propagation())
            }
            // The header: a heading per column, sortable ones pressable,
            // each with a grip at its end to change its width.
            let mut header = crate::rx::row().role(Role::Row).h_10().border_b_1().border_color(crate::style::Sides::ALL, colors.border).bg(colors.muted.opacity(0.4));
            if let Some(checked) = checked {
                // Every row shown checked (none shown: not), or some.
                let all = move |cx: &Ctx<'b>| { let shown = &cx[order]; !shown.is_empty() && shown.iter().all(|k| cx[checked].contains(k)) };
                let some = move |cx: &Ctx<'b>| cx[order].iter().any(|k| cx[checked].contains(k));
                let every = super::Checkbox::new(Binding::split(all, move |cx, on| {
                    let shown = cx[order].clone();
                    let mut keys = cx[checked].clone();
                    keys.retain(|k| !shown.contains(k));
                    if on { keys.extend(shown); }
                    cx[checked] = keys;
                })).indeterminate(move |cx| some(cx) && !all(cx)).accessibility_label(crate::strings::KitMessage::SelectAllRows);
                header = header.child(check_box().role(Role::ColumnHeader).child(every));
            }
            for (i, heading) in names.into_iter().enumerate() {
                let sortable = sorters[i].is_some();
                let way = move |cx: &Ctx<'b>| cx[sort].and_then(|(c, w)| (c == i).then_some(w));
                let mut cell = cell_box(i, widths, aligns, grows).role(Role::ColumnHeader).aria_label(heading.clone()).text_sm().font_medium().text_color(colors.muted_foreground)
                    .child(div().min_w_0().text_no_wrap().overflow_hidden().text_ellipsis().child(heading.element()));
                if sortable {
                    cell = cell.focusable().cursor_pointer().gap_1()
                        .aria_value_text(move |cx| match way(cx) {
                            Some(SortOrder::Ascending) => Text::from(crate::strings::KitMessage::SortedAscending),
                            Some(SortOrder::Descending) => Text::from(crate::strings::KitMessage::SortedDescending),
                            None => Text::default(),
                        })
                        .when(State::Hover, move |s| s.text_color(colors.foreground))
                        .on(crate::rx::Click, move |cx, _| { let now = way(cx); cx[sort] = next_sort(now).map(|w| (i, w)); })
                        .on(crate::rx::KeyDown, move |cx, event| if matches!(event.key, crate::events::Key::Enter | crate::events::Key::Space) { let now = way(cx); cx[sort] = next_sort(now).map(|w| (i, w)); event.stop_propagation(); })
                        .child(div().size_4().child(crate::rx::show(move |cx| way(cx).is_some()).then(move |_| {
                            div().child(crate::rx::show(move |cx| way(crate::rx::outer(cx)) == Some(SortOrder::Ascending))
                                .then(|_| crate::rx::icon(crate::components::IconName::ChevronUp).into())
                                .otherwise(|_| crate::rx::icon(crate::components::IconName::ChevronDown).into())).into()
                        })));
                }
                // The width grip, over the heading's end.
                let from = cx.input(0.0f32);
                let grip = div().w(crate::style::px(6.0)).h_full().cursor(crate::style::Cursor::ColResize)
                    .role(Role::Separator).aria_label(crate::strings::KitMessage::ResizeHandle)
                    .on(crate::rx::Click, |_, event| event.stop_propagation())
                    .on(crate::rx::Drag, move |cx, event| {
                        use crate::events::DragPhase;
                        match event.phase {
                            DragPhase::Start => cx[from] = cx[widths][i],
                            DragPhase::Move => { let (lo, hi) = bounds[i]; let w = (cx[from] + event.delta.0).clamp(lo, hi); if cx[widths][i] != w { cx[widths][i] = w; } }
                            _ => {}
                        }
                    })
                    .place(crate::rx::At::overlay(|at| at.right(crate::style::px(-3.0)).top(crate::style::px(0.0))));
                header = header.child(cell.child(grip));
            }
            // The rows, keyed, windowed: only those near the viewport mount
            // (a table of thousands), each built once and moved by a sort.
            let body = crate::rx::for_each(move |cx| cx[order].clone()).key(|k: &K| k.clone()).virtualized(cx, ROW, move |row| {
                let k = row.cx[row.item].clone();
                let entry = &*row.cx.alloc(collection.entry(k.clone()));
                let is_selected = { let k = k.clone(); row.cx.reader(move |cx| cx[selected].as_ref() == Some(&k)) };
                let mut line = crate::rx::row().role(Role::Row).min_h_10().border_b_1().border_color(crate::style::Sides::ALL, colors.border).cursor_pointer()
                    .state(State::Selected, is_selected.clone())
                    // Focus stays on the table; the highlighted row is announced.
                    .aria_active_descendant({ let is_selected = is_selected.clone(); move |cx| is_selected(cx) })
                    .when(State::Hover, move |s| s.bg(colors.list_hover))
                    .style_with(move |cx, s| if is_selected(cx) { s.bg(colors.accent) } else { s })
                    .on(crate::rx::Click, { let k = k.clone(); move |cx, event| {
                        // A shift-click extends a run; it activates nothing.
                        let shift = event.modifiers.shift && checked.is_some();
                        select(cx.nested(), (k.clone(), shift));
                        if shift { return; }
                        if let Some(f) = on_row_click { let k = k.clone(); crate::rx::enter(cx, this, move |cx| f(cx, &k)); }
                    } });
                if let Some(checked) = checked {
                    let (get, set) = (k.clone(), k.clone());
                    let mine = super::Checkbox::new(Binding::split(move |cx| cx[checked].contains(&get), move |cx, on| {
                        let mut keys = cx[checked].clone();
                        keys.retain(|x| *x != set);
                        if on { keys.push(set.clone()); }
                        cx[checked] = keys;
                    })).accessibility_label(crate::strings::KitMessage::SelectRow);
                    line = line.state(State::Checked, { let k = k.clone(); row.cx.reader(move |cx| cx[checked].contains(&k)) })
                        .child(check_box().role(Role::Cell).child(mine));
                }
                for i in 0..texts.len() {
                    let mut cell = cell_box(i, widths, aligns, grows).role(Role::Cell).text_sm();
                    if let Some(f) = &texts[i] {
                        // Following this row's entry alone.
                        let k = k.clone();
                        let words = div().min_w_0().child(crate::rx::text(move |cx| f(crate::rx::outer(cx), collection, &k)));
                        cell = cell.child(if wraps[i] { words.text_wrap().py_2() } else { words.text_no_wrap().overflow_hidden().text_ellipsis() });
                    } else if let Some(f) = &views[i] {
                        cell = cell.child(f(row.cx, entry));
                    }
                    line = line.child(cell);
                }
                line.into()
            });
            let rows = body.handle();
            // Up and Down move the selection, shown; Enter activates it.
            let mut root = crate::rx::column().size_full().role(Role::Table).focusable().overflow_hidden()
                .on(crate::rx::KeyDown, move |cx, event| {
                    use crate::events::Key;
                    let keys = cx[order].clone();
                    if keys.is_empty() { return; }
                    let at = cx[selected].as_ref().and_then(|k| keys.iter().position(|x| x == k));
                    let to = match event.key {
                        Key::Down => Some(at.map_or(0, |a| (a + 1).min(keys.len() - 1))),
                        Key::Up => Some(at.map_or(0, |a| a.saturating_sub(1))),
                        Key::Home => Some(0),
                        Key::End => Some(keys.len() - 1),
                        // Space checks the selected row, or unchecks it.
                        Key::Space if checked.is_some() => {
                            if let (Some(checked), Some(k)) = (checked, cx[selected].clone()) {
                                let mut keys = cx[checked].clone();
                                if let Some(at) = keys.iter().position(|x| *x == k) { keys.remove(at); } else { keys.push(k); }
                                cx[checked] = keys;
                            }
                            None
                        }
                        Key::Enter => {
                            if let (Some(f), Some(k)) = (on_activate, cx[selected].clone()) {
                                crate::rx::enter(cx, this, move |cx| f(cx, &k));
                            }
                            event.stop_propagation();
                            return;
                        }
                        _ => return,
                    };
                    if let Some(to) = to {
                        select(cx.nested(), (keys[to].clone(), event.modifiers.shift && checked.is_some()));
                        rows.scroll_to(cx, &keys[to], crate::rx::Align::Nearest);
                    }
                    event.stop_propagation();
                })
                .child(header)
                .child(div().w_full().min_h_0().child(body.size_full()).flex_1()
                    .style_with(move |cx, s| if cx[order].is_empty() { s.hidden() } else { s }))
                .child(div().w_full().p_6().flex_row().justify_center().text_sm().text_color(colors.muted_foreground)
                    .role(Role::Text)
                    .style_with(move |cx, s| if cx[order].is_empty() { s } else { s.hidden() })
                    .child(empty.unwrap_or_else(|| Text::from(crate::strings::KitMessage::NoRows)).element()));
            if let Some(name) = name { root = root.aria_label(name); }
            root.id = id;
            root
        }), style)
    }
}

impl<'b, K: Ord + Clone + 'static, V: 'static> IntoView<'b> for Table<'b, K, V> { fn into_view(self) -> View<'b> { self.into() } }

controls! {
    { ['b, K: Ord + Clone + 'static, V: 'static] Table<'b, K, V> => id: id; label: name }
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
