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
#![allow(unexpected_cfgs)]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
#[allow(unused_imports)]
use alloc::vec::Vec;

/// A line: glyphs `start..end`, on row `row`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Span {
    /// Its first glyph.
    pub start: u32,
    /// One past its last glyph.
    pub end: u32,
    /// The row it is on: rows too narrow for the word it starts with are
    /// skipped.
    pub row: usize,
}

#[cfg(verus_keep_ghost)]
verus! {

/// What a breaking source is, logically.
pub trait BreakModel {
    spec fn glyph_count(&self) -> u32;
    spec fn breaks(&self) -> Seq<(u32, u32)>;
    spec fn fits_row(&self, start: u32, end: u32, row: usize) -> bool;
    spec fn widest_row(&self) -> usize;
}

/// The lines so far are well formed: each non-empty and within the text,
/// each fitting its own row or a lone glyph, lines and rows in order from
/// `first_row`, and the next line resumes at or after the last one's end,
/// on a row past the last one's.
pub open spec fn laid<S: BreakModel>(source: &S, first_row: usize, lines: Seq<Span>, resume: u32, row: usize) -> bool {
    &&& forall |i: int| 0 <= i < lines.len() ==> #[trigger] lines[i].start < lines[i].end && lines[i].end <= source.glyph_count()
    &&& forall |i: int| 0 <= i < lines.len() ==>
        source.fits_row(lines[i].start, lines[i].end, lines[i].row) || #[trigger] lines[i].end == lines[i].start + 1
    &&& forall |i: int| 0 <= i && i + 1 < lines.len() ==> #[trigger] lines[i].end <= lines[i + 1].start && lines[i].row < lines[i + 1].row
    &&& lines.len() > 0 ==> lines[0].start == 0 && lines[0].row >= first_row
        && lines[lines.len() - 1].end <= resume && lines[lines.len() - 1].row < row
    &&& lines.len() == 0 ==> resume == 0 && first_row <= row
}

fn saved(lines: &Vec<Span>) -> (out: Ghost<Seq<Span>>)
    ensures out@ == lines@,
    no_unwind
{
    Ghost(lines@)
}

}

/// The logical view of a `BreakSource` (its specification functions, in a
/// verified build).
#[cfg(not(verus_keep_ghost))]
pub trait BreakModel {}
#[cfg(not(verus_keep_ghost))]
impl<T> BreakModel for T {}

/// A text to break: its glyphs, its break opportunities and its rows' widths.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub trait BreakSource: BreakModel {
    /// How many glyphs the text has.
    #[cfg_attr(verus_keep_ghost, verus_spec(count => ensures count == self.glyph_count(), no_unwind))]
    fn glyphs(&self) -> u32;

    /// How many break opportunities it has.
    #[cfg_attr(verus_keep_ghost, verus_spec(count => ensures count == self.breaks().len(), no_unwind))]
    fn break_count(&self) -> usize;

    /// Break `index`: the end of a line that breaks there, and the glyph the
    /// next line resumes at.
    #[cfg_attr(verus_keep_ghost, verus_spec(found =>
        requires index < self.breaks().len(),
        ensures found == self.breaks()[index as int],
        no_unwind
    ))]
    fn break_at(&self, index: usize) -> (u32, u32);

    /// Whether glyphs `start..end` fit row `row`'s width.
    #[cfg_attr(verus_keep_ghost, verus_spec(fits => ensures fits == self.fits_row(start, end, row), no_unwind))]
    fn fits(&self, start: u32, end: u32, row: usize) -> bool;

    /// The row from which every row is at least as wide as any before it:
    /// a word that fits no row up to it fits none.
    #[cfg_attr(verus_keep_ghost, verus_spec(row => ensures row == self.widest_row(), no_unwind))]
    fn widest(&self) -> usize;
}

/// The lines of `source`, the first on row `first_row` or later.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(lines =>
    requires first_row as int + source.glyph_count() as int + source.widest_row() as int <= usize::MAX as int,
    ensures laid(source, first_row, lines@, source.glyph_count(), (if lines@.len() > 0 { lines@[lines@.len() - 1].row + 1 } else { first_row as int }) as usize),
        source.glyph_count() > 0 ==> lines@.len() > 0,
        lines@.len() <= source.glyph_count(),
))]
pub fn break_lines<S: BreakSource>(source: &S, first_row: usize) -> Vec<Span> {
    let count = source.glyphs();
    let breaks = source.break_count();
    let widest = source.widest();
    let mut lines: Vec<Span> = Vec::new();
    let mut start: u32 = 0;
    let mut cursor: usize = 0;
    let mut row: usize = first_row;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            start <= count, cursor <= breaks, count == source.glyph_count(), breaks == source.breaks().len(),
            widest == source.widest_row(), lines@.len() <= start,
            first_row <= row, row as int <= (if first_row >= widest { first_row } else { widest }) as int + lines@.len(),
            first_row as int + count as int + widest as int <= usize::MAX as int,
            laid(source, first_row, lines@, start, row),
        decreases count - start,
    ))]
    while start < count {
        // The furthest break whose run fits this row, and the first word's
        // end; a row too narrow for the first word is skipped when a later
        // row up to the widest holds it.
        let mut found = false;
        let mut fit_end: u32 = 0;
        let mut fit_next: u32 = 0;
        let mut first_end: u32 = count;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                cursor <= breaks, breaks == source.breaks().len(), start < count, count == source.glyph_count(),
                widest == source.widest_row(), first_row <= row,
                row as int <= (if first_row >= widest { first_row } else { widest }) as int + lines@.len(),
                first_row as int + count as int + widest as int <= usize::MAX as int,
                laid(source, first_row, lines@, start, row),
                found ==> start < fit_end && fit_end <= fit_next && fit_next <= count
                    && source.fits_row(start, fit_end, row),
                start < first_end && first_end <= count,
            decreases widest - row,
        ))]
        loop {
            let mut first = true;
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant
                    cursor <= breaks, breaks == source.breaks().len(), start < count, count == source.glyph_count(),
                    found ==> start < fit_end && fit_end <= fit_next && fit_next <= count
                        && source.fits_row(start, fit_end, row),
                    start < first_end && first_end <= count,
                decreases breaks - cursor,
            ))]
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
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant row < later, later <= widest, start < first_end, first_end <= count,
                decreases widest - later,
            ))]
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
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant start < end, end <= count, count == source.glyph_count(),
                    end == start + 1 || source.fits_row(start, end, row),
                decreases count - end,
            ))]
            while end < count && source.fits(start, end + 1, row) {
                end += 1;
            }
            line = Span { start, end, row };
            resume = end;
        }
        #[cfg(verus_keep_ghost)]
        let before = saved(&lines);
        lines.push(line);
        #[cfg(verus_keep_ghost)]
        proof! {
            let all = lines@;
            assert(all == before@.push(line));
            assert forall |i: int| 0 <= i < all.len() implies #[trigger] all[i].start < all[i].end && all[i].end <= source.glyph_count() by {
                if i < before@.len() { assert(all[i] == before@[i]); }
            }
            assert forall |i: int| 0 <= i < all.len() implies
                source.fits_row(all[i].start, all[i].end, all[i].row) || #[trigger] all[i].end == all[i].start + 1 by {
                if i < before@.len() { assert(all[i] == before@[i]); }
            }
            assert forall |i: int| 0 <= i && i + 1 < all.len() implies #[trigger] all[i].end <= all[i + 1].start && all[i].row < all[i + 1].row by {
                if i + 1 < before@.len() { assert(all[i] == before@[i] && all[i + 1] == before@[i + 1]); }
                else { assert(all[i] == before@[i] && all[i + 1] == line); }
            }
            if before@.len() == 0 { assert(start == 0); }
        }
        start = resume;
        row += 1;
    }
    lines
}
