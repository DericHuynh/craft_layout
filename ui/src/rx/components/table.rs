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
use crate::rx::{Keyed};

/// A row's height (`h_10`): the windowed body's estimate, exact.
const ROW: f32 = 40.0;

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
    align: Align,
}

/// What [`Table::column`] makes a column from: it knows the table's row
/// types, so a cell's closure needs no annotation.
pub struct Columns<'b, K, V>(core::marker::PhantomData<(&'b (), fn() -> (K, V))>);

impl<'b, K: Ord + Clone + 'static, V: 'static> Columns<'b, K, V> {
    fn column(name: Text, text: Option<CellText<'b, K, V>>, view: Option<CellView<'b, K, V>>, natural: Option<Sorter<'b, K, V>>) -> Column<'b, K, V> {
        Column { name, text, view, sort: None, natural, width: 160.0, min: 40.0, max: f32::INFINITY, align: Align::Start }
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
    /// Where its cells' content sits across it (`Align::End` for
    /// numbers); at its start by default.
    pub fn align(mut self, align: Align) -> Self { self.align = align; self }
}

/// A table.
///
/// Rows of data in columns, after the kit's `Table` and `DataTable`: a
/// header that stays while the rows scroll under it, columns that sort
/// (a press on a sortable heading sorts up, then down, then back), widths
/// a drag on a heading's edge changes within the column's bounds, and a
/// selected row: a click selects one, Up and Down move the selection
/// (Home and End to the ends), Enter runs the table's action on it.
///
/// Its rows are a collection's entries, all or a selection of them
/// (`Table::new(issues)`, `Table::new(cx.filter(issues, ..))`), keyed as
/// the collection is: a sort moves them, a cell is built once per row and
/// follows its own entry alone (an edit redraws that row's cells, not the
/// table), and the selection is the row's key.
pub struct Table<'b, K: 'static, V: 'static> {
    collection: Keyed<'b, K, V>,
    /// The keys shown, in the source's order.
    keys: Box<dyn Fn(&Ctx<'b>) -> Vec<K> + 'b>,
    columns: Vec<Column<'b, K, V>>,
    selected: Option<Binding<'b, Option<K>>>,
    sort: Option<Binding<'b, Option<(usize, SortOrder)>>>,
    on_activate: Option<Box<dyn Fn(&mut Ui<'b>, &K) + 'b>>,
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
        Table { collection: rows.source(), keys: Box::new(move |cx| rows.keys(cx)), columns: Vec::new(), selected: None, sort: None, on_activate: None, name: None, id: None, style: StyleRefinement::default() }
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
}

impl<'b, K: Ord + Clone + 'static, V: 'static> From<Table<'b, K, V>> for View<'b> {
    fn from(mut table: Table<'b, K, V>) -> View<'b> {
        let style = core::mem::take(&mut table.style);
        super::restyle(crate::rx::view(move |cx| {
            let Table { collection, keys, columns, selected, sort, on_activate, name, id, style: _ } = table;
            let selected: Bound<'b, Option<K>> = cx.place(selected.unwrap_or_else(|| Binding::own(None)));
            let sort: Bound<'b, Option<(usize, SortOrder)>> = cx.place(sort.unwrap_or_else(|| Binding::own(None)));
            let on_activate: Option<&'b dyn Fn(&mut Ui<'b>, &K)> = match on_activate { Some(f) => Some(&**cx.alloc(f)), None => None };
            let this = cx.this();
            // The columns' widths: as given (even outside their bounds) until
            // a drag, which keeps each within them.
            let widths = cx.input(columns.iter().map(|c| c.width).collect::<Vec<_>>());
            let bounds: &'b [(f32, f32)] = cx.alloc(columns.iter().map(|c| (c.min, c.max)).collect::<Vec<_>>());
            let (names, aligns, sorters, texts, views): (Vec<Text>, Vec<Align>, Vec<_>, Vec<_>, Vec<_>) = {
                let mut out = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
                for c in columns { out.0.push(c.name); out.1.push(c.align); out.2.push(c.sort); out.3.push(c.text); out.4.push(c.view); }
                out
            };
            let sorters: &'b [Option<Sorter<'b, K, V>>] = cx.alloc(sorters);
            let texts: &'b [Option<CellText<'b, K, V>>] = cx.alloc(texts);
            let views: &'b [Option<CellView<'b, K, V>>] = cx.alloc(views);
            let aligns: &'b [Align] = cx.alloc(aligns);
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
            let colors = crate::theme::colors();
            // A cell of column `i`: its width and its alignment.
            fn cell_box<'a: 'c, 'c>(i: usize, widths: crate::rx::Input<'a, Vec<f32>>, aligns: &'c [Align]) -> crate::rx::Element<'c> {
                let widths: crate::rx::Input<'c, Vec<f32>> = widths.within();
                div().flex_row().items_center().px_3().min_w_0().overflow_hidden()
                    .style_with(move |cx, s| {
                        let s = s.w(crate::style::px(cx[widths][i]));
                        match aligns[i] { Align::Center => s.justify_center(), Align::End => s.justify_end(), _ => s }
                    })
            }
            // The header: a heading per column, sortable ones pressable,
            // each with a grip at its end to change its width.
            let mut header = crate::rx::row().role(Role::Row).h_10().border_b_1().border_color(crate::style::Sides::ALL, colors.border).bg(colors.muted.opacity(0.4));
            for (i, heading) in names.into_iter().enumerate() {
                let sortable = sorters[i].is_some();
                let way = move |cx: &Ctx<'b>| cx[sort].and_then(|(c, w)| (c == i).then_some(w));
                let mut cell = cell_box(i, widths, aligns).role(Role::ColumnHeader).aria_label(heading.clone()).text_sm().font_medium().text_color(colors.muted_foreground)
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
                header = header.child(cell.child(grip).flex_shrink_0());
            }
            // The rows, keyed, windowed: only those near the viewport mount
            // (a table of thousands), each built once and moved by a sort.
            let body = crate::rx::for_each(move |cx| cx[order].clone()).key(|k: &K| k.clone()).virtualized(cx, ROW, move |row| {
                let k = row.cx[row.item].clone();
                let entry = &*row.cx.alloc(collection.entry(k.clone()));
                let is_selected = { let k = k.clone(); row.cx.reader(move |cx| cx[selected].as_ref() == Some(&k)) };
                let mut line = crate::rx::row().role(Role::Row).h_10().border_b_1().border_color(crate::style::Sides::ALL, colors.border).cursor_pointer()
                    .state(State::Selected, is_selected.clone())
                    .when(State::Hover, move |s| s.bg(colors.list_hover))
                    .style_with(move |cx, s| if is_selected(cx) { s.bg(colors.accent) } else { s })
                    .on(crate::rx::Click, { let k = k.clone(); move |cx, _| cx[selected] = Some(k.clone()) });
                for i in 0..texts.len() {
                    let mut cell = cell_box(i, widths, aligns).role(Role::Cell).text_sm();
                    if let Some(f) = &texts[i] {
                        // Following this row's entry alone.
                        let k = k.clone();
                        cell = cell.child(div().min_w_0().text_no_wrap().overflow_hidden().text_ellipsis().child(crate::rx::text(move |cx| f(crate::rx::outer(cx), collection, &k))));
                    } else if let Some(f) = &views[i] {
                        cell = cell.child(f(row.cx, entry));
                    }
                    line = line.child(cell.flex_shrink_0());
                }
                let _ = this;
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
                        cx[selected] = Some(keys[to].clone());
                        rows.scroll_to(cx, &keys[to], crate::rx::Align::Nearest);
                    }
                    event.stop_propagation();
                })
                .child(header)
                .child(div().w_full().min_h_0().child(body.size_full()).flex_1());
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
