//! GPUI-Kit's paragraph-direction tests (`input/bidi.rs`'s
//! `detect_base_direction`, and `input/state.rs`'s per-line and per-offset
//! direction), ported to `craft_ui::intl`'s [`direction`],
//! [`line_direction`] and [`direction_at`]: a text's or a line's direction
//! by its first strong character (Unicode's P2 and P3, HTML's `dir=auto`).
//! GPUI-Kit's detection defaults to left to right; here `direction` says
//! `None` for text with nothing strong, and the caller's direction stands
//! (`Dir::Ltr` in these tests, GPUI-Kit's default).

use craft_ui::intl::{direction, direction_at, line_direction};
use craft_ui::style::Dir;

/// GPUI-Kit's `detect_base_direction`: the first strong character's
/// direction, else left to right.
fn detect(text: &str) -> Dir {
direction(text).unwrap_or(Dir::Ltr)
}

// input/bidi.rs

#[test]
fn test_empty_string() {
    assert_eq!(direction(""), None);
    assert_eq!(detect(""), Dir::Ltr);
}

#[test]
fn test_whitespace_only() {
    assert_eq!(direction("   "), None);
    assert_eq!(detect("   "), Dir::Ltr);
}

#[test]
fn test_numbers_only() {
    assert_eq!(direction("12345"), None);
    assert_eq!(detect("12345"), Dir::Ltr);
    // Neutral text takes the element's direction.
    assert_eq!(direction("12345").unwrap_or(Dir::Rtl), Dir::Rtl);
}

#[test]
fn test_punctuation_only() {
    assert_eq!(direction("!@#$%"), None);
    assert_eq!(detect("!@#$%"), Dir::Ltr);
}

#[test]
fn test_latin_text() {
    assert_eq!(detect("Hello world"), Dir::Ltr);
}

#[test]
fn test_arabic_text() {
    assert_eq!(detect("مرحبا بالعالم"), Dir::Rtl);
}

#[test]
fn test_hebrew_text() {
    assert_eq!(detect("שלום עולם"), Dir::Rtl);
}

#[test]
fn test_mixed_ltr_first() {
    assert_eq!(detect("Hello مرحبا"), Dir::Ltr);
}

#[test]
fn test_mixed_rtl_first() {
    assert_eq!(detect("مرحبا Hello"), Dir::Rtl);
}

#[test]
fn test_numbers_before_arabic() {
    assert_eq!(detect("123 مرحبا"), Dir::Rtl);
}

#[test]
fn test_numbers_before_latin() {
    assert_eq!(detect("123 Hello"), Dir::Ltr);
}

#[test]
fn test_punctuation_before_hebrew() {
    assert_eq!(detect("... שלום"), Dir::Rtl);
}

#[test]
fn test_greek_text() {
    assert_eq!(detect("Γειά σου κόσμε"), Dir::Ltr);
}

#[test]
fn test_cyrillic_text() {
    assert_eq!(detect("Привет мир"), Dir::Ltr);
}

#[test]
fn test_chinese_text() {
    assert_eq!(detect("你好世界"), Dir::Ltr);
}

#[test]
fn test_japanese_text() {
    assert_eq!(detect("こんにちは"), Dir::Ltr);
}

/// Not GPUI-Kit's: an isolate's letters (U+2068 to U+2069) do not set
/// the direction (P2 skips them).
#[test]
fn isolated_letters_are_skipped() {
    assert_eq!(direction("\u{2068}Hello\u{2069} שלום"), Some(Dir::Rtl));
    assert_eq!(direction("\u{2067}שלום\u{2069}"), None);
}

// input/state.rs

#[test]
fn test_line_direction_ltr() {
    assert_eq!(line_direction("Hello world", 0, Dir::Ltr), Dir::Ltr);
}

#[test]
fn test_line_direction_rtl_arabic() {
    assert_eq!(line_direction("مرحبا بالعالم", 0, Dir::Ltr), Dir::Rtl);
}

#[test]
fn test_line_direction_rtl_hebrew() {
    assert_eq!(line_direction("שלום עולם", 0, Dir::Ltr), Dir::Rtl);
}

#[test]
fn test_line_direction_mixed_lines() {
    let text = "Hello\nمرحبا\nWorld";
    assert_eq!(line_direction(text, 0, Dir::Ltr), Dir::Ltr);
    assert_eq!(line_direction(text, 1, Dir::Ltr), Dir::Rtl);
    assert_eq!(line_direction(text, 2, Dir::Ltr), Dir::Ltr);
}

#[test]
fn test_direction_at_offset_ltr() {
    let text = "Hello world";
    assert_eq!(direction_at(text, 0, Dir::Ltr), Dir::Ltr);
    assert_eq!(direction_at(text, 5, Dir::Ltr), Dir::Ltr);
    assert_eq!(direction_at(text, 11, Dir::Ltr), Dir::Ltr);
}

#[test]
fn test_direction_at_offset_rtl() {
    let text = "مرحبا";
    assert_eq!(direction_at(text, 0, Dir::Ltr), Dir::Rtl);
    assert_eq!(direction_at(text, 5, Dir::Ltr), Dir::Rtl);
}

#[test]
fn test_direction_at_offset_multiline() {
    let text = "Hello\nמילים";
    assert_eq!(direction_at(text, 0, Dir::Ltr), Dir::Ltr);
    assert_eq!(direction_at(text, 5, Dir::Ltr), Dir::Ltr, "the break belongs to the line it ends");
    assert_eq!(direction_at(text, 6, Dir::Ltr), Dir::Rtl);
    assert_eq!(direction_at(text, text.len(), Dir::Ltr), Dir::Rtl);
    assert_eq!(direction_at(text, text.len() + 10, Dir::Ltr), Dir::Rtl, "past the end: the last line");
}

#[test]
fn test_empty_line_inherits_direction() {
    let text = "مرحبا\n\nWorld";
    assert_eq!(line_direction(text, 0, Dir::Ltr), Dir::Rtl);
    assert_eq!(line_direction(text, 1, Dir::Ltr), Dir::Rtl);
    assert_eq!(line_direction(text, 2, Dir::Ltr), Dir::Ltr);
    // A trailing empty line, where a caret goes after Enter, too.
    assert_eq!(line_direction("שלום\n", 1, Dir::Ltr), Dir::Rtl);
    // Neutral lines first take the element's direction.
    assert_eq!(line_direction("123\nabc", 0, Dir::Rtl), Dir::Rtl);
}

#[test]
fn test_numbers_before_rtl() {
    assert_eq!(line_direction("123 مرحبا", 0, Dir::Ltr), Dir::Rtl);
}

#[test]
fn test_line_direction_out_of_bounds() {
    assert_eq!(line_direction("Hello", 100, Dir::Ltr), Dir::Ltr);
    assert_eq!(line_direction("Hello", 100, Dir::Rtl), Dir::Rtl, "the element's direction");
}

// Paragraph direction in layout (`Dir::Auto`): each paragraph shaped,
// aligned and given its caret by its own first strong character.

mod layout {
    use craft_ui::prelude::*;
    use craft_ui::rx::{self, components::*};
    use craft_ui::style::Dir;

    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Ids { Doc, Field }
    impl Names<kind::Id> for Ids {}

    const HEBREW: &str = "שלום עולם";

    /// Each line's glyph origins, top line first: `(y, leftmost x,
    /// rightmost x)`.
    fn lines(app: &Harness, target: Ids) -> Vec<(f32, f32, f32)> {
        let scene = app.paint_of(target);
        let mut out: Vec<(f32, f32, f32)> = Vec::new();
        for i in 0..scene.glyphs.len() {
            let g = scene.glyphs.get(i);
            match out.iter_mut().find(|(y, ..)| (y - g.y).abs() < 1.0) {
                Some(line) => { line.1 = line.1.min(g.x); line.2 = line.2.max(g.x); }
                None => out.push((g.y, g.x, g.x)),
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    /// A 300 px wide text of `words` in an element of direction `outer`,
    /// its text element's own direction `own` when given.
    fn document(words: &'static str, outer: Option<Dir>, own: Option<Dir>) -> Harness {
        Harness::rx(400.0, 300.0, move |_| {
            let mut text = rx::div().w(px(300.0)).id(Ids::Doc).child(Text::untranslated(words));
            if let Some(own) = own { text = text.dir(own); }
            let mut root = rx::column().items_start();
            if let Some(outer) = outer { root = root.dir(outer); }
            root.child(text).into()
        })
    }

    /// GPUI-Kit's per-line direction in layout: a Hebrew line then an
    /// English one, each at its own start, the Hebrew line on the right.
    #[test]
    fn each_paragraph_aligns_to_its_own_start() {
        let app = document("שלום עולם\nHello world", Some(Dir::Auto), None);
        let bounds = app.bounds(Ids::Doc);
        let lines = lines(&app, Ids::Doc);
        assert_eq!(lines.len(), 2, "{lines:?}");
        let (_, hebrew_left, hebrew_right) = lines[0];
        let (_, english_left, _) = lines[1];
        assert!(hebrew_left > bounds.x + bounds.width / 2.0, "the Hebrew line starts at the right: {lines:?} in {bounds:?}");
        assert!(hebrew_right < bounds.x + bounds.width + 1.0, "{lines:?} in {bounds:?}");
        assert!((english_left - bounds.x).abs() < 2.0, "the English line starts at the left: {lines:?} in {bounds:?}");
    }

    /// Text alignment's start follows each paragraph: centered text stays
    /// centered, and `text_right` (the end) puts the Hebrew line left.
    #[test]
    fn alignment_end_follows_the_paragraph() {
        let app = Harness::rx(400.0, 300.0, |_| rx::column().items_start().dir(Dir::Auto)
            .child(rx::div().w(px(300.0)).text_right().id(Ids::Doc).child(Text::untranslated("שלום עולם\nHello world"))).into());
        let bounds = app.bounds(Ids::Doc);
        let lines = lines(&app, Ids::Doc);
        assert!((lines[0].1 - bounds.x).abs() < 2.0, "the Hebrew line's end is its left: {lines:?} in {bounds:?}");
        assert!(lines[1].1 > bounds.x + bounds.width / 2.0, "the English line's end is its right: {lines:?} in {bounds:?}");
    }

    /// A paragraph with nothing strong takes the one before it's direction;
    /// the first, the inherited direction.
    #[test]
    fn neutral_paragraphs_follow_the_one_before() {
        let app = document("שלום\n123", Some(Dir::Auto), None);
        let bounds = app.bounds(Ids::Doc);
        let shown = lines(&app, Ids::Doc);
        assert!(shown[1].1 > bounds.x + bounds.width / 2.0, "the digits after Hebrew start at the right: {shown:?}");
        let app = document("123\nabc", Some(Dir::Auto), None);
        let lines = lines(&app, Ids::Doc);
        assert!((lines[0].1 - app.bounds(Ids::Doc).x).abs() < 2.0, "digits first take the inherited left to right: {lines:?}");
    }

    /// An explicit direction further in overrides `Auto`: Hebrew in a left
    /// to right element starts at the left, English in a right to left one
    /// at the right.
    #[test]
    fn an_explicit_direction_overrides_auto() {
        let app = document(HEBREW, Some(Dir::Auto), Some(Dir::Ltr));
        let bounds = app.bounds(Ids::Doc);
        assert!((lines(&app, Ids::Doc)[0].1 - bounds.x).abs() < 2.0, "{:?}", lines(&app, Ids::Doc));
        let app = document("Hello world", Some(Dir::Auto), Some(Dir::Rtl));
        let bounds = app.bounds(Ids::Doc);
        assert!(lines(&app, Ids::Doc)[0].1 > bounds.x + bounds.width / 2.0, "{:?}", lines(&app, Ids::Doc));
        // Without `Auto`, Hebrew in a left-to-right element starts left too.
        let app = document(HEBREW, None, None);
        let bounds = app.bounds(Ids::Doc);
        assert!((lines(&app, Ids::Doc)[0].1 - bounds.x).abs() < 2.0, "{:?}", lines(&app, Ids::Doc));
    }

    /// `Auto` changes nothing for text that is left to right throughout:
    /// the same paint, glyph for glyph.
    #[test]
    fn left_to_right_text_paints_the_same() {
        let words = "Hello world, and a second line\nthat wraps further along the box";
        let plain = document(words, None, None).paint_of(Ids::Doc);
        let auto = document(words, Some(Dir::Auto), None).paint_of(Ids::Doc);
        assert_eq!(plain.glyphs, auto.glyphs);
        assert_eq!(plain.ops, auto.ops);
    }

    /// A field over `value`, `rows` lines when given, focused.
    fn field(value: &'static str, rows: Option<u32>) -> Harness {
        let mut app = Harness::rx(400.0, 300.0, move |cx| {
            let value = cx.input(String::from(value));
            let field = TextInput::new(value).label(Text::untranslated("Name")).w(px(300.0)).id(Ids::Field);
            let field = match rows { Some(rows) => field.multiline(rows), None => field };
            rx::column().p_4().items_start().child(field).into()
        });
        app.focus(Ids::Field);
        app
    }

    fn caret() -> Bounds { craft_ui::editing::ime_rect().expect("the focused field has a caret") }

    /// A text field takes its direction from what is typed in it: Hebrew
    /// aligns right, and the caret at its start is at the right.
    #[test]
    fn a_field_typed_in_hebrew_aligns_right() {
        let mut app = field("", None);
        let bounds = app.bounds(Ids::Field);
        let center = bounds.x + bounds.width / 2.0;
        assert!(caret().x < center, "an empty field's caret starts at the left: {:?} in {bounds:?}", caret());
        app.type_text(HEBREW);
        let glyphs = lines(&app, Ids::Field);
        assert!(glyphs[0].1 > center, "Hebrew starts at the right: {glyphs:?} in {bounds:?}");
        let end = caret();
        assert!(end.x > center && end.x < glyphs[0].1 + 1.0, "the caret after it is at its left end: {end:?}, {glyphs:?}");
        app.press(Key::Home);
        let start = caret();
        assert!(start.x > glyphs[0].2 && start.x <= bounds.x + bounds.width, "the caret at its start is at the right: {start:?}, {glyphs:?} in {bounds:?}");
        // A press puts the caret where it is drawn.
        let at = (end.x + 1.0, end.y + end.height / 2.0);
        app.pointer_down(at).pointer_up(at);
        assert!((caret().x - end.x).abs() < 1.0, "{:?} vs {end:?}", caret());
        // English typed in its place goes back to the left.
        app.press_with(Key::Char('a'), Modifiers { control: true, ..Modifiers::default() });
        app.type_text("Hello");
        assert!(lines(&app, Ids::Field)[0].1 < center, "{:?}", lines(&app, Ids::Field));
    }

    /// An empty line after a Hebrew one runs right to left: the caret on
    /// it is at the right.
    #[test]
    fn an_empty_line_after_hebrew_puts_its_caret_right() {
        let app = field("שלום\n", Some(3));
        let bounds = app.bounds(Ids::Field);
        let at = caret();
        assert!(at.x > bounds.x + bounds.width / 2.0, "{at:?} in {bounds:?}");
        let field = field("Hello\n", Some(3));
        assert!(caret().x < field.bounds(Ids::Field).x + 40.0, "{:?}", caret());
    }

    /// The selection's boxes in the field's paint, top line first, each
    /// line's left to right.
    fn selection_boxes(app: &Harness) -> Vec<Bounds> {
        let color = craft_ui::theme::theme().color(craft_ui::theme::ColorToken::Selection);
        let mut boxes: Vec<Bounds> = app.paint_of(Ids::Field).ops.iter().filter_map(|op| match op {
            craft_ui::render::PaintOp::Quad { bounds, background: Some(craft_ui::style::Background::Solid(c)), .. } if *c == color && bounds.width > 0.0 => Some(*bounds),
            _ => None,
        }).collect();
        boxes.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        boxes
    }

    /// A selection across a Hebrew line and an English one: each line's
    /// box covers its own words where they are drawn, the Hebrew line's
    /// on the right (with its line break, at its left end).
    #[test]
    fn a_selection_across_lines_covers_each_lines_own_runs() {
        let mut app = field("שלום עולם\nHello", Some(3));
        app.press_with(Key::Char('a'), Modifiers { control: true, ..Modifiers::default() });
        let glyphs = lines(&app, Ids::Field);
        let boxes = selection_boxes(&app);
        assert_eq!(boxes.len(), 2, "one box a line: {boxes:?}");
        let (hebrew, english) = (boxes[0], boxes[1]);
        assert!(hebrew.y < english.y, "{boxes:?}");
        assert!(hebrew.x <= glyphs[0].1 && hebrew.x > glyphs[0].1 - 6.0, "the Hebrew box starts at its words' left, its break just before: {hebrew:?}, {glyphs:?}");
        assert!(hebrew.x + hebrew.width > glyphs[0].2, "and runs to their right end: {hebrew:?}, {glyphs:?}");
        assert!((english.x - glyphs[1].1).abs() < 1.0, "the English box starts at its words: {english:?}, {glyphs:?}");
        assert!(english.x + english.width < hebrew.x, "and covers only them: {boxes:?}");
    }

    /// A selection from English into Hebrew on one line covers the English
    /// letters and, apart from them, the Hebrew ones where they are drawn
    /// (the right end of the right-to-left run): two boxes.
    #[test]
    fn a_selection_on_a_mixed_line_takes_a_box_per_run() {
        let mut app = field("abc שלום def", None);
        let shift = Modifiers { shift: true, ..Modifiers::default() };
        app.press(Key::Home).press(Key::Right).press(Key::Right);
        for _ in 0..4 { app.press_with(Key::Right, shift); }
        let boxes = selection_boxes(&app);
        assert_eq!(boxes.len(), 2, "c and the space, then two Hebrew letters: {boxes:?}");
        assert!((boxes[0].y - boxes[1].y).abs() < 0.5, "{boxes:?}");
        assert!(boxes[1].x > boxes[0].x + boxes[0].width + 1.0, "the unselected Hebrew letters lie between: {boxes:?}");
    }

    /// Markdown's selection is drawn the same way: a drag across a Hebrew
    /// paragraph marks its right part.
    #[test]
    fn a_markdown_selection_of_hebrew_is_drawn_on_the_right() {
        let mut app = Harness::rx(400.0, 300.0, |cx| {
            let doc = cx.input(String::from("שלום עולם וכל הנמצא בו"));
            rx::column().w(px(360.0)).id(Ids::Field).child(Markdown::new(doc).w_full()).into()
        });
        let glyphs = lines(&app, Ids::Field);
        let (y, left, right) = glyphs[0];
        let line = app.bounds(Ids::Field);
        app.pointer_down((right + 2.0, y - 4.0)).pointer_move((left + (right - left) / 2.0, y - 4.0), true).pointer_up((left + (right - left) / 2.0, y - 4.0));
        let boxes = selection_boxes(&app);
        assert_eq!(boxes.len(), 1, "{boxes:?}");
        let middle = left + (right - left) / 2.0;
        assert!((boxes[0].x - middle).abs() < 12.0 && boxes[0].x + boxes[0].width >= right - 0.5, "the selected start of the Hebrew is its right part: {boxes:?}, words {left}..{right} in {line:?}");
    }

    /// `LayoutDefaults::dir = Dir::Auto` set for the window acts as
    /// `.dir(Dir::Auto)`: rows still run left to right, and each paragraph
    /// takes its own direction.
    #[test]
    fn auto_in_the_window_rules_acts_as_dir_auto() {
        use craft_ui::env;
        use craft_ui::style::LayoutDefaults;
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        enum Row { First, Second }
        impl Names<kind::Id> for Row {}
        let app = Harness::rx(400.0, 300.0, |_| rx::column().items_start()
            .child(rx::row().child(rx::div().w(px(40.0)).h(px(10.0)).id(Row::First)).child(rx::div().w(px(40.0)).h(px(10.0)).id(Row::Second)))
            .child(rx::div().w(px(300.0)).id(Ids::Doc).child(Text::untranslated("שלום עולם\nHello world"))).into());
        env::set(env::Layout, LayoutDefaults { dir: Dir::Auto, ..LayoutDefaults::CRAFT });
        assert!(app.bounds(Row::First).x < app.bounds(Row::Second).x, "the layout stays left to right");
        let bounds = app.bounds(Ids::Doc);
        let shown = lines(&app, Ids::Doc);
        assert!(shown[0].1 > bounds.x + bounds.width / 2.0, "Hebrew starts at the right: {shown:?}");
        assert!((shown[1].1 - bounds.x).abs() < 2.0, "English at the left: {shown:?}");
        env::set(env::Layout, LayoutDefaults::CRAFT);
    }

    /// In a scope (`env::provide`), `Dir::Auto` keeps the direction around
    /// it: in a right-to-left scope, rows still run right to left,
    /// and an English paragraph starts at the left.
    #[test]
    fn auto_in_a_scope_keeps_the_direction_around_it() {
        use craft_ui::env;
        use craft_ui::style::LayoutDefaults;
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        enum Row { First, Second }
        impl Names<kind::Id> for Row {}
        let app = Harness::rx(400.0, 300.0, |_| env::provide(env::Layout, LayoutDefaults { dir: Dir::Rtl, ..LayoutDefaults::CRAFT }, |_| rx::column().items_start()
            .child(env::provide(env::Layout, LayoutDefaults { dir: Dir::Auto, ..LayoutDefaults::CRAFT }, |_| rx::column()
                .child(rx::row().child(rx::div().w(px(40.0)).h(px(10.0)).id(Row::First)).child(rx::div().w(px(40.0)).h(px(10.0)).id(Row::Second)))
                .child(rx::div().w(px(300.0)).id(Ids::Doc).child(Text::untranslated("Hello world\nשלום עולם"))))))
            .into());
        let rtl_rows = app.bounds(Row::First).x > app.bounds(Row::Second).x;
        let bounds = app.bounds(Ids::Doc);
        let shown = lines(&app, Ids::Doc);
        assert!(rtl_rows, "the scope keeps the right-to-left layout around it");
        // (Measured from each other: a right-to-left subtree paints in its
        // own coordinates.) Right-aligned, as plain `Rtl` puts it, the
        // English line would end where the Hebrew does.
        let (english, hebrew) = (shown[0], shown[1]);
        assert!(hebrew.1 - english.1 > bounds.width / 2.0, "English starts at the left, Hebrew at the right: {shown:?} in {bounds:?}");
        assert!(english.2 < hebrew.1, "{shown:?}");
    }

    /// Markdown takes each paragraph's direction from its words (HTML's
    /// `dir=auto`): a Hebrew paragraph stands at the right of an English
    /// document, an English one at the left, and one with nothing strong
    /// in it follows the document.
    #[test]
    fn markdown_paragraphs_take_their_own_direction() {
        let app = Harness::rx(400.0, 300.0, |_| rx::div().w(px(300.0)).id(Ids::Doc)
            .child(Markdown::new(Binding::Own(String::from("Hello world\n\nשלום עולם\n\n123")))).into());
        let doc = app.bounds(Ids::Doc);
        let shown = lines(&app, Ids::Doc);
        assert_eq!(shown.len(), 3, "{shown:?}");
        let (english, hebrew, number) = (shown[0], shown[1], shown[2]);
        assert!(english.1 - doc.x < 2.0, "English at the left: {shown:?} in {doc:?}");
        assert!(hebrew.1 > doc.x + doc.width / 2.0 && hebrew.2 < doc.x + doc.width, "Hebrew at the right: {shown:?} in {doc:?}");
        assert!(number.1 - doc.x < 2.0, "nothing strong: the document's direction: {shown:?} in {doc:?}");
    }

    /// A Markdown document at 300 px.
    fn markdown(source: &'static str) -> Harness {
        Harness::rx(400.0, 300.0, move |_| rx::div().w(px(300.0)).id(Ids::Doc)
            .child(Markdown::new(Binding::Own(String::from(source)))).into())
    }

    #[test]
    fn markdown_list_markers_stand_at_their_items_start() {
        let app = markdown("- שלום עולם\n- Hello world\n\n1. שלום עולם");
        let doc = app.bounds(Ids::Doc);
        // A marker sits on its own baseline beside its words: one row each.
        let mut shown: Vec<(f32, f32, f32)> = Vec::new();
        for line in lines(&app, Ids::Doc) {
            match shown.last_mut() {
                Some(row) if line.0 - row.0 < 8.0 => { row.1 = row.1.min(line.1); row.2 = row.2.max(line.2); }
                _ => shown.push(line),
            }
        }
        assert_eq!(shown.len(), 3, "{shown:?}");
        let (hebrew, english, numbered) = (shown[0], shown[1], shown[2]);
        assert!(hebrew.1 > doc.x + doc.width / 2.0, "the Hebrew item and its bullet on the right: {shown:?} in {doc:?}");
        assert!(doc.x + doc.width - hebrew.2 < 16.0, "its bullet at the right edge: {shown:?} in {doc:?}");
        assert!(english.1 - doc.x < 2.0, "the English item's bullet at the left: {shown:?} in {doc:?}");
        assert!(numbered.1 > doc.x + doc.width / 2.0, "a numbered Hebrew item on the right: {shown:?} in {doc:?}");
    }

    #[test]
    fn markdown_quotes_put_their_bar_at_their_start() {
        let bar = |source: &'static str| {
            let app = markdown(source);
            let doc = app.bounds(Ids::Doc);
            let side = app.paint_of(Ids::Doc).ops.iter().find_map(|op| match op {
                craft_ui::render::PaintOp::Quad { border, .. } if border[1] > 0.0 && border[3] == 0.0 => Some("right"),
                craft_ui::render::PaintOp::Quad { border, .. } if border[3] > 0.0 && border[1] == 0.0 => Some("left"),
                _ => None,
            });
            let shown = lines(&app, Ids::Doc);
            (side, shown[0], doc)
        };
        let (side, line, doc) = bar("> שלום עולם");
        assert_eq!(side, Some("right"));
        assert!(line.2 < doc.x + doc.width - 16.0 && line.1 > doc.x + doc.width / 2.0, "the Hebrew quote's words inside its bar: {line:?} in {doc:?}");
        let (side, line, doc) = bar("> Hello world");
        assert_eq!(side, Some("left"));
        assert!(line.1 > doc.x + 16.0 - 1.0, "the English quote's words after its bar: {line:?} in {doc:?}");
        assert_eq!(bar("> [!NOTE]\n> שלום עולם").0, Some("right"), "an alert's bar too");
    }
}
