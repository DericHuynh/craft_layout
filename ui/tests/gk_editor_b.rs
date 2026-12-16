//! GPUI-Kit's code-editor tests (`editor/tests/editor.rs` and
//! `editor/tests/emoji.rs`), ported: the same names and the same behavior,
//! driven through craft_ui's `CodeEditor` in a headless window with keys,
//! typing and the clipboard. GPUI-Kit's `Editor` API maps onto the field:
//! `insert_char` is typing, `move_*(shift)` an arrow key (with Shift),
//! `get_selected_text` the copy, `backspace`/`delete` the keys, and the
//! cursor's `(row, col)` is read from the caret the app binds. See
//! `tests/gpuikit/editor_b.ledger` for the ones craft_ui lacks.
//!
//! GPUI-Kit counts columns in `char`s; so do these tests. Where GPUI-Kit
//! steps through an emoji one code point at a time (it has no grapheme
//! clustering yet, and its tests say so), craft_ui steps whole grapheme
//! clusters, which is what those tests' own comments ask for.

use craft_ui::highlight::{per_byte, Language, Token};
use craft_ui::input::{Host, Input};
use craft_ui::prelude::*;
use craft_ui::rx::components::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Value, Caret }
impl Names<kind::Id> for Ids {}

fn shift() -> Modifiers { Modifiers { shift: true, ..Modifiers::default() } }
fn ctrl() -> Modifiers { Modifiers { control: true, ..Modifiers::default() } }

/// A focused code editor over `start` in `language`, its caret where
/// `caret` says (a byte offset; `None`: at the end), with the value and
/// the caret shown for the test to read.
fn editor_at(start: &str, language: Language, caret: Option<usize>) -> Harness {
    let start = String::from(start);
    let mut app = Harness::rx(800.0, 600.0, move |cx| {
        let code = cx.input(start.clone());
        let at = cx.input(caret.unwrap_or(start.len()));
        column()
            .child(CodeEditor::new(code).language(language).caret(at).rows(8))
            .child(text(move |cx| Text::data(cx[code].clone())).id(Ids::Value))
            .child(text(move |cx| Text::data(cx[at].to_string())).id(Ids::Caret))
            .into()
    });
    app.press(Key::Tab);
    assert_eq!(app.accessibility().into_iter().find(|n| n.focused).map(|n| n.name).as_deref(), Some("Code editor"));
    app
}

/// `Editor::new("test", lines)`: the lines joined by newlines.
fn editor(lines: &[&str]) -> Harness { editor_at(&lines.join("\n"), Language::Plain, None) }

fn value(app: &Harness) -> String { app.text(Ids::Value) }

fn lines(app: &Harness) -> Vec<String> { value(app).split('\n').map(String::from).collect() }

fn line(app: &Harness, row: usize) -> Option<String> { lines(app).get(row).cloned() }

/// The caret as GPUI-Kit's `CursorPosition`: its row and its column in
/// characters.
fn cursor(app: &Harness) -> (usize, usize) {
    let text = value(app);
    let at: usize = app.text(Ids::Caret).parse().unwrap();
    let at = at.min(text.len());
    let before = &text[..at];
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    (before.matches('\n').count(), before[start..].chars().count())
}

/// `set_cursor_position`: to the text's start, then Right until there.
fn goto(app: &mut Harness, row: usize, col: usize) {
    app.press_with(Key::Home, ctrl());
    for _ in 0..20_000 {
        if cursor(app) == (row, col) { return; }
        app.press(Key::Right);
    }
    panic!("never reached ({row}, {col}); at {:?}", cursor(app));
}

fn right(app: &mut Harness, n: usize, extend: bool) {
    for _ in 0..n { if extend { app.press_with(Key::Right, shift()); } else { app.press(Key::Right); } }
}

/// `get_selected_text`: what a copy takes ("" when nothing is selected).
fn selected(app: &mut Harness) -> String {
    let _ = app.text(Ids::Value);
    craft_ui::editing::copy_text().unwrap_or_default()
}

fn paste(app: &mut Harness, text: &str) { app.send(Input::Paste(text.into())).unwrap(); }

// ------------------------------------------------------------------- editor.rs

mod editor {
    use super::*;

    #[test]
    fn test_empty_buffer_has_one_line() {
        let app = editor(&[]);
        assert_eq!(lines(&app), vec![String::new()]);
        assert!(app.exists("Ln 1, Col 1"));
    }

    #[test]
    fn test_empty_buffer_cursor_starts_at_origin() {
        let app = editor(&[]);
        assert_eq!(cursor(&app), (0, 0));
    }

    #[test]
    fn test_empty_buffer_backspace_does_nothing() {
        let mut app = editor(&[]);
        app.press(Key::Backspace);
        assert_eq!(lines(&app), vec![String::new()]);
        assert_eq!(cursor(&app), (0, 0));
    }

    #[test]
    fn test_empty_buffer_delete_does_nothing() {
        let mut app = editor(&[]);
        app.press(Key::Delete);
        assert_eq!(lines(&app), vec![String::new()]);
        assert_eq!(cursor(&app), (0, 0));
    }

    #[test]
    fn test_empty_buffer_movement_stays_at_origin() {
        let mut app = editor(&[]);
        for key in [Key::Up, Key::Down, Key::Left, Key::Right] {
            app.press(key);
            assert_eq!(cursor(&app), (0, 0), "after {key:?}");
        }
    }

    #[test]
    fn test_empty_buffer_insert_character() {
        let mut app = editor(&[]);
        app.type_text("A");
        assert_eq!(lines(&app), vec!["A"]);
        assert_eq!(cursor(&app), (0, 1));
    }

    #[test]
    fn test_empty_buffer_select_all() {
        let mut app = editor(&[]);
        app.press_with(Key::Char('a'), ctrl());
        assert_eq!(selected(&mut app), "");
    }

    #[test]
    fn test_single_char_delete_at_end_does_nothing() {
        let mut app = editor(&["X"]);
        goto(&mut app, 0, 1);
        app.press(Key::Delete);
        assert_eq!(line(&app, 0).as_deref(), Some("X"));
    }

    #[test]
    fn test_single_char_backspace_deletes_character() {
        let mut app = editor(&["X"]);
        goto(&mut app, 0, 1);
        app.press(Key::Backspace);
        assert_eq!(line(&app, 0).as_deref(), Some(""));
    }

    #[test]
    fn test_chinese_characters() {
        let mut app = editor(&[]);
        app.type_text("你");
        app.type_text("好");
        assert_eq!(line(&app, 0).as_deref(), Some("你好"));
        assert_eq!(cursor(&app), (0, 2));
    }

    #[test]
    fn test_arabic_text() {
        let mut app = editor(&[]);
        for ch in "مرحبا".chars() { app.type_text(ch.encode_utf8(&mut [0; 4])); }
        assert_eq!(line(&app, 0).as_deref(), Some("مرحبا"));
    }

    #[test]
    fn test_cursor_at_start_of_line() {
        let mut app = editor(&["Hello"]);
        goto(&mut app, 0, 0);
        app.press(Key::Left);
        assert_eq!(cursor(&app), (0, 0));
        app.press(Key::Backspace);
        assert_eq!(line(&app, 0).as_deref(), Some("Hello"));
    }

    #[test]
    fn test_cursor_at_end_of_line() {
        let mut app = editor(&["Hello"]);
        goto(&mut app, 0, 5);
        app.press(Key::Right);
        assert_eq!(cursor(&app), (0, 5));
        app.press(Key::Delete);
        assert_eq!(line(&app, 0).as_deref(), Some("Hello"));
    }

    #[test]
    fn test_cursor_wrapping_to_next_line() {
        let mut app = editor(&["First", "Second"]);
        goto(&mut app, 0, 5);
        app.press(Key::Right);
        assert_eq!(cursor(&app), (1, 0));
    }

    #[test]
    fn test_cursor_wrapping_to_previous_line() {
        let mut app = editor(&["First", "Second"]);
        goto(&mut app, 1, 0);
        app.press(Key::Left);
        assert_eq!(cursor(&app), (0, 5));
    }

    #[test]
    fn test_select_single_character() {
        let mut app = editor(&["Hello"]);
        goto(&mut app, 0, 0);
        right(&mut app, 1, true);
        assert_eq!(selected(&mut app), "H");
    }

    #[test]
    fn test_select_word() {
        let mut app = editor(&["Hello World"]);
        goto(&mut app, 0, 0);
        right(&mut app, 5, true);
        assert_eq!(selected(&mut app), "Hello");
    }

    /// The selection from (0, 3) to (1, 5), extended with Shift+Right
    /// across the line break: Shift+Down keeps the caret's x, not its
    /// column, and the headless window's only font (Inter) is not
    /// monospaced, so Down from "Fir|" lands at "Se|" (see the ledger's
    /// goal-column gap).
    #[test]
    fn test_select_across_lines() {
        let mut app = editor(&["First", "Second"]);
        goto(&mut app, 0, 3);
        right(&mut app, 3, true);
        assert_eq!(cursor(&app), (1, 0), "over the line break");
        right(&mut app, 5, true);
        assert_eq!(cursor(&app), (1, 5));
        assert_eq!(selected(&mut app), "st\nSecon");
        assert!(app.exists("2 lines, 8 characters selected"));
    }

    #[test]
    fn test_selection_replacement() {
        let mut app = editor(&["Hello World"]);
        goto(&mut app, 0, 0);
        right(&mut app, 5, true);
        app.type_text("G");
        assert_eq!(line(&app, 0).as_deref(), Some("G World"));
        assert_eq!(cursor(&app), (0, 1));
    }

    #[test]
    fn test_select_emoji() {
        let mut app = editor(&["Hello 😀 World"]);
        goto(&mut app, 0, 6);
        right(&mut app, 1, true);
        assert_eq!(selected(&mut app), "😀");
        assert_eq!(cursor(&app), (0, 7));
        right(&mut app, 1, true);
        assert_eq!(selected(&mut app), "😀 ");
        assert_eq!(cursor(&app), (0, 8));
    }

    #[test]
    fn test_goal_column_resets_on_horizontal_movement() {
        let mut app = editor(&["Long line here", "Short"]);
        goto(&mut app, 0, 10);
        app.press(Key::Down);
        assert_eq!(cursor(&app), (1, 5), "the end of the short line");
        app.press(Key::Left);
        app.press(Key::Up);
        assert_eq!(cursor(&app).1, 4, "column 4, not 10");
    }

    #[test]
    fn test_backspace_at_line_start_merges_lines() {
        let mut app = editor(&["First", "Second"]);
        goto(&mut app, 1, 0);
        app.press(Key::Backspace);
        assert_eq!(lines(&app), vec!["FirstSecond"]);
        assert_eq!(cursor(&app), (0, 5));
    }

    #[test]
    fn test_delete_at_line_end_merges_lines() {
        let mut app = editor(&["First", "Second"]);
        goto(&mut app, 0, 5);
        app.press(Key::Delete);
        assert_eq!(lines(&app), vec!["FirstSecond"]);
    }

    #[test]
    fn test_insert_newline_splits_line() {
        let mut app = editor(&["HelloWorld"]);
        goto(&mut app, 0, 5);
        app.press(Key::Enter);
        assert_eq!(lines(&app), vec!["Hello", "World"]);
    }

    #[test]
    fn test_very_long_line() {
        let long = "x".repeat(10000);
        let mut app = editor(&[&long]);
        app.press(Key::End);
        assert_eq!(cursor(&app), (0, 10000));
        app.type_text("!");
        assert_eq!(cursor(&app), (0, 10001));
    }

    /// A tab character goes in as itself and is one column (pasted: Tab
    /// the key moves focus, as in any field).
    #[test]
    fn test_tab_character_handling() {
        let mut app = editor(&[]);
        paste(&mut app, "\t");
        assert_eq!(line(&app, 0).as_deref(), Some("\t"));
        assert_eq!(cursor(&app), (0, 1));
    }

    /// The text splits into lines on `\n` and keeps the `\r`: three
    /// numbered lines.
    #[test]
    fn test_windows_line_endings() {
        let app = editor(&["Line1\r\n", "Line2"]);
        assert_eq!(lines(&app), vec!["Line1\r", "", "Line2"]);
        assert!(app.exists("1\n2\n3"), "the gutter numbers three lines");
    }

    /// GPUI-Kit has no undo yet (its assertions are commented out); here
    /// undo takes back typing that ended in an emoji, and redo restores it.
    #[test]
    fn test_undo_after_emoji_insertion() {
        let mut app = editor(&[]);
        app.type_text("A");
        app.type_text("😀");
        app.type_text("B");
        assert_eq!(value(&app), "A😀B");
        app.press_with(Key::Char('z'), ctrl());
        assert!(!value(&app).contains('B'), "undone: {:?}", value(&app));
        app.press_with(Key::Char('y'), ctrl());
        assert_eq!(value(&app), "A😀B");
    }

    #[test]
    fn test_zero_width_characters() {
        let mut app = editor(&[]);
        for t in ["a", "\u{200B}", "b"] { app.type_text(t); }
        assert_eq!(line(&app, 0).as_deref(), Some("a\u{200B}b"));
        assert_eq!(cursor(&app), (0, 3));
    }

    #[test]
    fn test_surrogate_pairs() {
        let mut app = editor(&[]);
        app.type_text("𝐀");
        assert_eq!(line(&app, 0).as_deref(), Some("𝐀"));
    }

    #[test]
    fn test_right_to_left_text() {
        let mut app = editor(&[]);
        for ch in "שלום".chars() { app.type_text(ch.encode_utf8(&mut [0; 4])); }
        assert_eq!(line(&app, 0).as_deref(), Some("שלום"));
    }

    #[test]
    fn test_cursor_position_after_paste() {
        let mut app = editor(&["Hello"]);
        goto(&mut app, 0, 5);
        paste(&mut app, " World");
        assert_eq!(line(&app, 0).as_deref(), Some("Hello World"));
        assert_eq!(cursor(&app), (0, 11));
    }

    #[test]
    fn test_copy_and_paste_selection() {
        let mut app = editor(&["Hello World"]);
        goto(&mut app, 0, 6);
        right(&mut app, 5, true);
        let copied = selected(&mut app);
        assert_eq!(copied, "World");
        goto(&mut app, 0, 0);
        paste(&mut app, &copied);
        assert_eq!(line(&app, 0).as_deref(), Some("WorldHello World"));
        assert_eq!(cursor(&app), (0, 5));
    }

    #[test]
    fn test_cut_and_paste() {
        let mut app = editor(&["Hello World"]);
        goto(&mut app, 0, 0);
        right(&mut app, 6, true);
        let _ = app.text(Ids::Value);
        let cut = craft_ui::editing::cut_text().unwrap_or_default();
        assert_eq!(cut, "Hello ");
        assert_eq!(line(&app, 0).as_deref(), Some("World"));
        goto(&mut app, 0, 5);
        paste(&mut app, &cut);
        assert_eq!(line(&app, 0).as_deref(), Some("WorldHello "));
        assert_eq!(cursor(&app), (0, 11));
    }

    #[test]
    fn test_selection_with_zero_width_joiner() {
        let technologist = "👨\u{200D}💻";
        let mut app = editor(&[]);
        for ch in technologist.chars() { app.type_text(ch.encode_utf8(&mut [0; 4])); }
        assert_eq!(line(&app, 0).as_deref(), Some(technologist));
        assert_eq!(cursor(&app), (0, 3), "three characters: man, ZWJ, computer");
        app.press_with(Key::Char('a'), ctrl());
        assert_eq!(selected(&mut app), technologist);
    }

    /// The language from a file name's extension, named in the status line.
    #[test]
    fn test_syntax_highlighting_language_detection() {
        let language = Language::from_name("test.rs");
        assert_eq!(language, Language::Rust);
        let app = editor_at("fn main() {}", language, None);
        assert!(app.exists("Rust"));
    }

    /// The colors follow an edit: the closing brace typed, the code is
    /// colored as the whole edited text.
    #[test]
    fn test_syntax_highlighting_state_after_edit() {
        let mut app = editor_at("fn main() {", Language::Rust, None);
        assert_eq!(cursor(&app), (0, 11));
        app.type_text("}");
        let text = value(&app);
        assert_eq!(text, "fn main() {}");
        assert_eq!(highlighted(Language::Rust, &text).words(), text);
        let bytes = per_byte(Language::Rust, &text);
        assert_eq!(bytes[0], Some(Token::Keyword));
        assert_eq!(bytes[3], Some(Token::Function));
        assert_eq!(bytes[text.len() - 1], None);
    }

    #[test]
    fn test_navigate_through_empty_lines() {
        let mut app = editor(&["", "", ""]);
        assert_eq!(lines(&app).len(), 3);
        goto(&mut app, 0, 0);
        app.press(Key::Down);
        assert_eq!(cursor(&app), (1, 0));
        app.press(Key::Down);
        assert_eq!(cursor(&app), (2, 0));
    }

    #[test]
    fn test_delete_empty_line() {
        let mut app = editor(&["", "", ""]);
        goto(&mut app, 1, 0);
        app.press(Key::Backspace);
        assert_eq!(lines(&app).len(), 2);
    }

    /// A caret the app puts past the end is at the end.
    #[test]
    fn test_cursor_clamping_to_valid_position() {
        let mut app = editor_at("Hello", Language::Plain, Some(10_000));
        assert!(app.exists("Ln 1, Col 6"), "the end of \"Hello\"");
        app.type_text("!");
        assert_eq!(value(&app), "Hello!");
        assert_eq!(cursor(&app), (0, 6));
    }

    #[test]
    fn test_consecutive_emoji_deletion() {
        let mut app = editor(&["👍👎👌"]);
        goto(&mut app, 0, 3);
        app.press(Key::Backspace);
        assert_eq!(line(&app, 0).as_deref(), Some("👍👎"));
        assert_eq!(cursor(&app), (0, 2));
    }

    #[test]
    fn test_mixed_width_characters() {
        let mut app = editor(&[]);
        for t in ["A", "Ａ", "😀", "B"] { app.type_text(t); }
        assert_eq!(line(&app, 0).as_deref(), Some("AＡ😀B"));
        assert_eq!(cursor(&app), (0, 4));
    }

    #[test]
    fn test_consecutive_newlines() {
        let mut app = editor(&[]);
        for _ in 0..3 { app.press(Key::Enter); }
        assert_eq!(lines(&app).len(), 4);
        assert_eq!(cursor(&app), (3, 0));
    }

    #[test]
    fn test_rapid_insertions() {
        let mut app = editor(&[]);
        for c in "The quick brown fox jumps over the lazy dog".chars() {
            if c == ' ' { app.press(Key::Space); } else { app.press(Key::Char(c)); }
        }
        assert_eq!(line(&app, 0).as_deref(), Some("The quick brown fox jumps over the lazy dog"));
    }

    #[test]
    fn test_alternating_insert_delete() {
        let mut app = editor(&[]);
        app.type_text("A");
        app.type_text("B");
        app.press(Key::Backspace);
        app.type_text("C");
        app.type_text("D");
        app.press(Key::Backspace);
        assert_eq!(line(&app, 0).as_deref(), Some("AC"));
    }

    #[test]
    fn test_selection_past_end_of_line() {
        let mut app = editor(&["Hello"]);
        goto(&mut app, 0, 0);
        right(&mut app, 10, true);
        assert_eq!(selected(&mut app), "Hello");
    }

    #[test]
    fn test_delete_across_empty_lines() {
        let mut app = editor(&["First", "", "", "Last"]);
        goto(&mut app, 0, 5);
        for _ in 0..3 { app.press(Key::Delete); }
        assert_eq!(lines(&app), vec!["FirstLast"]);
    }

    #[test]
    fn test_invisible_characters() {
        let mut app = editor(&[]);
        for t in ["\u{00A0}", "\u{2000}", "\u{2001}", "\u{200B}", "\u{FEFF}"] { app.type_text(t); }
        assert_eq!(line(&app, 0).unwrap().chars().count(), 5);
    }

    /// A letter with a combining mark and a flag go in whole, and the caret
    /// steps over each as one.
    #[test]
    fn test_grapheme_cluster_navigation() {
        let mut app = editor(&[]);
        for ch in "e\u{301}".chars() { app.type_text(ch.encode_utf8(&mut [0; 4])); }
        app.type_text(" ");
        for ch in "🇺🇸".chars() { app.type_text(ch.encode_utf8(&mut [0; 4])); }
        assert_eq!(value(&app), "e\u{301} 🇺🇸");
        app.press(Key::Left);
        assert_eq!(cursor(&app), (0, 3), "over the flag's two code points");
        app.press(Key::Left);
        app.press(Key::Left);
        assert_eq!(cursor(&app), (0, 0), "over the letter and its mark");
    }

    #[test]
    fn test_selection_collapse_on_typing() {
        let mut app = editor(&["Hello World"]);
        goto(&mut app, 0, 0);
        right(&mut app, 5, true);
        assert!(app.exists("5 selected"));
        app.type_text("X");
        assert!(!app.exists("selected"));
        assert_eq!(selected(&mut app), "");
        assert_eq!(line(&app, 0).as_deref(), Some("X World"));
    }

    #[test]
    fn test_backspace_multiple_graphemes() {
        let mut app = editor(&[]);
        for t in ["A", "👨", "\u{200D}", "💻", "B"] { app.type_text(t); }
        app.press(Key::Backspace);
        assert_eq!(value(&app), "A👨\u{200D}💻");
        app.press(Key::Backspace);
        assert_eq!(value(&app), "A", "the man technologist goes whole");
    }

    #[test]
    fn test_cursor_at_grapheme_boundaries() {
        let mut app = editor(&["A👨\u{200D}👩\u{200D}👦B"]);
        goto(&mut app, 0, 0);
        app.press(Key::Right);
        let pos1 = cursor(&app).1;
        app.press(Key::Right);
        let pos2 = cursor(&app).1;
        assert!(pos2 > pos1);
        assert_eq!(pos2, 6, "past the whole family");
    }

    #[test]
    fn test_line_wrapping_behavior() {
        let mut app = editor(&[&"a".repeat(200)]);
        goto(&mut app, 0, 100);
        app.press(Key::Enter);
        assert_eq!(lines(&app), vec!["a".repeat(100), "a".repeat(100)]);
    }

    #[test]
    fn test_selection_with_mixed_line_endings() {
        let mut app = editor(&["Line 1", "Line 2"]);
        goto(&mut app, 0, 4);
        app.press_with(Key::Down, shift());
        right(&mut app, 2, true);
        assert_eq!(selected(&mut app), " 1\nLine 2");
    }

    #[test]
    fn test_empty_selection() {
        let mut app = editor(&["Hello"]);
        goto(&mut app, 0, 2);
        app.press_with(Key::Right, shift());
        app.press_with(Key::Left, shift());
        assert_eq!(selected(&mut app), "");
        assert_eq!(cursor(&app), (0, 2));
    }

    #[test]
    fn test_normalization_inconsistencies() {
        let mut app = editor(&[]);
        for t in ["é", " ", "e", "\u{0301}"] { app.type_text(t); }
        let line = line(&app, 0).unwrap();
        assert_eq!(line, "é e\u{0301}");
        let chars: Vec<char> = line.chars().collect();
        assert_eq!(chars.len(), 4);
        assert_eq!((chars[0], chars[2], chars[3]), ('é', 'e', '\u{0301}'));
    }

    #[test]
    fn test_cursor_position_after_bulk_delete() {
        let mut app = editor(&["1234567890"]);
        goto(&mut app, 0, 3);
        right(&mut app, 4, true);
        app.press(Key::Delete);
        assert_eq!(line(&app, 0).as_deref(), Some("123890"));
        assert_eq!(cursor(&app), (0, 3));
    }

    /// Control characters that reach the editor as text (a paste) are kept.
    #[test]
    fn test_control_characters() {
        let mut app = editor(&[]);
        paste(&mut app, "\x00\x01\x1F\x7F");
        let line = line(&app, 0).unwrap();
        assert_eq!(line.len(), 4);
        assert_eq!(line.chars().collect::<Vec<_>>(), vec!['\x00', '\x01', '\x1F', '\x7F']);
        assert_eq!(cursor(&app), (0, 4));
    }

    /// Each line's colors as the field paints them: the whole text is
    /// tokenized at once, and every byte of every line is in a span.
    fn painted(language: Language, lines: &[&str]) -> Vec<Vec<Option<Token>>> {
        let text = lines.join("\n");
        assert_eq!(highlighted(language, &text).words(), text, "the spans cover the text exactly");
        let bytes = per_byte(language, &text);
        let mut at = 0;
        lines.iter().map(|line| { let row = bytes[at..at + line.len()].to_vec(); at += line.len() + 1; row }).collect()
    }

    #[test]
    fn test_line_after_block_comment_is_highlighted_as_code() {
        let lines = ["const before = 1;", "/* opening a block comment", "still inside the comment */", "function after() { return 2; }"];
        let painted = painted(Language::JavaScript, &lines);
        assert!(painted[2].iter().take(5).all(|t| *t == Some(Token::Comment)), "the comment's second line");
        assert!(painted[3].iter().all(|t| *t != Some(Token::Comment)), "the line after `*/` is code");
        assert_eq!(painted[3][0], Some(Token::Keyword));
        assert_eq!(painted[3]["function ".len()], Some(Token::Function), "`function` and `after` differ");
    }

    #[test]
    fn test_line_comment_terminates_at_end_of_line() {
        let lines = ["// a line comment", "function after() { return 2; }", "const tail = 3;"];
        let painted = painted(Language::JavaScript, &lines);
        assert!(painted[0].iter().all(|t| *t == Some(Token::Comment)));
        assert!(painted[1].iter().chain(&painted[2]).all(|t| *t != Some(Token::Comment)));
        assert_eq!(painted[1][0], Some(Token::Keyword));
    }

    #[test]
    fn test_unterminated_python_string_ends_at_its_newline() {
        let lines = ["x = 'unterminated", "y = 2", "z = 3"];
        let painted = painted(Language::Python, &lines);
        assert_eq!(painted[0][4], Some(Token::String), "the opening quote");
        assert!(painted[1].iter().chain(&painted[2]).all(|t| *t != Some(Token::String)));
        assert_eq!(painted[1][4], Some(Token::Number));
    }

    /// The last line has no separator, and an empty line still paints (as
    /// one empty span).
    #[test]
    fn test_last_line_is_not_given_a_separator_it_does_not_have() {
        let lines = ["fn main() {}", "", "// trailing"];
        let painted = painted(Language::Rust, &lines);
        assert!(painted[1].is_empty());
        assert!(painted[2].iter().all(|t| *t == Some(Token::Comment)));
        assert_eq!(highlighted(Language::Rust, "").words(), "");
        let app = editor_at(&lines.join("\n"), Language::Rust, None);
        assert!(app.exists("1\n2\n3"), "three numbered lines, the last unterminated");
        assert!(app.exists("Ln 3, Col 12"));
    }
}

// -------------------------------------------------------------------- emoji.rs

mod emoji {
    use super::*;

    #[test]
    fn test_insert_basic_emoji() {
        let mut app = editor(&[]);
        app.type_text("😀");
        assert_eq!(line(&app, 0).as_deref(), Some("😀"));
        assert_eq!(cursor(&app), (0, 1), "one position despite four bytes");
    }

    #[test]
    fn test_insert_multiple_emoji() {
        let mut app = editor(&[]);
        for t in ["👍", "🎉", "🚀"] { app.type_text(t); }
        assert_eq!(line(&app, 0).as_deref(), Some("👍🎉🚀"));
        assert_eq!(cursor(&app), (0, 3));
    }

    #[test]
    fn test_emoji_with_skin_tone_modifier() {
        let mut app = editor(&[]);
        for ch in "👋🏽".chars() { app.type_text(ch.encode_utf8(&mut [0; 4])); }
        assert_eq!(line(&app, 0).as_deref(), Some("👋🏽"));
    }

    #[test]
    fn test_emoji_zwj_sequence() {
        let family = "👨\u{200D}👩\u{200D}👦";
        let mut app = editor(&[]);
        for ch in family.chars() { app.type_text(ch.encode_utf8(&mut [0; 4])); }
        assert_eq!(line(&app, 0).as_deref(), Some(family));
    }

    #[test]
    fn test_delete_emoji() {
        let mut app = editor(&["Hello 😀 World"]);
        goto(&mut app, 0, 8);
        app.press(Key::Backspace);
        assert_eq!(line(&app, 0).as_deref(), Some("Hello 😀World"));
        assert_eq!(cursor(&app), (0, 7));
        app.press(Key::Backspace);
        assert_eq!(line(&app, 0).as_deref(), Some("Hello World"), "the emoji goes whole");
        assert_eq!(cursor(&app), (0, 6));
    }

    /// Right steps over a plain emoji, a toned one, a ZWJ family and a
    /// letter with a combining mark each as one (GPUI-Kit's comments ask
    /// for this; its stops inside the clusters are its missing clustering).
    #[test]
    fn test_cursor_movement_over_emoji() {
        for (text, stops) in [
            ("A😀B", vec![1, 2, 3]),
            ("A👋🏽B", vec![1, 3, 4]),
            ("A👨\u{200D}👩\u{200D}👦B", vec![1, 6, 7]),
            ("Ae\u{0301}B", vec![1, 3, 4]),
        ] {
            let mut app = editor(&[text]);
            goto(&mut app, 0, 0);
            for col in stops {
                app.press(Key::Right);
                assert_eq!(cursor(&app), (0, col), "in {text:?}");
            }
        }
    }

    #[test]
    fn test_mixed_ascii_and_emoji() {
        let mut app = editor(&[]);
        for t in ["H", "i", "👋", "!"] { app.type_text(t); }
        assert_eq!(line(&app, 0).as_deref(), Some("Hi👋!"));
        assert_eq!(cursor(&app), (0, 4));
    }
}
