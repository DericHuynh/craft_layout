//! A code editor: a text field for code, with syntax colors, numbered
//! lines and a status line, after the kit's `Editor`.
//!
//! With the `syntax` feature, Rust, JSON, TOML and JavaScript use a
//! retained craft_syntax parse through the visible lines. An edit reuses
//! unchanged syntax nodes and their highlight captures. Other languages
//! and builds without the feature use the tokenizer.

use super::{Binding, Bound, IntoBinding, Labeled, div};
use crate::a11y::Role;
use crate::highlight::{CodeHighlighting, Language, SyntaxColors};
#[cfg(all(test, feature = "syntax"))]
use crate::highlight::SyntaxTheme;
use crate::rx::Text;
use crate::strings::KitMessage;
use crate::style::{StyleRefinement, Styled};
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::string::String;

/// `text` in `language`'s syntax colors: keywords, strings, numbers,
/// comments, types and calls each in their own, every one readable on the
/// theme's background (WCAG AA) in light and dark. The app theme's colors
/// ([`SyntaxColors::app`]) through [`highlight::styled`](crate::highlight::styled),
/// the one highlighting path a Markdown code block takes too.
pub fn highlighted(language: Language, text: &str) -> Text {
    crate::highlight::styled(language, text, &SyntaxColors::app())
}

/// `text` as code is highlighted under `syntax` ([`CodeHighlighting`]):
/// in its colors, or plain when it is off.
#[cfg(all(test, feature = "syntax"))]
fn highlighted_as(syntax: SyntaxTheme, language: Language, text: &str) -> Text {
    match syntax.colors() {
        Some(colors) => crate::highlight::styled(language, text, &colors),
        None => Text::data(String::from(text)),
    }
}

/// What an editor keeps to highlight its code through edits: its parse,
/// with the `syntax` feature.
#[cfg(all(test, feature = "syntax"))]
pub(crate) type Live = core::cell::RefCell<Option<crate::highlight::LiveHighlight>>;

/// `text` as an editor highlights it under `syntax`: Rust, JSON, TOML and JavaScript from its
/// parse kept in `live` (made at the first call), with the `syntax`
/// feature; every other language, and without the feature, as
/// [`highlighted_as`].
#[cfg(all(test, feature = "syntax"))]
fn highlighted_live(live: &Live, syntax: SyntaxTheme, language: Language, text: &str) -> Text {
    if text.is_empty() && live.borrow().is_none() {
        return Text::default();
    }
    if let Some(colors) = syntax.colors() && crate::highlight::LiveHighlight::covers(language) {
        let mut live = live.borrow_mut();
        if live.is_none() {
            let _stage = crate::stages::span("editor.syntax.init");
            *live = crate::highlight::LiveHighlight::new(language, text);
        }
        if let Some(h) = live.as_mut() {
            let tokens = {
                let _stage = crate::stages::span("editor.syntax.update");
                h.tokens(text)
            };
            let _stage = crate::stages::span("editor.syntax.style");
            return crate::highlight::styled_tokens(text, tokens.iter().cloned(), &colors);
        }
    }
    highlighted_as(syntax, language, text)
}

/// Where `caret` is in `text`: its line and column, from 1, the column
/// counted in characters.
pub fn line_column(text: &str, caret: usize) -> (usize, usize) {
    let caret = caret.min(text.len());
    let before = &text[..caret];
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    (before.matches('\n').count() + 1, before[line_start..].chars().count() + 1)
}


/// A field for code, after the kit's `Editor`: its text in a language's
/// colors, each line numbered in a gutter and not wrapped (it scrolls
/// sideways), the caret's line marked, and under it a status line with
/// the caret's line and column, what is selected, and the language.
///
/// Editing is the kit's text field's: selection by keys and pointer,
/// undo and redo, the clipboard, input methods, a character at a time
/// (an emoji with its modifiers is one).
pub struct CodeEditor<'b> {
    caps: crate::rx::Capabilities<'b>,
    value: Binding<'b, String>,
    language: Language,
    rows: u32,
    fill_pane: bool,
    indent: Option<u8>,
    replacements: Option<Binding<'b, Option<String>>>,
    anchor: Option<Binding<'b, usize>>,
    read_only: Option<Box<dyn Fn(&crate::rx::Ctx<'b>) -> bool + 'b>>,
    caret: Option<Binding<'b, usize>>,
    scroll_row: Option<Binding<'b, usize>>,
    name: Option<Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for CodeEditor<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> CodeEditor<'b> {
    /// An editor of the code `value` holds, as plain text until given a
    /// [`language`](Self::language).
    pub fn new(value: impl IntoBinding<'b, String>) -> Self {
        CodeEditor { caps: Default::default(), value: value.into_binding(), language: Language::Plain, rows: 12, fill_pane: false, indent: None, replacements: None, anchor: None, read_only: None, caret: None, scroll_row: None, name: None, id: None, style: StyleRefinement::default() }
    }
    /// Fill a bounded editor pane, using its measured height for viewport
    /// highlighting. The host supplies the frame and status bar.
    pub fn fill_pane(mut self) -> Self { self.fill_pane = true; self }
    /// Continue indentation on Enter and insert spaces up to the next
    /// tab stop. The width is clamped to 1–16. Off by default.
    pub fn auto_indent(mut self, width: u8) -> Self {
        self.indent = Some(width.clamp(1, 16));
        self
    }
    /// Consume each supplied buffer as one undoable edit. Use this for
    /// formatters and extension commands. Direct writes to the source
    /// binding still reset the editing session.
    pub fn replacements(mut self, slot: impl IntoBinding<'b, Option<String>>) -> Self {
        self.replacements = Some(slot.into_binding());
        self
    }
    /// Bind the other endpoint of the selection, in UTF-8 byte offsets.
    pub fn anchor(mut self, at: impl IntoBinding<'b, usize>) -> Self { self.anchor = Some(at.into_binding()); self }
    /// Colors its code as `language`.
    pub fn language(mut self, language: Language) -> Self { self.language = language; self }
    /// How many lines tall it is (12 unless set); longer code scrolls.
    pub fn rows(mut self, rows: u32) -> Self { self.rows = rows.max(1); self }
    /// Its code can be selected and copied, not changed.
    pub fn read_only(self) -> Self { self.read_only_with(|_| true) }
    /// Read-only while `f` holds: when it stops, the code takes edits again.
    pub fn read_only_with(mut self, f: impl Fn(&crate::rx::Ctx<'b>) -> bool + 'b) -> Self { self.read_only = Some(Box::new(f)); self }
    /// Where the caret is (a byte offset), kept where the app says.
    pub fn caret(mut self, at: impl IntoBinding<'b, usize>) -> Self { self.caret = Some(at.into_binding()); self }
    /// The row at the top (from 0, one a line), kept where the app says:
    /// scrolling writes it, and a write scrolls there, as far as the last
    /// line at the top. [`visible_rows`](Self::visible_rows) says which rows that shows.
    pub fn scroll_row(mut self, row: impl IntoBinding<'b, usize>) -> Self { self.scroll_row = Some(row.into_binding()); self }
    /// The rows of `code` an editor `rows` tall shows with row `top` at the
    /// top (rows counted from 0, one a line): no further than its last line.
    /// Bind [`CodeEditor::scroll_row`] to read or set `top`.
    ///
    /// ```
    /// use craft_ui::rx::components::CodeEditor;
    /// let code = "a\nb\nc\nd";
    /// assert_eq!(CodeEditor::visible_rows(code, 1, 2), 1..3);
    /// assert_eq!(CodeEditor::visible_rows(code, 3, 2), 3..4, "the last line alone at the top");
    /// ```
    pub fn visible_rows(code: &str, top: usize, rows: u32) -> core::ops::Range<usize> {
        let lines = code.matches('\n').count() + 1;
        let top = top.min(lines - 1);
        top..(top + rows as usize).min(lines)
    }
}

capabilities!(CodeEditor, caps => Focusable, Scrollable);

impl<'b> crate::rx::Component<'b> for CodeEditor<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let CodeEditor { caps, value, language, rows, fill_pane, indent, replacements, anchor, read_only, caret, scroll_row, name, id, style } = self;
        let root = {
            let value: Bound<'b, String> = cx.place(value);
            let len = cx[value].len();
            let controlled_caret = caret.is_some();
            let caret: Bound<'b, usize> = cx.bound_or(caret, len);
            let anchor = cx.bound_or(anchor, cx[caret]);
            let colors = crate::theme::colors();
            // Code is highlighted as `CodeHighlighting` says here (provided
            // above, else the window's, followed as it changes), as
            // Markdown's code blocks are.
            let provided = crate::env::EnvKey::subtree(&CodeHighlighting, cx);
            // The editor keeps the parse of the source needed by its viewport.
            #[cfg(feature = "syntax")]
            let viewport = core::cell::RefCell::new(None::<crate::highlight::ViewportHighlight>);
            let mut field = crate::rx::text_input::TextInput::new(value).code().multiline(rows).caret(caret).anchor(anchor)
                .preserve_bound_caret(controlled_caret)
                .viewport_highlight(move |cx, document, range| {
                    let syntax = provided.unwrap_or_else(|| crate::env::get(cx, CodeHighlighting));
                    let Some(colors) = syntax.colors() else { return Text::styled_document(document.clone(), Vec::new()); };
                    if document.len() == 0 || language == Language::Plain { return Text::styled_document(document.clone(), Vec::new()); }
                    #[cfg(feature = "syntax")]
                    {
                        let mut viewport = viewport.borrow_mut();
                        if viewport.is_none() { *viewport = crate::highlight::ViewportHighlight::new(language); }
                        if let Some(viewport) = viewport.as_mut() {
                            let _stage = crate::stages::span("editor.viewport_syntax");
                            return crate::highlight::styled_document_tokens(document, viewport.tokens(document, range).iter().cloned(), &colors);
                        }
                    }
                    crate::highlight::styled_viewport(language, document, range, &colors)
                })
                .label(name.unwrap_or_else(|| Text::from(KitMessage::CodeEditor)));
            if let Some(width) = indent { field = field.indent(width); }
            if let Some(slot) = replacements { field = field.replacements(cx.place(slot)); }
            if let Some(f) = read_only { field = field.read_only_with(f); }
            if let Some(row) = scroll_row { field = field.scroll_row(row); }
            field = caps.forward(field).w_full().rounded_b_none();
            if fill_pane {
                let mut pane = div().w_full().h_full().overflow_hidden()
                    .child(field.fill_code_pane().border_0().rounded_none().h_full());
                pane.id = id;
                return super::restyle(pane.into(), style);
            }
            let language_name = move || match language { Language::Plain => Text::from(KitMessage::PlainText), other => Text::data(String::from(other.name())) };
            let status = crate::rx::row().role(Role::Status).gap_3().px_3().py_1().text_xs().text_color(colors.muted_foreground)
                .border_1().border_t_0().rounded_b_md().border_color(crate::style::Sides::ALL, colors.input)
                .child(crate::rx::text(move |cx| { let (line, column) = line_column(&cx[value], cx[caret]); Text::from(KitMessage::LineColumn(line, column)) }))
                .child(crate::rx::text(move |cx| {
                    let (a, c) = (cx[anchor].min(cx[caret]), cx[anchor].max(cx[caret]));
                    let Some(selected) = cx[value].get(a..c).filter(|s| !s.is_empty()) else { return Text::default() };
                    let (lines, chars) = (selected.matches('\n').count(), selected.chars().count());
                    Text::from(if lines > 0 { KitMessage::SelectedLines(lines + 1, chars) } else { KitMessage::SelectedChars(chars) })
                }))
                .child(div().flex_1())
                .child(language_name().element());
            let mut root = crate::rx::column().w_full().child(field).child(status);
            root.id = id;
            root
        };
        super::restyle(root.into(), style)
    }
}


controls! {
    { CodeEditor => value(String): value; id: id; label: name }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_and_columns_count_from_one_in_characters() {
        assert_eq!(line_column("", 0), (1, 1));
        assert_eq!(line_column("ab\ncd", 3), (2, 1));
        assert_eq!(line_column("ab\ncd", 5), (2, 3));
        assert_eq!(line_column("é😀x", "é😀".len()), (1, 3));
        assert_eq!(line_column("ab", 99), (1, 3), "past the end is the end");
    }

    /// Rust source of `n` functions.
    #[cfg(feature = "syntax")]
    fn functions(n: usize) -> String {
        let mut s = String::from("//! Functions.\n\n");
        for i in 0..n {
            s.push_str(&alloc::format!("/// Number {i}.\npub fn f{i}(x: u32) -> Option<String> {{\n    let v = vec![1, 2, {i}];\n    if x > {i} {{ return Some(format!(\"{{}}\", v.len())); }}\n    None\n}}\n\n"));
        }
        s
    }

    /// The editor's highlighting of Rust is craft_syntax's: a keystroke in
    /// one function matches again only the chunks over it (its function's
    /// and the few large nodes above), and the colors are a fresh parse's.
    /// (Keystrokes that leave a syntax error can match a few more: error
    /// recovery reshapes the nodes around the error.)
    #[cfg(feature = "syntax")]
    #[test]
    fn a_keystroke_in_one_function_highlights_only_its_chunks_again() {
        let live: Live = Default::default();
        let mut text = functions(40);
        let theme = SyntaxTheme::Pinned(SyntaxColors::app());
        let first = highlighted_live(&live, theme, Language::Rust, &text);
        assert_eq!(first.words(), text);
        let all = live.borrow_mut().as_mut().unwrap().take_matched();
        assert!(all > 40, "every chunk at first: {all}");
        // Typing a longer name for f17's `v`: each keystroke leaves the
        // source valid.
        for (k, key) in "alues".chars().enumerate() {
            let at = text.find("pub fn f17(").unwrap();
            let at = at + text[at..].find("let v").unwrap() + "let v".len() + k;
            text.insert(at, key);
            let shown = highlighted_live(&live, theme, Language::Rust, &text);
            assert_eq!(shown.words(), text);
            let matched = live.borrow_mut().as_mut().unwrap().take_matched();
            assert!((1..=3).contains(&matched), "keystroke {k}: {matched} chunks matched again");
            // The same tokens as a parse from scratch.
            let fresh = crate::highlight::LiveHighlight::new(Language::Rust, &text).unwrap().tokens(&text);
            assert_eq!(*live.borrow_mut().as_mut().unwrap().tokens(&text), *fresh);
        }
        // JSON too; Python is the tokenizer's.
        let json: Live = Default::default();
        let t = highlighted_live(&json, theme, Language::Json, "{\"a\": [1, true]}");
        assert_eq!(t.words(), "{\"a\": [1, true]}");
        assert!(json.borrow().is_some());
        // TOML and JavaScript too, the same tokens as a fresh parse after an edit.
        for (language, start, edited) in [(Language::Toml, "[a]\nb = 1\n", "[a]\nb = 12\n"), (Language::JavaScript, "function f(x) { return x + 1; }\n", "function f(x) { return x + 21; }\n")] {
            let kept: Live = Default::default();
            let _ = highlighted_live(&kept, theme, language, start);
            assert!(kept.borrow().is_some(), "{language:?} is kept parsed");
            let t = highlighted_live(&kept, theme, language, edited);
            assert_eq!(t.words(), edited);
            let fresh = crate::highlight::LiveHighlight::new(language, edited).unwrap().tokens(edited);
            assert_eq!(*kept.borrow_mut().as_mut().unwrap().tokens(edited), *fresh);
            assert!(!fresh.is_empty(), "{language:?} has colors");
        }
        let py: Live = Default::default();
        let _ = highlighted_live(&py, theme, Language::Python, "def f(): pass");
        assert!(py.borrow().is_none());
    }

    #[test]
    fn colors_keep_every_byte() {
        let text = "fn main() { let s = \"x\"; } // done";
        assert_eq!(highlighted(Language::Rust, text).words(), text);
        assert_eq!(highlighted(Language::Plain, "").words(), "");
    }
}
