//! Text editing and selection: what the host's clipboard and input method
//! do to the focused field (`rx::components::TextInput`, editable or `selectable_text`), and
//! the boundaries its caret moves by.
//!
//! The web host routes the platform's editing to here (`WebApp::copy_text`,
//! `cut_text`, `paste`, `compose`, `commit`, `ime_rect`): copy and cut read
//! the selection, paste and commit insert text, and an input method's
//! composition shows at the caret until it is committed. `ime_rect` tells
//! the host where the caret is, so the platform's candidate window opens
//! beside it. A host with a fuller text input (the web's EditContext)
//! mirrors the focused field's [`TextInputState`] instead: its whole text,
//! selection and boxes, with [`char_rects`] on request, and sends the
//! platform's edits and selection changes back as input
//! (`Input::ReplaceText`, `Input::SelectText`: [`replace`], [`select`]).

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

/// The text supplied by the focused clipboard target or current selection.
pub fn copy_text() -> Option<String> {
    use crate::rx::text_input::{HostOp, HostOut, host};
    if let Some(text) = read_focused_clipboard(false) { return text; }
    match host(HostOp::Copy) { Some(HostOut::Text(text)) => text.filter(|t| !t.is_empty()), _ => None }
}

/// Copy and remove the focused field's selection (when it is editable);
/// with nothing selected in a field of several lines, the caret's whole
/// line with its line break, as code editors cut.
pub fn cut_text() -> Option<String> {
    use crate::rx::text_input::{HostOp, HostOut, host};
    if let Some(text) = read_focused_clipboard(true) { return text; }
    match host(HostOp::Cut) { Some(HostOut::Text(text)) => text, _ => None }
}

// Outer None means the focused element has no custom clipboard handler.
fn read_focused_clipboard(cut: bool) -> Option<Option<String>> {
    let out = alloc::rc::Rc::new(core::cell::RefCell::new(None));
    let handled = crate::events::clipboard(&crate::events::ClipboardRequest::Read { cut, out: out.clone() });
    handled.then(|| out.borrow_mut().take())
}

/// Paste `text` into the focused clipboard target or field.
pub fn paste(text: &str) {
    if crate::events::clipboard(&crate::events::ClipboardRequest::Paste(String::from(text))) { return; }
    crate::rx::text_input::host(crate::rx::text_input::HostOp::Paste(text));
}

/// An input method is composing `text`: show it at the caret.
pub fn compose(text: &str) {
    crate::rx::text_input::host(crate::rx::text_input::HostOp::Compose(text));
}

/// An input method committed `text`.
pub fn commit(text: &str) {
    crate::rx::text_input::host(crate::rx::text_input::HostOp::Paste(text));
}

/// Where the caret of the focused field is, for the input method's window.
pub fn ime_rect() -> Option<Bounds> {
    match crate::rx::text_input::host(crate::rx::text_input::HostOp::Caret) { Some(crate::rx::text_input::HostOut::Caret(rect)) => rect, _ => None }
}

/// What the platform's text input sees of the focused field: the state a
/// host mirrors into the platform's editing context (the web's
/// EditContext) so input methods read around the caret (autocorrection,
/// suggestions, dictation) and the platform draws its selection handles
/// and toolbar where the field's selection is. Positions are UTF-16 code
/// units, as the platform counts them; boxes are logical pixels of the
/// window. Character boxes come on request ([`char_rects`]); the
/// platform's edits and selection changes come back as input
/// (`Input::ReplaceText`, `Input::SelectText`).
#[derive(Clone, Debug, PartialEq)]
pub struct TextInputState {
    /// The field's text, with any composition the field shows at the caret.
    pub text: String,
    /// The selection: where it started (anchor) and its moving end (caret).
    pub selection: (usize, usize),
    /// What an input method is composing, where the field shows it apart
    /// from its text (`Input::Compose`); `None` otherwise.
    pub composition: Option<(usize, usize)>,
    /// The field's box.
    pub control_rect: Bounds,
    /// Around the selection: the caret's box while nothing is selected.
    pub selection_rect: Bounds,
    /// Whether the user's edits change the text (not read-only or disabled).
    pub editable: bool,
    /// Whether the field takes several lines.
    pub multiline: bool,
    /// What the field takes, for the keyboard's layout.
    pub input_kind: InputKind,
    /// A secure field. Its text mirror contains one bullet per UTF-16
    /// unit so platform offsets stay valid, even during visual reveal.
    pub password: Option<PasswordKind>,
    /// What Enter does, for the label of the keyboard's Enter key; `None`
    /// leaves it to the platform.
    pub enter_action: Option<EnterAction>,
    /// Which letters the keyboard capitalizes; `None` leaves it to the
    /// platform.
    pub autocapitalize: Option<Autocapitalize>,
    /// Whether the keyboard corrects words as they are typed.
    pub autocorrect: bool,
    /// Whether the platform marks misspelled words.
    pub spellcheck: bool,
    /// A hash of all of the above and where the text is in the field: the
    /// same while none of it changed, so a host can skip a frame that
    /// changed none of it.
    pub version: u32,
}

/// The autofill purpose of a secure, single-line text input.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PasswordKind {
    /// Sign in with an existing credential.
    Current = 1,
    /// Create or reset a credential.
    New = 2,
}

/// What a field takes, for the platform's keyboard layout (the web's
/// `inputmode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InputKind {
    /// Any text.
    #[default]
    Text,
    /// A number: digits and a decimal separator.
    Number,
    /// An email address.
    Email,
    /// A web address.
    Url,
    /// A search query.
    Search,
    /// Digits only, for one-time codes and date or time segments.
    Numeric,
    /// A telephone number.
    Tel,
}

/// What Enter does in a field, for the label of a keyboard's Enter key
/// (the web's `enterkeyhint`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EnterAction {
    /// Starts a new line.
    Enter,
    /// Finishes the input.
    Done,
    /// Goes where the input says.
    Go,
    /// Moves on to the next field.
    Next,
    /// Moves back to the previous field.
    Previous,
    /// Searches.
    Search,
    /// Sends the input.
    Send,
}

/// Which letters a keyboard capitalizes as the user types (the web's
/// `autocapitalize`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Autocapitalize {
    /// None.
    None,
    /// Each sentence's first letter.
    Sentences,
    /// Each word's first letter.
    Words,
    /// Every letter.
    Characters,
}

/// How an input method underlines part of what it composes
/// ([`CompositionMark`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum UnderlineStyle {
    /// Not underlined.
    None,
    /// A solid line.
    #[default]
    Solid,
    /// A dotted line.
    Dotted,
    /// A dashed line.
    Dashed,
    /// A wavy line.
    Wavy,
}

/// Part of the focused field's text an input method is composing, and how
/// it underlines it (the web's `textformatupdate`): UTF-16 positions
/// `start..end`, a thick line or a thin one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CompositionMark {
    /// Where it starts, in UTF-16 code units.
    pub start: usize,
    /// Where it ends, in UTF-16 code units.
    pub end: usize,
    /// How it is underlined.
    pub style: UnderlineStyle,
    /// A thick line rather than a thin one.
    pub thick: bool,
}

/// The focused field shows `marks` under the text being composed, until
/// its next edit (`Input::MarkComposition`); none clears them. Whether a
/// field took them.
pub fn mark_composition(marks: &[CompositionMark]) -> bool {
    use crate::rx::text_input::{HostOp, HostOut, host};
    matches!(host(HostOp::Mark(marks)), Some(HostOut::Applied(true)))
}

crate::local::window_local! {
    static SYSTEM_HANDLES: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

/// Whether the platform draws its own selection handles over text fields
/// ([`env::SystemTextHandles`](crate::env::SystemTextHandles)).
pub(crate) fn system_handles() -> bool { SYSTEM_HANDLES.with(core::cell::Cell::get) }

/// The host says whether the platform draws its own selection handles.
pub(crate) fn set_system_handles(on: bool) {
    if SYSTEM_HANDLES.with(|s| s.replace(on)) != on { crate::rx::env::changed(crate::rx::env::Env::Settings); }
}

/// The most character boxes one [`char_rects`] call gives.
pub const MAX_CHAR_RECTS: usize = 1024;

/// The focused field's [`TextInputState`]; `None` when no field has focus.
pub fn text_input_state() -> Option<TextInputState> {
    use crate::rx::text_input::{HostOp, HostOut, host};
    match host(HostOp::State) { Some(HostOut::State(s)) => Some(s), _ => None }
}

/// The boxes of the focused field's text from UTF-16 position `start` to
/// `end` (at most [`MAX_CHAR_RECTS`] from `start`), one per code unit, in
/// logical pixels of the window: each character's box runs from the
/// caret's place before it to the place after it, a narrow one at a line's
/// end or where a line wraps. Empty when no field has focus.
pub fn char_rects(start: usize, end: usize) -> Vec<Bounds> {
    use crate::rx::text_input::{HostOp, HostOut, host};
    // The field lays out caret places only for the bytes it is asked
    // about: ask for these, let the layout settle, then read them.
    if host(HostOp::Ask(start, end)).is_none() { return Vec::new(); }
    match host(HostOp::Rects(start, end)) { Some(HostOut::Rects(rects)) => rects, _ => Vec::new() }
}

/// The platform replaced UTF-16 positions `start..end` of the focused
/// field's text with `text` (`Input::ReplaceText`), as one edit the user
/// can undo; the selection then goes to `selection` (anchor and caret in
/// UTF-16 positions of the new text), or after the inserted text. A
/// one-line field takes line breaks as spaces. Whether the field took the
/// edit (not when it is read-only, disabled or there is no focused field).
pub fn replace(start: usize, end: usize, text: &str, selection: Option<(usize, usize)>) -> bool {
    use crate::rx::text_input::{HostOp, HostOut, host};
    matches!(host(HostOp::Replace(start, end, text, selection)), Some(HostOut::Applied(true)))
}

/// The platform selected UTF-16 positions `anchor` to `caret` of the
/// focused field (`Input::SelectText`: a selection handle dragged, select
/// all from its toolbar). Whether a field took it.
pub fn select(anchor: usize, caret: usize) -> bool {
    use crate::rx::text_input::{HostOp, HostOut, host};
    matches!(host(HostOp::Select(anchor, caret)), Some(HostOut::Applied(true)))
}

/// The UTF-16 position of byte `at` of `text` (on the character boundary
/// at or before it).
pub fn utf16_of(text: &str, at: usize) -> usize {
    text[..within(text, at)].encode_utf16().count()
}

/// The byte of `text` at UTF-16 position `at`: inside a surrogate pair,
/// the character's start; past the end, the end.
pub fn byte_of_utf16(text: &str, at: usize) -> usize {
    let mut units = 0;
    for (byte, c) in text.char_indices() {
        let next = units + c.len_utf16();
        if next > at { return byte; }
        units = next;
    }
    text.len()
}
