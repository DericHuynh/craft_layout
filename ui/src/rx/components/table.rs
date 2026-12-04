//! Rows of data in columns, after the kit's `Table` and `DataTable`: a
//! header that stays while the rows scroll under it, columns that sort
//! (a press on a sortable heading sorts up, then down, then back), widths
//! a drag on a heading's edge changes within the column's bounds, and a
//! selected row: a click selects one, Up and Down move the selection
//! (Home and End to the ends), Enter runs the table's action on it.
//!
//! Rows are keyed (`Table::new(rows, key)`): a sort moves them, a cell is
//! built once per row, and the selection is the row's key.

use super::{Binding, Bound, Ctx, IntoBinding, IntoView, ScrollArea, Ui, View, div};
use crate::a11y::{Role, State};
use crate::rx::Text;
use crate::style::Align;
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;

/// Which way a column sorts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SortOrder { Ascending, Descending }

/// The next sort of a column pressed while it sorts `now`: up, down, none.
pub(crate) fn next_sort(now: Option<SortOrder>) -> Option<SortOrder> {
    match now { None => Some(SortOrder::Ascending), Some(SortOrder::Ascending) => Some(SortOrder::Descending), Some(SortOrder::Descending) => None }
}


type CellText<'b, T> = Box<dyn Fn(&Ctx, &T) -> Text + 'b>;
type CellView<'b, T> = Box<dyn for<'c> Fn(&mut crate::rx::Sub<'c, 'b>, &T) -> View<'c> + 'b>;

/// A column of a [`Table`].
pub struct Column<'b, T> {
    name: Text,
    text: Option<CellText<'b, T>>,
    view: Option<CellView<'b, T>>,
    sort: Option<Box<dyn Fn(&T, &T) -> core::cmp::Ordering + 'b>>,
    width: f32,
    min: f32,
    max: f32,
    align: Align,
}

impl<'b, T: 'static> Column<'b, T> {
    /// A column named `name` whose cells are `text` of each row.
    pub fn new<L: Into<Text>>(name: impl Into<Text>, text: impl Fn(&Ctx, &T) -> L + 'b) -> Self {
        Column { name: name.into(), text: Some(Box::new(move |cx, row| text(cx, row).into())), view: None, sort: None, width: 160.0, min: 40.0, max: f32::INFINITY, align: Align::Start }
    }
    /// A column named `name` whose cells are views of each row (a badge,
    /// a button).
    pub fn view(name: impl Into<Text>, view: impl for<'c> Fn(&mut crate::rx::Sub<'c, 'b>, &T) -> View<'c> + 'b) -> Self {
        Column { name: name.into(), text: None, view: Some(Box::new(view)), sort: None, width: 160.0, min: 40.0, max: f32::INFINITY, align: Align::Start }
    }
    /// Sortable, rows ordered by `by`.
    pub fn sort_by(mut self, by: impl Fn(&T, &T) -> core::cmp::Ordering + 'b) -> Self { self.sort = Some(Box::new(by)); self }
    /// Sortable by the key `by` gives a row.
    pub fn sort_by_key<K: Ord>(self, by: impl Fn(&T) -> K + 'b) -> Self { self.sort_by(move |a, b| by(a).cmp(&by(b))) }
    /// Its starting width.
    pub fn width(mut self, width: f32) -> Self { self.width = width; self }
    /// The widths a drag may give it (its starting width stays as given).
    pub fn width_range(mut self, min: f32, max: f32) -> Self { self.min = min; self.max = max.max(min); self }
    /// Where its cells' content sits across it (`Align::End` for
    /// numbers); at its start by default.
    pub fn align(mut self, align: Align) -> Self { self.align = align; self }
}

/// A table ([module docs](self)).
pub struct Table<'b, T: 'static, K: 'static> {
    rows: Box<dyn Fn(&Ctx) -> Vec<T> + 'b>,
    key: Box<dyn Fn(&T) -> K + 'b>,
    columns: Vec<Column<'b, T>>,
    selected: Option<Binding<'b, Option<K>>>,
    sort: Option<Binding<'b, Option<(usize, SortOrder)>>>,
    on_activate: Option<Box<dyn Fn(&mut Ui<'b>, &T) + 'b>>,
    name: Option<Text>,
    id: Option<crate::name::NameId>,
}

impl<'b, T: Clone + PartialEq + 'static, K: Ord + Clone + 'static> Table<'b, T, K> {
    /// A table of `rows` (following cells), each keyed by `key`.
    pub fn new(rows: impl Fn(&Ctx) -> Vec<T> + 'b, key: impl Fn(&T) -> K + 'b) -> Self {
        Table { rows: Box::new(rows), key: Box::new(key), columns: Vec::new(), selected: None, sort: None, on_activate: None, name: None, id: None }
    }
    pub fn column(mut self, column: Column<'b, T>) -> Self { self.columns.push(column); self }
    /// The selected row's key, kept where the app says.
    pub fn selected(mut self, key: impl IntoBinding<'b, Option<K>>) -> Self { self.selected = Some(key.into_binding()); self }
    /// The sort (a column's index and its order), kept where the app says.
    pub fn sort(mut self, sort: impl IntoBinding<'b, Option<(usize, SortOrder)>>) -> Self { self.sort = Some(sort.into_binding()); self }
    /// Runs `f` with a row Enter or a double press activates.
    pub fn on_activate(mut self, f: impl Fn(&mut Ui<'b>, &T) + 'b) -> Self { self.on_activate = Some(Box::new(f)); self }
}

impl<'b, T: Clone + PartialEq + 'static, K: Ord + Clone + 'static> From<Table<'b, T, K>> for View<'b> {
    fn from(table: Table<'b, T, K>) -> View<'b> {
        crate::rx::view(move |cx| {
            let Table { rows, key, columns, selected, sort, on_activate, name, id } = table;
            let key: &'b dyn Fn(&T) -> K = cx.alloc(key);
            let selected: Bound<'b, Option<K>> = cx.place(selected.unwrap_or_else(|| Binding::own(None)));
            let sort: Bound<'b, Option<(usize, SortOrder)>> = cx.place(sort.unwrap_or_else(|| Binding::own(None)));
            let on_activate: Option<&'b dyn Fn(&mut Ui<'b>, &T)> = match on_activate { Some(f) => Some(&**cx.alloc(f)), None => None };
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
            let sorters: &'b [Option<Box<dyn Fn(&T, &T) -> core::cmp::Ordering + 'b>>] = cx.alloc(sorters);
            let texts: &'b [Option<CellText<'b, T>>] = cx.alloc(texts);
            let views: &'b [Option<CellView<'b, T>>] = cx.alloc(views);
            let aligns: &'b [Align] = cx.alloc(aligns);
            // The rows in order, and by key.
            let all = cx.derive(move |cx| rows(cx));
            let order = cx.derive(move |cx| {
                let mut list: Vec<T> = cx[all].clone();
                if let Some((column, way)) = cx[sort] && let Some(Some(by)) = sorters.get(column) {
                    // A stable sort: equal rows keep their order.
                    list.sort_by(|a, b| { let o = by(a, b); if way == SortOrder::Descending { o.reverse() } else { o } });
                }
                list.iter().map(|r| key(r)).collect::<Vec<K>>()
            });
            let by_key = cx.derive(move |cx| cx[all].iter().map(|r| (key(r), r.clone())).collect::<BTreeMap<K, T>>());
            let colors = crate::theme::colors();
            // A cell of column `i`: its width and its alignment.
            fn cell_box<'c>(i: usize, widths: &'c crate::rx::Input<'static, Vec<f32>>, aligns: &'c [Align]) -> crate::rx::Element<'c> {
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
                let way = move |cx: &Ctx| cx[sort].and_then(|(c, w)| (c == i).then_some(w));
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
                            div().child(crate::rx::show(move |cx| way(cx) == Some(SortOrder::Ascending))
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
                header = header.item(cell.child(grip), |it| it.flex_shrink_0());
            }
            // The rows, keyed: each built once, moved by a sort.
            let body = crate::rx::for_each(move |cx| cx[order].clone()).key(|k: &K| k.clone()).row(move |row| {
                let k = row.cx[row.item].clone();
                let Some(item) = row.cx[by_key].get(&k).cloned() else { return View::empty() };
                let is_selected = { let k = k.clone(); move |cx: &Ctx| cx[selected].as_ref() == Some(&k) };
                let mut line = crate::rx::row().role(Role::Row).h_10().border_b_1().border_color(crate::style::Sides::ALL, colors.border).cursor_pointer()
                    .state(State::Selected, is_selected.clone())
                    .when(State::Hover, move |s| s.bg(colors.list_hover))
                    .style_with(move |cx, s| if is_selected(cx) { s.bg(colors.accent) } else { s })
                    .on(crate::rx::Click, { let k = k.clone(); move |cx, _| cx[selected] = Some(k.clone()) });
                for i in 0..texts.len() {
                    let mut cell = cell_box(i, widths, aligns).role(Role::Cell).text_sm();
                    if let Some(f) = &texts[i] {
                        let item = item.clone();
                        cell = cell.child(div().min_w_0().text_no_wrap().overflow_hidden().text_ellipsis().child(crate::rx::text(move |cx| f(cx, &item))));
                    } else if let Some(f) = &views[i] {
                        cell = cell.child(f(row.cx, &item));
                    }
                    line = line.item(cell, |it| it.flex_shrink_0());
                }
                let _ = this;
                line.into()
            });
            // Up and Down move the selection; Enter activates it.
            let rows_view = crate::rx::column().child(body);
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
                            if let (Some(f), Some(k)) = (on_activate, cx[selected].clone()) && let Some(item) = cx[by_key].get(&k).cloned() {
                                crate::rx::enter(cx, this, move |cx| f(cx, &item));
                            }
                            event.stop_propagation();
                            return;
                        }
                        _ => return,
                    };
                    if let Some(to) = to { cx[selected] = Some(keys[to].clone()); }
                    event.stop_propagation();
                })
                .child(header)
                .item(div().w_full().min_h_0().child(ScrollArea::new(rows_view).both()), |it| it.flex_1());
            if let Some(name) = name { root = root.aria_label(name); }
            root.id = id;
            root.into()
        })
    }
}

impl<'b, T: Clone + PartialEq + 'static, K: Ord + Clone + 'static> IntoView<'b> for Table<'b, T, K> { fn into_view(self) -> View<'b> { self.into() } }

controls! {
    { ['b, T: Clone + PartialEq + 'static, K: Ord + Clone + 'static] Table<'b, T, K> => id: id; label: name }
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
