//! Where keys move focus in a grid of rows and cells: React Aria's
//! `GridKeyboardDelegate` and `TableKeyboardDelegate`
//! (react-aria/src/grid/GridKeyboardDelegate.ts,
//! react-aria/src/table/TableKeyboardDelegate.ts), over rows in any order
//! that can place a key ([`OrderOf`]) and a count of columns.
//!
//! Focus is on a row, a cell or a column header ([`GridKey`]). In
//! [`FocusMode::Row`] (React Aria's default) the arrows Up and Down move
//! between rows, Right goes into the row's first cell and on along its
//! cells, then back to the row; in [`FocusMode::Cell`] focus stays on
//! cells. Up from the first row goes to the column headers when they
//! take focus (a sortable table's). Home and End go to the row's first
//! or last cell, or with Ctrl to the first or last row; Page Up and Down
//! a page of rows, keeping the column. Typing finds a row by its text. A
//! cell selects its row ([`Delegate::selects_as`]).

use super::delegate::{self, Delegate, Paging};
use super::selection::{DisabledBehavior, OrderOf};
use alloc::string::String;
use alloc::vec::Vec;

/// Where focus is in a grid.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GridKey<K> {
    /// A row.
    Row(K),
    /// A cell: its row and its column, from 0.
    Cell(K, usize),
    /// A column's header, from 0.
    Column(usize),
}

impl<K> GridKey<K> {
    /// Its row's key: a row's or a cell's.
    pub fn row(&self) -> Option<&K> {
        match self { GridKey::Row(k) | GridKey::Cell(k, _) => Some(k), GridKey::Column(_) => None }
    }
    /// Its column: a cell's or a header's.
    pub fn column(&self) -> Option<usize> {
        match self { GridKey::Cell(_, c) | GridKey::Column(c) => Some(*c), GridKey::Row(_) => None }
    }
}

/// What takes focus in a grid (React Aria's `focusMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FocusMode {
    /// Rows, and cells when Right or Left goes into one.
    #[default]
    Row,
    /// Cells alone.
    Cell,
}

/// The rows of a grid placed by an order of their keys, as a Shift extend
/// and select-all read them: a cell stands where its row does, and the
/// keys walked are rows.
pub struct GridOrder<'a, K>(pub &'a dyn OrderOf<K>);

impl<K: Clone> OrderOf<GridKey<K>> for GridOrder<'_, K> {
    fn place(&self, key: &GridKey<K>) -> Option<usize> { self.0.place(key.row()?) }
    fn keys_at(&self, a: usize, b: usize) -> Vec<GridKey<K>> { self.0.keys_at(a, b).into_iter().map(GridKey::Row).collect() }
    fn len(&self) -> usize { self.0.len() }
}

/// Where keys move focus in a grid (see the [module](self)).
pub struct GridDelegate<'a, K> {
    rows: &'a dyn OrderOf<K>,
    columns: usize,
    headers: bool,
    off: Option<&'a dyn Fn(&K) -> bool>,
    skip_off: bool,
    mode: FocusMode,
    rtl: bool,
    text: Option<&'a dyn Fn(&K) -> String>,
    cell_range: Option<&'a dyn Fn(&K, usize) -> core::ops::Range<usize>>,
    paging: Paging<'a, K>,
}

impl<'a, K: Ord + Clone> GridDelegate<'a, K> {
    /// Over `rows`, each of `columns` cells; rows take focus, headers
    /// not, none disabled, paging to the ends.
    pub fn new(rows: &'a dyn OrderOf<K>, columns: usize) -> Self {
        GridDelegate { rows, columns, headers: false, off: None, skip_off: true, mode: FocusMode::Row, rtl: false, text: None, cell_range: None, paging: Paging::Ends }
    }
    /// The column headers take focus: Up from the first row reaches them.
    pub fn headers(mut self, on: bool) -> Self { self.headers = on; self }
    /// Rows `off` holds disabled, passed over or not as `behavior` says.
    pub fn disabled(mut self, off: &'a dyn Fn(&K) -> bool, behavior: DisabledBehavior) -> Self {
        self.off = Some(off);
        self.skip_off = behavior == DisabledBehavior::All;
        self
    }
    /// What takes focus.
    pub fn mode(mut self, mode: FocusMode) -> Self { self.mode = mode; self }
    /// Right to left: Right goes back along a row.
    pub fn rtl(mut self, rtl: bool) -> Self { self.rtl = rtl; self }
    /// Each row's text, as typing finds it.
    pub fn text(mut self, text: &'a dyn Fn(&K) -> String) -> Self { self.text = Some(text); self }
    /// The logical columns covered by the cell at a row and column.
    pub(crate) fn cell_range(mut self, range: Option<&'a dyn Fn(&K, usize) -> core::ops::Range<usize>>) -> Self {
        self.cell_range = range;
        self
    }
    /// How Page Up and Page Down move, by rows.
    pub fn paging(mut self, paging: Paging<'a, K>) -> Self { self.paging = paging; self }

    fn stop(&self, key: &K) -> bool { !(self.skip_off && self.off.is_some_and(|off| off(key))) }
    fn row_at(&self, i: usize) -> Option<K> { self.rows.keys_at(i, i + 1).pop() }

    /// The first row from place `i` on (`down`) or back that is a stop.
    fn scan(&self, mut i: usize, down: bool) -> Option<K> {
        loop {
            let k = self.row_at(i)?;
            if self.stop(&k) { return Some(k); }
            if down { i += 1 } else { i = i.checked_sub(1)? }
        }
    }
    /// The row after `key` that is a stop.
    pub fn next_row(&self, key: &K) -> Option<K> { self.scan(self.rows.place(key)? + 1, true) }
    /// The row before `key` that is a stop.
    pub fn prev_row(&self, key: &K) -> Option<K> { self.scan(self.rows.place(key)?.checked_sub(1)?, false) }
    /// The first row that is a stop.
    pub fn first_row(&self) -> Option<K> { self.scan(0, true) }
    /// The last row that is a stop.
    pub fn last_row(&self) -> Option<K> { self.scan(self.rows.len().checked_sub(1)?, false) }
    /// The row at or after a removed row's place, or the nearest row before it.
    pub(crate) fn row_near(&self, place: usize) -> Option<K> {
        let place = place.min(self.rows.len());
        self.scan(place, true).or_else(|| self.scan(place.checked_sub(1)?, false))
    }

    /// Focus on row `r`, in a cell of column `c` when there is one.
    fn at(&self, r: K, c: Option<usize>) -> GridKey<K> {
        match c { Some(c) => GridKey::Cell(r, c), None => GridKey::Row(r) }
    }
    /// The first (`start`) or last cell's column, as a reader of `rtl` sees it.
    fn edge(&self, start: bool) -> Option<usize> {
        let last = self.columns.checked_sub(1)?;
        Some(if start { 0 } else { last })
    }
    /// The column beside `c` toward the end of the row (`on`), if any.
    fn beside(&self, c: usize, on: bool) -> Option<usize> {
        if on { (c + 1 < self.columns).then_some(c + 1) } else { c.checked_sub(1) }
    }
    /// Along the row from `key`: `right` the Right key's way.
    fn along(&self, key: &GridKey<K>, right: bool) -> Option<GridKey<K>> {
        // The way the cells run: Right is on, unless right to left.
        let on = right != self.rtl;
        match key {
            GridKey::Row(k) => Some(GridKey::Cell(k.clone(), self.edge(on)?)),
            GridKey::Cell(k, c) => {
                let edge = self.cell_range.map_or(*c, |range| {
                    let cell = range(k, *c);
                    if on { cell.end - 1 } else { cell.start }
                });
                match self.beside(edge, on) {
                    Some(n) => Some(GridKey::Cell(k.clone(), n)),
                    None if self.mode == FocusMode::Row => Some(GridKey::Row(k.clone())),
                    // At the row's end, focus stays.
                    None => Some(GridKey::Cell(k.clone(), *c)),
                }
            }
            // Round past either end of the headers.
            GridKey::Column(c) => {
                let n = self.columns;
                if n == 0 { return None; }
                Some(GridKey::Column(if on { (c + 1) % n } else { (c + n - 1) % n }))
            }
        }
    }
    /// Up or down a row from `key`, in the same column.
    fn vertical(&self, key: &GridKey<K>, down: bool) -> Option<GridKey<K>> {
        match key {
            GridKey::Column(c) => if down { Some(GridKey::Cell(self.first_row()?, *c)) } else { None },
            GridKey::Row(k) | GridKey::Cell(k, _) => {
                let c = key.column();
                let next = if down { self.next_row(k) } else { self.prev_row(k) };
                match next {
                    Some(r) if c.is_some() || self.mode == FocusMode::Row => Some(self.at(r, c)),
                    Some(_) => None,
                    None if !down && self.headers => Some(GridKey::Column(c.unwrap_or(0))),
                    None => None,
                }
            }
        }
    }
    /// Home (`first`) or End from `from`.
    fn ends(&self, from: Option<&GridKey<K>>, global: bool, first: bool) -> Option<GridKey<K>> {
        if !global {
            match from {
                Some(GridKey::Cell(k, _)) => return Some(GridKey::Cell(k.clone(), self.edge(first)?)),
                Some(GridKey::Column(_)) => return Some(GridKey::Column(self.edge(first)?)),
                _ => {}
            }
        }
        let r = if first { self.first_row() } else { self.last_row() }?;
        let cell = (global && matches!(from, Some(GridKey::Cell(..)) | Some(GridKey::Column(_)))) || self.mode == FocusMode::Cell;
        Some(if cell { GridKey::Cell(r, self.edge(first)?) } else { GridKey::Row(r) })
    }
}

impl<K: Ord + Clone> Delegate<GridKey<K>> for GridDelegate<'_, K> {
    fn below(&self, key: &GridKey<K>) -> Option<GridKey<K>> { self.vertical(key, true) }
    fn above(&self, key: &GridKey<K>) -> Option<GridKey<K>> { self.vertical(key, false) }
    fn sideways(&self) -> bool { true }
    fn left(&self, key: &GridKey<K>) -> Option<GridKey<K>> { self.along(key, false) }
    fn right(&self, key: &GridKey<K>) -> Option<GridKey<K>> { self.along(key, true) }
    fn first(&self) -> Option<GridKey<K>> { self.ends(None, false, true) }
    fn last(&self) -> Option<GridKey<K>> { self.ends(None, false, false) }
    fn home(&self, from: Option<&GridKey<K>>, global: bool) -> Option<GridKey<K>> { self.ends(from, global, true) }
    fn end(&self, from: Option<&GridKey<K>>, global: bool) -> Option<GridKey<K>> { self.ends(from, global, false) }
    fn page_below(&self, key: &GridKey<K>) -> Option<GridKey<K>> {
        let r = key.row()?;
        let to = delegate::page(r, true, self.paging, |k| self.next_row(k), || self.last_row())?;
        Some(self.at(to, key.column()))
    }
    fn page_above(&self, key: &GridKey<K>) -> Option<GridKey<K>> {
        let r = key.row()?;
        let to = delegate::page(r, false, self.paging, |k| self.prev_row(k), || self.first_row())?;
        Some(self.at(to, key.column()))
    }
    fn for_search(&self, search: &str, from: Option<&GridKey<K>>) -> Option<GridKey<K>> {
        let text = self.text?;
        let search = crate::intl::fold(search);
        let column = match from {
            Some(GridKey::Cell(_, column)) => Some(*column),
            _ if self.mode == FocusMode::Cell => Some(0),
            _ => None,
        };
        let matches = |key: &K| crate::intl::fold(&text(key)).starts_with(&search);
        let after = from.and_then(GridKey::row).and_then(|key| self.rows.place(key));
        let mut at = if let Some(place) = after { self.scan(place + 1, true) } else { self.first_row() };
        while let Some(k) = at {
            if matches(&k) { return Some(self.at(k, column)); }
            at = self.next_row(&k);
        }
        if let Some(place) = after {
            let mut at = self.first_row();
            while let Some(k) = at {
                if self.rows.place(&k).is_none_or(|i| i > place) { break; }
                if matches(&k) { return Some(self.at(k, column)); }
                at = self.next_row(&k);
            }
        }
        None
    }
    fn selects_as(&self, key: &GridKey<K>) -> Option<GridKey<K>> {
        match key { GridKey::Cell(k, _) => Some(GridKey::Row(k.clone())), _ => None }
    }
}
