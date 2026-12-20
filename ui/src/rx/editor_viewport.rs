//! Document line numbers stay independent of the materialized text rows.

use alloc::{sync::Arc, vec::Vec};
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

    /// A bound setter can rewrite or refuse a field edit, and a frame can
    /// observe several writes together. Trust the hint only when the
    /// unchanged bytes match the two actual snapshots.
    fn connects(self, old: &str, new: &str) -> bool {
        old.get(..self.start).zip(new.get(..self.start)).is_some_and(|(a, b)| a == b)
            && old.get(self.old_end..).zip(new.get(self.new_end..)).is_some_and(|(a, b)| a == b)
    }
}

#[derive(Default)]
pub(crate) struct LineIndex {
    document: Option<IndexedDocument>,
}

/// The text and offsets of one document revision. All viewport paints of
/// this revision share the same allocations.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct IndexedDocument {
    pub text: Arc<str>,
    pub starts: Arc<[usize]>,
    pub revision: u64,
    edit: Option<ByteEdit>,
}

impl IndexedDocument {
    pub(super) fn numbered(lines: usize) -> Self {
        use core::fmt::Write;
        let mut text = alloc::string::String::new();
        let mut starts = Vec::with_capacity(lines);
        for number in 1..=lines {
            if number != 1 { text.push('\n'); }
            starts.push(text.len());
            let _ = write!(text, "{number}");
        }
        Self { text: text.into(), starts: starts.into(), revision: 0, edit: None }
    }

    /// A reader can use this edit when it consumed the immediately
    /// preceding revision. A reader that skipped revisions compares text.
    #[cfg(feature = "syntax")]
    pub(crate) fn edit_after(&self, previous: Option<u64>) -> Option<ByteEdit> {
        self.edit.filter(|_| previous.is_some_and(|revision| revision.wrapping_add(1) == self.revision))
    }
}

impl LineIndex {
    pub(crate) fn update(&mut self, text: &str, hint: Option<ByteEdit>) -> IndexedDocument {
        let mut starts = Vec::new();
        let (revision, edit) = if let Some(previous) = &self.document {
            if &*previous.text == text { return previous.clone(); }
            let edit = hint.filter(|edit| edit.connects(&previous.text, text))
                .unwrap_or_else(|| ByteEdit::between(&previous.text, text));
            let ByteEdit { start, old_end, new_end } = edit;
            let kept = previous.starts.partition_point(|&offset| offset <= start);
            let tail = previous.starts.partition_point(|&offset| offset <= old_end);
            starts.reserve(previous.starts.len());
            starts.extend_from_slice(&previous.starts[..kept]);
            starts.extend(newlines(&text[start..new_end]).map(|at| at + start));
            starts.extend(previous.starts[tail..].iter().map(|&at| at - old_end + new_end));
            (previous.revision.wrapping_add(1), Some(edit))
        } else {
            starts.push(0);
            starts.extend(newlines(text));
            (0, None)
        };
        let document = IndexedDocument { text: text.into(), starts: starts.into(), revision, edit };
        self.document = Some(document.clone());
        document
    }
}

pub(super) fn newlines(text: &str) -> impl Iterator<Item = usize> + '_ {
    text.match_indices('\n').map(|(index, _)| index + 1)
}

pub(super) fn row(starts: &[usize], byte: usize) -> usize {
    starts.partition_point(|&start| start <= byte).saturating_sub(1)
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
        document.starts[self.band.start]..document.starts.get(self.band.end).copied().unwrap_or(document.text.len())
    }

    pub(super) fn layout(&self, document: &IndexedDocument, asked: &[usize]) -> TextViewport {
        let starts = document.starts.clone();
        let rows = rows_needed(&starts, self.band.clone(), asked);
        TextViewport { starts, rows }
    }
}

fn rows_needed(starts: &[usize], band: Range<usize>, asked: &[usize]) -> Vec<Range<usize>> {
    // Host and caret geometry can ask for rows beyond the shaped band.
    if asked.is_empty() { return alloc::vec![band]; }
    let mut ranges = alloc::vec![band];
    for &byte in asked {
        let at = row(starts, byte);
        ranges.push(at.saturating_sub(1)..(at + 2).min(starts.len()));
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
        let mut index = LineIndex::default();
        for text in ["", "甲\né😀\nlast\n", "甲\né\n😀\nlast\n", "甲😀\nlast\n", "甲😀\nlast", "\n\n甲😀\nlast"] {
            assert!(index.update(text, None).starts.iter().copied().eq(core::iter::once(0).chain(newlines(text))));
        }
    }

    #[test]
    fn the_index_keeps_a_known_replacement_and_diffs_a_stale_hint() {
        let mut index = LineIndex::default();
        let before = index.update("a\nx\nx\nz", None);
        let insertion = ByteEdit::replace(2..2, 2);
        let after = index.update("a\nx\nx\nx\nz", Some(insertion));
        assert_eq!(after.edit, Some(insertion), "keep the edited row among identical rows");
        assert_eq!(&*after.starts, &[0, 2, 4, 6, 8]);
        assert_eq!(after.revision, before.revision + 1);

        let rewritten = "💡\na\nz";
        let after_app_write = index.update(rewritten, Some(insertion));
        assert!(after_app_write.starts.iter().copied().eq(core::iter::once(0).chain(newlines(rewritten))));
        assert_eq!(after_app_write.edit, Some(ByteEdit::between(&after.text, rewritten)));
        #[cfg(feature = "syntax")]
        assert!(after_app_write.edit_after(Some(before.revision)).is_none());
    }

    #[test]
    fn distant_caret_does_not_materialize_offscreen_rows_between_it_and_viewport() {
        let starts: Vec<_> = (0..8192).map(|row| 10 * row).collect();
        assert_eq!(rows_needed(&starts, 18..52, &[40000]), [18..52, 3999..4002]);
    }
}
