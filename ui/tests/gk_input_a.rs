//! GPUI-Kit's text-input tests (the first half of `input/state.rs`: caret
//! moves, word moves, selection, deletion, Enter, the clipboard, graphemes;
//! and `input/bidi.rs`), ported: the same names and the same user-visible
//! behavior, driven through craft_ui's `TextInput` with its caret and anchor
//! bound to the app, so a test starts from GPUI-Kit's selection and reads
//! where it went. See `tests/gpuikit/input_a.ledger` for the ones that do
//! not apply here or that craft_ui lacks.

use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;
use craft_ui::web::WebApp;
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Field, Value, Sel }
impl Names<kind::Id> for Ids {}

fn none() -> Modifiers { Modifiers::default() }
fn ctrl() -> Modifiers { Modifiers { control: true, ..Modifiers::default() } }
fn shift() -> Modifiers { Modifiers { shift: true, ..Modifiers::default() } }
fn ctrl_shift() -> Modifiers { Modifiers { control: true, shift: true, ..Modifiers::default() } }

/// A focused field holding `content`, its selection anchored at `anchor`
/// with the caret at `caret` (GPUI-Kit's `selected_range`, reversed when
/// the caret is at its start); several lines when `multiline`.
fn input_at(content: &'static str, anchor: usize, caret: usize, multiline: bool) -> WebApp {
    let mut web = WebApp::rx(500.0, 300.0, move |cx| {
        let value = cx.input(String::from(content));
        let caret = cx.input(caret);
        let anchor = cx.input(anchor);
        let mut field = TextInput::new(value).caret(caret).anchor(anchor);
        if multiline { field = field.multiline(4); }
        column().p_4()
            .child(field.id(Ids::Field))
            .child(div().id(Ids::Value).child(text(move |cx| Text::data(cx[value].replace('\n', "|")))))
            .child(div().id(Ids::Sel).child(text(move |cx| Text::data(format!("{} {}", cx[anchor], cx[caret])))))
            .into()
    });
    web.frame(16.0);
    web.harness().focus(Ids::Field);
    web
}

/// As `input_at`, with GPUI-Kit's forward `selected_range`.
fn input(content: &'static str, range: Range<usize>) -> WebApp { input_at(content, range.start, range.end, false) }

/// As `input`, several lines (GPUI-Kit's `new_multiline`).
fn lines(content: &'static str, range: Range<usize>) -> WebApp { input_at(content, range.start, range.end, true) }

fn key(web: &mut WebApp, key: Key, modifiers: Modifiers) { web.harness().press_with(key, modifiers); }

/// The selection as GPUI-Kit's `selected_range`, and whether it is
/// reversed (the caret at its start).
fn selection(web: &mut WebApp) -> (Range<usize>, bool) {
    let shown = web.harness().text(Ids::Sel);
    let (a, c) = shown.split_once(' ').unwrap();
    let (a, c): (usize, usize) = (a.parse().unwrap(), c.parse().unwrap());
    (a.min(c)..a.max(c), c < a)
}

fn range(web: &mut WebApp) -> Range<usize> { selection(web).0 }

/// The field's value (newlines shown as `|`).
fn content(web: &mut WebApp) -> String { web.harness().text(Ids::Value) }

// ------------------------------------------------------------------- state

mod state {
    use super::*;

    // Basic movement.

    #[test]
    fn test_left_at_start_of_content() {
        let mut web = input("hello", 0..0);
        key(&mut web, Key::Left, none());
        assert_eq!(range(&mut web), 0..0);
    }

    #[test]
    fn test_left_moves_by_grapheme() {
        let mut web = input("hello", 3..3);
        key(&mut web, Key::Left, none());
        assert_eq!(range(&mut web), 2..2);
    }

    #[test]
    fn test_left_collapses_selection_to_start() {
        let mut web = input("hello", 1..4);
        key(&mut web, Key::Left, none());
        assert_eq!(range(&mut web), 1..1);
    }

    #[test]
    fn test_left_stops_at_end_of_line() {
        // From the start of "cd", Left goes to the end of "ab", before the newline.
        let mut web = lines("ab\ncd", 3..3);
        key(&mut web, Key::Left, none());
        assert_eq!(range(&mut web), 2..2);
    }

    #[test]
    fn test_right_at_end_of_content() {
        let mut web = input("hello", 5..5);
        key(&mut web, Key::Right, none());
        assert_eq!(range(&mut web), 5..5);
    }

    #[test]
    fn test_right_moves_by_grapheme() {
        let mut web = input("hello", 2..2);
        key(&mut web, Key::Right, none());
        assert_eq!(range(&mut web), 3..3);
    }

    #[test]
    fn test_right_collapses_selection_to_end() {
        let mut web = input("hello", 1..4);
        key(&mut web, Key::Right, none());
        assert_eq!(range(&mut web), 4..4);
    }

    #[test]
    fn test_right_stops_at_end_of_line() {
        let mut web = lines("ab\ncd", 1..1);
        key(&mut web, Key::Right, none());
        assert_eq!(range(&mut web), 2..2, "the end of the first line");
    }

    #[test]
    fn test_right_crosses_newline() {
        let mut web = lines("ab\ncd", 2..2);
        key(&mut web, Key::Right, none());
        assert_eq!(range(&mut web), 3..3, "the start of the second line");
    }

    #[test]
    fn test_left_crosses_newline() {
        let mut web = lines("ab\ncd", 2..2);
        key(&mut web, Key::Left, none());
        assert_eq!(range(&mut web), 1..1);
    }

    #[test]
    fn test_home_moves_to_line_start() {
        let mut web = lines("first\nsecond", 9..9);
        key(&mut web, Key::Home, none());
        assert_eq!(range(&mut web), 6..6);
    }

    #[test]
    fn test_end_moves_to_line_end() {
        let mut web = lines("first\nsecond", 8..8);
        key(&mut web, Key::End, none());
        assert_eq!(range(&mut web), 12..12);
    }

    #[test]
    fn test_move_to_beginning() {
        let mut web = lines("first\nsecond\nthird", 9..9);
        key(&mut web, Key::Home, ctrl());
        assert_eq!(range(&mut web), 0..0);
    }

    #[test]
    fn test_move_to_end() {
        let mut web = lines("first\nsecond\nthird", 0..0);
        key(&mut web, Key::End, ctrl());
        assert_eq!(range(&mut web), 18..18);
    }

    // Word movement.

    #[test]
    fn test_word_left_at_start() {
        let mut web = input("hello world", 0..0);
        key(&mut web, Key::Left, ctrl());
        assert_eq!(range(&mut web), 0..0);
    }

    #[test]
    fn test_word_left_stops_at_boundary() {
        let mut web = input("hello world test", 11..11);
        key(&mut web, Key::Left, ctrl());
        assert_eq!(range(&mut web), 6..6);
    }

    #[test]
    fn test_word_right_at_end() {
        let mut web = input("hello world", 11..11);
        key(&mut web, Key::Right, ctrl());
        assert_eq!(range(&mut web), 11..11);
    }

    #[test]
    fn test_word_right_stops_at_boundary() {
        let mut web = input("hello world test", 0..0);
        key(&mut web, Key::Right, ctrl());
        assert_eq!(range(&mut web), 5..5);
    }

    // Selection.

    #[test]
    fn test_select_left_extends_selection() {
        let mut web = input("hello", 3..3);
        key(&mut web, Key::Left, shift());
        assert_eq!(selection(&mut web), (2..3, true));
    }

    #[test]
    fn test_select_right_extends_selection() {
        let mut web = input("hello", 2..2);
        key(&mut web, Key::Right, shift());
        assert_eq!(selection(&mut web), (2..3, false));
    }

    #[test]
    fn test_select_all() {
        let mut web = lines("hello\nworld", 3..3);
        key(&mut web, Key::Char('a'), ctrl());
        assert_eq!(range(&mut web), 0..11);
    }

    #[test]
    fn test_select_to_beginning() {
        let mut web = input("hello world", 6..6);
        key(&mut web, Key::Home, ctrl_shift());
        assert_eq!(selection(&mut web), (0..6, true));
    }

    #[test]
    fn test_select_to_end() {
        let mut web = input("hello world", 6..6);
        key(&mut web, Key::End, ctrl_shift());
        assert_eq!(selection(&mut web), (6..11, false));
    }

    // Backspace.

    #[test]
    fn test_backspace_deletes_selection() {
        let mut web = input("hello world", 6..11);
        key(&mut web, Key::Backspace, none());
        assert_eq!(content(&mut web), "hello ");
        assert_eq!(range(&mut web), 6..6);
    }

    #[test]
    fn test_backspace_deletes_previous_grapheme() {
        let mut web = input("hello", 5..5);
        key(&mut web, Key::Backspace, none());
        assert_eq!(content(&mut web), "hell");
        assert_eq!(range(&mut web), 4..4);
    }

    #[test]
    fn test_backspace_at_start_does_nothing() {
        let mut web = input("hello", 0..0);
        key(&mut web, Key::Backspace, none());
        assert_eq!(content(&mut web), "hello");
        assert_eq!(range(&mut web), 0..0);
    }

    #[test]
    fn test_backspace_deletes_entire_emoji() {
        let mut web = input("Hi 👋", 7..7);
        key(&mut web, Key::Backspace, none());
        assert_eq!(content(&mut web), "Hi ");
        assert_eq!(range(&mut web), 3..3);
    }

    // Delete.

    #[test]
    fn test_delete_deletes_selection() {
        let mut web = input("hello world", 0..5);
        key(&mut web, Key::Delete, none());
        assert_eq!(content(&mut web), " world");
        assert_eq!(range(&mut web), 0..0);
    }

    #[test]
    fn test_delete_deletes_next_grapheme() {
        let mut web = input("hello", 0..0);
        key(&mut web, Key::Delete, none());
        assert_eq!(content(&mut web), "ello");
        assert_eq!(range(&mut web), 0..0);
    }

    #[test]
    fn test_delete_at_end_does_nothing() {
        let mut web = input("hello", 5..5);
        key(&mut web, Key::Delete, none());
        assert_eq!(content(&mut web), "hello");
        assert_eq!(range(&mut web), 5..5);
    }

    // Enter.

    #[test]
    fn test_enter_inserts_newline() {
        let mut web = lines("hello world", 5..5);
        key(&mut web, Key::Enter, none());
        assert_eq!(content(&mut web), "hello| world");
        assert_eq!(range(&mut web), 6..6);
    }

    #[test]
    fn test_enter_replaces_selection() {
        let mut web = lines("hello world", 5..6);
        key(&mut web, Key::Enter, none());
        assert_eq!(content(&mut web), "hello|world");
        assert_eq!(range(&mut web), 6..6);
    }

    // Clipboard: the host's copy, cut and paste reach the focused field.

    #[test]
    fn test_copy_with_selection() {
        let mut web = input("hello world", 6..11);
        assert_eq!(web.copy_text().as_deref(), Some("world"));
        assert_eq!(content(&mut web), "hello world", "copy leaves the text");
    }

    /// With nothing selected the field gives the host no text, so the
    /// clipboard keeps what it had.
    #[test]
    fn test_copy_without_selection_leaves_the_clipboard_alone() {
        let mut web = input("hello world", 3..3);
        assert_eq!(web.copy_text(), None);
    }

    /// Copy with nothing selected is not the field's: the key goes on to a
    /// handler around it.
    #[test]
    fn test_copy_without_selection_reaches_the_outer_handler() {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        enum Outer { Field }
        impl Names<kind::Id> for Outer {}
        let outer_ran = Rc::new(Cell::new(false));
        let ran = outer_ran.clone();
        let mut web = WebApp::rx(500.0, 300.0, move |cx| {
            let value = cx.input(String::from("hello world"));
            let (caret, anchor) = (cx.input(3usize), cx.input(3usize));
            let ran = ran.clone();
            column()
                .on(craft_ui::rx::KeyDown, move |_, event| if event.key == Key::Char('c') { ran.set(true) })
                .child(TextInput::new(value).caret(caret).anchor(anchor).id(Outer::Field))
                .into()
        });
        web.frame(16.0);
        web.harness().focus(Outer::Field);
        web.harness().press_with(Key::Char('c'), ctrl());
        assert!(outer_ran.get(), "a field with no selection swallowed Copy");
        assert_eq!(web.copy_text(), None, "and gives the host nothing to copy");
    }

    #[test]
    fn test_cut_with_selection() {
        let mut web = input("hello world", 0..5);
        assert_eq!(web.cut_text().as_deref(), Some("hello"));
        assert_eq!(content(&mut web), " world");
        assert_eq!(range(&mut web), 0..0);
    }

    #[test]
    fn test_paste_inserts_text() {
        let mut web = input("hello world", 5..5);
        web.paste(" there");
        assert_eq!(content(&mut web), "hello there world");
        assert_eq!(range(&mut web), 11..11);
    }

    // Unicode and graphemes.

    #[test]
    fn test_movement_with_multibyte_utf8() {
        let mut web = input("café", 0..0);
        for at in [1, 2, 3, 5] {
            key(&mut web, Key::Right, none());
            assert_eq!(range(&mut web), at..at);
        }
    }

    #[test]
    fn test_movement_with_emoji() {
        let mut web = input("a👋b", 0..0);
        for at in [1, 5, 6] {
            key(&mut web, Key::Right, none());
            assert_eq!(range(&mut web), at..at);
        }
    }

    #[test]
    fn test_selection_with_multibyte_characters() {
        let mut web = input("日本語", 0..0);
        for end in [3, 6, 9] {
            key(&mut web, Key::Right, shift());
            assert_eq!(range(&mut web), 0..end);
        }
    }

    /// Home and End find a line's start and end (GPUI-Kit's
    /// `find_line_start` and `find_line_end`, through the keys that use them).
    #[test]
    fn test_find_line_start_and_end() {
        for (from, start, end) in [(0, 0, 5), (3, 0, 5), (6, 6, 12), (13, 13, 18)] {
            let mut web = lines("first\nsecond\nthird", from..from);
            key(&mut web, Key::Home, none());
            assert_eq!(range(&mut web), start..start, "the line's start from {from}");
            key(&mut web, Key::End, none());
            assert_eq!(range(&mut web), end..end, "the line's end from {from}");
        }
    }

    #[test]
    fn test_operations_on_empty_content() {
        let mut web = lines("", 0..0);
        key(&mut web, Key::Left, none());
        assert_eq!(range(&mut web), 0..0);
        key(&mut web, Key::Right, none());
        assert_eq!(range(&mut web), 0..0);
        key(&mut web, Key::Backspace, none());
        assert_eq!(content(&mut web), "");
        key(&mut web, Key::Delete, none());
        assert_eq!(content(&mut web), "");
        key(&mut web, Key::Char('a'), ctrl());
        assert_eq!(range(&mut web), 0..0);
    }

    /// A caret the app puts past the text acts at the text's end: a move
    /// lands there, and a selection to it ends there.
    #[test]
    fn test_cursor_clamped_to_content_length() {
        let mut web = input("hello", 100..100);
        key(&mut web, Key::End, none());
        assert_eq!(range(&mut web), 5..5);
        let mut web = input("hello", 0..1000);
        assert_eq!(web.copy_text().as_deref(), Some("hello"), "the selection stops at the end");
        web.harness().type_text("!");
        assert_eq!(content(&mut web), "!");
    }

    #[test]
    fn test_previous_boundary_at_start() {
        let mut web = input("hello", 0..0);
        key(&mut web, Key::Left, none());
        assert_eq!(range(&mut web), 0..0);
        key(&mut web, Key::Backspace, none());
        assert_eq!(content(&mut web), "hello", "nothing before the start");
    }

    #[test]
    fn test_next_boundary_at_end() {
        let mut web = input("hello", 5..5);
        key(&mut web, Key::Right, none());
        assert_eq!(range(&mut web), 5..5);
        let mut web = input("hello", 100..100);
        key(&mut web, Key::Delete, none());
        assert_eq!(content(&mut web), "hello", "nothing after the end");
        key(&mut web, Key::Left, none());
        assert_eq!(range(&mut web), 4..4, "a caret past the end moves from the end");
    }

    // Emoji and grapheme clusters.

    #[test]
    fn test_simple_emoji_navigation() {
        let mut web = input("a😀b", 0..0);
        for (k, at) in [(Key::Right, 1), (Key::Right, 5), (Key::Right, 6), (Key::Left, 5), (Key::Left, 1)] {
            key(&mut web, k, none());
            assert_eq!(range(&mut web).start, at);
        }
    }

    #[test]
    fn test_emoji_with_skin_tone_modifier() {
        let emoji = "👋🏽";
        assert_eq!(emoji.len(), 8);
        let mut web = input("a👋🏽b", 0..0);
        for (k, at) in [(Key::Right, 1), (Key::Right, 9), (Key::Left, 1)] {
            key(&mut web, k, none());
            assert_eq!(range(&mut web).start, at);
        }
    }

    #[test]
    fn test_zwj_family_emoji() {
        let family = "👨\u{200d}👩\u{200d}👧";
        assert_eq!(family.len(), 18);
        let mut web = input("x👨\u{200d}👩\u{200d}👧y", 0..0);
        for at in [1, 19, 20] {
            key(&mut web, Key::Right, none());
            assert_eq!(range(&mut web).start, at);
        }
    }

    #[test]
    fn test_backspace_deletes_emoji_between_ascii() {
        let mut web = input("a😀b", 5..5);
        key(&mut web, Key::Backspace, none());
        assert_eq!(content(&mut web), "ab");
        assert_eq!(range(&mut web).start, 1);
    }

    #[test]
    fn test_backspace_deletes_zwj_sequence() {
        let at = 1 + "👨\u{200d}👩\u{200d}👧".len();
        let mut web = input("a👨\u{200d}👩\u{200d}👧b", at..at);
        key(&mut web, Key::Backspace, none());
        assert_eq!(content(&mut web), "ab");
        assert_eq!(range(&mut web).start, 1);
    }
}

// -------------------------------------------------------------------- bidi

mod bidi {
    use super::*;

    #[test]
    fn test_direction_default() {
        assert_eq!(Dir::default(), Dir::Ltr);
    }
}
