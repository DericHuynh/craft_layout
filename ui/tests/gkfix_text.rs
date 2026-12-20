//! GPUI-Kit text-editing tests that craft_ui once lacked (the `gap` lines
//! of `tests/gpuikit/{elements_e,input_a,input_b,editor_a,editor_b}.ledger`),
//! ported under GPUI-Kit's names: the same user-visible behavior, driven
//! through craft_ui's `TextInput` and `CodeEditor` in a headless window,
//! with keys, the pointer, the host's clipboard calls, and the app's own
//! writes to the cells the field is bound to.
//!
//! Where GPUI-Kit calls an action method (`delete_word_left`, `page_down`,
//! `cut`), these press the key the keymap binds to it, or make the host's
//! clipboard call; where it reads `content()` and `selected_range`, these
//! read the cells the field edits.

use craft_ui::a11y::Role;
use craft_ui::app::Target;
use craft_ui::prelude::*;
use craft_ui::rx::{self, components::*};
use craft_ui::web::WebApp;
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Field, Value, Sel, Top, Elsewhere }
impl Names<kind::Id> for Ids {}

fn none() -> Modifiers { Modifiers::default() }
fn shift() -> Modifiers { Modifiers { shift: true, ..Modifiers::default() } }
fn ctrl() -> Modifiers { Modifiers { control: true, ..Modifiers::default() } }
fn ctrl_shift() -> Modifiers { Modifiers { control: true, shift: true, ..Modifiers::default() } }
fn alt() -> Modifiers { Modifiers { alt: true, ..Modifiers::default() } }
fn cmd() -> Modifiers { Modifiers { platform: true, ..Modifiers::default() } }
fn t(s: &'static str) -> Text { Text::untranslated(s) }

/// The field under test: several lines or one, and how it is built.
#[derive(Clone, Copy)]
struct Kind { multiline: bool }

const MULTI: Kind = Kind { multiline: true };
const SINGLE: Kind = Kind { multiline: false };

/// A focused field holding `content` with its selection anchored at
/// `range.start` and the caret at `range.end`. Its value shows as
/// `[value]` and its selection as `anchor->caret`; `outside` is the app
/// writing the value (GPUI-Kit's `set_content`).
struct App { web: WebApp, outside: HostCell<Option<String>> }

fn app(content: &str, range: Range<usize>, kind: Kind) -> App {
    let outside = HostCell::new(None::<String>);
    let (content, set) = (String::from(content), outside.clone());
    let mut web = WebApp::rx(600.0, 400.0, move |cx| {
        let value = cx.input(content);
        let (anchor, caret) = (cx.input(range.start), cx.input(range.end));
        cx.effect(move |cx| set.get(cx), move |cx, to| if let Some(text) = to { cx[value] = text; });
        let mut field = TextInput::new(value).caret(caret).anchor(anchor).id(Ids::Field);
        if kind.multiline { field = field.multiline(4); }
        column().p_4()
            .child(field)
            .child(div().id(Ids::Value).child(text(move |cx| Text::data(format!("[{}]", cx[value])))))
            .child(div().id(Ids::Sel).child(text(move |cx| Text::data(format!("{}->{}", cx[anchor], cx[caret])))))
            .into()
    });
    web.frame(0.0);
    web.harness().focus(Ids::Field);
    App { web, outside }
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
    fn selected_range(&mut self) -> Range<usize> {
        let (a, c) = self.ends();
        a.min(c)..a.max(c)
    }
    /// The app writes the value (GPUI-Kit's `set_content`).
    fn set_content(&mut self, text: &str) -> &mut Self {
        self.outside.set(Some(String::from(text)));
        self.web.frame(16.0);
        self
    }
    /// The host's cut (GPUI-Kit's `cut`): what it put on the clipboard.
    fn cut(&mut self) -> Option<String> { self.web.cut_text() }
}

// ------------------------------------------------------------- elements_e

mod text_field {
    use super::*;

    /// A field holding "kept", focused, then disabled while it has focus
    /// (as the app's code may do); typing, a paste and a delete after it
    /// change nothing. The same for a field disabled from the start that
    /// the app focuses.
    pub(super) fn typed_while_disabled(multiline: bool) -> (String, String) {
        let off = HostCell::new(false);
        let set = off.clone();
        let mut web = WebApp::rx(400.0, 300.0, move |cx| {
            let value = cx.input(String::from("kept"));
            let set = set.clone();
            let input = TextInput::new(value).label(t("Field")).disabled(move |cx| set.get(cx)).id(Ids::Field);
            let input = if multiline { input.multiline(3) } else { input };
            rx::column().child(input).child(rx::text(move |cx| Text::data(cx[value].clone())).id(Ids::Value)).into()
        });
        web.frame(0.0);
        web.harness().focus(Ids::Field);
        assert!(web.harness().is_focused(Ids::Field), "the field had focus first, so this measures something");
        off.set(true);
        web.frame(16.0);
        let disabled = web.harness().accessibility().into_iter().find(|n| n.role == Role::TextInput).unwrap().disabled;
        assert!(disabled, "and is read as disabled");
        web.harness().press(Key::Home).type_text("x");
        web.harness().press(Key::Delete).press(Key::Enter);
        web.paste("y");
        web.harness().press_with(Key::Char('z'), ctrl());
        let after_focus = web.harness().text(Ids::Value);
        // Focused by the app's code while disabled.
        web.harness().focus(Ids::Field).type_text("x");
        (after_focus, web.harness().text(Ids::Value))
    }

    #[test]
    fn a_disabled_field_does_not_take_a_keystroke() {
        assert_eq!(typed_while_disabled(false), (String::from("kept"), String::from("kept")));
    }
}

mod textarea {
    use super::*;

    /// Tab in a focused field of several lines that types tabs (`tab_types`,
    /// as code fields do) types a tab and keeps focus; Shift+Tab and
    /// Ctrl+Tab still move focus, so the keyboard is never kept in the field
    /// (WCAG 2.1.2). GPUI-Kit's textarea always does this; craft_ui's plain
    /// text area leaves on Tab as native ones do
    /// (`a_plain_text_area_leaves_on_tab`).
    #[test]
    fn tab_stays_inside_a_focused_text_input() {
        let mut app = Harness::rx(400.0, 400.0, |cx| {
            let value = cx.input(String::from("ab"));
            rx::column()
                .child(TextInput::new(value).label(t("Notes")).multiline(3).tab_types().id(Ids::Field))
                .child(Button::new(t("Elsewhere")).id(Ids::Elsewhere))
                .child(rx::text(move |cx| Text::data(cx[value].clone())).id(Ids::Value))
                .into()
        });
        app.focus(Ids::Field);
        assert!(app.is_focused(Ids::Field), "the textarea was never focused, so this measures nothing");
        app.press(Key::Tab);
        assert!(app.is_focused(Ids::Field), "Tab moved focus out of a focused text input");
        assert!(app.text(Ids::Value).contains('\t'), "Tab did not reach the input's own handler");
        app.press_with(Key::Tab, ctrl());
        assert!(app.is_focused(Ids::Elsewhere), "Ctrl+Tab moves on");
        app.focus(Ids::Field).press_with(Key::Tab, shift());
        assert!(!app.is_focused(Ids::Field), "Shift+Tab moves back");
        assert_eq!(app.text(Ids::Value).matches('\t').count(), 1, "neither typed a tab");
    }

    /// A plain text area of several lines leaves on Tab, as browsers' and
    /// Windows' do: Tab never types into a field that did not ask for it.
    #[test]
    fn a_plain_text_area_leaves_on_tab() {
        let mut app = Harness::rx(400.0, 400.0, |cx| {
            let value = cx.input(String::from("ab"));
            rx::column()
                .child(TextInput::new(value).label(t("Notes")).multiline(3).id(Ids::Field))
                .child(Button::new(t("Elsewhere")).id(Ids::Elsewhere))
                .child(rx::text(move |cx| Text::data(cx[value].clone())).id(Ids::Value))
                .into()
        });
        app.focus(Ids::Field).press(Key::Tab);
        assert!(app.is_focused(Ids::Elsewhere));
        assert_eq!(app.text(Ids::Value), "ab");
    }

    #[test]
    fn a_disabled_textarea_does_not_take_a_keystroke() {
        assert_eq!(super::text_field::typed_while_disabled(true), (String::from("kept"), String::from("kept")));
    }

    /// `read_only_with` follows a rule: when it stops holding, the same
    /// mounted field takes typing and is read as editable.
    #[test]
    fn read_only_false_lifts_a_read_only_state() {
        let locked = HostCell::new(true);
        let set = locked.clone();
        let mut web = WebApp::rx(400.0, 300.0, move |cx| {
            let value = cx.input(String::from("kept"));
            let set = set.clone();
            rx::column()
                .child(TextInput::new(value).label(t("Notes")).multiline(3).read_only_with(move |cx| set.get(cx)).id(Ids::Field))
                .child(rx::text(move |cx| Text::data(cx[value].clone())).id(Ids::Value))
                .into()
        });
        web.frame(0.0);
        let read_only = |web: &mut WebApp| web.harness().accessibility().into_iter().find(|n| n.role == Role::TextInput).unwrap().read_only;
        web.harness().focus(Ids::Field).press_with(Key::Home, ctrl()).type_text("x");
        assert_eq!(web.harness().text(Ids::Value), "kept", "read-only first");
        assert!(read_only(&mut web));
        locked.set(false);
        web.frame(16.0);
        assert!(!read_only(&mut web), "read as editable once lifted");
        web.harness().press_with(Key::Home, ctrl()).type_text("x");
        assert_eq!(web.harness().text(Ids::Value), "xkept");
    }
}

// ------------------------------------------------------------- input/state

mod state {
    use super::*;

    /// Copy with a selection is the field's: the key stops there, and the
    /// host's copy takes the selection.
    #[test]
    fn test_copy_with_selection_stops_at_the_input() {
        let outer_ran = Rc::new(Cell::new(false));
        let ran = outer_ran.clone();
        let mut web = WebApp::rx(500.0, 300.0, move |cx| {
            let value = cx.input(String::from("hello world"));
            let (anchor, caret) = (cx.input(6usize), cx.input(11usize));
            let ran = ran.clone();
            column()
                .on(rx::KeyDown, move |_, event| if event.key == Key::Char('c') { ran.set(true) })
                .child(TextInput::new(value).caret(caret).anchor(anchor).multiline(3).id(Ids::Field))
                .into()
        });
        web.frame(16.0);
        web.harness().focus(Ids::Field);
        web.harness().press_with(Key::Char('c'), ctrl());
        assert!(!outer_ran.get(), "an input with a selection let Copy escape to the outer handler");
        assert_eq!(web.copy_text().as_deref(), Some("world"));
    }

    /// The app writing the value starts the field over: the selection and
    /// any composition go. GPUI-Kit puts the caret at 0; craft_ui at the
    /// end of the new text, where HTML puts a field's caret when a script
    /// sets its value (and where a combobox writing its choice wants it).
    #[test]
    fn test_set_content_resets_selection() {
        let mut input = app("hello world", 3..8, MULTI);
        craft_ui::editing::compose("zz");
        input.set_content("new content");
        assert_eq!(input.content(), "new content");
        assert_eq!(input.ends(), (11, 11), "nothing selected, the caret at the end");
        assert!(!input.web.harness().texts().iter().any(|t| t.contains("zz")), "no composition is shown");
        input.web.harness().type_text("!");
        assert_eq!(input.content(), "new content!", "and the caret is where typing goes");
    }

    /// The word at an offset (`craft_ui::editing::word_range_at`): an
    /// offset at either end of a word is in it.
    #[test]
    fn test_word_range_at_boundary() {
        use craft_ui::editing::word_range_at;
        assert_eq!(word_range_at("hello world", 5), 0..5);
        assert_eq!(word_range_at("hello world", 8), 6..11);
        assert_eq!(word_range_at("hello world", 0), 0..5);
        assert_eq!(word_range_at("hello world", 11), 6..11);
        assert_eq!(word_range_at("", 0), 0..0);
    }

    /// A double click selects the word under the pointer, a triple click
    /// its line; a click after a pause is a single one again.
    #[test]
    fn a_double_click_selects_a_word_and_a_triple_click_a_line() {
        let mut input = app("hello world\nsecond line", 0..0, MULTI);
        let text = input.web.harness().bounds(Target::Text("hello world\nsecond line"));
        // Inside "world" on the first line.
        let at = Target::Point(text.x + text.width * 0.6, text.y + 4.0);
        input.web.harness().click(at);
        let (_, caret) = input.ends();
        assert!((6..=11).contains(&caret), "a single click puts the caret in \"world\": {caret}");
        input.web.harness().click(at);
        assert_eq!(input.selected_range(), 6..11, "a double click selects the word");
        input.web.harness().click(at);
        assert_eq!(input.selected_range(), 0..12, "a triple click the line, with its break");
        input.web.harness().advance(1000.0).click(at);
        let (anchor, caret) = input.ends();
        assert_eq!(anchor, caret, "a click after a pause selects nothing");
    }

    // ============================================================
    // SINGLE LINE
    // ============================================================

    #[test]
    fn test_single_line_set_content_strips_newlines() {
        let mut input = app("", 0..0, SINGLE);
        input.set_content("hello\nworld\r\nfoo");
        assert_eq!(input.content(), "hello world foo");
        input.key_with(Key::Char('a'), ctrl());
        input.web.paste("one\ntwo");
        assert_eq!(input.content(), "one two", "a paste too");
    }

    /// Whether a field takes several lines is read as `aria-multiline`.
    #[test]
    fn test_single_line_multiline_getter() {
        let multiline = |kind: Kind| {
            let mut input = app("hello", 0..0, kind);
            input.web.harness().accessibility().into_iter().find(|n| n.role == Role::TextInput).unwrap().multiline
        };
        assert!(!multiline(SINGLE));
        assert!(multiline(MULTI));
    }

    #[test]
    fn test_single_line_up_moves_to_start() {
        let mut input = app("hello world", 5..5, SINGLE);
        input.key(Key::Up);
        assert_eq!(input.selected_range(), 0..0);
    }

    #[test]
    fn test_single_line_down_moves_to_end() {
        let mut input = app("hello world", 5..5, SINGLE);
        input.key(Key::Down);
        assert_eq!(input.selected_range(), 11..11);
    }

    #[test]
    fn test_single_line_select_up_selects_to_start() {
        let mut input = app("hello world", 5..5, SINGLE);
        input.key_with(Key::Up, shift());
        assert_eq!(input.ends(), (5, 0), "0..5, reversed (the caret at its start)");
    }

    #[test]
    fn test_single_line_select_down_selects_to_end() {
        let mut input = app("hello world", 5..5, SINGLE);
        input.key_with(Key::Down, shift());
        assert_eq!(input.ends(), (5, 11));
    }

    // ============================================================
    // UNDO
    // ============================================================

    #[test]
    fn test_set_content_clears_history() {
        let mut input = app("hello", 5..5, MULTI);
        input.web.paste(" world");
        assert_eq!(input.content(), "hello world");
        input.set_content("new content");
        input.undo();
        assert_eq!(input.content(), "new content", "nothing to undo");
        input.redo();
        assert_eq!(input.content(), "new content", "nor to redo");
    }

    // ============================================================
    // CUT A LINE
    // ============================================================

    #[test]
    fn test_cut_line_with_no_selection() {
        let mut input = app("line1\nline2\nline3", 8..8, MULTI);
        assert_eq!(input.cut().as_deref(), Some("line2\n"));
        assert_eq!(input.content(), "line1\nline3");
    }

    #[test]
    fn test_cut_first_line_with_no_selection() {
        let mut input = app("line1\nline2\nline3", 2..2, MULTI);
        assert_eq!(input.cut().as_deref(), Some("line1\n"));
        assert_eq!(input.content(), "line2\nline3");
    }

    #[test]
    fn test_cut_last_line_with_no_selection() {
        let mut input = app("line1\nline2\nline3", 14..14, MULTI);
        assert_eq!(input.cut().as_deref(), Some("\nline3"));
        assert_eq!(input.content(), "line1\nline2");
    }

    #[test]
    fn test_cut_empty_line() {
        let mut input = app("line1\n\nline3", 6..6, MULTI);
        assert_eq!(input.cut().as_deref(), Some("\n"));
        assert_eq!(input.content(), "line1\nline3");
    }

    #[test]
    fn test_cut_only_line_with_no_selection() {
        let mut input = app("hello", 2..2, MULTI);
        assert_eq!(input.cut().as_deref(), Some("hello"));
        assert_eq!(input.content(), "");
    }

    #[test]
    fn test_cut_line_is_undoable() {
        let mut input = app("line1\nline2\nline3", 8..8, MULTI);
        input.cut();
        assert_eq!(input.content(), "line1\nline3");
        input.undo();
        assert_eq!(input.content(), "line1\nline2\nline3");
        assert_eq!(input.selected_range(), 8..8, "the caret back where it was");
    }

    /// One line keeps a native field's cut: with nothing selected, nothing.
    #[test]
    fn a_single_line_cut_with_no_selection_takes_nothing() {
        let mut input = app("hello", 2..2, SINGLE);
        assert_eq!(input.cut(), None);
        assert_eq!(input.content(), "hello");
    }

    // ============================================================
    // DELETE A WORD, OR TO THE LINE'S ENDS
    // ============================================================

    /// The word keys: Ctrl on Windows and Linux, Option (Alt) on macOS.
    const WORD: [fn() -> Modifiers; 2] = [ctrl, alt];

    #[test]
    fn test_delete_word_left() {
        for m in WORD {
            let mut input = app("hello world", 5..5, MULTI);
            input.key_with(Key::Backspace, m());
            assert_eq!(input.content(), " world");
            assert_eq!(input.selected_range(), 0..0);
        }
    }

    #[test]
    fn test_delete_word_left_with_selection() {
        for m in WORD {
            let mut input = app("hello world", 0..5, MULTI);
            input.key_with(Key::Backspace, m());
            assert_eq!(input.content(), " world");
        }
    }

    #[test]
    fn test_delete_word_left_at_start() {
        for m in WORD {
            let mut input = app("hello world", 0..0, MULTI);
            input.key_with(Key::Backspace, m());
            assert_eq!(input.content(), "hello world");
        }
    }

    #[test]
    fn test_delete_word_right() {
        for m in WORD {
            let mut input = app("hello world", 0..0, MULTI);
            input.key_with(Key::Delete, m());
            assert_eq!(input.content(), " world");
            assert_eq!(input.selected_range(), 0..0);
        }
    }

    #[test]
    fn test_delete_word_right_with_selection() {
        for m in WORD {
            let mut input = app("hello world", 0..5, MULTI);
            input.key_with(Key::Delete, m());
            assert_eq!(input.content(), " world");
        }
    }

    #[test]
    fn test_delete_word_right_at_end() {
        for m in WORD {
            let mut input = app("hello world", 11..11, MULTI);
            input.key_with(Key::Delete, m());
            assert_eq!(input.content(), "hello world");
        }
    }

    #[test]
    fn test_delete_to_beginning_of_line() {
        let mut input = app("hello world", 5..5, MULTI);
        input.key_with(Key::Backspace, cmd());
        assert_eq!(input.content(), " world");
        assert_eq!(input.selected_range(), 0..0);
    }

    #[test]
    fn test_delete_to_beginning_of_line_multiline() {
        let mut input = app("line1\nline2\nline3", 8..8, MULTI);
        input.key_with(Key::Backspace, cmd());
        assert_eq!(input.content(), "line1\nne2\nline3");
    }

    #[test]
    fn test_delete_to_beginning_of_line_at_start() {
        let mut input = app("hello world", 0..0, MULTI);
        input.key_with(Key::Backspace, cmd());
        assert_eq!(input.content(), "hello world");
    }

    #[test]
    fn test_delete_to_end_of_line() {
        let mut input = app("hello world", 5..5, MULTI);
        input.key_with(Key::Delete, cmd());
        assert_eq!(input.content(), "hello");
        assert_eq!(input.selected_range(), 5..5);
    }

    #[test]
    fn test_delete_to_end_of_line_multiline() {
        let mut input = app("line1\nline2\nline3", 8..8, MULTI);
        input.key_with(Key::Delete, cmd());
        assert_eq!(input.content(), "line1\nli\nline3");
    }

    #[test]
    fn test_delete_to_end_of_line_at_end() {
        let mut input = app("hello world", 11..11, MULTI);
        input.key_with(Key::Delete, cmd());
        assert_eq!(input.content(), "hello world");
    }

    #[test]
    fn test_delete_word_left_is_undoable() {
        let mut input = app("hello world", 5..5, MULTI);
        input.key_with(Key::Backspace, ctrl());
        assert_eq!(input.content(), " world");
        input.undo();
        assert_eq!(input.content(), "hello world");
    }

    #[test]
    fn test_delete_word_right_is_undoable() {
        let mut input = app("hello world", 0..0, MULTI);
        input.key_with(Key::Delete, ctrl());
        assert_eq!(input.content(), " world");
        input.undo();
        assert_eq!(input.content(), "hello world");
    }

    #[test]
    fn test_delete_to_beginning_of_line_is_undoable() {
        let mut input = app("hello world", 5..5, MULTI);
        input.key_with(Key::Backspace, cmd());
        assert_eq!(input.content(), " world");
        input.undo();
        assert_eq!(input.content(), "hello world");
    }

    #[test]
    fn test_delete_to_end_of_line_is_undoable() {
        let mut input = app("hello world", 5..5, MULTI);
        input.key_with(Key::Delete, cmd());
        assert_eq!(input.content(), "hello");
        input.undo();
        assert_eq!(input.content(), "hello world");
    }

    /// A word deleted after typing is a step of its own to undo.
    #[test]
    fn a_deleted_word_is_one_undo_step_after_typing() {
        let mut input = app("hello", 5..5, MULTI);
        input.web.harness().type_text(" big world");
        input.key_with(Key::Backspace, ctrl());
        assert_eq!(input.content(), "hello big ");
        input.undo();
        assert_eq!(input.content(), "hello big world");
    }
}

// ------------------------------------------------------------- editor

/// A focused code editor `rows` tall over `code`, its caret at byte
/// `caret` and its top row at `top`, both bound to cells shown for the
/// test to read (`Ids::Sel` holds the caret, `Ids::Top` the top row);
/// `write_top` is the app writing the top row.
struct Editor { app: WebApp, write_top: HostCell<Option<usize>> }

fn code_editor(code: &str, rows: u32, caret: usize, top: usize) -> Editor {
    let write_top = HostCell::new(None::<usize>);
    let (code, set) = (String::from(code), write_top.clone());
    let mut app = WebApp::rx(600.0, 1200.0, move |cx| {
        let value = cx.input(code);
        let (at, row) = (cx.input(caret), cx.input(top));
        cx.effect(move |cx| set.get(cx), move |cx, to| if let Some(to) = to { cx[row] = to; });
        column()
            .child(CodeEditor::new(value).rows(rows).caret(at).scroll_row(row).id(Ids::Field))
            .child(text(move |cx| Text::data(format!("top {}", cx[row]))).id(Ids::Top))
            .child(text(move |cx| Text::data(cx[value].clone())).id(Ids::Value))
            .child(text(move |cx| Text::data(format!("{}", cx[at]))).id(Ids::Sel))
            .into()
    });
    app.frame(0.0);
    app.harness().focus(Target::Named("Code editor"));
    app.frame(16.0);
    Editor { app, write_top }
}

impl Editor {
    fn scroll_row(&mut self) -> usize { self.app.harness().text(Ids::Top)["top ".len()..].parse().unwrap() }
    fn set_scroll_row(&mut self, row: usize) {
        self.write_top.set(Some(row));
        self.app.frame(32.0);
        self.write_top.set(None);
        self.app.frame(48.0);
    }
    /// Wheel by `rows` lines.
    fn scroll_by(&mut self, rows: i32) {
        self.app.harness().scroll(Target::Named("Code editor"), rows as f32 * 20.0);
        self.app.frame(64.0);
    }
    fn caret(&mut self) -> usize { self.app.harness().text(Ids::Sel).parse().unwrap() }
    /// The caret's row and column (characters), from 0.
    fn cursor(&mut self) -> (usize, usize) {
        let (text, at) = (self.app.harness().text(Ids::Value), self.caret());
        let before = &text[..at.min(text.len())];
        let start = before.rfind('\n').map_or(0, |i| i + 1);
        (before.matches('\n').count(), before[start..].chars().count())
    }
    /// The rows drawn inside the field (those whose middle is in it).
    fn rows_shown(&mut self) -> Range<usize> {
        let harness = self.app.harness();
        let value = harness.text(Ids::Value);
        let field = harness.accessibility().into_iter().find(|n| n.role == Role::TextInput).unwrap().bounds;
        let code = harness.bounds(Target::Text(&value));
        let lines = value.split('\n').count();
        let line = code.height / lines as f32;
        (0..lines).filter(|i| { let mid = code.y + (*i as f32 + 0.5) * line; mid > field.y && mid < field.y + field.height }).fold(None, |r: Option<Range<usize>>, i| Some(r.map_or(i..i + 1, |r| r.start..i + 1))).unwrap_or(0..0)
    }
    fn press(&mut self, key: Key, m: Modifiers) -> &mut Self { self.app.key_down(key, m); self.app.frame(80.0); self }
}

fn numbered(n: usize) -> String { (0..n).map(|i| format!("Line {i}")).collect::<Vec<_>>().join("\n") }

/// The byte offset of `row`, `col` in `numbered` text.
fn offset(text: &str, row: usize, col: usize) -> usize {
    text.split('\n').take(row).map(|l| l.len() + 1).sum::<usize>() + col
}

mod editor {
    use super::*;

    #[test]
    fn literal_bidi_controls_survive_in_source_and_the_accessible_value() {
        let line = "let name = \"\u{2068}שלום\u{2069}\";";
        for source in [String::from(line), format!("{line}\n{}", numbered(200))] {
            let mut editor = code_editor(&source, 8, 0, 0);
            let harness = editor.app.harness();
            assert_eq!(harness.value(Target::Named("Code editor")), source);
            assert!(harness.texts().iter().any(|text| text == &source));
        }
    }

    #[test]
    fn active_row_is_painted_behind_the_code_and_gutter() {
        use craft_ui::exhaustive::PaintOpRef;
        let mut editor = code_editor("let a = 1;\nlet b = 2;", 3, 0, 0);
        let scene = editor.app.harness().paint_of(Target::Named("Code editor"));
        let active_row = scene.ops.iter().position(|op| matches!(op.as_exhaustive(), PaintOpRef::Quad { background: Some(_), opacity, bounds, .. }
            if (*opacity - 0.6).abs() < 0.01 && (bounds.height - 20.0).abs() < 0.01));
        let first_text = scene.ops.iter().position(|op| matches!(op.as_exhaustive(), PaintOpRef::Glyphs { .. }));
        assert!(active_row.expect("active row fill") < first_text.expect("editor text"));
    }

    #[test]
    fn opening_a_large_buffer_honors_the_app_owned_caret() {
        let document = HostCell::new((String::new(), 0usize));
        let incoming = document.clone();
        let mut app = WebApp::rx(600.0, 420.0, move |cx| {
            let code = cx.input(String::new());
            let caret = cx.input(0usize);
            cx.effect(move |cx| incoming.get(cx), move |cx, (text, at)| {
                cx[code] = text;
                cx[caret] = at;
            });
            CodeEditor::new(code).rows(8).caret(caret).into()
        });
        app.frame(0.0);
        app.harness().focus(Target::Named("Code editor"));
        document.set((numbered(4096), 3));
        app.frame(16.0);
        let state = app.text_input_state().unwrap();
        assert_eq!(state.selection, (3, 3));
        assert!(state.text.ends_with("Line 4095"));
        assert!(state.selection_rect.y < state.control_rect.y + 30.0);
    }

    /// The app sets the top row, and reads it back; as far as the last
    /// line at the top.
    #[test]
    fn test_set_scroll_row() {
        let mut ed = code_editor(&numbered(5), 2, 0, 0);
        ed.set_scroll_row(2);
        assert_eq!(ed.scroll_row(), 2);
        assert_eq!(ed.rows_shown(), 2..4);
        ed.set_scroll_row(100);
        assert_eq!(ed.scroll_row(), 4, "5 lines, the last at the top");
        assert_eq!(ed.rows_shown(), 4..5);
    }

    #[test]
    fn test_visible_row_range_at_end() {
        let code = numbered(20);
        let mut ed = code_editor(&code, 5, 0, 0);
        ed.set_scroll_row(17);
        assert_eq!(ed.scroll_row(), 17);
        assert_eq!(CodeEditor::visible_rows(&code, ed.scroll_row(), 5), 17..20);
        assert_eq!(ed.rows_shown(), 17..20, "drawn so too");
    }

    #[test]
    fn test_scroll_by_beyond_bounds() {
        let mut ed = code_editor(&numbered(10), 5, 0, 0);
        ed.scroll_by(100);
        assert_eq!(ed.scroll_row(), 9, "10 lines, the last at the top");
        ed.scroll_by(-200);
        assert_eq!(ed.scroll_row(), 0);
    }

    /// Page Up moves the caret and the scroll up by a field's height less
    /// a line (24 lines in a field 25 tall, as GPUI-Kit's page).
    #[test]
    fn test_page_up() {
        let code = numbered(100);
        let mut ed = code_editor(&code, 25, offset(&code, 50, 5), 45);
        assert_eq!(ed.scroll_row(), 45);
        ed.press(Key::PageUp, none());
        let row = ed.cursor().0;
        assert!((26..50).contains(&row), "row {row}");
        assert!(ed.scroll_row() < 45);

        let mut ed = code_editor(&code, 25, offset(&code, 5, 0), 0);
        ed.press(Key::PageUp, none());
        assert_eq!(ed.cursor().0, 0);
        assert_eq!(ed.scroll_row(), 0);
    }

    #[test]
    fn test_page_down() {
        let code = numbered(100);
        let mut ed = code_editor(&code, 25, offset(&code, 10, 5), 5);
        ed.press(Key::PageDown, none());
        let row = ed.cursor().0;
        assert!(row > 10 && row <= 34, "row {row}");
        assert!(ed.scroll_row() > 5);

        let mut ed = code_editor(&code, 25, offset(&code, 95, 0), 90);
        ed.press(Key::PageDown, none());
        assert_eq!(ed.cursor().0, 99);
    }

    /// Page Down without Shift drops a selection; with Shift it extends it.
    #[test]
    fn test_navigation_with_selection() {
        let mut input = app(&numbered(10), 7..14, MULTI);
        input.key(Key::End);
        let (a, c) = input.ends();
        assert_eq!(a, c, "End drops the selection");
        input.key_with(Key::Up, shift());
        input.key_with(Key::End, shift());
        let (a, c) = input.ends();
        assert_ne!(a, c, "Shift+End keeps it");
        input.key(Key::PageDown);
        let (a, c) = input.ends();
        assert_eq!(a, c, "Page Down drops it");
        input.key_with(Key::Up, shift());
        input.key_with(Key::PageDown, shift());
        let (a, c) = input.ends();
        assert_ne!(a, c, "Shift+Page Down keeps it");
    }
}

mod editor_tests {
    use super::*;

    /// Down from column 10 lands at the end of a 5-character line, and the
    /// next Down goes back to column 10.
    #[test]
    fn test_goal_column_maintains_on_shorter_line() {
        let code = "Long line here\nShort\nAnother long line";
        let mut ed = code_editor(code, 8, 10, 0);
        ed.press(Key::Down, none());
        assert_eq!(ed.cursor(), (1, 5), "the end of the short line");
        ed.press(Key::Down, none());
        assert_eq!(ed.cursor(), (2, 10), "back to column 10");
        ed.press(Key::Up, none()).press(Key::Up, none());
        assert_eq!(ed.cursor(), (0, 10), "and up again");
        ed.press(Key::Down, none()).press(Key::Left, none()).press(Key::Up, none());
        assert_eq!(ed.cursor(), (0, 4), "a move across sets a new column");
    }
}
