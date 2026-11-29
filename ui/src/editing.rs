//! Text editing and selection: the focused editor (a `TextInput`) or the
//! current selection in selectable text, and what the host's clipboard and
//! input method do to it.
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
use crate::reactive::{Cx, Parked, Signal};
use crate::view::NodeRef;
use core::cell::Cell;

/// An editable or selectable text and its selection, in bytes. `Copy`: a
/// set of borrowed handles, captured by value in every closure that edits
/// it.
#[derive(Clone, Copy)]
pub(crate) struct Editor<'a> {
    pub value: &'a Signal<String>,
    /// Where the caret is, and where the selection started.
    pub caret: &'a Signal<usize>,
    pub anchor: &'a Signal<usize>,
    /// The input method's text being composed, shown at the caret.
    pub preedit: &'a Signal<String>,
    pub editable: bool,
    /// The text element, where the caret is drawn.
    pub text: &'a NodeRef,
    /// The scope the handles live in.
    pub scope: Cx<'a>,
}

impl PartialEq for Editor<'_> {
    /// The same editor: the same value signal.
    fn eq(&self, other: &Self) -> bool {
        core::ptr::eq(self.value, other.value)
    }
}

/// Where a caret before `byte` of the text in `text` is drawn, in the window.
pub(crate) fn caret_of(text: &NodeRef, byte: usize) -> Option<Bounds> {
    let el = text.get()?;
    let _ = el.bounds();
    crate::graph::with(|graph| graph.text_caret(el.0, byte)).flatten()
}

/// `Editor<'r>`, for any scope lifetime `'r`.
struct Editors;

impl crate::reactive::Family for Editors {
    type Of<'r> = Editor<'r>;
}

crate::local::ui_local! {
    // The focused editor, kept past its lifetime: handed back only while
    // its scope lives (`with_active`).
    static ACTIVE: Cell<Option<Parked<Editors>>> = Cell::new(None);
}

pub(crate) fn activate(editor: Option<Editor<'_>>) {
    let editor = editor.map(|editor| Parked::new(editor.scope, editor));
    ACTIVE.with(|active| active.set(editor));
}

pub(crate) fn is_active(editor: Editor<'_>) -> bool {
    with_active(|active| core::ptr::eq(active.value, editor.value)).unwrap_or(false)
}

/// Run `f` on the active editor, if any and if its scope still lives.
fn with_active<R>(f: impl FnOnce(&Editor<'_>) -> R) -> Option<R> {
    let editor = ACTIVE.with(Cell::get)?;
    let result = editor.with(|editor| f(editor));
    if result.is_none() {
        ACTIVE.with(|active| active.set(None));
    }
    result
}

/// The previous character boundary before `at`.
pub(crate) fn prev_boundary(text: &str, at: usize) -> usize {
    let mut i = at.min(text.len());
    while i > 0 {
        i -= 1;
        if text.is_char_boundary(i) {
            return i;
        }
    }
    0
}

/// The next character boundary after `at`.
pub(crate) fn next_boundary(text: &str, at: usize) -> usize {
    let mut i = at.min(text.len());
    while i < text.len() {
        i += 1;
        if text.is_char_boundary(i) {
            return i;
        }
    }
    text.len()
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

/// `at` inside `text`, on the character boundary at or before it.
fn within(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

impl Editor<'_> {
    /// The anchor and caret as this batch's writes leave them, inside the
    /// latest text: a value replaced from outside (a form clearing its field
    /// on submit) cannot leave them past its end. Untracked: for edits.
    pub(crate) fn latest(&self) -> (usize, usize) {
        self.value.with_latest(|text| (within(text, self.anchor.with_latest(|a| *a)), within(text, self.caret.with_latest(|c| *c))))
    }

    /// The caret as shown, inside the text. Tracked: for drawing.
    pub(crate) fn caret(&self) -> usize {
        self.value.with(|text| within(text, self.caret.get()))
    }

    /// The anchor and caret as shown, inside the text. Tracked.
    pub(crate) fn selection(&self) -> (usize, usize) {
        self.value.with(|text| (within(text, self.anchor.get()), within(text, self.caret.get())))
    }

    pub(crate) fn range(&self) -> (usize, usize) {
        let (a, c) = self.latest();
        (a.min(c), a.max(c))
    }

    pub(crate) fn selected(&self) -> String {
        let (start, end) = self.range();
        self.value.with_latest(|value| value.get(start..end).unwrap_or("").to_string())
    }

    pub(crate) fn set_caret(&self, at: usize, extend: bool) {
        let len = self.value.with_latest(String::len);
        let at = at.min(len);
        self.caret.set(at);
        if !extend {
            self.anchor.set(at);
        }
    }

    /// Replace the selection with `text`.
    pub(crate) fn insert(&self, text: &str) {
        if !self.editable {
            return;
        }
        // Writes apply at the next flush: compute the new text here rather
        // than reading it back.
        let (start, end) = self.range();
        let end_at = end;
        self.value.set_with(|value| {
            let mut next = String::with_capacity(value.len() + text.len());
            let end = end_at.min(value.len());
            let start = start.min(end);
            next.push_str(&value[..start]);
            next.push_str(text);
            next.push_str(&value[end..]);
            next
        });
        let at = start + text.len();
        self.caret.set(at);
        self.anchor.set(at);
        self.preedit.set(String::new());
    }

    pub(crate) fn delete(&self, forward: bool) {
        if !self.editable {
            return;
        }
        let (start, end) = self.range();
        if start != end {
            self.insert("");
            return;
        }
        let (from, to) = self.value.with_latest(|value| if forward { (start, next_boundary(value, start)) } else { (prev_boundary(value, start), start) });
        if from == to {
            return;
        }
        self.value.set_with(|value| {
            let mut next = String::with_capacity(value.len());
            next.push_str(&value[..from.min(value.len())]);
            next.push_str(&value[to.min(value.len())..]);
            next
        });
        self.caret.set(from);
        self.anchor.set(from);
    }

    pub(crate) fn select_all(&self) {
        let len = self.value.with_latest(String::len);
        self.anchor.set(0);
        self.caret.set(len);
    }
}

/// The active selection's text, for the clipboard.
pub fn copy_text() -> Option<String> {
    let text = with_active(|editor| editor.selected())?;
    (!text.is_empty()).then_some(text)
}

/// Copy and remove the active selection (in an editable text).
pub fn cut_text() -> Option<String> {
    let text = copy_text()?;
    if with_active(|editor| {
        editor.insert("");
        editor.editable
    }) == Some(true)
    {
        crate::app::settle();
    }
    Some(text)
}

/// Paste `text` at the caret of the focused editor.
pub fn paste(text: &str) {
    if with_active(|editor| editor.insert(text)).is_some() {
        crate::app::settle();
    }
}

/// An input method is composing `text`: show it at the caret.
pub fn compose(text: &str) {
    let composing = with_active(|editor| {
        if editor.editable {
            editor.preedit.set(text.to_string());
        }
    });
    if composing.is_some() {
        crate::app::settle();
    }
}

/// An input method committed `text`.
pub fn commit(text: &str) {
    paste(text);
}

/// Where the caret of the focused editor is, for the input method's window.
pub fn ime_rect() -> Option<Bounds> {
    with_active(|editor| caret_of(editor.text, crate::reactive::untrack(|| editor.caret()) + editor.preedit.with_untracked(String::len)))?
}
