//! Document line numbers stay independent of the materialized text rows.

use alloc::{borrow::Cow, rc::{Rc, Weak}, string::String, vec::Vec};
use super::editor_storage::{Document, Storage};
use core::ops::Range;
use crate::text::TextViewport;

const CHUNK: usize = 32;

/// The shared prefix on a UTF-8 boundary. Compare full chunks first.
pub(crate) fn common_prefix(old: &str, new: &str) -> usize {
    let (a, b) = (old.as_bytes(), new.as_bytes());
    let chunks = a.chunks_exact(CHUNK).zip(b.chunks_exact(CHUNK)).take_while(|(a, b)| a == b).count();
    let start = chunks * CHUNK;
    let mut start = start + a[start..].iter().zip(&b[start..]).take_while(|(a, b)| a == b).count();
    while !old.is_char_boundary(start) || !new.is_char_boundary(start) { start -= 1; }
    start
}

/// The shared prefix and suffix on UTF-8 boundaries, without overlap.
pub(crate) fn edit_bounds(old: &str, new: &str) -> (usize, usize) {
    let start = common_prefix(old, new);
    let (a, b) = (old.as_bytes(), new.as_bytes());
    let chunks = a[start..].rchunks_exact(CHUNK).zip(b[start..].rchunks_exact(CHUNK)).take_while(|(a, b)| a == b).count();
    let end = chunks * CHUNK;
    let mut end = end + a[start..a.len() - end].iter().rev().zip(b[start..b.len() - end].iter().rev()).take_while(|(a, b)| a == b).count();
    while !old.is_char_boundary(old.len() - end) || !new.is_char_boundary(new.len() - end) { end -= 1; }
    (start, end)
}

/// One UTF-8 replacement, with the same start in both revisions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ByteEdit {
    pub start: usize,
    pub old_end: usize,
    pub new_end: usize,
}

impl ByteEdit {
    pub(super) fn replace(range: Range<usize>, bytes: usize) -> Self {
        Self { start: range.start, old_end: range.end, new_end: range.start + bytes }
    }

    pub(super) fn between(old: &str, new: &str) -> Self {
        let (start, suffix) = edit_bounds(old, new);
        Self { start, old_end: old.len() - suffix, new_end: new.len() - suffix }
    }

    pub(crate) fn old_range(self) -> Range<usize> { self.start..self.old_end }
    pub(crate) fn new_range(self) -> Range<usize> { self.start..self.new_end }

}

/// One immutable row source for layout. Gutter numbers need no allocated
/// document: their byte positions follow from the number of digits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RowSource {
    Text(Document),
    Numbers(usize),
}

impl RowSource {
    pub(crate) fn lines(&self) -> usize {
        match self { Self::Text(text) => text.lines(), Self::Numbers(lines) => *lines }
    }

    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Text(text) => text.len(),
            Self::Numbers(lines) => number_offset(*lines).saturating_sub(1),
        }
    }

    pub(crate) fn line_start(&self, row: usize) -> usize {
        if row == self.lines() { return self.len(); }
        match self { Self::Text(text) => text.line_start(row), Self::Numbers(_) => number_offset(row) }
    }

    pub(crate) fn row_at(&self, byte: usize) -> usize {
        match self {
            Self::Text(text) => text.row_at(byte),
            Self::Numbers(lines) => {
                let (mut low, mut high) = (0, *lines);
                while high - low > 1 {
                    let mid = low + (high - low) / 2;
                    if number_offset(mid) <= byte { low = mid; } else { high = mid; }
                }
                low
            }
        }
    }

    pub(crate) fn rows(&self, rows: Range<usize>) -> Cow<'_, str> {
        match self {
            Self::Text(text) => {
                let end = self.line_start(rows.end) - usize::from(rows.end < self.lines());
                text.slice(self.line_start(rows.start)..end)
            }
            Self::Numbers(_) => {
                use core::fmt::Write;
                let mut output = String::new();
                for row in rows.clone() {
                    if row != rows.start { output.push('\n'); }
                    let _ = write!(output, "{}", row + 1);
                }
                Cow::Owned(output)
            }
        }
    }

    /// A neutral first paragraph in a band inherits the preceding direction.
    pub(crate) fn prior_direction(&self, row: usize) -> Option<crate::style::Dir> {
        if let Self::Text(_) = self {
            for row in (0..row).rev() {
                if let Some(dir) = crate::intl::direction(&self.rows(row..row + 1)) { return Some(dir); }
            }
        }
        None
    }
}

fn number_offset(rows: usize) -> usize {
    let mut offset = 2 * rows;
    let mut power = 10;
    while power <= rows {
        offset += rows - power + 1;
        let Some(next) = power.checked_mul(10) else { break };
        power = next;
    }
    offset
}

#[derive(Clone)]
pub(crate) struct IndexedDocument(Rc<Revision>);

struct Revision {
    source: RowSource,
    #[cfg_attr(not(feature = "syntax"), allow(dead_code))]
    edit: Option<(Weak<Revision>, ByteEdit)>,
}

impl core::fmt::Debug for IndexedDocument {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("IndexedDocument").field("bytes", &self.len()).field("rows", &self.lines()).finish()
    }
}

impl PartialEq for IndexedDocument {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0) || matches!((&self.0.source, &other.0.source), (RowSource::Numbers(a), RowSource::Numbers(b)) if a == b)
    }
}

impl IndexedDocument {
    fn new(source: RowSource, edit: Option<(Weak<Revision>, ByteEdit)>) -> Self {
        Self(Rc::new(Revision { source, edit }))
    }

    pub(crate) fn open(text: &str) -> Self {
        Self::new(RowSource::Text(Document::open(text.into(), Storage::Rope)), None)
    }

    pub(super) fn numbered(lines: usize) -> Self { Self::new(RowSource::Numbers(lines), None) }
    pub(crate) fn len(&self) -> usize { self.0.source.len() }
    pub(crate) fn lines(&self) -> usize { self.0.source.lines() }
    pub(crate) fn row_at(&self, offset: usize) -> usize { self.0.source.row_at(offset) }
    pub(crate) fn line_start(&self, row: usize) -> usize { self.0.source.line_start(row) }

    fn pieces(&self) -> &Document {
        let RowSource::Text(text) = &self.0.source else { unreachable!("editable document") };
        text
    }

    pub(crate) fn is_char_boundary(&self, byte: usize) -> bool { self.pieces().is_char_boundary(byte) }
    pub(super) fn matches(&self, text: &str) -> bool { self.pieces().matches(text) }
    pub(super) fn byte_of_utf16(&self, offset: usize) -> usize { self.pieces().byte_of_utf16(offset) }
    pub(super) fn utf16_offset(&self, byte: usize) -> usize { self.pieces().utf16_offset(byte) }

    pub(crate) fn slice(&self, range: Range<usize>) -> Cow<'_, str> { self.pieces().slice(range) }

    pub(crate) fn to_text(&self) -> String {
        match &self.0.source {
            RowSource::Text(text) => {
                let mut output = String::with_capacity(text.len());
                text.append_range(0..text.len(), &mut output);
                output
            }
            source => source.rows(0..source.lines()).into_owned(),
        }
    }

    pub(crate) fn replace(&self, range: Range<usize>, text: &str) -> Self {
        let edit = ByteEdit::replace(range.clone(), text.len());
        let source = RowSource::Text(self.pieces().replace(range, text));
        Self::new(source, Some((Rc::downgrade(&self.0), edit)))
    }

    #[cfg(feature = "syntax")]
    pub(crate) fn edit_after(&self, previous: Option<&Self>) -> Option<ByteEdit> {
        let (before, edit) = self.0.edit.as_ref()?;
        previous.filter(|previous| core::ptr::eq(before.as_ptr(), Rc::as_ptr(&previous.0))).map(|_| *edit)
    }

    /// Retain the document and its logical height while layout determines
    /// the bounds of a fill-sized pane. No row has been requested yet.
    pub(super) fn unmeasured(&self) -> TextViewport {
        TextViewport { rows: Vec::new(), source: self.0.source.clone() }
    }

    pub(super) fn layout(&self, band: Range<usize>, asked: &[usize]) -> TextViewport {
        TextViewport { rows: rows_needed(&self.0.source, band, asked), source: self.0.source.clone() }
    }
}

/// The same row band drives syntax, source layout, and the gutter.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct EditorViewport {
    band: Range<usize>,
}

impl EditorViewport {
    pub(super) fn new(first_visible: usize, rows: usize, total: usize) -> Option<Self> {
        // Reuse the shaped band as the first visible row moves within it.
        // Taller editors reuse more rows between band boundaries.
        let band = rows.div_ceil(2).clamp(12, 16);
        // Cover fractional scroll, glyph overhang, and pointer hits.
        const GUARD: usize = 2;
        let height = rows + band - 1;
        if total <= height + 2 * GUARD { return None; }
        let first = first_visible.min(total - 1) / band * band;
        Some(Self { band: first.saturating_sub(GUARD)..(first + height + GUARD).min(total) })
    }

    pub(super) fn bytes(&self, document: &IndexedDocument) -> Range<usize> {
        document.line_start(self.band.start)..document.line_start(self.band.end)
    }

    pub(super) fn layout(&self, document: &IndexedDocument, asked: &[usize]) -> TextViewport {
        document.layout(self.band.clone(), asked)
    }
}

fn rows_needed(source: &RowSource, band: Range<usize>, asked: &[usize]) -> Vec<Range<usize>> {
    // Host and caret geometry can ask for rows beyond the shaped band.
    if asked.is_empty() { return alloc::vec![band]; }
    let mut ranges = alloc::vec![band];
    for &byte in asked {
        let at = source.row_at(byte);
        ranges.push(at.saturating_sub(1)..(at + 2).min(source.lines()));
    }
    ranges.sort_unstable_by_key(|range| range.start);
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(ranges.len());
    for range in ranges {
        if let Some(last) = merged.last_mut() && range.start <= last.end {
            last.end = last.end.max(range.end);
        } else { merged.push(range); }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incremental_rows_match_a_fresh_index_after_unicode_and_newline_edits() {
        let mut doc = IndexedDocument::open("");
        for text in ["", "甲\né😀\nlast\n", "甲\né\n😀\nlast\n", "甲😀\nlast\n", "甲😀\nlast", "\n\n甲😀\nlast"] {
            let edit = ByteEdit::between(&doc.to_text(), text);
            doc = doc.replace(edit.old_range(), &text[edit.new_range()]);
            let starts = (0..doc.lines()).map(|row| doc.line_start(row));
            assert!(starts.eq(core::iter::once(0).chain(text.match_indices('\n').map(|(at, _)| at + 1))));
        }
    }

    #[test]
    #[cfg(feature = "syntax")]
    fn the_index_keeps_a_known_replacement_and_diffs_a_stale_hint() {
        let before = IndexedDocument::open("a\nx\nx\nz");
        let insertion = ByteEdit::replace(2..2, 2);
        let after = before.replace(2..2, "x\n");
        assert_eq!(after.edit_after(Some(&before)), Some(insertion), "keep the edited row among identical rows");
        assert_eq!((0..after.lines()).map(|row| after.line_start(row)).collect::<Vec<_>>(), [0, 2, 4, 6, 8]);

        let rewritten = "💡\na\nz";
        let edit = ByteEdit::between(&after.to_text(), rewritten);
        let after_app_write = after.replace(edit.old_range(), &rewritten[edit.new_range()]);
        let starts = (0..after_app_write.lines()).map(|row| after_app_write.line_start(row));
        assert!(starts.eq(core::iter::once(0).chain(rewritten.match_indices('\n').map(|(at, _)| at + 1))));
        assert_eq!(after_app_write.edit_after(Some(&after)), Some(edit));
        assert!(after_app_write.edit_after(Some(&before)).is_none());
    }

    #[test]
    fn distant_caret_does_not_materialize_offscreen_rows_between_it_and_viewport() {
        let text = "123456789\n".repeat(8191);
        let source = RowSource::Text(Document::open(text, Storage::Pieces));
        assert_eq!(rows_needed(&source, 18..52, &[40000]), [18..52, 3999..4002]);
    }

    #[test]
    fn virtual_gutter_positions_match_materialized_numbers() {
        let doc = IndexedDocument::numbered(1008);
        let text = doc.to_text();
        assert_eq!(doc.len(), text.len());
        for (row, line) in text.split('\n').enumerate() {
            let at = doc.line_start(row);
            assert_eq!(&text[at..at + line.len()], line);
            assert_eq!(doc.row_at(at + line.len()), row);
        }
    }
}
