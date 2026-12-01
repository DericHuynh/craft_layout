//! CSS grid item placement (Grid Level 1 §8.5) for grids with items placed
//! on one axis only: a row given and the column automatic, or the reverse.
//! Grids whose items are all explicit or all automatic keep the verified
//! assignment (`grid_search`, `grid_sparse`), which this agrees with there.
//!
//! Positions are along the grid's main axis (the auto-flow direction:
//! columns of a row-major grid) and across it (its lines), from zero.

use alloc::vec::Vec;

/// An in-flow item: its start on each axis when given, and its spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlaceItem {
    pub main: Option<usize>,
    pub cross: Option<usize>,
    pub span_main: usize,
    pub span_cross: usize,
}

struct Board {
    columns: usize,
    rows: Vec<Vec<bool>>,
}

impl Board {
    fn fits(&self, main: usize, cross: usize, span_main: usize, span_cross: usize) -> bool {
        (cross..cross + span_cross).all(|row| match self.rows.get(row) {
            Some(cells) => (main..main + span_main).all(|column| !cells.get(column).copied().unwrap_or(false)),
            None => true,
        })
    }

    fn mark(&mut self, main: usize, cross: usize, span_main: usize, span_cross: usize) {
        self.columns = self.columns.max(main + span_main);
        while self.rows.len() < cross + span_cross { self.rows.push(Vec::new()); }
        for row in &mut self.rows[cross..cross + span_cross] {
            if row.len() < main + span_main { row.resize(main + span_main, false); }
            for cell in &mut row[main..main + span_main] { *cell = true; }
        }
    }
}

/// Each item's position `(main, cross)`, the columns (main-axis tracks) the
/// grid then has, and its lines (cross-axis tracks).
pub(crate) fn place(items: &[PlaceItem], columns: usize, dense: bool) -> (Vec<(usize, usize)>, usize, usize) {
    let columns = columns.max(1);
    let mut board = Board { columns, rows: Vec::new() };
    let mut placed: Vec<Option<(usize, usize)>> = alloc::vec![None; items.len()];
    let span = |item: &PlaceItem| (item.span_main.max(1), item.span_cross.max(1));
    // 1. Items placed on both axes.
    for (i, item) in items.iter().enumerate() {
        if let (Some(main), Some(cross)) = (item.main, item.cross) {
            let (span_main, span_cross) = span(item);
            board.mark(main, cross, span_main, span_cross);
            placed[i] = Some((main, cross));
        }
    }
    // 2. Items locked to a line: the earliest column there that fits (in a
    // sparse grid, past those placed in that line by this step).
    let mut line_cursor: Vec<(usize, usize)> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let (None, Some(cross)) = (item.main, item.cross) else { continue };
        let (span_main, span_cross) = span(item);
        let mut main = if dense { 0 } else {
            line_cursor.iter().find(|(line, _)| *line == cross).map_or(0, |&(_, end)| end)
        };
        while !board.fits(main, cross, span_main, span_cross) { main += 1; }
        board.mark(main, cross, span_main, span_cross);
        placed[i] = Some((main, cross));
        match line_cursor.iter_mut().find(|(line, _)| *line == cross) {
            Some(entry) => entry.1 = main + span_main,
            None => line_cursor.push((cross, main + span_main)),
        }
    }
    // 3. The rest, with the auto-placement cursor.
    let mut cursor = (0usize, 0usize);
    for (i, item) in items.iter().enumerate() {
        if item.cross.is_some() { continue; }
        let (span_main, span_cross) = span(item);
        let (main, cross) = match item.main {
            // A column given: only the line moves.
            Some(main) => {
                let mut cross = if dense { 0 } else if main < cursor.0 { cursor.1 + 1 } else { cursor.1 };
                while !board.fits(main, cross, span_main, span_cross) { cross += 1; }
                (main, cross)
            }
            None => {
                let (mut main, mut cross) = cursor;
                loop {
                    if main + span_main > board.columns {
                        // Wider than the grid even from its start: place it there.
                        if main == 0 { break; }
                        main = 0;
                        cross += 1;
                        continue;
                    }
                    if board.fits(main, cross, span_main, span_cross) { break; }
                    main += 1;
                }
                (main, cross)
            }
        };
        board.mark(main, cross, span_main, span_cross);
        placed[i] = Some((main, cross));
        cursor = if dense { (0, 0) } else { (main + span_main, cross) };
    }
    let positions = placed.into_iter().map(|position| position.unwrap_or((0, 0))).collect();
    (positions, board.columns, board.rows.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn auto(span_main: usize) -> PlaceItem { PlaceItem { main: None, cross: None, span_main, span_cross: 1 } }

    #[test]
    fn line_locked_items_take_their_line_first() {
        // Three columns: an item locked to line 1, then two automatic ones.
        let items = [auto(1), PlaceItem { main: None, cross: Some(1), span_main: 1, span_cross: 1 }, auto(1)];
        let (positions, columns, rows) = place(&items, 3, false);
        assert_eq!(positions, [(0, 0), (0, 1), (1, 0)]);
        assert_eq!((columns, rows), (3, 2));
    }

    #[test]
    fn column_fixed_items_move_the_cursor_down() {
        let fixed = |main| PlaceItem { main: Some(main), cross: None, span_main: 1, span_cross: 1 };
        // Column 2, then column 0 (behind the cursor: the next line), then auto.
        let (positions, _, rows) = place(&[fixed(2), fixed(0), auto(1)], 3, false);
        assert_eq!(positions, [(2, 0), (0, 1), (1, 1)]);
        assert_eq!(rows, 2);
    }
}
