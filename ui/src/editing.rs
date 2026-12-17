//! Text editing and selection: what the host's clipboard and input method
//! do to the focused field (`rx::components::TextInput`, editable or `selectable_text`), and
//! the boundaries its caret moves by.
//!
//! The web host routes the platform's editing to here (`WebApp::copy_text`,
//! `cut_text`, `paste`, `compose`, `commit`, `ime_rect`): copy and cut read
//! the selection, paste and commit insert text, and an input method's
//! composition shows at the caret until it is committed. `ime_rect` tells
//! the host where the caret is, so the platform's candidate window opens
//! beside it (EditContext's control and selection bounds).

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::paint::Bounds;

/// The previous character boundary before `at`: the start of the
/// grapheme cluster (UAX #29) that ends there, so a step or a Backspace
/// takes a family emoji, a flag or a letter with its marks whole.
pub(crate) fn prev_boundary(text: &str, at: usize) -> usize {
    use unicode_segmentation::GraphemeCursor;
    let at = within(text, at);
    let mut cursor = GraphemeCursor::new(at, text.len(), true);
    match cursor.prev_boundary(text, 0) {
        Ok(Some(i)) => i,
        _ => code_point_before(text, at),
    }
}

/// The next character boundary after `at`: the end of the grapheme
/// cluster that starts there.
pub(crate) fn next_boundary(text: &str, at: usize) -> usize {
    use unicode_segmentation::GraphemeCursor;
    let at = within(text, at);
    let mut cursor = GraphemeCursor::new(at, text.len(), true);
    match cursor.next_boundary(text, 0) {
        Ok(Some(i)) => i,
        _ => text.len(),
    }
}

/// The code point boundary before `at`.
fn code_point_before(text: &str, at: usize) -> usize {
    let mut i = at.min(text.len());
    while i > 0 {
        i -= 1;
        if text.is_char_boundary(i) {
            return i;
        }
    }
    0
}

/// The start of the word before `at` (Ctrl/Alt + Left).
pub(crate) fn word_before(text: &str, at: usize) -> usize {
    let head = &text[..at.min(text.len())];
    let trimmed = head.trim_end();
    trimmed.rfind(char::is_whitespace).map_or(0, |i| i + trimmed[i..].chars().next().map_or(1, char::len_utf8))
}

/// The end of the word after `at` (Ctrl/Alt + Right).
pub(crate) fn word_after(text: &str, at: usize) -> usize {
    let at = at.min(text.len());
    let tail = &text[at..];
    let start = tail.len() - tail.trim_start().len();
    let rest = &tail[start..];
    at + start + rest.find(char::is_whitespace).unwrap_or(rest.len())
}

/// The word at `at` in `text` (UAX #29 words: letters and digits, not the
/// spaces and punctuation between them), as the byte range a double click
/// selects: `at` at either end of a word, or inside it, is in it. Between
/// words, the empty range at `at`.
///
/// ```
/// use craft_ui::editing::word_range_at;
/// assert_eq!(word_range_at("hello world", 5), 0..5);
/// assert_eq!(word_range_at("hello world", 8), 6..11);
/// assert_eq!(word_range_at("a  b", 2), 2..2);
/// ```
pub fn word_range_at(text: &str, at: usize) -> core::ops::Range<usize> {
    use unicode_segmentation::UnicodeSegmentation;
    let at = within(text, at);
    text.unicode_word_indices()
        .map(|(start, word)| start..start + word.len())
        .find(|word| word.start <= at && at <= word.end)
        .unwrap_or(at..at)
}

/// The start of the line `at` is on (after the line break before it).
pub(crate) fn line_start(text: &str, at: usize) -> usize {
    text[..within(text, at)].rfind('\n').map_or(0, |i| i + 1)
}

/// The end of the line `at` is on (before the line break after it).
pub(crate) fn line_end(text: &str, at: usize) -> usize {
    let at = within(text, at);
    text[at..].find('\n').map_or(text.len(), |i| at + i)
}

/// `at` inside `text`, on the character boundary at or before it.
fn within(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The focused field's selection, for the clipboard.
pub fn copy_text() -> Option<String> {
    use crate::rx::text_input::{HostOp, HostOut, host};
    match host(HostOp::Copy) { Some(HostOut::Text(text)) => text.filter(|t| !t.is_empty()), _ => None }
}

/// Copy and remove the focused field's selection (when it is editable);
/// with nothing selected in a field of several lines, the caret's whole
/// line with its line break, as code editors cut.
pub fn cut_text() -> Option<String> {
    use crate::rx::text_input::{HostOp, HostOut, host};
    match host(HostOp::Cut) { Some(HostOut::Text(text)) => text, _ => None }
}

/// Paste `text` at the caret of the focused field.
pub fn paste(text: &str) {
    crate::rx::text_input::host(crate::rx::text_input::HostOp::Paste(text));
}

/// An input method is composing `text`: show it at the caret.
pub fn compose(text: &str) {
    crate::rx::text_input::host(crate::rx::text_input::HostOp::Compose(text));
}

/// An input method committed `text`.
pub fn commit(text: &str) {
    paste(text);
}

/// Where the caret of the focused field is, for the input method's window.
pub fn ime_rect() -> Option<Bounds> {
    match crate::rx::text_input::host(crate::rx::text_input::HostOp::Caret) { Some(crate::rx::text_input::HostOut::Caret(rect)) => rect, _ => None }
}
