//! GPUI-Kit's editor tests (editor/buffer.rs, editor/editor.rs,
//! editor/syntax_highlighter.rs), ported: the same names and the same
//! behavior, driven through craft_ui's `CodeEditor` in a headless window
//! (its buffer is the field's `String`, its cursor the caret, its scroll the
//! field's) and through `craft_ui::highlight`. See
//! `tests/gpuikit/editor_a.ledger` for the ones that do not apply here or
//! that craft_ui lacks.

use craft_ui::a11y::Role;
use craft_ui::app::Target;
use craft_ui::highlight::{Language, Token, per_byte, tokens};
use craft_ui::prelude::*;
use craft_ui::rx::components::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Caret }
impl Names<kind::Id> for Ids {}

const EDITOR: Target<'static> = Target::Named("Code editor");

fn ctrl() -> Modifiers { Modifiers { control: true, ..Modifiers::default() } }
fn shift() -> Modifiers { Modifiers { shift: true, ..Modifiers::default() } }

/// A focused code editor `rows` lines tall holding `start`, its caret at
/// the start of the text and shown (as a byte offset) under it.
fn editor_rows(start: &str, rows: u32) -> Harness {
    let start = String::from(start);
    let mut app = Harness::rx(600.0, 1200.0, move |cx| {
        let code = cx.input(start.clone());
        let caret = cx.input(0usize);
        column().child(CodeEditor::new(code).rows(rows).caret(caret))
            .child(text(move |cx| Text::data(format!("caret {}", cx[caret]))).id(Ids::Caret)).into()
    });
    app.press(Key::Tab);
    app.press_with(Key::Home, ctrl());
    app
}

fn editor(start: &str) -> Harness { editor_rows(start, 6) }

/// What the editor holds.
fn value(app: &Harness) -> String { app.value(EDITOR) }

/// The caret, as a byte offset.
fn caret(app: &Harness) -> usize { app.text(Ids::Caret)["caret ".len()..].parse().unwrap() }

/// The gutter's line numbers.
fn gutter(app: &Harness) -> String {
    app.texts().into_iter().find(|t| t.starts_with('1') && t.chars().all(|c| c.is_ascii_digit() || c == '\n')).expect("a gutter")
}

/// How many lines the gutter numbers.
fn line_count(app: &Harness) -> usize { gutter(app).lines().count() }

/// The status line's caret place, from 0 (GPUI-Kit's row and column).
fn status(app: &Harness) -> (usize, usize) {
    let s = app.texts().into_iter().find(|t| t.starts_with("Ln ")).expect("a status line");
    let (line, col) = s["Ln ".len()..].split_once(", Col ").unwrap();
    (line.parse::<usize>().unwrap() - 1, col.parse::<usize>().unwrap() - 1)
}

/// Put the caret at byte `at`, by the keyboard.
fn go(app: &mut Harness, at: usize) {
    app.press_with(Key::Home, ctrl());
    while caret(app) < at {
        let before = caret(app);
        app.press(Key::Right);
        assert!(caret(app) > before, "stuck at {before} short of {at}");
    }
    assert_eq!(caret(app), at, "{at} is not a character boundary");
}

/// Put the caret at `row` and `col` (characters), by the keyboard.
fn go_to(app: &mut Harness, row: usize, col: usize) {
    app.press_with(Key::Home, ctrl());
    for _ in 0..row { app.press(Key::Down); }
    app.press(Key::Home);
    for _ in 0..col { app.press(Key::Right); }
}

/// Type `text` at the caret, Enter for each line break.
fn type_lines(app: &mut Harness, text: &str) {
    for (i, part) in text.split('\n').enumerate() {
        if i > 0 { app.press(Key::Enter); }
        if !part.is_empty() { app.type_text(part); }
    }
}

fn insert(app: &mut Harness, at: usize, text: &str) { go(app, at); type_lines(app, text); }
fn delete_backward(app: &mut Harness, at: usize) { go(app, at); app.press(Key::Backspace); }
fn delete_forward(app: &mut Harness, at: usize) { go(app, at); app.press(Key::Delete); }
fn delete_range(app: &mut Harness, start: usize, end: usize) {
    go(app, start);
    while caret(app) < end { app.press_with(Key::Right, shift()); }
    app.press(Key::Backspace);
}

// ------------------------------------------------------------------- buffer

mod buffer {
    use super::*;

    #[test]
    fn test_line_splitting_with_newlines() {
        let app = editor("Hello\nWorld\nTest");
        assert_eq!(gutter(&app), "1\n2\n3");
        assert_eq!(value(&app).lines().collect::<Vec<_>>(), ["Hello", "World", "Test"]);
    }

    /// GPUI-Kit's (row, col) to offset and back: the caret's offset where
    /// the keys put it, and the status line's place for an offset.
    #[test]
    fn test_cursor_position_conversion() {
        let mut app = editor("Hello\nWorld");
        for ((row, col), at) in [((0, 0), 0), ((0, 5), 5), ((1, 0), 6), ((1, 5), 11)] {
            go_to(&mut app, row, col);
            assert_eq!(caret(&app), at, "({row}, {col})");
        }
        for (at, place) in [(0, (0, 0)), (5, (0, 5)), (6, (1, 0))] {
            go(&mut app, at);
            assert_eq!(status(&app), place, "offset {at}");
        }
    }

    #[test]
    fn test_newline_insertion() {
        let mut app = editor("HelloWorld");
        insert(&mut app, 5, "\n");
        assert_eq!(line_count(&app), 2);
        assert_eq!(value(&app), "Hello\nWorld");
    }

    #[test]
    fn test_new_empty_buffer() {
        let app = editor("");
        assert_eq!(value(&app).len(), 0);
        assert_eq!(value(&app), "");
    }

    #[test]
    fn test_from_text() {
        let app = editor("Hello, World!");
        assert_eq!(value(&app).len(), 13);
        assert_eq!(value(&app), "Hello, World!");
    }

    #[test]
    fn test_from_lines() {
        let lines = ["Hello".to_string(), "World".to_string()];
        let app = editor(&lines.join("\n"));
        assert_eq!(value(&app), "Hello\nWorld");
        assert_eq!(gutter(&app), "1\n2");
    }

    #[test]
    fn test_insert_char() {
        let mut app = editor("Hello");
        insert(&mut app, 5, "!");
        assert_eq!(value(&app), "Hello!");
        insert(&mut app, 0, ">");
        assert_eq!(value(&app), ">Hello!");
        insert(&mut app, 3, "<");
        assert_eq!(value(&app), ">He<llo!");
    }

    #[test]
    fn test_insert_text_various_positions() {
        let mut app = editor("Hello");
        insert(&mut app, 5, " World");
        assert_eq!(value(&app), "Hello World");
        insert(&mut app, 0, "Say ");
        assert_eq!(value(&app), "Say Hello World");
        insert(&mut app, 9, " Beautiful");
        assert_eq!(value(&app), "Say Hello Beautiful World");
    }

    #[test]
    fn test_insert_multiline() {
        let mut app = editor("Line1");
        insert(&mut app, 5, "\nLine2\nLine3");
        assert_eq!(value(&app), "Line1\nLine2\nLine3");
        assert_eq!(gutter(&app), "1\n2\n3");
        assert_eq!(value(&app).lines().collect::<Vec<_>>(), ["Line1", "Line2", "Line3"]);
    }

    #[test]
    fn test_delete_backward() {
        let mut app = editor("Hello World");
        delete_backward(&mut app, 11);
        assert_eq!(value(&app), "Hello Worl");
        delete_backward(&mut app, 6);
        assert_eq!(value(&app), "HelloWorl");
        delete_backward(&mut app, 1);
        assert_eq!(value(&app), "elloWorl");
    }

    #[test]
    fn test_delete_forward() {
        let mut app = editor("Hello World");
        delete_forward(&mut app, 0);
        assert_eq!(value(&app), "ello World");
        delete_forward(&mut app, 4);
        assert_eq!(value(&app), "elloWorld");
        delete_forward(&mut app, 8);
        assert_eq!(value(&app), "elloWorl");
    }

    /// A range is a selection, deleted with Backspace.
    #[test]
    fn test_delete_range() {
        for ((start, end), left) in [((5, 11), "Hello"), ((0, 6), "World"), ((2, 8), "Herld")] {
            let mut app = editor("Hello World");
            delete_range(&mut app, start, end);
            assert_eq!(value(&app), left, "{start}..{end}");
        }
    }

    /// Deleting everything leaves nothing; deleting an empty range (no
    /// selection, nothing before the caret) leaves the text as it was.
    #[test]
    fn test_delete_range_edge_cases() {
        let mut app = editor("Hello");
        delete_range(&mut app, 0, 5);
        assert_eq!(value(&app), "");

        let mut app = editor("Hello");
        app.press_with(Key::Home, ctrl());
        app.press(Key::Backspace);
        assert_eq!(value(&app), "Hello");
    }

    /// Moving the caret (GPUI-Kit's gap) does not change the text.
    #[test]
    fn test_move_gap_to() {
        let mut app = editor("Hello World");
        let initial = value(&app);
        for at in [5, 0, 11] {
            go(&mut app, at);
            assert_eq!(value(&app), initial);
        }
    }

    #[test]
    fn test_gap_movement_with_operations() {
        let mut app = editor("ABC");
        insert(&mut app, 0, "1");
        assert_eq!(value(&app), "1ABC");
        insert(&mut app, 4, "2");
        assert_eq!(value(&app), "1ABC2");
        insert(&mut app, 2, "X");
        assert_eq!(value(&app), "1AXBC2");
    }

    /// (row, col) to offset; a column past the line's end is its end (End).
    #[test]
    fn test_cursor_to_position() {
        let mut app = editor("Line1\nLine2\nLine3");
        for ((row, col), at) in [((0, 0), 0), ((0, 5), 5), ((1, 0), 6), ((1, 5), 11), ((2, 0), 12)] {
            go_to(&mut app, row, col);
            assert_eq!(caret(&app), at, "({row}, {col})");
        }
        go_to(&mut app, 0, 0);
        app.press(Key::End);
        assert_eq!(caret(&app), 5);
    }

    /// Offset to (row, col), read from the status line; past the end is the
    /// end.
    #[test]
    fn test_position_to_cursor() {
        let mut app = editor("Line1\nLine2\nLine3");
        for (at, place) in [(0, (0, 0)), (5, (0, 5)), (6, (1, 0)), (11, (1, 5)), (12, (2, 0))] {
            go(&mut app, at);
            assert_eq!(status(&app), place, "offset {at}");
        }
        assert_eq!(line_column("Line1\nLine2\nLine3", 100), (3, 6), "past the end is the end");
        app.press_with(Key::End, ctrl());
        assert_eq!(status(&app), (2, 5));
    }

    #[test]
    fn test_cursor_position_roundtrip() {
        let text = "Hello\nWorld\n!";
        let mut app = editor(text);
        let lens: Vec<usize> = text.split('\n').map(str::len).collect();
        for (row, &len) in lens.iter().enumerate() {
            for col in 0..=len.min(5) {
                go_to(&mut app, row, col);
                let at = caret(&app);
                go(&mut app, at);
                assert_eq!(status(&app), (row, col));
            }
        }
    }

    #[test]
    fn test_to_lines() {
        let app = editor("Line1\nLine2\nLine3");
        assert_eq!(gutter(&app), "1\n2\n3");
        let app = editor("");
        assert_eq!(gutter(&app), "1", "an empty buffer is one empty line");
    }

    /// Each text's rows are as many as its lines (a trailing newline makes
    /// an empty last row), and the editor holds it byte for byte.
    #[test]
    fn test_to_lines_with_endings_reproduces_the_buffer() {
        for text in ["", "one line", "Line1\nLine2\nLine3", "Line1\nLine2\n", "\n\n\n", "Hello 世界\n🌍 emoji\n"] {
            let app = editor(text);
            assert_eq!(line_count(&app), text.split('\n').count(), "row count diverged for {text:?}");
            assert_eq!(value(&app), text, "round trip failed for {text:?}");
        }
    }

    #[test]
    fn test_line_count() {
        for (text, lines) in [("", 1), ("Hello", 1), ("Hello\nWorld", 2), ("Line1\nLine2\nLine3", 3), ("Line1\nLine2\n", 3)] {
            assert_eq!(line_count(&editor(text)), lines, "{text:?}");
        }
    }

    /// A line's length: the column End puts the caret at.
    #[test]
    fn test_line_len() {
        let mut app = editor("Hello\nWorld!\n");
        for (row, len) in [(0, 5), (1, 6), (2, 0)] {
            go_to(&mut app, row, 0);
            app.press(Key::End);
            assert_eq!(status(&app), (row, len));
        }
    }

    #[test]
    fn test_insert_at() {
        let mut app = editor("Hello\nWorld");
        go_to(&mut app, 0, 5);
        app.type_text("!");
        assert_eq!(value(&app), "Hello!\nWorld");
        go_to(&mut app, 1, 5);
        app.type_text("!");
        assert_eq!(value(&app), "Hello!\nWorld!");
        go_to(&mut app, 1, 0);
        app.type_text("> ");
        assert_eq!(value(&app), "Hello!\n> World!");
    }

    #[test]
    fn test_delete_at() {
        let mut app = editor("Hello\nWorld");
        go_to(&mut app, 0, 4);
        app.press(Key::Delete);
        assert_eq!(value(&app), "Hell\nWorld");
        go_to(&mut app, 1, 0);
        app.press(Key::Delete);
        assert_eq!(value(&app), "Hell\norld");
    }

    #[test]
    fn test_backspace_at() {
        let mut app = editor("Hello\nWorld");
        go_to(&mut app, 0, 5);
        app.press(Key::Backspace);
        assert_eq!(value(&app), "Hell\nWorld");
        go_to(&mut app, 1, 1);
        app.press(Key::Backspace);
        assert_eq!(value(&app), "Hell\norld");
        go_to(&mut app, 1, 0);
        app.press(Key::Backspace);
        assert_eq!(value(&app), "Hellorld", "Backspace at a line's start joins it to the one before");
    }

    #[test]
    fn test_grow_gap() {
        let mut app = editor("Hi");
        let long = "x".repeat(1000);
        insert(&mut app, 2, &long);
        assert_eq!(value(&app), format!("Hi{long}"));
    }

    #[test]
    fn test_gap_movement_preserves_text() {
        let original = "The quick brown fox jumps over the lazy dog";
        let mut app = editor(original);
        for at in 0..original.len() {
            go(&mut app, at);
            assert_eq!(value(&app), original);
        }
        insert(&mut app, 10, "[INSERT]");
        assert_eq!(value(&app), "The quick [INSERT]brown fox jumps over the lazy dog");
        delete_range(&mut app, 10, 18);
        assert_eq!(value(&app), original);
    }

    #[test]
    fn test_large_buffer_with_gap_movement() {
        let text: String = (0..100).map(|i| format!("Line {i}\n")).collect();
        let mut app = editor(&text);
        insert(&mut app, 0, "START\n");
        app.press_with(Key::End, ctrl());
        type_lines(&mut app, "\nEND");
        let half = value(&app).len() / 2;
        insert(&mut app, half, "\nMIDDLE\n");
        let result = value(&app);
        assert!(result.starts_with("START\n"));
        assert!(result.ends_with("\nEND"));
        assert!(result.contains("\nMIDDLE\n"));
    }

    #[test]
    fn test_empty_buffer_operations() {
        let mut app = editor("");
        insert(&mut app, 0, "Hello");
        assert_eq!(value(&app), "Hello");
        delete_range(&mut app, 0, 5);
        assert_eq!(value(&app), "");
        insert(&mut app, 0, "World");
        assert_eq!(value(&app), "World");
        delete_backward(&mut app, 5);
        assert_eq!(value(&app), "Worl");
    }

    #[test]
    fn test_newline_handling() {
        let mut app = editor("");
        insert(&mut app, 0, "Line1");
        insert(&mut app, 5, "\n");
        insert(&mut app, 6, "Line2");
        insert(&mut app, 11, "\n");
        insert(&mut app, 12, "Line3");
        assert_eq!(gutter(&app), "1\n2\n3");
        assert_eq!(value(&app).lines().collect::<Vec<_>>(), ["Line1", "Line2", "Line3"]);

        go_to(&mut app, 0, 5);
        app.press(Key::Delete);
        assert_eq!(value(&app), "Line1Line2\nLine3");
        delete_forward(&mut app, 10);
        assert_eq!(value(&app), "Line1Line2Line3");
    }

    /// The same edits on a `String` and through the editor agree.
    #[test]
    fn test_stress_random_operations() {
        let mut app = editor("Initial");
        let mut model = String::from("Initial");
        for i in 0..50usize {
            let pos = i % (model.len() + 1);
            let digit = format!("{}", i % 10);
            insert(&mut app, pos, &digit);
            model.insert_str(pos, &digit);
            if model.len() > 10 && i % 3 == 0 {
                let at = (i * 7) % model.len();
                delete_forward(&mut app, at);
                model.remove(at);
            }
            if model.len() > 5 && i % 5 == 0 {
                let at = (i * 3) % model.len();
                delete_backward(&mut app, at);
                if at > 0 { model.remove(at - 1); }
            }
        }
        assert_eq!(value(&app), model);
        assert_eq!(value(&editor(&model)), model);
    }

    #[test]
    fn test_large_text() {
        let large: String = (0..1000).map(|i| format!("Line {i}: This is a test line with some content.\n")).collect();
        let app = editor(&large);
        assert_eq!(value(&app), large);
        assert_eq!(line_count(&app), 1001, "1000 lines and the empty one after the last newline");
        assert!(gutter(&app).lines().any(|n| n == "501"), "line 500 (from 0) is there");
    }

    #[test]
    fn test_unicode_characters() {
        let mut app = editor("Hello 世界");
        assert_eq!(value(&app), "Hello 世界");
        insert(&mut app, 6, "🌍 ");
        assert_eq!(value(&app), "Hello 🌍 世界");
        insert(&mut app, 0, "👋");
        assert_eq!(value(&app), "👋Hello 🌍 世界");

        let mut app = editor("🎨🎭🎪");
        delete_forward(&mut app, 0);
        assert_eq!(value(&app), "🎭🎪");
    }

    #[test]
    fn test_sequential_edits() {
        let mut app = editor("");
        let text = "The quick brown fox";
        for ch in text.chars() { app.type_text(&ch.to_string()); }
        assert_eq!(value(&app), text);
        delete_backward(&mut app, 19);
        delete_backward(&mut app, 18);
        delete_backward(&mut app, 17);
        insert(&mut app, 16, "cat");
        assert_eq!(value(&app), "The quick brown cat");
        app.press_with(Key::End, ctrl());
        app.type_text(" jumped over the lazy dog");
        assert_eq!(value(&app), "The quick brown cat jumped over the lazy dog");
    }
}

// ------------------------------------------------------------------- editor

mod editor {
    //! Scrolling: the field scrolls by the wheel and to follow the caret.
    //! Which rows are visible is read from where the code is drawn inside
    //! the field.
    use super::*;
    use core::ops::Range;

    fn numbered(n: usize) -> String { (0..n).map(|i| format!("Line {i}")).collect::<Vec<_>>().join("\n") }

    fn field(app: &Harness) -> Bounds {
        app.accessibility().into_iter().find(|n| n.role == Role::TextInput).expect("the editor's field").bounds
    }

    /// The code's inset from the field's edge (its border and padding),
    /// read while it is not scrolled.
    fn inset(app: &mut Harness) -> f32 {
        app.scroll(EDITOR, -100_000.0);
        let v = value(app);
        app.bounds(v.as_str()).y - field(app).y
    }

    /// One line's height.
    fn line_height(app: &Harness) -> f32 {
        let v = value(app);
        app.bounds(v.as_str()).height / v.split('\n').count() as f32
    }

    /// The rows shown: those whose middle is inside the field's text area.
    fn visible_rows(app: &Harness, inset: f32) -> Range<usize> {
        let v = value(app);
        let lines = v.split('\n').count();
        let (field, code, line) = (field(app), app.bounds(v.as_str()), line_height(app));
        let offset = field.y + inset - code.y;
        let view = field.height - 2.0 * inset;
        let first = ((offset - line / 2.0) / line).ceil().max(0.0) as usize;
        let last = ((offset + view - line / 2.0) / line).floor().max(0.0) as usize;
        first..(last + 1).min(lines)
    }

    /// The first row shown.
    fn scroll_row(app: &Harness, inset: f32) -> usize { visible_rows(app, inset).start }

    /// Wheel by `rows` lines.
    fn scroll_by(app: &mut Harness, rows: i32) {
        let line = line_height(app);
        app.scroll(EDITOR, rows as f32 * line);
    }

    /// Wheel to `row` at the top.
    fn set_scroll_row(app: &mut Harness, row: usize) {
        app.scroll(EDITOR, -100_000.0);
        scroll_by(app, row as i32);
    }

    #[test]
    fn test_visible_row_range() {
        let mut app = editor_rows(&numbered(20), 5);
        let inset = inset(&mut app);
        assert_eq!(visible_rows(&app, inset), 0..5);
    }

    #[test]
    fn test_visible_row_range_with_scroll() {
        let mut app = editor_rows(&numbered(20), 5);
        let inset = inset(&mut app);
        set_scroll_row(&mut app, 5);
        assert_eq!(visible_rows(&app, inset), 5..10);
    }

    #[test]
    fn test_scroll_by_positive() {
        let mut app = editor_rows(&numbered(20), 5);
        let inset = inset(&mut app);
        scroll_by(&mut app, 3);
        assert_eq!(scroll_row(&app, inset), 3);
        scroll_by(&mut app, 2);
        assert_eq!(scroll_row(&app, inset), 5);
    }

    #[test]
    fn test_scroll_by_negative() {
        let mut app = editor_rows(&numbered(20), 5);
        let inset = inset(&mut app);
        set_scroll_row(&mut app, 10);
        scroll_by(&mut app, -3);
        assert_eq!(scroll_row(&app, inset), 7);
        scroll_by(&mut app, -10);
        assert_eq!(scroll_row(&app, inset), 0, "clamped at the top");
    }

    #[test]
    fn editing_and_hit_testing_after_a_large_viewport_jump() {
        let mut app = editor_rows(&numbered(4096), 8);
        let inset = inset(&mut app);
        set_scroll_row(&mut app, 2048);
        assert_eq!(visible_rows(&app, inset), 2048..2056);
        let (field, line) = (field(&app), line_height(&app));
        let point = (field.x + field.width * 0.5, field.y + inset + line * 2.5);
        app.pointer_down(point).pointer_up(point);
        assert_eq!(status(&app), (2050, "Line 2050".len()));
        app.type_text(" edited");
        assert_eq!(value(&app).lines().nth(2050), Some("Line 2050 edited"));
        assert_eq!(scroll_row(&app, inset), 2048);
    }

    /// An empty editor shows its one empty line.
    #[test]
    fn test_empty_buffer_scroll() {
        let mut app = editor_rows("", 5);
        app.scroll(EDITOR, 500.0);
        assert_eq!(gutter(&app), "1");
        assert_eq!(status(&app), (0, 0));
        let number = app.bounds("1");
        let field = field(&app);
        assert!(number.y >= field.y && number.y + number.height <= field.y + field.height, "line 1 is in view: {number:?} in {field:?}");
    }

    #[test]
    fn test_single_line_buffer_scroll() {
        let mut app = editor_rows("Single line", 5);
        let inset = inset(&mut app);
        set_scroll_row(&mut app, 5);
        assert_eq!(scroll_row(&app, inset), 0, "one line does not scroll");
        assert_eq!(visible_rows(&app, inset), 0..1);
    }

    /// The wheel scrolls without moving the caret.
    #[test]
    fn test_scroll_preserves_cursor_visibility() {
        let mut app = editor_rows(&numbered(20), 5);
        let inset = inset(&mut app);
        go_to(&mut app, 10, 0);
        set_scroll_row(&mut app, 0);
        assert_eq!(scroll_row(&app, inset), 0);
        assert_eq!(status(&app).0, 10);
    }

    #[test]
    fn test_large_viewport_shows_all_lines() {
        let mut app = editor_rows(&numbered(5), 50);
        let inset = inset(&mut app);
        assert_eq!(visible_rows(&app, inset), 0..5);
    }

    #[test]
    fn test_tiny_viewport() {
        let mut app = editor_rows(&numbered(10), 1);
        let inset = inset(&mut app);
        assert_eq!(visible_rows(&app, inset), 0..1, "one line shows");
    }

    #[test]
    fn test_scroll_state_persists_through_edits() {
        let mut app = editor_rows(&numbered(20), 5);
        let inset = inset(&mut app);
        go_to(&mut app, 6, 0);
        set_scroll_row(&mut app, 5);
        assert_eq!(scroll_row(&app, inset), 5);
        app.type_text("X");
        assert_eq!(status(&app), (6, 1));
        assert!(visible_rows(&app, inset).contains(&6));
        assert_eq!(scroll_row(&app, inset), 5, "an edit in view leaves the scroll where it was");
    }

    #[test]
    fn test_ensure_cursor_visible() {
        let mut app = editor_rows(&numbered(50), 5);
        let inset = inset(&mut app);
        for _ in 0..20 { app.press(Key::Down); }
        assert_eq!(status(&app).0, 20);
        assert!(scroll_row(&app, inset) > 0);
        assert!(visible_rows(&app, inset).contains(&20));
    }

    /// The caret moving above the rows shown scrolls up to it.
    #[test]
    fn test_ensure_cursor_visible_scrolls_up() {
        let mut app = editor_rows(&numbered(30), 5);
        let inset = inset(&mut app);
        go_to(&mut app, 3, 0);
        set_scroll_row(&mut app, 20);
        assert_eq!(scroll_row(&app, inset), 20);
        app.press(Key::Up);
        assert_eq!(status(&app).0, 2);
        assert!(scroll_row(&app, inset) <= 2);
        assert!(visible_rows(&app, inset).contains(&2));
    }

    /// Moving up a line that is already in view does not scroll.
    #[test]
    fn test_ensure_cursor_visible_with_margin() {
        let mut app = editor_rows(&numbered(30), 5);
        let inset = inset(&mut app);
        for _ in 0..10 { app.press(Key::Down); }
        let initial = scroll_row(&app, inset);
        app.press(Key::Up);
        assert_eq!(scroll_row(&app, inset), initial);
    }

    #[test]
    fn test_cursor_movement_auto_scrolls() {
        let mut app = editor_rows(&numbered(50), 5);
        let inset = inset(&mut app);
        for _ in 0..35 { app.press(Key::Down); }
        assert!(scroll_row(&app, inset) > 0);
        assert_eq!(status(&app).0, 35);
        assert!(visible_rows(&app, inset).contains(&35));
    }

    #[test]
    fn test_ensure_cursor_visible_with_specific_height() {
        let mut app = editor_rows(&numbered(50), 5);
        let inset = inset(&mut app);
        go_to(&mut app, 20, 0);
        assert!(visible_rows(&app, inset).contains(&20));
        let row = scroll_row(&app, inset);
        assert!(row <= 20 && row >= 20 - 5, "scrolled to {row}");
    }

    /// A line's colors are the same scrolled away and back.
    #[test]
    fn test_syntax_highlighting_consistency_when_scrolling() {
        let code = "fn main() {\n    let x = 42;\n    let y = \"hello\";\n    println!(\"{} {}\", x, y);\n\n    for i in 0..10 {\n        println!(\"{}\", i);\n    }\n\n    let result = match x {\n        42 => \"answer\",\n        _ => \"unknown\",\n    };\n}\n";
        let mut app = Harness::rx(600.0, 600.0, move |cx| {
            let c = cx.input(String::from(code));
            CodeEditor::new(c).rows(4).language(Language::Rust).into()
        });
        let colors = |app: &Harness| app.paint_of(EDITOR).colors();
        let initial = colors(&app);
        assert!(initial.len() > 4, "the code is painted in several colors: {initial:?}");
        app.scroll(EDITOR, 40.0);
        assert_eq!(colors(&app), initial, "scrolled down");
        app.scroll(EDITOR, -40.0);
        assert_eq!(colors(&app), initial, "scrolled back");

        let line = code.lines().nth(3).unwrap();
        let start = code.find(line).unwrap();
        let whole = per_byte(Language::Rust, code);
        assert_eq!(&whole[start..start + line.len()], per_byte(Language::Rust, line).as_slice(), "the line colors as it does on its own");
    }

    #[test]
    fn test_home_key() {
        let mut app = editor("Hello, World!");
        go_to(&mut app, 0, 7);
        app.press(Key::Home);
        assert_eq!(status(&app), (0, 0));
    }

    #[test]
    fn test_end_key() {
        let mut app = editor("Hello, World!");
        app.press(Key::End);
        assert_eq!(status(&app), (0, 13));
    }

    #[test]
    fn test_document_start() {
        let mut app = editor_rows(&numbered(50), 5);
        let inset = inset(&mut app);
        go_to(&mut app, 25, 3);
        set_scroll_row(&mut app, 20);
        app.press_with(Key::Home, ctrl());
        assert_eq!(status(&app), (0, 0));
        assert_eq!(scroll_row(&app, inset), 0);
    }

    #[test]
    fn test_document_end() {
        let mut app = editor("First line\nSecond line\nLast line here");
        app.press_with(Key::End, ctrl());
        assert_eq!(status(&app), (2, 14));
    }
}

// ------------------------------------------------------- syntax_highlighter

mod syntax_highlighter {
    use super::*;

    /// A block comment opens on one line, carries across another and
    /// closes; the line after it is code, in more than one color.
    #[test]
    fn block_comment_opens_carries_and_closes() {
        let text = "const before = 1;\n/* opening a block comment\nstill inside the comment */\nfunction after() { return 2; }\n";
        let colors = per_byte(Language::JavaScript, text);
        let starts: Vec<usize> = core::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect();
        let line = |n: usize| &colors[starts[n]..starts[n] + text.lines().nth(n).unwrap().len()];
        let comment = line(1)[0];
        assert_eq!(comment, Some(Token::Comment));
        assert!(line(2).iter().all(|c| *c == comment), "the comment's second line");
        let code = line(3);
        assert!(code.iter().all(|c| *c != comment), "the line after `*/` is still a comment");
        let distinct: std::collections::HashSet<_> = code.iter().collect();
        assert!(distinct.len() >= 2, "`function` and `after` share a color: {distinct:?}");
    }

    /// A line on its own colors as it does at a document's start.
    #[test]
    fn a_lone_line_is_unaffected() {
        let text = "fn main() { let x = 42; }\n";
        let line = text.trim_end();
        let in_document = format!("{text}let y = 1;\n");
        assert_eq!(per_byte(Language::Rust, text)[..line.len()], per_byte(Language::Rust, &in_document)[..line.len()]);
        assert_eq!(per_byte(Language::Rust, line), per_byte(Language::Rust, text)[..line.len()]);
    }

    /// A language it does not know is plain text: one uncolored run.
    #[test]
    fn unknown_language_falls_back_to_plain_text() {
        let line = "some text in no language at all\n";
        let language = Language::from_name("Nonexistent Language");
        assert_eq!(language, Language::Plain);
        assert!(tokens(language, line).is_empty());
        assert_eq!(highlighted(language, line).words(), line);

        let app = Harness::rx(600.0, 300.0, move |cx| {
            let c = cx.input(String::from(line));
            CodeEditor::new(c).language(language).into()
        });
        assert!(app.exists("Plain text"), "the status line names it plain text");
    }

    /// The cross-line cases of GPUI-Kit's
    /// `line_by_line_matches_the_stateless_block_pass` that craft_ui's
    /// one-pass highlighter colors as GPUI-Kit's block pass does (its
    /// nested Rust comment is a gap; see the ledger).
    #[test]
    fn cross_line_strings_and_comments_color_every_line_they_cover() {
        let rust = "fn main() {\n    let s = r#\"a raw\nstring across lines\"#;\n    let n = 1;\n}\n";
        let b = per_byte(Language::Rust, rust);
        assert_eq!(b[rust.find("string across").unwrap()], Some(Token::String));
        assert_eq!(b[rust.find("let n").unwrap()], Some(Token::Keyword));

        let python = "x = 1\ndoc = '''a triple\nquoted string'''\ny = 2\n";
        let b = per_byte(Language::Python, python);
        assert_eq!(b[python.find("quoted").unwrap()], Some(Token::String));
        assert_eq!(b[python.rfind('2').unwrap()], Some(Token::Number));

        let rust = "// just a line comment\nfn after() {}\n";
        let b = per_byte(Language::Rust, rust);
        assert_eq!(b[rust.find("fn").unwrap()], Some(Token::Keyword));
    }
}

