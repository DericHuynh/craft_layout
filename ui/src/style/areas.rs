//! Named grid areas (`docs/history/STYLING.md` §5, phase H): CSS's `grid-template-areas`
//! with the names as typed keys. A grid declares its areas as rows of keys;
//! an item names the area it fills (`.area(Page::Main)`) and takes its cell
//! and spans from the nearest grid's template when it is lowered.
//!
//! What CSS gets wrong and this does not: a template whose area is not one
//! filled rectangle is dropped there, silently, with every area of it; here
//! `GridAreas::new` returns which area is wrong. A misspelled area name in CSS
//! auto-places the item without a word; here names are keys, so a typo does
//! not compile, and an area the parent's template lacks logs a warning.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::name::{Names, kind, NameId, intern, name_text};

/// One area's cell and spans, from 0 (column, row, columns, rows).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AreaRect {
    /// The first column, from 0.
    pub col: u16,
    /// The first row, from 0.
    pub row: u16,
    /// How many columns it spans.
    pub cols: u16,
    /// How many rows it spans.
    pub rows: u16,
}

/// A grid's named areas.
#[derive(Clone, PartialEq, Debug)]
pub struct GridAreas {
    columns: u16,
    areas: Vec<(NameId, AreaRect)>,
}

/// Why a template is not a set of areas.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum AreaError {
    /// The area's cells do not fill one rectangle (an L shape, or two
    /// separate blocks): CSS drops the whole template for this.
    NotRectangle(String),
    /// More rows or columns than a grid line can number.
    TooLarge,
}

impl core::fmt::Display for AreaError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            AreaError::NotRectangle(area) => write!(f, "the grid area {area} is not one filled rectangle"),
            AreaError::TooLarge => write!(f, "a grid template has more rows or columns than lines can number"),
        }
    }
}

impl GridAreas {
    /// Areas from rows of keys, every cell named.
    pub fn new<A: Names<kind::Area>, const C: usize, const R: usize>(rows: [[A; C]; R]) -> Result<Self, AreaError> {
        Self::from_cells(C, rows.iter().flat_map(|row| row.iter().map(Some)))
    }

    /// Areas from rows of keys, `None` for a cell no area covers (CSS's `.`).
    pub fn with_gaps<A: Names<kind::Area>, const C: usize, const R: usize>(rows: [[Option<A>; C]; R]) -> Result<Self, AreaError> {
        Self::from_cells(C, rows.iter().flat_map(|row| row.iter().map(Option::as_ref)))
    }

    fn from_cells<'k, A: Names<kind::Area> + 'k>(columns: usize, cells: impl Iterator<Item = Option<&'k A>>) -> Result<Self, AreaError> {
        let cells: Vec<Option<&A>> = cells.collect();
        if columns == 0 || columns >= u16::MAX as usize || cells.len() / columns >= u16::MAX as usize {
            return Err(AreaError::TooLarge);
        }
        let mut areas: Vec<(NameId, AreaRect)> = Vec::new();
        let mut seen: Vec<&A> = Vec::new();
        for (index, cell) in cells.iter().enumerate() {
            let Some(key) = cell else { continue };
            if seen.contains(key) { continue; }
            seen.push(key);
            // Its first cell in reading order is the top-left corner; the
            // rectangle runs right and down while the cells are its own.
            let (row, col) = (index / columns, index % columns);
            let mine = |r: usize, c: usize| c < columns && cells.get(r * columns + c).copied().flatten() == Some(*key);
            let cols = (col..columns).take_while(|&c| mine(row, c)).count();
            let rows = (row..cells.len() / columns).take_while(|&r| mine(r, col)).count();
            let count = cells.iter().filter(|cell| **cell == Some(*key)).count();
            let filled = (row..row + rows).all(|r| (col..col + cols).all(|c| mine(r, c)));
            if !filled || count != rows * cols {
                return Err(AreaError::NotRectangle(alloc::format!("{key:?}")));
            }
            areas.push((intern(*key), AreaRect { col: col as u16, row: row as u16, cols: cols as u16, rows: rows as u16 }));
        }
        Ok(GridAreas { columns: columns as u16, areas })
    }

    /// The template's columns.
    pub fn columns(&self) -> u16 { self.columns }

    /// The area `key` covers, if the template has it.
    pub fn get<A: Names<kind::Area>>(&self, key: A) -> Option<AreaRect> {
        self.find(intern(&key))
    }

    pub(crate) fn find(&self, area: NameId) -> Option<AreaRect> {
        self.areas.iter().find(|(id, _)| *id == area).map(|(_, rect)| *rect)
    }
}

/// An item's explicit grid placement: its start lines (from 1, 0 for auto),
/// its row span and the area it names.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GridPlace {
    /// The column line it starts at, from 1 (0 for auto).
    pub col_start: u16,
    /// The row line it starts at, from 1 (0 for auto).
    pub row_start: u16,
    /// How many rows it spans (default 1).
    pub row_span: u16,
    pub(crate) area: Option<NameId>,
}

impl Default for GridPlace {
    fn default() -> Self { GridPlace { col_start: 0, row_start: 0, row_span: 1, area: None } }
}

/// The engine's start lines and spans for an item placed by `place` under a
/// grid with `areas` (column span `col_span`).
pub(crate) fn lower(place: &GridPlace, col_span: u16, areas: Option<&GridAreas>) -> ([u16; 2], [u16; 2]) {
    if let Some(area) = place.area {
        match areas.and_then(|areas| areas.find(area)) {
            Some(rect) => return ([rect.col + 1, rect.row + 1], [rect.cols, rect.rows]),
            None => crate::log::warn(alloc::format!("grid area {} is not in its grid's template: placed automatically", name_text(area))),
        }
    }
    ([place.col_start, place.row_start], [col_span.max(1), place.row_span.max(1)])
}
