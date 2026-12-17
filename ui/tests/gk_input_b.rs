//! GPUI-Kit's `input/state.rs` tests, second half (grapheme moves, the
//! single-line field, undo and redo, the clipboard, read-only), ported:
//! the same names and the same user-visible behavior, driven through
//! craft_ui's text field (`rx::components::TextInput`) in a headless web
//! window, the way a browser host drives it.
//!
//! Where GPUI-Kit reads `content()` and `selected_range`, these read the
//! field's value and its caret and anchor, bound to cells the app shows.
//! Where it calls an action method (`right`, `undo`, `cut`), these press
//! the key or use the host's clipboard call that runs it. See
//! `tests/gpuikit/input_b.ledger` for the ones craft_ui lacks.

use craft_ui::prelude::{Key, Modifiers};
use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;
use craft_ui::web::WebApp;
use std::cell::Cell;
use std::rc::Rc;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Field, Locked, Value, Sel }
impl Names<kind::Id> for Ids {}

fn none() -> Modifiers { Modifiers::default() }
fn shift() -> Modifiers { Modifiers { shift: true, ..Modifiers::default() } }
fn ctrl() -> Modifiers { Modifiers { control: true, ..Modifiers::default() } }
fn ctrl_shift() -> Modifiers { Modifiers { control: true, shift: true, ..Modifiers::default() } }

/// How the field under test is built.
#[derive(Clone, Copy)]
struct Field { multiline: bool, read_only: bool }

const MULTI: Field = Field { multiline: true, read_only: false };
const SINGLE: Field = Field { multiline: false, read_only: false };
const READ_ONLY: Field = Field { multiline: true, read_only: true };

/// A field holding `content` with `range` selected (anchor at its start,
/// caret at its end), focused. Its value shows as `[value]` and its
/// selection as `anchor->caret`; `outside`, when set, is the app writing
/// the value (GPUI-Kit's `set_content`); `changes` counts what observes
/// the value (how many times it changed after the first build), and
/// `heard` counts the field's `on_change` (the user's edits).
struct App { web: WebApp, changes: Rc<Cell<u32>>, heard: Rc<Cell<u32>>, outside: HostCell<Option<String>> }

fn app(content: &str, range: std::ops::Range<usize>, kind: Field) -> App {
    let (changes, heard) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let outside = HostCell::new(None::<String>);
    let (content, seen, told, set) = (String::from(content), changes.clone(), heard.clone(), outside.clone());
    let mut web = WebApp::rx(600.0, 300.0, move |cx| {
        let value = cx.input(content);
        let (anchor, caret) = (cx.input(range.start), cx.input(range.end));
        cx.effect(move |cx| set.get(cx), move |cx, to| if let Some(text) = to { cx[value] = text; });
        let first = Rc::new(Cell::new(true));
        cx.effect(move |cx| cx[value].clone(), move |_, _| if first.replace(false) { } else { seen.set(seen.get() + 1) });
        let mut field = TextInput::new(value).caret(caret).anchor(anchor).on_change(move |_, _| told.set(told.get() + 1)).id(Ids::Field);
        if kind.multiline { field = field.multiline(4); }
        if kind.read_only { field = field.read_only(); }
        column().p_4()
            .child(field)
            .child(div().id(Ids::Value).child(text(move |cx| Text::data(format!("[{}]", cx[value])))))
            .child(div().id(Ids::Sel).child(text(move |cx| Text::data(format!("{}->{}", cx[anchor], cx[caret])))))
            .into()
    });
    web.frame(0.0);
    web.harness().focus(Ids::Field);
    App { web, changes, heard, outside }
}

impl App {
    fn key(&mut self, key: Key) -> &mut Self { self.web.key_down(key, none()); self }
    fn key_with(&mut self, key: Key, m: Modifiers) -> &mut Self { self.web.key_down(key, m); self }
    fn undo(&mut self) -> &mut Self { self.key_with(Key::Char('z'), ctrl()) }
    fn redo(&mut self) -> &mut Self { self.key_with(Key::Char('z'), ctrl_shift()) }
    /// The field's value (GPUI-Kit's `content()`).
    fn content(&mut self) -> String {
        let shown = self.web.harness().text(Ids::Value);
        String::from(&shown[1..shown.len() - 1])
    }
    /// The selection as anchor and caret.
    fn ends(&mut self) -> (usize, usize) {
        let shown = self.web.harness().text(Ids::Sel);
        let (a, c) = shown.split_once("->").unwrap();
        (a.parse().unwrap(), c.parse().unwrap())
    }
    /// GPUI-Kit's `selected_range`: start to end, whichever way it was made.
    fn selected_range(&mut self) -> std::ops::Range<usize> {
        let (a, c) = self.ends();
        a.min(c)..a.max(c)
    }
    /// The app writes the value (GPUI-Kit's `set_content`).
    fn set_content(&mut self, text: &str) -> &mut Self {
        self.outside.set(Some(String::from(text)));
        self.web.frame(16.0);
        self
    }
}

mod state {
    use super::*;

    // ============================================================
    // GRAPHEMES
    // ============================================================

    #[test]
    fn test_delete_removes_entire_emoji() {
        let mut input = app("a😀b", 1..1, MULTI);
        input.key(Key::Delete);
        assert_eq!(input.content(), "ab");
        assert_eq!(input.selected_range().start, 1);
    }

    #[test]
    fn test_flag_emoji_navigation() {
        let flag = "🇯🇵";
        assert_eq!(flag.len(), 8);
        let mut input = app(&format!("x{flag}y"), 0..0, MULTI);
        input.key(Key::Right).key(Key::Right);
        assert_eq!(input.selected_range().start, 9, "the flag is one step");
    }

    #[test]
    fn test_combining_diacritical_marks() {
        let combining = "e\u{0301}";
        assert_eq!(combining.len(), 3);
        let mut input = app(&format!("a{combining}b"), 0..0, MULTI);
        input.key(Key::Right);
        assert_eq!(input.selected_range().start, 1);
        input.key(Key::Right);
        assert_eq!(input.selected_range().start, 4, "the letter and its mark are one step");
        input.key(Key::Left);
        assert_eq!(input.selected_range().start, 1);
    }

    #[test]
    fn test_multiple_combining_marks() {
        let multi_combining = "e\u{0308}\u{0301}";
        assert_eq!(multi_combining.len(), 5);
        let mut input = app(&format!("x{multi_combining}y"), 0..0, MULTI);
        input.key(Key::Right).key(Key::Right);
        assert_eq!(input.selected_range().start, 6);
    }

    #[test]
    fn test_select_emoji_with_shift() {
        let mut input = app("a😀b", 1..1, MULTI);
        input.key_with(Key::Right, shift());
        assert_eq!(input.selected_range(), 1..5, "the whole emoji is selected");
    }

    #[test]
    fn test_cjk_characters() {
        let mut input = app("a你好b", 0..0, MULTI);
        for expected in [1, 4, 7, 8] {
            input.key(Key::Right);
            assert_eq!(input.selected_range().start, expected);
        }
    }

    #[test]
    fn test_mixed_script_text() {
        let mut input = app("Hi你😀", 0..0, MULTI);
        for expected in [1, 2, 5, 9] {
            input.key(Key::Right);
            assert_eq!(input.selected_range().start, expected);
        }
        input.key(Key::Left);
        assert_eq!(input.selected_range().start, 5);
        input.key(Key::Left);
        assert_eq!(input.selected_range().start, 2);
    }

    #[test]
    fn test_variation_selector_emoji() {
        let emoji_presentation = "☺\u{FE0F}";
        assert_eq!(emoji_presentation.len(), 6);
        let mut input = app(&format!("a{emoji_presentation}b"), 0..0, MULTI);
        input.key(Key::Right).key(Key::Right);
        assert_eq!(input.selected_range().start, 7);
    }

    #[test]
    fn test_keycap_emoji() {
        let keycap = "1\u{FE0F}\u{20E3}";
        let mut input = app(&format!("x{keycap}y"), 0..0, MULTI);
        input.key(Key::Right).key(Key::Right);
        assert_eq!(input.selected_range().start, 1 + keycap.len());
    }

    // ============================================================
    // SINGLE LINE
    // ============================================================

    #[test]
    fn test_single_line_enter_does_nothing() {
        let mut input = app("hello", 5..5, SINGLE);
        input.key(Key::Enter);
        assert_eq!(input.content(), "hello");
        assert_eq!(input.selected_range(), 5..5);
    }

    // ============================================================
    // UNDO / REDO
    // ============================================================

    #[test]
    fn test_undo_restores_content() {
        let mut input = app("hello", 5..5, MULTI);
        input.web.type_text(" world");
        assert_eq!(input.content(), "hello world");
        input.undo();
        assert_eq!(input.content(), "hello");
    }

    #[test]
    fn test_redo_restores_undone_content() {
        let mut input = app("hello", 5..5, MULTI);
        input.web.type_text(" world");
        assert_eq!(input.content(), "hello world");
        input.undo();
        assert_eq!(input.content(), "hello");
        input.redo();
        assert_eq!(input.content(), "hello world");
    }

    #[test]
    fn test_undo_with_no_history_does_nothing() {
        let mut input = app("hello", 0..0, MULTI);
        input.undo();
        assert_eq!(input.content(), "hello");
        assert_eq!(input.selected_range(), 0..0);
    }

    #[test]
    fn test_redo_with_no_history_does_nothing() {
        let mut input = app("hello", 0..0, MULTI);
        input.redo();
        assert_eq!(input.content(), "hello");
        assert_eq!(input.selected_range(), 0..0);
    }

    #[test]
    fn test_undo_restores_selection() {
        let mut input = app("hello world", 0..5, MULTI);
        input.key(Key::Backspace);
        assert_eq!(input.content(), " world");
        assert_eq!(input.selected_range(), 0..0);
        input.undo();
        assert_eq!(input.content(), "hello world");
        assert_eq!(input.selected_range(), 0..5, "the selection comes back with the text");
    }

    /// GPUI-Kit turns its time-based grouping off and types one letter at
    /// a time; craft_ui groups a run of single typed letters into one step
    /// (with no interval to turn off), so each step here is an insert of
    /// its own (two letters, which are never grouped).
    #[test]
    fn test_multiple_undo_redo() {
        let mut input = app("", 0..0, MULTI);
        for chunk in ["ab", "cd", "ef"] { input.web.type_text(chunk); }
        assert_eq!(input.content(), "abcdef");
        input.undo();
        assert_eq!(input.content(), "abcd");
        input.undo();
        assert_eq!(input.content(), "ab");
        input.undo();
        assert_eq!(input.content(), "");
        input.redo();
        assert_eq!(input.content(), "ab");
        input.redo();
        assert_eq!(input.content(), "abcd");
        input.redo();
        assert_eq!(input.content(), "abcdef");
    }

    #[test]
    fn test_new_edit_clears_redo_stack() {
        let mut input = app("hello", 5..5, MULTI);
        input.web.type_text(" world");
        assert_eq!(input.content(), "hello world");
        input.undo();
        assert_eq!(input.content(), "hello");
        input.web.type_text("!");
        assert_eq!(input.content(), "hello!");
        input.redo();
        assert_eq!(input.content(), "hello!", "nothing to redo after a new edit");
    }

    /// GPUI-Kit's `TextChanged` for a `set_content` that changes nothing:
    /// here, whatever observes the value hears nothing.
    #[test]
    fn test_set_content_unchanged_does_not_emit_text_changed() {
        let mut input = app("hello", 5..5, MULTI);
        input.set_content("hello");
        assert_eq!(input.content(), "hello");
        assert_eq!(input.changes.get(), 0, "an unchanged write must not notify");
    }

    #[test]
    fn test_set_content_changed_still_emits_text_changed() {
        let mut input = app("hello", 5..5, MULTI);
        input.set_content("world");
        assert_eq!(input.content(), "world");
        assert_eq!(input.changes.get(), 1, "a new value notifies once");
    }

    /// The field's `on_change` hears the user's edits only: the app's own
    /// write updates the value without it (GPUI-Kit's `set_content_silent`).
    #[test]
    fn test_set_content_silent_updates_without_emitting() {
        let mut input = app("hello", 5..5, MULTI);
        input.set_content("world");
        assert_eq!(input.content(), "world");
        assert_eq!(input.heard.get(), 0, "the app's write is not a user change");
        input.web.type_text("!");
        assert_eq!(input.heard.get(), 1, "while an edit is");
    }

    /// craft_ui has no `can_undo`/`can_redo` to read; the same four states,
    /// read as what Undo and Redo then do.
    #[test]
    fn test_can_undo_can_redo() {
        let mut input = app("hello", 5..5, MULTI);
        input.undo().redo();
        assert_eq!(input.content(), "hello", "nothing to undo or redo yet");
        input.web.type_text("!");
        input.redo();
        assert_eq!(input.content(), "hello!", "nothing to redo after an edit");
        input.undo();
        assert_eq!(input.content(), "hello", "but an undo");
        input.undo();
        assert_eq!(input.content(), "hello", "and then nothing more to undo");
        input.redo();
        assert_eq!(input.content(), "hello!", "but a redo");
        input.redo();
        assert_eq!(input.content(), "hello!", "and then nothing more to redo");
        input.undo();
        assert_eq!(input.content(), "hello", "the undo is back");
    }

    #[test]
    fn test_backspace_is_undoable() {
        let mut input = app("hello", 5..5, MULTI);
        input.key(Key::Backspace);
        assert_eq!(input.content(), "hell");
        input.undo();
        assert_eq!(input.content(), "hello");
    }

    #[test]
    fn test_delete_is_undoable() {
        let mut input = app("hello", 0..0, MULTI);
        input.key(Key::Delete);
        assert_eq!(input.content(), "ello");
        input.undo();
        assert_eq!(input.content(), "hello");
    }

    #[test]
    fn test_cut_is_undoable() {
        let mut input = app("hello world", 0..5, MULTI);
        assert_eq!(input.web.cut_text().as_deref(), Some("hello"));
        assert_eq!(input.content(), " world");
        input.undo();
        assert_eq!(input.content(), "hello world");
    }

    #[test]
    fn test_paste_is_undoable() {
        let mut input = app("hello", 5..5, MULTI);
        input.web.paste(" world");
        assert_eq!(input.content(), "hello world");
        input.undo();
        assert_eq!(input.content(), "hello");
    }

    #[test]
    fn test_enter_is_undoable() {
        let mut input = app("hello world", 5..5, MULTI);
        input.key(Key::Enter);
        assert_eq!(input.content(), "hello\n world");
        input.undo();
        assert_eq!(input.content(), "hello world");
    }

    // ============================================================
    // READ-ONLY
    // ============================================================

    #[test]
    fn test_read_only_refuses_typed_text() {
        let mut input = app("hello", 5..5, READ_ONLY);
        input.web.type_text("x");
        input.key(Key::Char('y'));
        assert_eq!(input.content(), "hello");
        assert_eq!(input.selected_range(), 5..5);
    }

    #[test]
    fn test_read_only_refuses_marked_text() {
        let mut input = app("hello", 5..5, READ_ONLY);
        input.web.compose("\u{3053}");
        assert_eq!(input.content(), "hello");
        assert_eq!(input.web.harness().texts().iter().filter(|t| t.contains('\u{3053}')).count(), 0, "no composition is shown");
        input.key(Key::Right);
        assert_eq!(input.content(), "hello", "nor committed by the next key");
    }

    #[test]
    fn test_read_only_refuses_the_delete_family_without_moving_the_selection() {
        let mut input = app("hello world", 5..5, READ_ONLY);
        let alt = Modifiers { alt: true, ..Modifiers::default() };
        let cmd = Modifiers { platform: true, ..Modifiers::default() };
        for m in [none(), ctrl(), alt, cmd] {
            input.key_with(Key::Backspace, m).key_with(Key::Delete, m);
        }
        input.key(Key::Enter).key(Key::Space).key(Key::Tab);
        assert_eq!(input.content(), "hello world");
        assert_eq!(input.selected_range(), 5..5, "a refused delete must not move the selection either");
    }

    #[test]
    fn test_read_only_refuses_paste_and_undo() {
        let mut input = app("hello", 5..5, READ_ONLY);
        input.web.paste(" there");
        assert_eq!(input.content(), "hello");
        input.undo().redo();
        assert_eq!(input.content(), "hello");
    }

    #[test]
    fn test_read_only_cut_copies_without_removing() {
        let mut input = app("hello world", 0..5, READ_ONLY);
        assert_eq!(input.web.cut_text().as_deref(), Some("hello"), "cut should still have copied");
        assert_eq!(input.content(), "hello world");
    }

    /// GPUI-Kit's `insert_text` is the owner's insert at the caret; here
    /// the app writes the value, which a read-only field takes all the same.
    #[test]
    fn test_read_only_still_moves_selects_and_takes_set_content() {
        let mut input = app("hello world", 5..5, READ_ONLY);
        input.key(Key::Left);
        assert_eq!(input.selected_range(), 4..4);
        input.key_with(Key::Char('a'), ctrl());
        assert_eq!(input.selected_range(), 0..11);
        input.set_content("replaced");
        assert_eq!(input.content(), "replaced");
        input.set_content("!replaced");
        assert_eq!(input.content(), "!replaced");
    }

    /// GPUI-Kit flips a flag on the state. A craft_ui field can follow a
    /// rule in place (`read_only_with`, `gkfix_text.rs`); here the app
    /// instead shows an editable field where the read-only one was, over
    /// the same value: assistive technology hears the change, and typing
    /// then edits.
    #[test]
    fn test_read_only_can_be_lifted() {
        let lift = HostCell::new(false);
        let set = lift.clone();
        let mut web = WebApp::rx(600.0, 300.0, move |cx| {
            let value = cx.input(String::from("hello"));
            column().p_4()
                .child(craft_ui::rx::show(move |cx| set.get(cx)).then(move |_| TextInput::new(value).id(Ids::Field).into())
                    .otherwise(move |_| TextInput::new(value).read_only().id(Ids::Locked).into()))
                .child(div().id(Ids::Value).child(text(move |cx| Text::data(cx[value].clone()))))
                .into()
        });
        web.frame(0.0);
        let read_only = |web: &mut WebApp| web.harness().accessibility().into_iter().find(|n| n.role == craft_ui::a11y::Role::TextInput).unwrap().read_only;
        assert!(read_only(&mut web));
        lift.set(true);
        web.frame(16.0);
        assert!(!read_only(&mut web));
        web.harness().focus(Ids::Field);
        web.key_down(Key::End, none());
        web.key_down(Key::Char('!'), none());
        assert_eq!(web.harness().text(Ids::Value), "hello!");
    }
}
