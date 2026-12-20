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

#[derive(Default)]
pub(super) struct LineIndex {
    document: Option<IndexedDocument>,
}

/// The text and offsets of one document revision. All viewport paints of
/// this revision share the same allocations.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct IndexedDocument {
    pub text: Arc<str>,
    pub starts: Arc<[usize]>,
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
        Self { text: text.into(), starts: starts.into() }
    }
}

impl LineIndex {
    pub fn update(&mut self, text: &str) -> IndexedDocument {
        let mut starts = Vec::new();
        if let Some(previous) = &self.document {
            if &*previous.text == text { return previous.clone(); }
            let (start, suffix) = edit_bounds(&previous.text, text);
            let old_end = previous.text.len() - suffix;
            let new_end = text.len() - suffix;
            let kept = previous.starts.partition_point(|&offset| offset <= start);
            let tail = previous.starts.partition_point(|&offset| offset <= old_end);
            starts.reserve(previous.starts.len());
            starts.extend_from_slice(&previous.starts[..kept]);
            starts.extend(newlines(&text[start..new_end]).map(|at| at + start));
            starts.extend(previous.starts[tail..].iter().map(|&at| at - old_end + new_end));
        } else {
            starts.push(0);
            starts.extend(newlines(text));
        }
        let document = IndexedDocument { text: text.into(), starts: starts.into() };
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
        const BAND: usize = 12;
        // Cover fractional scroll, glyph overhang, and pointer hits.
        const GUARD: usize = 2;
        let height = rows + BAND - 1;
        if total <= height + 2 * GUARD { return None; }
        let first = first_visible.min(total - 1) / BAND * BAND;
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
            assert!(index.update(text).starts.iter().copied().eq(core::iter::once(0).chain(newlines(text))));
        }
    }

    #[test]
    fn distant_caret_does_not_materialize_offscreen_rows_between_it_and_viewport() {
        let starts: Vec<_> = (0..8192).map(|row| 10 * row).collect();
        assert_eq!(rows_needed(&starts, 18..52, &[40000]), [18..52, 3999..4002]);
    }
}
