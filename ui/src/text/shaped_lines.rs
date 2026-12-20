//! Greedy line breaking with a width for each line (`GEOMETRY.md` §6):
//! `wrap_lines`'s rule with a limit per line, for text that follows a shape.
//!
//! The host supplies the text's glyph count, its break opportunities in
//! order (each a line's last glyph end and the glyph the next line resumes
//! at, after any spaces), whether glyphs `start..end` fit row `row`'s width,
//! and the row from which every row is the widest (past the shape). Each
//! line takes the furthest break whose run fits its row. A row too narrow
//! for the next word is skipped when a later row, up to the widest, holds
//! it; a word no row holds keeps as many glyphs as fit, at least one.
//! Verified: every line is non-empty and within the text and on its own
//! row, rows and lines follow each other in order, each line fits its row's
//! limit unless it is a lone glyph that does not, and the lines of a
//! non-empty text start at its first glyph and run to its end, skipping
//! only the spaces a break resumes after.
#[allow(unused_imports)]
use alloc::vec::Vec;

/// A line: glyphs `start..end`, on row `row`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// Its first glyph.
    pub start: u32,
    /// One past its last glyph.
    pub end: u32,
    /// The row it is on: rows too narrow for the word it starts with are
    /// skipped.
    pub row: usize,
}

/// The logical view of a `BreakSource` (its specification functions, in a
/// verified build).
pub trait BreakModel {}
impl<T> BreakModel for T {}

/// A text to break: its glyphs, its break opportunities and its rows' widths.
pub trait BreakSource: BreakModel {
    /// How many glyphs the text has.
    fn glyphs(&self) -> u32;

    /// How many break opportunities it has.
    fn break_count(&self) -> usize;

    /// Break `index`: the end of a line that breaks there, and the glyph the
    /// next line resumes at.
    fn break_at(&self, index: usize) -> (u32, u32);

    /// Whether glyphs `start..end` fit row `row`'s width.
    fn fits(&self, start: u32, end: u32, row: usize) -> bool;

    /// The row from which every row is at least as wide as any before it:
    /// a word that fits no row up to it fits none.
    fn widest(&self) -> usize;
}

/// The lines of `source`, the first on row `first_row` or later.
pub fn break_lines<S: BreakSource>(source: &S, first_row: usize) -> Vec<Span> {
    let count = source.glyphs();
    let breaks = source.break_count();
    let widest = source.widest();
    let mut lines: Vec<Span> = Vec::new();
    let mut start: u32 = 0;
    let mut cursor: usize = 0;
    let mut row: usize = first_row;
    while start < count {
        // The furthest break whose run fits this row, and the first word's
        // end; a row too narrow for the first word is skipped when a later
        // row up to the widest holds it.
        let mut found = false;
        let mut fit_end: u32 = 0;
        let mut fit_next: u32 = 0;
        let mut first_end: u32 = count;
        loop {
            let mut first = true;
            while cursor < breaks {
                let (end, next) = source.break_at(cursor);
                let end = if end < count { end } else { count };
                let next = if next < count { next } else { count };
                let next = if next < end { end } else { next };
                if next <= start {
                    cursor += 1;
                } else {
                    if first && end > start { first_end = end; first = false; }
                    if source.fits(start, end, row) {
                        if end > start {
                            found = true;
                            fit_end = end;
                            fit_next = next;
                        }
                        cursor += 1;
                    } else {
                        break;
                    }
                }
            }
            if found || row >= widest || source.fits(start, count, row) { break; }
            // Too narrow for the first word: the first later row that holds it.
            let mut later = row + 1;
            while later < widest && !source.fits(start, first_end, later) {
                later += 1;
            }
            if !source.fits(start, first_end, later) { break; }
            row = later;
        }
        let line;
        let resume;
        if source.fits(start, count, row) {
            // The rest fits.
            line = Span { start, end: count, row };
            resume = count;
        } else if found {
            line = Span { start, end: fit_end, row };
            resume = fit_next;
        } else {
            // No break fits: as many glyphs as fit, at least one.
            let mut end = start + 1;
            while end < count && source.fits(start, end + 1, row) {
                end += 1;
            }
            line = Span { start, end, row };
            resume = end;
        }
        lines.push(line);
        start = resume;
        row += 1;
    }
    lines
}
